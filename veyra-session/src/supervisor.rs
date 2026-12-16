//! Readiness-driven startup, fault-isolated daemon supervision, and ordered reverse teardown.

use std::{
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::Context;
use tokio::{
    process::{Child, Command},
    signal::unix::{SignalKind, signal},
    sync::watch,
    task::JoinHandle,
    time::sleep,
};
use tracing::{error, info, warn};

use crate::{
    autostart::{self, AutostartEntry},
    config_probe::{self, BootstrapPolicy, ImeDesiredState},
    env::{self, SessionEnv},
    process::{RestartDecision, RestartPolicy, RestartTracker, terminate_child},
    readiness::{self, CHILD_READY_FD, CompositorReadiness, ReadyPipe, ServicesReadiness},
};

/// Executable + arguments pair for a supervised session component.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// Complete configuration for running a `veyra-session` supervision tree.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub compositor: CommandSpec,
    pub services: Option<CommandSpec>,
    pub shell: Option<CommandSpec>,
    pub ime: Option<CommandSpec>,
    pub settings_bin: Option<PathBuf>,
    pub config_path: Option<PathBuf>,
    pub compositor_extra_args: Vec<String>,
    pub scale_overridden: bool,
    pub prism_mode_overridden: bool,
    pub pass_policy_to_compositor: bool,
    pub enable_autostart: bool,
    pub autostart_dirs: Option<Vec<PathBuf>>,
    pub propagate_dbus_env: bool,
    pub allow_systemd_env_update: bool,
    pub skip_config_probe: bool,
    pub start_locked: bool,
    pub handoff_entrance: bool,
    pub dbus_address: Option<String>,
    pub ready_timeout: Duration,
    pub shutdown_grace: Duration,
    pub restart_policy: RestartPolicy,
}

impl SessionConfig {
    /// Construct a `SessionConfig` for tests or custom launchers with conservative defaults.
    pub fn new(compositor: CommandSpec) -> Self {
        Self {
            compositor,
            services: None,
            shell: None,
            ime: None,
            settings_bin: None,
            config_path: None,
            compositor_extra_args: Vec::new(),
            scale_overridden: false,
            prism_mode_overridden: false,
            pass_policy_to_compositor: true,
            enable_autostart: false,
            autostart_dirs: None,
            propagate_dbus_env: false,
            allow_systemd_env_update: false,
            skip_config_probe: false,
            start_locked: false,
            handoff_entrance: false,
            dbus_address: None,
            ready_timeout: Duration::from_secs(15),
            shutdown_grace: Duration::from_secs(3),
            restart_policy: RestartPolicy::default(),
        }
    }
}

/// Observable summary returned when `run_session` finishes shutting down.
#[derive(Debug, Clone)]
pub struct SessionOutcome {
    pub compositor_exit_code: i32,
    pub shutdown_reason: String,
    pub services_restarts: u32,
    pub shell_restarts: u32,
    pub ime_restarts: u32,
    pub wayland_display: String,
    pub ipc_socket: PathBuf,
}

