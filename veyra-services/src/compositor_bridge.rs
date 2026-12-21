//! Async Unix-domain-socket client syncing authoritative configuration into
//! `veyra-compositor` IPC v1 and tracking compositor-effective state.

use std::{
    collections::BTreeSet,
    env,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use serde_json::{Value as JsonValue, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, BufWriter},
    net::UnixStream,
    task::JoinHandle,
    time::sleep,
};
use tracing::{debug, info, warn};

use crate::{
    config::VeyraConfig,
    state::{
        EffectiveFlowState, EffectiveInputState, EffectiveKeyboardState, EffectiveOutputState,
        ServiceEvent, ServiceState,
    },
};

const INITIAL_BACKOFF: Duration = Duration::from_millis(200);
const MAX_BACKOFF: Duration = Duration::from_secs(2);

/// Resolve the compositor IPC socket from `--ipc-socket`, `VEYRA_IPC_SOCKET`,
/// or `$XDG_RUNTIME_DIR/veyra-ipc-$WAYLAND_DISPLAY.sock`.
pub fn resolve_ipc_socket_path(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Some(sock) = env::var_os("VEYRA_IPC_SOCKET").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(sock));
    }
    let display = env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty())?;
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    Some(runtime.join(format!("veyra-ipc-{display}.sock")))
}

#[derive(Debug, Deserialize)]
struct CompositorStateWire {
    #[serde(default)]
    locked: Option<bool>,
    #[serde(default)]
    outputs: Vec<EffectiveOutputState>,
    #[serde(default)]
    flow: Option<EffectiveFlowState>,
    #[serde(default)]
    keyboard: Option<EffectiveKeyboardState>,
    #[serde(default)]
    input: Option<EffectiveInputState>,
    #[serde(default)]
    remote_physical_dpms_off: Option<bool>,
    #[serde(default)]
    allow_remote_lock_screen: Option<bool>,
}

