//! Binary entrypoint for `xdg-desktop-portal-veyra`.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use clap::{ArgAction, Parser};
use tokio::{signal, sync::watch};
use tracing::info;
use tracing_subscriber::EnvFilter;
use veyra_portal::{
    backends::{
        CommandAppChooserBackend, CommandFileChooserBackend, CommandScreenCastProvider,
        DefaultConsentProvider, GrimCaptureBackend,
    },
    portal::{PortalRuntime, register_portal_server},
    readiness,
    settings_sync::spawn_services_settings_sync,
};
use zbus::Connection;

#[derive(Debug, Parser)]
#[command(
    name = "xdg-desktop-portal-veyra",
    version = option_env!("NADI_UNIFIED_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
    about = "Veyra Desktop XDG Desktop Portal backend (org.freedesktop.impl.portal.desktop.veyra)"
)]
struct Cli {
    /// Replace an existing org.freedesktop.impl.portal.desktop.veyra owner on session D-Bus
    #[arg(short = 'r', long, action = ArgAction::SetTrue)]
    replace: bool,

    /// Explicit veyra-compositor IPC v1 Unix socket path for lock-screen verification
    #[arg(long)]
    ipc_socket: Option<PathBuf>,

    /// File descriptor to write readiness payload to once registered on D-Bus
    #[arg(long)]
    ready_fd: Option<i32>,

    /// Optional external consent/dialog helper binary
    #[arg(long)]
    consent_helper: Option<PathBuf>,

    /// Optional external screenshot capture binary override (default: grim)
    #[arg(long)]
    capture_cmd: Option<PathBuf>,

    /// Optional external file chooser helper binary
    #[arg(long)]
    file_chooser_helper: Option<PathBuf>,

    /// Optional external app chooser helper binary
    #[arg(long)]
    app_chooser_helper: Option<PathBuf>,

    /// Optional external PipeWire screencast helper binary
    #[arg(long)]
    screencast_helper: Option<PathBuf>,

    /// Allow non-interactive Screenshot calls without a consent helper (default: fail-closed)
    #[arg(long, action = ArgAction::SetTrue)]
    allow_non_interactive_screenshot: bool,

    /// Disable live sync with org.veyra.Services1.Config
    #[arg(long, action = ArgAction::SetTrue)]
    no_services_sync: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("veyra_portal=info,zbus=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let cli = Cli::parse();

    let conn = Connection::session().await?;
    let mut capture_backend = GrimCaptureBackend::default();
    if let Some(cmd) = cli.capture_cmd {
        capture_backend.capture_cmd = cmd;
    }

    let consent_helper = cli
        .consent_helper
        .or_else(|| discover_helper("veyra-consent-dialog"));
    let file_chooser_helper = cli
        .file_chooser_helper
        .or_else(|| discover_helper("veyra-file-chooser"));
    let app_chooser_helper = cli
        .app_chooser_helper
        .or_else(|| discover_helper("veyra-app-chooser"));
    let screencast_helper = cli
        .screencast_helper
        .or_else(|| discover_helper("veyra-screencast-helper"));

    let runtime = PortalRuntime {
        ipc_socket: cli.ipc_socket,
        settings: Default::default(),
        sessions: Default::default(),
        consent: Arc::new(DefaultConsentProvider {
            helper: consent_helper,
            allow_non_interactive_screenshot: cli.allow_non_interactive_screenshot,
        }),
        capture: Arc::new(capture_backend),
        screencast: Arc::new(CommandScreenCastProvider::new(screencast_helper)),
        file_chooser: Arc::new(CommandFileChooserBackend {
            helper: file_chooser_helper,
        }),
        app_chooser: Arc::new(CommandAppChooserBackend {
            helper: app_chooser_helper,
        }),
    };

    register_portal_server(&conn, runtime.clone(), cli.replace).await?;

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let sync_handle = if !cli.no_services_sync {
        Some(spawn_services_settings_sync(
            conn.clone(),
            runtime.settings.clone(),
            None,
            shutdown_rx,
        ))
    } else {
        None
    };

    readiness::notify_ready(cli.ready_fd);
    info!("xdg-desktop-portal-veyra ready");

    wait_for_shutdown().await;
    info!("Shutting down xdg-desktop-portal-veyra cleanly");
    let _ = shutdown_tx.send(true);
    if let Some(handle) = sync_handle {
        let _ = handle.await;
    }
    Ok(())
}

async fn wait_for_shutdown() {
    let mut sigterm = signal::unix::signal(signal::unix::SignalKind::terminate()).ok();
    tokio::select! {
        _ = signal::ctrl_c() => {}
        _ = async {
            if let Some(s) = sigterm.as_mut() {
                s.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {}
    }
}

/// Builds the deterministic search order for portal dialog helpers so release
/// binaries resolve installed `/usr/lib/veyra-portal/*` paths without embedding
/// developer build directories.
fn helper_search_candidates(
    exe_path: Option<&Path>,
    env_override_dir: Option<&Path>,
    name: &str,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = env_override_dir.filter(|p| !p.as_os_str().is_empty()) {
        candidates.push(dir.join(name));
    }
    if let Some(exe_dir) = exe_path.and_then(|p| p.parent()) {
        candidates.push(exe_dir.join(name));
        candidates.push(exe_dir.join("veyra-portal").join(name));
        if let Some(prefix_root) = exe_dir.parent() {
            candidates.push(prefix_root.join("helpers").join(name));
            candidates.push(prefix_root.join("lib").join("veyra-portal").join(name));
        }
    }
    candidates.push(PathBuf::from("/usr/lib/veyra-portal").join(name));
    candidates.push(PathBuf::from("/usr/libexec/veyra-portal").join(name));
    #[cfg(debug_assertions)]
    {
        candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/helpers")).join(name));
        candidates.push(
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/helpers/screencast/build"
            ))
            .join(name),
        );
    }
    candidates
}

fn discover_helper(name: &str) -> Option<PathBuf> {
    std::env::var_os("WAYLAND_DISPLAY").filter(|v| !v.is_empty())?;
    let exe_path = std::env::current_exe().ok();
    let env_dir = std::env::var_os("VEYRA_PORTAL_HELPER_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    helper_search_candidates(exe_path.as_deref(), env_dir.as_deref(), name)
        .into_iter()
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::helper_search_candidates;
    use std::path::Path;

    #[test]
    fn installed_helper_search_prefers_override_and_libexec_paths() {
        let candidates = helper_search_candidates(
            Some(Path::new("/usr/lib/xdg-desktop-portal-veyra")),
            Some(Path::new("/custom/helpers")),
            "veyra-file-chooser",
        );
        assert_eq!(
            candidates[0],
            Path::new("/custom/helpers/veyra-file-chooser")
        );
        assert_eq!(candidates[1], Path::new("/usr/lib/veyra-file-chooser"));
        assert_eq!(
            candidates[2],
            Path::new("/usr/lib/veyra-portal/veyra-file-chooser")
        );
        assert!(
            candidates
                .iter()
                .any(|p| p == Path::new("/usr/libexec/veyra-portal/veyra-file-chooser"))
        );
        #[cfg(not(debug_assertions))]
        assert!(
            !candidates
                .iter()
                .any(|p| p.to_string_lossy().contains("/home/")),
            "release helper lookup must not embed developer paths: {candidates:?}"
        );
    }
}
