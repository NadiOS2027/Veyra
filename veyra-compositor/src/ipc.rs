//! Versioned Unix-domain-socket control IPC (v1, NDJSON) for `veyra-shell` and CLI tools.
//!
//! Each message is a single JSON object terminated by `\n`.
//! - Server -> Client pushes:
//!   - `{"version":1,"type":"state",...}` on connect and whenever Flow/Prism/output state changes
//!   - `{"version":1,"type":"toggle_drawer","drawer":"launcher"}` on compositor shortcut triggers
//!   - `{"version":1,"type":"lock_session"}` on compositor lock shortcut (`Super+L`)
//!   - `{"version":1,"type":"reply","ok":true|false,...}` in response to each client request
//! - Client -> Server requests:
//!   - `{"version":1,"cmd":"get_state"}`
//!   - `{"version":1,"cmd":"switch_workspace","index":0}`
//!   - `{"version":1,"cmd":"focus_direction","dir":"left"|"right"|"up"|"down"}`
//!   - `{"version":1,"cmd":"center_column"}`
//!   - `{"version":1,"cmd":"cycle_width"}`
//!   - `{"version":1,"cmd":"toggle_floating"}`
//!   - `{"version":1,"cmd":"toggle_fullscreen"}`
//!   - `{"version":1,"cmd":"toggle_prism_ab"}`
//!   - `{"version":1,"cmd":"close_focused"}`
//!   - `{"version":1,"cmd":"cycle_output"}`
//!   - `{"version":1,"cmd":"switch_kb_layout","index":0}`
//!   - `{"version":1,"cmd":"get_cursor_pos"}`
//!   - `{"version":1,"cmd":"get_window_at_cursor"}`
//!   - `{"version":1,"cmd":"set_blur","enabled":true,"ignore_alpha":0.45}`
//!   - `{"version":1,"cmd":"set_output_policy","output":"...","scale":1.5,"prism_mode":"auto","render_scale":null}`
//!   - `{"version":1,"cmd":"set_xkb_config","layout":"us","variant":"","model":"","options":"","repeat_delay":250,"repeat_rate":25}`
//!   - `{"version":1,"cmd":"set_flow_config","outer_gap":12,"column_gap":12,"row_gap":12,"corner_radius":12.0}`
//!   - `{"version":1,"cmd":"set_input_config","natural_scroll":false,"pointer_accel":0.0,"num_lock":false}`
//!   - `{"version":1,"cmd":"quit"}`

use std::{
    collections::HashMap,
    env,
    fmt::Write as _,
    fs,
    io::{ErrorKind, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    time::Instant,
};

use tracing::{debug, info, warn};

use crate::{
    layout::{FocusDirection, flow::ColumnWidthPreset},
    prism::{PrismMode, ScaleStrategy},
    state::{
        OutputConfigRequest, OutputModeInfo, VeyraState, VirtualOutputSpec,
        oriented_logical_size, output_transform_name, parse_output_transform,
    },
};

pub const IPC_PROTOCOL_VERSION: u64 = 1;

/// Parsed compositor control command received over v1 Unix socket IPC.
#[derive(Debug, Clone, PartialEq)]
pub enum IpcCommand {
    GetState,
    SwitchWorkspace {
        index: usize,
        output: Option<String>,
    },
    FocusDirection(FocusDirection),
    CenterColumn,
    CycleWidth,
    ToggleFloating,
    ToggleFullscreen,
    TogglePrismAb,
    CloseFocused,
    CycleOutput,
    FocusOutput(String),
    MoveWindowToOutput(Option<String>),
    SwitchKbLayout(usize),
    GetCursorPos,
    GetWindowAtCursor,
    SetBlur {
        enabled: bool,
        ignore_alpha: f32,
    },
    SetBorderColor {
        focused: [f32; 4],
        unfocused: Option<[f32; 4]>,
    },
    SetCursorTheme {
        theme: String,
        size: Option<u32>,
    },
    CaptureFocusedPreview {
        max_width: i32,
        max_height: i32,
    },
    SetOutputPolicy {
        output: Option<String>,
        scale: Option<f64>,
        prism_mode: Option<PrismMode>,
        render_scale: Option<Option<i32>>,
    },
    ConfigureOutputs(Vec<OutputConfigRequest>),
    CreateVirtualOutput(VirtualOutputSpec),
    DestroyVirtualOutput {
        name: String,
    },
    SetRemoteConfig {
        physical_dpms_off: Option<bool>,
        allow_lock_screen: Option<bool>,
    },
    SetXkbConfig {
        layout: String,
        variant: String,
        model: String,
        options: Option<String>,
        repeat_delay: i32,
        repeat_rate: i32,
    },
    SetFlowConfig {
        outer_gap: i32,
        column_gap: i32,
        row_gap: i32,
        corner_radius: f32,
        default_column_width: Option<ColumnWidthPreset>,
        center_on_focus: Option<bool>,
    },
    SetInputConfig {
        natural_scroll: bool,
        pointer_accel: f64,
        num_lock: Option<bool>,
    },
    SetIdleConfig {
        lock_seconds: u32,
        dpms_seconds: u32,
        suspend_seconds: u32,
        lock_before_sleep: bool,
    },
    SetDpms {
        enabled: bool,
    },
    SetKeybindings(Box<crate::input::KeybindTable>),
    PrepareHandoff,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
enum JsonVal {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Null,
    Array(Vec<JsonVal>),
    Obj(HashMap<String, JsonVal>),
}

/// Resolve the default Unix socket path for `wayland_display` under `$XDG_RUNTIME_DIR`
/// (falling back to `/tmp` when `XDG_RUNTIME_DIR` is unset).
pub fn default_ipc_socket_path(wayland_display: &str) -> PathBuf {
    let base = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join(format!("veyra-ipc-{wayland_display}.sock"))
}

/// Escape an arbitrary string for inclusion inside a JSON string literal.
pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

/// Serialize a `toggle_drawer` push event in protocol v1 format.
pub fn serialize_toggle_drawer(drawer: &str) -> String {
    format!(
        "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"toggle_drawer\",\"drawer\":\"{}\"}}",
        json_escape(drawer)
    )
}

/// Serialize an `open_terminal` push event in protocol v1 format.
pub fn serialize_open_terminal() -> String {
    format!("{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"open_terminal\"}}")
}

/// Serialize an `open_files` push event in protocol v1 format.
pub fn serialize_open_files() -> String {
    format!("{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"open_files\"}}")
}

/// Serialize a `capture_region` push event in protocol v1 format.
pub fn serialize_capture_region() -> String {
    format!("{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"capture_region\"}}")
}

/// Serialize a `capture_fullscreen` push event in protocol v1 format.
pub fn serialize_capture_fullscreen() -> String {
    format!("{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"capture_fullscreen\"}}")
}

/// Serialize a metadata-only `clipboard_changed` push event in protocol v1 format.
pub fn serialize_clipboard_changed(mime_types: &[String]) -> String {
    let mut out = format!(
        "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"clipboard_changed\",\"mime_types\":["
    );
    for (idx, mime) in mime_types.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(out, "\"{}\"", json_escape(mime));
    }
    out.push_str("]}");
    out
}

/// Serialize a `lock_session` push event in protocol v1 format.
pub fn serialize_lock_session() -> String {
    format!("{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"lock_session\"}}")
}

/// Serialize an `idle_suspend` push event in protocol v1 format.
pub fn serialize_idle_suspend() -> String {
    format!("{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"idle_suspend\"}}")
}

/// Serialize a `window_preview` push event in protocol v1 format.
pub fn serialize_window_preview(id: &str, path: &str, w: i32, h: i32, seq: u64) -> String {
    format!(
        "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"window_preview\",\"id\":\"{}\",\"path\":\"{}\",\"w\":{w},\"h\":{h},\"seq\":{seq}}}",
        json_escape(id),
        json_escape(path),
    )
}

fn format_strategy(strategy: ScaleStrategy) -> String {
    match strategy {
        ScaleStrategy::NativeInteger => "NativeInteger".to_string(),
        ScaleStrategy::NativeFractional => "NativeFractional".to_string(),
        ScaleStrategy::IntegerSupersampling { render_scale } => {
            format!("Supersample({render_scale})")
        }
    }
}

fn format_prism_mode(mode: PrismMode) -> &'static str {
    match mode {
        PrismMode::Auto => "auto",
        PrismMode::NativeInteger => "native-integer",
        PrismMode::NativeFractional => "native-fractional",
        PrismMode::Supersample => "supersample",
    }
}

fn parse_prism_mode_str(mode: &str) -> Result<PrismMode, &'static str> {
    match mode {
        "auto" => Ok(PrismMode::Auto),
        "native-integer" => Ok(PrismMode::NativeInteger),
        "native-fractional" => Ok(PrismMode::NativeFractional),
        "supersample" => Ok(PrismMode::Supersample),
        _ => Err("invalid_prism_mode"),
    }
}

fn parse_hex_rgba(raw: &str, default_alpha: f32) -> Option<[f32; 4]> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if (hex.len() != 6 && hex.len() != 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    let a = if hex.len() == 8 {
        f32::from(u8::from_str_radix(&hex[6..8], 16).ok()?) / 255.0
    } else {
        default_alpha
    };
    Some([
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        a,
    ])
}