/// Execute the full `veyra-session` startup, supervision, and reverse-teardown lifecycle.
pub async fn run_session(cfg: SessionConfig) -> anyhow::Result<SessionOutcome> {
    let policy = resolve_bootstrap_policy(&cfg).await;
    let mut session_env = SessionEnv::base(
        cfg.ime.is_some() && policy.ime_enabled,
        &policy.ime_engine,
        cfg.settings_bin.as_deref(),
    );
    if cfg.start_locked {
        session_env.set_start_locked(true);
    }
    if cfg.handoff_entrance {
        session_env.set_handoff_entrance(true);
    }

    let (mut compositor, comp_ready) = start_compositor(&cfg, &policy, &session_env).await?;
    session_env.set_compositor_ready(&comp_ready.wayland_display, &comp_ready.ipc_socket);
    if std::env::var_os("DISPLAY").is_none() && xwayland_satellite_available() {
        session_env.set_xwayland_display(":0");
    }

    if cfg.propagate_dbus_env {
        env::propagate_activation_environment(&session_env, cfg.allow_systemd_env_update).await;
    }

    let services_restarts = Arc::new(AtomicU32::new(0));
    let shell_restarts = Arc::new(AtomicU32::new(0));
    let ime_restarts = Arc::new(AtomicU32::new(0));

    let (services_shutdown_tx, services_shutdown_rx) = watch::channel(false);
    let (workers_shutdown_tx, workers_shutdown_rx) = watch::channel(false);

    let services_handle = match cfg.services.clone() {
        Some(spec) => {
            match start_and_supervise_services(
                spec,
                &cfg,
                &comp_ready,
                &session_env,
                services_shutdown_rx,
                Arc::clone(&services_restarts),
            )
            .await
            {
                Ok(handle) => Some(handle),
                Err(err) => {
                    terminate_child(&mut compositor, "veyra-compositor", cfg.shutdown_grace).await;
                    return Err(err);
                }
            }
        }
        None => None,
    };

    let (ime_tx, ime_rx) = watch::channel(ImeDesiredState {
        enabled: policy.ime_enabled,
        engine: policy.ime_engine.clone(),
    });
    let ime_watcher_handle = if cfg.services.is_some() && cfg.ime.is_some() {
        Some(config_probe::spawn_ime_config_watcher(
            cfg.dbus_address.clone(),
            ime_tx,
            workers_shutdown_rx.clone(),
        ))
    } else {
        None
    };

    let shell_handle = cfg.shell.clone().map(|spec| {
        spawn_simple_supervisor(
            "veyra-shell".to_string(),
            spec,
            session_env.clone(),
            cfg.dbus_address.clone(),
            cfg.restart_policy.clone(),
            cfg.shutdown_grace,
            workers_shutdown_rx.clone(),
            Arc::clone(&shell_restarts),
        )
    });

    let ime_handle = cfg.ime.clone().map(|spec| {
        spawn_ime_supervisor(
            spec,
            session_env.clone(),
            cfg.dbus_address.clone(),
            cfg.restart_policy.clone(),
            cfg.shutdown_grace,
            ime_rx,
            workers_shutdown_rx.clone(),
            Arc::clone(&ime_restarts),
        )
    });

    let mut autostart_children = if cfg.enable_autostart {
        let dirs = cfg
            .autostart_dirs
            .clone()
            .unwrap_or_else(autostart::default_autostart_dirs);
        let entries = autostart::discover_autostart_entries(&dirs, "Veyra", cfg.ime.is_some());
        spawn_autostart_entries(&entries, &session_env, cfg.dbus_address.as_deref())
    } else {
        Vec::new()
    };

    readiness::notify_systemd(&format!(
        "READY=1\nSTATUS=Veyra session active ({})\nMAINPID={}\n",
        comp_ready.wayland_display,
        std::process::id()
    ));
    info!(
        wayland_display = %comp_ready.wayland_display,
        ipc_socket = %comp_ready.ipc_socket.display(),
        "Veyra session ready"
    );

    let (compositor_exited, compositor_exit_code, shutdown_reason) =
        wait_for_session_end(&mut compositor).await;

    info!(%shutdown_reason, "Beginning ordered Veyra session teardown");
    readiness::notify_systemd("STOPPING=1\nSTATUS=Shutting down Veyra session\n");

    // Reverse dependency teardown Phase A: autostart clients, shell, IME, D-Bus watcher.
    for (name, child) in &mut autostart_children {
        terminate_child(child, name, cfg.shutdown_grace).await;
    }
    let _ = workers_shutdown_tx.send(true);

    if let Some(handle) = shell_handle {
        let _ = handle.await;
    }
    if let Some(handle) = ime_handle {
        let _ = handle.await;
    }
    if let Some(handle) = ime_watcher_handle {
        let _ = handle.await;
    }

    // Reverse dependency teardown Phase B: veyra-services.
    let _ = services_shutdown_tx.send(true);
    if let Some(handle) = services_handle {
        let _ = handle.await;
    }

    // Reverse dependency teardown Phase C: veyra-compositor if still running.
    if !compositor_exited {
        terminate_child(
            &mut compositor,
            "veyra-compositor",
            cfg.shutdown_grace.max(Duration::from_secs(5)),
        )
        .await;
    }

    if cfg.propagate_dbus_env {
        env::stop_graphical_session_target(cfg.allow_systemd_env_update).await;
    }

    Ok(SessionOutcome {
        compositor_exit_code,
        shutdown_reason,
        services_restarts: services_restarts.load(Ordering::Relaxed),
        shell_restarts: shell_restarts.load(Ordering::Relaxed),
        ime_restarts: ime_restarts.load(Ordering::Relaxed),
        wayland_display: comp_ready.wayland_display,
        ipc_socket: comp_ready.ipc_socket,
    })
}

