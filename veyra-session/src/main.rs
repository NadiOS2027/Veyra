//! Binary entrypoint for `veyra-session` (readiness-orchestrated Veyra Wayland session).

use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use clap::{ArgAction, Parser};
use serde_json::json;
use tracing_subscriber::EnvFilter;
use veyra_session::{
    config_probe::{self, BootstrapPolicy},
    env::SessionEnv,
    process::RestartPolicy,
    supervisor::{CommandSpec, SessionConfig, run_session},
};

#[derive(Debug, Parser)]
#[command(
    name = "veyra-session",
    version = option_env!("NADI_UNIFIED_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
    about = "Veyra Desktop readiness-driven Wayland session orchestrator and daemon supervisor"
)]
struct Cli {
    /// Override veyra-compositor executable path
    #[arg(long)]
    compositor_bin: Option<PathBuf>,

    /// Override veyra-services executable path
    #[arg(long)]
    services_bin: Option<PathBuf>,

    /// Override veyra-shell launcher script or executable path
    #[arg(long)]
    shell_bin: Option<PathBuf>,

    /// Override veyra-settings executable path exported via VEYRA_SETTINGS_BIN
    #[arg(long)]
    settings_bin: Option<PathBuf>,

    /// Override fcitx5 IME executable path
    #[arg(long)]
    ime_bin: Option<PathBuf>,

    /// Override unified TOML configuration path passed to veyra-services
    #[arg(long)]
    config: Option<PathBuf>,

    /// Forward --backend <auto|winit|drm> to veyra-compositor
    #[arg(long)]
    backend: Option<String>,

    /// Forward --drm-device <path> to veyra-compositor
    #[arg(long)]
    drm_device: Option<PathBuf>,

    /// Forward --socket-name <name> to veyra-compositor
    #[arg(long)]
    socket_name: Option<String>,

    /// Override display scale passed to veyra-compositor
    #[arg(long)]
    scale: Option<String>,

    /// Override Prism mode passed to veyra-compositor
    #[arg(long)]
    prism_mode: Option<String>,

    /// Override explicit render scale passed to veyra-compositor
    #[arg(long)]
    render_scale: Option<i32>,

    /// Forward --disable-hw-cursor to veyra-compositor
    #[arg(long, action = ArgAction::SetTrue)]
    disable_hw_cursor: bool,

    /// Forward --disable-dmabuf to veyra-compositor
    #[arg(long, action = ArgAction::SetTrue)]
    disable_dmabuf: bool,

    /// Disable launching veyra-shell
    #[arg(long, action = ArgAction::SetTrue)]
    no_shell: bool,

    /// Disable supervised fcitx5 IME startup
    #[arg(long, action = ArgAction::SetTrue)]
    no_ime: bool,

    /// Disable XDG Autostart entries
    #[arg(long, action = ArgAction::SetTrue)]
    no_autostart: bool,

    /// Start compositor locked and expose VEYRA_START_LOCKED=1 to veyra-shell greeter
    #[arg(long, action = ArgAction::SetTrue)]
    start_locked: bool,

    /// Forward --handoff-socket <path> to veyra-compositor and enable VEYRA_HANDOFF_ENTRANCE=1
    #[arg(long)]
    handoff_socket: Option<PathBuf>,

    /// Startup readiness timeout in seconds
    #[arg(long, default_value_t = 15)]
    ready_timeout_secs: u64,

    /// Print resolved binary paths, bootstrap policy, and session env as JSON and exit
    #[arg(long, action = ArgAction::SetTrue)]
    dry_run_env: bool,
}