/// Serialize the authoritative compositor Flow, output, Prism, and window state as JSON.
pub fn serialize_state_snapshot(state: &VeyraState) -> String {
    let active_ws = state.layout.active_workspace_index();
    let ws_counts = state.layout.workspace_window_counts();
    let ws_count = ws_counts.len();
    let has_fullscreen = state.layout.has_active_fullscreen();
    let locked = state.is_session_locked();
    let greeter_mode = state.greeter_mode;
    let windows = state.layout.all_window_descriptors();
    let focused = windows.iter().find(|w| w.focused);

    let strategy_str = format_strategy(state.render_policy.effective_strategy);
    let mode_str = format_prism_mode(state.render_policy.requested_mode);

    let mut out = String::with_capacity(1024);
    let _ = write!(
        out,
        "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"state\",\"locked\":{locked},\"greeter_mode\":{greeter_mode},\"active_workspace\":{active_ws},\"workspace_count\":{ws_count},\"has_fullscreen\":{has_fullscreen},\"workspaces\":["
    );
    for (idx, count) in ws_counts.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let occupied = *count > 0;
        let is_focused = idx == active_ws;
        let _ = write!(
            out,
            "{{\"index\":{idx},\"window_count\":{count},\"occupied\":{occupied},\"focused\":{is_focused}}}"
        );
    }

    out.push_str("],\"focused_window\":");
    match focused {
        Some(win) => {
            let _ = write!(
                out,
                "{{\"id\":\"{}\",\"title\":\"{}\",\"app_id\":\"{}\",\"floating\":{},\"maximized\":{},\"fullscreen\":{}}}",
                json_escape(&win.id),
                json_escape(&win.title),
                json_escape(&win.app_id),
                win.floating,
                win.maximized,
                win.fullscreen,
            );
        }
        None => out.push_str("null"),
    }

    let active_mm = state.output.physical_properties().size;
    let active_rec_scale = crate::prism::recommend_scale(
        state.output_geometry.physical_size,
        crate::prism::effective_physical_mm(
            &state.output.name(),
            (active_mm.w.max(0) as u32, active_mm.h.max(0) as u32),
        ),
    );
    let active_geo_size = state
        .layout
        .output_geometry(&state.output)
        .map(|g| g.size)
        .unwrap_or_else(|| {
            oriented_logical_size(&state.render_policy, state.output.current_transform())
        });
    let _ = write!(
        out,
        ",\"output\":{{\"name\":\"{}\",\"logical_w\":{},\"logical_h\":{},\"scale\":{:.3},\"recommended_scale\":{:.3},\"prism_strategy\":\"{}\",\"prism_client_scale\":{:.3},\"prism_mode\":\"{}\"}},\"remote_physical_dpms_off\":{},\"allow_remote_lock_screen\":{}",
        json_escape(&state.output.name()),
        active_geo_size.w,
        active_geo_size.h,
        state.render_policy.requested_scale,
        active_rec_scale,
        json_escape(&strategy_str),
        state.render_policy.preferred_client_scale,
        mode_str,
        state.remote_physical_dpms_off,
        state.allow_remote_lock_screen,
    );

    let mut mapped_by_name: HashMap<String, _> = state
        .layout
        .space()
        .outputs()
        .map(|o| (o.name(), o.clone()))
        .collect();
    if mapped_by_name.is_empty() && state.connector_infos.is_empty() {
        mapped_by_name.insert(state.output.name(), state.output.clone());
    }
    let mut output_names: Vec<String> = mapped_by_name.keys().cloned().collect();
    for name in state.connector_infos.keys() {
        if !output_names.contains(name) {
            output_names.push(name.clone());
        }
    }
    output_names.sort();

    out.push_str(",\"outputs\":[");
    for (idx, out_name) in output_names.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let mapped_opt = mapped_by_name.get(out_name);
        let conn_opt = state.connector_infos.get(out_name);
        let desired_opt = state.desired_output_configs.get(out_name);

        if let Some(output) = mapped_opt {
            let policy = state.policy_for_output(output);
            let full_geo = state
                .layout
                .output_geometry(output)
                .unwrap_or_else(|| smithay::utils::Rectangle::new((0, 0).into(), active_geo_size));
            let out_active_ws = state.layout.active_workspace_index_for_output(out_name);
            let out_has_fullscreen = state.layout.has_active_fullscreen_on(output);
            let out_ws_counts = state.layout.workspace_window_counts_for_output(out_name);
            let phys_size = policy.physical_size;
            let props = output.physical_properties();
            let mm = props.size;
            let rec_scale = crate::prism::recommend_scale(
                phys_size,
                crate::prism::effective_physical_mm(
                    out_name,
                    (mm.w.max(0) as u32, mm.h.max(0) as u32),
                ),
            );
            let eff_str = format_strategy(policy.effective_strategy);
            let req_mode_str = format_prism_mode(policy.requested_mode);
            let fallback_json = match policy.fallback_reason {
                Some(ref reason) => format!("\"{}\"", json_escape(reason)),
                None => "null".to_string(),
            };
            let refresh_mhz = conn_opt
                .map(|c| c.refresh_mhz)
                .or_else(|| output.current_mode().map(|m| m.refresh))
                .unwrap_or(60_000);
            let transform_str = output_transform_name(output.current_transform());
            let make_str = conn_opt.map(|c| c.make.as_str()).unwrap_or(&props.make);
            let model_str = conn_opt.map(|c| c.model.as_str()).unwrap_or(&props.model);
            let fallback_modes = [OutputModeInfo {
                width: phys_size.w,
                height: phys_size.h,
                refresh_mhz,
                preferred: true,
            }];
            let modes = conn_opt
                .filter(|c| !c.modes.is_empty())
                .map(|c| c.modes.as_slice())
                .unwrap_or(&fallback_modes);

            let _ = write!(
                out,
                "{{\"name\":\"{}\",\"enabled\":true,\"active\":{},\"x\":{},\"y\":{},\"active_workspace\":{},\"has_fullscreen\":{},\"physical_w\":{},\"physical_h\":{},\"physical_mm_w\":{},\"physical_mm_h\":{},\"refresh_mhz\":{},\"transform\":\"{}\",\"make\":\"{}\",\"model\":\"{}\",\"logical_w\":{},\"logical_h\":{},\"requested_scale\":{:.3},\"recommended_scale\":{:.3},\"requested_mode\":\"{}\",\"effective_strategy\":\"{}\",\"preferred_client_scale\":{:.3},\"preferred_buffer_scale\":{},\"estimated_target_bytes\":{},\"fallback_reason\":{},\"virtual\":{},\"modes\":[",
                json_escape(out_name),
                out_name == &state.output.name(),
                full_geo.loc.x,
                full_geo.loc.y,
                out_active_ws,
                out_has_fullscreen,
                phys_size.w,
                phys_size.h,
                mm.w.max(0),
                mm.h.max(0),
                refresh_mhz,
                json_escape(transform_str),
                json_escape(make_str),
                json_escape(model_str),
                full_geo.size.w,
                full_geo.size.h,
                policy.requested_scale,
                rec_scale,
                req_mode_str,
                json_escape(&eff_str),
                policy.preferred_client_scale,
                policy.preferred_buffer_scale,
                policy.estimated_target_bytes,
                fallback_json,
                state.virtual_outputs.contains(out_name),
            );
            for (m_idx, m) in modes.iter().enumerate() {
                if m_idx > 0 {
                    out.push(',');
                }
                let is_cur = m.width == phys_size.w
                    && m.height == phys_size.h
                    && (m.refresh_mhz - refresh_mhz).abs() <= 1500;
                let _ = write!(
                    out,
                    "{{\"w\":{},\"h\":{},\"refresh_mhz\":{},\"preferred\":{},\"current\":{}}}",
                    m.width, m.height, m.refresh_mhz, m.preferred, is_cur
                );
            }
            out.push_str("],\"workspaces\":[");
            for (ws_i, count) in out_ws_counts.iter().enumerate() {
                if ws_i > 0 {
                    out.push(',');
                }
                let occupied = *count > 0;
                let is_focused = ws_i == out_active_ws;
                let _ = write!(
                    out,
                    "{{\"index\":{ws_i},\"window_count\":{count},\"occupied\":{occupied},\"focused\":{is_focused}}}"
                );
            }
            out.push_str("]}");
        } else if let Some(conn) = conn_opt {
            let phys_size = smithay::utils::Size::from((conn.physical_w, conn.physical_h));
            let rec_scale = crate::prism::recommend_scale(
                phys_size,
                crate::prism::effective_physical_mm(
                    out_name,
                    (conn.physical_mm_w.max(0) as u32, conn.physical_mm_h.max(0) as u32),
                ),
            );
            let req_scale = desired_opt
                .and_then(|d| d.scale)
                .or(state.prism_config.requested_scale)
                .unwrap_or(rec_scale);
            let req_mode = desired_opt
                .and_then(|d| d.prism_mode)
                .unwrap_or(state.prism_config.requested_mode);
            let policy = crate::prism::OutputRenderPolicy::resolve(
                phys_size,
                req_scale,
                req_mode,
                desired_opt.and_then(|d| d.render_scale).unwrap_or(None),
                state.prism_config.budget,
            );
            let transform = desired_opt.and_then(|d| d.transform).unwrap_or(conn.transform);
            let oriented = oriented_logical_size(&policy, transform);
            let _ = write!(
                out,
                "{{\"name\":\"{}\",\"enabled\":false,\"active\":false,\"x\":{},\"y\":{},\"active_workspace\":0,\"has_fullscreen\":false,\"physical_w\":{},\"physical_h\":{},\"physical_mm_w\":{},\"physical_mm_h\":{},\"refresh_mhz\":{},\"transform\":\"{}\",\"make\":\"{}\",\"model\":\"{}\",\"logical_w\":{},\"logical_h\":{},\"requested_scale\":{:.3},\"recommended_scale\":{:.3},\"requested_mode\":\"{}\",\"effective_strategy\":\"{}\",\"preferred_client_scale\":{:.3},\"preferred_buffer_scale\":{},\"estimated_target_bytes\":0,\"fallback_reason\":null,\"virtual\":{},\"modes\":[",
                json_escape(out_name),
                desired_opt.and_then(|d| d.x).unwrap_or(0),
                desired_opt.and_then(|d| d.y).unwrap_or(0),
                conn.physical_w,
                conn.physical_h,
                conn.physical_mm_w,
                conn.physical_mm_h,
                conn.refresh_mhz,
                json_escape(output_transform_name(transform)),
                json_escape(&conn.make),
                json_escape(&conn.model),
                oriented.w,
                oriented.h,
                policy.requested_scale,
                rec_scale,
                format_prism_mode(policy.requested_mode),
                json_escape(&format_strategy(policy.effective_strategy)),
                policy.preferred_client_scale,
                policy.preferred_buffer_scale,
                state.virtual_outputs.contains(out_name),
            );
            for (m_idx, m) in conn.modes.iter().enumerate() {
                if m_idx > 0 {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    "{{\"w\":{},\"h\":{},\"refresh_mhz\":{},\"preferred\":{},\"current\":false}}",
                    m.width, m.height, m.refresh_mhz, m.preferred
                );
            }
            out.push_str("],\"workspaces\":[]}");
        }
    }
    out.push(']');

    out.push_str(",\"windows\":[");
    for (idx, win) in windows.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"id\":\"{}\",\"title\":\"{}\",\"app_id\":\"{}\",\"output\":\"{}\",\"workspace\":{},\"focused\":{},\"floating\":{},\"maximized\":{},\"fullscreen\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{}}}",
            json_escape(&win.id),
            json_escape(&win.title),
            json_escape(&win.app_id),
            json_escape(&win.output),
            win.workspace,
            win.focused,
            win.floating,
            win.maximized,
            win.fullscreen,
            win.x,
            win.y,
            win.w,
            win.h,
        );
    }
    let (caps_lock, num_lock) = state.keyboard_led_snapshot();
    out.push_str("],\"keyboard\":{\"layouts\":[");
    for (idx, layout_name) in state.kb_layouts.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(out, "\"{}\"", json_escape(layout_name));
    }
    let _ = write!(
        out,
        "],\"active_layout\":{},\"caps_lock\":{caps_lock},\"num_lock\":{num_lock}}}",
        state.kb_active_layout
    );
    let flow_cfg = state.layout.flow_config();
    let _ = write!(
        out,
        ",\"flow\":{{\"outer_gap\":{},\"column_gap\":{},\"row_gap\":{},\"default_column_width\":\"{}\",\"default_column_width_percent\":{},\"center_on_focus\":{},\"corner_radius\":{:.2},\"blur_enabled\":{},\"blur_ignore_alpha\":{:.3}}}",
        flow_cfg.outer_gap,
        flow_cfg.column_gap,
        flow_cfg.row_gap,
        flow_cfg.default_column_width.as_name(),
        flow_cfg.default_column_width.as_percent(),
        flow_cfg.center_on_focus,
        state.layout.corner_radius_logical(),
        state.blur_enabled,
        state.blur_ignore_alpha,
    );
    let _ = write!(
        out,
        ",\"input\":{{\"natural_scroll\":{},\"pointer_accel\":{:.3},\"ime_popup_count\":{}}}",
        state.natural_scroll,
        state.pointer_accel,
        state.layout.ime_popup_count(),
    );
    let _ = write!(
        out,
        ",\"cursor\":{{\"theme\":\"{}\",\"size\":{}}}",
        json_escape(&state.cursor_theme),
        state.cursor_size,
    );
    let _ = write!(
        out,
        ",\"idle\":{{\"idle_seconds\":{},\"dpms_off\":{},\"lock_seconds\":{},\"dpms_seconds\":{},\"suspend_seconds\":{},\"lock_before_sleep\":{}}}",
        state.idle.elapsed_seconds(Instant::now()),
        state.idle.dpms_off,
        state.idle.config.lock_seconds,
        state.idle.config.dpms_seconds,
        state.idle.config.suspend_seconds,
        state.idle.config.lock_before_sleep,
    );
    let kb = &state.keybindings;
    let _ = write!(
        out,
        ",\"keybindings\":{{\"toggle_launcher\":\"{}\",\"open_terminal\":\"{}\",\"open_files\":\"{}\",\"toggle_clipboard\":\"{}\",\"lock_session\":\"{}\",\"close_focused\":\"{}\",\"toggle_maximize\":\"{}\",\"toggle_fullscreen\":\"{}\",\"toggle_floating\":\"{}\",\"focus_left\":\"{}\",\"focus_right\":\"{}\",\"focus_up\":\"{}\",\"focus_down\":\"{}\",\"move_column_left\":\"{}\",\"move_column_right\":\"{}\",\"cycle_column_width\":\"{}\",\"center_column\":\"{}\",\"toggle_stack\":\"{}\",\"move_workspace_prev\":\"{}\",\"move_workspace_next\":\"{}\",\"cycle_output\":\"{}\",\"move_window_to_output\":\"{}\",\"toggle_emily_text\":\"{}\",\"toggle_prism_ab\":\"{}\",\"quit_compositor\":\"{}\"}}",
        json_escape(&kb.toggle_launcher.display),
        json_escape(&kb.open_terminal.display),
        json_escape(&kb.open_files.display),
        json_escape(&kb.toggle_clipboard.display),
        json_escape(&kb.lock_session.display),
        json_escape(&kb.close_focused.display),
        json_escape(&kb.toggle_maximize.display),
        json_escape(&kb.toggle_fullscreen.display),
        json_escape(&kb.toggle_floating.display),
        json_escape(&kb.focus_left.display),
        json_escape(&kb.focus_right.display),
        json_escape(&kb.focus_up.display),
        json_escape(&kb.focus_down.display),
        json_escape(&kb.move_column_left.display),
        json_escape(&kb.move_column_right.display),
        json_escape(&kb.cycle_column_width.display),
        json_escape(&kb.center_column.display),
        json_escape(&kb.toggle_stack.display),
        json_escape(&kb.move_workspace_prev.display),
        json_escape(&kb.move_workspace_next.display),
        json_escape(&kb.cycle_output.display),
        json_escape(&kb.move_window_to_output.display),
        json_escape(&kb.toggle_emily_text.display),
        json_escape(&kb.toggle_prism_ab.display),
        json_escape(&kb.quit_compositor.display),
    );
    out.push('}');
    out
}