async fn resolve_bootstrap_policy(cfg: &SessionConfig) -> BootstrapPolicy {
    if cfg.skip_config_probe {
        return BootstrapPolicy::default();
    }
    let Some(services) = &cfg.services else {
        return BootstrapPolicy::default();
    };

    match config_probe::probe_bootstrap_policy(
        &services.program,
        cfg.config_path.as_deref(),
        Duration::from_secs(5),
    )
    .await
    {
        Ok(policy) => {
            info!(
                scale = policy.default_scale,
                prism_mode = %policy.default_prism_mode,
                ime_enabled = policy.ime_enabled,
                ime_engine = %policy.ime_engine,
                "Loaded bootstrap policy from veyra-services"
            );
            policy
        }
        Err(err) => {
            warn!(
                ?err,
                "Bootstrap config probe failed; falling back to defaults"
            );
            BootstrapPolicy::default()
        }
    }
}

async fn start_compositor(
    cfg: &SessionConfig,
    policy: &BootstrapPolicy,
    session_env: &SessionEnv,
) -> anyhow::Result<(Child, CompositorReadiness)> {
    let mut ready_pipe = ReadyPipe::new().context("create compositor readiness pipe")?;
    let mut cmd = Command::new(&cfg.compositor.program);
    cmd.args(&cfg.compositor.args);
    cmd.arg("--ready-fd").arg(CHILD_READY_FD.to_string());

    if cfg.pass_policy_to_compositor {
        if !cfg.scale_overridden {
            cmd.arg("--scale").arg(policy.default_scale.to_string());
        }
        if !cfg.prism_mode_overridden {
            cmd.arg("--prism-mode").arg(&policy.default_prism_mode);
        }
    }
    cmd.args(&cfg.compositor_extra_args);

    session_env.apply_to_command(&mut cmd);
    if let Some(addr) = &cfg.dbus_address {
        cmd.env("DBUS_SESSION_BUS_ADDRESS", addr);
    }
    cmd.stdin(Stdio::null());
    ready_pipe.configure_child(&mut cmd, CHILD_READY_FD)?;

    let mut compositor = cmd.spawn().with_context(|| {
        format!(
            "failed spawning compositor '{}'",
            cfg.compositor.program.display()
        )
    })?;
    ready_pipe.close_write_end();

    let kv = tokio::select! {
        res = ready_pipe.read_kv_until_eof(cfg.ready_timeout) => {
            match res {
                Ok(kv) => kv,
                Err(err) => {
                    terminate_child(&mut compositor, "veyra-compositor", cfg.shutdown_grace).await;
                    return Err(err);
                }
            }
        }
        status = compositor.wait() => {
            let status = status.context("failed waiting for exiting compositor")?;
            anyhow::bail!("veyra-compositor exited before signaling readiness ({status})");
        }
    };

    match CompositorReadiness::parse(&kv) {
        Ok(ready) => Ok((compositor, ready)),
        Err(err) => {
            terminate_child(&mut compositor, "veyra-compositor", cfg.shutdown_grace).await;
            Err(err)
        }
    }
}