/// Build the sequence of NDJSON IPC v1 commands reflecting compositor-owned sections.
pub fn build_sync_commands(cfg: &VeyraConfig, known_outputs: &[String]) -> Vec<JsonValue> {
    let mut cmds = Vec::new();

    let fallback_scale = if cfg.display.auto_scale {
        JsonValue::Null
    } else {
        json!(cfg.display.default_scale)
    };

    if known_outputs.is_empty() {
        cmds.push(json!({
            "version": 1,
            "cmd": "set_output_policy",
            "scale": fallback_scale,
            "prism_mode": cfg.display.default_prism_mode,
            "render_scale": JsonValue::Null,
        }));
    } else {
        for out_name in known_outputs {
            if let Some(specific) = cfg.display.outputs.get(out_name) {
                cmds.push(json!({
                    "version": 1,
                    "cmd": "set_output_policy",
                    "output": out_name,
                    "scale": specific.scale,
                    "prism_mode": specific.prism_mode,
                    "render_scale": specific.render_scale,
                }));
            } else {
                cmds.push(json!({
                    "version": 1,
                    "cmd": "set_output_policy",
                    "output": out_name,
                    "scale": fallback_scale,
                    "prism_mode": cfg.display.default_prism_mode,
                    "render_scale": JsonValue::Null,
                }));
            }
        }
    }

    // Also push explicitly configured named outputs not listed above (unknown outputs will
    // naturally report in rejected_changes if absent on this hardware).
    for (out_name, specific) in &cfg.display.outputs {
        if !known_outputs.iter().any(|k| k == out_name) {
            cmds.push(json!({
                "version": 1,
                "cmd": "set_output_policy",
                "output": out_name,
                "scale": specific.scale,
                "prism_mode": specific.prism_mode,
                "render_scale": specific.render_scale,
            }));
        }
    }

    if !known_outputs.is_empty() && !cfg.display.outputs.is_empty() {
        let mut items = Vec::with_capacity(known_outputs.len());
        for out_name in known_outputs {
            if let Some(specific) = cfg.display.outputs.get(out_name) {
                let mut obj = serde_json::Map::new();
                obj.insert("name".to_string(), json!(out_name));
                obj.insert("enabled".to_string(), json!(specific.enabled));
                if let Some(x) = specific.x {
                    obj.insert("x".to_string(), json!(x));
                }
                if let Some(y) = specific.y {
                    obj.insert("y".to_string(), json!(y));
                }
                if let Some(ref mode_str) = specific.mode
                    && let Some((w, h, mhz)) = crate::config::parse_mode_string(mode_str)
                {
                    obj.insert("w".to_string(), json!(w));
                    obj.insert("h".to_string(), json!(h));
                    obj.insert("refresh_mhz".to_string(), json!(mhz));
                }
                obj.insert("scale".to_string(), json!(specific.scale));
                obj.insert("prism_mode".to_string(), json!(specific.prism_mode));
                obj.insert("render_scale".to_string(), json!(specific.render_scale));
                obj.insert("transform".to_string(), json!(specific.transform));
                items.push(JsonValue::Object(obj));
            } else {
                items.push(json!({
                    "name": out_name,
                    "enabled": true,
                    "scale": fallback_scale,
                    "prism_mode": cfg.display.default_prism_mode,
                    "render_scale": JsonValue::Null,
                    "transform": "normal",
                }));
            }
        }
        cmds.push(json!({
            "version": 1,
            "cmd": "configure_outputs",
            "outputs": items,
        }));
    }

    cmds.push(json!({
        "version": 1,
        "cmd": "set_xkb_config",
        "layout": cfg.input.xkb_layout,
        "variant": cfg.input.xkb_variant,
        "model": cfg.input.xkb_model,
        "options": cfg.input.xkb_options,
        "repeat_delay": cfg.input.repeat_delay_ms,
        "repeat_rate": cfg.input.repeat_rate_hz,
    }));

    cmds.push(json!({
        "version": 1,
        "cmd": "set_input_config",
        "natural_scroll": cfg.input.natural_scroll,
        "pointer_accel": cfg.input.pointer_accel,
        "num_lock": cfg.input.num_lock,
    }));

    cmds.push(json!({
        "version": 1,
        "cmd": "set_flow_config",
        "outer_gap": cfg.desktop.outer_gap,
        "column_gap": cfg.desktop.column_gap,
        "row_gap": cfg.desktop.row_gap,
        "default_column_width": cfg.desktop.default_column_width,
        "default_column_width_percent": cfg.desktop.default_column_width_percent,
        "center_on_focus": cfg.desktop.center_on_focus,
        "corner_radius": cfg.appearance.corner_radius,
    }));

    cmds.push(json!({
        "version": 1,
        "cmd": "set_blur",
        "enabled": cfg.appearance.blur_enabled,
        "ignore_alpha": cfg.appearance.blur_ignore_alpha,
    }));

    cmds.push(json!({
        "version": 1,
        "cmd": "set_border_color",
        "focused": cfg.appearance.accent_color,
    }));

    let cursor_theme =
        select_material_bibata_theme(&cfg.appearance.accent_color, &cfg.appearance.color_scheme);
    cmds.push(json!({
        "version": 1,
        "cmd": "set_cursor_theme",
        "theme": cursor_theme,
        "size": 24,
    }));

    cmds.push(json!({
        "version": 1,
        "cmd": "set_idle_config",
        "lock_seconds": cfg.power.idle_lock_seconds,
        "dpms_seconds": cfg.power.idle_dpms_seconds,
        "suspend_seconds": cfg.power.idle_suspend_seconds,
        "lock_before_sleep": cfg.power.lock_before_sleep,
    }));

    cmds.push(json!({
        "version": 1,
        "cmd": "set_keybindings",
        "toggle_launcher": cfg.keybindings.toggle_launcher,
        "open_terminal": cfg.keybindings.open_terminal,
        "open_files": cfg.keybindings.open_files,
        "toggle_clipboard": cfg.keybindings.toggle_clipboard,
        "capture_region": cfg.keybindings.capture_region,
        "capture_fullscreen": cfg.keybindings.capture_fullscreen,
        "lock_session": cfg.keybindings.lock_session,
        "close_focused": cfg.keybindings.close_focused,
        "toggle_maximize": cfg.keybindings.toggle_maximize,
        "toggle_fullscreen": cfg.keybindings.toggle_fullscreen,
        "toggle_floating": cfg.keybindings.toggle_floating,
        "focus_left": cfg.keybindings.focus_left,
        "focus_right": cfg.keybindings.focus_right,
        "focus_up": cfg.keybindings.focus_up,
        "focus_down": cfg.keybindings.focus_down,
        "move_column_left": cfg.keybindings.move_column_left,
        "move_column_right": cfg.keybindings.move_column_right,
        "cycle_column_width": cfg.keybindings.cycle_column_width,
        "center_column": cfg.keybindings.center_column,
        "toggle_stack": cfg.keybindings.toggle_stack,
        "move_workspace_prev": cfg.keybindings.move_workspace_prev,
        "move_workspace_next": cfg.keybindings.move_workspace_next,
        "cycle_output": cfg.keybindings.cycle_output,
        "move_window_to_output": cfg.keybindings.move_window_to_output,
        "toggle_emily_text": cfg.keybindings.toggle_emily_text,
        "toggle_prism_ab": cfg.keybindings.toggle_prism_ab,
        "quit_compositor": cfg.keybindings.quit_compositor,
    }));

    cmds.push(json!({
        "version": 1,
        "cmd": "set_remote_config",
        "allow_lock_screen": cfg.remote.allow_lock_screen,
    }));

    cmds
}

