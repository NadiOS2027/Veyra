//! Unified authoritative configuration schema and atomic TOML persistence
//! for Veyra Desktop (`~/.config/veyra/config.toml`).

use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use thiserror::Error;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_SYSTEM_BASELINE_PATH: &str = "/etc/veyra/defaults.toml";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed reading config file {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid TOML syntax: {0}")]
    TomlParse(#[from] toml::de::Error),
    #[error("failed serializing TOML: {0}")]
    TomlSerialize(#[from] toml::ser::Error),
    #[error("invalid JSON value or patch: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported schema_version {0} (expected 1)")]
    UnsupportedSchemaVersion(u32),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("unknown config key '{0}'")]
    UnknownKey(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VeyraConfig {
    pub schema_version: u32,
    pub display: DisplayConfig,
    pub input: InputConfig,
    pub appearance: AppearanceConfig,
    pub desktop: DesktopConfig,
    pub shell: ShellConfig,
    pub power: PowerConfig,
    pub keybindings: KeybindingsConfig,
    pub services: ServicesSectionConfig,
    pub remote: RemoteConfig,
    pub emily: EmilyConfig,
}

impl Default for VeyraConfig {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            display: DisplayConfig::default(),
            input: InputConfig::default(),
            appearance: AppearanceConfig::default(),
            desktop: DesktopConfig::default(),
            shell: ShellConfig::default(),
            power: PowerConfig::default(),
            keybindings: KeybindingsConfig::default(),
            services: ServicesSectionConfig::default(),
            remote: RemoteConfig::default(),
            emily: EmilyConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DisplayConfig {
    pub default_scale: f64,
    pub auto_scale: bool,
    pub default_prism_mode: String,
    pub outputs: BTreeMap<String, OutputDisplayConfig>,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            default_scale: 1.0,
            auto_scale: false,
            default_prism_mode: "auto".to_string(),
            outputs: BTreeMap::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_output_transform() -> String {
    "normal".to_string()
}

fn default_kb_move_window_to_output() -> String {
    "Shift+Super+O".to_string()
}

fn default_kb_toggle_emily_text() -> String {
    "Super+A".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutputDisplayConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default = "default_output_transform")]
    pub transform: String,
    pub scale: f64,
    pub prism_mode: String,
    pub render_scale: Option<i32>,
}

impl Default for OutputDisplayConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            x: None,
            y: None,
            mode: None,
            transform: default_output_transform(),
            scale: 1.0,
            prism_mode: "auto".to_string(),
            render_scale: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InputConfig {
    pub xkb_layout: String,
    pub xkb_variant: String,
    pub xkb_model: String,
    pub xkb_options: String,
    pub repeat_delay_ms: i32,
    pub repeat_rate_hz: i32,
    pub natural_scroll: bool,
    pub pointer_accel: f64,
    pub num_lock: bool,
    pub ime_enabled: bool,
    pub ime_engine: String,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            xkb_layout: "us".to_string(),
            xkb_variant: String::new(),
            xkb_model: String::new(),
            xkb_options: String::new(),
            repeat_delay_ms: 250,
            repeat_rate_hz: 25,
            natural_scroll: false,
            pointer_accel: 0.0,
            num_lock: false,
            ime_enabled: true,
            ime_engine: "fcitx5".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppearanceConfig {
    pub color_scheme: String,
    pub auto_color_scheme_schedule: bool,
    pub light_mode_start: String,
    pub dark_mode_start: String,
    pub m3_scheme: String,
    pub m3_variant: String,
    pub dynamic_wallpaper_colors: bool,
    pub accent_color: String,
    pub font_family: String,
    pub mono_font_family: String,
    pub corner_radius: f32,
    pub blur_enabled: bool,
    pub blur_ignore_alpha: f32,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            color_scheme: "dark".to_string(),
            auto_color_scheme_schedule: false,
            light_mode_start: "07:00".to_string(),
            dark_mode_start: "19:00".to_string(),
            m3_scheme: "veyra-default".to_string(),
            m3_variant: "tonalspot".to_string(),
            dynamic_wallpaper_colors: false,
            accent_color: "#F48FB1".to_string(),
            font_family: "Inter".to_string(),
            mono_font_family: "JetBrains Mono".to_string(),
            corner_radius: 12.0,
            blur_enabled: true,
            blur_ignore_alpha: 0.45,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DesktopConfig {
    pub outer_gap: i32,
    pub column_gap: i32,
    pub row_gap: i32,
    pub default_column_width: String,
    pub default_column_width_percent: u8,
    pub workspace_count: usize,
    pub center_on_focus: bool,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            outer_gap: 12,
            column_gap: 12,
            row_gap: 12,
            default_column_width: "half".to_string(),
            default_column_width_percent: 80,
            workspace_count: 10,
            center_on_focus: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShellConfig {
    pub language: String,
    pub region: String,
    pub date_format: String,
    pub bar_position: String,
    pub bar_persistent: bool,
    pub dock_enabled: bool,
    pub dock_auto_hide: bool,
    pub wallpaper_path: String,
    pub wallpaper_dark_path: String,
    pub wallpaper_light_path: String,
    pub use_24h_clock: bool,
    pub weather_unit: String,
    pub weather_location: String,
    pub default_apps: BTreeMap<String, String>,
    pub launcher_favorites: Vec<String>,
    pub launcher_hidden: Vec<String>,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            language: "zh_CN".to_string(),
            region: "CN".to_string(),
            date_format: "ymd".to_string(),
            bar_position: "left".to_string(),
            bar_persistent: true,
            dock_enabled: true,
            dock_auto_hide: false,
            wallpaper_path: String::new(),
            wallpaper_dark_path: String::new(),
            wallpaper_light_path: String::new(),
            use_24h_clock: true,
            weather_unit: "celsius".to_string(),
            weather_location: String::new(),
            default_apps: BTreeMap::new(),
            launcher_favorites: Vec::new(),
            launcher_hidden: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PowerConfig {
    pub idle_lock_seconds: u32,
    pub idle_dpms_seconds: u32,
    pub idle_suspend_seconds: u32,
    pub lock_before_sleep: bool,
    pub power_profile: String,
}

impl Default for PowerConfig {
    fn default() -> Self {
        Self {
            idle_lock_seconds: 300,
            idle_dpms_seconds: 600,
            idle_suspend_seconds: 1200,
            lock_before_sleep: true,
            power_profile: "balanced".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeybindingsConfig {
    pub toggle_launcher: String,
    pub open_terminal: String,
    pub open_files: String,
    pub toggle_clipboard: String,
    pub capture_region: String,
    pub capture_fullscreen: String,
    pub lock_session: String,
    pub close_focused: String,
    pub toggle_maximize: String,
    pub toggle_fullscreen: String,
    pub toggle_floating: String,
    pub focus_left: String,
    pub focus_right: String,
    pub focus_up: String,
    pub focus_down: String,
    pub move_column_left: String,
    pub move_column_right: String,
    pub cycle_column_width: String,
    pub center_column: String,
    pub toggle_stack: String,
    pub move_workspace_prev: String,
    pub move_workspace_next: String,
    pub cycle_output: String,
    #[serde(default = "default_kb_move_window_to_output")]
    pub move_window_to_output: String,
    #[serde(default = "default_kb_toggle_emily_text")]
    pub toggle_emily_text: String,
    pub toggle_prism_ab: String,
    pub quit_compositor: String,
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            toggle_launcher: "Super+D".to_string(),
            open_terminal: "Super+Return".to_string(),
            open_files: "Super+E".to_string(),
            toggle_clipboard: "Super+V".to_string(),
            capture_region: "Shift+Super+S".to_string(),
            capture_fullscreen: "Print".to_string(),
            lock_session: "Super+Q".to_string(),
            close_focused: "Super+X".to_string(),
            toggle_maximize: "Super+M".to_string(),
            toggle_fullscreen: "Super+N".to_string(),
            toggle_floating: "Super+F".to_string(),
            focus_left: "Super+H".to_string(),
            focus_right: "Super+L".to_string(),
            focus_up: "Super+K".to_string(),
            focus_down: "Super+J".to_string(),
            move_column_left: "Shift+Super+H".to_string(),
            move_column_right: "Shift+Super+L".to_string(),
            cycle_column_width: "Super+R".to_string(),
            center_column: "Super+C".to_string(),
            toggle_stack: "Super+S".to_string(),
            move_workspace_prev: "Super+Up".to_string(),
            move_workspace_next: "Super+Down".to_string(),
            cycle_output: "Super+O".to_string(),
            move_window_to_output: default_kb_move_window_to_output(),
            toggle_emily_text: default_kb_toggle_emily_text(),
            toggle_prism_ab: "Super+P".to_string(),
            quit_compositor: "Super+Escape".to_string(),
        }
    }
}

impl KeybindingsConfig {
    pub fn action_entries(&self) -> [(&'static str, &str); 27] {
        [
            ("toggle_launcher", &self.toggle_launcher),
            ("open_terminal", &self.open_terminal),
            ("open_files", &self.open_files),
            ("toggle_clipboard", &self.toggle_clipboard),
            ("capture_region", &self.capture_region),
            ("capture_fullscreen", &self.capture_fullscreen),
            ("lock_session", &self.lock_session),
            ("close_focused", &self.close_focused),
            ("toggle_maximize", &self.toggle_maximize),
            ("toggle_fullscreen", &self.toggle_fullscreen),
            ("toggle_floating", &self.toggle_floating),
            ("focus_left", &self.focus_left),
            ("focus_right", &self.focus_right),
            ("focus_up", &self.focus_up),
            ("focus_down", &self.focus_down),
            ("move_column_left", &self.move_column_left),
            ("move_column_right", &self.move_column_right),
            ("cycle_column_width", &self.cycle_column_width),
            ("center_column", &self.center_column),
            ("toggle_stack", &self.toggle_stack),
            ("move_workspace_prev", &self.move_workspace_prev),
            ("move_workspace_next", &self.move_workspace_next),
            ("cycle_output", &self.cycle_output),
            ("move_window_to_output", &self.move_window_to_output),
            ("toggle_emily_text", &self.toggle_emily_text),
            ("toggle_prism_ab", &self.toggle_prism_ab),
            ("quit_compositor", &self.quit_compositor),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServicesSectionConfig {
    pub notifications_dnd: bool,
    pub notifications_timeout_ms: u32,
    pub clipboard_history_enabled: bool,
    pub audio_default_step: f64,
    pub bluetooth_adapter: String,
}

impl Default for ServicesSectionConfig {
    fn default() -> Self {
        Self {
            notifications_dnd: false,
            notifications_timeout_ms: 5000,
            clipboard_history_enabled: true,
            audio_default_step: 0.05,
            bluetooth_adapter: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RemoteConfig {
    pub virtual_display_enabled: bool,
    pub virtual_width: i32,
    pub virtual_height: i32,
    pub virtual_refresh_hz: u32,
    pub virtual_scale: f64,
    pub exclusive_physical_dpms: bool,
    pub allow_lock_screen: bool,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            virtual_display_enabled: true,
            virtual_width: 1920,
            virtual_height: 1200,
            virtual_refresh_hz: 60,
            virtual_scale: 1.0,
            exclusive_physical_dpms: false,
            allow_lock_screen: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EmilyToolPermissionsConfig {
    pub allow_read_state: bool,
    pub allow_desktop_control: bool,
    pub allow_app_launch: bool,
    pub allow_system_control: bool,
    pub allow_clipboard_read: bool,
    pub allow_screen_capture: bool,
    pub allow_run_command: bool,
}

impl Default for EmilyToolPermissionsConfig {
    fn default() -> Self {
        Self {
            allow_read_state: true,
            allow_desktop_control: true,
            allow_app_launch: true,
            allow_system_control: true,
            allow_clipboard_read: true,
            allow_screen_capture: true,
            allow_run_command: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EmilyConfig {
    pub enabled: bool,
    pub harness: String,
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub wake_word_enabled: bool,
    pub wake_sensitivity: f32,
    pub continuous_conversation: bool,
    pub reasoning_effort: String,
    pub speaker_verify_policy: String,
    pub asr_backend: String,
    pub tts_backend: String,
    pub tts_voice: String,
    pub tts_base_url: String,
    pub tts_model: String,
    pub auto_speak: bool,
    pub fast_path_enabled: bool,
    pub session_idle_new_minutes: u32,
    pub lock_screen_policy: String,
    pub tool_permissions: EmilyToolPermissionsConfig,
}

impl Default for EmilyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            harness: "opencode".to_string(),
            provider: "openai".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            model: "gpt-4o-mini".to_string(),
            wake_word_enabled: false,
            wake_sensitivity: 0.65,
            continuous_conversation: false,
            reasoning_effort: "low".to_string(),
            speaker_verify_policy: "sensitive_only".to_string(),
            asr_backend: "local_sensevoice".to_string(),
            tts_backend: "local".to_string(),
            tts_voice: "af_heart".to_string(),
            tts_base_url: String::new(),
            tts_model: "tts-1".to_string(),
            auto_speak: true,
            fast_path_enabled: true,
            session_idle_new_minutes: 30,
            lock_screen_policy: "fail_closed".to_string(),
            tool_permissions: EmilyToolPermissionsConfig::default(),
        }
    }
}

/// Resolve the unified Veyra user configuration path:
/// `$XDG_CONFIG_HOME/veyra/config.toml` or `~/.config/veyra/config.toml`.
pub fn default_config_path() -> PathBuf {
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        })
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("veyra").join("config.toml")
}

/// Resolve the optional read-only factory baseline TOML path:
/// `$VEYRA_DEFAULTS_CONFIG` or `/etc/veyra/defaults.toml`.
pub fn default_baseline_path() -> PathBuf {
    env::var_os("VEYRA_DEFAULTS_CONFIG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SYSTEM_BASELINE_PATH))
}

/// Stable 64-bit FNV-1a hash used to distinguish external file edits from self-writes.
pub fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Parse a canonical display mode specifier `"<width>x<height>@<refresh_mhz>"`.
pub fn parse_mode_string(raw: &str) -> Option<(i32, i32, i32)> {
    let (dims, mhz_str) = raw.trim().split_once('@')?;
    let (w_str, h_str) = dims.split_once('x').or_else(|| dims.split_once('X'))?;
    let w = w_str.trim().parse::<i32>().ok()?;
    let h = h_str.trim().parse::<i32>().ok()?;
    let mhz = mhz_str.trim().parse::<i32>().ok()?;
    if w > 0 && h > 0 && mhz > 0 {
        Some((w, h, mhz))
    } else {
        None
    }
}

fn validate_prism_mode(mode: &str, field: &str) -> Result<(), ConfigError> {
    match mode {
        "auto" | "native-integer" | "native-fractional" | "supersample" => Ok(()),
        other => Err(ConfigError::Validation(format!(
            "{field} must be auto, native-integer, native-fractional, or supersample (got '{other}')"
        ))),
    }
}

fn validate_scale(scale: f64, field: &str) -> Result<(), ConfigError> {
    if !scale.is_finite() || !(0.5..=4.0).contains(&scale) {
        return Err(ConfigError::Validation(format!(
            "{field} must be finite and within [0.5, 4.0] (got {scale})"
        )));
    }
    Ok(())
}

fn validate_hex_color(value: &str, field: &str) -> Result<(), ConfigError> {
    let valid_len = value.len() == 7 || value.len() == 9;
    let valid_chars = value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if !valid_len || !valid_chars {
        return Err(ConfigError::Validation(format!(
            "{field} must be #RRGGBB or #RRGGBBAA hex (got '{value}')"
        )));
    }
    Ok(())
}

/// Parse strict `HH:MM` (24-hour) time into minutes since midnight `[0, 1439]`.
pub fn parse_hhmm(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    let (h_str, m_str) = trimmed.split_once(':')?;
    if h_str.len() != 2 || m_str.len() != 2 {
        return None;
    }
    let h = h_str.parse::<u16>().ok()?;
    let m = m_str.parse::<u16>().ok()?;
    if h >= 24 || m >= 60 {
        return None;
    }
    Some(h * 60 + m)
}

/// Evaluate scheduled light/dark preference at `now_min` (minutes since midnight).
pub fn desired_color_scheme_for_minute(
    now_min: u16,
    light_min: u16,
    dark_min: u16,
) -> &'static str {
    if light_min < dark_min {
        if now_min >= light_min && now_min < dark_min {
            "light"
        } else {
            "dark"
        }
    } else if now_min >= dark_min && now_min < light_min {
        "dark"
    } else {
        "light"
    }
}

fn canonicalize_key_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() == 1 {
        let ch = trimmed.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(ch.to_ascii_uppercase().to_string());
        }
        if ch.is_ascii_digit() {
            return Some(ch.to_string());
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "space" => "Space",
        "escape" | "esc" => "Escape",
        "return" | "enter" => "Return",
        "tab" => "Tab",
        "backspace" => "BackSpace",
        "delete" | "del" => "Delete",
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "home" => "Home",
        "end" => "End",
        "pageup" | "page_up" | "prior" => "PageUp",
        "pagedown" | "page_down" | "next" => "PageDown",
        "comma" | "," | "less" | "<" => "Comma",
        "period" | "." | "greater" | ">" => "Period",
        "bracketleft" | "[" | "braceleft" | "{" => "BracketLeft",
        "bracketright" | "]" | "braceright" | "}" => "BracketRight",
        "minus" | "-" | "underscore" | "_" => "Minus",
        "equal" | "=" | "plus" | "+" => "Equal",
        "slash" | "/" | "question" | "?" => "Slash",
        "semicolon" | ";" | "colon" | ":" => "Semicolon",
        "apostrophe" | "'" | "quotedbl" | "\"" => "Apostrophe",
        "grave" | "`" | "asciitilde" | "~" => "Grave",
        "backslash" | "\\" | "bar" | "|" => "Backslash",
        "print" | "printscreen" | "prtsc" | "sys_req" => "Print",
        other => {
            if let Some(rest) = other.strip_prefix('f')
                && let Ok(n) = rest.parse::<u8>()
                && (1..=12).contains(&n)
            {
                return Some(format!("F{n}"));
            }
            return None;
        }
    };
    Some(mapped.to_string())
}

/// Validate and normalize a keybinding combo like `Ctrl+Shift+Q` or `Super+D`.
pub fn validate_keybinding_spec(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("keybinding cannot be empty".to_string());
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_mod = false;
    let mut key: Option<String> = None;

    for part in trimmed.split('+') {
        let token = part.trim();
        if token.is_empty() {
            return Err(format!("invalid empty token in keybinding '{trimmed}'"));
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "super" | "logo" | "meta" | "mod4" => super_mod = true,
            _ => {
                if key.is_some() {
                    return Err(format!("multiple main keys in keybinding '{trimmed}'"));
                }
                key = Some(
                    canonicalize_key_token(token)
                        .ok_or_else(|| format!("unsupported key '{token}' in '{trimmed}'"))?,
                );
            }
        }
    }

    let key = key.ok_or_else(|| format!("missing main key in keybinding '{trimmed}'"))?;
    if !ctrl && !alt && !super_mod && !key.starts_with('F') && key != "Print" {
        return Err(format!(
            "keybinding '{trimmed}' must include Ctrl, Alt, Super, Print, or a function key"
        ));
    }
    if ctrl && alt && !shift && !super_mod && key.starts_with('F') {
        return Err(format!(
            "keybinding '{trimmed}' conflicts with reserved VT switch Ctrl+Alt+{key}"
        ));
    }

    let mut out = Vec::new();
    if ctrl {
        out.push("Ctrl".to_string());
    }
    if alt {
        out.push("Alt".to_string());
    }
    if shift {
        out.push("Shift".to_string());
    }
    if super_mod {
        out.push("Super".to_string());
    }
    out.push(key);
    Ok(out.join("+"))
}

fn strip_legacy_config_fields(root: &mut JsonValue) {
    if let Some(kb) = root.get_mut("keybindings").and_then(|v| v.as_object_mut()) {
        kb.remove("super_tap_launcher");
        // Removed 2026-12-18: the separate Emily voice-orb shortcut was dropped; only toggle_emily_text remains.
        kb.remove("toggle_emily");
    }
}

impl VeyraConfig {
    /// Parse raw TOML, perform any schema migrations, and validate every field.
    pub fn parse_and_validate_toml(raw: &str) -> Result<Self, ConfigError> {
        let user_toml: toml::Value = toml::from_str(raw)?;
        let mut root = serde_json::to_value(user_toml)?;
        strip_legacy_config_fields(&mut root);
        let mut cfg: Self = serde_json::from_value(root)?;
        cfg.migrate()?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Build the factory baseline configuration by overlaying `baseline_path`
    /// (when present and readable) onto compiled defaults, validating the result.
    pub fn baseline_or_default(baseline_path: Option<&Path>) -> Result<Self, ConfigError> {
        let base = Self::default();
        let Some(bp) = baseline_path.filter(|p| p.is_file()) else {
            return Ok(base);
        };
        let raw = fs::read_to_string(bp).map_err(|source| ConfigError::Io {
            path: bp.to_path_buf(),
            source,
        })?;
        Self::parse_and_validate_toml(&raw)
    }

    /// Parse user TOML overlaid on an optional read-only factory baseline, then
    /// migrate and validate the merged configuration strictly.
    pub fn parse_and_validate_with_baseline(
        raw: &str,
        baseline_path: Option<&Path>,
    ) -> Result<Self, ConfigError> {
        let base = Self::baseline_or_default(baseline_path)?;
        let user_toml: toml::Value = toml::from_str(raw)?;
        let user_json = serde_json::to_value(user_toml)?;
        let mut merged = serde_json::to_value(base)?;
        merge_json(&mut merged, &user_json);
        strip_legacy_config_fields(&mut merged);
        let mut cfg: Self = serde_json::from_value(merged)?;
        cfg.migrate()?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Apply forward schema migrations when `schema_version` evolves.
    pub fn migrate(&mut self) -> Result<(), ConfigError> {
        if self.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(ConfigError::UnsupportedSchemaVersion(self.schema_version));
        }
        Ok(())
    }

    /// Validate domain constraints across all unified sections.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.schema_version != CURRENT_SCHEMA_VERSION {
            return Err(ConfigError::UnsupportedSchemaVersion(self.schema_version));
        }
        validate_scale(self.display.default_scale, "display.default_scale")?;
        validate_prism_mode(
            &self.display.default_prism_mode,
            "display.default_prism_mode",
        )?;
        for (name, out) in &self.display.outputs {
            if name.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "display.outputs keys must be non-empty".to_string(),
                ));
            }
            validate_scale(out.scale, &format!("display.outputs.{name}.scale"))?;
            validate_prism_mode(
                &out.prism_mode,
                &format!("display.outputs.{name}.prism_mode"),
            )?;
            if !matches!(out.transform.as_str(), "normal" | "90" | "180" | "270") {
                return Err(ConfigError::Validation(format!(
                    "display.outputs.{name}.transform must be normal, 90, 180, or 270 (got '{}')",
                    out.transform
                )));
            }
            if let Some(ref mode_spec) = out.mode
                && !mode_spec.trim().is_empty()
                && parse_mode_string(mode_spec).is_none()
            {
                return Err(ConfigError::Validation(format!(
                    "display.outputs.{name}.mode must be WxH@MHz (got '{mode_spec}')"
                )));
            }
            if let Some(r) = out.render_scale
                && !(1..=8).contains(&r)
            {
                return Err(ConfigError::Validation(format!(
                    "display.outputs.{name}.render_scale must be within [1, 8] (got {r})"
                )));
            }
        }

        if self.input.xkb_layout.trim().is_empty() {
            return Err(ConfigError::Validation(
                "input.xkb_layout must not be empty".to_string(),
            ));
        }
        if !(100..=2000).contains(&self.input.repeat_delay_ms) {
            return Err(ConfigError::Validation(format!(
                "input.repeat_delay_ms must be within [100, 2000] (got {})",
                self.input.repeat_delay_ms
            )));
        }
        if !(1..=200).contains(&self.input.repeat_rate_hz) {
            return Err(ConfigError::Validation(format!(
                "input.repeat_rate_hz must be within [1, 200] (got {})",
                self.input.repeat_rate_hz
            )));
        }
        if !self.input.pointer_accel.is_finite()
            || !(-1.0..=1.0).contains(&self.input.pointer_accel)
        {
            return Err(ConfigError::Validation(format!(
                "input.pointer_accel must be within [-1.0, 1.0] (got {})",
                self.input.pointer_accel
            )));
        }
        if !matches!(self.input.ime_engine.as_str(), "fcitx5" | "none") {
            return Err(ConfigError::Validation(format!(
                "input.ime_engine must be 'fcitx5' or 'none' (got '{}')",
                self.input.ime_engine
            )));
        }

        if !matches!(self.appearance.color_scheme.as_str(), "dark" | "light") {
            return Err(ConfigError::Validation(format!(
                "appearance.color_scheme must be 'dark' or 'light' (got '{}')",
                self.appearance.color_scheme
            )));
        }
        let light_min = parse_hhmm(&self.appearance.light_mode_start).ok_or_else(|| {
            ConfigError::Validation(format!(
                "appearance.light_mode_start must be HH:MM (got '{}')",
                self.appearance.light_mode_start
            ))
        })?;
        let dark_min = parse_hhmm(&self.appearance.dark_mode_start).ok_or_else(|| {
            ConfigError::Validation(format!(
                "appearance.dark_mode_start must be HH:MM (got '{}')",
                self.appearance.dark_mode_start
            ))
        })?;
        if light_min == dark_min {
            return Err(ConfigError::Validation(
                "appearance.light_mode_start and appearance.dark_mode_start must differ"
                    .to_string(),
            ));
        }
        validate_hex_color(&self.appearance.accent_color, "appearance.accent_color")?;
        if self.appearance.font_family.trim().is_empty() {
            return Err(ConfigError::Validation(
                "appearance.font_family must not be empty".to_string(),
            ));
        }
        if !self.appearance.corner_radius.is_finite()
            || !(0.0..=48.0).contains(&self.appearance.corner_radius)
        {
            return Err(ConfigError::Validation(format!(
                "appearance.corner_radius must be within [0.0, 48.0] (got {})",
                self.appearance.corner_radius
            )));
        }
        if !self.appearance.blur_ignore_alpha.is_finite()
            || !(0.02..=0.95).contains(&self.appearance.blur_ignore_alpha)
        {
            return Err(ConfigError::Validation(format!(
                "appearance.blur_ignore_alpha must be within [0.02, 0.95] (got {})",
                self.appearance.blur_ignore_alpha
            )));
        }

        if !(0..=64).contains(&self.desktop.outer_gap)
            || !(0..=64).contains(&self.desktop.column_gap)
            || !(0..=64).contains(&self.desktop.row_gap)
        {
            return Err(ConfigError::Validation(
                "desktop gaps must be within [0, 64]".to_string(),
            ));
        }
        if !matches!(
            self.desktop.default_column_width.as_str(),
            "one-third" | "half" | "two-thirds" | "full"
        ) {
            return Err(ConfigError::Validation(format!(
                "desktop.default_column_width must be one-third, half, two-thirds, or full (got '{}')",
                self.desktop.default_column_width
            )));
        }
        if !(1..=100).contains(&self.desktop.default_column_width_percent) {
            return Err(ConfigError::Validation(format!(
                "desktop.default_column_width_percent must be within [1, 100] (got {})",
                self.desktop.default_column_width_percent
            )));
        }
        if !(1..=20).contains(&self.desktop.workspace_count) {
            return Err(ConfigError::Validation(format!(
                "desktop.workspace_count must be within [1, 20] (got {})",
                self.desktop.workspace_count
            )));
        }

        let r = self.shell.region.as_str();
        if !r.is_empty() && !(r.len() == 2 && r.bytes().all(|b| b.is_ascii_uppercase())) {
            return Err(ConfigError::Validation(format!(
                "shell.region must be empty or a 2-letter uppercase country code (got '{}')",
                self.shell.region
            )));
        }
        if !matches!(
            self.shell.date_format.as_str(),
            "ymd" | "dmy" | "mdy" | "iso"
        ) {
            return Err(ConfigError::Validation(format!(
                "shell.date_format must be ymd, dmy, mdy, or iso (got '{}')",
                self.shell.date_format
            )));
        }
        if !matches!(
            self.shell.bar_position.as_str(),
            "left" | "top" | "right" | "bottom"
        ) {
            return Err(ConfigError::Validation(format!(
                "shell.bar_position must be left, top, right, or bottom (got '{}')",
                self.shell.bar_position
            )));
        }
        if !matches!(self.shell.weather_unit.as_str(), "celsius" | "fahrenheit") {
            return Err(ConfigError::Validation(format!(
                "shell.weather_unit must be 'celsius' or 'fahrenheit' (got '{}')",
                self.shell.weather_unit
            )));
        }
        if !matches!(
            self.power.power_profile.as_str(),
            "power-saver" | "balanced" | "performance"
        ) {
            return Err(ConfigError::Validation(format!(
                "power.power_profile must be power-saver, balanced, or performance (got '{}')",
                self.power.power_profile
            )));
        }
        if !self.services.audio_default_step.is_finite()
            || !(0.01..=0.25).contains(&self.services.audio_default_step)
        {
            return Err(ConfigError::Validation(format!(
                "services.audio_default_step must be within [0.01, 0.25] (got {})",
                self.services.audio_default_step
            )));
        }
        let bt_adapter = self.services.bluetooth_adapter.trim();
        if !bt_adapter.is_empty() && !bt_adapter.eq_ignore_ascii_case("auto") {
            let parts: Vec<&str> = bt_adapter.split(':').collect();
            let valid_mac = parts.len() == 6
                && parts
                    .iter()
                    .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()));
            if !valid_mac {
                return Err(ConfigError::Validation(format!(
                    "services.bluetooth_adapter must be empty, 'auto', or XX:XX:XX:XX:XX:XX MAC (got '{}')",
                    self.services.bluetooth_adapter
                )));
            }
        }
        if !(640..=7680).contains(&self.remote.virtual_width) {
            return Err(ConfigError::Validation(format!(
                "remote.virtual_width must be within [640, 7680] (got {})",
                self.remote.virtual_width
            )));
        }
        if !(480..=4320).contains(&self.remote.virtual_height) {
            return Err(ConfigError::Validation(format!(
                "remote.virtual_height must be within [480, 4320] (got {})",
                self.remote.virtual_height
            )));
        }
        if !(24..=240).contains(&self.remote.virtual_refresh_hz) {
            return Err(ConfigError::Validation(format!(
                "remote.virtual_refresh_hz must be within [24, 240] (got {})",
                self.remote.virtual_refresh_hz
            )));
        }
        validate_scale(self.remote.virtual_scale, "remote.virtual_scale")?;

        if !matches!(self.emily.harness.as_str(), "opencode" | "hermes") {
            return Err(ConfigError::Validation(format!(
                "emily.harness must be 'opencode' or 'hermes' (got '{}')",
                self.emily.harness
            )));
        }
        if !self.emily.wake_sensitivity.is_finite()
            || !(0.0..=1.0).contains(&self.emily.wake_sensitivity)
        {
            return Err(ConfigError::Validation(format!(
                "emily.wake_sensitivity must be within [0.0, 1.0] (got {})",
                self.emily.wake_sensitivity
            )));
        }
        if !matches!(
            self.emily.reasoning_effort.as_str(),
            "low" | "medium" | "high"
        ) {
            return Err(ConfigError::Validation(format!(
                "emily.reasoning_effort must be 'low', 'medium', or 'high' (got '{}')",
                self.emily.reasoning_effort
            )));
        }
        if !matches!(
            self.emily.speaker_verify_policy.as_str(),
            "off" | "sensitive_only" | "strict"
        ) {
            return Err(ConfigError::Validation(format!(
                "emily.speaker_verify_policy must be 'off', 'sensitive_only', or 'strict' (got '{}')",
                self.emily.speaker_verify_policy
            )));
        }
        if !matches!(self.emily.tts_backend.as_str(), "local" | "cloud" | "off") {
            return Err(ConfigError::Validation(format!(
                "emily.tts_backend must be 'local', 'cloud', or 'off' (got '{}')",
                self.emily.tts_backend
            )));
        }
        if self.emily.lock_screen_policy != "fail_closed" {
            return Err(ConfigError::Validation(format!(
                "emily.lock_screen_policy must be 'fail_closed' (got '{}')",
                self.emily.lock_screen_policy
            )));
        }
        if !(1..=1440).contains(&self.emily.session_idle_new_minutes) {
            return Err(ConfigError::Validation(format!(
                "emily.session_idle_new_minutes must be within [1, 1440] (got {})",
                self.emily.session_idle_new_minutes
            )));
        }

        let mut seen_combos: BTreeMap<String, &'static str> = BTreeMap::new();
        for (action, raw_spec) in self.keybindings.action_entries() {
            let normalized = validate_keybinding_spec(raw_spec)
                .map_err(|msg| ConfigError::Validation(format!("keybindings.{action}: {msg}")))?;
            if let Some(prev_action) = seen_combos.insert(normalized.clone(), action) {
                return Err(ConfigError::Validation(format!(
                    "keybindings.{action} ('{normalized}') duplicates keybindings.{prev_action}"
                )));
            }
        }
        Ok(())
    }

    /// Render the full configuration as human-readable TOML.
    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        let body = toml::to_string_pretty(self)?;
        Ok(format!(
            "# Veyra Desktop unified configuration (ADR-014)\n# Authoritative owner: veyra-services (org.veyra.Services1)\n\n{body}"
        ))
    }

    /// Persist atomically to `path` via temp-file + `sync_all` + `rename`.
    pub fn save_atomic(&self, path: &Path) -> Result<u64, ConfigError> {
        self.validate()?;
        let rendered = self.to_toml_string()?;
        let bytes = rendered.as_bytes();
        let hash = content_hash(bytes);

        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
            path: parent.to_path_buf(),
            source,
        })?;

        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_name = format!(
            ".{}.tmp.{pid}.{nanos}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config.toml")
        );
        let tmp_path = parent.join(tmp_name);

        let write_result = (|| -> Result<(), std::io::Error> {
            let mut file = fs::File::create(&tmp_path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::rename(&tmp_path, path)?;
            Ok(())
        })();

        if let Err(source) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(ConfigError::Io {
                path: path.to_path_buf(),
                source,
            });
        }

        Ok(hash)
    }

    /// Load and validate `path`, or write defaults cleanly when `path` does not exist yet.
    pub fn load_or_create(path: &Path) -> Result<(Self, u64), ConfigError> {
        Self::load_with_baseline(path, Some(&default_baseline_path()))
    }

    /// Load and validate `path` overlaid atop `baseline_path`, or create `path` from
    /// `baseline_path` (without modifying `baseline_path`) when `path` does not exist.
    pub fn load_with_baseline(
        path: &Path,
        baseline_path: Option<&Path>,
    ) -> Result<(Self, u64), ConfigError> {
        if path.exists() {
            let raw = fs::read_to_string(path).map_err(|source| ConfigError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            let hash = content_hash(raw.as_bytes());
            let cfg = Self::parse_and_validate_with_baseline(&raw, baseline_path)?;
            Ok((cfg, hash))
        } else {
            let cfg = Self::baseline_or_default(baseline_path)?;
            let hash = cfg.save_atomic(path)?;
            Ok((cfg, hash))
        }
    }

    /// Query a field by dot-separated key path (e.g. `appearance.color_scheme`).
    pub fn get_value_json(&self, dot_path: &str) -> Result<JsonValue, ConfigError> {
        let trimmed = dot_path.trim();
        if trimmed.is_empty() {
            return Ok(serde_json::to_value(self)?);
        }
        let root = serde_json::to_value(self)?;
        let mut cursor = &root;
        for seg in trimmed.split('.') {
            if seg.is_empty() {
                return Err(ConfigError::UnknownKey(dot_path.to_string()));
            }
            cursor = cursor
                .get(seg)
                .ok_or_else(|| ConfigError::UnknownKey(dot_path.to_string()))?;
        }
        Ok(cursor.clone())
    }

    /// Return the configured wallpaper override for `"light"` or `"dark"` mode.
    pub fn wallpaper_for_color_scheme(&self, scheme: &str) -> &str {
        match scheme {
            "light" => &self.shell.wallpaper_light_path,
            _ => &self.shell.wallpaper_dark_path,
        }
    }

    fn sync_active_wallpaper_for_slot(&mut self) {
        if !self.shell.wallpaper_path.is_empty() {
            if self.appearance.color_scheme == "light" {
                self.shell.wallpaper_light_path = self.shell.wallpaper_path.clone();
            } else {
                self.shell.wallpaper_dark_path = self.shell.wallpaper_path.clone();
            }
        }
    }

    /// Update a field at `dot_path`, validate the resulting config strictly, and return it.
    pub fn set_value_json(&self, dot_path: &str, value: JsonValue) -> Result<Self, ConfigError> {
        let segs: Vec<&str> = dot_path.split('.').collect();
        if segs.is_empty() || segs.iter().any(|s| s.is_empty()) {
            return Err(ConfigError::UnknownKey(dot_path.to_string()));
        }

        let mut root = serde_json::to_value(self)?;
        set_json_dot_path(&mut root, &segs, value, dot_path)?;

        let mut next: Self = serde_json::from_value(root)?;
        match dot_path {
            "appearance.color_scheme"
                if next.appearance.color_scheme != self.appearance.color_scheme =>
            {
                let target = next
                    .wallpaper_for_color_scheme(&next.appearance.color_scheme)
                    .to_string();
                if !target.is_empty() {
                    next.shell.wallpaper_path = target;
                }
            }
            "shell.wallpaper_dark_path"
                if next.appearance.color_scheme == "dark"
                    && !next.shell.wallpaper_dark_path.is_empty() =>
            {
                next.shell.wallpaper_path = next.shell.wallpaper_dark_path.clone();
            }
            "shell.wallpaper_light_path"
                if next.appearance.color_scheme == "light"
                    && !next.shell.wallpaper_light_path.is_empty() =>
            {
                next.shell.wallpaper_path = next.shell.wallpaper_light_path.clone();
            }
            "shell.wallpaper_path" => next.sync_active_wallpaper_for_slot(),
            _ => {}
        }

        next.validate()?;
        Ok(next)
    }

    /// Apply a partial JSON object merge onto `self` and validate strictly.
    pub fn patch_from_json(&self, patch: &JsonValue) -> Result<Self, ConfigError> {
        if !patch.is_object() {
            return Err(ConfigError::Validation(
                "patch payload must be a JSON object".to_string(),
            ));
        }
        let shell_patch = patch.get("shell").and_then(|v| v.as_object());
        let explicit_wall = shell_patch.is_some_and(|s| s.contains_key("wallpaper_path"));
        let explicit_dark = shell_patch.is_some_and(|s| s.contains_key("wallpaper_dark_path"));
        let explicit_light = shell_patch.is_some_and(|s| s.contains_key("wallpaper_light_path"));

        let mut root = serde_json::to_value(self)?;
        merge_json(&mut root, patch);
        let mut next: Self = serde_json::from_value(root)?;

        if !explicit_wall
            && (next.appearance.color_scheme != self.appearance.color_scheme
                || (explicit_dark && next.appearance.color_scheme == "dark")
                || (explicit_light && next.appearance.color_scheme == "light"))
        {
            let target = next
                .wallpaper_for_color_scheme(&next.appearance.color_scheme)
                .to_string();
            if !target.is_empty() {
                next.shell.wallpaper_path = target;
            }
        } else if explicit_wall && !explicit_dark && !explicit_light {
            next.sync_active_wallpaper_for_slot();
        }

        next.validate()?;
        Ok(next)
    }

    /// Compute sorted leaf dot-paths that differ between `before` and `after`.
    pub fn diff_keys(before: &Self, after: &Self) -> Vec<String> {
        let Ok(lhs) = serde_json::to_value(before) else {
            return Vec::new();
        };
        let Ok(rhs) = serde_json::to_value(after) else {
            return Vec::new();
        };
        let mut changed = Vec::new();
        collect_json_diffs("", &lhs, &rhs, &mut changed);
        changed.sort();
        changed.dedup();
        changed
    }
}

fn set_json_dot_path(
    node: &mut JsonValue,
    segs: &[&str],
    value: JsonValue,
    full_path: &str,
) -> Result<(), ConfigError> {
    if segs.len() == 1 {
        let Some(obj) = node.as_object_mut() else {
            return Err(ConfigError::UnknownKey(full_path.to_string()));
        };
        obj.insert(segs[0].to_string(), value);
        return Ok(());
    }

    let is_display_outputs = full_path.starts_with("display.outputs.");
    let Some(obj) = node.as_object_mut() else {
        return Err(ConfigError::UnknownKey(full_path.to_string()));
    };

    if let Some(child) = obj.get_mut(segs[0]) {
        return set_json_dot_path(child, &segs[1..], value, full_path);
    }

    // Allow initializing a per-output record automatically when setting display.outputs.<NAME>.<field>.
    if is_display_outputs && segs.len() == 2 {
        let mut output_obj = serde_json::to_value(OutputDisplayConfig::default())?;
        set_json_dot_path(&mut output_obj, &segs[1..], value, full_path)?;
        obj.insert(segs[0].to_string(), output_obj);
        return Ok(());
    }

    Err(ConfigError::UnknownKey(full_path.to_string()))
}

fn merge_json(target: &mut JsonValue, patch: &JsonValue) {
    if let (Some(target_map), Some(patch_map)) = (target.as_object_mut(), patch.as_object()) {
        for (k, v) in patch_map {
            match target_map.get_mut(k) {
                Some(existing) if existing.is_object() && v.is_object() => {
                    merge_json(existing, v);
                }
                _ => {
                    target_map.insert(k.clone(), v.clone());
                }
            }
        }
    } else {
        *target = patch.clone();
    }
}

fn collect_json_diffs(prefix: &str, lhs: &JsonValue, rhs: &JsonValue, out: &mut Vec<String>) {
    if lhs == rhs {
        return;
    }
    if let (Some(lmap), Some(rmap)) = (lhs.as_object(), rhs.as_object()) {
        for (k, lv) in lmap {
            let path = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            match rmap.get(k) {
                Some(rv) => collect_json_diffs(&path, lv, rv, out),
                None => out.push(path),
            }
        }
        for (k, _) in rmap {
            if !lmap.contains_key(k) {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                out.push(path);
            }
        }
    } else if !prefix.is_empty() {
        out.push(prefix.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_toml_roundtrip_passes_validation() {
        let cfg = VeyraConfig::default();
        cfg.validate().expect("default config validates");
        let toml_text = cfg.to_toml_string().expect("serialize TOML");
        let parsed = VeyraConfig::parse_and_validate_toml(&toml_text).expect("parse back TOML");
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn validation_rejects_invalid_scale_color_gaps_and_unknown_keys() {
        let cfg = VeyraConfig::default();
        assert!(
            cfg.set_value_json("display.default_scale", serde_json::json!(9.0))
                .is_err()
        );
        assert!(
            cfg.set_value_json("display.default_scale", serde_json::json!(0.1))
                .is_err()
        );
        assert!(
            cfg.set_value_json("display.default_prism_mode", serde_json::json!("bogus"))
                .is_err()
        );
        assert!(
            cfg.set_value_json("appearance.accent_color", serde_json::json!("notacolor"))
                .is_err()
        );
        assert!(
            cfg.set_value_json("desktop.outer_gap", serde_json::json!(-4))
                .is_err()
        );
        assert!(
            cfg.set_value_json("appearance.nonexistent", serde_json::json!(true))
                .is_err()
        );
        assert!(
            cfg.set_value_json("desktop.default_column_width_percent", serde_json::json!(0))
                .is_err()
        );
        assert!(
            cfg.set_value_json(
                "desktop.default_column_width_percent",
                serde_json::json!(101)
            )
            .is_err()
        );
        assert!(
            cfg.set_value_json(
                "desktop.default_column_width_percent",
                serde_json::json!(75)
            )
            .is_ok()
        );
        assert!(VeyraConfig::parse_and_validate_toml("unknown_top_key = 1\n").is_err());
        assert!(VeyraConfig::parse_and_validate_toml("schema_version = 99\n").is_err());
    }

    #[test]
    fn atomic_save_leaves_no_temp_files_and_supports_all_sections() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("veyra").join("config.toml");

        let (cfg, _) = VeyraConfig::load_or_create(&path).expect("create initial config");
        assert_eq!(cfg.desktop.default_column_width_percent, 80);
        let updated = cfg
            .patch_from_json(&serde_json::json!({
                "display": {
                    "default_scale": 1.5,
                    "outputs": {
                        "HDMI-A-3": { "scale": 1.5, "prism_mode": "supersample", "render_scale": 3 }
                    }
                },
                "input": { "xkb_layout": "us,cn", "natural_scroll": true, "ime_enabled": true },
                "appearance": { "color_scheme": "light", "corner_radius": 16.0, "dynamic_wallpaper_colors": true },
                "desktop": { "outer_gap": 14, "column_gap": 18, "default_column_width_percent": 65 },
                "shell": { "language": "zh_CN", "bar_position": "top", "weather_location": "31.2304,121.4737", "default_apps": { "web": "firefox.desktop" } },
                "power": { "idle_lock_seconds": 600, "idle_suspend_seconds": 1800 },
                "services": { "notifications_dnd": true }
            }))
            .expect("patch all 7 sections");

        let changed = VeyraConfig::diff_keys(&cfg, &updated);
        assert!(changed.contains(&"appearance.color_scheme".to_string()));
        assert!(changed.contains(&"display.default_scale".to_string()));
        assert!(changed.contains(&"shell.bar_position".to_string()));

        let hash = updated.save_atomic(&path).expect("save atomic");
        let (reloaded, reloaded_hash) = VeyraConfig::load_or_create(&path).expect("reload");
        assert_eq!(hash, reloaded_hash);
        assert_eq!(reloaded, updated);
        assert_eq!(
            reloaded
                .get_value_json("display.outputs.HDMI-A-3.render_scale")
                .expect("get nested output value"),
            serde_json::json!(3)
        );

        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
    }

    #[test]
    fn color_scheme_schedule_helpers_and_validation() {
        assert_eq!(parse_hhmm("07:00"), Some(420));
        assert_eq!(parse_hhmm("19:30"), Some(1170));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("7:00"), None);

        assert_eq!(desired_color_scheme_for_minute(419, 420, 1140), "dark");
        assert_eq!(desired_color_scheme_for_minute(420, 420, 1140), "light");
        assert_eq!(desired_color_scheme_for_minute(1139, 420, 1140), "light");
        assert_eq!(desired_color_scheme_for_minute(1140, 420, 1140), "dark");
        // Night-first window (e.g. light 20:00 -> dark 06:00)
        assert_eq!(desired_color_scheme_for_minute(360, 1200, 360), "dark");
        assert_eq!(desired_color_scheme_for_minute(1200, 1200, 360), "light");

        let cfg = VeyraConfig::default();
        assert!(
            cfg.clone()
                .set_value_json("appearance.light_mode_start", serde_json::json!("99:00"))
                .is_err()
        );
        assert!(
            cfg.clone()
                .set_value_json("appearance.dark_mode_start", serde_json::json!("07:00"))
                .is_err()
        );
        assert!(
            cfg.patch_from_json(&serde_json::json!({
                "appearance": {
                    "auto_color_scheme_schedule": true,
                    "light_mode_start": "06:30",
                    "dark_mode_start": "18:30"
                }
            }))
            .is_ok()
        );
    }

    #[test]
    fn keybindings_validation_normalizes_and_blocks_conflicts() {
        assert_eq!(
            validate_keybinding_spec("ctrl+shift+q").unwrap(),
            "Ctrl+Shift+Q"
        );
        assert_eq!(validate_keybinding_spec("super+d").unwrap(), "Super+D");
        assert_eq!(validate_keybinding_spec("print").unwrap(), "Print");
        assert_eq!(
            validate_keybinding_spec("shift+super+s").unwrap(),
            "Shift+Super+S"
        );
        assert_eq!(
            validate_keybinding_spec("Ctrl+Alt+F2").unwrap_err(),
            "keybinding 'Ctrl+Alt+F2' conflicts with reserved VT switch Ctrl+Alt+F2"
        );
        assert!(validate_keybinding_spec("Ctrl").is_err());

        let cfg = VeyraConfig::default();
        assert_eq!(cfg.keybindings.capture_region, "Shift+Super+S");
        assert_eq!(cfg.keybindings.capture_fullscreen, "Print");
        // Setting focus_left to the same combo as close_focused must fail duplicate detection
        assert!(
            cfg.clone()
                .set_value_json("keybindings.focus_left", serde_json::json!("Super+X"))
                .is_err()
        );
        assert!(
            cfg.clone()
                .set_value_json("keybindings.focus_left", serde_json::json!("Print"))
                .is_err()
        );
        let updated = cfg
            .set_value_json("keybindings.close_focused", serde_json::json!("Ctrl+Shift+Q"))
            .expect("valid custom keybinding");
        assert_eq!(updated.keybindings.close_focused, "Ctrl+Shift+Q");
    }

    #[test]
    fn load_with_baseline_merges_factory_defaults_when_user_config_missing() {
        let temp = tempfile::tempdir().expect("tempdir");
        let baseline_path = temp.path().join("etc/veyra/defaults.toml");
        fs::create_dir_all(baseline_path.parent().unwrap()).unwrap();
        let baseline_toml = r##"
schema_version = 1

[appearance]
color_scheme = "light"
accent_color = "#f38ba8"

[display]
default_scale = 2.0
"##;
        fs::write(&baseline_path, baseline_toml).unwrap();

        let user_path = temp.path().join("home/.config/veyra/config.toml");
        let (cfg, _) = VeyraConfig::load_with_baseline(&user_path, Some(&baseline_path))
            .expect("load missing user config from factory baseline");

        assert_eq!(cfg.appearance.color_scheme, "light");
        assert_eq!(cfg.appearance.accent_color, "#f38ba8");
        assert_eq!(cfg.display.default_scale, 2.0);
        assert!(user_path.exists());
        assert_eq!(
            fs::read_to_string(&baseline_path).unwrap(),
            baseline_toml,
            "factory baseline file must remain unmodified"
        );
    }

    #[test]
    fn load_with_baseline_user_partial_override_wins_over_factory_baseline() {
        let temp = tempfile::tempdir().expect("tempdir");
        let baseline_path = temp.path().join("defaults.toml");
        fs::write(
            &baseline_path,
            r##"
schema_version = 1

[appearance]
color_scheme = "light"
accent_color = "#f38ba8"

[display]
default_scale = 2.0
"##,
        )
        .unwrap();

        let user_path = temp.path().join("config.toml");
        fs::write(
            &user_path,
            r##"
schema_version = 1

[appearance]
color_scheme = "dark"
"##,
        )
        .unwrap();

        let (cfg, _) = VeyraConfig::load_with_baseline(&user_path, Some(&baseline_path))
            .expect("load partial user config merged onto factory baseline");

        assert_eq!(cfg.appearance.color_scheme, "dark");
        assert_eq!(cfg.appearance.accent_color, "#f38ba8");
        assert_eq!(cfg.display.default_scale, 2.0);
    }

    #[test]
    fn load_with_baseline_reset_restores_factory_defaults_without_mutating_baseline() {
        let temp = tempfile::tempdir().expect("tempdir");
        let baseline_path = temp.path().join("defaults.toml");
        let baseline_toml = r##"
schema_version = 1

[appearance]
accent_color = "#f38ba8"
"##;
        fs::write(&baseline_path, baseline_toml).unwrap();

        let restored = VeyraConfig::baseline_or_default(Some(&baseline_path))
            .expect("restore baseline defaults");
        assert_eq!(restored.appearance.accent_color, "#f38ba8");
        assert_eq!(restored.appearance.color_scheme, "dark");
        assert_eq!(fs::read_to_string(&baseline_path).unwrap(), baseline_toml);
    }

    #[test]
    fn shell_region_and_date_format_validation() {
        let cfg = VeyraConfig::default();
        assert_eq!(cfg.shell.region, "CN");
        assert_eq!(cfg.shell.date_format, "ymd");

        let updated = cfg
            .clone()
            .patch_from_json(&serde_json::json!({
                "shell": {
                    "region": "MY",
                    "date_format": "dmy"
                }
            }))
            .expect("valid region and date_format");
        assert_eq!(updated.shell.region, "MY");
        assert_eq!(updated.shell.date_format, "dmy");

        assert!(
            cfg.clone()
                .set_value_json("shell.region", serde_json::json!("my"))
                .is_err()
        );
        assert!(
            cfg.clone()
                .set_value_json("shell.region", serde_json::json!("MYS"))
                .is_err()
        );
        assert!(
            cfg.set_value_json("shell.date_format", serde_json::json!("rfc"))
                .is_err()
        );
    }

    #[test]
    fn dark_and_light_wallpapers_follow_color_scheme_and_schedule_transitions() {
        let mut cfg = VeyraConfig::default();
        cfg.appearance.color_scheme = "dark".to_string();
        cfg.shell.wallpaper_path = "/tmp/fallback.png".to_string();

        // Setting light wallpaper while in dark mode updates only wallpaper_light_path.
        let cfg = cfg
            .set_value_json("shell.wallpaper_light_path", serde_json::json!("/tmp/light.png"))
            .expect("set light wallpaper");
        assert_eq!(cfg.shell.wallpaper_light_path, "/tmp/light.png");
        assert_eq!(cfg.shell.wallpaper_path, "/tmp/fallback.png");

        // Setting dark wallpaper while in dark mode updates both wallpaper_dark_path and active wallpaper_path.
        let cfg = cfg
            .set_value_json("shell.wallpaper_dark_path", serde_json::json!("/tmp/dark.png"))
            .expect("set dark wallpaper");
        assert_eq!(cfg.shell.wallpaper_dark_path, "/tmp/dark.png");
        assert_eq!(cfg.shell.wallpaper_path, "/tmp/dark.png");

        // Schedule-driven color_scheme flip via set_value_json automatically switches active wallpaper_path.
        let light_cfg = cfg
            .set_value_json("appearance.color_scheme", serde_json::json!("light"))
            .expect("switch to light via set_value_json");
        assert_eq!(light_cfg.shell.wallpaper_path, "/tmp/light.png");
        let diff = VeyraConfig::diff_keys(&cfg, &light_cfg);
        assert!(diff.contains(&"appearance.color_scheme".to_string()));
        assert!(diff.contains(&"shell.wallpaper_path".to_string()));

        // Manual UI toggle via patch_from_json flips back to dark wallpaper cleanly.
        let dark_cfg = light_cfg
            .patch_from_json(&serde_json::json!({
                "appearance": { "color_scheme": "dark" }
            }))
            .expect("switch back to dark via patch_from_json");
        assert_eq!(dark_cfg.shell.wallpaper_path, "/tmp/dark.png");

        // Legacy direct shell.wallpaper_path update mirrors into the currently active mode slot.
        let custom_dark = dark_cfg
            .set_value_json("shell.wallpaper_path", serde_json::json!("/tmp/custom-dark.png"))
            .expect("legacy wallpaper_path update");
        assert_eq!(custom_dark.shell.wallpaper_dark_path, "/tmp/custom-dark.png");
        assert_eq!(custom_dark.shell.wallpaper_light_path, "/tmp/light.png");

        // When target mode wallpaper is empty, switching preserves existing wallpaper_path.
        let mut no_light = VeyraConfig::default();
        no_light.appearance.color_scheme = "dark".to_string();
        no_light.shell.wallpaper_path = "/tmp/shared.png".to_string();
        let switched = no_light
            .set_value_json("appearance.color_scheme", serde_json::json!("light"))
            .expect("switch without light override");
        assert_eq!(switched.shell.wallpaper_path, "/tmp/shared.png");
    }

    #[test]
    fn legacy_toggle_emily_field_is_stripped_on_load() {
        let legacy_toml = r#"
schema_version = 1

[keybindings]
toggle_emily = "Super+A"
toggle_emily_text = "Shift+Super+A"
"#;
        let parsed = VeyraConfig::parse_and_validate_toml(legacy_toml)
            .expect("legacy toggle_emily field should migrate cleanly");
        assert_eq!(parsed.keybindings.toggle_emily_text, "Shift+Super+A");
        let rendered = parsed.to_toml_string().expect("serialize");
        assert!(!rendered.contains("toggle_emily ="));
    }

    #[test]
    fn legacy_super_tap_launcher_field_is_stripped_on_load() {
        let legacy_toml = r#"
schema_version = 1

[keybindings]
super_tap_launcher = true
toggle_launcher = "Super+Space"
"#;
        let parsed = VeyraConfig::parse_and_validate_toml(legacy_toml)
            .expect("legacy super_tap_launcher field should migrate cleanly");
        assert_eq!(parsed.keybindings.toggle_launcher, "Super+Space");
        let rendered = parsed.to_toml_string().expect("serialize");
        assert!(!rendered.contains("super_tap_launcher"));

        let merged = VeyraConfig::parse_and_validate_with_baseline(legacy_toml, None)
            .expect("legacy baseline parse should strip super_tap_launcher");
        assert_eq!(merged.keybindings.toggle_launcher, "Super+Space");
    }

    #[test]
    fn input_num_lock_defaults_false_and_roundtrips() {
        let cfg = VeyraConfig::default();
        assert!(!cfg.input.num_lock);
        let updated = cfg
            .set_value_json("input.num_lock", serde_json::json!(true))
            .expect("enable input.num_lock");
        assert!(updated.input.num_lock);
        let toml_str = updated.to_toml_string().expect("serialize");
        let reparsed = VeyraConfig::parse_and_validate_toml(&toml_str).expect("reparse");
        assert!(reparsed.input.num_lock);
    }

    #[test]
    fn stage2_output_schema_is_backwards_compatible_and_validates_fields() {
        let legacy_toml = r#"
schema_version = 1

[display.outputs."DP-2"]
scale = 1.5
prism_mode = "supersample"
render_scale = 3
"#;
        let parsed = VeyraConfig::parse_and_validate_toml(legacy_toml)
            .expect("legacy display.outputs table should parse without Stage 2 fields");
        let dp2 = parsed.display.outputs.get("DP-2").expect("DP-2");
        assert!(dp2.enabled);
        assert_eq!(dp2.x, None);
        assert_eq!(dp2.y, None);
        assert_eq!(dp2.mode, None);
        assert_eq!(dp2.transform, "normal");
        assert_eq!(parsed.keybindings.move_window_to_output, "Shift+Super+O");

        let stage2_toml = r#"
schema_version = 1

[display.outputs."HDMI-A-3"]
enabled = true
x = 1920
y = 120
mode = "3840x2160@60000"
transform = "90"
scale = 2.0
prism_mode = "native-integer"
"#;
        let parsed2 =
            VeyraConfig::parse_and_validate_toml(stage2_toml).expect("valid Stage 2 config");
        let hdmi = parsed2.display.outputs.get("HDMI-A-3").expect("HDMI-A-3");
        assert_eq!(hdmi.x, Some(1920));
        assert_eq!(hdmi.y, Some(120));
        assert_eq!(hdmi.mode.as_deref(), Some("3840x2160@60000"));
        assert_eq!(hdmi.transform, "90");
        assert_eq!(parse_mode_string("3840x2160@60000"), Some((3840, 2160, 60000)));
        assert_eq!(parse_mode_string("bad-mode"), None);

        assert!(
            parsed2
                .clone()
                .set_value_json("display.outputs.HDMI-A-3.transform", serde_json::json!("45"))
                .is_err()
        );
        assert!(
            parsed2
                .set_value_json("display.outputs.HDMI-A-3.mode", serde_json::json!("1920x1080"))
                .is_err()
        );
    }

    #[test]
    fn remote_config_defaults_roundtrip_and_validates() {
        let cfg = VeyraConfig::default();
        assert!(cfg.remote.virtual_display_enabled);
        assert_eq!(cfg.remote.virtual_width, 1920);
        assert_eq!(cfg.remote.virtual_height, 1200);
        assert_eq!(cfg.remote.virtual_refresh_hz, 60);
        assert!((cfg.remote.virtual_scale - 1.0).abs() < 1e-6);
        assert!(!cfg.remote.exclusive_physical_dpms);
        assert!(cfg.remote.allow_lock_screen);

        let updated = cfg
            .set_value_json("remote.virtual_width", serde_json::json!(2560))
            .expect("set remote.virtual_width")
            .set_value_json("remote.virtual_height", serde_json::json!(1600))
            .expect("set remote.virtual_height")
            .set_value_json("remote.virtual_scale", serde_json::json!(2.0))
            .expect("set remote.virtual_scale");
        let toml_str = updated.to_toml_string().expect("serialize");
        let reparsed = VeyraConfig::parse_and_validate_toml(&toml_str).expect("reparse");
        assert_eq!(reparsed.remote.virtual_width, 2560);
        assert_eq!(reparsed.remote.virtual_height, 1600);
        assert!((reparsed.remote.virtual_scale - 2.0).abs() < 1e-6);

        assert!(
            updated
                .clone()
                .set_value_json("remote.virtual_width", serde_json::json!(320))
                .is_err()
        );
        assert!(
            updated
                .clone()
                .set_value_json("remote.virtual_height", serde_json::json!(5000))
                .is_err()
        );
        assert!(
            updated
                .clone()
                .set_value_json("remote.virtual_refresh_hz", serde_json::json!(10))
                .is_err()
        );
        assert!(
            updated
                .set_value_json("remote.virtual_scale", serde_json::json!(8.0))
                .is_err()
        );
    }

    #[test]
    fn emily_config_defaults_roundtrip_and_rejects_secrets() {
        let cfg = VeyraConfig::default();
        assert!(!cfg.emily.enabled);
        assert!(!cfg.emily.continuous_conversation);
        assert_eq!(cfg.emily.reasoning_effort, "low");
        assert_eq!(cfg.emily.harness, "opencode");
        assert_eq!(cfg.emily.speaker_verify_policy, "sensitive_only");
        assert_eq!(cfg.emily.tts_backend, "local");
        assert_eq!(cfg.emily.lock_screen_policy, "fail_closed");
        assert_eq!(cfg.emily.session_idle_new_minutes, 30);

        let updated = cfg
            .set_value_json("emily.enabled", serde_json::json!(true))
            .expect("set emily.enabled")
            .set_value_json("emily.provider", serde_json::json!("deepseek"))
            .expect("set emily.provider")
            .set_value_json(
                "emily.base_url",
                serde_json::json!("https://api.deepseek.com/v1"),
            )
            .expect("set emily.base_url")
            .set_value_json("emily.model", serde_json::json!("deepseek-chat"))
            .expect("set emily.model")
            .set_value_json("emily.tts_backend", serde_json::json!("cloud"))
            .expect("set emily.tts_backend")
            .set_value_json("emily.continuous_conversation", serde_json::json!(true))
            .expect("set emily.continuous_conversation")
            .set_value_json("emily.reasoning_effort", serde_json::json!("medium"))
            .expect("set emily.reasoning_effort");
        let toml_str = updated.to_toml_string().expect("serialize");
        let reparsed = VeyraConfig::parse_and_validate_toml(&toml_str).expect("reparse");
        assert!(reparsed.emily.enabled);
        assert!(reparsed.emily.continuous_conversation);
        assert_eq!(reparsed.emily.reasoning_effort, "medium");
        assert_eq!(reparsed.emily.provider, "deepseek");
        assert_eq!(reparsed.emily.model, "deepseek-chat");
        assert_eq!(reparsed.emily.tts_backend, "cloud");

        // Secret keys must never be accepted into config.toml (`deny_unknown_fields`).
        let secret_toml = r#"
[emily]
enabled = true
llm_api_key = "sk-bad"
"#;
        assert!(VeyraConfig::parse_and_validate_toml(secret_toml).is_err());

        // Validation guards.
        assert!(
            updated
                .clone()
                .set_value_json("emily.harness", serde_json::json!("unknown"))
                .is_err()
        );
        assert!(
            updated
                .clone()
                .set_value_json("emily.wake_sensitivity", serde_json::json!(1.5))
                .is_err()
        );
        assert!(
            updated
                .clone()
                .set_value_json("emily.lock_screen_policy", serde_json::json!("allow"))
                .is_err()
        );
        assert!(
            updated
                .clone()
                .set_value_json("emily.reasoning_effort", serde_json::json!("extreme"))
                .is_err()
        );
        assert!(
            updated
                .clone()
                .set_value_json("emily.session_idle_new_minutes", serde_json::json!(0))
                .is_err()
        );
    }

    #[test]
    fn bluetooth_adapter_config_defaults_roundtrip_and_validates() {
        let cfg = VeyraConfig::default();
        assert_eq!(cfg.services.bluetooth_adapter, "");

        let updated = cfg
            .set_value_json(
                "services.bluetooth_adapter",
                serde_json::json!("20:BD:1D:A7:CF:B4"),
            )
            .expect("set valid MAC");
        let toml_str = updated.to_toml_string().expect("serialize");
        let reparsed = VeyraConfig::parse_and_validate_toml(&toml_str).expect("reparse");
        assert_eq!(reparsed.services.bluetooth_adapter, "20:BD:1D:A7:CF:B4");

        let auto_cfg = reparsed
            .set_value_json("services.bluetooth_adapter", serde_json::json!(""))
            .expect("reset to auto");
        assert_eq!(auto_cfg.services.bluetooth_adapter, "");

        assert!(
            auto_cfg
                .set_value_json("services.bluetooth_adapter", serde_json::json!("not-a-mac"))
                .is_err()
        );
    }
}
