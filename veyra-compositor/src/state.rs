//! Authoritative compositor state and event-loop socket integration.

use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::Arc,
    time::{Duration, Instant},
};

use smithay::{
    backend::{
        allocator::{Format, dmabuf::Dmabuf},
        drm::DrmDeviceFd,
    },
    delegate_drm_syncobj,
    desktop::{
        PopupManager, Window, WindowSurfaceType, layer_map_for_output,
        utils::send_frames_surface_tree,
    },
    input::{
        Seat, SeatState,
        keyboard::{KeyboardTarget, XkbConfig},
        pointer::{
            CursorIcon, CursorImageStatus, Focus as PointerFocusMode,
            GrabStartData as PointerGrabStartData, MotionEvent,
        },
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{EventLoop, Interest, LoopSignal, PostAction, generic::Generic},
        wayland_protocols::{
            ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1,
            xdg::shell::server::xdg_toplevel,
        },
        wayland_protocols_wlr::{
            export_dmabuf::v1::server::zwlr_export_dmabuf_manager_v1::ZwlrExportDmabufManagerV1,
            screencopy::v1::server::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
            virtual_pointer::v1::server::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
        },
        wayland_server::{
            Display, DisplayHandle, ListeningSocket, Resource,
            backend::{ClientData, ClientId, DisconnectReason, GlobalId, ObjectId},
            protocol::wl_surface::WlSurface,
        },
    },
    utils::{IsAlive, Logical, Physical, Point, Rectangle, SERIAL_COUNTER, Size, Transform},
    wayland::{
        compositor::{
            CompositorClientState, CompositorHandler, CompositorState, send_surface_state,
            with_states,
        },
        cursor_shape::CursorShapeManagerState,
        dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufState, ImportNotifier},
        drm_syncobj::{
            DrmSyncPointSource, DrmSyncobjHandler, DrmSyncobjState, supports_syncobj_eventfd,
        },
        fractional_scale::{FractionalScaleManagerState, with_fractional_scale},
        input_method::InputMethodManagerState,
        output::OutputManagerState,
        seat::WaylandFocus,
        selection::{
            data_device::DataDeviceState,
            ext_data_control::DataControlState as ExtDataControlState,
            wlr_data_control::DataControlState as WlrDataControlState,
        },
        session_lock::SessionLockManagerState,
        shell::{
            wlr_layer::{KeyboardInteractivity, Layer as WlrLayer, WlrLayerShellState},
            xdg::{XdgShellState, decoration::XdgDecorationState},
        },
        shm::ShmState,
        socket::ListeningSocketSource,
        text_input::{TextInputManagerState, TextInputSeat},
        viewporter::ViewporterState,
        virtual_keyboard::VirtualKeyboardManagerState,
    },
};
use tracing::{debug, error, info, warn};

use crate::{
    coords::OutputGeometry,
    ipc::{serialize_idle_suspend, serialize_lock_session},
    layout::{FlowConfig, FlowLayout, FocusDirection, WindowLayer, flow::ColumnWidthPreset},
    prism::{FrameTimingStats, OutputRenderPolicy, PrismBudget, PrismMode},
    wayland::{
        export_dmabuf::PendingDmabufExport,
        screencopy::{PendingScreencopy, PendingWindowPreview},
    },
};

/// Authoritative idle timeout policy synchronized from `veyra-services`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleConfig {
    pub lock_seconds: u32,
    pub dpms_seconds: u32,
    pub suspend_seconds: u32,
    pub lock_before_sleep: bool,
}

impl Default for IdleConfig {
    fn default() -> Self {
        Self {
            lock_seconds: 300,
            dpms_seconds: 600,
            suspend_seconds: 1200,
            lock_before_sleep: true,
        }
    }
}

/// Compositor inactivity tracker driving auto-lock, DPMS display blanking, and suspend IPC events.
#[derive(Debug, Clone)]
pub struct IdleTracker {
    pub config: IdleConfig,
    pub last_activity: Instant,
    pub lock_triggered: bool,
    pub dpms_off: bool,
    pub suspend_triggered: bool,
}

impl IdleTracker {
    pub fn new(now: Instant) -> Self {
        Self {
            config: IdleConfig::default(),
            last_activity: now,
            lock_triggered: false,
            dpms_off: false,
            suspend_triggered: false,
        }
    }

    pub fn elapsed_seconds(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.last_activity).as_secs()
    }
}

/// Seat focus wrapper supporting both root `WlSurface` and `PopupKind`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceFocus(pub WlSurface);

/// Anchor state used to adjust window origin on left/top interactive resize.
#[derive(Debug, Clone, Copy)]
pub struct ResizeAnchor {
    pub edges: xdg_toplevel::ResizeEdge,
    pub initial_location: Point<i32, Logical>,
    pub initial_size: Size<i32, Logical>,
    pub active: bool,
}

/// Startup Prism policy configuration supplied via CLI or test harness.
#[derive(Debug, Clone, Copy)]
pub struct PrismConfig {
    /// Explicit requested UI scale `S > 0`; `None` uses host window scale factor or `auto_scale`.
    pub requested_scale: Option<f64>,
    /// Automatically choose recommended per-output UI scale from display DPI/resolution.
    pub auto_scale: bool,
    pub requested_mode: PrismMode,
    pub explicit_render_scale: Option<i32>,
    pub budget: PrismBudget,
}

/// Supported hardware display mode descriptor exported over IPC v1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputModeInfo {
    pub width: i32,
    pub height: i32,
    pub refresh_mhz: i32,
    pub preferred: bool,
}

/// Physical connector capabilities (including disabled connected outputs) tracked by DRM.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputConnectorInfo {
    pub name: String,
    pub enabled: bool,
    pub is_virtual: bool,
    pub physical_w: i32,
    pub physical_h: i32,
    pub physical_mm_w: i32,
    pub physical_mm_h: i32,
    pub refresh_mhz: i32,
    pub transform: Transform,
    pub make: String,
    pub model: String,
    pub modes: Vec<OutputModeInfo>,
}

/// Specification for creating a dynamic virtual display (`create_virtual_output` IPC).
#[derive(Debug, Clone, PartialEq)]
pub struct VirtualOutputSpec {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub refresh_mhz: i32,
    pub scale: f64,
    pub exclusive: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

/// Deferred virtual output lifecycle operation applied on the DRM backend loop.
#[derive(Debug, Clone, PartialEq)]
pub enum PendingVirtualOutputOp {
    Create(VirtualOutputSpec),
    Destroy { name: String },
}

/// Per-output configuration delta submitted via `configure_outputs` IPC.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputConfigRequest {
    pub name: String,
    pub enabled: Option<bool>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub refresh_mhz: Option<i32>,
    pub scale: Option<f64>,
    pub prism_mode: Option<PrismMode>,
    pub render_scale: Option<Option<i32>>,
    pub transform: Option<Transform>,
}

/// Parse a canonical transform string (`"normal"`, `"90"`, `"180"`, `"270"`).
pub fn parse_output_transform(raw: &str) -> Result<Transform, &'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "normal" | "0" => Ok(Transform::Normal),
        "90" => Ok(Transform::_90),
        "180" => Ok(Transform::_180),
        "270" => Ok(Transform::_270),
        _ => Err("invalid_transform"),
    }
}

/// Return canonical IPC / config string name for `Transform`.
pub fn output_transform_name(t: Transform) -> &'static str {
    match t {
        Transform::Normal => "normal",
        Transform::_90 => "90",
        Transform::_180 => "180",
        Transform::_270 => "270",
        Transform::Flipped => "flipped",
        Transform::Flipped90 => "flipped-90",
        Transform::Flipped180 => "flipped-180",
        Transform::Flipped270 => "flipped-270",
    }
}

/// Compute logical output dimensions taking 90/270-degree orientation into account.
pub fn oriented_logical_size(
    policy: &OutputRenderPolicy,
    transform: Transform,
) -> Size<i32, Logical> {
    let w = policy.logical_size.w.round() as i32;
    let h = policy.logical_size.h.round() as i32;
    if matches!(
        transform,
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
    ) {
        (h, w).into()
    } else {
        (w, h).into()
    }
}

impl Default for PrismConfig {
    fn default() -> Self {
        Self {
            requested_scale: Some(1.0),
            auto_scale: false,
            requested_mode: PrismMode::Auto,
            explicit_render_scale: None,
            budget: PrismBudget::default(),
        }
    }
}

/// Per-client Wayland state attached when accepting new connections.
#[derive(Default, Debug)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}

    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

/// Core authoritative state owned by `veyra-compositor`.
pub struct VeyraState {
    pub display_handle: DisplayHandle,
    pub loop_signal: LoopSignal,
    pub start_time: Instant,
    pub socket_name: String,

    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    pub dmabuf_state: DmabufState,
    pub dmabuf_global: Option<DmabufGlobal>,
    pub pending_dmabuf_imports: Vec<(Dmabuf, ImportNotifier)>,
    pub syncobj_state: Option<DrmSyncobjState>,
    pub pending_sync_sources: Vec<(WlSurface, DrmSyncPointSource)>,
    pub fractional_scale_manager_state: FractionalScaleManagerState,
    pub viewporter_state: ViewporterState,
    pub cursor_shape_manager_state: CursorShapeManagerState,
    pub seat_state: SeatState<Self>,
    pub data_device_state: DataDeviceState,
    pub data_control_state: WlrDataControlState,
    pub ext_data_control_state: ExtDataControlState,
    pub output_manager_state: OutputManagerState,
    pub session_lock_state: SessionLockManagerState,
    pub text_input_manager_state: TextInputManagerState,
    pub input_method_manager_state: InputMethodManagerState,
    pub virtual_keyboard_manager_state: VirtualKeyboardManagerState,
    pub virtual_pointer_global: GlobalId,
    pub screencopy_global: GlobalId,
    pub pending_screencopies: Vec<PendingScreencopy>,
    pub export_dmabuf_global: GlobalId,
    pub pending_dmabuf_exports: Vec<PendingDmabufExport>,
    pub pending_window_preview: Option<PendingWindowPreview>,
    pub preview_seq: u64,
    pub active_lock: Option<ExtSessionLockV1>,
    pub idle: IdleTracker,

    pub seat: Seat<Self>,
    pub layout: FlowLayout,
    pub popups: PopupManager,
    pub resize_anchors: HashMap<ObjectId, ResizeAnchor>,
    pub output: Output,
    pub output_globals: HashMap<String, GlobalId>,
    pub output_geometry: OutputGeometry,
    pub cursor_status: CursorImageStatus,
    pub compositor_cursor_override: Option<CursorIcon>,
    pub dnd_icon: Option<WlSurface>,
    pub cursor_dirty: bool,
    pub cursor_theme: String,
    pub cursor_size: u32,
    pub cursor_theme_generation: u64,
    pub vt_switch_request: Option<i32>,
    pub prism_config: PrismConfig,
    pub render_policy: OutputRenderPolicy,
    pub output_policies: HashMap<String, OutputRenderPolicy>,
    pub frame_stats: FrameTimingStats,
    pub pending_redraw: bool,
    pub pending_ipc_events: Vec<String>,
    pub blur_enabled: bool,
    pub blur_ignore_alpha: f32,
    pub keybindings: crate::input::KeybindTable,
    pub kb_layouts: Vec<String>,
    pub kb_active_layout: usize,
    pub natural_scroll: bool,
    pub pointer_accel: f64,
    pub num_lock_default: bool,
    pub keyboard_led_dirty: bool,
    pub greeter_mode: bool,
    pub handoff_requested: bool,
    pub drm_backend_active: bool,
    pub connector_infos: HashMap<String, OutputConnectorInfo>,
    pub desired_output_configs: HashMap<String, OutputConfigRequest>,
    pub pending_output_reconfigs: Vec<OutputConfigRequest>,
    pub headless_disabled_outputs: HashMap<String, (Output, OutputRenderPolicy)>,
    pub virtual_outputs: HashSet<String>,
    pub pending_virtual_output_ops: Vec<PendingVirtualOutputOp>,
    pub remote_physical_dpms_off: bool,
    pub allow_remote_lock_screen: bool,
}

/// Map an `xdg_toplevel::ResizeEdge` to the matching compositor `CursorIcon`.
pub fn cursor_icon_for_resize_edge(edge: xdg_toplevel::ResizeEdge) -> CursorIcon {
    use xdg_toplevel::ResizeEdge;
    match edge {
        ResizeEdge::Left | ResizeEdge::Right => CursorIcon::EwResize,
        ResizeEdge::Top | ResizeEdge::Bottom => CursorIcon::NsResize,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorIcon::NwseResize,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorIcon::NeswResize,
        _ => CursorIcon::Default,
    }
}