async fn exchange_compositor_message(
    cmd: JsonValue,
    expected_type: &str,
) -> Result<JsonValue, String> {
    let sock_path =
        resolve_ipc_socket_path(None).ok_or_else(|| "compositor IPC socket unavailable".to_string())?;
    let mut cmd_obj = cmd;
    if let Some(obj) = cmd_obj.as_object_mut() {
        obj.entry("version".to_string()).or_insert_with(|| json!(1));
    }
    let payload = serde_json::to_string(&cmd_obj).map_err(|e| e.to_string())?;

    let io_future = async {
        let stream = UnixStream::connect(&sock_path)
            .await
            .map_err(|e| format!("failed connecting to compositor IPC: {e}"))?;
        let (read_half, write_half) = stream.into_split();
        let mut reader = BufReader::new(read_half);
        let mut writer = BufWriter::new(write_half);
        writer
            .write_all(payload.as_bytes())
            .await
            .map_err(|e| format!("failed writing compositor IPC command: {e}"))?;
        writer
            .write_all(b"\n")
            .await
            .map_err(|e| format!("failed flushing compositor IPC command: {e}"))?;
        writer
            .flush()
            .await
            .map_err(|e| format!("failed flushing compositor IPC command: {e}"))?;

        let mut line = String::new();
        loop {
            line.clear();
            let n = reader
                .read_line(&mut line)
                .await
                .map_err(|e| format!("failed reading compositor IPC reply: {e}"))?;
            if n == 0 {
                return Err("compositor closed IPC socket before replying".to_string());
            }
            if let Ok(val) = serde_json::from_str::<JsonValue>(line.trim())
                && val.get("type").and_then(JsonValue::as_str) == Some(expected_type)
            {
                return Ok(val);
            }
        }
    };

    tokio::time::timeout(Duration::from_secs(2), io_future)
        .await
        .map_err(|_| "timed out waiting for compositor IPC reply".to_string())?
}

/// Send one synchronous-style NDJSON IPC v1 command and await its `"type":"reply"` line.
pub async fn send_compositor_command(cmd: JsonValue) -> Result<JsonValue, String> {
    exchange_compositor_message(cmd, "reply").await
}

/// Query a fresh `"type":"state"` snapshot directly from `veyra-compositor`.
pub async fn query_compositor_state() -> Result<JsonValue, String> {
    exchange_compositor_message(json!({ "version": 1, "cmd": "get_state" }), "state").await
}

const DEFAULT_DARK_CURSOR_THEME: &str = "Bibata-Material-Pink-Pastel";
const DEFAULT_LIGHT_CURSOR_THEME: &str = "Bibata-Material-Pink-Pastel-Light";

struct MaterialBibataPalette {
    dark_name: &'static str,
    light_name: &'static str,
    dark_rgb: [u8; 3],
    light_rgb: [u8; 3],
}