/// Parse one NDJSON command line against protocol v1.
pub fn parse_ipc_command(line: &str) -> Result<IpcCommand, &'static str> {
    let fields = parse_flat_json_object(line).map_err(|_| "invalid_command")?;

    match fields.get("version") {
        Some(JsonVal::Int(1)) => {}
        _ => return Err("unsupported_version"),
    }

    let cmd_name = match fields.get("cmd").or_else(|| fields.get("type")) {
        Some(JsonVal::Str(s)) => s.as_str(),
        _ => return Err("invalid_command"),
    };

    match cmd_name {
        "get_state" | "get_outputs" => Ok(IpcCommand::GetState),
        "switch_workspace" => {
            let Some(JsonVal::Int(idx)) = fields.get("index") else {
                return Err("invalid_command");
            };
            let index = usize::try_from(*idx).map_err(|_| "invalid_workspace")?;
            let output = match fields.get("output") {
                Some(JsonVal::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
                Some(JsonVal::Str(_)) | Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_output"),
            };
            Ok(IpcCommand::SwitchWorkspace { index, output })
        }
        "focus_direction" => {
            let Some(JsonVal::Str(dir)) = fields.get("dir") else {
                return Err("invalid_command");
            };
            match dir.as_str() {
                "left" => Ok(IpcCommand::FocusDirection(FocusDirection::Left)),
                "right" => Ok(IpcCommand::FocusDirection(FocusDirection::Right)),
                "up" => Ok(IpcCommand::FocusDirection(FocusDirection::Up)),
                "down" => Ok(IpcCommand::FocusDirection(FocusDirection::Down)),
                _ => Err("invalid_command"),
            }
        }
        "center_column" => Ok(IpcCommand::CenterColumn),
        "cycle_width" => Ok(IpcCommand::CycleWidth),
        "toggle_floating" => Ok(IpcCommand::ToggleFloating),
        "toggle_fullscreen" => Ok(IpcCommand::ToggleFullscreen),
        "toggle_prism_ab" => Ok(IpcCommand::TogglePrismAb),
        "close_focused" => Ok(IpcCommand::CloseFocused),
        "cycle_output" => Ok(IpcCommand::CycleOutput),
        "focus_output" => {
            let Some(JsonVal::Str(s)) = fields.get("output") else {
                return Err("invalid_output");
            };
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err("invalid_output");
            }
            Ok(IpcCommand::FocusOutput(trimmed.to_string()))
        }
        "move_window_to_output" => {
            let output = match fields.get("output") {
                Some(JsonVal::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
                Some(JsonVal::Str(_)) | Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_output"),
            };
            Ok(IpcCommand::MoveWindowToOutput(output))
        }
        "switch_kb_layout" => {
            let Some(JsonVal::Int(idx)) = fields.get("index") else {
                return Err("invalid_command");
            };
            usize::try_from(*idx)
                .map(IpcCommand::SwitchKbLayout)
                .map_err(|_| "invalid_layout")
        }
        "get_cursor_pos" => Ok(IpcCommand::GetCursorPos),
        "get_window_at_cursor" => Ok(IpcCommand::GetWindowAtCursor),
        "set_blur" => {
            let enabled = match fields.get("enabled") {
                Some(JsonVal::Bool(b)) => *b,
                _ => true,
            };
            let ignore_alpha = match fields.get("ignore_alpha") {
                Some(JsonVal::Float(v)) => (*v as f32).clamp(0.02, 0.95),
                Some(JsonVal::Int(v)) => (*v as f32).clamp(0.02, 0.95),
                _ => 0.45,
            };
            Ok(IpcCommand::SetBlur {
                enabled,
                ignore_alpha,
            })
        }
        "set_border_color" => {
            let focused = match fields.get("focused") {
                Some(JsonVal::Str(s)) => parse_hex_rgba(s, 0.94).ok_or("invalid_border_color")?,
                _ => return Err("invalid_border_color"),
            };
            let unfocused = match fields.get("unfocused") {
                Some(JsonVal::Str(s)) if !s.trim().is_empty() => {
                    Some(parse_hex_rgba(s, 0.68).ok_or("invalid_border_color")?)
                }
                Some(JsonVal::Str(_)) | Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_border_color"),
            };
            Ok(IpcCommand::SetBorderColor { focused, unfocused })
        }
        "set_cursor_theme" => {
            let theme = match fields.get("theme") {
                Some(JsonVal::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
                _ => return Err("invalid_cursor_theme"),
            };
            let size = match fields.get("size") {
                Some(JsonVal::Int(v)) => {
                    let s = u32::try_from(*v).map_err(|_| "invalid_cursor_size")?;
                    if !(12..=128).contains(&s) {
                        return Err("invalid_cursor_size");
                    }
                    Some(s)
                }
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_cursor_size"),
            };
            Ok(IpcCommand::SetCursorTheme { theme, size })
        }
        "capture_focused_preview" => {
            let parse_dim = |key: &str, default: i32| -> Result<i32, &'static str> {
                match fields.get(key) {
                    Some(JsonVal::Int(v)) => {
                        let d = i32::try_from(*v).map_err(|_| "invalid_preview_size")?;
                        Ok(d.clamp(64, 1024))
                    }
                    None => Ok(default),
                    Some(_) => Err("invalid_preview_size"),
                }
            };
            let max_width = parse_dim("max_width", 480)?;
            let max_height = parse_dim("max_height", 360)?;
            Ok(IpcCommand::CaptureFocusedPreview {
                max_width,
                max_height,
            })
        }
        "set_output_policy" => {
            let output = match fields.get("output") {
                Some(JsonVal::Str(s)) if !s.is_empty() => Some(s.clone()),
                Some(JsonVal::Str(_)) | Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_command"),
            };
            let scale = match fields.get("scale") {
                Some(JsonVal::Float(v)) => Some(*v),
                Some(JsonVal::Int(v)) => Some(*v as f64),
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_scale"),
            };
            let prism_mode = match fields.get("prism_mode") {
                Some(JsonVal::Str(s)) => Some(parse_prism_mode_str(s)?),
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_prism_mode"),
            };
            let render_scale = match fields.get("render_scale") {
                Some(JsonVal::Int(v)) => {
                    let r = i32::try_from(*v).map_err(|_| "invalid_render_scale")?;
                    Some(Some(r))
                }
                Some(JsonVal::Null) => Some(None),
                None => None,
                Some(_) => return Err("invalid_render_scale"),
            };
            Ok(IpcCommand::SetOutputPolicy {
                output,
                scale,
                prism_mode,
                render_scale,
            })
        }
        "configure_outputs" => {
            let Some(JsonVal::Array(items)) = fields.get("outputs") else {
                return Err("invalid_outputs");
            };
            let mut reqs = Vec::with_capacity(items.len());
            for item in items {
                let JsonVal::Obj(obj) = item else {
                    return Err("invalid_outputs");
                };
                let Some(JsonVal::Str(name)) = obj.get("name").or_else(|| obj.get("output")) else {
                    return Err("unknown_output");
                };
                let enabled = match obj.get("enabled") {
                    Some(JsonVal::Bool(b)) => Some(*b),
                    Some(JsonVal::Null) | None => None,
                    Some(_) => return Err("invalid_outputs"),
                };
                let opt_i32 = |key: &str, err: &'static str| -> Result<Option<i32>, &'static str> {
                    match obj.get(key) {
                        Some(JsonVal::Int(v)) => i32::try_from(*v).map(Some).map_err(|_| err),
                        Some(JsonVal::Null) | None => Ok(None),
                        Some(_) => Err(err),
                    }
                };
                let x = opt_i32("x", "invalid_outputs")?;
                let y = opt_i32("y", "invalid_outputs")?;
                let width = opt_i32("w", "invalid_mode")?;
                let height = opt_i32("h", "invalid_mode")?;
                let refresh_mhz = opt_i32("refresh_mhz", "invalid_mode")?;
                let scale = match obj.get("scale") {
                    Some(JsonVal::Float(v)) => Some(*v),
                    Some(JsonVal::Int(v)) => Some(*v as f64),
                    Some(JsonVal::Null) | None => None,
                    Some(_) => return Err("invalid_scale"),
                };
                let prism_mode = match obj.get("prism_mode") {
                    Some(JsonVal::Str(s)) => Some(parse_prism_mode_str(s)?),
                    Some(JsonVal::Null) | None => None,
                    Some(_) => return Err("invalid_prism_mode"),
                };
                let render_scale = match obj.get("render_scale") {
                    Some(JsonVal::Int(v)) => {
                        let r = i32::try_from(*v).map_err(|_| "invalid_render_scale")?;
                        Some(Some(r))
                    }
                    Some(JsonVal::Null) => Some(None),
                    None => None,
                    Some(_) => return Err("invalid_render_scale"),
                };
                let transform = match obj.get("transform") {
                    Some(JsonVal::Str(s)) => Some(parse_output_transform(s)?),
                    Some(JsonVal::Null) | None => None,
                    Some(_) => return Err("invalid_transform"),
                };
                reqs.push(OutputConfigRequest {
                    name: name.clone(),
                    enabled,
                    x,
                    y,
                    width,
                    height,
                    refresh_mhz,
                    scale,
                    prism_mode,
                    render_scale,
                    transform,
                });
            }
            Ok(IpcCommand::ConfigureOutputs(reqs))
        }
        "create_virtual_output" => {
            let name = match fields.get("name") {
                Some(JsonVal::Str(s)) => s.trim().to_string(),
                Some(JsonVal::Null) | None => String::new(),
                Some(_) => return Err("invalid_output_name"),
            };
            let width = match fields.get("width") {
                Some(JsonVal::Int(v)) => i32::try_from(*v).map_err(|_| "invalid_virtual_size")?,
                _ => return Err("invalid_virtual_size"),
            };
            let height = match fields.get("height") {
                Some(JsonVal::Int(v)) => i32::try_from(*v).map_err(|_| "invalid_virtual_size")?,
                _ => return Err("invalid_virtual_size"),
            };
            let refresh_mhz = match fields.get("refresh_mhz") {
                Some(JsonVal::Int(v)) => {
                    i32::try_from(*v).map_err(|_| "invalid_virtual_refresh")?
                }
                Some(JsonVal::Null) | None => 60_000,
                Some(_) => return Err("invalid_virtual_refresh"),
            };
            let scale = match fields.get("scale") {
                Some(JsonVal::Float(v)) => *v,
                Some(JsonVal::Int(v)) => *v as f64,
                Some(JsonVal::Null) | None => 1.0,
                Some(_) => return Err("invalid_virtual_scale"),
            };
            let exclusive = match fields.get("exclusive") {
                Some(JsonVal::Bool(b)) => *b,
                Some(JsonVal::Null) | None => true,
                Some(_) => return Err("invalid_virtual_exclusive"),
            };
            let x = match fields.get("x") {
                Some(JsonVal::Int(v)) => {
                    Some(i32::try_from(*v).map_err(|_| "invalid_virtual_position")?)
                }
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_virtual_position"),
            };
            let y = match fields.get("y") {
                Some(JsonVal::Int(v)) => {
                    Some(i32::try_from(*v).map_err(|_| "invalid_virtual_position")?)
                }
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_virtual_position"),
            };
            Ok(IpcCommand::CreateVirtualOutput(VirtualOutputSpec {
                name,
                width,
                height,
                refresh_mhz,
                scale,
                exclusive,
                x,
                y,
            }))
        }
        "destroy_virtual_output" => {
            let name = match fields.get("name") {
                Some(JsonVal::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
                _ => return Err("invalid_output_name"),
            };
            Ok(IpcCommand::DestroyVirtualOutput { name })
        }
        "set_remote_config" => {
            let physical_dpms_off = match fields.get("physical_dpms_off") {
                Some(JsonVal::Bool(b)) => Some(*b),
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_remote_config"),
            };
            let allow_lock_screen = match fields.get("allow_lock_screen") {
                Some(JsonVal::Bool(b)) => Some(*b),
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_remote_config"),
            };
            if physical_dpms_off.is_none() && allow_lock_screen.is_none() {
                return Err("invalid_remote_config");
            }
            Ok(IpcCommand::SetRemoteConfig {
                physical_dpms_off,
                allow_lock_screen,
            })
        }
        "set_xkb_config" => {
            let layout = match fields.get("layout") {
                Some(JsonVal::Str(s)) => s.clone(),
                None => String::new(),
                Some(_) => return Err("invalid_xkb_config"),
            };
            let variant = match fields.get("variant") {
                Some(JsonVal::Str(s)) => s.clone(),
                None => String::new(),
                Some(_) => return Err("invalid_xkb_config"),
            };
            let model = match fields.get("model") {
                Some(JsonVal::Str(s)) => s.clone(),
                None => String::new(),
                Some(_) => return Err("invalid_xkb_config"),
            };
            let options = match fields.get("options") {
                Some(JsonVal::Str(s)) if !s.is_empty() => Some(s.clone()),
                Some(JsonVal::Str(_)) | Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_xkb_config"),
            };
            let repeat_delay = match fields.get("repeat_delay") {
                Some(JsonVal::Int(v)) => i32::try_from(*v).map_err(|_| "invalid_repeat_info")?,
                None => 250,
                Some(_) => return Err("invalid_repeat_info"),
            };
            let repeat_rate = match fields.get("repeat_rate") {
                Some(JsonVal::Int(v)) => i32::try_from(*v).map_err(|_| "invalid_repeat_info")?,
                None => 25,
                Some(_) => return Err("invalid_repeat_info"),
            };
            Ok(IpcCommand::SetXkbConfig {
                layout,
                variant,
                model,
                options,
                repeat_delay,
                repeat_rate,
            })
        }
        "set_flow_config" => {
            let outer_gap = match fields.get("outer_gap") {
                Some(JsonVal::Int(v)) => i32::try_from(*v).map_err(|_| "invalid_flow_config")?,
                None => 12,
                Some(_) => return Err("invalid_flow_config"),
            };
            let column_gap = match fields.get("column_gap") {
                Some(JsonVal::Int(v)) => i32::try_from(*v).map_err(|_| "invalid_flow_config")?,
                None => 12,
                Some(_) => return Err("invalid_flow_config"),
            };
            let row_gap = match fields.get("row_gap") {
                Some(JsonVal::Int(v)) => i32::try_from(*v).map_err(|_| "invalid_flow_config")?,
                None => 12,
                Some(_) => return Err("invalid_flow_config"),
            };
            let corner_radius = match fields.get("corner_radius") {
                Some(JsonVal::Float(v)) => *v as f32,
                Some(JsonVal::Int(v)) => *v as f32,
                None => 12.0,
                Some(_) => return Err("invalid_flow_config"),
            };
            let default_column_width_percent = match fields.get("default_column_width_percent") {
                Some(JsonVal::Int(v)) => {
                    let pct = u8::try_from(*v).map_err(|_| "invalid_flow_config")?;
                    Some(ColumnWidthPreset::from_percent(pct).ok_or("invalid_flow_config")?)
                }
                Some(JsonVal::Float(v)) => {
                    if !v.is_finite() {
                        return Err("invalid_flow_config");
                    }
                    let pct = u8::try_from(v.round() as i64).map_err(|_| "invalid_flow_config")?;
                    Some(ColumnWidthPreset::from_percent(pct).ok_or("invalid_flow_config")?)
                }
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_flow_config"),
            };
            let default_column_width = match (
                default_column_width_percent,
                fields.get("default_column_width"),
            ) {
                (Some(pct_preset), _) => Some(pct_preset),
                (None, Some(JsonVal::Str(s))) => {
                    Some(ColumnWidthPreset::from_name(s).ok_or("invalid_flow_config")?)
                }
                (None, Some(JsonVal::Null)) | (None, None) => None,
                (None, Some(_)) => return Err("invalid_flow_config"),
            };
            let center_on_focus = match fields.get("center_on_focus") {
                Some(JsonVal::Bool(b)) => Some(*b),
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_flow_config"),
            };
            Ok(IpcCommand::SetFlowConfig {
                outer_gap,
                column_gap,
                row_gap,
                corner_radius,
                default_column_width,
                center_on_focus,
            })
        }
        "set_input_config" => {
            let natural_scroll = match fields.get("natural_scroll") {
                Some(JsonVal::Bool(b)) => *b,
                None => false,
                Some(_) => return Err("invalid_input_config"),
            };
            let pointer_accel = match fields.get("pointer_accel") {
                Some(JsonVal::Float(v)) => *v,
                Some(JsonVal::Int(v)) => *v as f64,
                None => 0.0,
                Some(_) => return Err("invalid_input_config"),
            };
            let num_lock = match fields.get("num_lock") {
                Some(JsonVal::Bool(b)) => Some(*b),
                Some(JsonVal::Null) | None => None,
                Some(_) => return Err("invalid_input_config"),
            };
            Ok(IpcCommand::SetInputConfig {
                natural_scroll,
                pointer_accel,
                num_lock,
            })
        }
        "set_idle_config" => {
            let parse_u32 = |key: &str, default: u32| -> Result<u32, &'static str> {
                match fields.get(key) {
                    Some(JsonVal::Int(v)) => u32::try_from(*v).map_err(|_| "invalid_idle_config"),
                    None => Ok(default),
                    Some(_) => Err("invalid_idle_config"),
                }
            };
            let lock_seconds = parse_u32("lock_seconds", 300)?;
            let dpms_seconds = parse_u32("dpms_seconds", 600)?;
            let suspend_seconds = parse_u32("suspend_seconds", 1200)?;
            let lock_before_sleep = match fields.get("lock_before_sleep") {
                Some(JsonVal::Bool(b)) => *b,
                None => true,
                Some(_) => return Err("invalid_idle_config"),
            };
            Ok(IpcCommand::SetIdleConfig {
                lock_seconds,
                dpms_seconds,
                suspend_seconds,
                lock_before_sleep,
            })
        }
        "set_dpms" => {
            let enabled = match fields.get("enabled") {
                Some(JsonVal::Bool(b)) => *b,
                _ => return Err("invalid_dpms"),
            };
            Ok(IpcCommand::SetDpms { enabled })
        }
        "set_keybindings" => {
            let mut table = crate::input::KeybindTable::default();
            let parse_field =
                |key: &str, slot: &mut crate::input::KeyBinding| -> Result<(), &'static str> {
                    if let Some(val) = fields.get(key) {
                        let JsonVal::Str(spec) = val else {
                            return Err("invalid_keybindings");
                        };
                        *slot = crate::input::parse_keybinding(spec)?;
                    }
                    Ok(())
                };
            parse_field("toggle_launcher", &mut table.toggle_launcher)?;
            parse_field("open_terminal", &mut table.open_terminal)?;
            parse_field("open_files", &mut table.open_files)?;
            parse_field("toggle_clipboard", &mut table.toggle_clipboard)?;
            parse_field("capture_region", &mut table.capture_region)?;
            parse_field("capture_fullscreen", &mut table.capture_fullscreen)?;
            parse_field("lock_session", &mut table.lock_session)?;
            parse_field("close_focused", &mut table.close_focused)?;
            parse_field("toggle_maximize", &mut table.toggle_maximize)?;
            parse_field("toggle_fullscreen", &mut table.toggle_fullscreen)?;
            parse_field("toggle_floating", &mut table.toggle_floating)?;
            parse_field("focus_left", &mut table.focus_left)?;
            parse_field("focus_right", &mut table.focus_right)?;
            parse_field("focus_up", &mut table.focus_up)?;
            parse_field("focus_down", &mut table.focus_down)?;
            parse_field("move_column_left", &mut table.move_column_left)?;
            parse_field("move_column_right", &mut table.move_column_right)?;
            parse_field("cycle_column_width", &mut table.cycle_column_width)?;
            parse_field("center_column", &mut table.center_column)?;
            parse_field("toggle_stack", &mut table.toggle_stack)?;
            parse_field("move_workspace_prev", &mut table.move_workspace_prev)?;
            parse_field("move_workspace_next", &mut table.move_workspace_next)?;
            parse_field("cycle_output", &mut table.cycle_output)?;
            parse_field("move_window_to_output", &mut table.move_window_to_output)?;
            parse_field("toggle_emily_text", &mut table.toggle_emily_text)?;
            parse_field("toggle_prism_ab", &mut table.toggle_prism_ab)?;
            parse_field("quit_compositor", &mut table.quit_compositor)?;
            Ok(IpcCommand::SetKeybindings(Box::new(table)))
        }
        "prepare_handoff" => Ok(IpcCommand::PrepareHandoff),
        "quit" => Ok(IpcCommand::Quit),
        _ => Err("invalid_command"),
    }
}