impl VeyraState {
    /// Construct initial compositor state with one logical/physical output and
    /// default keyboard + pointer seat.
    pub fn new(
        display_handle: DisplayHandle,
        loop_signal: LoopSignal,
        output_name: &str,
        initial_physical_size: Size<i32, Physical>,
        prism_config: PrismConfig,
        socket_name: String,
    ) -> anyhow::Result<Self> {
        let compositor_state = CompositorState::new_v6::<Self>(&display_handle);
        let xdg_shell_state = XdgShellState::new::<Self>(&display_handle);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&display_handle);
        let layer_shell_state = WlrLayerShellState::new::<Self>(&display_handle);
        let shm_state = ShmState::new::<Self>(&display_handle, vec![]);
        let dmabuf_state = DmabufState::new();
        let fractional_scale_manager_state =
            FractionalScaleManagerState::new::<Self>(&display_handle);
        let viewporter_state = ViewporterState::new::<Self>(&display_handle);
        let cursor_shape_manager_state = CursorShapeManagerState::new::<Self>(&display_handle);
        let data_device_state = DataDeviceState::new::<Self>(&display_handle);
        let data_control_state =
            WlrDataControlState::new::<Self, _>(&display_handle, None, |_| true);
        let ext_data_control_state =
            ExtDataControlState::new::<Self, _>(&display_handle, None, |_| true);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&display_handle);
        let session_lock_state = SessionLockManagerState::new::<Self, _>(&display_handle, |_| true);
        let text_input_manager_state = TextInputManagerState::new::<Self>(&display_handle);
        let input_method_manager_state =
            InputMethodManagerState::new::<Self, _>(&display_handle, |_| true);
        let virtual_keyboard_manager_state =
            VirtualKeyboardManagerState::new::<Self, _>(&display_handle, |_| true);
        let virtual_pointer_global =
            display_handle.create_global::<Self, ZwlrVirtualPointerManagerV1, _>(2, ());
        let screencopy_global =
            display_handle.create_global::<Self, ZwlrScreencopyManagerV1, _>(3, ());
        let export_dmabuf_global =
            display_handle.create_global::<Self, ZwlrExportDmabufManagerV1, _>(1, ());

        let mut seat_state = SeatState::new();
        let mut seat = seat_state.new_wl_seat(&display_handle, "veyra-seat-0");

        if let Err(err) = seat.add_keyboard(XkbConfig::default(), 250, 25) {
            error!(?err, "Failed to initialize XKB keyboard on seat");
            return Err(anyhow::anyhow!("failed to initialize XKB keyboard: {err}"));
        }
        seat.add_pointer();

        let requested_scale = prism_config.requested_scale.unwrap_or(1.0);
        let render_policy = OutputRenderPolicy::resolve(
            initial_physical_size,
            requested_scale,
            prism_config.requested_mode,
            prism_config.explicit_render_scale,
            prism_config.budget,
        );
        if let Some(ref reason) = render_policy.fallback_reason {
            warn!(
                requested_scale = render_policy.requested_scale,
                reason = %reason,
                "Prism output scale policy fell back"
            );
        }

        let render_scale = render_policy.render_scale();
        let output_geometry = OutputGeometry::new(
            initial_physical_size,
            (0.0, 0.0).into(),
            render_policy.requested_scale,
            render_scale,
        );

        let output = Output::new(
            output_name.to_string(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Veyra".into(),
                model: "Nested".into(),
            },
        );
        let mut output_globals = HashMap::new();
        let initial_global = output.create_global::<Self>(&display_handle);
        output_globals.insert(output.name(), initial_global);
        set_client_output_mode_and_scale(
            &output,
            &render_policy,
            60_000,
            Some(Transform::Flipped180),
            Some((0, 0).into()),
        );

        let initial_viewport = Rectangle::new((0, 0).into(), output_geometry.logical_size_i32());
        let cursor_theme = std::env::var("XCURSOR_THEME")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "Bibata-Material-Pink-Pastel".to_string());
        let cursor_size = std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(24)
            .clamp(12, 128);

        let mut layout = FlowLayout::new(output_name, initial_viewport);
        layout.map_output(&output, (0, 0).into());
        layout.set_viewport_for_output(&output);
        let mut output_policies = HashMap::new();
        output_policies.insert(output.name(), render_policy.clone());

        let mut state = Self {
            display_handle,
            loop_signal,
            start_time: Instant::now(),
            socket_name,
            compositor_state,
            xdg_shell_state,
            xdg_decoration_state,
            layer_shell_state,
            shm_state,
            dmabuf_state,
            dmabuf_global: None,
            pending_dmabuf_imports: Vec::new(),
            syncobj_state: None,
            pending_sync_sources: Vec::new(),
            fractional_scale_manager_state,
            viewporter_state,
            cursor_shape_manager_state,
            seat_state,
            data_device_state,
            data_control_state,
            ext_data_control_state,
            output_manager_state,
            session_lock_state,
            text_input_manager_state,
            input_method_manager_state,
            virtual_keyboard_manager_state,
            virtual_pointer_global,
            screencopy_global,
            pending_screencopies: Vec::new(),
            export_dmabuf_global,
            pending_dmabuf_exports: Vec::new(),
            pending_window_preview: None,
            preview_seq: 0,
            active_lock: None,
            idle: IdleTracker::new(Instant::now()),
            seat,
            layout,
            popups: PopupManager::default(),
            resize_anchors: HashMap::new(),
            output,
            output_globals,
            output_geometry,
            cursor_status: CursorImageStatus::default_named(),
            compositor_cursor_override: None,
            dnd_icon: None,
            cursor_dirty: false,
            cursor_theme,
            cursor_size,
            cursor_theme_generation: 0,
            vt_switch_request: None,
            prism_config,
            render_policy,
            output_policies,
            frame_stats: FrameTimingStats::default(),
            pending_redraw: true,
            pending_ipc_events: Vec::new(),
            blur_enabled: true,
            blur_ignore_alpha: 0.45,
            keybindings: crate::input::KeybindTable::default(),
            kb_layouts: vec!["English (US)".to_string()],
            kb_active_layout: 0,
            natural_scroll: false,
            pointer_accel: 0.0,
            num_lock_default: false,
            keyboard_led_dirty: false,
            greeter_mode: false,
            handoff_requested: false,
            drm_backend_active: false,
            connector_infos: HashMap::new(),
            desired_output_configs: HashMap::new(),
            pending_output_reconfigs: Vec::new(),
            headless_disabled_outputs: HashMap::new(),
            virtual_outputs: HashSet::new(),
            pending_virtual_output_ops: Vec::new(),
            remote_physical_dpms_off: false,
            allow_remote_lock_screen: true,
        };
        state.refresh_keyboard_layout_cache();
        Ok(state)
    }

    /// Advertise `zwp_linux_dmabuf_v1` v4 with default device feedback (falling
    /// back to v3 if building feedback fails).
    pub fn init_dmabuf_v4(&mut self, main_device: u64, formats: Vec<Format>) {
        if self.dmabuf_global.is_some() {
            return;
        }
        let format_count = formats.len();
        match DmabufFeedbackBuilder::new(main_device, formats.clone()).build() {
            Ok(feedback) => {
                let global = self
                    .dmabuf_state
                    .create_global_with_default_feedback::<Self>(&self.display_handle, &feedback);
                self.dmabuf_global = Some(global);
                info!(
                    main_device,
                    format_count, "Enabled zwp_linux_dmabuf_v1 (v4 default feedback)"
                );
            }
            Err(err) => {
                warn!(
                    ?err,
                    "Failed to build DMA-BUF v4 feedback; falling back to v3 global"
                );
                self.init_dmabuf_v3(formats);
            }
        }
    }

    /// Advertise `zwp_linux_dmabuf_v1` v3 global without device feedback.
    pub fn init_dmabuf_v3(&mut self, formats: Vec<Format>) {
        if self.dmabuf_global.is_some() {
            return;
        }
        let format_count = formats.len();
        let global = self
            .dmabuf_state
            .create_global::<Self>(&self.display_handle, formats);
        self.dmabuf_global = Some(global);
        info!(format_count, "Enabled zwp_linux_dmabuf_v1 (v3 fallback)");
    }

    /// Advertise `wp_linux_drm_syncobj_v1` explicit synchronization when supported
    /// by the DRM device fd.
    pub fn init_drm_syncobj(&mut self, drm_fd: DrmDeviceFd) -> bool {
        if self.syncobj_state.is_some() {
            return true;
        }
        if !supports_syncobj_eventfd(&drm_fd) {
            warn!("DRM device does not support syncobj_eventfd; explicit sync disabled");
            return false;
        }
        self.syncobj_state = Some(DrmSyncobjState::new::<Self>(&self.display_handle, drm_fd));
        info!("Enabled wp_linux_drm_syncobj_v1 explicit sync");
        true
    }

    /// Track a newly advertised `wl_output` global by connector/output name.
    pub fn register_output_global(&mut self, name: String, global_id: GlobalId) {
        self.output_globals.insert(name, global_id);
    }

    /// Unadvertise a `wl_output` global from the Wayland registry when replaced or disconnected.
    pub fn remove_output_global(&mut self, name: &str) {
        if let Some(gid) = self.output_globals.remove(name) {
            self.display_handle.remove_global::<Self>(gid);
        }
    }

    fn pointer_active_outputs(&self) -> Vec<Output> {
        let all: Vec<Output> = self.layout.space().outputs().cloned().collect();
        if self.remote_physical_dpms_off && !self.virtual_outputs.is_empty() {
            let virt: Vec<Output> = all
                .iter()
                .filter(|o| self.virtual_outputs.contains(&o.name()))
                .cloned()
                .collect();
            if !virt.is_empty() {
                return virt;
            }
        }
        all
    }

    /// Bounding box across all active pointer outputs in logical coordinates (used for
    /// clamping relative `libinput` pointer motion). During exclusive remote mode, only
    /// virtual outputs are reachable so the remote cursor stays off blanked physical displays.
    pub fn pointer_bounds_logical(&self) -> Rectangle<f64, Logical> {
        let mut bounds: Option<Rectangle<i32, Logical>> = None;
        for out in self.pointer_active_outputs() {
            if let Some(geo) = self.layout.space().output_geometry(&out) {
                bounds = Some(match bounds {
                    Some(cur) => {
                        let min_x = cur.loc.x.min(geo.loc.x);
                        let min_y = cur.loc.y.min(geo.loc.y);
                        let max_x = (cur.loc.x + cur.size.w).max(geo.loc.x + geo.size.w);
                        let max_y = (cur.loc.y + cur.size.h).max(geo.loc.y + geo.size.h);
                        Rectangle::new((min_x, min_y).into(), (max_x - min_x, max_y - min_y).into())
                    }
                    None => geo,
                });
            }
        }
        bounds.map_or_else(
            || {
                Rectangle::new(
                    self.output_geometry.logical_origin,
                    self.output_geometry.logical_size(),
                )
            },
            |rect| rect.to_f64(),
        )
    }

    /// Clamp an arbitrary logical point into the union of all active output bounds
    /// (preventing the pointer from entering dead corners of L-shaped / uneven multi-display layouts,
    /// and trapping the cursor inside virtual outputs while exclusive remote DPMS is active).
    pub fn clamp_point_to_outputs(&self, target: Point<f64, Logical>) -> Point<f64, Logical> {
        let mut rects: Vec<Rectangle<f64, Logical>> = self
            .pointer_active_outputs()
            .into_iter()
            .filter_map(|out| self.layout.space().output_geometry(&out))
            .map(|r| r.to_f64())
            .collect();
        if rects.is_empty() {
            rects.push(Rectangle::new(
                self.output_geometry.logical_origin,
                self.output_geometry.logical_size(),
            ));
        }

        let mut best_pt = target;
        let mut best_dist_sq = f64::INFINITY;
        for rect in rects {
            let max_x = (rect.loc.x + rect.size.w - 1.0).max(rect.loc.x);
            let max_y = (rect.loc.y + rect.size.h - 1.0).max(rect.loc.y);
            if target.x >= rect.loc.x
                && target.x <= max_x
                && target.y >= rect.loc.y
                && target.y <= max_y
            {
                return target;
            }
            let cx = target.x.clamp(rect.loc.x, max_x);
            let cy = target.y.clamp(rect.loc.y, max_y);
            let dx = target.x - cx;
            let dy = target.y - cy;
            let dist_sq = dx * dx + dy * dy;
            if dist_sq < best_dist_sq {
                best_dist_sq = dist_sq;
                best_pt = Point::from((cx, cy));
            }
        }
        best_pt
    }

    /// Clamp the seat pointer inside the union of all mapped output bounds.
    pub fn clamp_pointer_to_outputs(&mut self) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let cur = pointer.current_location();
        let clamped = self.clamp_point_to_outputs(cur);
        if clamped != cur {
            pointer.set_location(clamped);
            self.cursor_dirty = true;
        }
    }

    /// Register or update the Prism policy associated with an output name.
    pub fn register_output_policy(&mut self, output_name: String, policy: OutputRenderPolicy) {
        self.output_policies.insert(output_name, policy);
    }

    /// Remove a disconnected output's stored Prism policy.
    pub fn remove_output_policy(&mut self, output_name: &str) {
        self.output_policies.remove(output_name);
    }

    /// Look up the Prism policy for `output` (falling back to the primary policy).
    pub fn policy_for_output(&self, output: &Output) -> &OutputRenderPolicy {
        self.output_policies
            .get(&output.name())
            .unwrap_or(&self.render_policy)
    }

    /// Outputs associated with `window` for `wl_surface.enter/leave` and scale negotiation.
    /// Non-floating windows stay strictly bound to their owning output so wide tiled columns
    /// cannot inherit an adjacent display's DPI; floating windows use geometric overlap.
    pub fn outputs_for_window(&self, window: &Window) -> Vec<Output> {
        let owner = self.layout.output_name_for_window(window).and_then(|name| {
            self.layout
                .space()
                .outputs()
                .find(|o| o.name() == name)
                .cloned()
        });
        if self.layout.window_layer(window) != Some(WindowLayer::Floating)
            && let Some(owner_out) = owner
        {
            return vec![owner_out];
        }
        let rect = self.layout.window_visual_rect(window).or_else(|| {
            self.layout.window_visual_origin(window).map(|loc| {
                let size = window.geometry().size;
                Rectangle::new(loc, size)
            })
        });
        let Some(rect) = rect else {
            return vec![owner.unwrap_or_else(|| self.output.clone())];
        };
        let win_x1 = rect.loc.x;
        let win_y1 = rect.loc.y;
        let win_x2 = win_x1 + rect.size.w.max(1);
        let win_y2 = win_y1 + rect.size.h.max(1);

        let mut matched: Vec<Output> = self
            .layout
            .space()
            .outputs()
            .filter(|out| {
                let Some(geo) = self.layout.output_geometry(out) else {
                    return false;
                };
                let out_x1 = geo.loc.x;
                let out_y1 = geo.loc.y;
                let out_x2 = out_x1 + geo.size.w.max(1);
                let out_y2 = out_y1 + geo.size.h.max(1);
                win_x1 < out_x2 && win_x2 > out_x1 && win_y1 < out_y2 && win_y2 > out_y1
            })
            .cloned()
            .collect();
        matched.sort_by_key(Output::name);
        if matched.is_empty() {
            vec![owner.unwrap_or_else(|| self.output.clone())]
        } else {
            matched
        }
    }

    /// Find the primary output owning `window` (or containing its visual center).
    pub fn primary_output_for_window(&self, window: &Window) -> Output {
        if let Some(owner_name) = self.layout.output_name_for_window(window)
            && let Some(out) = self
                .layout
                .space()
                .outputs()
                .find(|o| o.name() == owner_name)
        {
            return out.clone();
        }
        let rect = self.layout.window_visual_rect(window).or_else(|| {
            self.layout.window_visual_origin(window).map(|loc| {
                let size = window.geometry().size;
                Rectangle::new(loc, size)
            })
        });
        if let Some(rect) = rect {
            let center = Point::from((
                f64::from(rect.loc.x) + f64::from(rect.size.w.max(1)) * 0.5,
                f64::from(rect.loc.y) + f64::from(rect.size.h.max(1)) * 0.5,
            ));
            if let Some(out) = self.layout.output_for_point(center) {
                return out;
            }
        }
        self.output.clone()
    }

    /// Highest `(preferred_client_scale, preferred_buffer_scale)` among `outputs`,
    /// preserving sharp rendering when a single surface spans mixed-DPI displays.
    pub fn preferred_scale_for_outputs(&self, outputs: &[Output]) -> (f64, i32) {
        if outputs.is_empty() {
            return (
                self.render_policy.preferred_client_scale,
                self.render_policy.preferred_buffer_scale,
            );
        }
        let mut best_client_scale = 0.0_f64;
        let mut best_buffer_scale = 1_i32;
        for out in outputs {
            let policy = self.policy_for_output(out);
            if policy.preferred_client_scale > best_client_scale {
                best_client_scale = policy.preferred_client_scale;
            }
            if policy.preferred_buffer_scale > best_buffer_scale {
                best_buffer_scale = policy.preferred_buffer_scale;
            }
        }
        if best_client_scale <= 0.0 {
            best_client_scale = self.render_policy.preferred_client_scale;
        }
        (best_client_scale, best_buffer_scale)
    }

    /// Replace the initial placeholder output with the real primary DRM output.
    pub fn replace_primary_output_for_drm(
        &mut self,
        output: Output,
        physical_size: Size<i32, Physical>,
        policy: OutputRenderPolicy,
    ) {
        let prev = std::mem::replace(&mut self.output, output);
        for window in self.layout.all_windows() {
            if let Some(surface) = window.wl_surface() {
                prev.leave(&surface);
            }
        }
        self.output_policies.remove(&prev.name());
        self.remove_output_global(&prev.name());
        let req_scale = policy.requested_scale;
        let render_scale = policy.render_scale();
        self.output_policies
            .insert(self.output.name(), policy.clone());
        self.render_policy = policy;
        self.output_geometry =
            OutputGeometry::new(physical_size, (0.0, 0.0).into(), req_scale, render_scale);
        self.layout
            .replace_output_name(&prev, &self.output, (0, 0).into());
        {
            layer_map_for_output(&self.output).arrange();
        }
        let active_out = self.output.clone();
        self.recompute_usable_viewport(&active_out);
        self.notify_all_surfaces_scale_preferences();
        self.pending_redraw = true;
    }

    fn sync_active_output_metadata(&mut self, output: &Output) {
        let Some(geo) = self.layout.output_geometry(output) else {
            return;
        };
        let policy = self.policy_for_output(output).clone();
        let physical_size = policy.physical_size;
        let req_scale = policy.requested_scale;
        let render_scale = policy.render_scale();
        self.output = output.clone();
        self.render_policy = policy;
        self.output_geometry = OutputGeometry::new(
            physical_size,
            (f64::from(geo.loc.x), f64::from(geo.loc.y)).into(),
            req_scale,
            render_scale,
        );
    }

    /// Promote `output` (already mapped at `origin`) as the active primary output
    /// without altering other outputs' workspaces or viewports.
    pub fn set_active_primary_output(
        &mut self,
        output: Output,
        physical_size: Size<i32, Physical>,
        origin: Point<i32, Logical>,
        policy: OutputRenderPolicy,
    ) {
        let req_scale = policy.requested_scale;
        let render_scale = policy.render_scale();
        self.output_policies.insert(output.name(), policy.clone());
        self.output = output.clone();
        self.render_policy = policy;
        self.output_geometry = OutputGeometry::new(
            physical_size,
            (f64::from(origin.x), f64::from(origin.y)).into(),
            req_scale,
            render_scale,
        );
        self.layout.set_active_output(&output.name());
        {
            layer_map_for_output(&self.output).arrange();
        }
        let active_out = self.output.clone();
        self.recompute_usable_viewport(&active_out);
        self.notify_all_surfaces_scale_preferences();
        self.pending_redraw = true;
    }

    /// Switch keyboard/Flow focus to the named output (optionally warping the pointer
    /// onto its focused window or center). Does NOT move windows across displays.
    pub fn focus_output_by_name(&mut self, name: &str, warp_pointer: bool) -> Option<String> {
        let target_output = self
            .layout
            .space()
            .outputs()
            .find(|o| o.name() == name)
            .cloned()?;
        let target_geo = self.layout.output_geometry(&target_output)?;
        self.sync_active_output_metadata(&target_output);
        self.layout.set_active_output(name);

        if !self.has_exclusive_layer_focus() {
            let focused_win = self.layout.active_focused_window_on(name);
            self.sync_keyboard_focus(focused_win.as_ref());
        } else {
            self.sync_layer_keyboard_focus();
        }

        if warp_pointer && let Some(pointer) = self.seat.get_pointer() {
            let warp_pt = self
                .layout
                .active_focused_window_on(name)
                .and_then(|w| self.layout.window_visual_rect(&w))
                .map(|r| {
                    Point::from((
                        (f64::from(r.loc.x) + f64::from(r.size.w.max(1)) * 0.5).clamp(
                            f64::from(target_geo.loc.x),
                            f64::from(target_geo.loc.x + target_geo.size.w - 1),
                        ),
                        (f64::from(r.loc.y) + f64::from(r.size.h.max(1)) * 0.5).clamp(
                            f64::from(target_geo.loc.y),
                            f64::from(target_geo.loc.y + target_geo.size.h - 1),
                        ),
                    ))
                })
                .unwrap_or_else(|| {
                    Point::from((
                        f64::from(target_geo.loc.x) + f64::from(target_geo.size.w) * 0.5,
                        f64::from(target_geo.loc.y) + f64::from(target_geo.size.h) * 0.5,
                    ))
                });
            pointer.set_location(warp_pt);
            self.cursor_dirty = true;
        }
        self.pending_redraw = true;
        Some(target_output.name())
    }

    /// Cycle active output (`Super+O`) across connected displays and warp
    /// the pointer onto the newly selected output's focused window or center.
    pub fn cycle_active_output(&mut self) -> Option<String> {
        let mut outputs: Vec<Output> = self.layout.space().outputs().cloned().collect();
        if outputs.len() < 2 {
            return None;
        }
        outputs.sort_by_key(Output::name);
        let current_idx = outputs
            .iter()
            .position(|o| o.name() == self.output.name())
            .unwrap_or(0);
        let next_name = outputs[(current_idx + 1) % outputs.len()].name();
        self.focus_output_by_name(&next_name, true)
    }

    /// Move the active output's focused window to `target_name` (or the next output
    /// when `None`), switch focus to that output, and update scale/enter preferences.
    pub fn move_focused_window_to_output(&mut self, target_name: Option<&str>) -> Option<String> {
        let resolved_target = match target_name.filter(|s| !s.is_empty()) {
            Some(name) => {
                if name == self.output.name()
                    || !self.layout.space().outputs().any(|o| o.name() == name)
                {
                    return None;
                }
                name.to_string()
            }
            None => {
                let mut outputs: Vec<Output> = self.layout.space().outputs().cloned().collect();
                if outputs.len() < 2 {
                    return None;
                }
                outputs.sort_by_key(Output::name);
                let current_idx = outputs
                    .iter()
                    .position(|o| o.name() == self.output.name())
                    .unwrap_or(0);
                outputs[(current_idx + 1) % outputs.len()].name()
            }
        };

        let moved = self
            .layout
            .move_focused_window_to_output(&resolved_target)?;
        let _ = self.focus_output_by_name(&resolved_target, true);
        self.notify_all_surfaces_scale_preferences();
        self.sync_keyboard_focus(Some(&moved));
        self.pending_redraw = true;
        Some(resolved_target)
    }

    /// Transfer a dragged floating window into `target_out` while preserving pointer grab
    /// and updating output ownership + Prism scale negotiation.
    pub fn transfer_floating_window_to_output(
        &mut self,
        window: &Window,
        target_out: &Output,
        new_loc: Point<i32, Logical>,
    ) {
        if self
            .layout
            .transfer_floating_window_to_output(window, &target_out.name(), new_loc)
        {
            self.sync_active_output_metadata(target_out);
            self.notify_all_surfaces_scale_preferences();
            self.pending_redraw = true;
        }
    }

    /// Cleanly disconnect `removed`, rescue all its windows across every workspace onto
    /// `fallback` (or any surviving output), and restore focus/scale state.
    pub fn handle_output_disconnected(&mut self, removed: &Output, fallback: Option<&Output>) {
        for window in self.layout.all_windows() {
            if let Some(surface) = window.wl_surface() {
                removed.leave(&surface);
            }
        }
        self.remove_output_policy(&removed.name());
        self.remove_output_global(&removed.name());
        let rescued = self.layout.unmap_output_and_rescue(removed, fallback);
        let active_name = self.layout.active_output_name().to_string();
        let surviving = self
            .layout
            .space()
            .outputs()
            .find(|o| o.name() == active_name)
            .cloned();
        if let Some(surviving) = surviving {
            self.sync_active_output_metadata(&surviving);
        }
        if !rescued.is_empty() {
            self.notify_all_surfaces_scale_preferences();
            if !self.has_exclusive_layer_focus() {
                let next_focus = self.layout.active_focused_window();
                self.sync_keyboard_focus(next_focus.as_ref());
            }
        }
        self.pending_redraw = true;
    }

    /// Update the active output size and recompute Prism policy when the host
    /// nested window resizes or changes scale.
    pub fn update_output_size(
        &mut self,
        physical_size: Size<i32, Physical>,
        host_scale_factor: f64,
    ) {
        if physical_size.w <= 0 || physical_size.h <= 0 {
            return;
        }
        let requested_scale = self
            .prism_config
            .requested_scale
            .unwrap_or(host_scale_factor);
        let new_policy = OutputRenderPolicy::resolve(
            physical_size,
            requested_scale,
            self.render_policy.requested_mode,
            self.prism_config.explicit_render_scale,
            self.prism_config.budget,
        );
        self.apply_output_policy(physical_size, new_policy);

        info!(
            physical_w = physical_size.w,
            physical_h = physical_size.h,
            host_scale_factor,
            requested_scale = self.render_policy.requested_scale,
            strategy = ?self.render_policy.effective_strategy,
            logical_w = self.output_geometry.logical_size_i32().w,
            logical_h = self.output_geometry.logical_size_i32().h,
            target_w = self.render_policy.render_target_size.w,
            target_h = self.render_policy.render_target_size.h,
            "Updated nested output geometry and Prism policy"
        );
    }

    /// Toggle between `IntegerSupersampling` and `NativeFractional` on fractional
    /// outputs for live A/B comparison (`Ctrl+Shift+P`).
    pub fn toggle_prism_ab(&mut self) {
        let physical_size = self.output_geometry.physical_size;
        let Some(next_policy) = self
            .render_policy
            .toggle_fractional_ab(physical_size, self.prism_config.budget)
        else {
            info!(
                requested_scale = self.render_policy.requested_scale,
                strategy = ?self.render_policy.effective_strategy,
                "Ctrl+Shift+P ignored: integer scale keeps NativeInteger per ADR-011"
            );
            return;
        };

        self.apply_output_policy(physical_size, next_policy);
        self.output_policies
            .insert(self.output.name(), self.render_policy.clone());
        self.notify_all_surfaces_scale_preferences();

        info!(
            requested_scale = self.render_policy.requested_scale,
            strategy = ?self.render_policy.effective_strategy,
            preferred_client_scale = self.render_policy.preferred_client_scale,
            preferred_buffer_scale = self.render_policy.preferred_buffer_scale,
            target_w = self.render_policy.render_target_size.w,
            target_h = self.render_policy.render_target_size.h,
            estimated_mb = self.render_policy.estimated_target_bytes / (1024 * 1024),
            fallback_reason = ?self.render_policy.fallback_reason,
            "Toggled Prism A/B rendering strategy"
        );
    }

    fn apply_output_policy(
        &mut self,
        physical_size: Size<i32, Physical>,
        new_policy: OutputRenderPolicy,
    ) {
        let render_scale = new_policy.render_scale();
        self.output_geometry = OutputGeometry::new(
            physical_size,
            self.output_geometry.logical_origin,
            new_policy.requested_scale,
            render_scale,
        );
        self.render_policy = new_policy;
        self.output_policies
            .insert(self.output.name(), self.render_policy.clone());

        let refresh = self.output.current_mode().map_or(60_000, |m| m.refresh);
        set_client_output_mode_and_scale(&self.output, &self.render_policy, refresh, None, None);
        {
            layer_map_for_output(&self.output).arrange();
        }
        let active_out = self.output.clone();
        self.recompute_usable_viewport(&active_out);
        self.layout.sync_active_workspace_now();
        self.layout.reconfigure_lock_surface_for_output(&active_out);
        self.pending_redraw = true;
    }

    /// Update an output's Wayland mode, policy, layout viewport, and lock surface after a DRM mode change.
    pub fn apply_output_mode_change(
        &mut self,
        output: &Output,
        wayland_mode: Mode,
        new_policy: OutputRenderPolicy,
    ) {
        set_client_output_mode_and_scale(output, &new_policy, wayland_mode.refresh, None, None);

        self.output_policies
            .insert(output.name(), new_policy.clone());
        if *output == self.output {
            self.render_policy = new_policy.clone();
            self.output_geometry = OutputGeometry::new(
                wayland_mode.size,
                self.output_geometry.logical_origin,
                new_policy.requested_scale,
                new_policy.render_scale(),
            );
        }

        {
            layer_map_for_output(output).arrange();
        }
        self.recompute_usable_viewport(output);
        self.layout.sync_active_workspace_now();
        self.layout.reconfigure_lock_surface_for_output(output);
        self.notify_all_surfaces_scale_preferences();
        self.pending_redraw = true;
        self.cursor_dirty = true;
    }

    /// Recompute usable (non-exclusive) vs full output Flow viewports for `output` independently.
    pub fn recompute_usable_viewport(&mut self, output: &Output) {
        let Some(output_geo) = self.layout.output_geometry(output) else {
            return;
        };
        let non_excl = {
            let map = layer_map_for_output(output);
            map.non_exclusive_zone()
        };
        let usable = if non_excl.size.w > 0 && non_excl.size.h > 0 {
            Rectangle::new(output_geo.loc + non_excl.loc, non_excl.size)
        } else {
            output_geo
        };
        if self
            .layout
            .set_viewport_for_output_with_fullscreen(&output.name(), usable, output_geo)
        {
            self.pending_redraw = true;
        }
    }

    /// Whether any `Overlay` or `Top` layer surface on any mapped output demands exclusive keyboard focus.
    pub fn has_exclusive_layer_focus(&self) -> bool {
        let mut outs: Vec<Output> = self.layout.space().outputs().cloned().collect();
        if !outs.iter().any(|o| o.name() == self.output.name()) {
            outs.insert(0, self.output.clone());
        }
        outs.into_iter().any(|out| {
            let map = layer_map_for_output(&out);
            [WlrLayer::Overlay, WlrLayer::Top].into_iter().any(|band| {
                map.layers_on(band).any(|layer| {
                    layer.wl_surface().alive()
                        && layer.cached_state().keyboard_interactivity
                            == KeyboardInteractivity::Exclusive
                })
            })
        })
    }

    /// Whether compositor-enforced `ext-session-lock-v1` is currently active.
    pub fn is_session_locked(&self) -> bool {
        self.layout.is_session_locked()
    }

    /// Drop any active pointer/keyboard grabs and seat focus when entering lock state.
    pub fn clear_seat_focus_for_lock(&mut self) {
        let serial = SERIAL_COUNTER.next_serial();
        let time = self.elapsed_millis();
        if let Some(pointer) = self.seat.get_pointer() {
            pointer.unset_grab(self, serial, time);
            let loc = pointer.current_location();
            pointer.motion(
                self,
                None,
                &MotionEvent {
                    location: loc,
                    serial,
                    time,
                },
            );
            pointer.frame(self);
        }
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.unset_grab(self);
            keyboard.set_focus(self, None, serial);
        }
        self.layout.clear_ime_popups();
        self.seat.text_input().leave();
        self.seat.text_input().set_focus(None);
    }

    /// Focus the active `ext_session_lock_surface_v1` (or clear keyboard focus if none is alive).
    pub fn sync_lock_keyboard_focus(&mut self) {
        if !self.is_session_locked() {
            return;
        }
        let target = self
            .layout
            .primary_lock_surface(&self.output)
            .map(SurfaceFocus);
        if let Some(keyboard) = self.seat.get_keyboard() {
            let already_focused = match (&target, keyboard.current_focus()) {
                (Some(t), Some(cur)) => cur.0 == t.0,
                (None, None) => true,
                _ => false,
            };
            if !already_focused {
                let serial = SERIAL_COUNTER.next_serial();
                keyboard.set_focus(self, target, serial);
            }
        }
    }

    /// Restore keyboard focus to interactive layers or active Flow window after unlock.
    pub fn restore_focus_after_unlock(&mut self) {
        self.sync_layer_keyboard_focus();
        let has_focus = self
            .seat
            .get_keyboard()
            .and_then(|kb| kb.current_focus())
            .is_some();
        if !has_focus {
            let fallback = self.layout.active_focused_window();
            self.sync_keyboard_focus(fallback.as_ref());
        }
    }

    /// Reap dead `ext_session_lock_v1` / `LockSurface` handles while preserving
    /// fail-closed locked state until a replacement client unlocks cleanly.
    pub fn prune_dead_lock_surfaces(&mut self) -> bool {
        let mut changed = self.layout.prune_dead_lock_surfaces();
        if let Some(ref lock) = self.active_lock
            && !lock.is_alive()
        {
            warn!(
                "Lock client disconnected while locked; keeping session fail-closed (black screen)"
            );
            self.active_lock = None;
            changed = true;
        }
        if changed {
            if self.is_session_locked() {
                self.sync_lock_keyboard_focus();
            }
            self.pending_redraw = true;
            self.cursor_dirty = true;
        }
        changed
    }

    /// Synchronize seat keyboard focus with `KeyboardInteractivity::Exclusive` layers
    /// or restore focus back to Flow when interactive layers close/deactivate.
    pub fn sync_layer_keyboard_focus(&mut self) {
        if self.is_session_locked() {
            self.sync_lock_keyboard_focus();
            return;
        }
        let exclusive_surface = {
            let mut outs: Vec<Output> = self.layout.space().outputs().cloned().collect();
            outs.sort_by_key(|o| if o.name() == self.output.name() { 0 } else { 1 });
            if outs.is_empty() {
                outs.push(self.output.clone());
            }
            outs.into_iter().find_map(|out| {
                let map = layer_map_for_output(&out);
                [WlrLayer::Overlay, WlrLayer::Top]
                    .into_iter()
                    .find_map(|band| {
                        map.layers_on(band)
                            .rev()
                            .find(|layer| {
                                layer.wl_surface().alive()
                                    && layer.cached_state().keyboard_interactivity
                                        == KeyboardInteractivity::Exclusive
                            })
                            .map(|layer| layer.wl_surface().clone())
                    })
            })
        };

        if let Some(layer_surf) = exclusive_surface {
            if let Some(keyboard) = self.seat.get_keyboard() {
                let already_focused = keyboard.current_focus().is_some_and(|f| f.0 == layer_surf);
                if !already_focused {
                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    keyboard.set_focus(self, Some(SurfaceFocus(layer_surf)), serial);
                }
            }
            return;
        }

        let current_focus = self.seat.get_keyboard().and_then(|kb| kb.current_focus());
        let should_restore = match current_focus {
            None => self.layout.active_focused_window().is_some(),
            Some(focus) => {
                if !focus.0.alive() {
                    true
                } else if self.layout.window_for_surface(&focus.0).is_some() {
                    false
                } else {
                    let outs: Vec<Output> = self.layout.space().outputs().cloned().collect();
                    let mut active_layer_accepts = false;
                    for out in outs {
                        let map = layer_map_for_output(&out);
                        if let Some(layer) = map.layer_for_surface(&focus.0, WindowSurfaceType::ALL)
                        {
                            active_layer_accepts = layer.can_receive_keyboard_focus();
                            break;
                        }
                    }
                    !active_layer_accepts
                }
            }
        };

        if should_restore {
            let fallback = self.layout.active_focused_window();
            self.sync_keyboard_focus(fallback.as_ref());
        }
    }

    /// Send `wp_fractional_scale_v1::preferred_scale` and
    /// `wl_surface::preferred_buffer_scale` to `surface`.
    pub fn send_surface_scale_preferences(&self, surface: &WlSurface) {
        self.send_surface_scale_preferences_for_output(surface, &self.output);
    }

    /// Send output-specific `wp_fractional_scale_v1::preferred_scale` and
    /// `wl_surface::preferred_buffer_scale` to `surface`.
    pub fn send_surface_scale_preferences_for_output(&self, surface: &WlSurface, output: &Output) {
        let policy = self.policy_for_output(output);
        let client_scale = policy.preferred_client_scale;
        let buffer_scale = policy.preferred_buffer_scale;
        with_states(surface, |states| {
            with_fractional_scale(states, |fs| {
                fs.set_preferred_scale(client_scale);
            });
            send_surface_state(surface, states, buffer_scale, Transform::Normal);
        });
    }

    /// Notify all mapped toplevel windows, layer-shell surfaces, and active popups
    /// of updated Prism scale preferences and pending configure geometry.
    pub fn notify_all_surfaces_scale_preferences(&self) {
        let mapped_outputs: Vec<Output> = self.layout.space().outputs().cloned().collect();
        for window in self.layout.all_windows() {
            if let Some(surface) = window.wl_surface() {
                let overlapped = self.outputs_for_window(window);
                for out in &mapped_outputs {
                    if overlapped.iter().any(|m| m.name() == out.name()) {
                        out.enter(&surface);
                    } else {
                        out.leave(&surface);
                    }
                }
                for out in &overlapped {
                    out.enter(&surface);
                }
                let (client_scale, buffer_scale) = self.preferred_scale_for_outputs(&overlapped);
                with_states(&surface, |states| {
                    with_fractional_scale(states, |fs| {
                        fs.set_preferred_scale(client_scale);
                    });
                    send_surface_state(&surface, states, buffer_scale, Transform::Normal);
                });
            }
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_pending_configure();
            }
        }
        let mut notified_outputs = Vec::new();
        for output in self.layout.space().outputs() {
            notified_outputs.push(output.name());
            let layers: Vec<_> = {
                let map = layer_map_for_output(output);
                map.layers().cloned().collect()
            };
            for layer in layers {
                let surface = layer.wl_surface();
                output.enter(surface);
                self.send_surface_scale_preferences_for_output(surface, output);
                layer.layer_surface().send_pending_configure();
            }
        }
        if !notified_outputs
            .iter()
            .any(|name| name == &self.output.name())
        {
            let layers: Vec<_> = {
                let map = layer_map_for_output(&self.output);
                map.layers().cloned().collect()
            };
            for layer in layers {
                let surface = layer.wl_surface();
                self.output.enter(surface);
                self.send_surface_scale_preferences_for_output(surface, &self.output);
                layer.layer_surface().send_pending_configure();
            }
        }
        for popup in self.xdg_shell_state.popup_surfaces() {
            self.send_surface_scale_preferences(popup.wl_surface());
        }
        for ime_popup in self.layout.ime_popups() {
            if ime_popup.alive() {
                self.send_surface_scale_preferences(ime_popup.wl_surface());
            }
        }
        if let CursorImageStatus::Surface(ref cursor_surface) = self.cursor_status {
            let target_out = self.output_at_pointer();
            target_out.enter(cursor_surface);
            self.send_surface_scale_preferences_for_output(cursor_surface, &target_out);
        }
    }

    /// Return the output currently containing the pointer, or the primary output as fallback.
    pub fn output_at_pointer(&self) -> Output {
        if let Some(pointer) = self.seat.get_pointer() {
            let pos = pointer.current_location();
            if let Some(found) = self.layout.space().outputs().find(|out| {
                self.layout
                    .output_geometry(out)
                    .is_some_and(|geo| geo.to_f64().contains(pos))
            }) {
                return found.clone();
            }
        }
        self.output.clone()
    }

    /// Monotonic elapsed milliseconds for Wayland input/frame timestamps.
    pub fn elapsed_millis(&self) -> u32 {
        self.start_time.elapsed().as_millis() as u32
    }

    /// Monotonic duration since compositor start.
    pub fn elapsed(&self) -> Duration {
        self.start_time.elapsed()
    }

    /// Send frame callbacks to mapped Flow windows and `zwlr_layer_shell_v1` surfaces on `output`,
    /// or exclusively to the active `ext_session_lock_surface_v1` while session lock is active.
    pub fn send_frame_callbacks(&self, output: &Output) {
        let elapsed = self.elapsed();
        if self.is_session_locked() {
            if let Some(lock_surf) = self.layout.lock_surface_for_output(output) {
                send_frames_surface_tree(
                    lock_surf.wl_surface(),
                    output,
                    elapsed,
                    Some(Duration::ZERO),
                    |_, _| Some(output.clone()),
                );
            }
            return;
        }
        for window in self.layout.windows_on_output(&output.name()) {
            window.send_frame(output, elapsed, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
        if let Some(output_geo) = self.layout.output_geometry(output) {
            for window in self.layout.windows() {
                if self.layout.window_layer(window) == Some(WindowLayer::Floating)
                    && self.layout.output_name_for_window(window) != Some(output.name().as_str())
                    && self
                        .layout
                        .window_visual_rect(window)
                        .is_some_and(|r| output_geo.overlaps(r))
                {
                    window.send_frame(output, elapsed, Some(Duration::ZERO), |_, _| {
                        Some(output.clone())
                    });
                }
            }
        }
        let layers: Vec<smithay::desktop::LayerSurface> = {
            let mut map = layer_map_for_output(output);
            map.cleanup();
            map.layers().cloned().collect()
        };
        for layer in layers {
            layer.send_frame(output, elapsed, Some(Duration::ZERO), |_, _| {
                Some(output.clone())
            });
        }
        if *output == self.output {
            for ime_popup in self.layout.ime_popups() {
                if ime_popup.alive() {
                    send_frames_surface_tree(
                        ime_popup.wl_surface(),
                        output,
                        elapsed,
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    );
                }
            }
            if let Some(ref dnd_surface) = self.dnd_icon
                && dnd_surface.alive()
            {
                send_frames_surface_tree(
                    dnd_surface,
                    output,
                    elapsed,
                    Some(Duration::ZERO),
                    |_, _| Some(output.clone()),
                );
            }
        }
    }

    /// Synchronize seat keyboard focus to `window` (without modifying Flow state).
    pub fn sync_keyboard_focus(&mut self, window: Option<&Window>) {
        if self.is_session_locked() {
            self.sync_lock_keyboard_focus();
            return;
        }
        if let Some(keyboard) = self.seat.get_keyboard() {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            let focus_surface = window
                .and_then(WaylandFocus::wl_surface)
                .map(|s| SurfaceFocus(s.into_owned()));
            keyboard.set_focus(self, focus_surface, serial);
        }
        self.pending_redraw = true;
    }

    /// Focus the given window in Flow and on the primary seat keyboard,
    /// switching `self.output` if `window` resides on another display.
    pub fn focus_window(&mut self, window: &Window) {
        if self.is_session_locked() {
            self.sync_lock_keyboard_focus();
            return;
        }
        self.layout.focus_window(window);
        let active_name = self.layout.active_output_name().to_string();
        if active_name != self.output.name() {
            let out = self
                .layout
                .space()
                .outputs()
                .find(|o| o.name() == active_name)
                .cloned();
            if let Some(out) = out {
                self.sync_active_output_metadata(&out);
            }
        }
        self.sync_keyboard_focus(Some(window));
    }

    /// Return the currently keyboard-focused mapped window, if any.
    pub fn focused_window(&self) -> Option<Window> {
        let keyboard = self.seat.get_keyboard()?;
        let focus = keyboard.current_focus()?;
        self.layout.window_for_surface(&focus.0)
    }

    /// Remove a destroyed toplevel by `ObjectId` and restore focus to Flow's neighbor.
    pub fn remove_window_by_id(&mut self, id: &ObjectId) {
        self.resize_anchors.remove(id);
        let next_focus = self.layout.remove_window(id);
        self.sync_keyboard_focus(next_focus.as_ref());
        self.pending_redraw = true;
    }

    /// Move focus in Flow (`Left`/`Right`/`Up`/`Down`) and update keyboard focus.
    pub fn flow_focus_direction(&mut self, dir: FocusDirection) {
        if let Some(next_window) = self.layout.focus_direction(dir) {
            self.sync_keyboard_focus(Some(&next_window));
            debug!(
                ?dir,
                scroll_offset_x = self.layout.active_scroll_offset(),
                "Flow focus moved"
            );
        }
    }

    /// Move the focused tiled column left (`-1`) or right (`+1`).
    pub fn flow_move_column(&mut self, delta: i32) {
        if self.layout.move_column(delta) {
            self.pending_redraw = true;
            debug!(
                delta,
                scroll_offset_x = self.layout.active_scroll_offset(),
                "Moved Flow column"
            );
        }
    }

    /// Cycle the focused column's width fraction (`1/3 -> 1/2 -> 2/3 -> 1.0`).
    pub fn flow_cycle_column_width(&mut self) {
        if let Some(preset) = self.layout.cycle_column_width() {
            self.pending_redraw = true;
            debug!(?preset, "Cycled Flow column width preset");
        }
    }

    /// Consume the focused column into the left neighbor or expel to a new column.
    pub fn flow_toggle_stack_with_left(&mut self) {
        if self.layout.toggle_stack_with_left() {
            self.pending_redraw = true;
            debug!("Toggled Flow vertical column stacking");
        }
    }

    /// Set or clear a compositor-side cursor icon override (e.g. edge resize or move grab).
    pub fn set_compositor_cursor_override(&mut self, icon: Option<CursorIcon>) {
        if self.compositor_cursor_override != icon {
            self.compositor_cursor_override = icon;
            self.cursor_dirty = true;
        }
    }

    /// Start an interactive move grab for `window` ONLY if it is currently floating.
    pub fn start_floating_move_grab(
        &mut self,
        window: Window,
        start_data: PointerGrabStartData<Self>,
        serial: smithay::utils::Serial,
    ) -> bool {
        if self.layout.window_layer(&window) != Some(WindowLayer::Floating) {
            return false;
        }
        let Some(pointer) = self.seat.get_pointer() else {
            return false;
        };
        let initial_window_location = self
            .layout
            .window_visual_origin(&window)
            .unwrap_or_else(|| (0, 0).into());
        self.focus_window(&window);
        self.set_compositor_cursor_override(Some(CursorIcon::Grabbing));
        let grab = crate::grabs::MoveSurfaceGrab {
            start_data,
            window,
            initial_window_location,
        };
        pointer.set_grab(self, grab, serial, PointerFocusMode::Clear);
        true
    }

    /// Start an interactive linear resize grab without converting tiled windows to floating.
    /// Floating windows resize on any edge/corner; tiled windows resize horizontally only.
    pub fn start_window_resize_grab(
        &mut self,
        window: Window,
        edges: xdg_toplevel::ResizeEdge,
        start_data: PointerGrabStartData<Self>,
        serial: smithay::utils::Serial,
    ) -> bool {
        let Some(layer) = self.layout.window_layer(&window) else {
            return false;
        };
        let Some(pointer) = self.seat.get_pointer() else {
            return false;
        };

        use xdg_toplevel::ResizeEdge;
        let (mode, normalized_edges) = match layer {
            WindowLayer::Floating => {
                if edges == ResizeEdge::None {
                    return false;
                }
                (crate::grabs::ResizeMode::Floating, edges)
            }
            WindowLayer::Tiled => match edges {
                ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft => {
                    (crate::grabs::ResizeMode::TiledHorizontal, ResizeEdge::Left)
                }
                ResizeEdge::Right | ResizeEdge::TopRight | ResizeEdge::BottomRight => {
                    (crate::grabs::ResizeMode::TiledHorizontal, ResizeEdge::Right)
                }
                _ => return false,
            },
            WindowLayer::Maximized | WindowLayer::Fullscreen => return false,
        };

        let initial_window_location = self
            .layout
            .window_visual_origin(&window)
            .unwrap_or_else(|| (0, 0).into());
        let initial_window_size = self
            .layout
            .window_visual_rect(&window)
            .map(|r| r.size)
            .filter(|s| s.w > 0 && s.h > 0)
            .unwrap_or_else(|| {
                let sz = window.geometry().size;
                if sz.w > 0 && sz.h > 0 {
                    sz
                } else {
                    (640, 480).into()
                }
            });

        if let Some(toplevel) = window.toplevel() {
            toplevel.with_pending_state(|state| {
                state.states.set(xdg_toplevel::State::Resizing);
            });
            toplevel.send_pending_configure();
        }

        self.focus_window(&window);
        self.set_compositor_cursor_override(Some(cursor_icon_for_resize_edge(normalized_edges)));
        let grab = crate::grabs::ResizeSurfaceGrab::start(
            start_data,
            window,
            mode,
            normalized_edges,
            initial_window_location,
            initial_window_size,
        );
        pointer.set_grab(self, grab, serial, PointerFocusMode::Clear);
        true
    }

    /// Toggle floating vs tiled mode for the currently focused window.
    pub fn flow_toggle_floating_focused(&mut self) {
        let Some(window) = self.focused_window() else {
            return;
        };
        if let Some(floating) = self.layout.toggle_floating(&window) {
            self.pending_redraw = true;
            debug!(floating, "Toggled Flow floating state on focused window");
        }
    }

    /// Switch active Flow workspace (`0..workspace_count`) on the active output and update focus.
    pub fn flow_switch_workspace(&mut self, index: usize) {
        self.flow_switch_workspace_on_output(None, index);
    }

    /// Switch active Flow workspace (`0..workspace_count`) on `output_name` (or the
    /// active output when `None`). When switching on another display, promotes that display
    /// to active under Click-to-Focus and syncs keyboard focus.
    pub fn flow_switch_workspace_on_output(&mut self, output_name: Option<&str>, index: usize) {
        let target_name = match output_name.filter(|s| !s.is_empty()) {
            Some(name) => {
                if !self.layout.space().outputs().any(|o| o.name() == name) {
                    return;
                }
                if name != self.output.name() {
                    let _ = self.focus_output_by_name(name, false);
                }
                name.to_string()
            }
            None => self.output.name(),
        };
        if let Some(focused) = self.layout.switch_workspace_on_output(&target_name, index) {
            self.sync_keyboard_focus(focused.as_ref());
            info!(
                output = %target_name,
                workspace = index + 1,
                active_windows = self.layout.active_window_count(),
                "Switched Flow workspace"
            );
        }
    }

    /// Move the active workspace's focused window to `target` (`0..workspace_count`)
    /// and switch the active workspace + focus to follow it.
    pub fn flow_move_focused_to_workspace(&mut self, target: usize) {
        if target >= self.layout.workspace_count() {
            return;
        }
        if let Some(moved) = self.layout.move_focused_to_workspace(target) {
            self.sync_keyboard_focus(Some(&moved));
            self.pending_redraw = true;
            info!(
                workspace = target + 1,
                "Moved focused window to Flow workspace"
            );
        }
    }

    /// Move the focused window to workspace `current + delta` (wrapping around).
    pub fn flow_move_focused_to_workspace_delta(&mut self, delta: isize) {
        let count = self.layout.workspace_count() as isize;
        let current = self.layout.active_workspace_index() as isize;
        let target = (current + delta).rem_euclid(count) as usize;
        self.flow_move_focused_to_workspace(target);
    }

    /// Set or clear maximized state for `window`, saving/restoring prior Flow geometry.
    pub fn set_window_maximized(&mut self, window: &Window, maximize: bool) {
        self.layout.set_window_maximized(window, maximize);
        self.pending_redraw = true;
    }

    /// Toggle maximized state on `window`.
    pub fn toggle_maximize_window(&mut self, window: &Window) {
        self.layout.toggle_maximize_window(window);
        self.pending_redraw = true;
    }

    /// Set or clear fullscreen state for `window`.
    pub fn set_window_fullscreen(&mut self, window: &Window, fullscreen: bool) {
        self.layout.set_window_fullscreen(window, fullscreen);
        self.pending_redraw = true;
    }

    /// Toggle fullscreen state on `window`.
    pub fn toggle_fullscreen_window(&mut self, window: &Window) {
        self.layout.toggle_fullscreen_window(window);
        self.pending_redraw = true;
    }

    /// Center the focused Flow column horizontally inside the active viewport.
    pub fn flow_center_focused_column(&mut self) {
        if self.layout.center_focused_column() {
            self.pending_redraw = true;
            debug!(
                scroll_offset_x = self.layout.active_scroll_offset(),
                "Centered focused Flow column"
            );
        }
    }

    /// Pan the active workspace camera horizontally by `delta_x` logical pixels.
    pub fn flow_scroll_by(&mut self, delta_x: i32) {
        let offset = self.layout.scroll_by(delta_x);
        self.pending_redraw = true;
        debug!(delta_x, offset, "Scrolled Flow camera");
    }

    /// Send `xdg_toplevel::close` to the currently focused window, if any.
    pub fn close_focused_window(&mut self) {
        if let Some(window) = self.focused_window()
            && let Some(toplevel) = window.toplevel()
        {
            info!("Sending xdg_toplevel::close to focused window");
            toplevel.send_close();
        }
    }

    /// Synchronize cached XKB layout names and active layout index from the seat keyboard.
    pub fn refresh_keyboard_layout_cache(&mut self) {
        let Some(kb) = self.seat.get_keyboard() else {
            return;
        };
        let (layouts, active) = kb.with_xkb_state(self, |ctx| {
            let xkb = ctx.xkb().lock().unwrap();
            let layouts: Vec<String> = xkb
                .layouts()
                .map(|l| xkb.layout_name(l).to_string())
                .collect();
            let active = xkb.active_layout().0 as usize;
            (layouts, active)
        });
        if layouts.is_empty() {
            self.kb_layouts = vec!["English (US)".to_string()];
            self.kb_active_layout = 0;
        } else {
            self.kb_active_layout = active.min(layouts.len() - 1);
            self.kb_layouts = layouts;
        }
    }

    /// Switch the seat's active XKB keyboard layout to `index`.
    pub fn switch_keyboard_layout(&mut self, index: usize) -> Result<(), &'static str> {
        self.refresh_keyboard_layout_cache();
        if index >= self.kb_layouts.len() {
            return Err("invalid_layout");
        }
        let Some(kb) = self.seat.get_keyboard() else {
            return Err("no_keyboard");
        };
        kb.with_xkb_state(self, |mut ctx| {
            ctx.set_layout(smithay::input::keyboard::Layout(index as u32));
        });
        self.refresh_keyboard_layout_cache();
        Ok(())
    }

    /// Snapshot `(caps_lock, num_lock)` LED state from the seat keyboard.
    pub fn keyboard_led_snapshot(&self) -> (bool, bool) {
        self.seat
            .get_keyboard()
            .map(|kb| {
                let leds = kb.led_state();
                (leds.caps.unwrap_or(false), leds.num.unwrap_or(false))
            })
            .unwrap_or((false, false))
    }

    /// Current logical pointer coordinates `(x, y)` from the seat pointer.
    pub fn pointer_logical_position(&self) -> (f64, f64) {
        self.seat
            .get_pointer()
            .map(|p| {
                let loc = p.current_location();
                (loc.x, loc.y)
            })
            .unwrap_or((0.0, 0.0))
    }

    /// Dynamically update the scale / Prism strategy for a target output (or the
    /// active primary output when `output_name` is `None`).
    pub fn set_output_policy(
        &mut self,
        output_name: Option<&str>,
        scale: Option<f64>,
        prism_mode: Option<PrismMode>,
        explicit_render_scale: Option<Option<i32>>,
    ) -> Result<OutputRenderPolicy, &'static str> {
        let target_output = match output_name.filter(|name| !name.is_empty()) {
            Some(name) => self
                .layout
                .space()
                .outputs()
                .find(|o| o.name() == name)
                .cloned()
                .ok_or("unknown_output")?,
            None => self.output.clone(),
        };

        let existing = self.policy_for_output(&target_output).clone();
        let next_scale = scale.unwrap_or(existing.requested_scale);
        if !next_scale.is_finite() || !(0.5..=4.0).contains(&next_scale) {
            return Err("invalid_scale");
        }
        let next_mode = prism_mode.unwrap_or(existing.requested_mode);
        let next_explicit = match explicit_render_scale {
            Some(Some(r)) if !(1..=8).contains(&r) => return Err("invalid_render_scale"),
            Some(opt) => opt,
            None => {
                if target_output == self.output {
                    self.prism_config.explicit_render_scale
                } else {
                    None
                }
            }
        };

        let physical_size = existing.physical_size;

        let policy = OutputRenderPolicy::resolve(
            physical_size,
            next_scale,
            next_mode,
            next_explicit,
            self.prism_config.budget,
        );
        self.output_policies
            .insert(target_output.name(), policy.clone());

        if target_output == self.output {
            self.prism_config.requested_scale = Some(policy.requested_scale);
            self.prism_config.requested_mode = policy.requested_mode;
            self.prism_config.explicit_render_scale = next_explicit;
            self.apply_output_policy(physical_size, policy.clone());
        } else {
            let refresh = target_output.current_mode().map_or(60_000, |m| m.refresh);
            set_client_output_mode_and_scale(&target_output, &policy, refresh, None, None);
            layer_map_for_output(&target_output).arrange();
            self.recompute_usable_viewport(&target_output);
        }

        self.notify_all_surfaces_scale_preferences();
        self.pending_redraw = true;
        Ok(policy)
    }

    /// Atomically validate, store, and apply/queue a multi-output configuration batch
    /// (`enabled`, position `x/y`, mode `width/height/refresh_mhz`, `scale`, `prism_mode`, `transform`).
    pub fn configure_outputs(
        &mut self,
        requests: Vec<OutputConfigRequest>,
    ) -> Result<(), &'static str> {
        if requests.is_empty() {
            return Err("empty_outputs");
        }

        let mapped_names: Vec<String> = self.layout.space().outputs().map(Output::name).collect();

        let is_known_output = |name: &str| {
            self.connector_infos.contains_key(name)
                || self.headless_disabled_outputs.contains_key(name)
                || mapped_names.iter().any(|n| n == name)
                || self.output.name() == name
        };

        for req in &requests {
            if req.name.is_empty() || !is_known_output(&req.name) {
                return Err("unknown_output");
            }
            if let Some(scale) = req.scale
                && (!scale.is_finite() || !(0.5..=4.0).contains(&scale))
            {
                return Err("invalid_scale");
            }
            if let Some(Some(r)) = req.render_scale
                && !(1..=8).contains(&r)
            {
                return Err("invalid_render_scale");
            }
            if let Some(w) = req.width
                && w <= 0
            {
                return Err("invalid_mode");
            }
            if let Some(h) = req.height
                && h <= 0
            {
                return Err("invalid_mode");
            }
            if let Some(hz) = req.refresh_mhz
                && hz <= 0
            {
                return Err("invalid_mode");
            }
        }

        // Verify at least one connected/known output remains enabled after applying the batch.
        let mut all_known: Vec<String> = self.connector_infos.keys().cloned().collect();
        for name in &mapped_names {
            if !all_known.contains(name) {
                all_known.push(name.clone());
            }
        }
        for name in self.headless_disabled_outputs.keys() {
            if !all_known.contains(name) {
                all_known.push(name.clone());
            }
        }
        if !all_known.is_empty() {
            let mut enabled_count = 0usize;
            for name in &all_known {
                let req_enabled = requests
                    .iter()
                    .rev()
                    .find(|r| &r.name == name)
                    .and_then(|r| r.enabled);
                let currently_enabled = self
                    .connector_infos
                    .get(name)
                    .map(|c| c.enabled)
                    .unwrap_or_else(|| mapped_names.iter().any(|m| m == name));
                if req_enabled.unwrap_or(currently_enabled) {
                    enabled_count += 1;
                }
            }
            if enabled_count == 0 {
                return Err("cannot_disable_last_output");
            }
        }

        // Merge into desired_output_configs so hotplug/rescan honors saved values.
        for req in &requests {
            let entry = self
                .desired_output_configs
                .entry(req.name.clone())
                .or_insert_with(|| OutputConfigRequest {
                    name: req.name.clone(),
                    enabled: None,
                    x: None,
                    y: None,
                    width: None,
                    height: None,
                    refresh_mhz: None,
                    scale: None,
                    prism_mode: None,
                    render_scale: None,
                    transform: None,
                });
            if req.enabled.is_some() {
                entry.enabled = req.enabled;
            }
            if req.x.is_some() {
                entry.x = req.x;
            }
            if req.y.is_some() {
                entry.y = req.y;
            }
            if req.width.is_some() {
                entry.width = req.width;
            }
            if req.height.is_some() {
                entry.height = req.height;
            }
            if req.refresh_mhz.is_some() {
                entry.refresh_mhz = req.refresh_mhz;
            }
            if req.scale.is_some() {
                entry.scale = req.scale;
            }
            if req.prism_mode.is_some() {
                entry.prism_mode = req.prism_mode;
            }
            if req.render_scale.is_some() {
                entry.render_scale = req.render_scale;
            }
            if req.transform.is_some() {
                entry.transform = req.transform;
            }
        }

        if self.drm_backend_active {
            self.pending_output_reconfigs.extend(requests);
            self.pending_redraw = true;
            return Ok(());
        }

        // Non-DRM (headless / nested winit) immediate application path.
        for req in requests {
            if req.enabled == Some(false) {
                let disable_out = self
                    .layout
                    .space()
                    .outputs()
                    .find(|o| o.name() == req.name)
                    .cloned();
                if let Some(out) = disable_out {
                    let policy = self.policy_for_output(&out).clone();
                    let mode = out.current_mode();
                    let props = out.physical_properties();
                    let mm = props.size;
                    self.connector_infos
                        .entry(req.name.clone())
                        .and_modify(|c| c.enabled = false)
                        .or_insert_with(|| OutputConnectorInfo {
                            name: req.name.clone(),
                            enabled: false,
                            is_virtual: self.virtual_outputs.contains(&req.name),
                            physical_w: policy.physical_size.w,
                            physical_h: policy.physical_size.h,
                            physical_mm_w: mm.w.max(0),
                            physical_mm_h: mm.h.max(0),
                            refresh_mhz: mode.map_or(60_000, |m| m.refresh),
                            transform: out.current_transform(),
                            make: props.make,
                            model: props.model,
                            modes: vec![OutputModeInfo {
                                width: policy.physical_size.w,
                                height: policy.physical_size.h,
                                refresh_mhz: mode.map_or(60_000, |m| m.refresh),
                                preferred: true,
                            }],
                        });
                    self.headless_disabled_outputs
                        .insert(req.name.clone(), (out.clone(), policy));
                    let fallback = self
                        .layout
                        .space()
                        .outputs()
                        .find(|o| o.name() != req.name)
                        .cloned();
                    self.handle_output_disconnected(&out, fallback.as_ref());
                    continue;
                }
            }

            if req.enabled == Some(true)
                && let Some((restored_out, restored_policy)) =
                    self.headless_disabled_outputs.remove(&req.name)
            {
                let global = restored_out.create_global::<Self>(&self.display_handle);
                self.register_output_global(req.name.clone(), global);
                self.register_output_policy(req.name.clone(), restored_policy);
                let origin = Point::from((req.x.unwrap_or(0), req.y.unwrap_or(0)));
                self.layout.map_output(&restored_out, origin);
                if let Some(info) = self.connector_infos.get_mut(&req.name) {
                    info.enabled = true;
                }
            }

            let Some(out) = self
                .layout
                .space()
                .outputs()
                .find(|o| o.name() == req.name)
                .cloned()
            else {
                continue;
            };

            let existing_policy = self.policy_for_output(&out).clone();
            let physical_size = match (req.width, req.height) {
                (Some(w), Some(h)) => Size::from((w, h)),
                _ => existing_policy.physical_size,
            };
            let next_scale = req.scale.unwrap_or(existing_policy.requested_scale);
            let next_mode = req.prism_mode.unwrap_or(existing_policy.requested_mode);
            let next_explicit = match req.render_scale {
                Some(opt) => opt,
                None if out == self.output => self.prism_config.explicit_render_scale,
                None => None,
            };
            let new_policy = OutputRenderPolicy::resolve(
                physical_size,
                next_scale,
                next_mode,
                next_explicit,
                self.prism_config.budget,
            );
            self.output_policies
                .insert(req.name.clone(), new_policy.clone());

            let next_transform = req.transform.unwrap_or_else(|| out.current_transform());
            let next_refresh = req
                .refresh_mhz
                .unwrap_or_else(|| out.current_mode().map_or(60_000, |m| m.refresh));
            let cur_loc = self
                .layout
                .output_geometry(&out)
                .map_or((0, 0).into(), |g| g.loc);
            let next_origin = Point::from((req.x.unwrap_or(cur_loc.x), req.y.unwrap_or(cur_loc.y)));

            set_client_output_mode_and_scale(
                &out,
                &new_policy,
                next_refresh,
                Some(next_transform),
                Some(next_origin),
            );
            self.layout.map_output(&out, next_origin);
            layer_map_for_output(&out).arrange();
            self.recompute_usable_viewport(&out);
            self.layout.reconfigure_lock_surface_for_output(&out);

            if let Some(info) = self.connector_infos.get_mut(&req.name) {
                info.enabled = true;
                info.physical_w = physical_size.w;
                info.physical_h = physical_size.h;
                info.refresh_mhz = next_refresh;
                info.transform = next_transform;
            }
            if out == self.output {
                self.prism_config.requested_scale = Some(new_policy.requested_scale);
                self.prism_config.requested_mode = new_policy.requested_mode;
                self.prism_config.explicit_render_scale = next_explicit;
                self.sync_active_output_metadata(&out);
            }
        }

        self.layout.sync_active_workspace_now();
        self.notify_all_surfaces_scale_preferences();
        self.clamp_pointer_to_outputs();
        self.pending_redraw = true;
        self.cursor_dirty = true;
        Ok(())
    }

    fn next_virtual_output_name(&self) -> String {
        let mut idx = 1usize;
        loop {
            let candidate = format!("VIRTUAL-{idx}");
            let used = self.virtual_outputs.contains(&candidate)
                || self.connector_infos.contains_key(&candidate)
                || self.layout.space().outputs().any(|o| o.name() == candidate);
            if !used {
                return candidate;
            }
            idx += 1;
        }
    }

    /// Create and map a dynamic virtual output (`wl_output` + Flow space + Prism policy).
    ///
    /// When `exclusive` is true, physical DRM outputs enter DPMS blanking (`remote_physical_dpms_off`),
    /// without pausing virtual rendering or waking physical displays on remote activity.
    pub fn create_virtual_output(
        &mut self,
        mut spec: VirtualOutputSpec,
    ) -> Result<String, &'static str> {
        if !(320..=7680).contains(&spec.width) || !(240..=4320).contains(&spec.height) {
            return Err("invalid_virtual_size");
        }
        if !(24_000..=240_000).contains(&spec.refresh_mhz) {
            return Err("invalid_virtual_refresh");
        }
        if !spec.scale.is_finite() || !(0.5..=4.0).contains(&spec.scale) {
            return Err("invalid_virtual_scale");
        }

        let trimmed = spec.name.trim().to_string();
        if trimmed.is_empty() {
            spec.name = self.next_virtual_output_name();
        } else {
            if !trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err("invalid_output_name");
            }
            let exists = self.virtual_outputs.contains(&trimmed)
                || self.connector_infos.contains_key(&trimmed)
                || self.layout.space().outputs().any(|o| o.name() == trimmed);
            if exists {
                return Err("output_already_exists");
            }
            spec.name = trimmed;
        }

        let name = spec.name.clone();
        self.virtual_outputs.insert(name.clone());
        if spec.exclusive {
            self.remote_physical_dpms_off = true;
        }

        if self.drm_backend_active {
            self.pending_virtual_output_ops
                .push(PendingVirtualOutputOp::Create(spec));
            self.pending_redraw = true;
            self.cursor_dirty = true;
        } else {
            let _ = self.install_virtual_output(&spec);
        }

        info!(
            output = %name,
            exclusive = self.remote_physical_dpms_off,
            "Virtual output creation scheduled"
        );
        Ok(name)
    }

    /// Install a `VirtualOutputSpec` into Wayland globals, `connector_infos`, `FlowLayout`,
    /// and Prism policy.
    pub(crate) fn install_virtual_output(
        &mut self,
        spec: &VirtualOutputSpec,
    ) -> (Output, OutputRenderPolicy) {
        let physical_size: Size<i32, Physical> = (spec.width, spec.height).into();
        let phys_mm = (
            ((f64::from(spec.width) * 25.4 / 192.0).round() as i32).max(1),
            ((f64::from(spec.height) * 25.4 / 192.0).round() as i32).max(1),
        );
        let policy = OutputRenderPolicy::resolve(
            physical_size,
            spec.scale,
            self.prism_config.requested_mode,
            None,
            self.prism_config.budget,
        );
        let mode = Mode {
            size: policy.client_output_mode_size(),
            refresh: spec.refresh_mhz,
        };
        let output = Output::new(
            spec.name.clone(),
            PhysicalProperties {
                size: phys_mm.into(),
                subpixel: Subpixel::Unknown,
                make: "Nadi OS".to_string(),
                model: format!("Virtual {}", spec.name),
            },
        );
        let global = output.create_global::<Self>(&self.display_handle);
        self.register_output_global(spec.name.clone(), global);
        self.register_output_policy(spec.name.clone(), policy.clone());

        let origin: Point<i32, Logical> = match (spec.x, spec.y) {
            (Some(x), Some(y)) => (x, y).into(),
            _ => {
                let max_x = self
                    .layout
                    .space()
                    .outputs()
                    .filter_map(|o| self.layout.output_geometry(o))
                    .map(|g| g.loc.x + g.size.w)
                    .max()
                    .unwrap_or(0);
                (max_x, 0).into()
            }
        };

        set_client_output_mode_and_scale(
            &output,
            &policy,
            spec.refresh_mhz,
            Some(Transform::Normal),
            Some(origin),
        );
        self.layout.map_output(&output, origin);
        self.recompute_usable_viewport(&output);
        self.layout.reconfigure_lock_surface_for_output(&output);
        self.layout.sync_active_workspace_now();

        self.connector_infos.insert(
            spec.name.clone(),
            OutputConnectorInfo {
                name: spec.name.clone(),
                enabled: true,
                is_virtual: true,
                physical_w: physical_size.w,
                physical_h: physical_size.h,
                physical_mm_w: phys_mm.0,
                physical_mm_h: phys_mm.1,
                refresh_mhz: mode.refresh,
                transform: Transform::Normal,
                make: "Nadi OS".to_string(),
                model: format!("Virtual {}", spec.name),
                modes: vec![OutputModeInfo {
                    width: physical_size.w,
                    height: physical_size.h,
                    refresh_mhz: spec.refresh_mhz,
                    preferred: true,
                }],
            },
        );
        self.desired_output_configs
            .entry(spec.name.clone())
            .or_insert(OutputConfigRequest {
                name: spec.name.clone(),
                enabled: Some(true),
                x: Some(origin.x),
                y: Some(origin.y),
                width: Some(spec.width),
                height: Some(spec.height),
                refresh_mhz: Some(spec.refresh_mhz),
                scale: Some(spec.scale),
                prism_mode: None,
                render_scale: None,
                transform: Some(Transform::Normal),
            });

        self.notify_all_surfaces_scale_preferences();
        self.clamp_pointer_to_outputs();
        if spec.exclusive {
            let _ = self.focus_output_by_name(&spec.name, true);
        }
        self.pending_redraw = true;
        self.cursor_dirty = true;
        (output, policy)
    }

    /// Destroy a dynamic virtual output, rescuing its windows back to a surviving
    /// output and restoring physical display output when no virtual outputs remain.
    pub fn destroy_virtual_output(&mut self, name: &str) -> Result<(), &'static str> {
        if !self.virtual_outputs.remove(name) {
            return Err("virtual_output_not_found");
        }
        if self.virtual_outputs.is_empty() && self.remote_physical_dpms_off {
            self.remote_physical_dpms_off = false;
        }
        self.desired_output_configs.remove(name);
        self.headless_disabled_outputs.remove(name);
        self.connector_infos.remove(name);

        if self.drm_backend_active {
            self.pending_virtual_output_ops
                .push(PendingVirtualOutputOp::Destroy {
                    name: name.to_string(),
                });
            self.pending_redraw = true;
            self.cursor_dirty = true;
        } else {
            self.uninstall_virtual_output(name);
        }

        info!(
            output = %name,
            remote_physical_dpms_off = self.remote_physical_dpms_off,
            "Virtual output destroyed"
        );
        Ok(())
    }

    /// Unmap and rescue windows from `name` onto a surviving output (preferring physical outputs).
    pub(crate) fn uninstall_virtual_output(&mut self, name: &str) {
        self.connector_infos.remove(name);
        let removed = self
            .layout
            .space()
            .outputs()
            .find(|o| o.name() == name)
            .cloned();
        let Some(out) = removed else {
            return;
        };
        let fallback = self
            .layout
            .space()
            .outputs()
            .filter(|o| o.name() != name)
            .max_by_key(|o| !self.virtual_outputs.contains(&o.name()))
            .cloned();
        let fallback_name = fallback.as_ref().map(Output::name);
        self.handle_output_disconnected(&out, fallback.as_ref());
        if let Some(fb_name) = fallback_name {
            let _ = self.focus_output_by_name(&fb_name, true);
        }
        self.pending_redraw = true;
        self.cursor_dirty = true;
    }

    /// Configure remote desktop policy (`physical_dpms_off` and `allow_lock_screen`).
    pub fn set_remote_config(
        &mut self,
        physical_dpms_off: Option<bool>,
        allow_lock_screen: Option<bool>,
    ) {
        if let Some(dpms) = physical_dpms_off
            && self.remote_physical_dpms_off != dpms
        {
            self.remote_physical_dpms_off = dpms;
            self.pending_redraw = true;
            self.cursor_dirty = true;
        }
        if let Some(allow) = allow_lock_screen {
            self.allow_remote_lock_screen = allow;
        }
    }

    /// Dynamically update XKB keyboard layout/variant/model/options and repeat timing.
    pub fn set_xkb_config(
        &mut self,
        layout: &str,
        variant: &str,
        model: &str,
        options: Option<&str>,
        repeat_delay: i32,
        repeat_rate: i32,
    ) -> Result<(), &'static str> {
        if !(100..=2000).contains(&repeat_delay) || !(1..=200).contains(&repeat_rate) {
            return Err("invalid_repeat_info");
        }
        let Some(kb) = self.seat.get_keyboard() else {
            return Err("no_keyboard");
        };
        let prev_num_lock = kb.modifier_state().num_lock;
        let xkb_opts = options.filter(|s| !s.is_empty()).map(str::to_string);
        let cfg = XkbConfig {
            rules: "",
            model,
            layout,
            variant,
            options: xkb_opts,
        };
        kb.set_xkb_config(self, cfg)
            .map_err(|_| "invalid_xkb_config")?;
        kb.change_repeat_info(repeat_rate, repeat_delay);
        self.refresh_keyboard_layout_cache();
        if prev_num_lock {
            self.set_num_lock_state(true);
        }
        Ok(())
    }

    /// Dynamically update Flow spacing gaps, default column width, center-on-focus, and corner radius.
    pub fn set_flow_config(
        &mut self,
        outer_gap: i32,
        column_gap: i32,
        row_gap: i32,
        corner_radius: f32,
        default_column_width: Option<ColumnWidthPreset>,
        center_on_focus: Option<bool>,
    ) -> Result<(), &'static str> {
        if !(0..=64).contains(&outer_gap)
            || !(0..=64).contains(&column_gap)
            || !(0..=64).contains(&row_gap)
            || !corner_radius.is_finite()
            || !(0.0..=48.0).contains(&corner_radius)
        {
            return Err("invalid_flow_config");
        }
        let current = self.layout.flow_config();
        self.layout.set_flow_config(
            FlowConfig {
                outer_gap,
                column_gap,
                row_gap,
                default_column_width: default_column_width.unwrap_or(current.default_column_width),
                center_on_focus: center_on_focus.unwrap_or(current.center_on_focus),
            },
            corner_radius,
        );
        self.pending_redraw = true;
        Ok(())
    }

    /// Update seat Num Lock modifier and mark physical keyboard LEDs dirty.
    pub fn set_num_lock_state(&mut self, enabled: bool) -> bool {
        let Some(kb) = self.seat.get_keyboard() else {
            return false;
        };
        let mut mods = kb.modifier_state();
        if mods.num_lock == enabled {
            self.keyboard_led_dirty = true;
            return false;
        }
        mods.num_lock = enabled;
        kb.set_modifier_state(mods);
        if let Some(focus) = kb.current_focus() {
            let updated_mods = kb.modifier_state();
            let seat = self.seat.clone();
            KeyboardTarget::modifiers(
                &focus,
                &seat,
                self,
                updated_mods,
                SERIAL_COUNTER.next_serial(),
            );
        }
        self.keyboard_led_dirty = true;
        true
    }

    /// Apply configured startup Num Lock preference (`cli_override` -> env -> hint/config).
    pub fn apply_startup_num_lock(&mut self, greeter_mode: bool, cli_override: Option<bool>) {
        let enabled = resolve_startup_num_lock(greeter_mode, cli_override);
        self.num_lock_default = enabled;
        if enabled {
            self.set_num_lock_state(true);
        }
    }

    /// Dynamically update pointer/scroll preferences and optional Num Lock default toggle.
    pub fn set_input_config(
        &mut self,
        natural_scroll: bool,
        pointer_accel: f64,
        num_lock: Option<bool>,
    ) -> Result<(), &'static str> {
        if !pointer_accel.is_finite() || !(-1.0..=1.0).contains(&pointer_accel) {
            return Err("invalid_input_config");
        }
        self.natural_scroll = natural_scroll;
        self.pointer_accel = pointer_accel;
        if let Some(nl) = num_lock
            && nl != self.num_lock_default
        {
            self.num_lock_default = nl;
            self.set_num_lock_state(nl);
        }
        Ok(())
    }

    /// Dynamically update the compositor cursor theme and/or nominal logical cursor size.
    pub fn set_cursor_theme(&mut self, theme: String, size: Option<u32>) {
        let next_theme = theme.trim().to_string();
        if !next_theme.is_empty() {
            self.cursor_theme = next_theme;
        }
        if let Some(sz) = size {
            self.cursor_size = sz.clamp(12, 128);
        }
        self.cursor_theme_generation = self.cursor_theme_generation.wrapping_add(1);
        self.cursor_dirty = true;
        self.pending_redraw = true;
    }

    /// Dynamically update focused and unfocused window tile border colors.
    pub fn set_border_colors(&mut self, focused: [f32; 4], unfocused: Option<[f32; 4]>) {
        let resolved_unfocused = unfocused.unwrap_or_else(|| {
            [
                focused[0] * 0.18 + 0.28 * 0.82,
                focused[1] * 0.18 + 0.28 * 0.82,
                focused[2] * 0.18 + 0.31 * 0.82,
                0.68,
            ]
        });
        self.layout.set_border_colors(focused, resolved_unfocused);
        self.pending_redraw = true;
    }

    /// Queue an offscreen thumbnail capture of the currently focused window.
    pub fn request_focused_window_preview(&mut self, max_width: i32, max_height: i32) {
        self.pending_window_preview = Some(PendingWindowPreview {
            max_width: max_width.clamp(64, 1024),
            max_height: max_height.clamp(64, 1024),
        });
        self.pending_redraw = true;
    }
}