// Palettes verified against SakibShahariar/material-bibata-cursor v1.5.0 themes.json.
const MATERIAL_BIBATA_PALETTES: &[MaterialBibataPalette] = &[
    MaterialBibataPalette { dark_name: "Bibata-Material-Ice-Blue", light_name: "Bibata-Material-Ice-Blue-Light", dark_rgb: [0xa8, 0xcb, 0xe2], light_rgb: [0x12, 0x6b, 0xa6] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Sky-Blue", light_name: "Bibata-Material-Sky-Blue-Light", dark_rgb: [0x8d, 0xcd, 0xff], light_rgb: [0x05, 0x67, 0xb4] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Deep-Blue", light_name: "Bibata-Material-Deep-Blue-Light", dark_rgb: [0x00, 0xb4, 0xd8], light_rgb: [0x03, 0x70, 0x86] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Soft-Blue", light_name: "Bibata-Material-Soft-Blue-Light", dark_rgb: [0xb2, 0xc5, 0xff], light_rgb: [0x05, 0x31, 0xb9] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Mint", light_name: "Bibata-Material-Mint-Light", dark_rgb: [0x65, 0xda, 0xc4], light_rgb: [0x0a, 0x6e, 0x5a] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Seafoam", light_name: "Bibata-Material-Seafoam-Light", dark_rgb: [0x85, 0xdf, 0xcf], light_rgb: [0x0b, 0x6b, 0x7a] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Teal", light_name: "Bibata-Material-Teal-Light", dark_rgb: [0x00, 0x80, 0x80], light_rgb: [0x03, 0x6f, 0x6f] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Peach", light_name: "Bibata-Material-Peach-Light", dark_rgb: [0xff, 0xb5, 0x9a], light_rgb: [0xb6, 0x34, 0x05] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Apricot", light_name: "Bibata-Material-Apricot-Light", dark_rgb: [0xff, 0xc9, 0xa8], light_rgb: [0xae, 0x45, 0x04] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Sunset", light_name: "Bibata-Material-Sunset-Light", dark_rgb: [0xff, 0xb7, 0x85], light_rgb: [0xa6, 0x3a, 0x00] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Blush", light_name: "Bibata-Material-Blush-Light", dark_rgb: [0xff, 0xb4, 0xa8], light_rgb: [0xb8, 0x1d, 0x05] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Salmon", light_name: "Bibata-Material-Salmon-Light", dark_rgb: [0xfa, 0x80, 0x72], light_rgb: [0xad, 0x18, 0x06] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Pink-Pastel", light_name: "Bibata-Material-Pink-Pastel-Light", dark_rgb: [0xff, 0xb0, 0xcb], light_rgb: [0xb9, 0x05, 0x42] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Pink-Rose", light_name: "Bibata-Material-Pink-Rose-Light", dark_rgb: [0xff, 0xba, 0xde], light_rgb: [0xba, 0x05, 0x63] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Lilac", light_name: "Bibata-Material-Lilac-Light", dark_rgb: [0xcc, 0xbe, 0xff], light_rgb: [0x2c, 0x05, 0xbb] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Violet", light_name: "Bibata-Material-Violet-Light", dark_rgb: [0xed, 0xb8, 0xff], light_rgb: [0x8c, 0x05, 0xba] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Sage", light_name: "Bibata-Material-Sage-Light", dark_rgb: [0xc7, 0xf6, 0x9a], light_rgb: [0x3d, 0x76, 0x06] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Lime", light_name: "Bibata-Material-Lime-Light", dark_rgb: [0xd5, 0xf6, 0xb8], light_rgb: [0x5a, 0x75, 0x00] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Moss", light_name: "Bibata-Material-Moss-Light", dark_rgb: [0x98, 0x97, 0x1a], light_rgb: [0x67, 0x66, 0x08] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Sand", light_name: "Bibata-Material-Sand-Light", dark_rgb: [0xd7, 0xc4, 0xb6], light_rgb: [0xa0, 0x52, 0x18] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Beige", light_name: "Bibata-Material-Beige-Light", dark_rgb: [0xf5, 0xe6, 0xca], light_rgb: [0x8c, 0x5f, 0x0b] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Brown", light_name: "Bibata-Material-Brown-Light", dark_rgb: [0xcb, 0x82, 0x4d], light_rgb: [0x97, 0x49, 0x0f] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Cloud", light_name: "Bibata-Material-Cloud-Light", dark_rgb: [0xab, 0xb2, 0xbf], light_rgb: [0x2f, 0x3a, 0x4d] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Grey", light_name: "Bibata-Material-Grey-Light", dark_rgb: [0xc7, 0xcc, 0xd6], light_rgb: [0x40, 0x44, 0x4a] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Slate", light_name: "Bibata-Material-Slate-Light", dark_rgb: [0x70, 0x80, 0x90], light_rgb: [0x2e, 0x40, 0x52] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Noir", light_name: "Bibata-Material-Noir-Light", dark_rgb: [0x8c, 0x8c, 0x8c], light_rgb: [0x4c, 0x4c, 0x4c] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Midnight", light_name: "Bibata-Material-Midnight-Light", dark_rgb: [0x6d, 0x8c, 0x5a], light_rgb: [0x3a, 0x77, 0x14] },
    MaterialBibataPalette { dark_name: "Bibata-Material-Charcoal", light_name: "Bibata-Material-Charcoal-Light", dark_rgb: [0x75, 0x91, 0xa3], light_rgb: [0x18, 0x60, 0x8f] },
];

