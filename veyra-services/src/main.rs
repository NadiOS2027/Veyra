//! `veyra-services` daemon and unified configuration CLI (`org.veyra.Services1`).

use std::path::PathBuf;

use clap::{ArgAction, Parser};
use serde_json::json;
use tokio::signal;
use tracing::{debug, info, warn};
use tracing_subscriber::EnvFilter;
use veyra_services::{
    adapters, bluetooth, compositor_bridge, config, dbus, readiness,
    state::{ServiceEvent, ServiceState},
    watcher,
};
use zbus::Connection;

#[derive(Debug, Parser)]
#[command(
    name = "veyra-services",
    version = option_env!("NADI_UNIFIED_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
    about = "Veyra Desktop authoritative configuration authority and system adapter daemon"
)]
struct Cli {
    /// Override unified TOML configuration path (default: $XDG_CONFIG_HOME/veyra/config.toml)
    #[arg(long)]
    config: Option<PathBuf>,

    /// Override read-only factory baseline TOML path (default: /etc/veyra/defaults.toml)
    #[arg(long)]
    defaults: Option<PathBuf>,

    /// Explicit veyra-compositor IPC v1 Unix socket path
    #[arg(long)]
    ipc_socket: Option<PathBuf>,

    /// File descriptor to write readiness payload to once initialized
    #[arg(long)]
    ready_fd: Option<i32>,

    /// Run daemon without claiming org.veyra.Services1 on the session D-Bus
    #[arg(long, action = ArgAction::SetTrue)]
    no_dbus: bool,

    /// Print the validated unified configuration as JSON and exit
    #[arg(long, action = ArgAction::SetTrue)]
    print_config: bool,

    /// Validate the unified configuration TOML file and exit
    #[arg(long, action = ArgAction::SetTrue)]
    validate: bool,

    /// Read one dot-path key as JSON and exit (e.g. appearance.color_scheme)
    #[arg(long, value_name = "KEY")]
    get: Option<String>,

    /// Set one dot-path key with a JSON value and persist atomically (e.g. --set appearance.color_scheme '"light"')
    #[arg(long, num_args = 2, value_names = ["KEY", "VALUE_JSON"])]
    set: Option<Vec<String>>,