impl DrmSyncobjHandler for VeyraState {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.syncobj_state.as_mut()
    }
}

delegate_drm_syncobj!(VeyraState);

pub(crate) fn set_client_output_mode_and_scale(
    output: &Output,
    policy: &OutputRenderPolicy,
    refresh: i32,
    transform: Option<Transform>,
    origin: Option<Point<i32, Logical>>,
) {
    let prev_mode = output.current_mode();
    let client_mode = Mode {
        size: policy.client_output_mode_size(),
        refresh,
    };
    output.change_current_state(
        Some(client_mode),
        transform,
        Some(policy.client_output_scale()),
        origin,
    );
    output.set_preferred(client_mode);
    if let Some(prev) = prev_mode
        && prev != client_mode
    {
        output.delete_mode(prev);
    }
}

/// Wrapper tying `VeyraState` and `Display<VeyraState>` together inside `calloop`.
pub struct LoopData {
    pub display: Display<VeyraState>,
    pub state: VeyraState,
}

/// Accessor allowing backend-specific loop state (such as `WinitLoopData`) to
/// share Wayland source registration with headless `LoopData`.
pub trait AsLoopData {
    fn loop_data_mut(&mut self) -> &mut LoopData;

    /// Hook executed immediately after `Display::dispatch_clients`.
    fn after_dispatch(&mut self) {}
}