fn parse_rgb_hex(raw: &str) -> Option<[u8; 3]> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if (hex.len() != 6 && hex.len() != 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let sat = if max > 1e-6 { delta / max } else { 0.0 };
    let hue = if delta <= 1e-6 {
        0.0
    } else if (max - r).abs() <= 1e-6 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() <= 1e-6 {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (hue, sat, max)
}

fn color_distance_milli(a: [u8; 3], b: [u8; 3]) -> u32 {
    let (ha, sa, va) = rgb_to_hsv(a);
    let (hb, sb, vb) = rgb_to_hsv(b);
    let ds = sa - sb;
    let dv = va - vb;
    let score = if sa >= 0.15 && sb >= 0.15 {
        let raw_dh = (ha - hb).abs();
        let dh = raw_dh.min(360.0 - raw_dh) / 180.0;
        4.0 * dh * dh + 0.5 * ds * ds + 0.25 * dv * dv
    } else {
        let dr = (f32::from(a[0]) - f32::from(b[0])) / 255.0;
        let dg = (f32::from(a[1]) - f32::from(b[1])) / 255.0;
        let db = (f32::from(a[2]) - f32::from(b[2])) / 255.0;
        2.0 * ds * ds + dv * dv + 0.5 * (dr * dr + dg * dg + db * db)
    };
    (score * 1_000_000.0).round().max(0.0) as u32
}

/// Select the closest `Bibata-Material-*` cursor theme matching the active Monet accent & scheme.
pub fn select_material_bibata_theme(accent_hex: &str, color_scheme: &str) -> &'static str {
    let is_light = color_scheme.trim().eq_ignore_ascii_case("light");
    let Some(rgb) = parse_rgb_hex(accent_hex) else {
        return if is_light {
            DEFAULT_LIGHT_CURSOR_THEME
        } else {
            DEFAULT_DARK_CURSOR_THEME
        };
    };

    let best = MATERIAL_BIBATA_PALETTES
        .iter()
        .min_by_key(|p| {
            color_distance_milli(rgb, p.dark_rgb).min(color_distance_milli(rgb, p.light_rgb))
        })
        .expect("MATERIAL_BIBATA_PALETTES is non-empty");

    if is_light {
        best.light_name
    } else {
        best.dark_name
    }
}

/// Spawn the background task connecting to `veyra-compositor`, pushing config diffs,
/// and tracking compositor-reported effective state + automatic reconnection.
pub fn spawn_compositor_bridge(
    state: ServiceState,
    explicit_socket: Option<PathBuf>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut backoff = INITIAL_BACKOFF;
        let mut events_rx = state.events_tx.subscribe();

        loop {
            let Some(sock_path) = resolve_ipc_socket_path(explicit_socket.as_deref()) else {
                mark_disconnected(&state, "deferred_no_compositor_socket").await;
                sleep(backoff).await;
                backoff = (backoff * 2).min(MAX_BACKOFF);
                continue;
            };

            match UnixStream::connect(&sock_path).await {
                Ok(stream) => {
                    info!(socket = %sock_path.display(), "Connected to veyra-compositor IPC v1");
                    let display_hint = sock_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .and_then(|name| name.strip_prefix("veyra-ipc-"))
                        .and_then(|rest| rest.strip_suffix(".sock"))
                        .map(ToString::to_string)
                        .or_else(|| env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty()));
                    state.clipboard.set_wayland_display(display_hint).await;
                    backoff = INITIAL_BACKOFF;
                    if let Err(err) = run_connected_session(&state, stream, &mut events_rx).await {
                        warn!(?err, "Compositor IPC bridge session disconnected");
                    }
                    mark_disconnected(&state, "deferred_compositor_disconnected").await;
                }
                Err(err) => {
                    debug!(socket = %sock_path.display(), ?err, "Waiting for compositor IPC socket");
                    mark_disconnected(&state, "deferred_no_compositor").await;
                }
            }

            sleep(backoff).await;
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    })
}

async fn mark_disconnected(state: &ServiceState, reason: &str) {
    let mut guard = state.inner.write().await;
    let changed = guard.effective.compositor_connected || guard.effective.apply_status != reason;
    guard.effective.compositor_connected = false;
    guard.effective.apply_status = reason.to_string();
    let snapshot = guard.effective.clone();
    drop(guard);
    if changed {
        let _ = state
            .events_tx
            .send(ServiceEvent::EffectiveStateChanged(snapshot));
    }
}