fn parse_flat_json_object(input: &str) -> Result<HashMap<String, JsonVal>, ()> {
    let bytes = input.trim().as_bytes();
    let mut pos = 0;
    let map = parse_json_object_at(bytes, &mut pos)?;
    skip_ws(bytes, &mut pos);
    if pos == bytes.len() { Ok(map) } else { Err(()) }
}

fn parse_json_object_at(bytes: &[u8], pos: &mut usize) -> Result<HashMap<String, JsonVal>, ()> {
    if bytes.get(*pos) != Some(&b'{') {
        return Err(());
    }
    *pos += 1;
    let mut map = HashMap::new();

    skip_ws(bytes, pos);
    if bytes.get(*pos) == Some(&b'}') {
        *pos += 1;
        return Ok(map);
    }

    loop {
        skip_ws(bytes, pos);
        let key = parse_json_string(bytes, pos)?;
        skip_ws(bytes, pos);
        if bytes.get(*pos) != Some(&b':') {
            return Err(());
        }
        *pos += 1;
        skip_ws(bytes, pos);
        let val = parse_json_value(bytes, pos)?;
        map.insert(key, val);

        skip_ws(bytes, pos);
        match bytes.get(*pos) {
            Some(&b',') => *pos += 1,
            Some(&b'}') => {
                *pos += 1;
                return Ok(map);
            }
            _ => return Err(()),
        }
    }
}