impl AsLoopData for LoopData {
    fn loop_data_mut(&mut self) -> &mut LoopData {
        self
    }
}

/// Bind a Wayland listening socket (auto or explicit name) and attach both the
/// socket acceptor and `Display` file descriptor to `event_loop`.
///
/// The returned `ListeningSocketSource` is registered inside `calloop`, so its
/// socket file is removed when the event loop drops.
pub fn register_wayland_sources<D: AsLoopData + 'static>(
    event_loop: &mut EventLoop<'static, D>,
    display: &mut Display<VeyraState>,
    socket_name: Option<&str>,
) -> anyhow::Result<String> {
    let listener = match socket_name {
        Some(name) => ListeningSocketSource::with_name(name)?,
        None => ListeningSocketSource::new_auto()?,
    };
    let bound_name = os_str_to_string(listener.socket_name());

    let handle = event_loop.handle();
    handle.insert_source(listener, |client_stream, _, data| {
        if let Err(err) = data
            .loop_data_mut()
            .display
            .handle()
            .insert_client(client_stream, Arc::new(ClientState::default()))
        {
            warn!(?err, "Failed to insert Wayland client");
        }
    })?;

    let sync_handle = handle.clone();
    handle.insert_source(
        Generic::new(
            display.backend().poll_fd().try_clone_to_owned()?,
            Interest::READ,
            smithay::reexports::calloop::Mode::Level,
        ),
        move |_, _, data| {
            let LoopData { display, state } = data.loop_data_mut();
            if let Err(err) = display.dispatch_clients(state) {
                error!(?err, "Error dispatching Wayland clients");
            }
            let sync_sources = std::mem::take(&mut state.pending_sync_sources);
            for (surface, source) in sync_sources {
                if let Err(err) = sync_handle.insert_source(source, move |(), (), data| {
                    let LoopData { display, state } = data.loop_data_mut();
                    if let Some(client) = surface.client() {
                        let dh = display.handle();
                        state
                            .client_compositor_state(&client)
                            .blocker_cleared(state, &dh);
                        state.pending_redraw = true;
                    }
                    data.after_dispatch();
                    Ok(())
                }) {
                    warn!(?err, "Failed inserting DrmSyncPointSource into event loop");
                }
            }
            data.after_dispatch();
            Ok(PostAction::Continue)
        },
    )?;

    Ok(bound_name)
}