async fn run_connected_session(
    state: &ServiceState,
    stream: UnixStream,
    events_rx: &mut tokio::sync::broadcast::Receiver<ServiceEvent>,
) -> std::io::Result<()> {
    let (read_half, write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut writer = BufWriter::new(write_half);

    {
        let mut guard = state.inner.write().await;
        guard.effective.compositor_connected = true;
        guard.effective.apply_status = "connected_syncing".to_string();
        guard.effective.rejected_changes.clear();
    }

    // Drain any immediate initial snapshot sent upon connect before pushing config.
    let mut was_locked = false;
    let mut known_output_set = BTreeSet::new();
    let mut line = String::new();
    if let Ok(Ok(n)) =
        tokio::time::timeout(Duration::from_millis(250), reader.read_line(&mut line)).await
        && n > 0
    {
        let _ = handle_compositor_line(state, &line, &mut was_locked, &mut known_output_set).await;
    }

    push_current_config(state, &mut writer).await?;

    loop {
        let mut next_line = String::new();
        tokio::select! {
            read_res = reader.read_line(&mut next_line) => {
                let n = read_res?;
                if n == 0 {
                    return Ok(());
                }
                if handle_compositor_line(state, &next_line, &mut was_locked, &mut known_output_set).await {
                    push_current_config(state, &mut writer).await?;
                }
            }
            ev = events_rx.recv() => {
                match ev {
                    Ok(ServiceEvent::ConfigChanged { .. }) => {
                        push_current_config(state, &mut writer).await?;
                    }
                    Ok(ServiceEvent::EffectiveStateChanged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        push_current_config(state, &mut writer).await?;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return Ok(()),
                }
            }
        }
    }
}

async fn push_current_config<W: tokio::io::AsyncWrite + Unpin>(
    state: &ServiceState,
    writer: &mut BufWriter<W>,
) -> std::io::Result<()> {
    let (cfg, known_outputs, one_shot_restore) = {
        let mut guard = state.inner.write().await;
        guard.effective.rejected_changes.clear();
        guard.effective.apply_status = "applied".to_string();
        let names = guard
            .effective
            .outputs
            .iter()
            .filter(|o| !o.is_virtual)
            .map(|o| o.name.clone())
            .collect::<Vec<_>>();
        let restore = guard.one_shot_output_restore.take();
        (guard.applied_config.clone(), names, restore)
    };

    let mut cmds = build_sync_commands(&cfg, &known_outputs);
    if let Some(restore_outputs) = one_shot_restore
        && cfg.display.outputs.is_empty()
    {
        let items: Vec<JsonValue> = restore_outputs
            .into_iter()
            .filter(|o| known_outputs.iter().any(|k| k == &o.name))
            .map(|o| {
                json!({
                    "name": o.name,
                    "enabled": o.enabled,
                    "x": o.x,
                    "y": o.y,
                    "w": o.physical_w,
                    "h": o.physical_h,
                    "refresh_mhz": o.refresh_mhz,
                    "scale": o.requested_scale,
                    "prism_mode": o.requested_mode,
                    "transform": o.transform,
                })
            })
            .collect();
        if !items.is_empty() {
            cmds.push(json!({
                "version": 1,
                "cmd": "configure_outputs",
                "outputs": items,
            }));
        }
    }
    for cmd in cmds {
        let serialized = serde_json::to_string(&cmd).unwrap_or_default();
        writer.write_all(serialized.as_bytes()).await?;
        writer.write_all(b"\n").await?;
    }
    writer
        .write_all(b"{\"version\":1,\"cmd\":\"get_state\"}\n")
        .await?;
    writer.flush().await?;
    Ok(())
}

async fn handle_compositor_line(
    state: &ServiceState,
    raw_line: &str,
    was_locked: &mut bool,
    known_output_set: &mut BTreeSet<String>,
) -> bool {
    let trimmed = raw_line.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(val) = serde_json::from_str::<JsonValue>(trimmed) else {
        return false;
    };
    let msg_type = val.get("type").and_then(JsonValue::as_str).unwrap_or("");
    match msg_type {
        "state" => {
            let mut unlocked = false;
            let mut outputs_changed = false;
            if let Ok(wire) = serde_json::from_value::<CompositorStateWire>(val) {
                if let Some(locked) = wire.locked {
                    unlocked = *was_locked && !locked;
                    *was_locked = locked;
                }
                let new_names: BTreeSet<String> = wire
                    .outputs
                    .iter()
                    .filter(|o| !o.is_virtual)
                    .map(|o| o.name.clone())
                    .collect();
                if new_names != *known_output_set {
                    *known_output_set = new_names;
                    outputs_changed = !known_output_set.is_empty();
                }
                let mut guard = state.inner.write().await;
                guard.effective.compositor_connected = true;
                guard.effective.outputs = wire.outputs;
                guard.effective.flow = wire.flow;
                guard.effective.keyboard = wire.keyboard;
                guard.effective.input = wire.input;
                if let Some(dpms) = wire.remote_physical_dpms_off {
                    guard.effective.remote_physical_dpms_off = dpms;
                }
                if let Some(allow) = wire.allow_remote_lock_screen {
                    guard.effective.allow_remote_lock_screen = allow;
                }
                if guard.effective.rejected_changes.is_empty() {
                    guard.effective.apply_status = "applied".to_string();
                }
                let snapshot = guard.effective.clone();
                drop(guard);
                let _ = state
                    .events_tx
                    .send(ServiceEvent::EffectiveStateChanged(snapshot));
            }
            unlocked || outputs_changed
        }
        "idle_suspend" => {
            tokio::spawn(async {
                if let Err(err) = crate::adapters::request_system_suspend().await {
                    warn!(%err, "System suspend triggered by compositor idle timer failed");
                }
            });
            false
        }
        "clipboard_changed" => {
            let mime_types: Vec<String> = val
                .get("mime_types")
                .and_then(JsonValue::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            if !mime_types.is_empty() {
                let enabled = {
                    let guard = state.inner.read().await;
                    guard.applied_config.services.clipboard_history_enabled
                };
                if enabled {
                    let clipboard = state.clipboard.clone();
                    tokio::spawn(async move {
                        clipboard.capture_from_wayland(&mime_types, None).await;
                    });
                }
            }
            false
        }
        "reply" => {
            let ok = val.get("ok").and_then(JsonValue::as_bool).unwrap_or(true);
            if !ok {
                let err = val
                    .get("error")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("unknown_ipc_error")
                    .to_string();
                let mut guard = state.inner.write().await;
                if !guard.effective.rejected_changes.contains(&err) {
                    guard.effective.rejected_changes.push(err);
                }
                guard.effective.apply_status = "partial_or_rejected".to_string();
                let snapshot = guard.effective.clone();
                drop(guard);
                let _ = state
                    .events_tx
                    .send(ServiceEvent::EffectiveStateChanged(snapshot));
            }
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_sync_commands_forwards_default_column_width_and_center_on_focus() {
        let mut cfg = VeyraConfig::default();
        cfg.desktop.default_column_width = "two-thirds".to_string();
        cfg.desktop.default_column_width_percent = 67;
        cfg.desktop.center_on_focus = true;

        let cmds = build_sync_commands(&cfg, &[]);
        let flow_cmd = cmds
            .iter()
            .find(|c| c.get("cmd").and_then(|v| v.as_str()) == Some("set_flow_config"))
            .expect("set_flow_config command");
        assert_eq!(flow_cmd["default_column_width"], json!("two-thirds"));
        assert_eq!(flow_cmd["default_column_width_percent"], json!(67));
        assert_eq!(flow_cmd["center_on_focus"], json!(true));

        let idle_cmd = cmds
            .iter()
            .find(|c| c.get("cmd").and_then(|v| v.as_str()) == Some("set_idle_config"))
            .expect("set_idle_config command");
        assert_eq!(idle_cmd["lock_seconds"], json!(300));
        assert_eq!(idle_cmd["dpms_seconds"], json!(600));
        assert_eq!(idle_cmd["suspend_seconds"], json!(1200));
        assert_eq!(idle_cmd["lock_before_sleep"], json!(true));

        let kb_cmd = cmds
            .iter()
            .find(|c| c.get("cmd").and_then(|v| v.as_str()) == Some("set_keybindings"))
            .expect("set_keybindings command");

        let input_cmd = cmds
            .iter()
            .find(|c| c.get("cmd").and_then(|v| v.as_str()) == Some("set_input_config"))
            .expect("set_input_config command");
        assert_eq!(input_cmd["num_lock"], json!(false));
        assert!(kb_cmd.get("super_tap_launcher").is_none());
        assert_eq!(kb_cmd["toggle_launcher"], json!("Super+D"));
        assert_eq!(kb_cmd["open_terminal"], json!("Super+Return"));
        assert_eq!(kb_cmd["open_files"], json!("Super+E"));
        assert_eq!(kb_cmd["toggle_clipboard"], json!("Super+V"));
        assert_eq!(kb_cmd["lock_session"], json!("Super+Q"));
        assert_eq!(kb_cmd["close_focused"], json!("Super+X"));
        assert_eq!(kb_cmd["move_column_left"], json!("Shift+Super+H"));
        assert_eq!(kb_cmd["move_workspace_prev"], json!("Super+Up"));
        assert_eq!(kb_cmd["cycle_output"], json!("Super+O"));
        assert_eq!(kb_cmd["move_window_to_output"], json!("Shift+Super+O"));
        assert!(kb_cmd.get("toggle_emily").is_none());
        assert_eq!(kb_cmd["toggle_emily_text"], json!("Super+A"));
        assert_eq!(kb_cmd["quit_compositor"], json!("Super+Escape"));

        let border_cmd = cmds
            .iter()
            .find(|c| c.get("cmd").and_then(|v| v.as_str()) == Some("set_border_color"))
            .expect("set_border_color command");
        assert_eq!(border_cmd["focused"], json!(cfg.appearance.accent_color));

        let cursor_cmd = cmds
            .iter()
            .find(|c| c.get("cmd").and_then(|v| v.as_str()) == Some("set_cursor_theme"))
            .expect("set_cursor_theme command");
        assert_eq!(cursor_cmd["size"], json!(24));
        assert!(
            cursor_cmd["theme"]
                .as_str()
                .is_some_and(|s| s.starts_with("Bibata-Material-"))
        );
    }

    #[test]
    fn select_material_bibata_theme_matches_monet_accents_and_scheme() {
        assert_eq!(
            select_material_bibata_theme("#f38ba8", "dark"),
            "Bibata-Material-Pink-Pastel"
        );
        assert_eq!(
            select_material_bibata_theme("#b90542", "light"),
            "Bibata-Material-Pink-Pastel-Light"
        );
        assert_eq!(
            select_material_bibata_theme("#8dcdff", "dark"),
            "Bibata-Material-Sky-Blue"
        );
        assert_eq!(
            select_material_bibata_theme("#3d7606", "light"),
            "Bibata-Material-Sage-Light"
        );
        assert_eq!(
            select_material_bibata_theme("invalid", "light"),
            "Bibata-Material-Pink-Pastel-Light"
        );
    }

    #[test]
    fn auto_scale_preserves_compositor_scale_when_unoverridden() {
        let mut cfg = VeyraConfig::default();
        cfg.display.auto_scale = true;
        let cmds = build_sync_commands(&cfg, &["Virtual-1".to_string()]);
        assert_eq!(cmds[0]["cmd"], json!("set_output_policy"));
        assert_eq!(cmds[0]["output"], json!("Virtual-1"));
        assert_eq!(cmds[0]["scale"], JsonValue::Null);
    }

    #[test]
    fn build_sync_commands_emits_atomic_configure_outputs_with_mode_position_and_transform() {
        let mut cfg = VeyraConfig::default();
        cfg.display.outputs.insert(
            "DP-2".to_string(),
            crate::config::OutputDisplayConfig {
                enabled: true,
                x: Some(1920),
                y: Some(100),
                mode: Some("3840x2160@60000".to_string()),
                transform: "90".to_string(),
                scale: 1.5,
                prism_mode: "supersample".to_string(),
                render_scale: Some(3),
            },
        );
        let cmds = build_sync_commands(&cfg, &["HDMI-A-3".to_string(), "DP-2".to_string()]);
        let cfg_cmd = cmds
            .iter()
            .find(|c| c.get("cmd").and_then(|v| v.as_str()) == Some("configure_outputs"))
            .expect("configure_outputs batch command");
        let outputs = cfg_cmd["outputs"].as_array().expect("outputs array");
        assert_eq!(outputs.len(), 2);
        let dp2 = outputs
            .iter()
            .find(|o| o["name"] == "DP-2")
            .expect("DP-2 entry");
        assert_eq!(dp2["enabled"], json!(true));
        assert_eq!(dp2["x"], json!(1920));
        assert_eq!(dp2["y"], json!(100));
        assert_eq!(dp2["w"], json!(3840));
        assert_eq!(dp2["h"], json!(2160));
        assert_eq!(dp2["refresh_mhz"], json!(60000));
        assert_eq!(dp2["transform"], json!("90"));
        assert_eq!(dp2["scale"], json!(1.5));
        assert_eq!(dp2["render_scale"], json!(3));
    }

    #[tokio::test]
    async fn virtual_outputs_do_not_trigger_scale_resync_overwrites() {
        let cfg_path = std::env::temp_dir().join(format!(
            "veyra-services-virt-test-{}.toml",
            std::process::id()
        ));
        let state = crate::state::ServiceState::load_or_create_with_baseline(cfg_path.clone(), None)
            .expect("create temporary ServiceState");
        let mut was_locked = false;
        let mut known_outputs = BTreeSet::from(["HDMI-A-3".to_string()]);

        let wire_line = r#"{"type":"state","locked":false,"outputs":[{"name":"HDMI-A-3","enabled":true,"virtual":false,"active":false,"physical_w":3840,"physical_h":2160,"logical_w":2560,"logical_h":1440,"requested_scale":1.5,"requested_mode":"auto","effective_strategy":"Supersample(3)","preferred_client_scale":3.0,"preferred_buffer_scale":3,"estimated_target_bytes":0,"fallback_reason":null},{"name":"VIRTUAL-REMOTE","enabled":true,"virtual":true,"active":true,"physical_w":3024,"physical_h":1890,"logical_w":1512,"logical_h":945,"requested_scale":2.0,"requested_mode":"auto","effective_strategy":"NativeInteger","preferred_client_scale":2.0,"preferred_buffer_scale":2,"estimated_target_bytes":0,"fallback_reason":null}]}"#;
        let resync = handle_compositor_line(&state, wire_line, &mut was_locked, &mut known_outputs).await;
        let _ = std::fs::remove_file(&cfg_path);
        assert!(
            !resync,
            "adding virtual output must not trigger push_current_config scale overwrite"
        );
        assert_eq!(known_outputs, BTreeSet::from(["HDMI-A-3".to_string()]));
    }
}