async fn start_and_supervise_services(
    spec: CommandSpec,
    cfg: &SessionConfig,
    comp_ready: &CompositorReadiness,
    session_env: &SessionEnv,
    mut shutdown_rx: watch::Receiver<bool>,
    restart_counter: Arc<AtomicU32>,
) -> anyhow::Result<JoinHandle<()>> {
    let mut ready_pipe = ReadyPipe::new().context("create services readiness pipe")?;
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args);
    cmd.arg("--ready-fd").arg(CHILD_READY_FD.to_string());
    cmd.arg("--ipc-socket").arg(&comp_ready.ipc_socket);
    if let Some(cfg_path) = &cfg.config_path {
        cmd.arg("--config").arg(cfg_path);
    }
    session_env.apply_to_command(&mut cmd);
    if let Some(addr) = &cfg.dbus_address {
        cmd.env("DBUS_SESSION_BUS_ADDRESS", addr);
    }
    cmd.stdin(Stdio::null());
    ready_pipe.configure_child(&mut cmd, CHILD_READY_FD)?;

    let mut child = cmd.spawn().with_context(|| {
        format!(
            "failed spawning veyra-services '{}'",
            spec.program.display()
        )
    })?;
    ready_pipe.close_write_end();

    let kv = tokio::select! {
        res = ready_pipe.read_kv_until_eof(cfg.ready_timeout) => res?,
        status = child.wait() => {
            let status = status.context("failed waiting for exiting veyra-services")?;
            anyhow::bail!("veyra-services exited before signaling readiness ({status})");
        }
    };
    let srv_ready = ServicesReadiness::parse(&kv)?;
    info!(config = %srv_ready.config_path.display(), "veyra-services signaled readiness");

    let mut tracker = RestartTracker::new(cfg.restart_policy.clone());
    let mut child_started_at = Instant::now();
    let ipc_socket = comp_ready.ipc_socket.clone();
    let cfg_path = cfg.config_path.clone();
    let env_clone = session_env.clone();
    let dbus_address = cfg.dbus_address.clone();
    let shutdown_grace = cfg.shutdown_grace;

    let handle = tokio::spawn(async move {
        let mut current = child;
        loop {
            let exit_status = tokio::select! {
                res = shutdown_rx.changed() => {
                    if res.is_err() || *shutdown_rx.borrow() {
                        terminate_child(&mut current, "veyra-services", shutdown_grace).await;
                        return;
                    }
                    continue;
                }
                status = current.wait() => status,
            };

            if *shutdown_rx.borrow() {
                return;
            }

            let uptime = child_started_at.elapsed();
            warn!(?exit_status, ?uptime, "veyra-services exited unexpectedly");

            match tracker.record_exit(uptime, Instant::now()) {
                RestartDecision::GiveUp { quick_restarts } => {
                    error!(
                        quick_restarts,
                        "veyra-services hit crash-loop circuit breaker; stopping supervision"
                    );
                    return;
                }
                RestartDecision::RestartAfter(delay) => {
                    tokio::select! {
                        _ = sleep(delay) => {}
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                return;
                            }
                        }
                    }
                    if *shutdown_rx.borrow() {
                        return;
                    }

                    let mut next_cmd = Command::new(&spec.program);
                    next_cmd.args(&spec.args);
                    next_cmd.arg("--ipc-socket").arg(&ipc_socket);
                    if let Some(path) = &cfg_path {
                        next_cmd.arg("--config").arg(path);
                    }
                    env_clone.apply_to_command(&mut next_cmd);
                    if let Some(addr) = &dbus_address {
                        next_cmd.env("DBUS_SESSION_BUS_ADDRESS", addr);
                    }
                    next_cmd.stdin(Stdio::null());

                    match next_cmd.spawn() {
                        Ok(next_child) => {
                            restart_counter.fetch_add(1, Ordering::Relaxed);
                            child_started_at = Instant::now();
                            current = next_child;
                            info!("Restarted veyra-services cleanly");
                        }
                        Err(err) => {
                            error!(?err, "Failed restarting veyra-services");
                            return;
                        }
                    }
                }
            }
        }
    });

    Ok(handle)
}

