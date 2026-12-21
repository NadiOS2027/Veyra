//! Binary entrypoint for `veyra-compositor` (Phase 3 Prism + Flow nested/DRM compositor).

use std::{env, path::PathBuf, time::Duration};

use tracing_subscriber::EnvFilter;
use veyra_compositor::{
    backend::{drm::run_drm_compositor, winit::run_winit_compositor},
    handoff::{DEFAULT_HANDOFF_TIMEOUT_MS, HandoffConfig},
    prism::PrismMode,
    state::PrismConfig,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackendChoice {
    Auto,
    Winit,
    Drm,
}

fn print_help() {
    println!(
        "veyra-compositor (Phase 3 Prism + Flow Wayland compositor)\n\
         \n\
         USAGE:\n\
         \tveyra-compositor [OPTIONS] [--spawn <cmd> [args...]]\n\
         \n\
         OPTIONS:\n\
         \t--backend <mode>         auto | winit | drm (default: auto)\n\
         \t--drm-device <path>      Explicit DRM card node (e.g. /dev/dri/card1) for drm backend\n\
         \t--disable-hw-cursor      Disable KMS hardware cursor plane scanout on drm backend\n\
         \t--socket-name <name>     Bind a specific WAYLAND_DISPLAY socket name\n\
         \t--ready-fd <fd>          Write WAYLAND_DISPLAY and VEYRA_IPC_SOCKET to <fd> once ready\n\
         \t--scale <S|auto|host>    Requested UI scale (e.g. 1.0, 1.5, 2.0, 'auto', or 'host'; default: 1.0)\n\
         \t--prism-mode <mode>      auto | native-integer | native-fractional | supersample (default: auto)\n\
         \t--render-scale <R>       Explicit integer render multiplier R >= 1 for supersample mode\n\
         \t--probe-egl-wl-display   Probe optional EGL wl_display binding on startup (winit)\n\
         \t--disable-dmabuf         Disable zwp_linux_dmabuf_v1 global (SHM-only fallback)\n\
         \t--start-locked           Boot compositor in fail-closed session-locked state (implies --defer-first-flip on drm)\n\
         \t--defer-first-flip       Defer initial DRM KMS flip until a lock surface commits (or 2500ms timeout)\n\
         \t--greeter                Run in multi-user greeter mode (enables prepare_handoff IPC command)\n\
         \t--handoff-socket <path>  Unix socket path for Path 2 overlapping DRM handoff\n\
         \t--handoff-ready-fd <fd>  Pipe FD signaled with HANDOFF_READY once DRM master is released\n\
         \t--handoff-timeout-ms <ms> Bounded handoff hold/first-flip timeout in ms (default: 1500)\n\
         \t--num-lock               Enable Num Lock by default on startup\n\
         \t--no-num-lock            Disable Num Lock on startup\n\
         \t--spawn <cmd> ...        Spawn a client after compositor startup (consumes remaining args)\n\
         \t-V, --version            Print version information\n\
         \t-h, --help               Print this help message"
    );
}

fn parse_backend_choice(value: &str) -> anyhow::Result<BackendChoice> {
    match value {
        "auto" => Ok(BackendChoice::Auto),
        "winit" => Ok(BackendChoice::Winit),
        "drm" => Ok(BackendChoice::Drm),
        other => Err(anyhow::anyhow!(
            "invalid --backend '{other}'; expected auto, winit, or drm"
        )),
    }
}

fn parse_prism_mode(value: &str) -> anyhow::Result<PrismMode> {
    match value {
        "auto" => Ok(PrismMode::Auto),
        "native-integer" => Ok(PrismMode::NativeInteger),
        "native-fractional" => Ok(PrismMode::NativeFractional),
        "supersample" => Ok(PrismMode::Supersample),
        other => Err(anyhow::anyhow!(
            "invalid --prism-mode '{other}'; expected auto, native-integer, native-fractional, or supersample"
        )),
    }
}

fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("veyra_compositor=info,smithay=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let mut args = env::args().skip(1);
    let mut backend = BackendChoice::Auto;
    let mut drm_device: Option<PathBuf> = None;
    let mut socket_name: Option<String> = None;
    let mut ready_fd: Option<i32> = None;
    let mut probe_egl_wl_display = false;
    let mut enable_dmabuf = true;
    let mut enable_hw_cursor = true;
    let mut start_locked = false;
    let mut defer_first_flip = false;
    let mut handoff = HandoffConfig::default();
    let mut prism_config = PrismConfig::default();
    let mut num_lock_override: Option<bool> = None;
    let mut spawn_cmd: Vec<String> = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "-V" | "--version" => {
                println!(
                    "veyra-compositor {}",
                    option_env!("NADI_UNIFIED_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
                );
                return Ok(());
            }
            "--backend" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--backend requires a value"))?;
                backend = parse_backend_choice(&value)?;
            }
            "--drm-device" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--drm-device requires a value"))?;
                drm_device = Some(PathBuf::from(value));
            }
            "--socket-name" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--socket-name requires a value"))?;
                socket_name = Some(value);
            }
            "--ready-fd" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--ready-fd requires a value"))?;
                let parsed: i32 = value
                    .parse()
                    .map_err(|_| anyhow::anyhow!("invalid --ready-fd '{value}'"))?;
                if parsed < 0 {
                    return Err(anyhow::anyhow!("--ready-fd must be >= 0"));
                }
                ready_fd = Some(parsed);
            }
            "--scale" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--scale requires a value"))?;
                if value == "auto" {
                    prism_config.auto_scale = true;
                    prism_config.requested_scale = None;
                } else if value == "host" {
                    prism_config.auto_scale = false;
                    prism_config.requested_scale = None;
                } else {
                    let parsed: f64 = value
                        .parse()
                        .map_err(|_| anyhow::anyhow!("invalid --scale '{value}'"))?;
                    if !parsed.is_finite() || parsed <= 0.0 {
                        return Err(anyhow::anyhow!("--scale must be finite and > 0"));
                    }
                    prism_config.auto_scale = false;
                    prism_config.requested_scale = Some(parsed);
                }
            }
            "--prism-mode" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--prism-mode requires a value"))?;
                prism_config.requested_mode = parse_prism_mode(&value)?;
            }
            "--render-scale" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--render-scale requires a value"))?;
                let parsed: i32 = value
                    .parse()
                    .map_err(|_| anyhow::anyhow!("invalid --render-scale '{value}'"))?;
                if parsed < 1 {
                    return Err(anyhow::anyhow!("--render-scale must be >= 1"));
                }
                prism_config.explicit_render_scale = Some(parsed);
            }
            "--probe-egl-wl-display" => {
                probe_egl_wl_display = true;
            }
            "--disable-dmabuf" => {
                enable_dmabuf = false;
            }
            "--disable-hw-cursor" => {
                enable_hw_cursor = false;
            }
            "--start-locked" => {
                start_locked = true;
                defer_first_flip = true;
            }
            "--defer-first-flip" => {
                defer_first_flip = true;
            }
            "--greeter" => {
                handoff.greeter_mode = true;
            }
            "--handoff-socket" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--handoff-socket requires a value"))?;
                handoff.socket_path = Some(PathBuf::from(value));
            }
            "--handoff-ready-fd" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--handoff-ready-fd requires a value"))?;
                let parsed: i32 = value
                    .parse()
                    .map_err(|_| anyhow::anyhow!("invalid --handoff-ready-fd '{value}'"))?;
                if parsed < 0 {
                    return Err(anyhow::anyhow!("--handoff-ready-fd must be >= 0"));
                }
                handoff.ready_fd = Some(parsed);
            }
            "--handoff-timeout-ms" => {
                let value = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--handoff-timeout-ms requires a value"))?;
                let parsed: u64 = value
                    .parse()
                    .map_err(|_| anyhow::anyhow!("invalid --handoff-timeout-ms '{value}'"))?;
                handoff.timeout = Duration::from_millis(parsed.max(100));
            }
            "--num-lock" => {
                num_lock_override = Some(true);
            }
            "--no-num-lock" => {
                num_lock_override = Some(false);
            }
            "--spawn" => {
                spawn_cmd.extend(args);
                break;
            }
            other => {
                return Err(anyhow::anyhow!("unrecognized argument: {other}"));
            }
        }
    }

    let resolved_backend = match backend {
        BackendChoice::Auto => {
            if env::var_os("WAYLAND_DISPLAY").is_some() || env::var_os("DISPLAY").is_some() {
                BackendChoice::Winit
            } else {
                BackendChoice::Drm
            }
        }
        explicit => explicit,
    };

    match resolved_backend {
        BackendChoice::Winit => run_winit_compositor(
            socket_name.as_deref(),
            &spawn_cmd,
            probe_egl_wl_display,
            enable_dmabuf,
            prism_config,
            ready_fd,
            start_locked,
            handoff,
            num_lock_override,
        ),
        BackendChoice::Drm => run_drm_compositor(
            socket_name.as_deref(),
            &spawn_cmd,
            drm_device.as_deref(),
            enable_dmabuf,
            enable_hw_cursor,
            prism_config,
            ready_fd,
            start_locked,
            defer_first_flip || (handoff.is_receiver() && handoff.timeout.as_millis() > 0),
            handoff,
            num_lock_override,
        ),
        BackendChoice::Auto => unreachable!("resolved above"),
    }
}

#[allow(dead_code)]
const _DEFAULT_HANDOFF_CHECK: u64 = DEFAULT_HANDOFF_TIMEOUT_MS;