    /// Query non-blocking system hardware/desktop snapshot as JSON and exit
    #[arg(long, action = ArgAction::SetTrue)]
    system_snapshot: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("veyra_services=info,zbus=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let cli = Cli::parse();
    let config_path = cli.config.unwrap_or_else(config::default_config_path);
    let baseline_path = cli.defaults.unwrap_or_else(config::default_baseline_path);

    if cli.system_snapshot {
        let snap = adapters::collect_system_snapshot().await;
        println!("{}", serde_json::to_string_pretty(&snap)?);
        return Ok(());
    }

    if cli.validate {
        let (cfg, _) =
            config::VeyraConfig::load_with_baseline(&config_path, Some(&baseline_path))?;
        cfg.validate()?;
        println!(
            "{}",
            json!({ "ok": true, "config_path": config_path.display().to_string(), "schema_version": cfg.schema_version })
        );
        return Ok(());
    }

    let state = ServiceState::load_or_create_with_baseline(
        config_path.clone(),
        Some(baseline_path),
    )?;

    if cli.print_config {
        let guard = state.inner.read().await;
        println!("{}", serde_json::to_string_pretty(&guard.applied_config)?);
        return Ok(());
    }

    if let Some(key) = cli.get {
        let guard = state.inner.read().await;
        let val = guard.applied_config.get_value_json(&key)?;
        println!("{}", serde_json::to_string_pretty(&val)?);
        return Ok(());
    }

    if let Some(args) = cli.set {
        let key = &args[0];
        let val_json = &args[1];
        let (changed_keys, updated) = state.set_value_and_persist(key, val_json).await?;
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": true,
                "config_path": config_path.display().to_string(),
                "changed_keys": changed_keys,
                "config": updated,
            }))?
        );
        return Ok(());
    }

    let mut _dbus_conn: Option<Connection> = None;
    let mut dbus_signal_handle = None;
    if !cli.no_dbus {
        match Connection::session().await {
            Ok(conn) => match dbus::serve_on_connection(&conn, state.clone()).await {
                Ok(handle) => {
                    info!(
                        bus = dbus::DBUS_BUS_NAME,
                        config = %config_path.display(),
                        "Registered org.veyra.Services1 on session D-Bus"
                    );
                    _dbus_conn = Some(conn);
                    dbus_signal_handle = Some(handle);
                }
                Err(err) => {
                    warn!(?err, "Failed serving org.veyra.Services1 on session bus");
                }
            },
            Err(err) => {
                warn!(?err, "Session D-Bus unavailable; running without D-Bus");
            }
        }
    }

    let watcher_handle = watcher::spawn_config_watcher(state.clone());
    let bridge_handle = compositor_bridge::spawn_compositor_bridge(state.clone(), cli.ipc_socket);
    let bt_handle = if !cli.no_dbus {
        Some(bluetooth::spawn_bluetooth_supervisor(state.clone()))
    } else {
        None
    };

    let (initial_power_profile, initial_appearance, initial_config) = {
        let guard = state.inner.read().await;
        (
            guard.applied_config.power.power_profile.clone(),
            guard.applied_config.appearance.clone(),
            guard.applied_config.clone(),
        )
    };
    let mut events_rx = state.events_tx.subscribe();
    let power_handle = tokio::spawn(async move {
        if let Err(err) = adapters::apply_power_profile(&initial_power_profile).await {
            warn!(profile = %initial_power_profile, %err, "Initial power_profile sync skipped or failed");
        }
        loop {
            match events_rx.recv().await {
                Ok(ServiceEvent::ConfigChanged {
                    changed_keys,
                    config,
                }) => {
                    if changed_keys.iter().any(|k| k == "power.power_profile") {
                        let profile = config.power.power_profile.clone();
                        if let Err(err) = adapters::apply_power_profile(&profile).await {
                            warn!(%profile, %err, "Failed applying power.power_profile via powerprofilesctl");
                        }
                    }
                }
                Ok(ServiceEvent::EffectiveStateChanged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    let appearance_state = state.clone();
    let mut appearance_events = state.events_tx.subscribe();
    let appearance_handle = tokio::spawn(async move {
        let initial_cursor_theme = compositor_bridge::select_material_bibata_theme(
            &initial_appearance.accent_color,
            &initial_appearance.color_scheme,
        );
        let initial_scale = adapters::effective_desktop_scale(&initial_config);
        if let Err(err) = adapters::sync_desktop_theme_and_xwayland(
            &initial_appearance.color_scheme,
            initial_cursor_theme,
            24,
            initial_scale,
        )
        .await
        {
            debug!(theme = initial_cursor_theme, %err, "Initial desktop/XWayland theme sync skipped");
        }
        let mut last_evaluated_target: Option<&'static str> = None;
        if initial_appearance.auto_color_scheme_schedule
            && let (Some(now_min), Some(light_min), Some(dark_min)) = (
                adapters::current_local_minute().await,
                config::parse_hhmm(&initial_appearance.light_mode_start),
                config::parse_hhmm(&initial_appearance.dark_mode_start),
            )
        {
            let desired = config::desired_color_scheme_for_minute(now_min, light_min, dark_min);
            last_evaluated_target = Some(desired);
            if initial_appearance.color_scheme != desired {
                let _ = appearance_state
                    .set_value_and_persist(
                        "appearance.color_scheme",
                        &serde_json::json!(desired).to_string(),
                    )
                    .await;
            }
        }

        let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    let app_cfg = {
                        let guard = appearance_state.inner.read().await;
                        guard.applied_config.appearance.clone()
                    };
                    if !app_cfg.auto_color_scheme_schedule {
                        last_evaluated_target = None;
                        continue;
                    }
                    if let (Some(now_min), Some(light_min), Some(dark_min)) = (
                        adapters::current_local_minute().await,
                        config::parse_hhmm(&app_cfg.light_mode_start),
                        config::parse_hhmm(&app_cfg.dark_mode_start),
                    ) {
                        let desired = config::desired_color_scheme_for_minute(now_min, light_min, dark_min);
                        if last_evaluated_target != Some(desired) {
                            last_evaluated_target = Some(desired);
                            if app_cfg.color_scheme != desired {
                                let _ = appearance_state
                                    .set_value_and_persist(
                                        "appearance.color_scheme",
                                        &serde_json::json!(desired).to_string(),
                                    )
                                    .await;
                            }
                        }
                    }
                }
                ev = appearance_events.recv() => {
                    match ev {
                        Ok(ServiceEvent::ConfigChanged { changed_keys, config }) => {
                            if changed_keys.iter().any(|k| {
                                k == "appearance.color_scheme"
                                    || k == "appearance.accent_color"
                                    || k == "display.default_scale"
                                    || k.starts_with("display.outputs.")
                            }) {
                                let next_cursor = compositor_bridge::select_material_bibata_theme(
                                    &config.appearance.accent_color,
                                    &config.appearance.color_scheme,
                                );
                                let next_scale = adapters::effective_desktop_scale(&config);
                                if let Err(err) = adapters::sync_desktop_theme_and_xwayland(
                                    &config.appearance.color_scheme,
                                    next_cursor,
                                    24,
                                    next_scale,
                                )
                                .await
                                {
                                    debug!(theme = next_cursor, %err, "Desktop/XWayland theme sync skipped");
                                }
                            }
                            if changed_keys.iter().any(|k| {
                                k == "appearance.auto_color_scheme_schedule"
                                    || k == "appearance.light_mode_start"
                                    || k == "appearance.dark_mode_start"
                            }) {
                                if !config.appearance.auto_color_scheme_schedule {
                                    last_evaluated_target = None;
                                } else if let (Some(now_min), Some(light_min), Some(dark_min)) = (
                                    adapters::current_local_minute().await,
                                    config::parse_hhmm(&config.appearance.light_mode_start),
                                    config::parse_hhmm(&config.appearance.dark_mode_start),
                                ) {
                                    let desired = config::desired_color_scheme_for_minute(now_min, light_min, dark_min);
                                    last_evaluated_target = Some(desired);
                                    if config.appearance.color_scheme != desired {
                                        let _ = appearance_state
                                            .set_value_and_persist(
                                                "appearance.color_scheme",
                                                &serde_json::json!(desired).to_string(),
                                            )
                                            .await;
                                    }
                                }
                            }
                        }
                        Ok(ServiceEvent::EffectiveStateChanged(_)) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    readiness::notify_ready(&config_path, cli.ready_fd);
    info!(config = %config_path.display(), "veyra-services ready");

    wait_for_shutdown_signal().await;
    info!("Shutting down veyra-services cleanly");

    watcher_handle.abort();
    bridge_handle.abort();
    if let Some(h) = bt_handle {
        h.abort();
    }
    power_handle.abort();
    appearance_handle.abort();
    if let Some(h) = dbus_signal_handle {
        h.abort();
    }
    Ok(())
}

async fn wait_for_shutdown_signal() {
    let mut sigterm = signal::unix::signal(signal::unix::SignalKind::terminate()).ok();
    tokio::select! {
        _ = signal::ctrl_c() => {}
        _ = async {
            if let Some(ref mut s) = sigterm {
                s.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {}
    }
}
