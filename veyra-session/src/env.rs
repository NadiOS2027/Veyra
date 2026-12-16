//! Session Wayland + Wayland-native `fcitx5` environment assembly and D-Bus propagation.

use std::{collections::BTreeMap, env, path::Path, time::Duration};

use tokio::process::Command;
use tracing::{debug, warn};

/// Canonical environment variables computed once compositor and policy are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEnv {
    pub vars: BTreeMap<String, String>,
    pub ime_fcitx5_active: bool,
}

impl SessionEnv {
    /// Construct base Wayland desktop and optional native-Wayland `fcitx5` variables.
    ///
    /// Notice we intentionally set `XMODIFIERS=@im=fcitx` and
    /// `QT_IM_MODULES=wayland;fcitx;ibus` while omitting legacy `GTK_IM_MODULE` /
    /// `QT_IM_MODULE` so native Wayland clients speak `zwp_text_input_manager_v3`.
    pub fn base(ime_enabled: bool, ime_engine: &str, settings_bin: Option<&Path>) -> Self {
        let mut vars = BTreeMap::new();
        vars.insert("XDG_CURRENT_DESKTOP".to_string(), "Veyra".to_string());
        vars.insert("XDG_SESSION_DESKTOP".to_string(), "Veyra".to_string());
        vars.insert("XDG_SESSION_TYPE".to_string(), "wayland".to_string());
        vars.insert("QT_QPA_PLATFORM".to_string(), "wayland;xcb".to_string());
        vars.insert("GDK_BACKEND".to_string(), "wayland,x11".to_string());
        vars.insert("SDL_VIDEODRIVER".to_string(), "wayland".to_string());
        vars.insert("CLUTTER_BACKEND".to_string(), "wayland".to_string());
        vars.insert("MOZ_ENABLE_WAYLAND".to_string(), "1".to_string());
        vars.insert(
            "ELECTRON_OZONE_PLATFORM_HINT".to_string(),
            "auto".to_string(),
        );

        if let Some(bin) = settings_bin {
            vars.insert("VEYRA_SETTINGS_BIN".to_string(), bin.display().to_string());
        }

        let ime_fcitx5_active = ime_enabled && ime_engine == "fcitx5";
        if ime_fcitx5_active {
            vars.insert("XMODIFIERS".to_string(), "@im=fcitx".to_string());
            vars.insert(
                "QT_IM_MODULES".to_string(),
                "wayland;fcitx;ibus".to_string(),
            );
        }

        Self {
            vars,
            ime_fcitx5_active,
        }
    }

    /// Populate compositor-assigned runtime endpoints.
    pub fn set_compositor_ready(&mut self, wayland_display: &str, ipc_socket: &Path) {
        self.vars
            .insert("WAYLAND_DISPLAY".to_string(), wayland_display.to_string());
        self.vars.insert(
            "VEYRA_IPC_SOCKET".to_string(),
            ipc_socket.display().to_string(),
        );
    }

    /// Expose XWayland display to post-compositor session children (`veyra-shell`, `fcitx5`,
    /// autostart apps, and D-Bus/systemd activation env) without affecting compositor backend choice.
    pub fn set_xwayland_display(&mut self, display: &str) {
        self.vars.insert("DISPLAY".to_string(), display.to_string());
    }

    /// Expose cold-boot greeter lock mode so `veyra-shell` acquires `ext-session-lock-v1` immediately.
    pub fn set_start_locked(&mut self, locked: bool) {
        if locked {
            self.vars
                .insert("VEYRA_START_LOCKED".to_string(), "1".to_string());
        } else {
            self.vars.remove("VEYRA_START_LOCKED");
        }
    }

    /// Expose initial `greetd-handoff` entrance reveal flag for `veyra-shell`'s `Background.qml`.
    pub fn set_handoff_entrance(&mut self, enabled: bool) {
        if enabled {
            self.vars
                .insert("VEYRA_HANDOFF_ENTRANCE".to_string(), "1".to_string());
        } else {
            self.vars.remove("VEYRA_HANDOFF_ENTRANCE");
        }
    }

    /// Configure a child process environment consistently and scrub conflicting host IME vars.
    pub fn apply_to_command(&self, cmd: &mut Command) {
        cmd.envs(&self.vars);
        // Strip legacy toolkit IM overrides so GTK4/Qt6 always use Wayland text-input-v3.
        cmd.env_remove("GTK_IM_MODULE");
        cmd.env_remove("QT_IM_MODULE");
        if !self.ime_fcitx5_active {
            cmd.env_remove("XMODIFIERS");
            cmd.env_remove("QT_IM_MODULES");
        }
    }
}