fn parse_json_array_at(bytes: &[u8], pos: &mut usize) -> Result<Vec<JsonVal>, ()> {
    if bytes.get(*pos) != Some(&b'[') {
        return Err(());
    }
    *pos += 1;
    let mut items = Vec::new();
    skip_ws(bytes, pos);
    if bytes.get(*pos) == Some(&b']') {
        *pos += 1;
        return Ok(items);
    }
    loop {
        skip_ws(bytes, pos);
        items.push(parse_json_value(bytes, pos)?);
        skip_ws(bytes, pos);
        match bytes.get(*pos) {
            Some(&b',') => *pos += 1,
            Some(&b']') => {
                *pos += 1;
                return Ok(items);
            }
            _ => return Err(()),
        }
    }
}

fn skip_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_json_string(bytes: &[u8], pos: &mut usize) -> Result<String, ()> {
    if bytes.get(*pos) != Some(&b'"') {
        return Err(());
    }
    *pos += 1;
    let mut out = String::new();
    while *pos < bytes.len() {
        let ch = bytes[*pos];
        if ch == b'"' {
            *pos += 1;
            return Ok(out);
        }
        if ch == b'\\' {
            *pos += 1;
            let esc = *bytes.get(*pos).ok_or(())?;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'b' => out.push('\x08'),
                b'f' => out.push('\x0c'),
                b'u' => {
                    if *pos + 4 >= bytes.len() {
                        return Err(());
                    }
                    let hex = std::str::from_utf8(&bytes[*pos + 1..*pos + 5]).map_err(|_| ())?;
                    let code = u32::from_str_radix(hex, 16).map_err(|_| ())?;
                    let decoded = char::from_u32(code).ok_or(())?;
                    out.push(decoded);
                    *pos += 4;
                }
                _ => return Err(()),
            }
            *pos += 1;
        } else {
            let rest = std::str::from_utf8(&bytes[*pos..]).map_err(|_| ())?;
            let decoded = rest.chars().next().ok_or(())?;
            if (decoded as u32) < 0x20 {
                return Err(());
            }
            out.push(decoded);
            *pos += decoded.len_utf8();
        }
    }
    Err(())
}