fn find_repo_root() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    for ancestor in exe.ancestors() {
        if ancestor.join("PLAN.md").is_file() && ancestor.join("veyra-compositor").is_dir() {
            return Some(ancestor.to_path_buf());
        }
    }
    let cwd = env::current_dir().ok()?;
    for ancestor in cwd.ancestors() {
        if ancestor.join("PLAN.md").is_file() && ancestor.join("veyra-compositor").is_dir() {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn resolve_on_path(bin: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn resolve_binary(
    explicit: Option<PathBuf>,
    repo_candidates: &[&str],
    fallback_cmd: &str,
) -> PathBuf {
    if let Some(p) = explicit {
        return p;
    }
    if let Some(root) = find_repo_root() {
        for rel in repo_candidates {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    resolve_on_path(fallback_cmd).unwrap_or_else(|| PathBuf::from(fallback_cmd))
}

fn resolve_optional_binary(
    explicit: Option<PathBuf>,
    repo_candidates: &[&str],
    fallback_cmd: &str,
) -> Option<PathBuf> {
    if explicit.is_some() {
        return explicit;
    }
    if let Some(root) = find_repo_root() {
        for rel in repo_candidates {
            let candidate = root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    resolve_on_path(fallback_cmd)
}

fn path_or_fallback_exists(path: &Path) -> bool {
    path.is_file() || resolve_on_path(&path.to_string_lossy()).is_some()
}

#[tokio::main]
async fn main() -> anyhow::Result<ExitCode> {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("veyra_session=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let cli = Cli::parse();

    let compositor_bin = resolve_binary(
        cli.compositor_bin,
        &[
            "veyra-compositor/target/release/veyra-compositor",
            "veyra-compositor/target/debug/veyra-compositor",
        ],
        "veyra-compositor",
    );
    let services_bin = resolve_binary(
        cli.services_bin,
        &[
            "veyra-services/target/release/veyra-services",
            "veyra-services/target/debug/veyra-services",
        ],
        "veyra-services",
    );
    let shell_bin = if cli.no_shell {
        None
    } else {
        Some(resolve_binary(
            cli.shell_bin,
            &["veyra-shell/run.sh"],
            "veyra-shell",
        ))
    };
    let settings_bin = resolve_optional_binary(
        cli.settings_bin,
        &["veyra-settings/build/veyra-settings"],
        "veyra-settings",
    );
    let ime_bin = if cli.no_ime {
        None
    } else if let Some(explicit) = cli.ime_bin {
        Some(explicit)
    } else {
        resolve_on_path("fcitx5")
    };

    let handoff_socket = cli
        .handoff_socket
        .or_else(|| env::var_os("VEYRA_HANDOFF_SOCKET").map(PathBuf::from));
    let handoff_entrance = handoff_socket.is_some()
        || matches!(
            env::var("VEYRA_HANDOFF_ENTRANCE").ok().as_deref(),
            Some("1" | "true" | "TRUE" | "yes")
        );

    if cli.dry_run_env {
        let policy = if path_or_fallback_exists(&services_bin) {
            config_probe::probe_bootstrap_policy(
                &services_bin,
                cli.config.as_deref(),
                Duration::from_secs(5),
            )
            .await
            .unwrap_or_default()
        } else {
            BootstrapPolicy::default()
        };
        let mut senv = SessionEnv::base(
            ime_bin.is_some() && policy.ime_enabled,
            &policy.ime_engine,
            settings_bin.as_deref(),
        );
        let start_locked = cli.start_locked
            || matches!(
                env::var("VEYRA_START_LOCKED").ok().as_deref(),
                Some("1" | "true" | "TRUE" | "yes")
            );
        senv.set_start_locked(start_locked);
        senv.set_handoff_entrance(handoff_entrance);
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "compositor_bin": compositor_bin,
                "services_bin": services_bin,
                "shell_bin": shell_bin,
                "settings_bin": settings_bin,
                "ime_bin": ime_bin,
                "bootstrap_policy": {
                    "default_scale": policy.default_scale,
                    "default_prism_mode": policy.default_prism_mode,
                    "ime_enabled": policy.ime_enabled,
                    "ime_engine": policy.ime_engine,
                },
                "env": senv.vars,
            }))?
        );
        return Ok(ExitCode::SUCCESS);
    }

    let mut comp_args = Vec::new();
    if let Some(backend) = cli.backend {
        comp_args.push("--backend".to_string());
        comp_args.push(backend);
    }
    if let Some(drm) = cli.drm_device {
        comp_args.push("--drm-device".to_string());
        comp_args.push(drm.display().to_string());
    }
    if let Some(sock) = cli.socket_name {
        comp_args.push("--socket-name".to_string());
        comp_args.push(sock);
    }
    let scale_overridden = cli.scale.is_some();
    if let Some(scale) = cli.scale {
        comp_args.push("--scale".to_string());
        comp_args.push(scale);
    }
    let prism_mode_overridden = cli.prism_mode.is_some();
    if let Some(mode) = cli.prism_mode {
        comp_args.push("--prism-mode".to_string());
        comp_args.push(mode);
    }
    if let Some(rs) = cli.render_scale {
        comp_args.push("--render-scale".to_string());
        comp_args.push(rs.to_string());
    }
    if cli.disable_hw_cursor {
        comp_args.push("--disable-hw-cursor".to_string());
    }
    if cli.disable_dmabuf {
        comp_args.push("--disable-dmabuf".to_string());
    }
    let start_locked = cli.start_locked
        || matches!(
            env::var("VEYRA_START_LOCKED").ok().as_deref(),
            Some("1" | "true" | "TRUE" | "yes")
        );
    if start_locked {
        comp_args.push("--start-locked".to_string());
    }
    if let Some(ref hs) = handoff_socket {
        comp_args.push("--handoff-socket".to_string());
        comp_args.push(hs.display().to_string());
    }

    let mut cfg = SessionConfig::new(CommandSpec {
        program: compositor_bin,
        args: Vec::new(),
    });
    cfg.services = Some(CommandSpec {
        program: services_bin,
        args: Vec::new(),
    });
    cfg.shell = shell_bin.map(|program| CommandSpec {
        program,
        args: Vec::new(),
    });
    cfg.ime = ime_bin.map(|program| CommandSpec {
        program,
        args: vec!["-D".to_string(), "-r".to_string()],
    });
    cfg.settings_bin = settings_bin;
    cfg.config_path = cli.config;
    cfg.compositor_extra_args = comp_args;
    cfg.scale_overridden = scale_overridden;
    cfg.prism_mode_overridden = prism_mode_overridden;
    cfg.pass_policy_to_compositor = true;
    cfg.enable_autostart = !cli.no_autostart;
    cfg.start_locked = start_locked;
    cfg.handoff_entrance = handoff_entrance;
    cfg.propagate_dbus_env = true;
    cfg.allow_systemd_env_update = true;
    cfg.ready_timeout = Duration::from_secs(cli.ready_timeout_secs.max(1));
    cfg.restart_policy = RestartPolicy::default();

    let outcome = run_session(cfg).await?;
    let code = u8::try_from(outcome.compositor_exit_code.clamp(0, 255)).unwrap_or(1);
    Ok(ExitCode::from(code))
}
