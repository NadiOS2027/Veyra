//! Fail-safe non-blocking system adapters for audio, network, Bluetooth,
//! power/battery, and built-in `fcitx5` IME status.

use std::{
    env,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::{process::Command, time::timeout};

const CMD_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioSnapshot {
    pub available: bool,
    pub volume: f64,
    pub muted: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NetworkSnapshot {
    pub available: bool,
    pub state: String,
    pub wifi_enabled: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BluetoothSnapshot {
    pub available: bool,
    pub powered: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PowerSnapshot {
    pub on_battery: bool,
    pub ac_online: bool,
    pub battery_percent: Option<u8>,
    pub status: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImeSnapshot {
    pub engine: String,
    pub installed: bool,
    pub running: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub audio: AudioSnapshot,
    pub network: NetworkSnapshot,
    pub bluetooth: BluetoothSnapshot,
    pub power: PowerSnapshot,
    pub ime: ImeSnapshot,
}

async fn run_cmd(program: &str, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = timeout(CMD_TIMEOUT, cmd.output())
        .await
        .map_err(|_| format!("{program} timed out"))?
        .map_err(|e| format!("{program} unavailable: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("{program} exited with {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Parse `wpctl get-volume @DEFAULT_AUDIO_SINK@` output (`Volume: 0.65 [MUTED]`).
pub fn parse_wpctl_volume(output: &str) -> Option<(f64, bool)> {
    let muted = output.contains("[MUTED]");
    let num_token = output
        .split_whitespace()
        .find(|tok| tok.chars().all(|c| c.is_ascii_digit() || c == '.'))?;
    let volume = num_token.parse::<f64>().ok()?;
    Some((volume, muted))
}

pub async fn query_audio() -> AudioSnapshot {
    match run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).await {
        Ok(out) => match parse_wpctl_volume(&out) {
            Some((volume, muted)) => AudioSnapshot {
                available: true,
                volume,
                muted,
                detail: out,
            },
            None => AudioSnapshot {
                available: false,
                volume: 0.0,
                muted: false,
                detail: format!("unexpected wpctl output: {out}"),
            },
        },
        Err(detail) => AudioSnapshot {
            available: false,
            volume: 0.0,
            muted: false,
            detail,
        },
    }
}

pub async fn set_audio_volume(volume: f64) -> Result<(), String> {
    if !volume.is_finite() || !(0.0..=1.5).contains(&volume) {
        return Err("volume must be finite within [0.0, 1.5]".to_string());
    }
    let val = format!("{volume:.2}");
    run_cmd("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &val])
        .await
        .map(|_| ())
}

pub async fn set_audio_muted(muted: bool) -> Result<(), String> {
    let arg = if muted { "1" } else { "0" };
    run_cmd("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", arg])
        .await
        .map(|_| ())
}

pub async fn query_network() -> NetworkSnapshot {
    match run_cmd("nmcli", &["-t", "-f", "STATE,WIFI", "general"]).await {
        Ok(out) => {
            let mut parts = out.splitn(2, ':');
            let state = parts.next().unwrap_or("unknown").to_string();
            let wifi = parts.next().unwrap_or("disabled");
            NetworkSnapshot {
                available: true,
                state,
                wifi_enabled: wifi.eq_ignore_ascii_case("enabled"),
                detail: out,
            }
        }
        Err(detail) => NetworkSnapshot {
            available: false,
            state: "unavailable".to_string(),
            wifi_enabled: false,
            detail,
        },
    }
}

pub async fn set_wifi_enabled(enabled: bool) -> Result<(), String> {
    let arg = if enabled { "on" } else { "off" };
    run_cmd("nmcli", &["radio", "wifi", arg]).await.map(|_| ())
}

pub async fn query_bluetooth() -> BluetoothSnapshot {
    match run_cmd("bluetoothctl", &["show"]).await {
        Ok(out) => {
            let powered = out
                .lines()
                .any(|l| l.trim().eq_ignore_ascii_case("Powered: yes"));
            BluetoothSnapshot {
                available: true,
                powered,
                detail: if powered {
                    "powered".to_string()
                } else {
                    "off".to_string()
                },
            }
        }
        Err(detail) => BluetoothSnapshot {
            available: false,
            powered: false,
            detail,
        },
    }
}

pub async fn set_bluetooth_enabled(enabled: bool) -> Result<(), String> {
    let arg = if enabled { "on" } else { "off" };
    run_cmd("bluetoothctl", &["power", arg]).await.map(|_| ())
}

/// Inspect `/sys/class/power_supply` (or custom test root) without external daemons.
pub fn query_power_from(base_dir: &Path) -> PowerSnapshot {
    let mut ac_online = false;
    let mut battery_percent = None;
    let mut status = "Unknown".to_string();
    let mut saw_battery = false;

    let Ok(entries) = fs::read_dir(base_dir) else {
        return PowerSnapshot::default();
    };
    for entry in entries.filter_map(Result::ok) {
        let p = entry.path();
        let kind = fs::read_to_string(p.join("type")).unwrap_or_default();
        match kind.trim() {
            "Mains" => {
                if fs::read_to_string(p.join("online"))
                    .unwrap_or_default()
                    .trim()
                    == "1"
                {
                    ac_online = true;
                }
            }
            "Battery" => {
                saw_battery = true;
                if let Ok(cap) = fs::read_to_string(p.join("capacity"))
                    && let Ok(pct) = cap.trim().parse::<u8>()
                {
                    battery_percent = Some(pct.min(100));
                }
                if let Ok(st) = fs::read_to_string(p.join("status")) {
                    status = st.trim().to_string();
                }
            }
            _ => {}
        }
    }

    PowerSnapshot {
        on_battery: saw_battery && !ac_online && status == "Discharging",
        ac_online,
        battery_percent,
        status,
    }
}

fn binary_on_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(bin).is_file()))
}

pub async fn apply_power_profile(profile: &str) -> Result<(), String> {
    if !matches!(profile, "power-saver" | "balanced" | "performance") {
        return Err(format!("invalid power profile: '{profile}'"));
    }
    if !binary_on_path("powerprofilesctl") {
        return Ok(());
    }
    run_cmd("powerprofilesctl", &["set", profile]).await?;
    Ok(())
}

pub async fn request_system_suspend() -> Result<(), String> {
    if std::env::var_os("VEYRA_DISABLE_SYSTEM_SUSPEND").is_some_and(|v| v == "1" || v == "true") {
        return Ok(());
    }
    if !binary_on_path("systemctl") {
        return Ok(());
    }
    run_cmd("systemctl", &["suspend"]).await?;
    Ok(())
}

/// Mirror `appearance.color_scheme` (`"light"` / `"dark"`) to GNOME/GTK user-session `gsettings`
/// as an interactive fallback alongside `veyra-portal` `org.freedesktop.appearance.color-scheme`.
pub async fn sync_desktop_color_scheme(scheme: &str) -> Result<(), String> {
    if std::env::var_os("VEYRA_DISABLE_GSETTINGS_SYNC").is_some_and(|v| v == "1" || v == "true") {
        return Ok(());
    }
    let val = match scheme {
        "dark" => "prefer-dark",
        "light" => "prefer-light",
        other => return Err(format!("invalid color_scheme: '{other}'")),
    };
    if !binary_on_path("gsettings") {
        return Ok(());
    }
    run_cmd(
        "gsettings",
        &["set", "org.gnome.desktop.interface", "color-scheme", val],
    )
    .await?;
    Ok(())
}

/// Mirror the active Monet-matched cursor theme and size to GNOME/GTK user-session `gsettings`.
pub async fn sync_desktop_cursor_theme(theme: &str, size: u32) -> Result<(), String> {
    if std::env::var_os("VEYRA_DISABLE_GSETTINGS_SYNC").is_some_and(|v| v == "1" || v == "true") {
        return Ok(());
    }
    let clean_theme = theme.trim();
    if clean_theme.is_empty() {
        return Err("empty cursor theme".to_string());
    }
    if !binary_on_path("gsettings") {
        return Ok(());
    }
    run_cmd(
        "gsettings",
        &[
            "set",
            "org.gnome.desktop.interface",
            "cursor-theme",
            clean_theme,
        ],
    )
    .await?;
    run_cmd(
        "gsettings",
        &[
            "set",
            "org.gnome.desktop.interface",
            "cursor-size",
            &size.clamp(12, 128).to_string(),
        ],
    )
    .await?;
    Ok(())
}

/// Resolve the effective display scale factor for XWayland/desktop hints from unified config.
pub fn effective_desktop_scale(cfg: &crate::config::VeyraConfig) -> f64 {
    let mut best_enabled_scale: Option<f64> = None;
    for out in cfg.display.outputs.values().filter(|o| o.enabled) {
        if out.scale.is_finite() && out.scale > 0.0 {
            best_enabled_scale = Some(best_enabled_scale.map_or(out.scale, |cur| cur.max(out.scale)));
        }
    }
    let raw = best_enabled_scale.unwrap_or(cfg.display.default_scale);
    if raw.is_finite() {
        raw.clamp(1.0, 4.0)
    } else {
        1.0
    }
}

fn resolve_xdg_config_home() -> Option<PathBuf> {
    if let Some(v) = env::var_os("XDG_CONFIG_HOME") {
        let p = PathBuf::from(v);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))
}

fn resolve_xdg_data_home() -> Option<PathBuf> {
    if let Some(v) = env::var_os("XDG_DATA_HOME") {
        let p = PathBuf::from(v);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
}

pub(crate) fn upsert_ini_section_kv(
    existing: &str,
    section: &str,
    updates: &[(&str, String)],
) -> String {
    let section_header = format!("[{section}]");
    let mut lines: Vec<String> = existing.lines().map(ToString::to_string).collect();
    let mut sec_start: Option<usize> = None;
    let mut sec_end: usize = lines.len();

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed == section_header {
            sec_start = Some(idx);
        } else if sec_start.is_some() && trimmed.starts_with('[') && trimmed.ends_with(']') {
            sec_end = idx;
            break;
        }
    }

    if let Some(start) = sec_start {
        let mut applied = vec![false; updates.len()];
        for line in &mut lines[start + 1..sec_end] {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            let matched = trimmed.split_once('=').and_then(|(k, _)| {
                let key = k.trim();
                updates
                    .iter()
                    .enumerate()
                    .find(|(_, (uk, _))| key == *uk)
                    .map(|(u_idx, (uk, uv))| (u_idx, format!("{uk}={uv}")))
            });
            if let Some((u_idx, replacement)) = matched {
                *line = replacement;
                applied[u_idx] = true;
            }
        }
        let mut insert_at = sec_end;
        for (u_idx, (uk, uv)) in updates.iter().enumerate() {
            if !applied[u_idx] {
                lines.insert(insert_at, format!("{uk}={uv}"));
                insert_at += 1;
            }
        }
    } else {
        if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
            lines.push(String::new());
        }
        lines.push(section_header);
        for (uk, uv) in updates {
            lines.push(format!("{uk}={uv}"));
        }
    }

    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub(crate) fn render_xsettingsd_conf(
    color_scheme: &str,
    cursor_theme: &str,
    x11_cursor_size: u32,
    xft_dpi_1024: u32,
) -> String {
    let prefer_dark = if color_scheme.eq_ignore_ascii_case("light") {
        0
    } else {
        1
    };
    let net_theme = if prefer_dark == 1 {
        "Adwaita-dark"
    } else {
        "Adwaita"
    };
    format!(
        "Net/ThemeName \"{net_theme}\"\n\
         Gtk/ApplicationPreferDarkTheme {prefer_dark}\n\
         Gtk/CursorThemeName \"{cursor_theme}\"\n\
         Gtk/CursorThemeSize {x11_cursor_size}\n\
         Xft/DPI {xft_dpi_1024}\n\
         Xft/Antialias 1\n\
         Xft/Hinting 1\n\
         Xft/HintStyle \"hintslight\"\n\
         Xft/RGBA \"rgb\"\n\
         Gdk/WindowScalingFactor 1\n\
         Gdk/UnscaledDPI {xft_dpi_1024}\n"
    )
}

pub(crate) fn render_xresources(cursor_theme: &str, x11_cursor_size: u32, dpi: u32) -> String {
    format!(
        "Xft.dpi: {dpi}\n\
         Xcursor.theme: {cursor_theme}\n\
         Xcursor.size: {x11_cursor_size}\n"
    )
}

fn write_text_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::write(path, content).map_err(|e| format!("{}: {e}", path.display()))
}

/// Synchronize active Monet cursor theme, color scheme, GTK3/4 settings, XSettings, and Xresources.
pub async fn sync_desktop_theme_and_xwayland(
    color_scheme: &str,
    cursor_theme: &str,
    base_cursor_size: u32,
    scale: f64,
) -> Result<(), String> {
    if env::var_os("VEYRA_DISABLE_GSETTINGS_SYNC").is_some_and(|v| v == "1" || v == "true") {
        return Ok(());
    }
    let clean_theme = cursor_theme.trim();
    if clean_theme.is_empty() {
        return Err("empty cursor theme".to_string());
    }

    let clean_scale = if scale.is_finite() {
        scale.clamp(1.0, 4.0)
    } else {
        1.0
    };
    let dpi = (96.0 * clean_scale).round() as u32;
    let xft_dpi_1024 = dpi * 1024;
    let base_size = base_cursor_size.clamp(12, 128);
    // XWayland (xwayland-satellite) submits client cursor surfaces at buffer_scale=1,
    // which veyra-compositor then scales by the output scale. Keep logical base_size
    // here so X11/JavaFX cursors are not double-scaled relative to native Wayland apps.
    let x11_cursor_size = base_size;
    let prefer_dark = if color_scheme.eq_ignore_ascii_case("light") {
        "0"
    } else {
        "1"
    };

    let mut xresources_path: Option<PathBuf> = None;

    if let Some(cfg_home) = resolve_xdg_config_home() {
        let gtk_updates = [
            ("gtk-cursor-theme-name", clean_theme.to_string()),
            ("gtk-cursor-theme-size", base_size.to_string()),
            ("gtk-application-prefer-dark-theme", prefer_dark.to_string()),
            ("gtk-decoration-layout", ":".to_string()),
        ];
        for subdir in ["gtk-3.0", "gtk-4.0"] {
            let ini_path = cfg_home.join(subdir).join("settings.ini");
            let existing = fs::read_to_string(&ini_path).unwrap_or_default();
            let updated = upsert_ini_section_kv(&existing, "Settings", &gtk_updates);
            write_text_file(&ini_path, &updated)?;
        }

        let xs_dir = cfg_home.join("xsettingsd");
        let xs_conf = render_xsettingsd_conf(color_scheme, clean_theme, x11_cursor_size, xft_dpi_1024);
        write_text_file(&xs_dir.join("xsettingsd.conf"), &xs_conf)?;

        let xr_path = xs_dir.join("Xresources");
        let xr_content = render_xresources(clean_theme, x11_cursor_size, dpi);
        write_text_file(&xr_path, &xr_content)?;
        xresources_path = Some(xr_path);
    }

    if let Some(data_home) = resolve_xdg_data_home() {
        let index_path = data_home.join("icons/default/index.theme");
        let index_body = format!(
            "[Icon Theme]\n\
             Name=Default\n\
             Comment=Nadi OS active Monet cursor theme\n\
             Inherits={clean_theme}\n"
        );
        write_text_file(&index_path, &index_body)?;
    }

    let _ = sync_desktop_color_scheme(color_scheme).await;
    let _ = sync_desktop_cursor_theme(clean_theme, base_size).await;

    let env_kv = format!("XCURSOR_THEME={clean_theme}");
    if binary_on_path("systemctl") {
        let _ = run_cmd("systemctl", &["--user", "set-environment", &env_kv]).await;
        let _ = run_cmd(
            "systemctl",
            &["--user", "reload", "veyra-xsettingsd.service"],
        )
        .await;
    }
    if binary_on_path("dbus-update-activation-environment") {
        let _ = run_cmd(
            "dbus-update-activation-environment",
            &["--systemd", &env_kv],
        )
        .await;
    }

    if let Some(xr_path) = xresources_path
        && binary_on_path("xrdb")
    {
        let display = env::var("DISPLAY").unwrap_or_else(|_| ":0".to_string());
        let sock_num = display
            .trim_start_matches(':')
            .split('.')
            .next()
            .unwrap_or("0");
        let sock_path = PathBuf::from(format!("/tmp/.X11-unix/X{sock_num}"));
        if env::var_os("DISPLAY").is_some() || sock_path.exists() {
            let xr_str = xr_path.to_string_lossy().into_owned();
            let _ = timeout(
                CMD_TIMEOUT,
                Command::new("xrdb")
                    .env("DISPLAY", &display)
                    .args(["-merge", &xr_str])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .output(),
            )
            .await;
        }
    }

    Ok(())
}

/// Query local wall-clock time as minutes since midnight `[0, 1439]`.
pub async fn current_local_minute() -> Option<u16> {
    let out = run_cmd("date", &["+%H:%M"]).await.ok()?;
    crate::config::parse_hhmm(&out)
}

pub async fn query_ime() -> ImeSnapshot {
    let installed = binary_on_path("fcitx5");
    match run_cmd("fcitx5-remote", &[]).await {
        Ok(out) => {
            let code = out.trim().parse::<u8>().unwrap_or(0);
            ImeSnapshot {
                engine: "fcitx5".to_string(),
                installed,
                running: code >= 1,
                active: code == 2,
            }
        }
        Err(_) => ImeSnapshot {
            engine: "fcitx5".to_string(),
            installed,
            running: false,
            active: false,
        },
    }
}

/// Collect a non-blocking snapshot of all system hardware/desktop adapters in parallel.
pub async fn collect_system_snapshot() -> SystemSnapshot {
    let power_dir = Path::new("/sys/class/power_supply");
    let (audio, network, bluetooth, ime) = tokio::join!(
        query_audio(),
        query_network(),
        query_bluetooth(),
        query_ime(),
    );
    let power = query_power_from(power_dir);
    SystemSnapshot {
        audio,
        network,
        bluetooth,
        power,
        ime,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wpctl_volume_handles_unmuted_and_muted() {
        assert_eq!(parse_wpctl_volume("Volume: 0.72"), Some((0.72, false)));
        assert_eq!(
            parse_wpctl_volume("Volume: 0.40 [MUTED]"),
            Some((0.40, true))
        );
        assert_eq!(parse_wpctl_volume("unexpected"), None);
    }

    #[test]
    fn query_power_from_reads_sysfs_style_tree() {
        let temp = tempfile::tempdir().expect("tempdir");
        let ac = temp.path().join("AC0");
        let bat = temp.path().join("BAT0");
        fs::create_dir_all(&ac).unwrap();
        fs::create_dir_all(&bat).unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(ac.join("online"), "0\n").unwrap();
        fs::write(bat.join("type"), "Battery\n").unwrap();
        fs::write(bat.join("capacity"), "84\n").unwrap();
        fs::write(bat.join("status"), "Discharging\n").unwrap();

        let snap = query_power_from(temp.path());
        assert!(snap.on_battery);
        assert!(!snap.ac_online);
        assert_eq!(snap.battery_percent, Some(84));
        assert_eq!(snap.status, "Discharging");
    }

    #[test]
    fn effective_desktop_scale_prefers_enabled_outputs_and_clamps() {
        let mut cfg = crate::config::VeyraConfig::default();
        cfg.display.default_scale = 1.25;
        assert_eq!(effective_desktop_scale(&cfg), 1.25);

        cfg.display.outputs.insert(
            "DP-2".to_string(),
            crate::config::OutputDisplayConfig {
                enabled: false,
                scale: 2.0,
                ..Default::default()
            },
        );
        cfg.display.outputs.insert(
            "HDMI-A-3".to_string(),
            crate::config::OutputDisplayConfig {
                enabled: true,
                scale: 1.5,
                ..Default::default()
            },
        );
        assert_eq!(effective_desktop_scale(&cfg), 1.5);
    }

    #[test]
    fn upsert_ini_section_kv_preserves_unrelated_keys() {
        let orig = "[Settings]\ngtk-font-name=Inter 11\ngtk-cursor-theme-name=Old\n";
        let merged = upsert_ini_section_kv(
            orig,
            "Settings",
            &[
                ("gtk-cursor-theme-name", "Bibata-Material-Sky-Blue".into()),
                ("gtk-cursor-theme-size", "24".into()),
            ],
        );
        assert!(merged.contains("gtk-font-name=Inter 11"));
        assert!(merged.contains("gtk-cursor-theme-name=Bibata-Material-Sky-Blue"));
        assert!(merged.contains("gtk-cursor-theme-size=24"));
        assert!(!merged.contains("Old"));
    }

    #[test]
    fn render_xsettings_and_xresources_encode_scaled_dpi_and_cursor() {
        let xs = render_xsettingsd_conf("dark", "Bibata-Material-Sky-Blue", 24, 144 * 1024);
        assert!(xs.contains("Gtk/ApplicationPreferDarkTheme 1"));
        assert!(xs.contains("Gtk/CursorThemeName \"Bibata-Material-Sky-Blue\""));
        assert!(xs.contains("Gtk/CursorThemeSize 24"));
        assert!(xs.contains("Xft/DPI 147456"));

        let xr = render_xresources("Bibata-Material-Sky-Blue", 24, 144);
        assert!(xr.contains("Xft.dpi: 144"));
        assert!(xr.contains("Xcursor.theme: Bibata-Material-Sky-Blue"));
        assert!(xr.contains("Xcursor.size: 24"));
    }
}