fn parse_json_value(bytes: &[u8], pos: &mut usize) -> Result<JsonVal, ()> {
    match bytes.get(*pos) {
        Some(&b'"') => parse_json_string(bytes, pos).map(JsonVal::Str),
        Some(&b'{') => parse_json_object_at(bytes, pos).map(JsonVal::Obj),
        Some(&b'[') => parse_json_array_at(bytes, pos).map(JsonVal::Array),
        Some(&b't') if bytes[*pos..].starts_with(b"true") => {
            *pos += 4;
            Ok(JsonVal::Bool(true))
        }
        Some(&b'f') if bytes[*pos..].starts_with(b"false") => {
            *pos += 5;
            Ok(JsonVal::Bool(false))
        }
        Some(&b'n') if bytes[*pos..].starts_with(b"null") => {
            *pos += 4;
            Ok(JsonVal::Null)
        }
        Some(&b'-') | Some(b'0'..=b'9') => {
            let start = *pos;
            if bytes[*pos] == b'-' {
                *pos += 1;
            }
            let digits_start = *pos;
            while *pos < bytes.len() && bytes[*pos].is_ascii_digit() {
                *pos += 1;
            }
            if *pos == digits_start {
                return Err(());
            }
            let mut is_float = false;
            if bytes.get(*pos) == Some(&b'.') {
                is_float = true;
                *pos += 1;
                let frac_start = *pos;
                while *pos < bytes.len() && bytes[*pos].is_ascii_digit() {
                    *pos += 1;
                }
                if *pos == frac_start {
                    return Err(());
                }
            }
            let num_str = std::str::from_utf8(&bytes[start..*pos]).map_err(|_| ())?;
            if is_float {
                let parsed = num_str.parse::<f64>().map_err(|_| ())?;
                Ok(JsonVal::Float(parsed))
            } else {
                let parsed = num_str.parse::<i64>().map_err(|_| ())?;
                Ok(JsonVal::Int(parsed))
            }
        }
        _ => Err(()),
    }
}

struct IpcClient {
    stream: UnixStream,
    read_buf: Vec<u8>,
}

/// Non-blocking Unix-domain-socket server driving live compositor IPC v1.
pub struct IpcServer {
    socket_path: PathBuf,
    listener: UnixListener,
    clients: Vec<IpcClient>,
    last_snapshot: String,
}

impl IpcServer {
    /// Bind an IPC Unix socket at `socket_path` (cleaning up any stale socket file).
    pub fn bind(socket_path: PathBuf) -> anyhow::Result<Self> {
        if let Some(parent) = socket_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if socket_path.exists() {
            let _ = fs::remove_file(&socket_path);
        }
        let listener = UnixListener::bind(&socket_path)?;
        listener.set_nonblocking(true)?;
        info!(path = %socket_path.display(), "Bound Veyra control IPC v1 socket");

        Ok(Self {
            socket_path,
            listener,
            clients: Vec::new(),
            last_snapshot: String::new(),
        })
    }

    /// Filesystem path of the bound Unix domain socket.
    pub fn path(&self) -> &Path {
        &self.socket_path
    }

    /// Accept clients, process pending NDJSON commands, and broadcast state diffs/events.
    pub fn poll(&mut self, state: &mut VeyraState) {
        state.prune_dead_lock_surfaces();
        state.refresh_keyboard_layout_cache();
        let pre_snapshot = serialize_state_snapshot(state);
        if self.last_snapshot.is_empty() {
            self.last_snapshot = pre_snapshot;
        } else if pre_snapshot != self.last_snapshot {
            self.last_snapshot = pre_snapshot.clone();
            self.broadcast_line(&pre_snapshot);
        }

        loop {
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    if let Err(err) = stream.set_nonblocking(true) {
                        warn!(?err, "Failed setting IPC client non-blocking");
                        continue;
                    }
                    let line = format!("{}\n", self.last_snapshot);
                    if stream.write_all(line.as_bytes()).is_ok() {
                        let _ = stream.flush();
                        self.clients.push(IpcClient {
                            stream,
                            read_buf: Vec::new(),
                        });
                        debug!(
                            clients = self.clients.len(),
                            "Accepted IPC v1 client connection"
                        );
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) => {
                    warn!(?err, "Error accepting IPC v1 client");
                    break;
                }
            }
        }

        let mut i = 0;
        while i < self.clients.len() {
            let mut disconnected = false;
            let mut buf = [0_u8; 4096];
            loop {
                match self.clients[i].stream.read(&mut buf) {
                    Ok(0) => {
                        disconnected = true;
                        break;
                    }
                    Ok(n) => {
                        self.clients[i].read_buf.extend_from_slice(&buf[..n]);
                        if self.clients[i].read_buf.len() > 64 * 1024 {
                            warn!("Closing IPC client exceeding 64 KiB line buffer");
                            disconnected = true;
                            break;
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        disconnected = true;
                        break;
                    }
                }
            }

            if !disconnected {
                let mut responses = Vec::new();
                while let Some(pos) = self.clients[i].read_buf.iter().position(|&b| b == b'\n') {
                    let raw: Vec<u8> = self.clients[i].read_buf.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&raw[..raw.len() - 1]);
                    if line.trim().is_empty() {
                        continue;
                    }
                    match parse_ipc_command(&line) {
                        Ok(IpcCommand::GetState) => {
                            let snap = serialize_state_snapshot(state);
                            responses.push(format!("{snap}\n"));
                            responses.push(format!(
                                "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":true}}\n"
                            ));
                        }
                        Ok(IpcCommand::GetCursorPos) => {
                            let (x, y) = state.pointer_logical_position();
                            responses.push(format!(
                                "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":true,\"x\":{x:.2},\"y\":{y:.2}}}\n"
                            ));
                        }
                        Ok(IpcCommand::GetWindowAtCursor) => {
                            let (cx, cy) = state.pointer_logical_position();
                            let hit = state
                                .layout
                                .window_descriptor_under(smithay::utils::Point::from((cx, cy)));
                            match hit {
                                Some(win) => responses.push(format!(
                                    "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":true,\"found\":true,\"cursor_x\":{cx:.2},\"cursor_y\":{cy:.2},\"id\":\"{}\",\"app_id\":\"{}\",\"title\":\"{}\",\"floating\":{}}}\n",
                                    json_escape(&win.id),
                                    json_escape(&win.app_id),
                                    json_escape(&win.title),
                                    win.floating,
                                )),
                                None => responses.push(format!(
                                    "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":true,\"found\":false,\"cursor_x\":{cx:.2},\"cursor_y\":{cy:.2}}}\n"
                                )),
                            }
                        }
                        Ok(IpcCommand::CreateVirtualOutput(spec)) => {
                            if state.is_session_locked() && !state.allow_remote_lock_screen {
                                responses.push(format!(
                                    "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":false,\"error\":\"session_locked\"}}\n"
                                ));
                            } else {
                                match state.create_virtual_output(spec) {
                                    Ok(name) => responses.push(format!(
                                        "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":true,\"name\":\"{}\"}}\n",
                                        json_escape(&name)
                                    )),
                                    Err(err) => responses.push(format!(
                                        "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":false,\"error\":\"{}\"}}\n",
                                        json_escape(err)
                                    )),
                                }
                            }
                        }
                        Ok(cmd) => match execute_ipc_command(state, cmd) {
                            Ok(()) => responses.push(format!(
                                "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":true}}\n"
                            )),
                            Err(err) => responses.push(format!(
                                "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":false,\"error\":\"{}\"}}\n",
                                json_escape(err)
                            )),
                        },
                        Err(err) => responses.push(format!(
                            "{{\"version\":{IPC_PROTOCOL_VERSION},\"type\":\"reply\",\"ok\":false,\"error\":\"{}\"}}\n",
                            json_escape(err)
                        )),
                    }
                }

                for resp in responses {
                    if self.clients[i].stream.write_all(resp.as_bytes()).is_err() {
                        disconnected = true;
                        break;
                    }
                }
                if !disconnected {
                    let _ = self.clients[i].stream.flush();
                }
            }

            if disconnected {
                self.clients.swap_remove(i);
            } else {
                i += 1;
            }
        }

        let events = std::mem::take(&mut state.pending_ipc_events);
        for event in events {
            self.broadcast_line(&event);
        }

        let next_snapshot = serialize_state_snapshot(state);
        if next_snapshot != self.last_snapshot {
            self.last_snapshot = next_snapshot.clone();
            self.broadcast_line(&next_snapshot);
        }
    }

    fn broadcast_line(&mut self, json_line: &str) {
        if self.clients.is_empty() {
            return;
        }
        let payload = format!("{json_line}\n");
        let bytes = payload.as_bytes();
        let mut i = 0;
        while i < self.clients.len() {
            let ok = self.clients[i].stream.write_all(bytes).is_ok()
                && self.clients[i].stream.flush().is_ok();
            if ok {
                i += 1;
            } else {
                self.clients.swap_remove(i);
            }
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        if self.socket_path.exists() {
            let _ = fs::remove_file(&self.socket_path);
        }
    }
}

fn is_allowed_while_locked(cmd: &IpcCommand) -> bool {
    matches!(
        cmd,
        IpcCommand::GetState
            | IpcCommand::GetCursorPos
            | IpcCommand::SwitchKbLayout(_)
            | IpcCommand::SetFlowConfig { .. }
            | IpcCommand::SetBlur { .. }
            | IpcCommand::SetBorderColor { .. }
            | IpcCommand::SetCursorTheme { .. }
            | IpcCommand::SetOutputPolicy { .. }
            | IpcCommand::ConfigureOutputs(_)
            | IpcCommand::CreateVirtualOutput(_)
            | IpcCommand::DestroyVirtualOutput { .. }
            | IpcCommand::SetRemoteConfig { .. }
            | IpcCommand::SetXkbConfig { .. }
            | IpcCommand::SetInputConfig { .. }
            | IpcCommand::SetIdleConfig { .. }
            | IpcCommand::SetKeybindings(_)
    )
}