#[allow(clippy::too_many_arguments)]
fn spawn_simple_supervisor(
    name: String,
    spec: CommandSpec,
    session_env: SessionEnv,
    dbus_address: Option<String>,
    policy: RestartPolicy,
    shutdown_grace: Duration,
    mut shutdown_rx: watch::Receiver<bool>,
    restart_counter: Arc<AtomicU32>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tracker = RestartTracker::new(policy);
        let mut first = true;

        loop {
            if *shutdown_rx.borrow() {
                return;
            }

            let mut cmd = Command::new(&spec.program);
            cmd.args(&spec.args);
            session_env.apply_to_command(&mut cmd);
            if !first {
                cmd.env_remove("VEYRA_START_LOCKED");
                cmd.env_remove("VEYRA_HANDOFF_ENTRANCE");
            }
            if let Some(addr) = &dbus_address {
                cmd.env("DBUS_SESSION_BUS_ADDRESS", addr);
            }
            cmd.stdin(Stdio::null());

            let started_at = Instant::now();
            let mut child = match cmd.spawn() {
                Ok(c) => {
                    if !first {
                        restart_counter.fetch_add(1, Ordering::Relaxed);
                        info!(process = %name, "Restarted supervised component");
                    }
                    first = false;
                    c
                }
                Err(err) => {
                    error!(process = %name, ?err, "Failed spawning supervised component");
                    return;
                }
            };

            let exit_status = tokio::select! {
                res = shutdown_rx.changed() => {
                    if res.is_err() || *shutdown_rx.borrow() {
                        terminate_child(&mut child, &name, shutdown_grace).await;
                        return;
                    }
                    continue;
                }
                status = child.wait() => status,
            };

            if *shutdown_rx.borrow() {
                return;
            }

            let uptime = started_at.elapsed();
            warn!(process = %name, ?exit_status, ?uptime, "Supervised component exited unexpectedly");

            match tracker.record_exit(uptime, Instant::now()) {
                RestartDecision::GiveUp { quick_restarts } => {
                    error!(
                        process = %name,
                        quick_restarts,
                        "Supervised component hit crash-loop circuit breaker"
                    );
                    return;
                }
                RestartDecision::RestartAfter(delay) => {
                    tokio::select! {
                        _ = sleep(delay) => {}
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                return;
                            }
                        }
                    }
                }
            }
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn spawn_ime_supervisor(
    spec: CommandSpec,
    session_env: SessionEnv,
    dbus_address: Option<String>,
    policy: RestartPolicy,
    shutdown_grace: Duration,
    mut ime_rx: watch::Receiver<ImeDesiredState>,
    mut shutdown_rx: watch::Receiver<bool>,
    restart_counter: Arc<AtomicU32>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tracker = RestartTracker::new(policy);
        let mut spawned_once = false;

        loop {
            if *shutdown_rx.borrow() {
                return;
            }

            let should_run = {
                let state = ime_rx.borrow();
                state.enabled && state.engine == "fcitx5"
            };

            if !should_run {
                tokio::select! {
                    res = shutdown_rx.changed() => {
                        if res.is_err() || *shutdown_rx.borrow() {
                            return;
                        }
                    }
                    res = ime_rx.changed() => {
                        if res.is_err() {
                            return;
                        }
                    }
                }
                continue;
            }

            let mut cmd = Command::new(&spec.program);
            cmd.args(&spec.args);
            let mut runtime_env = session_env.clone();
            runtime_env.ime_fcitx5_active = true;
            runtime_env
                .vars
                .insert("XMODIFIERS".to_string(), "@im=fcitx".to_string());
            runtime_env.vars.insert(
                "QT_IM_MODULES".to_string(),
                "wayland;fcitx;ibus".to_string(),
            );
            runtime_env.apply_to_command(&mut cmd);
            if let Some(addr) = &dbus_address {
                cmd.env("DBUS_SESSION_BUS_ADDRESS", addr);
            }
            cmd.stdin(Stdio::null());

            let started_at = Instant::now();
            let mut child = match cmd.spawn() {
                Ok(c) => {
                    if spawned_once {
                        restart_counter.fetch_add(1, Ordering::Relaxed);
                        info!("Restarted fcitx5 IME daemon");
                    } else {
                        info!("Started supervised fcitx5 IME daemon");
                    }
                    spawned_once = true;
                    c
                }
                Err(err) => {
                    error!(?err, "Failed spawning fcitx5 IME daemon");
                    return;
                }
            };

            loop {
                tokio::select! {
                    res = shutdown_rx.changed() => {
                        if res.is_err() || *shutdown_rx.borrow() {
                            terminate_child(&mut child, "fcitx5", shutdown_grace).await;
                            return;
                        }
                    }
                    res = ime_rx.changed() => {
                        if res.is_err() {
                            terminate_child(&mut child, "fcitx5", shutdown_grace).await;
                            return;
                        }
                        let still_enabled = {
                            let s = ime_rx.borrow();
                            s.enabled && s.engine == "fcitx5"
                        };
                        if !still_enabled {
                            info!("Stopping fcitx5 because config disabled IME");
                            terminate_child(&mut child, "fcitx5", shutdown_grace).await;
                            spawned_once = false;
                            break;
                        }
                    }
                    status = child.wait() => {
                        if *shutdown_rx.borrow() {
                            return;
                        }
                        let still_enabled = {
                            let s = ime_rx.borrow();
                            s.enabled && s.engine == "fcitx5"
                        };
                        if !still_enabled {
                            break;
                        }
                        let uptime = started_at.elapsed();
                        warn!(?status, ?uptime, "fcitx5 exited unexpectedly");
                        match tracker.record_exit(uptime, Instant::now()) {
                            RestartDecision::GiveUp { quick_restarts } => {
                                error!(quick_restarts, "fcitx5 hit crash-loop circuit breaker");
                                return;
                            }
                            RestartDecision::RestartAfter(delay) => {
                                tokio::select! {
                                    _ = sleep(delay) => {}
                                    _ = shutdown_rx.changed() => return,
                                    _ = ime_rx.changed() => {}
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
    })
}

fn spawn_autostart_entries(
    entries: &[AutostartEntry],
    session_env: &SessionEnv,
    dbus_address: Option<&str>,
) -> Vec<(String, Child)> {
    let mut children = Vec::new();
    for entry in entries {
        let mut cmd = Command::new(&entry.program);
        cmd.args(&entry.args);
        session_env.apply_to_command(&mut cmd);
        if let Some(addr) = dbus_address {
            cmd.env("DBUS_SESSION_BUS_ADDRESS", addr);
        }
        cmd.stdin(Stdio::null());
        match cmd.spawn() {
            Ok(child) => {
                info!(desktop_id = %entry.desktop_id, program = %entry.program, "Launched XDG autostart entry");
                children.push((entry.desktop_id.clone(), child));
            }
            Err(err) => {
                warn!(desktop_id = %entry.desktop_id, ?err, "Failed launching XDG autostart entry");
            }
        }
    }
    children
}

async fn wait_for_session_end(compositor: &mut Child) -> (bool, i32, String) {
    let mut sigterm = signal(SignalKind::terminate()).ok();
    let mut sighup = signal(SignalKind::hangup()).ok();

    tokio::select! {
        status = compositor.wait() => {
            match status {
                Ok(st) => (true, st.code().unwrap_or(0), format!("veyra-compositor exited ({st})")),
                Err(err) => (true, 1, format!("error waiting for veyra-compositor: {err}")),
            }
        }
        _ = tokio::signal::ctrl_c() => {
            (false, 0, "received SIGINT".to_string())
        }
        _ = async {
            if let Some(s) = sigterm.as_mut() {
                let _ = s.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {
            (false, 0, "received SIGTERM".to_string())
        }
        _ = async {
            if let Some(s) = sighup.as_mut() {
                let _ = s.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {
            (false, 0, "received SIGHUP".to_string())
        }
    }
}

fn xwayland_satellite_available() -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join("xwayland-satellite").is_file())
}