/// Push session variables into the active D-Bus activation environment (and systemd --user
/// when running inside an active systemd user session).
pub async fn propagate_activation_environment(env: &SessionEnv, allow_systemd: bool) {
    if env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        debug!(
            "Skipping dbus-update-activation-environment because DBUS_SESSION_BUS_ADDRESS is unset"
        );
        return;
    }

    let mut args = Vec::new();
    let use_systemd = allow_systemd && systemd_user_running().await;
    if use_systemd {
        args.push("--systemd".to_string());
    }
    for (k, v) in &env.vars {
        args.push(format!("{k}={v}"));
    }

    let mut cmd = Command::new("dbus-update-activation-environment");
    cmd.args(&args);
    match tokio::time::timeout(Duration::from_secs(5), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {
            debug!(
                use_systemd,
                count = env.vars.len(),
                "Propagated activation environment"
            );
            if use_systemd {
                run_systemctl_user_target("start", "veyra-graphical-session.target").await;
            }
        }
        Ok(Ok(out)) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            warn!(status = ?out.status.code(), %stderr, "dbus-update-activation-environment returned non-zero");
        }
        Ok(Err(err)) => {
            warn!(?err, "Failed invoking dbus-update-activation-environment");
        }
        Err(_) => {
            warn!("Timed out propagating dbus activation environment");
        }
    }
}

/// Best-effort stop of `veyra-graphical-session.target` when tearing down a systemd-backed session.
pub async fn stop_graphical_session_target(allow_systemd: bool) {
    if !allow_systemd || env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        return;
    }
    if !systemd_user_running().await {
        return;
    }
    run_systemctl_user_target("stop", "veyra-graphical-session.target").await;
}

async fn run_systemctl_user_target(action: &str, target: &str) {
    let mut cmd = Command::new("systemctl");
    cmd.args(["--user", action, "--no-block", target]);
    match tokio::time::timeout(Duration::from_secs(5), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {
            debug!(%action, %target, "Updated systemd user graphical session target");
        }
        Ok(Ok(out)) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            debug!(%action, %target, status = ?out.status.code(), %stderr, "Best-effort systemctl --user target update returned non-zero");
        }
        Ok(Err(err)) => {
            debug!(%action, %target, ?err, "Best-effort systemctl --user target update failed");
        }
        Err(_) => {
            debug!(%action, %target, "Timed out updating systemd user graphical session target");
        }
    }
}

async fn systemd_user_running() -> bool {
    if env::var_os("INVOCATION_ID").is_some() {
        return true;
    }
    match tokio::time::timeout(
        Duration::from_secs(2),
        Command::new("systemctl")
            .args(["--user", "is-system-running"])
            .output(),
    )
    .await
    {
        Ok(Ok(out)) => !out.stdout.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn base_env_enables_wayland_native_fcitx5_without_legacy_gtk_override() {
        let mut senv =
            SessionEnv::base(true, "fcitx5", Some(Path::new("/opt/veyra/veyra-settings")));
        senv.set_compositor_ready("wayland-veyra", &PathBuf::from("/run/user/1000/ipc.sock"));

        assert_eq!(senv.vars.get("XDG_CURRENT_DESKTOP").unwrap(), "Veyra");
        assert_eq!(senv.vars.get("XMODIFIERS").unwrap(), "@im=fcitx");
        assert_eq!(
            senv.vars.get("QT_IM_MODULES").unwrap(),
            "wayland;fcitx;ibus"
        );
        assert!(!senv.vars.contains_key("GTK_IM_MODULE"));
        assert!(!senv.vars.contains_key("QT_IM_MODULE"));
        assert_eq!(senv.vars.get("WAYLAND_DISPLAY").unwrap(), "wayland-veyra");
        assert_eq!(
            senv.vars.get("VEYRA_IPC_SOCKET").unwrap(),
            "/run/user/1000/ipc.sock"
        );
        assert_eq!(
            senv.vars.get("VEYRA_SETTINGS_BIN").unwrap(),
            "/opt/veyra/veyra-settings"
        );
    }

    #[test]
    fn base_env_omits_fcitx5_vars_when_ime_disabled() {
        let senv = SessionEnv::base(false, "fcitx5", None);
        assert!(!senv.ime_fcitx5_active);
        assert!(!senv.vars.contains_key("XMODIFIERS"));
        assert!(!senv.vars.contains_key("QT_IM_MODULES"));
    }

    #[test]
    fn start_locked_sets_and_clears_env_var() {
        let mut senv = SessionEnv::base(false, "fcitx5", None);
        assert!(!senv.vars.contains_key("VEYRA_START_LOCKED"));
        senv.set_start_locked(true);
        assert_eq!(
            senv.vars.get("VEYRA_START_LOCKED").map(String::as_str),
            Some("1")
        );
        senv.set_start_locked(false);
        assert!(!senv.vars.contains_key("VEYRA_START_LOCKED"));
    }

    #[test]
    fn handoff_entrance_sets_and_clears_env_var() {
        let mut senv = SessionEnv::base(false, "fcitx5", None);
        assert!(!senv.vars.contains_key("VEYRA_HANDOFF_ENTRANCE"));
        senv.set_handoff_entrance(true);
        assert_eq!(
            senv.vars.get("VEYRA_HANDOFF_ENTRANCE").map(String::as_str),
            Some("1")
        );
        senv.set_handoff_entrance(false);
        assert!(!senv.vars.contains_key("VEYRA_HANDOFF_ENTRANCE"));
    }

    #[test]
    fn xwayland_display_absent_in_base_and_set_after_compositor_ready() {
        let mut senv = SessionEnv::base(true, "fcitx5", None);
        assert!(!senv.vars.contains_key("DISPLAY"));
        senv.set_xwayland_display(":0");
        assert_eq!(senv.vars.get("DISPLAY").map(String::as_str), Some(":0"));
    }
}