fn execute_ipc_command(state: &mut VeyraState, cmd: IpcCommand) -> Result<(), &'static str> {
    if state.is_session_locked() && !is_allowed_while_locked(&cmd) {
        return Err("session_locked");
    }

    match cmd {
        IpcCommand::GetState => Ok(()),
        IpcCommand::SwitchWorkspace { index, output } => {
            if index >= state.layout.workspace_count() {
                return Err("invalid_workspace");
            }
            if let Some(ref name) = output
                && !state.layout.space().outputs().any(|o| o.name() == *name)
            {
                return Err("unknown_output");
            }
            state.flow_switch_workspace_on_output(output.as_deref(), index);
            Ok(())
        }
        IpcCommand::FocusDirection(dir) => {
            state.flow_focus_direction(dir);
            Ok(())
        }
        IpcCommand::CenterColumn => {
            state.flow_center_focused_column();
            Ok(())
        }
        IpcCommand::CycleWidth => {
            state.flow_cycle_column_width();
            Ok(())
        }
        IpcCommand::ToggleFloating => {
            state.flow_toggle_floating_focused();
            Ok(())
        }
        IpcCommand::ToggleFullscreen => {
            if let Some(window) = state.focused_window() {
                state.toggle_fullscreen_window(&window);
            }
            Ok(())
        }
        IpcCommand::TogglePrismAb => {
            state.toggle_prism_ab();
            Ok(())
        }
        IpcCommand::CloseFocused => {
            state.close_focused_window();
            Ok(())
        }
        IpcCommand::CycleOutput => {
            let _ = state.cycle_active_output();
            Ok(())
        }
        IpcCommand::FocusOutput(name) => state
            .focus_output_by_name(&name, true)
            .ok_or("unknown_output")
            .map(|_| ()),
        IpcCommand::MoveWindowToOutput(target) => {
            if let Some(ref name) = target
                && !state.layout.space().outputs().any(|o| o.name() == *name)
            {
                return Err("unknown_output");
            }
            let _ = state.move_focused_window_to_output(target.as_deref());
            Ok(())
        }
        IpcCommand::SwitchKbLayout(index) => state.switch_keyboard_layout(index),
        IpcCommand::GetCursorPos | IpcCommand::GetWindowAtCursor => Ok(()),
        IpcCommand::SetBlur {
            enabled,
            ignore_alpha,
        } => {
            state.blur_enabled = enabled;
            state.blur_ignore_alpha = ignore_alpha;
            state.pending_redraw = true;
            Ok(())
        }
        IpcCommand::SetBorderColor { focused, unfocused } => {
            state.set_border_colors(focused, unfocused);
            Ok(())
        }
        IpcCommand::SetCursorTheme { theme, size } => {
            state.set_cursor_theme(theme, size);
            Ok(())
        }
        IpcCommand::CaptureFocusedPreview {
            max_width,
            max_height,
        } => {
            state.request_focused_window_preview(max_width, max_height);
            Ok(())
        }
        IpcCommand::SetOutputPolicy {
            output,
            scale,
            prism_mode,
            render_scale,
        } => state
            .set_output_policy(output.as_deref(), scale, prism_mode, render_scale)
            .map(|_| ()),
        IpcCommand::ConfigureOutputs(reqs) => state.configure_outputs(reqs),
        IpcCommand::SetXkbConfig {
            layout,
            variant,
            model,
            options,
            repeat_delay,
            repeat_rate,
        } => state.set_xkb_config(
            &layout,
            &variant,
            &model,
            options.as_deref(),
            repeat_delay,
            repeat_rate,
        ),
        IpcCommand::SetFlowConfig {
            outer_gap,
            column_gap,
            row_gap,
            corner_radius,
            default_column_width,
            center_on_focus,
        } => state.set_flow_config(
            outer_gap,
            column_gap,
            row_gap,
            corner_radius,
            default_column_width,
            center_on_focus,
        ),
        IpcCommand::SetInputConfig {
            natural_scroll,
            pointer_accel,
            num_lock,
        } => state.set_input_config(natural_scroll, pointer_accel, num_lock),
        IpcCommand::SetIdleConfig {
            lock_seconds,
            dpms_seconds,
            suspend_seconds,
            lock_before_sleep,
        } => {
            state.set_idle_config(crate::state::IdleConfig {
                lock_seconds,
                dpms_seconds,
                suspend_seconds,
                lock_before_sleep,
            });
            Ok(())
        }
        IpcCommand::SetDpms { enabled } => {
            state.set_dpms_off(!enabled);
            Ok(())
        }
        IpcCommand::CreateVirtualOutput(spec) => {
            if state.is_session_locked() && !state.allow_remote_lock_screen {
                return Err("session_locked");
            }
            state.create_virtual_output(spec).map(|_| ())
        }
        IpcCommand::DestroyVirtualOutput { name } => {
            if state.is_session_locked() && !state.allow_remote_lock_screen {
                return Err("session_locked");
            }
            state.destroy_virtual_output(&name)
        }
        IpcCommand::SetRemoteConfig {
            physical_dpms_off,
            allow_lock_screen,
        } => {
            if state.is_session_locked() && !state.allow_remote_lock_screen {
                return Err("session_locked");
            }
            state.set_remote_config(physical_dpms_off, allow_lock_screen);
            Ok(())
        }
        IpcCommand::SetKeybindings(table) => {
            state.keybindings = *table;
            Ok(())
        }
        IpcCommand::PrepareHandoff => {
            if !state.greeter_mode {
                return Err("not_in_greeter_mode");
            }
            state.handoff_requested = true;
            state.loop_signal.stop();
            info!("IPC prepare_handoff received; initiating DRM handoff hold");
            Ok(())
        }
        IpcCommand::Quit => {
            info!("IPC quit command received; stopping compositor");
            state.loop_signal.stop();
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escape_handles_quotes_slashes_and_controls() {
        assert_eq!(
            json_escape("a\"b\\c\nd\x07"),
            "a\\\"b\\\\c\\nd\\u0007".to_string()
        );
    }

    #[test]
    fn parse_ipc_command_validates_version_and_commands() {
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"get_state"}"#),
            Ok(IpcCommand::GetState)
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"switch_workspace","index":2}"#),
            Ok(IpcCommand::SwitchWorkspace {
                index: 2,
                output: None,
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"switch_workspace","index":3,"output":"DP-2"}"#
            ),
            Ok(IpcCommand::SwitchWorkspace {
                index: 3,
                output: Some("DP-2".to_string()),
            })
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"focus_output","output":"DP-2"}"#),
            Ok(IpcCommand::FocusOutput("DP-2".to_string()))
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"focus_output","output":""}"#),
            Err("invalid_output")
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"move_window_to_output"}"#),
            Ok(IpcCommand::MoveWindowToOutput(None))
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"move_window_to_output","output":"DP-2"}"#),
            Ok(IpcCommand::MoveWindowToOutput(Some("DP-2".to_string())))
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"focus_direction","dir":"left"}"#),
            Ok(IpcCommand::FocusDirection(FocusDirection::Left))
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"toggle_prism_ab"}"#),
            Ok(IpcCommand::TogglePrismAb)
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_blur","enabled":true,"ignore_alpha":0.42}"#
            ),
            Ok(IpcCommand::SetBlur {
                enabled: true,
                ignore_alpha: 0.42
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_blur","enabled":false,"ignore_alpha":0.001}"#
            ),
            Ok(IpcCommand::SetBlur {
                enabled: false,
                ignore_alpha: 0.02
            })
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":2,"cmd":"get_state"}"#),
            Err("unsupported_version")
        );
        assert_eq!(parse_ipc_command("{not valid json"), Err("invalid_command"));
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"switch_workspace","index":-1}"#),
            Err("invalid_workspace")
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"switch_kb_layout","index":0}"#),
            Ok(IpcCommand::SwitchKbLayout(0))
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"switch_kb_layout","index":-1}"#),
            Err("invalid_layout")
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"get_cursor_pos"}"#),
            Ok(IpcCommand::GetCursorPos)
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"get_window_at_cursor"}"#),
            Ok(IpcCommand::GetWindowAtCursor)
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_output_policy","output":"HDMI-A-3","scale":1.5,"prism_mode":"auto","render_scale":null}"#
            ),
            Ok(IpcCommand::SetOutputPolicy {
                output: Some("HDMI-A-3".to_string()),
                scale: Some(1.5),
                prism_mode: Some(PrismMode::Auto),
                render_scale: Some(None),
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_xkb_config","layout":"us,cn","variant":"","model":"pc105","options":"grp:alt_shift_toggle","repeat_delay":300,"repeat_rate":35}"#
            ),
            Ok(IpcCommand::SetXkbConfig {
                layout: "us,cn".to_string(),
                variant: String::new(),
                model: "pc105".to_string(),
                options: Some("grp:alt_shift_toggle".to_string()),
                repeat_delay: 300,
                repeat_rate: 35,
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_flow_config","outer_gap":16,"column_gap":20,"row_gap":14,"corner_radius":16.0}"#
            ),
            Ok(IpcCommand::SetFlowConfig {
                outer_gap: 16,
                column_gap: 20,
                row_gap: 14,
                corner_radius: 16.0,
                default_column_width: None,
                center_on_focus: None,
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_flow_config","outer_gap":12,"column_gap":12,"row_gap":12,"corner_radius":12.0,"default_column_width":"two-thirds","center_on_focus":true}"#
            ),
            Ok(IpcCommand::SetFlowConfig {
                outer_gap: 12,
                column_gap: 12,
                row_gap: 12,
                corner_radius: 12.0,
                default_column_width: Some(ColumnWidthPreset::TwoThirds),
                center_on_focus: Some(true),
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_flow_config","outer_gap":12,"column_gap":12,"row_gap":12,"corner_radius":12.0,"default_column_width_percent":75,"center_on_focus":true}"#
            ),
            Ok(IpcCommand::SetFlowConfig {
                outer_gap: 12,
                column_gap: 12,
                row_gap: 12,
                corner_radius: 12.0,
                default_column_width: Some(ColumnWidthPreset::Percent(75)),
                center_on_focus: Some(true),
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_flow_config","outer_gap":12,"column_gap":12,"row_gap":12,"corner_radius":12.0,"default_column_width":"invalid-width"}"#
            ),
            Err("invalid_flow_config")
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_input_config","natural_scroll":true,"pointer_accel":0.25}"#
            ),
            Ok(IpcCommand::SetInputConfig {
                natural_scroll: true,
                pointer_accel: 0.25,
                num_lock: None,
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_input_config","natural_scroll":false,"pointer_accel":0.0,"num_lock":true}"#
            ),
            Ok(IpcCommand::SetInputConfig {
                natural_scroll: false,
                pointer_accel: 0.0,
                num_lock: Some(true),
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_idle_config","lock_seconds":120,"dpms_seconds":300,"suspend_seconds":900,"lock_before_sleep":false}"#
            ),
            Ok(IpcCommand::SetIdleConfig {
                lock_seconds: 120,
                dpms_seconds: 300,
                suspend_seconds: 900,
                lock_before_sleep: false,
            })
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"set_dpms","enabled":false}"#),
            Ok(IpcCommand::SetDpms { enabled: false })
        );
        assert_eq!(
            serialize_idle_suspend(),
            r#"{"version":1,"type":"idle_suspend"}"#
        );
        let kb_parsed = parse_ipc_command(
            r#"{"version":1,"cmd":"set_keybindings","super_tap_launcher":false,"open_terminal":"Ctrl+Alt+T","open_files":"Super+F","toggle_clipboard":"Super+C","close_focused":"Super+Q"}"#,
        )
        .expect("set_keybindings parses");
        match kb_parsed {
            IpcCommand::SetKeybindings(table) => {
                assert_eq!(table.open_terminal.display, "Ctrl+Alt+T");
                assert_eq!(table.open_files.display, "Super+F");
                assert_eq!(table.toggle_clipboard.display, "Super+C");
                assert_eq!(table.close_focused.display, "Super+Q");
                assert_eq!(table.lock_session.display, "Super+Q");
            }
            other => panic!("unexpected parsed cmd: {other:?}"),
        }
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_keybindings","close_focused":"Ctrl+Alt+F2"}"#
            ),
            Err("invalid_keybindings")
        );
    }

    #[test]
    fn serialize_toggle_drawer_matches_v1_contract() {
        assert_eq!(
            serialize_toggle_drawer("launcher"),
            r#"{"version":1,"type":"toggle_drawer","drawer":"launcher"}"#
        );
    }

    #[test]
    fn serialize_open_terminal_matches_v1_contract() {
        assert_eq!(
            serialize_open_terminal(),
            r#"{"version":1,"type":"open_terminal"}"#
        );
    }

    #[test]
    fn serialize_open_files_and_clipboard_changed_match_v1_contract() {
        assert_eq!(
            serialize_open_files(),
            r#"{"version":1,"type":"open_files"}"#
        );
        assert_eq!(
            serialize_clipboard_changed(&[
                "text/plain;charset=utf-8".to_string(),
                "image/png".to_string(),
            ]),
            r#"{"version":1,"type":"clipboard_changed","mime_types":["text/plain;charset=utf-8","image/png"]}"#
        );
    }

    #[test]
    fn serialize_lock_session_matches_v1_contract() {
        assert_eq!(
            serialize_lock_session(),
            r#"{"version":1,"type":"lock_session"}"#
        );
    }

    #[test]
    fn prepare_handoff_command_parses_and_gates_on_greeter_mode() {
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"prepare_handoff"}"#),
            Ok(IpcCommand::PrepareHandoff)
        );
        let display: smithay::reexports::wayland_server::Display<VeyraState> =
            smithay::reexports::wayland_server::Display::new().expect("display");
        let loop_ev: smithay::reexports::calloop::EventLoop<'static, ()> =
            smithay::reexports::calloop::EventLoop::try_new().expect("loop");
        let mut state = VeyraState::new(
            display.handle(),
            loop_ev.get_signal(),
            "test-out",
            (1920, 1080).into(),
            crate::state::PrismConfig::default(),
            "wayland-test-handoff".to_string(),
        )
        .expect("state");

        assert!(!state.greeter_mode);
        assert_eq!(
            execute_ipc_command(&mut state, IpcCommand::PrepareHandoff),
            Err("not_in_greeter_mode")
        );
        assert!(!state.handoff_requested);

        state.greeter_mode = true;
        assert_eq!(
            execute_ipc_command(&mut state, IpcCommand::PrepareHandoff),
            Ok(())
        );
        assert!(state.handoff_requested);
        assert!(serialize_state_snapshot(&state).contains(r#""greeter_mode":true"#));
    }

    #[test]
    fn locked_compositor_allows_config_sync_and_blocks_interactive_actions() {
        assert!(is_allowed_while_locked(&IpcCommand::SetFlowConfig {
            outer_gap: 12,
            column_gap: 12,
            row_gap: 12,
            corner_radius: 12.0,
            default_column_width: Some(ColumnWidthPreset::Percent(100)),
            center_on_focus: Some(true),
        }));
        assert!(is_allowed_while_locked(&IpcCommand::GetState));
        assert!(is_allowed_while_locked(&IpcCommand::SwitchKbLayout(0)));
        assert!(!is_allowed_while_locked(&IpcCommand::CloseFocused));
        assert!(!is_allowed_while_locked(&IpcCommand::CycleWidth));
        assert!(!is_allowed_while_locked(&IpcCommand::SwitchWorkspace {
            index: 1,
            output: None,
        }));
        assert!(!is_allowed_while_locked(&IpcCommand::FocusOutput(
            "DP-1".to_string()
        )));
        assert!(!is_allowed_while_locked(&IpcCommand::MoveWindowToOutput(
            None
        )));
        assert!(!is_allowed_while_locked(&IpcCommand::PrepareHandoff));
        assert!(!is_allowed_while_locked(
            &IpcCommand::CaptureFocusedPreview {
                max_width: 480,
                max_height: 360
            }
        ));
        assert!(is_allowed_while_locked(&IpcCommand::SetBorderColor {
            focused: [0.2, 0.4, 0.9, 0.94],
            unfocused: None,
        }));
    }

    #[test]
    fn parses_set_border_color_and_capture_focused_preview_commands() {
        let parsed = parse_ipc_command(
            r##"{"version":1,"cmd":"set_border_color","focused":"#3452F4","unfocused":"#11223380"}"##,
        )
        .expect("valid set_border_color");
        match parsed {
            IpcCommand::SetBorderColor { focused, unfocused } => {
                assert!((focused[0] - 52.0 / 255.0).abs() < 0.002);
                assert!((focused[2] - 244.0 / 255.0).abs() < 0.002);
                assert!((focused[3] - 0.94).abs() < 0.001);
                let un = unfocused.expect("unfocused");
                assert!((un[3] - 128.0 / 255.0).abs() < 0.002);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert_eq!(
            parse_ipc_command(r##"{"version":1,"cmd":"set_border_color","focused":"bad"}"##),
            Err("invalid_border_color")
        );

        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"capture_focused_preview"}"#),
            Ok(IpcCommand::CaptureFocusedPreview {
                max_width: 480,
                max_height: 360,
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"capture_focused_preview","max_width":320,"max_height":240}"#
            ),
            Ok(IpcCommand::CaptureFocusedPreview {
                max_width: 320,
                max_height: 240,
            })
        );
        assert_eq!(
            parse_ipc_command(
                r#"{"version":1,"cmd":"set_cursor_theme","theme":"Bibata-Material-Sky-Blue-Light","size":32}"#,
            ),
            Ok(IpcCommand::SetCursorTheme {
                theme: "Bibata-Material-Sky-Blue-Light".to_string(),
                size: Some(32),
            })
        );
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"set_cursor_theme","theme":""}"#),
            Err("invalid_cursor_theme")
        );
        assert!(is_allowed_while_locked(&IpcCommand::SetCursorTheme {
            theme: "Bibata-Material-Pink-Pastel".to_string(),
            size: Some(24),
        }));

        let vcmd = parse_ipc_command(
            r#"{"version":1,"cmd":"create_virtual_output","width":3024,"height":1890,"refresh_mhz":120000,"scale":2.0}"#,
        )
        .expect("parse create_virtual_output");
        assert_eq!(
            vcmd,
            IpcCommand::CreateVirtualOutput(VirtualOutputSpec {
                name: String::new(),
                width: 3024,
                height: 1890,
                refresh_mhz: 120_000,
                scale: 2.0,
                exclusive: true,
                x: None,
                y: None,
            })
        );
        assert!(is_allowed_while_locked(&vcmd));

        let dcmd = parse_ipc_command(
            r#"{"version":1,"cmd":"destroy_virtual_output","name":"VIRTUAL-1"}"#,
        )
        .expect("parse destroy_virtual_output");
        assert_eq!(
            dcmd,
            IpcCommand::DestroyVirtualOutput {
                name: "VIRTUAL-1".to_string(),
            }
        );
        assert!(is_allowed_while_locked(&dcmd));

        let rcmd = parse_ipc_command(
            r#"{"version":1,"cmd":"set_remote_config","physical_dpms_off":true,"allow_lock_screen":false}"#,
        )
        .expect("parse set_remote_config");
        assert_eq!(
            rcmd,
            IpcCommand::SetRemoteConfig {
                physical_dpms_off: Some(true),
                allow_lock_screen: Some(false),
            }
        );
        assert!(is_allowed_while_locked(&rcmd));
        assert_eq!(
            parse_ipc_command(r#"{"version":1,"cmd":"set_remote_config"}"#),
            Err("invalid_remote_config")
        );
    }
}