/// Bind a Wayland listening socket at an explicit filesystem path (independent of
/// `XDG_RUNTIME_DIR`) and attach both the socket acceptor and `Display` fd to `event_loop`.
pub fn register_wayland_sources_absolute(
    event_loop: &mut EventLoop<'static, LoopData>,
    display: &mut Display<VeyraState>,
    socket_path: PathBuf,
) -> anyhow::Result<()> {
    let listener = ListeningSocket::bind_absolute(socket_path)?;
    let handle = event_loop.handle();

    handle.insert_source(
        Generic::new(
            listener,
            Interest::READ,
            smithay::reexports::calloop::Mode::Level,
        ),
        |_, socket, data| {
            while let Ok(Some(client_stream)) = socket.accept() {
                if let Err(err) = data
                    .display
                    .handle()
                    .insert_client(client_stream, Arc::new(ClientState::default()))
                {
                    warn!(?err, "Failed to insert Wayland client");
                }
            }
            Ok(PostAction::Continue)
        },
    )?;

    handle.insert_source(
        Generic::new(
            display.backend().poll_fd().try_clone_to_owned()?,
            Interest::READ,
            smithay::reexports::calloop::Mode::Level,
        ),
        |_, _, data| {
            if let Err(err) = data.display.dispatch_clients(&mut data.state) {
                error!(?err, "Error dispatching Wayland clients");
            }
            Ok(PostAction::Continue)
        },
    )?;

    Ok(())
}

/// Spawn an optional initial client process with `WAYLAND_DISPLAY` (and
/// `VEYRA_IPC_SOCKET` when available) configured cleanly.
pub fn spawn_optional_client(
    spawn_cmd: &[String],
    wayland_display: &str,
    ipc_socket: Option<&Path>,
) -> anyhow::Result<Option<Child>> {
    let Some((program, args)) = spawn_cmd.split_first() else {
        return Ok(None);
    };
    info!(
        program,
        ?args,
        wayland_display,
        ipc_socket = ?ipc_socket,
        "Spawning initial client"
    );
    let mut cmd = Command::new(program);
    cmd.args(args).env("WAYLAND_DISPLAY", wayland_display);
    if let Some(sock) = ipc_socket {
        cmd.env("VEYRA_IPC_SOCKET", sock);
    }
    Ok(Some(cmd.spawn()?))
}

fn os_str_to_string(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

impl VeyraState {
    /// Reset inactivity timers on user input and wake displays out of DPMS blanking.
    pub fn record_user_activity(&mut self) {
        self.idle.last_activity = Instant::now();
        self.idle.lock_triggered = false;
        self.idle.suspend_triggered = false;
        if self.idle.dpms_off {
            self.idle.dpms_off = false;
            self.pending_redraw = true;
            self.cursor_dirty = true;
        }
    }

    /// Apply updated idle timeouts from `veyra-services` without spurious immediate triggers.
    pub fn set_idle_config(&mut self, config: IdleConfig) {
        self.idle.config = config;
        if config.lock_seconds == 0 {
            self.idle.lock_triggered = false;
        }
        if config.dpms_seconds == 0 && self.idle.dpms_off {
            self.idle.dpms_off = false;
            self.pending_redraw = true;
        }
        if config.suspend_seconds == 0 {
            self.idle.suspend_triggered = false;
        }
    }

    /// Manually engage or release compositor DPMS blanking.
    pub fn set_dpms_off(&mut self, off: bool) {
        if self.idle.dpms_off != off {
            self.idle.dpms_off = off;
            self.pending_redraw = true;
            self.cursor_dirty = true;
        }
    }

    /// Evaluate elapsed inactivity against `idle.config`, firing auto-lock, DPMS off,
    /// and suspend notifications at most once per idle cycle.
    pub fn tick_idle(&mut self, now: Instant) -> bool {
        let elapsed = self.idle.elapsed_seconds(now);
        let mut changed = false;

        if self.idle.config.lock_seconds > 0
            && !self.idle.lock_triggered
            && !self.is_session_locked()
            && elapsed >= u64::from(self.idle.config.lock_seconds)
        {
            self.idle.lock_triggered = true;
            self.pending_ipc_events.push(serialize_lock_session());
            changed = true;
        }

        if self.idle.config.dpms_seconds > 0
            && !self.idle.dpms_off
            && elapsed >= u64::from(self.idle.config.dpms_seconds)
        {
            self.idle.dpms_off = true;
            self.pending_redraw = true;
            self.cursor_dirty = true;
            changed = true;
        }

        if self.idle.config.suspend_seconds > 0
            && !self.idle.suspend_triggered
            && elapsed >= u64::from(self.idle.config.suspend_seconds)
        {
            self.idle.suspend_triggered = true;
            if self.idle.config.lock_before_sleep && !self.is_session_locked() {
                self.idle.lock_triggered = true;
                self.pending_ipc_events.push(serialize_lock_session());
            }
            self.pending_ipc_events.push(serialize_idle_suspend());
            changed = true;
        }

        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::{reexports::calloop::EventLoop, reexports::wayland_server::Display};

    fn test_state() -> (EventLoop<'static, VeyraState>, VeyraState) {
        let event_loop: EventLoop<'static, VeyraState> = EventLoop::try_new().expect("event loop");
        let display: Display<VeyraState> = Display::new().expect("wayland display");
        let state = VeyraState::new(
            display.handle(),
            event_loop.get_signal(),
            "veyra-test-0",
            (1280, 800).into(),
            PrismConfig::default(),
            "wayland-test-idle".to_string(),
        )
        .expect("VeyraState::new");
        (event_loop, state)
    }

    #[test]
    fn idle_tracker_fires_lock_dpms_suspend_in_order_and_resets_on_activity() {
        let (_ev, mut state) = test_state();
        let t0 = Instant::now();
        state.idle.last_activity = t0;
        state.set_idle_config(IdleConfig {
            lock_seconds: 60,
            dpms_seconds: 120,
            suspend_seconds: 300,
            lock_before_sleep: true,
        });

        assert!(!state.tick_idle(t0 + Duration::from_secs(30)));
        assert!(!state.idle.dpms_off);
        assert!(state.pending_ipc_events.is_empty());

        assert!(state.tick_idle(t0 + Duration::from_secs(65)));
        assert!(state.idle.lock_triggered);
        assert!(!state.idle.dpms_off);
        assert_eq!(state.pending_ipc_events.len(), 1);
        assert!(state.pending_ipc_events[0].contains("lock_session"));

        assert!(state.tick_idle(t0 + Duration::from_secs(125)));
        assert!(state.idle.dpms_off);
        assert!(!state.idle.suspend_triggered);

        assert!(state.tick_idle(t0 + Duration::from_secs(305)));
        assert!(state.idle.suspend_triggered);
        assert!(
            state
                .pending_ipc_events
                .iter()
                .any(|e| e.contains("idle_suspend"))
        );

        state.record_user_activity();
        assert!(!state.idle.dpms_off);
        assert!(!state.idle.lock_triggered);
        assert!(!state.idle.suspend_triggered);
    }

    #[test]
    fn zero_idle_timeouts_disable_lock_dpms_and_suspend() {
        let (_ev, mut state) = test_state();
        let t0 = Instant::now();
        state.idle.last_activity = t0;
        state.set_idle_config(IdleConfig {
            lock_seconds: 0,
            dpms_seconds: 0,
            suspend_seconds: 0,
            lock_before_sleep: true,
        });
        assert!(!state.tick_idle(t0 + Duration::from_secs(10_000)));
        assert!(!state.idle.lock_triggered);
        assert!(!state.idle.dpms_off);
        assert!(!state.idle.suspend_triggered);
        assert!(state.pending_ipc_events.is_empty());
    }

    #[test]
    fn apply_output_mode_change_updates_physical_logical_and_policy() {
        let (_ev, mut state) = test_state();
        let output = state.output.clone();
        let initial_mode = Mode {
            size: (960, 600).into(),
            refresh: 60_000,
        };
        let initial_policy = OutputRenderPolicy::resolve(
            initial_mode.size,
            1.0,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        state.apply_output_mode_change(&output, initial_mode, initial_policy);
        assert_eq!(state.output.current_mode(), Some(initial_mode));
        assert_eq!(state.output_geometry.physical_size, (960, 600).into());
        assert_eq!(state.output_geometry.logical_size_i32(), (960, 600).into());

        let next_mode = Mode {
            size: (1600, 900).into(),
            refresh: 60_000,
        };
        let next_policy = OutputRenderPolicy::resolve(
            next_mode.size,
            1.0,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        state.apply_output_mode_change(&output, next_mode, next_policy.clone());
        assert_eq!(state.output.current_mode(), Some(next_mode));
        assert_eq!(state.output_geometry.physical_size, (1600, 900).into());
        assert_eq!(state.output_geometry.logical_size_i32(), (1600, 900).into());
        assert_eq!(state.render_policy, next_policy);
    }

    #[test]
    fn supersampling_advertises_physical_output_and_keeps_policies_synced() {
        let (_ev, mut state) = test_state();
        let output = state.output.clone();
        let phys_4k: Size<i32, Physical> = (3840, 2160).into();
        let mode_4k = Mode {
            size: phys_4k,
            refresh: 60_000,
        };
        let supersample_policy = OutputRenderPolicy::resolve(
            phys_4k,
            1.5,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        state.prism_config.requested_scale = Some(1.5);
        state.prism_config.requested_mode = PrismMode::Auto;
        state.apply_output_mode_change(&output, mode_4k, supersample_policy);

        assert_eq!(state.output.current_mode().map(|m| m.size), Some(phys_4k));
        assert!(matches!(
            state.output.current_scale(),
            smithay::output::Scale::Fractional(s) if (s - 1.5).abs() < 1e-4
        ));
        assert_eq!(state.output_geometry.physical_size, phys_4k);
        assert_eq!(
            state.layout.output_geometry(&output).map(|g| g.size),
            Some((2560, 1440).into())
        );

        state.toggle_prism_ab();
        assert_eq!(state.output.current_mode().map(|m| m.size), Some(phys_4k));
        assert!(matches!(
            state.output.current_scale(),
            smithay::output::Scale::Fractional(s) if (s - 1.5).abs() < 1e-4
        ));
        assert_eq!(state.output_geometry.physical_size, phys_4k);
        assert_eq!(
            state.policy_for_output(&output).effective_strategy,
            crate::prism::ScaleStrategy::NativeFractional
        );

        state.toggle_prism_ab();
        assert_eq!(state.output.current_mode().map(|m| m.size), Some(phys_4k));
        assert_eq!(state.output_geometry.physical_size, phys_4k);
        assert!(matches!(
            state.policy_for_output(&output).effective_strategy,
            crate::prism::ScaleStrategy::IntegerSupersampling { render_scale: 3 }
        ));

        let resized_phys: Size<i32, Physical> = (2560, 1440).into();
        state.update_output_size(resized_phys, 1.0);
        assert_eq!(state.policy_for_output(&output).physical_size, resized_phys);
    }

    #[test]
    fn parse_toml_input_num_lock_reads_only_input_section() {
        let sample = r#"
schema_version = 1

[desktop]
num_lock = true

[input]
# comment
xkb_layout = "us"
num_lock = true # inline comment

[power]
num_lock = false
"#;
        assert_eq!(parse_toml_input_num_lock(sample), Some(true));
        assert_eq!(
            parse_toml_input_num_lock("[input]\nnum_lock = false\n"),
            Some(false)
        );
        assert_eq!(
            parse_toml_input_num_lock("[appearance]\ncolor_scheme = \"dark\"\n"),
            None
        );
    }

    #[test]
    fn num_lock_helper_xkb_preservation_and_input_config_diff_behave_cleanly() {
        let (_ev, mut state) = test_state();
        assert!(!state.keyboard_led_snapshot().1);

        assert!(state.set_num_lock_state(true));
        assert!(state.keyboard_led_snapshot().1);
        assert!(state.keyboard_led_dirty);

        // XKB reconfig must keep active Num Lock on.
        state
            .set_xkb_config("us", "", "", None, 250, 25)
            .expect("set_xkb_config");
        assert!(state.keyboard_led_snapshot().1);

        // set_input_config toggles Num Lock only when `num_lock` changes from num_lock_default.
        state
            .set_input_config(false, 0.0, Some(true))
            .expect("enable num_lock default");
        assert!(state.num_lock_default);
        assert!(state.keyboard_led_snapshot().1);

        // Manual toggle off while default stays `true` is NOT overwritten by unrelated input updates.
        assert!(state.set_num_lock_state(false));
        state
            .set_input_config(true, 0.2, Some(true))
            .expect("unrelated natural_scroll change");
        assert!(!state.keyboard_led_snapshot().1);

        // Changing num_lock default to false updates state cleanly; changing back to true enables it.
        state
            .set_input_config(true, 0.2, Some(false))
            .expect("disable num_lock default");
        assert!(!state.num_lock_default);
        assert!(!state.keyboard_led_snapshot().1);

        state
            .set_input_config(true, 0.2, Some(true))
            .expect("re-enable num_lock default");
        assert!(state.num_lock_default);
        assert!(state.keyboard_led_snapshot().1);
    }

    #[test]
    fn output_transform_parsing_and_oriented_logical_size() {
        assert_eq!(parse_output_transform("normal").unwrap(), Transform::Normal);
        assert_eq!(parse_output_transform("0").unwrap(), Transform::Normal);
        assert_eq!(parse_output_transform("90").unwrap(), Transform::_90);
        assert_eq!(parse_output_transform("180").unwrap(), Transform::_180);
        assert_eq!(parse_output_transform("270").unwrap(), Transform::_270);
        assert_eq!(parse_output_transform("45"), Err("invalid_transform"));

        assert_eq!(output_transform_name(Transform::Normal), "normal");
        assert_eq!(output_transform_name(Transform::_90), "90");
        assert_eq!(output_transform_name(Transform::_180), "180");
        assert_eq!(output_transform_name(Transform::_270), "270");

        let policy = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            1.5,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        assert_eq!(
            oriented_logical_size(&policy, Transform::Normal),
            (2560, 1440).into()
        );
        assert_eq!(
            oriented_logical_size(&policy, Transform::_90),
            (1440, 2560).into()
        );
        assert_eq!(
            oriented_logical_size(&policy, Transform::_180),
            (2560, 1440).into()
        );
        assert_eq!(
            oriented_logical_size(&policy, Transform::_270),
            (1440, 2560).into()
        );
    }

    #[test]
    fn clamp_point_to_outputs_handles_l_shaped_non_rectangular_layout() {
        use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};

        let (_ev, mut state) = test_state();
        // Primary output at (0, 0) with 1920x1080
        let primary_mode = OutputMode {
            size: (1920, 1080).into(),
            refresh: 60_000,
        };
        let primary_policy = OutputRenderPolicy::resolve(
            (1920, 1080).into(),
            1.0,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        let primary = state.output.clone();
        state.apply_output_mode_change(&primary, primary_mode, primary_policy);

        // Secondary portrait output at (1920, 0) with 1080x1920
        let secondary = Output::new(
            "DP-2".to_string(),
            PhysicalProperties {
                size: (600, 340).into(),
                subpixel: Subpixel::Unknown,
                make: "Veyra".into(),
                model: "TestPortrait".into(),
            },
        );
        let sec_mode = OutputMode {
            size: (1080, 1920).into(),
            refresh: 60_000,
        };
        secondary.change_current_state(
            Some(sec_mode),
            Some(Transform::Normal),
            Some(Scale::Integer(1)),
            Some((1920, 0).into()),
        );
        secondary.set_preferred(sec_mode);
        let sec_policy = OutputRenderPolicy::resolve(
            (1080, 1920).into(),
            1.0,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        state.register_output_policy("DP-2".to_string(), sec_policy);
        state.layout.map_output(&secondary, (1920, 0).into());

        // Inside primary
        assert_eq!(
            state.clamp_point_to_outputs(Point::from((500.0, 500.0))),
            Point::from((500.0, 500.0))
        );
        // Inside lower half of taller secondary
        assert_eq!(
            state.clamp_point_to_outputs(Point::from((2400.0, 1500.0))),
            Point::from((2400.0, 1500.0))
        );
        // Crossing shared edge into secondary
        assert_eq!(
            state.clamp_point_to_outputs(Point::from((1925.0, 500.0))),
            Point::from((1925.0, 500.0))
        );
        // Dead corner below primary (x=500, y=1500): closest valid pixel is primary bottom edge (500, 1079)
        let clamped_dead = state.clamp_point_to_outputs(Point::from((500.0, 1500.0)));
        assert!(
            (clamped_dead.x - 500.0).abs() < 1e-6 && (clamped_dead.y - 1079.0).abs() < 1e-6,
            "expected dead corner to clamp onto primary bottom edge (500, 1079), got {clamped_dead:?}"
        );
    }

    #[test]
    fn remote_physical_dpms_survives_user_activity_and_resets_on_destroy() {
        let (_event_loop, mut state) = test_state();
        assert!(state.allow_remote_lock_screen);
        assert!(!state.remote_physical_dpms_off);

        let vname = state
            .create_virtual_output(VirtualOutputSpec {
                name: String::new(),
                width: 3024,
                height: 1890,
                refresh_mhz: 120_000,
                scale: 2.0,
                exclusive: true,
                x: None,
                y: None,
            })
            .expect("create exclusive virtual output");
        assert_eq!(vname, "VIRTUAL-1");
        assert!(state.remote_physical_dpms_off);

        state.set_dpms_off(true);
        state.record_user_activity();
        assert!(!state.idle.dpms_off);
        assert!(
            state.remote_physical_dpms_off,
            "user activity during exclusive remote session must not wake physical monitors"
        );

        state
            .destroy_virtual_output(&vname)
            .expect("destroy virtual output");
        assert!(!state.remote_physical_dpms_off);
    }

    #[test]
    fn clamp_point_to_outputs_traps_pointer_on_virtual_output_in_exclusive_mode() {
        let (_event_loop, mut state) = test_state();
        let vname = state
            .create_virtual_output(VirtualOutputSpec {
                name: String::new(),
                width: 3024,
                height: 1890,
                refresh_mhz: 120_000,
                scale: 2.0,
                exclusive: true,
                x: Some(1920),
                y: Some(0),
            })
            .expect("create exclusive virtual output");
        assert_eq!(vname, "VIRTUAL-1");
        assert!(state.remote_physical_dpms_off);

        let trapped = state.clamp_point_to_outputs(Point::from((100.0, 500.0)));
        assert!(
            (trapped.x - 1920.0).abs() < 1e-6 && (trapped.y - 500.0).abs() < 1e-6,
            "expected pointer trapped onto VIRTUAL-1 left edge (1920, 500), got {trapped:?}"
        );
        let bounds = state.pointer_bounds_logical();
        assert_eq!(bounds.loc.x, 1920.0);
        assert_eq!(bounds.size.w, 1512.0);
        assert_eq!(bounds.size.h, 945.0);

        state
            .destroy_virtual_output(&vname)
            .expect("destroy virtual output");
        assert!(!state.remote_physical_dpms_off);

        let restored = state.clamp_point_to_outputs(Point::from((100.0, 500.0)));
        assert!(
            (restored.x - 100.0).abs() < 1e-6 && (restored.y - 500.0).abs() < 1e-6,
            "expected pointer restored to physical output (100, 500), got {restored:?}"
        );
    }
}

/// Parse `num_lock = true|false` inside the `[input]` section of a Veyra TOML file.
pub fn parse_toml_input_num_lock(content: &str) -> Option<bool> {
    let mut in_input = false;
    for raw_line in content.lines() {
        let no_comment = raw_line.split('#').next().unwrap_or("").trim();
        if no_comment.is_empty() {
            continue;
        }
        if no_comment.starts_with('[') && no_comment.ends_with(']') {
            let section = no_comment[1..no_comment.len() - 1].trim();
            in_input = section == "input";
            continue;
        }
        if !in_input {
            continue;
        }
        let Some((key, val)) = no_comment.split_once('=') else {
            continue;
        };
        if key.trim() == "num_lock" {
            match val.trim() {
                "true" => return Some(true),
                "false" => return Some(false),
                _ => return None,
            }
        }
    }
    None
}

fn read_num_lock_hint_file(path: &Path) -> Option<bool> {
    let raw = std::fs::read_to_string(path).ok()?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn read_toml_num_lock_file(path: &Path) -> Option<bool> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse_toml_input_num_lock(&raw)
}

fn resolve_user_config_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("veyra").join("config.toml"));
    }
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| {
        PathBuf::from(h)
            .join(".config")
            .join("veyra")
            .join("config.toml")
    })
}

/// Resolve startup Num Lock policy across greeter and desktop sessions.
pub fn resolve_startup_num_lock(greeter_mode: bool, cli_override: Option<bool>) -> bool {
    if let Some(explicit) = cli_override {
        return explicit;
    }
    if let Ok(env_val) = std::env::var("VEYRA_NUM_LOCK") {
        match env_val.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => return true,
            "0" | "false" | "no" | "off" => return false,
            _ => {}
        }
    }
    let hint_path = Path::new("/var/lib/nadi/greeter-state/num_lock");
    let defaults_path = Path::new("/etc/veyra/defaults.toml");
    let user_cfg_path = resolve_user_config_path();

    if greeter_mode {
        if let Some(v) = read_num_lock_hint_file(hint_path) {
            return v;
        }
        if let Some(v) = read_toml_num_lock_file(defaults_path) {
            return v;
        }
        return false;
    }

    if let Some(ref cfg_path) = user_cfg_path
        && let Some(v) = read_toml_num_lock_file(cfg_path)
    {
        return v;
    }
    if let Some(v) = read_num_lock_hint_file(hint_path) {
        return v;
    }
    if let Some(v) = read_toml_num_lock_file(defaults_path) {
        return v;
    }
    false
}
