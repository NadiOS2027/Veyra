//! Layout management boundary inside `veyra-compositor`.
//!
//! Phase 3 couples the pure logical `FlowEngine` (`flow.rs`) and spring
//! animations (`animation.rs`) to `smithay::desktop::Space<Window>`,
//! compositor focus borders (`VeyraRenderElement`), and `xdg_toplevel`
//! configure state without leaking layout policy into protocol handlers or
//! rendering backends.

pub mod animation;
pub mod flow;

use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

use smithay::{
    backend::renderer::{
        Color32F,
        element::{
            AsRenderElements, Element, Id, Kind,
            solid::{SolidColorBuffer, SolidColorRenderElement},
            surface::{
                WaylandSurfaceRenderElement, WaylandSurfaceTexture,
                render_elements_from_surface_tree,
            },
        },
        gles::GlesRenderer,
        utils::{CommitCounter, RendererSurfaceStateUserData},
    },
    desktop::{
        LayerSurface as DesktopLayerSurface, PopupManager, Space, Window, WindowSurfaceType,
        layer_map_for_output, utils::under_from_surface_tree,
    },
    output::Output,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{Resource, backend::ObjectId, protocol::wl_surface::WlSurface},
    },
    render_elements,
    utils::{
        Buffer as BufferCoord, IsAlive, Logical, Physical, Point, Rectangle, Scale, Size, Transform,
    },
    wayland::{
        compositor::{SurfaceAttributes, get_parent, with_states},
        input_method::PopupSurface as ImePopupSurface,
        seat::WaylandFocus,
        session_lock::LockSurface,
        shell::{
            wlr_layer::Layer as WlrLayer,
            xdg::{SurfaceCachedState, XdgToplevelSurfaceData},
        },
    },
};

use crate::prism::{
    CapturedTexture, ClosingSurfaceRenderElement, FrostedLayerRenderElement,
    FrostedRoundedSurfaceRenderElement, RoundedBorderRenderElement, RoundedSurfaceRenderElement,
    VeyraEffectPipeline,
};

pub use animation::Spring;
pub use flow::{
    ColumnWidthPreset, ExtractedWindowState, FlowConfig, FlowEngine, FocusDirection, WindowLayer,
    WindowPlacement,
};

pub const DEFAULT_WORKSPACE_COUNT: usize = 10;

const CAMERA_SPRING_OMEGA: f64 = 22.0;
const WINDOW_SPRING_OMEGA: f64 = 24.0;
const WINDOW_OPEN_SPRING_OMEGA: f64 = 18.0;
const WINDOW_CLOSE_SPRING_OMEGA: f64 = 20.0;
const WINDOW_POPIN_MIN_SCALE: f32 = 0.86;
const WORKSPACE_SPRING_OMEGA: f64 = 16.0;

const WINDOW_CORNER_RADIUS_LOGICAL: f32 = 12.0;
const FOCUSED_BORDER_THICKNESS: i32 = 2;
const UNFOCUSED_BORDER_THICKNESS: i32 = 1;
const COMPACT_FLOATING_OVERLAY_MAX_H: i32 = 160;
const FLOATING_TOOLBAR_STRIP_MAX_W: i32 = 120;
const FRAMELESS_TRANSLUCENT_HUD_MAX_W: i32 = 760;
const FRAMELESS_TRANSLUCENT_HUD_MAX_H: i32 = 240;
const WIDE_FLOATING_TOOLBAR_MIN_W: i32 = 420;
const FOCUSED_BORDER_COLOR: [f32; 4] = [1.0, 0.69, 0.79, 0.92];
const UNFOCUSED_BORDER_COLOR: [f32; 4] = [0.32, 0.26, 0.28, 0.68];

render_elements! {
    /// Unified scene render element combining client Wayland surfaces/popups,
    /// rounded SDF window clipping/borders, frosted blur layers and windows, closing snapshots,
    /// and solid borders.
    pub VeyraRenderElement<=GlesRenderer>;
    Surface = WaylandSurfaceRenderElement<GlesRenderer>,
    RoundedSurface = RoundedSurfaceRenderElement,
    FrostedRoundedSurface = FrostedRoundedSurfaceRenderElement,
    ClosingSurface = ClosingSurfaceRenderElement,
    FrostedLayer = FrostedLayerRenderElement,
    RoundedBorder = RoundedBorderRenderElement,
    Solid = SolidColorRenderElement,
}

/// Snapshot metadata describing one mapped toplevel window for control IPC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowDescriptor {
    pub id: String,
    pub title: String,
    pub app_id: String,
    pub output: String,
    pub workspace: usize,
    pub focused: bool,
    pub floating: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CsdGeomNudge {
    Idle,
    Pulsed { target: Size<i32, Logical> },
    Done,
}

#[derive(Debug, Clone)]
struct WindowAnim {
    x: Spring,
    y: Spring,
    open_progress: Spring,
    open_generation: u16,
    has_shown: bool,
    uses_camera: bool,
    csd_geom_nudge: CsdGeomNudge,
}

impl WindowAnim {
    fn is_active(&self) -> bool {
        self.x.is_active() || self.y.is_active() || self.open_progress.is_active()
    }
}

#[derive(Debug)]
struct CachedBorderElement {
    id: Id,
    commit: CommitCounter,
    elem: RoundedBorderRenderElement,
    win_rect: Rectangle<i32, Logical>,
    scale_bits: u64,
    radius_bits: u32,
    thickness: i32,
    anim_scale_bits: u32,
    anim_alpha_bits: u32,
    color_bits: [u32; 4],
}

#[derive(Debug, Clone)]
struct CapturedSurface {
    texture: CapturedTexture,
    src: Rectangle<f64, BufferCoord>,
    rel_rect_logical: Rectangle<f64, Logical>,
    transform: Transform,
    alpha: f32,
}

#[derive(Debug, Clone)]
struct WindowSnapshot {
    surfaces: Vec<CapturedSurface>,
    visual_rect: Rectangle<i32, Logical>,
    corner_radius: f32,
    border_thickness: i32,
    border_color: [f32; 4],
}

#[derive(Debug)]
struct ClosingWindow {
    output_name: String,
    workspace: usize,
    uses_camera: bool,
    base_x: f64,
    base_y: f64,
    size: Size<i32, Logical>,
    corner_radius: f32,
    border_thickness: i32,
    border_color: [f32; 4],
    border_elem: Option<CachedBorderElement>,
    surfaces: Vec<(Id, CapturedSurface)>,
    progress: Spring,
    generation: u16,
}

#[derive(Debug)]
struct OutgoingWorkspaceWindow {
    base_x: i32,
    base_y: i32,
    size: Size<i32, Logical>,
    fullscreen: bool,
    corner_radius: f32,
    border_thickness: i32,
    border_color: [f32; 4],
    border_elem: Option<CachedBorderElement>,
    surfaces: Vec<(Id, CapturedSurface)>,
    generation: u16,
}

#[derive(Debug)]
struct OutputFlowState {
    engine: FlowEngine<ObjectId>,
    camera_x: Spring,
    workspace_slide_y: Spring,
    outgoing_ws_windows: Vec<OutgoingWorkspaceWindow>,
    outgoing_ws_slide_start: f64,
}

impl OutputFlowState {
    fn new(viewport: Rectangle<i32, Logical>, config: FlowConfig) -> Self {
        Self {
            engine: FlowEngine::new(DEFAULT_WORKSPACE_COUNT, viewport, config),
            camera_x: Spring::new_settled(0.0, CAMERA_SPRING_OMEGA),
            workspace_slide_y: Spring::new_settled(0.0, WORKSPACE_SPRING_OMEGA),
            outgoing_ws_windows: Vec::new(),
            outgoing_ws_slide_start: 0.0,
        }
    }

    fn has_active_animations(&self) -> bool {
        self.camera_x.is_active()
            || self.workspace_slide_y.is_active()
            || !self.outgoing_ws_windows.is_empty()
    }
}

/// Phase 3 Veyra Flow layout manager in logical coordinates with per-output
/// independent workspaces (Niri-style scrolling strips per display).
#[derive(Debug)]
pub struct FlowLayout {
    space: Space<Window>,
    active_output: String,
    outputs: HashMap<String, OutputFlowState>,
    window_output: HashMap<ObjectId, String>,
    flow_config: FlowConfig,
    windows: HashMap<ObjectId, Window>,
    window_anims: HashMap<ObjectId, WindowAnim>,
    shown_windows: HashSet<ObjectId>,
    auto_floating_natural: HashSet<ObjectId>,
    auto_float_evaluated: HashSet<ObjectId>,
    pending_initial_placement: HashMap<ObjectId, (i32, Option<ObjectId>)>,
    window_snapshots: HashMap<ObjectId, WindowSnapshot>,
    closing_windows: Vec<ClosingWindow>,
    border_buffers: HashMap<ObjectId, SolidColorBuffer>,
    border_elements: HashMap<ObjectId, CachedBorderElement>,
    focused_border_color: [f32; 4],
    unfocused_border_color: [f32; 4],
    session_locked: bool,
    lock_surfaces: HashMap<String, LockSurface>,
    lock_bg_buffer: SolidColorBuffer,
    ime_popups: Vec<ImePopupSurface>,
    corner_radius_logical: f32,
    last_anim_tick: Option<Instant>,
}

impl FlowLayout {
    /// Create a Flow layout bounded initially to `initial_output_name` and `initial_viewport`.
    pub fn new(initial_output_name: &str, initial_viewport: Rectangle<i32, Logical>) -> Self {
        let flow_config = FlowConfig::default();
        let mut outputs = HashMap::new();
        outputs.insert(
            initial_output_name.to_string(),
            OutputFlowState::new(initial_viewport, flow_config),
        );
        Self {
            space: Space::default(),
            active_output: initial_output_name.to_string(),
            outputs,
            window_output: HashMap::new(),
            flow_config,
            windows: HashMap::new(),
            window_anims: HashMap::new(),
            shown_windows: HashSet::new(),
            auto_floating_natural: HashSet::new(),
            auto_float_evaluated: HashSet::new(),
            pending_initial_placement: HashMap::new(),
            window_snapshots: HashMap::new(),
            closing_windows: Vec::new(),
            border_buffers: HashMap::new(),
            border_elements: HashMap::new(),
            focused_border_color: FOCUSED_BORDER_COLOR,
            unfocused_border_color: UNFOCUSED_BORDER_COLOR,
            session_locked: false,
            lock_surfaces: HashMap::new(),
            lock_bg_buffer: SolidColorBuffer::new((1, 1), [0.0, 0.0, 0.0, 1.0]),
            ime_popups: Vec::new(),
            corner_radius_logical: WINDOW_CORNER_RADIUS_LOGICAL,
            last_anim_tick: None,
        }
    }

    fn active_flow(&self) -> &OutputFlowState {
        self.outputs
            .get(&self.active_output)
            .or_else(|| self.outputs.values().next())
            .expect("FlowLayout always has at least one output state")
    }

    #[cfg(test)]
    fn active_flow_mut(&mut self) -> &mut OutputFlowState {
        let key = if self.outputs.contains_key(&self.active_output) {
            self.active_output.clone()
        } else {
            self.outputs
                .keys()
                .next()
                .cloned()
                .expect("FlowLayout always has at least one output state")
        };
        self.outputs.get_mut(&key).unwrap()
    }

    fn owner_name_for_id(&self, id: &ObjectId) -> Option<String> {
        self.window_output.get(id).cloned()
    }

    /// Current active output name for keyboard focus, workspace switching, and window spawning.
    pub fn active_output_name(&self) -> &str {
        &self.active_output
    }

    /// Whether compositor session locking (`ext-session-lock-v1`) is active.
    pub fn is_session_locked(&self) -> bool {
        self.session_locked
    }

    /// Transition compositor session lock state; clears closing previews on lock
    /// and clears lock surfaces on unlock.
    pub fn set_session_locked(&mut self, locked: bool) {
        self.session_locked = locked;
        if locked {
            self.closing_windows.clear();
            for out_state in self.outputs.values_mut() {
                out_state.outgoing_ws_windows.clear();
                out_state.workspace_slide_y.jump_to(0.0);
            }
            self.ime_popups.clear();
            self.lock_surfaces.retain(|_, s| s.alive());
        } else {
            self.lock_surfaces.clear();
        }
    }

    /// Register or refresh an active `zwp_input_popup_surface_v2`.
    pub fn upsert_ime_popup(&mut self, popup: ImePopupSurface) {
        self.ime_popups.retain(ImePopupSurface::alive);
        if let Some(existing) = self
            .ime_popups
            .iter_mut()
            .find(|p| p.surface_role == popup.surface_role)
        {
            *existing = popup;
        } else {
            self.ime_popups.push(popup);
        }
    }

    /// Remove an active `zwp_input_popup_surface_v2`.
    pub fn remove_ime_popup(&mut self, popup: &ImePopupSurface) {
        self.ime_popups
            .retain(|p| p.alive() && p.surface_role != popup.surface_role);
    }

    /// Clear all active IME popup surfaces (e.g., on session lock).
    pub fn clear_ime_popups(&mut self) {
        self.ime_popups.clear();
    }

    /// Slice of tracked IME popup surfaces.
    pub fn ime_popups(&self) -> &[ImePopupSurface] {
        &self.ime_popups
    }

    /// Count currently alive IME popup surfaces.
    pub fn ime_popup_count(&self) -> usize {
        self.ime_popups.iter().filter(|p| p.alive()).count()
    }

    /// Effective rounded corner radius (in logical pixels) used for client windows.
    pub fn corner_radius_logical(&self) -> f32 {
        self.corner_radius_logical
    }

    /// Current Flow gap/padding configuration.
    pub fn flow_config(&self) -> FlowConfig {
        self.flow_config
    }

    /// Update Flow gaps and window corner radius across all outputs in logical coordinates.
    pub fn set_flow_config(&mut self, cfg: FlowConfig, corner_radius: f32) {
        self.flow_config = cfg;
        self.corner_radius_logical = corner_radius.clamp(0.0, 48.0);
        self.border_elements.clear();
        let names: Vec<String> = self.outputs.keys().cloned().collect();
        for name in names {
            if let Some(out_state) = self.outputs.get_mut(&name) {
                out_state.engine.set_config(cfg);
            }
            self.sync_output_workspace(&name, None, false);
        }
    }

    /// Update focused/unfocused tile border RGBA colors dynamically.
    pub fn set_border_colors(&mut self, focused: [f32; 4], unfocused: [f32; 4]) {
        self.focused_border_color = focused;
        self.unfocused_border_color = unfocused;
        self.border_elements.clear();
        self.border_buffers.clear();
    }

    /// Current focused/unfocused border RGBA colors.
    pub fn border_colors(&self) -> ([f32; 4], [f32; 4]) {
        (self.focused_border_color, self.unfocused_border_color)
    }

    /// Return the currently focused window's IPC id, root surface, and geometry for preview capture.
    pub fn focused_window_preview_target(
        &self,
    ) -> Option<(String, WlSurface, Rectangle<i32, Logical>)> {
        let (_, id, _, _) = self
            .active_flow()
            .engine
            .all_window_entries()
            .into_iter()
            .find(|(_, _, _, focused)| *focused)?;
        let window = self.windows.get(&id)?;
        let surface = window.toplevel()?.wl_surface().clone();
        let geo = window.geometry();
        Some((format!("{id:?}"), surface, geo))
    }

    /// Re-apply tiled/maximized/fullscreen window configure sizes immediately on all outputs.
    pub fn sync_active_workspace_now(&mut self) {
        let names: Vec<String> = self.outputs.keys().cloned().collect();
        for name in names {
            self.sync_output_workspace(&name, None, true);
        }
    }

    /// Return the current visual logical rectangle of a mapped window matching `surface`.
    pub fn surface_visual_rect(
        &self,
        surface: &WlSurface,
        _output: &Output,
    ) -> Option<Rectangle<i32, Logical>> {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        let window = self
            .window_for_surface(surface)
            .or_else(|| self.window_for_surface(&root))?;
        let id = window.wl_surface()?.id();
        let owner_name = self.window_output.get(&id)?;
        let out_state = self.outputs.get(owner_name)?;
        let placement = out_state.engine.placement_for(&id)?;
        let anim = self.window_anims.get(&id);
        let rect = compute_animated_visual_rect(
            &placement,
            &window,
            anim,
            &out_state.camera_x,
            &out_state.workspace_slide_y,
        );
        Some(Rectangle::new(
            window_surface_render_origin(rect.loc, window.geometry().loc),
            rect.size,
        ))
    }

    /// Associate a lock surface with `output_name`.
    pub fn insert_lock_surface(&mut self, output_name: String, surface: LockSurface) {
        self.lock_surfaces.insert(output_name, surface);
    }

    /// Return the active lock surface bound to `output`, if any and alive.
    pub fn lock_surface_for_output(&self, output: &Output) -> Option<&LockSurface> {
        self.lock_surfaces.get(&output.name()).filter(|s| s.alive())
    }

    /// Count alive lock surfaces currently registered across outputs.
    pub fn lock_surface_count(&self) -> usize {
        self.lock_surfaces.values().filter(|s| s.alive()).count()
    }

    /// Return whether `output` has an alive layer-shell surface with a committed buffer.
    pub fn has_committed_layer_surface(&self, output: &Output) -> bool {
        let map = layer_map_for_output(output);
        map.layers().any(|layer| {
            layer.alive()
                && with_states(layer.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<RendererSurfaceStateUserData>()
                        .and_then(|data| data.lock().ok())
                        .is_some_and(|guard| guard.buffer().is_some())
                })
        })
    }

    /// Return whether `output_name` has an alive lock surface with a committed buffer.
    pub fn has_committed_lock_surface(&self, output_name: &str) -> bool {
        self.lock_surfaces
            .get(output_name)
            .filter(|s| s.alive())
            .is_some_and(|lock_surf| {
                with_states(lock_surf.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<RendererSurfaceStateUserData>()
                        .and_then(|data| data.lock().ok())
                        .is_some_and(|guard| guard.buffer().is_some())
                })
            })
    }

    /// Return the primary lock surface `WlSurface` (preferring `preferred_output`).
    pub fn primary_lock_surface(&self, preferred_output: &Output) -> Option<WlSurface> {
        self.lock_surface_for_output(preferred_output)
            .map(|s| s.wl_surface().clone())
            .or_else(|| {
                self.lock_surfaces
                    .values()
                    .find(|s| s.alive())
                    .map(|s| s.wl_surface().clone())
            })
    }

    /// Find the output whose lock surface (or parent surface tree) owns `surface`.
    pub fn output_for_lock_surface(&self, surface: &WlSurface) -> Option<Output> {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        let target_name = self.lock_surfaces.iter().find_map(|(name, lock_surf)| {
            (lock_surf.alive()
                && (*lock_surf.wl_surface() == *surface || *lock_surf.wl_surface() == root))
                .then(|| name.clone())
        })?;
        self.space
            .outputs()
            .find(|out| out.name() == target_name)
            .cloned()
    }

    /// Drop any dead lock surfaces; returns `true` if one or more were removed.
    pub fn prune_dead_lock_surfaces(&mut self) -> bool {
        let before = self.lock_surfaces.len();
        self.lock_surfaces.retain(|_, s| s.alive());
        self.lock_surfaces.len() != before
    }

    /// Re-send lock surface configure dimensions when `output` changes geometry.
    pub fn reconfigure_lock_surface_for_output(&self, output: &Output) {
        let Some(lock_surf) = self.lock_surface_for_output(output) else {
            return;
        };
        let Some(geo) = self.output_geometry(output) else {
            return;
        };
        lock_surf.with_pending_state(|state| {
            state.size = Some(Size::from((
                geo.size.w.max(1) as u32,
                geo.size.h.max(1) as u32,
            )));
        });
        lock_surf.send_configure();
    }

    /// Hit-test active `ext_session_lock_surface_v1` surfaces under `point`.
    pub fn lock_surface_under(
        &self,
        point: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let output = self.output_for_point(point)?;
        let output_geo = self.output_geometry(&output)?;
        let lock_surf = self.lock_surface_for_output(&output)?;
        let local_pt = Point::from((
            point.x - f64::from(output_geo.loc.x),
            point.y - f64::from(output_geo.loc.y),
        ));
        under_from_surface_tree(
            lock_surf.wl_surface(),
            local_pt,
            (0, 0),
            WindowSurfaceType::ALL,
        )
        .map(|(surf, surf_loc)| (surf, (output_geo.loc + surf_loc).to_f64()))
    }

    /// Hit-test active `zwp_input_popup_surface_v2` popups under global logical `point`.
    pub fn ime_popup_surface_under(
        &self,
        point: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.session_locked {
            return None;
        }
        let output = self.output_for_point(point)?;
        let output_geo = self.output_geometry(&output)?;
        for popup in &self.ime_popups {
            if !popup.alive() {
                continue;
            }
            let local_origin = ime_popup_local_origin(popup, output_geo);
            let global_origin = output_geo.loc + local_origin;
            let local_pt = Point::from((
                point.x - f64::from(global_origin.x),
                point.y - f64::from(global_origin.y),
            ));
            if let Some((surf, surf_loc)) = under_from_surface_tree(
                popup.wl_surface(),
                local_pt,
                (0, 0),
                WindowSurfaceType::ALL,
            ) {
                return Some((surf, (global_origin + surf_loc).to_f64()));
            }
        }
        None
    }

    /// Borrow the underlying Smithay `Space` for hit-testing or output queries.
    pub fn space(&self) -> &Space<Window> {
        &self.space
    }

    /// Active output's Flow layout viewport in logical coordinates.
    pub fn viewport(&self) -> Rectangle<i32, Logical> {
        self.active_flow().engine.viewport()
    }

    /// Logical viewport of a specific named output, if registered.
    pub fn viewport_for_output_name(&self, output_name: &str) -> Option<Rectangle<i32, Logical>> {
        self.outputs.get(output_name).map(|o| o.engine.viewport())
    }

    /// Register an output at a logical origin and ensure it has an independent `OutputFlowState`.
    pub fn map_output(&mut self, output: &Output, location: Point<i32, Logical>) {
        let old_geo = self.space.output_geometry(output);
        self.space.map_output(output, location);
        let Some(new_geo) = self.space.output_geometry(output) else {
            return;
        };
        let name = output.name();
        if let Some(out_state) = self.outputs.get_mut(&name) {
            let old_vp = out_state.engine.viewport();
            let (usable, full) = if let Some(prev) = old_geo {
                let inset_left = old_vp.loc.x - prev.loc.x;
                let inset_top = old_vp.loc.y - prev.loc.y;
                let inset_right = (prev.loc.x + prev.size.w) - (old_vp.loc.x + old_vp.size.w);
                let inset_bottom = (prev.loc.y + prev.size.h) - (old_vp.loc.y + old_vp.size.h);
                let usable_w = (new_geo.size.w - inset_left - inset_right).max(160);
                let usable_h = (new_geo.size.h - inset_top - inset_bottom).max(120);
                let usable = Rectangle::new(
                    (new_geo.loc.x + inset_left, new_geo.loc.y + inset_top).into(),
                    (usable_w, usable_h).into(),
                );
                (usable, new_geo)
            } else {
                (new_geo, new_geo)
            };
            if out_state.engine.set_viewports(usable, full) {
                self.sync_output_workspace(&name, None, true);
            }
        } else {
            self.outputs.insert(
                name,
                OutputFlowState::new(new_geo, self.flow_config),
            );
        }
    }

    /// Replace a placeholder output with a real DRM output, preserving its `OutputFlowState`
    /// and any mapped window ownership.
    pub fn replace_output_name(
        &mut self,
        old_output: &Output,
        new_output: &Output,
        location: Point<i32, Logical>,
    ) {
        let old_name = old_output.name();
        let new_name = new_output.name();
        self.space.unmap_output(old_output);
        self.space.map_output(new_output, location);
        let new_geo = self
            .space
            .output_geometry(new_output)
            .unwrap_or_else(|| Rectangle::new(location, (1280, 800).into()));

        if old_name != new_name {
            if let Some(mut state) = self.outputs.remove(&old_name) {
                state.engine.set_viewport(new_geo);
                self.outputs.insert(new_name.clone(), state);
            } else {
                self.outputs
                    .entry(new_name.clone())
                    .or_insert_with(|| OutputFlowState::new(new_geo, self.flow_config));
            }
            for owner in self.window_output.values_mut() {
                if owner == &old_name {
                    *owner = new_name.clone();
                }
            }
            for closing in &mut self.closing_windows {
                if closing.output_name == old_name {
                    closing.output_name = new_name.clone();
                }
            }
            if self.active_output == old_name {
                self.active_output = new_name.clone();
            }
        } else if let Some(state) = self.outputs.get_mut(&new_name) {
            state.engine.set_viewport(new_geo);
        }
        self.sync_output_workspace(&new_name, None, true);
    }

    /// Switch the active Flow output without altering window ownership or other outputs' viewports.
    pub fn set_active_output(&mut self, output_name: &str) -> bool {
        if self.active_output == output_name || !self.outputs.contains_key(output_name) {
            return false;
        }
        let prev = std::mem::replace(&mut self.active_output, output_name.to_string());
        self.sync_output_workspace(&prev, None, false);
        self.sync_output_workspace(output_name, None, false);
        true
    }

    /// Set the active Flow viewport from `output`'s mapped logical geometry.
    pub fn set_viewport_for_output(&mut self, output: &Output) {
        if let Some(geom) = self.space.output_geometry(output) {
            let _ = self.set_viewport_for_output_with_fullscreen(&output.name(), geom, geom);
        }
    }

    /// Return the mapped output whose logical bounding box contains `point`.
    pub fn output_for_point(&self, point: Point<f64, Logical>) -> Option<Output> {
        self.space
            .outputs()
            .find(|out| {
                self.space
                    .output_geometry(out)
                    .is_some_and(|geo| geo.to_f64().contains(point))
            })
            .cloned()
    }

    /// Remove an output from layout space.
    pub fn unmap_output(&mut self, output: &Output) {
        self.space.unmap_output(output);
        if self.outputs.len() > 1 {
            self.outputs.remove(&output.name());
        }
    }

    /// Disconnect `removed`, rescuing all windows across every workspace on `removed`
    /// onto `fallback_output` (preserving workspace indices where possible). Returns rescued IDs.
    pub fn unmap_output_and_rescue(
        &mut self,
        removed: &Output,
        fallback_output: Option<&Output>,
    ) -> Vec<ObjectId> {
        let removed_name = removed.name();
        self.space.unmap_output(removed);
        self.closing_windows
            .retain(|c| c.output_name != removed_name);

        let fallback_name = fallback_output
            .map(Output::name)
            .filter(|name| name != &removed_name && self.outputs.contains_key(name))
            .or_else(|| {
                self.outputs
                    .keys()
                    .find(|name| *name != &removed_name)
                    .cloned()
            });

        let Some(target_name) = fallback_name else {
            return Vec::new();
        };

        let mut rescued_ids = Vec::new();
        if let Some(mut removed_state) = self.outputs.remove(&removed_name) {
            let rescued = removed_state.engine.take_all_windows_for_rescue();
            if let Some(target_state) = self.outputs.get_mut(&target_name) {
                let target_ws_count = target_state.engine.workspace_count();
                for (ws_idx, id, extracted) in rescued {
                    let dst_ws = (ws_idx < target_ws_count).then_some(ws_idx);
                    self.window_output.insert(id.clone(), target_name.clone());
                    self.window_anims.remove(&id);
                    target_state.engine.insert_extracted_window(id.clone(), extracted, dst_ws);
                    rescued_ids.push(id);
                }
            }
        }
        if self.active_output == removed_name {
            self.active_output = target_name.clone();
        }
        self.sync_output_workspace(&target_name, None, true);
        rescued_ids
    }

    /// Query the logical bounding box of a mapped output.
    pub fn output_geometry(&self, output: &Output) -> Option<Rectangle<i32, Logical>> {
        self.space.output_geometry(output)
    }

    /// Update the active output's logical viewport and re-sync its windows if changed.
    pub fn set_viewport(&mut self, viewport: Rectangle<i32, Logical>) -> bool {
        let active = self.active_output.clone();
        self.set_viewport_for_output_with_fullscreen(&active, viewport, viewport)
    }

    /// Update usable (non-exclusive) and full output viewports on the active output.
    pub fn set_viewport_with_fullscreen(
        &mut self,
        usable: Rectangle<i32, Logical>,
        fullscreen: Rectangle<i32, Logical>,
    ) -> bool {
        let active = self.active_output.clone();
        self.set_viewport_for_output_with_fullscreen(&active, usable, fullscreen)
    }

    /// Update usable (non-exclusive) and full output viewports for a specific output.
    pub fn set_viewport_for_output_with_fullscreen(
        &mut self,
        output_name: &str,
        usable: Rectangle<i32, Logical>,
        fullscreen: Rectangle<i32, Logical>,
    ) -> bool {
        let Some(out_state) = self.outputs.get_mut(output_name) else {
            return false;
        };
        if !out_state.engine.set_viewports(usable, fullscreen) {
            return false;
        }
        self.sync_output_workspace(output_name, None, true);
        true
    }

    /// Whether the active output's active workspace currently shows a fullscreen window.
    pub fn has_active_fullscreen(&self) -> bool {
        self.active_flow().engine.has_active_fullscreen()
    }

    /// Whether `output`'s active workspace currently shows a fullscreen window.
    pub fn has_active_fullscreen_on(&self, output: &Output) -> bool {
        self.has_active_fullscreen_on_name(&output.name())
    }

    /// Whether `output_name`'s active workspace currently shows a fullscreen window.
    pub fn has_active_fullscreen_on_name(&self, output_name: &str) -> bool {
        self.outputs
            .get(output_name)
            .is_some_and(|s| s.engine.has_active_fullscreen())
    }

    /// Active output's currently focused window, if any.
    pub fn active_focused_window(&self) -> Option<Window> {
        let id = self.active_flow().engine.active_focused()?;
        self.windows.get(&id).cloned()
    }

    /// Focused window on a named output's active workspace, if any.
    pub fn active_focused_window_on(&self, output_name: &str) -> Option<Window> {
        let id = self.outputs.get(output_name)?.engine.active_focused()?;
        self.windows.get(&id).cloned()
    }

    /// Mapped window counts per workspace (`0..workspace_count`) on the active output.
    pub fn workspace_window_counts(&self) -> Vec<usize> {
        self.active_flow().engine.workspace_window_counts()
    }

    /// Mapped window counts per workspace on `output_name`.
    pub fn workspace_window_counts_for_output(&self, output_name: &str) -> Vec<usize> {
        self.outputs
            .get(output_name)
            .map(|s| s.engine.workspace_window_counts())
            .unwrap_or_else(|| vec![0; DEFAULT_WORKSPACE_COUNT])
    }

    /// Active workspace zero-based index on `output_name`.
    pub fn active_workspace_index_for_output(&self, output_name: &str) -> usize {
        self.outputs
            .get(output_name)
            .map_or(0, |s| s.engine.active_workspace_index())
    }

    /// Owning output name for `window`, if tracked.
    pub fn output_name_for_window(&self, window: &Window) -> Option<&str> {
        let id = window.wl_surface()?.id();
        self.window_output.get(&id).map(String::as_str)
    }

    /// Owning output's mapped logical geometry for `window`, if available.
    pub fn output_geometry_for_window(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let out_name = self.output_name_for_window(window)?;
        let out = self.space.outputs().find(|o| o.name() == out_name)?.clone();
        self.space.output_geometry(&out)
    }

    /// Collect descriptors for all mapped windows across all outputs and workspaces.
    pub fn all_window_descriptors(&self) -> Vec<WindowDescriptor> {
        let mut names: Vec<String> = self.outputs.keys().cloned().collect();
        names.sort();
        let mut out = Vec::new();
        for name in names {
            let Some(out_state) = self.outputs.get(&name) else {
                continue;
            };
            let is_active_out = name == self.active_output;
            for (workspace, id, layer, local_focused) in out_state.engine.all_window_entries() {
                if let Some(window) = self.windows.get(&id) {
                    out.push(self.build_window_descriptor(
                        &name,
                        workspace,
                        &id,
                        layer,
                        local_focused && is_active_out,
                        window,
                    ));
                }
            }
        }
        out
    }

    fn build_window_descriptor(
        &self,
        output_name: &str,
        workspace: usize,
        id: &ObjectId,
        layer: WindowLayer,
        focused: bool,
        window: &Window,
    ) -> WindowDescriptor {
        let (title, app_id) = window_title_and_app_id(window);
        let rect = self
            .window_visual_rect(window)
            .or_else(|| self.space.element_geometry(window))
            .unwrap_or_else(|| Rectangle::new((0, 0).into(), (0, 0).into()));
        WindowDescriptor {
            id: format!("{id:?}"),
            title,
            app_id,
            output: output_name.to_string(),
            workspace,
            focused,
            floating: layer == WindowLayer::Floating,
            maximized: layer == WindowLayer::Maximized,
            fullscreen: layer == WindowLayer::Fullscreen,
            x: rect.loc.x,
            y: rect.loc.y,
            w: rect.size.w,
            h: rect.size.h,
        }
    }

    /// Map a newly created window as a Flow column on `output`'s active workspace,
    /// configure its initial tiled geometry, and return `true` if newly inserted.
    pub fn map_window_initial(&mut self, window: Window, output: &Output) -> bool {
        let Some(surface) = window.wl_surface() else {
            return false;
        };
        let id = surface.id();
        if self.windows.contains_key(&id) {
            return false;
        }

        let target_name = if self.outputs.contains_key(&output.name()) {
            output.name()
        } else {
            self.active_output.clone()
        };
        self.windows.insert(id.clone(), window);
        self.window_output.insert(id.clone(), target_name.clone());
        if let Some(out_state) = self.outputs.get_mut(&target_name) {
            let prev_scroll = out_state.engine.active_scroll_offset();
            let prev_focused = out_state.engine.active_focused();
            self.pending_initial_placement
                .insert(id.clone(), (prev_scroll, prev_focused));
            out_state.engine.insert_window(id.clone());
        }
        self.sync_output_workspace(&target_name, Some(&id), false);
        true
    }

    /// Remove a destroyed window from its owning output's Flow engine, spawn a closing animation
    /// from its last captured GPU snapshot when visible on that output's active workspace, and
    /// return the active output's currently focused window afterward.
    pub fn remove_window(&mut self, id: &ObjectId) -> Option<Window> {
        let owner_name = self
            .window_output
            .remove(id)
            .unwrap_or_else(|| self.active_output.clone());
        let snapshot = self.window_snapshots.remove(id);
        let anim = self.window_anims.remove(id);
        let border_elem = self.border_elements.remove(id);
        self.shown_windows.remove(id);
        self.auto_floating_natural.remove(id);
        self.auto_float_evaluated.remove(id);
        self.pending_initial_placement.remove(id);
        self.border_buffers.remove(id);

        if let Some(out_state) = self.outputs.get_mut(&owner_name) {
            let active_ws = out_state.engine.active_workspace_index();
            let win_ws = out_state.engine.workspace_of(id);
            let placement = out_state.engine.placement_for(id);
            let active_scroll = out_state.engine.active_scroll_offset();

            if win_ws == Some(active_ws)
                && let Some(snap) = snapshot
                && !snap.surfaces.is_empty()
            {
                let uses_camera = anim.as_ref().map_or(
                    placement
                        .as_ref()
                        .is_some_and(|p| p.layer == WindowLayer::Tiled),
                    |a| a.uses_camera,
                );
                let base_x = anim.as_ref().map_or_else(
                    || {
                        f64::from(
                            snap.visual_rect.loc.x + if uses_camera { active_scroll } else { 0 },
                        )
                    },
                    |a| {
                        if a.uses_camera == uses_camera {
                            a.x.value()
                        } else if uses_camera {
                            a.x.value() + f64::from(active_scroll)
                        } else {
                            a.x.value() - f64::from(active_scroll)
                        }
                    },
                );
                let base_y = anim
                    .as_ref()
                    .map_or_else(|| f64::from(snap.visual_rect.loc.y), |a| a.y.value());
                let mut progress = Spring::new_settled_unit(1.0, WINDOW_CLOSE_SPRING_OMEGA);
                progress.impulse_from(1.0, 0.0);
                let surfaces = snap
                    .surfaces
                    .into_iter()
                    .map(|cap| (Id::new(), cap))
                    .collect();
                self.closing_windows.push(ClosingWindow {
                    output_name: owner_name.clone(),
                    workspace: active_ws,
                    uses_camera,
                    base_x,
                    base_y,
                    size: snap.visual_rect.size,
                    corner_radius: snap.corner_radius,
                    border_thickness: snap.border_thickness,
                    border_color: snap.border_color,
                    border_elem,
                    surfaces,
                    progress,
                    generation: 1,
                });
                if self.last_anim_tick.is_none() {
                    self.last_anim_tick = Some(Instant::now());
                }
            }
            let _ = out_state.engine.remove_window(id);
        }

        if let Some(window) = self.windows.remove(id) {
            self.space.unmap_elem(&window);
        }
        self.sync_output_workspace(&owner_name, None, false);
        self.active_focused_window()
    }

    /// Prune any dead windows and re-sync Flow if anything changed. Returns
    /// `Some(new_focused)` if one or more dead windows were removed.
    pub fn refresh(&mut self) -> Option<Option<Window>> {
        let dead_ids: Vec<ObjectId> = self
            .windows
            .iter()
            .filter_map(|(id, window)| (!window.alive()).then_some(id.clone()))
            .collect();

        if dead_ids.is_empty() {
            self.space.refresh();
            return None;
        }

        let mut next_focus = None;
        for id in dead_ids {
            next_focus = self.remove_window(&id);
        }
        self.space.refresh();
        Some(next_focus)
    }

    /// Re-align centered tile geometry if a window committed a quantized cell size,
    /// trigger the unified centered pop-in spring when the client commits its first buffer,
    /// and return `true` if focus was restored from a transient compact overlay.
    pub fn on_window_commit(&mut self, window: &Window) -> bool {
        let Some(surface) = window.wl_surface() else {
            return false;
        };
        let id = surface.id();
        let Some(owner_name) = self.owner_name_for_id(&id) else {
            return false;
        };
        let geom = window.geometry();
        let geom_size = geom.size;
        let has_buffer = geom_size.w > 0 && geom_size.h > 0;
        let Some(out_state) = self.outputs.get_mut(&owner_name) else {
            return false;
        };
        let mut need_sync = false;

        if !self.auto_float_evaluated.contains(&id)
            && let Some(toplevel) = window.toplevel().cloned()
        {
            let (has_parent, app_id, min_size, max_size) = inspect_toplevel_dialog_hints(&toplevel);
            if should_auto_float_dialog(
                has_parent,
                &app_id,
                min_size,
                max_size,
                out_state.engine.viewport().size,
            ) {
                self.auto_float_evaluated.insert(id.clone());
                if !out_state.engine.is_floating(&id) {
                    let pending = self.pending_initial_placement.get(&id).cloned();
                    out_state.engine.ensure_floating_preserving(
                        &id,
                        None,
                        true,
                        pending.as_ref().map(|(scroll, _)| *scroll),
                        None,
                    );
                    if pending.is_some() {
                        out_state
                            .camera_x
                            .jump_to(f64::from(out_state.engine.active_scroll_offset()));
                    }
                    if !has_buffer {
                        self.auto_floating_natural.insert(id.clone());
                    }
                    need_sync = true;
                }
            } else if has_buffer {
                self.auto_float_evaluated.insert(id.clone());
                self.pending_initial_placement.remove(&id);
            }
        }

        if need_sync {
            self.sync_output_workspace(&owner_name, None, true);
        }

        let mut focus_restored = false;
        let Some(out_state) = self.outputs.get_mut(&owner_name) else {
            return false;
        };
        let is_active_out = owner_name == self.active_output;
        let needs_center_natural = has_buffer
            && (self.auto_floating_natural.remove(&id)
                || (self.auto_float_evaluated.contains(&id)
                    && out_state
                        .engine
                        .placement_for(&id)
                        .is_some_and(|p| p.layer == WindowLayer::Floating)
                    && self.window_anims.get(&id).is_some_and(|a| !a.has_shown)));

        if needs_center_natural {
            let vp = out_state.engine.viewport();
            let max_w = (vp.size.w - 32).max(48);
            let max_h = (vp.size.h - 32).max(28);
            let w = geom_size.w.clamp(48, max_w);
            let h = geom_size.h.clamp(28, max_h);
            let chrome_hints = floating_chrome_hints(window);
            let is_compact_overlay = h <= COMPACT_FLOATING_OVERLAY_MAX_H
                || (!chrome_hints.has_xdg_decoration
                    && !chrome_hints.has_opaque_region
                    && !chrome_hints.has_title
                    && w <= FRAMELESS_TRANSLUCENT_HUD_MAX_W
                    && h <= FRAMELESS_TRANSLUCENT_HUD_MAX_H);
            let x = vp.loc.x + (vp.size.w - w) / 2;
            let y = if w >= WIDE_FLOATING_TOOLBAR_MIN_W && h <= COMPACT_FLOATING_OVERLAY_MAX_H {
                vp.loc.y + 16
            } else if h <= 96 {
                (vp.loc.y + vp.size.h - h - 84).max(vp.loc.y + 16)
            } else {
                vp.loc.y + (vp.size.h - h) / 2
            };
            out_state
                .engine
                .set_floating_rect(&id, Rectangle::new((x, y).into(), (w, h).into()));

            if is_compact_overlay
                && let Some((prev_scroll, prev_focus)) = self.pending_initial_placement.remove(&id)
                && let Some(prev_id) = prev_focus
                && prev_id != id
                && out_state.engine.active_focused().as_ref() == Some(&id)
                && out_state.engine.focus_window(&prev_id)
            {
                out_state.engine.set_active_scroll_offset(prev_scroll);
                out_state
                    .camera_x
                    .jump_to(f64::from(out_state.engine.active_scroll_offset()));
                focus_restored = true;
            }

            if let Some(toplevel) = window.toplevel().cloned()
                && let Some(placement) = out_state.engine.placement_for(&id)
            {
                configure_toplevel_for_placement(
                    &toplevel,
                    &placement,
                    vp.size,
                    false,
                    is_active_out,
                );
            }
        }

        if focus_restored {
            self.sync_output_workspace(&owner_name, None, true);
        }

        let Some(out_state) = self.outputs.get_mut(&owner_name) else {
            return focus_restored;
        };
        let active_scroll = out_state.engine.active_scroll_offset();

        if let Some(placement) = out_state.engine.placement_for(&id) {
            if has_buffer && let Some(anim) = self.window_anims.get_mut(&id) {
                if !anim.has_shown {
                    anim.has_shown = true;
                    self.shown_windows.insert(id.clone());
                    self.pending_initial_placement.remove(&id);
                    let target_x = if anim.uses_camera {
                        f64::from(placement.rect.loc.x + active_scroll)
                    } else {
                        f64::from(placement.rect.loc.x)
                    };
                    let target_y = f64::from(placement.rect.loc.y);
                    anim.x.jump_to(target_x);
                    anim.y.jump_to(target_y);
                    anim.open_progress.impulse_from(0.0, 1.0);
                    anim.open_generation = anim.open_generation.wrapping_add(1).max(1);
                    if self.last_anim_tick.is_none() {
                        self.last_anim_tick = Some(Instant::now());
                    }
                    tracing::debug!(
                        output = %owner_name,
                        placement_w = placement.rect.size.w,
                        placement_h = placement.rect.size.h,
                        committed_w = geom_size.w,
                        committed_h = geom_size.h,
                        layer = ?placement.layer,
                        "Revealed mapped window on initial buffer commit"
                    );
                }

                let target = placement.rect.size;
                if placement.layer == WindowLayer::Tiled
                    && let Some(toplevel) = window.toplevel().cloned()
                {
                    let current_size = toplevel.current_state().size;
                    match anim.csd_geom_nudge {
                        CsdGeomNudge::Idle => {
                            if (geom.loc.x > 0 || geom.loc.y > 0)
                                && geom.size != target
                                && current_size == Some(target)
                                && target.w > 1
                            {
                                anim.csd_geom_nudge = CsdGeomNudge::Pulsed { target };
                                let pulse_size: Size<i32, Logical> =
                                    (target.w - 1, target.h).into();
                                toplevel.with_pending_state(|state| {
                                    state.size = Some(pulse_size);
                                });
                                toplevel.send_pending_configure();
                                tracing::debug!(
                                    ?geom,
                                    ?target,
                                    ?pulse_size,
                                    "Sent one-shot tiled CSD geometry configure nudge"
                                );
                            }
                        }
                        CsdGeomNudge::Pulsed {
                            target: pulsed_target,
                        } => {
                            let pulse_size: Size<i32, Logical> =
                                (pulsed_target.w - 1, pulsed_target.h).into();
                            if target != pulsed_target {
                                anim.csd_geom_nudge = CsdGeomNudge::Done;
                            } else if current_size == Some(pulse_size)
                                || geom.size == pulse_size
                                || geom.size == target
                            {
                                anim.csd_geom_nudge = CsdGeomNudge::Done;
                                toplevel.with_pending_state(|state| {
                                    state.size = Some(target);
                                });
                                toplevel.send_pending_configure();
                                tracing::debug!(
                                    ?geom,
                                    ?target,
                                    "Restored exact tiled target size after CSD geometry nudge"
                                );
                            }
                        }
                        CsdGeomNudge::Done => {}
                    }
                }
            }
            let effective = compute_animated_visual_rect(
                &placement,
                window,
                self.window_anims.get(&id),
                &out_state.camera_x,
                &out_state.workspace_slide_y,
            );
            let out_geo = self
                .space
                .outputs()
                .find(|o| o.name() == owner_name)
                .and_then(|o| self.space.output_geometry(o));
            let visible_on_owner = placement.layer != WindowLayer::Tiled
                || out_geo.is_none_or(|geo| geo.overlaps(effective));
            if visible_on_owner {
                if self.space.element_location(window) != Some(effective.loc) {
                    self.space.map_element(window.clone(), effective.loc, false);
                }
            } else {
                self.space.unmap_elem(window);
            }
        }
        focus_restored
    }

    /// Advance all active spring animations by elapsed wall-clock time `now`.
    /// Returns `true` if any animated state changed during this tick.
    pub fn tick_animations(&mut self, now: Instant) -> bool {
        let dt = match self.last_anim_tick.replace(now) {
            Some(prev) => now.saturating_duration_since(prev).as_secs_f64(),
            None => 0.0,
        };

        let mut changed = false;
        for out_state in self.outputs.values_mut() {
            changed |= out_state.camera_x.tick(dt);
            if out_state.workspace_slide_y.tick(dt) {
                changed = true;
                for out_win in &mut out_state.outgoing_ws_windows {
                    out_win.generation = out_win.generation.wrapping_add(1).max(1);
                }
            }
            if !out_state.workspace_slide_y.is_active()
                && !out_state.outgoing_ws_windows.is_empty()
            {
                out_state.outgoing_ws_windows.clear();
                changed = true;
            }
        }
        for anim in self.window_anims.values_mut() {
            changed |= anim.x.tick(dt);
            changed |= anim.y.tick(dt);
            if anim.open_progress.tick(dt) {
                anim.open_generation = anim.open_generation.wrapping_add(1).max(1);
                changed = true;
            }
        }
        for closing in &mut self.closing_windows {
            if closing.progress.tick(dt) {
                closing.generation = closing.generation.wrapping_add(1).max(1);
                changed = true;
            }
        }
        let had_closing = !self.closing_windows.is_empty();
        self.closing_windows.retain(|c| c.progress.is_active());
        if had_closing && self.closing_windows.is_empty() {
            changed = true;
        }

        if !self.has_active_animations() {
            self.last_anim_tick = None;
        }

        if changed {
            self.apply_animated_space_locations();
        }
        changed
    }

    /// Whether `window` has already committed its first buffer and completed initial reveal.
    pub fn window_has_shown(&self, window: &Window) -> bool {
        window
            .wl_surface()
            .is_some_and(|surface| self.shown_windows.contains(&surface.id()))
    }

    /// Whether any camera, workspace, or window open/close spring is currently in motion.
    pub fn has_active_animations(&self) -> bool {
        self.outputs
            .values()
            .any(OutputFlowState::has_active_animations)
            || self.window_anims.values().any(WindowAnim::is_active)
            || !self.closing_windows.is_empty()
    }

    /// Whether `output` has active `Top`/`Overlay` shell surfaces eligible for backdrop blur.
    pub fn has_blur_layer_surfaces(&self, output: &Output) -> bool {
        if self.session_locked || self.has_active_fullscreen_on(output) {
            return false;
        }
        let map = layer_map_for_output(output);
        map.layers_on(WlrLayer::Top).next().is_some()
            || map.layers_on(WlrLayer::Overlay).next().is_some()
    }

    /// Whether `output` currently shows non-fullscreen windows that can
    /// receive real-time translucent backdrop blur over wallpaper/bottom layers.
    pub fn has_non_fullscreen_windows_on(&self, output: &Output) -> bool {
        let name = output.name();
        if self.session_locked || self.has_active_fullscreen_on_name(&name) {
            return false;
        }
        let has_own = self.outputs.get(&name).is_some_and(|s| {
            !s.engine.compute_active_placements().is_empty() || !s.outgoing_ws_windows.is_empty()
        });
        let has_closing = self
            .closing_windows
            .iter()
            .any(|c| c.output_name == name);
        if has_own || has_closing {
            return true;
        }
        let Some(output_geo) = self.output_geometry(output) else {
            return false;
        };
        self.outputs.iter().any(|(other_name, other_state)| {
            other_name != &name
                && !other_state.engine.has_active_fullscreen()
                && other_state.engine.compute_active_placements().iter().any(|p| {
                    p.layer == WindowLayer::Floating && output_geo.overlaps(p.rect)
                })
        })
    }

    /// Whether the active output currently shows non-fullscreen windows.
    pub fn has_non_fullscreen_windows(&self) -> bool {
        let name = &self.active_output;
        if self.session_locked || self.has_active_fullscreen_on_name(name) {
            return false;
        }
        self.outputs.get(name).is_some_and(|s| {
            !s.engine.compute_active_placements().is_empty() || !s.outgoing_ws_windows.is_empty()
        }) || self.closing_windows.iter().any(|c| &c.output_name == name)
    }

    /// Whether `output` needs the Dual-Kawase backdrop blur pipeline (for shell layers
    /// and/or translucent XDG windows).
    pub fn has_blur_surfaces(&self, output: &Output) -> bool {
        self.has_blur_layer_surfaces(output) || self.has_non_fullscreen_windows_on(output)
    }

    /// Build front-to-back wallpaper/bottom layer elements (`Bottom` + `Background` layers).
    pub fn render_wallpaper_elements(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        scale: Scale<f64>,
    ) -> Vec<VeyraRenderElement> {
        if self.session_locked {
            return Vec::new();
        }
        let (bottom_layers, bg_layers) = {
            let map = layer_map_for_output(output);
            (
                collect_layer_band(&map, WlrLayer::Bottom),
                collect_layer_band(&map, WlrLayer::Background),
            )
        };
        let mut elements = Vec::new();
        push_plain_layers(renderer, bottom_layers, scale, &mut elements);
        push_plain_layers(renderer, bg_layers, scale, &mut elements);
        elements
    }

    /// Build front-to-back non-fullscreen Flow window elements strictly for `output`
    /// (plus cross-output overlapping floating windows), preventing tiled column bleed.
    #[allow(clippy::too_many_arguments)]
    pub fn render_window_layer_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        scale: Scale<f64>,
        effects: Option<&VeyraEffectPipeline>,
        blur_windows: bool,
        blur_ignore_alpha: f32,
        target_physical_size: Size<i32, Physical>,
    ) -> Vec<VeyraRenderElement> {
        if self.session_locked {
            return Vec::new();
        }
        let out_name = output.name();
        let output_geo = self
            .output_geometry(output)
            .unwrap_or_else(|| self.viewport_for_output_name(&out_name).unwrap_or_else(|| self.viewport()));
        let is_active_out = out_name == self.active_output;
        let window_blur = blur_windows.then_some((blur_ignore_alpha, target_physical_size));
        let mut elements = Vec::new();

        // Cross-output floating windows overlapping this output's logical area.
        let mut foreign_floats: Vec<(String, WindowPlacement<ObjectId>)> = Vec::new();
        for (other_name, other_state) in &self.outputs {
            if other_name == &out_name || other_state.engine.has_active_fullscreen() {
                continue;
            }
            for placement in other_state.engine.compute_active_placements() {
                if placement.layer == WindowLayer::Floating {
                    foreign_floats.push((other_name.clone(), placement));
                }
            }
        }

        if let Some(out_state) = self.outputs.get_mut(&out_name) {
            let placements = out_state.engine.compute_active_placements();
            let active_ws = out_state.engine.active_workspace_index();

            push_closing_windows(
                &out_name,
                active_ws,
                true,
                &mut self.closing_windows,
                output_geo,
                scale,
                &out_state.camera_x,
                &out_state.workspace_slide_y,
                effects,
                &mut elements,
            );
            push_window_placements(
                renderer,
                false,
                true,
                is_active_out,
                &placements,
                output_geo,
                scale,
                self.corner_radius_logical,
                self.focused_border_color,
                self.unfocused_border_color,
                &self.windows,
                &mut self.border_buffers,
                &mut self.border_elements,
                &mut self.window_snapshots,
                &self.window_anims,
                &out_state.camera_x,
                &out_state.workspace_slide_y,
                effects,
                window_blur,
                &mut elements,
            );
            push_outgoing_workspace_windows(
                false,
                &mut out_state.outgoing_ws_windows,
                output_geo,
                scale,
                &out_state.workspace_slide_y,
                out_state.outgoing_ws_slide_start,
                effects,
                &mut elements,
            );
            push_closing_windows(
                &out_name,
                active_ws,
                false,
                &mut self.closing_windows,
                output_geo,
                scale,
                &out_state.camera_x,
                &out_state.workspace_slide_y,
                effects,
                &mut elements,
            );
        }

        for (other_name, placement) in foreign_floats {
            if let Some(other_state) = self.outputs.get(&other_name) {
                let is_other_active = other_name == self.active_output;
                push_window_placements(
                    renderer,
                    false,
                    false,
                    is_other_active,
                    std::slice::from_ref(&placement),
                    output_geo,
                    scale,
                    self.corner_radius_logical,
                    self.focused_border_color,
                    self.unfocused_border_color,
                    &self.windows,
                    &mut self.border_buffers,
                    &mut self.border_elements,
                    &mut self.window_snapshots,
                    &self.window_anims,
                    &other_state.camera_x,
                    &other_state.workspace_slide_y,
                    effects,
                    window_blur,
                    &mut elements,
                );
            }
        }

        elements
    }

    /// Build front-to-back scene elements below the shell frosted-glass boundary
    /// (`Flow` non-fullscreen windows + `Bottom` layers + `Background` layers).
    pub fn render_below_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        scale: Scale<f64>,
        effects: Option<&VeyraEffectPipeline>,
    ) -> Vec<VeyraRenderElement> {
        if self.session_locked {
            return Vec::new();
        }
        let mut elements = self.render_window_layer_elements(
            renderer,
            output,
            scale,
            effects,
            false,
            0.0,
            Size::from((0, 0)),
        );
        elements.extend(self.render_wallpaper_elements(renderer, output, scale));
        elements
    }

    /// Build front-to-back scene elements above the shell frosted-glass boundary
    /// (`Overlay` layers + `Fullscreen` windows + `Top` layers).
    #[allow(clippy::too_many_arguments)]
    pub fn render_above_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        scale: Scale<f64>,
        effects: Option<&VeyraEffectPipeline>,
        blur_enabled: bool,
        blur_ignore_alpha: f32,
        output_physical_size: Size<i32, Physical>,
    ) -> Vec<VeyraRenderElement> {
        let out_name = output.name();
        let output_geo = self
            .output_geometry(output)
            .unwrap_or_else(|| self.viewport_for_output_name(&out_name).unwrap_or_else(|| self.viewport()));

        if self.session_locked {
            let mut elements = Vec::new();
            if let Some(lock_surf) = self.lock_surfaces.get(&out_name).filter(|s| s.alive()) {
                elements.extend(render_elements_from_surface_tree::<
                    GlesRenderer,
                    VeyraRenderElement,
                >(
                    renderer,
                    lock_surf.wl_surface(),
                    (0, 0),
                    scale,
                    1.0,
                    Kind::Unspecified,
                ));
            }
            self.lock_bg_buffer.resize(output_geo.size);
            elements.push(VeyraRenderElement::Solid(
                SolidColorRenderElement::from_buffer(
                    &self.lock_bg_buffer,
                    (0, 0),
                    scale,
                    1.0,
                    Kind::Unspecified,
                ),
            ));
            return elements;
        }

        self.ime_popups.retain(ImePopupSurface::alive);

        let (overlay_layers, top_layers) = {
            let map = layer_map_for_output(output);
            (
                collect_layer_band(&map, WlrLayer::Overlay),
                collect_layer_band(&map, WlrLayer::Top),
            )
        };

        let is_active_out = out_name == self.active_output;
        let allow_frosted = blur_enabled && !self.has_active_fullscreen_on_name(&out_name);
        let mut elements = Vec::new();
        for popup in &self.ime_popups {
            if !ime_popup_belongs_to_output(popup, &out_name, output_geo, &self.active_output) {
                continue;
            }
            let local_logical = ime_popup_local_origin(popup, output_geo);
            elements.extend(render_elements_from_surface_tree::<
                GlesRenderer,
                VeyraRenderElement,
            >(
                renderer,
                popup.wl_surface(),
                local_logical.to_physical_precise_round(scale),
                scale,
                1.0,
                Kind::Unspecified,
            ));
        }
        push_layer_band_with_blur(
            renderer,
            overlay_layers,
            scale,
            effects,
            allow_frosted,
            blur_ignore_alpha,
            output_physical_size,
            &mut elements,
        );
        if let Some(out_state) = self.outputs.get_mut(&out_name) {
            let placements = out_state.engine.compute_active_placements();
            push_window_placements(
                renderer,
                true,
                true,
                is_active_out,
                &placements,
                output_geo,
                scale,
                self.corner_radius_logical,
                self.focused_border_color,
                self.unfocused_border_color,
                &self.windows,
                &mut self.border_buffers,
                &mut self.border_elements,
                &mut self.window_snapshots,
                &self.window_anims,
                &out_state.camera_x,
                &out_state.workspace_slide_y,
                effects,
                None,
                &mut elements,
            );
            push_outgoing_workspace_windows(
                true,
                &mut out_state.outgoing_ws_windows,
                output_geo,
                scale,
                &out_state.workspace_slide_y,
                out_state.outgoing_ws_slide_start,
                effects,
                &mut elements,
            );
        }
        push_layer_band_with_blur(
            renderer,
            top_layers,
            scale,
            effects,
            allow_frosted,
            blur_ignore_alpha,
            output_physical_size,
            &mut elements,
        );
        elements
    }

    /// Build front-to-back render elements for `output` at `scale`, interleaving
    /// `zwlr_layer_shell_v1` layers (`Overlay`, `Top`, `Bottom`, `Background`) with
    /// Flow windows/popups and crisp compositor focus borders.
    pub fn render_elements(
        &mut self,
        renderer: &mut GlesRenderer,
        output: &Output,
        scale: Scale<f64>,
        effects: Option<&VeyraEffectPipeline>,
    ) -> Vec<VeyraRenderElement> {
        let phys_zero = Size::from((0, 0));
        let mut elements =
            self.render_above_elements(renderer, output, scale, effects, false, 0.45, phys_zero);
        elements.extend(self.render_below_elements(renderer, output, scale, effects));
        elements
    }

    /// Focus `window` (switching active output and its workspace if needed) and re-sync.
    pub fn focus_window(&mut self, window: &Window) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let id = surface.id();
        let owner_name = self
            .owner_name_for_id(&id)
            .unwrap_or_else(|| self.active_output.clone());
        let prev_active = self.active_output.clone();
        self.active_output = owner_name.clone();

        let switched_to = if let Some(out_state) = self.outputs.get_mut(&owner_name) {
            let old_ws = out_state.engine.active_workspace_index();
            let mut switched = None;
            if let Some(ws_idx) = out_state.engine.workspace_of(&id)
                && ws_idx != old_ws
            {
                capture_outgoing_for_output(
                    out_state,
                    &self.windows,
                    &self.window_snapshots,
                    &self.window_anims,
                    None,
                );
                out_state.engine.switch_workspace(ws_idx);
                switched = Some((old_ws, ws_idx));
            }
            out_state.engine.focus_window(&id);
            switched
        } else {
            None
        };

        if prev_active != owner_name {
            self.sync_output_workspace(&prev_active, None, false);
        }
        if let Some((from_ws, to_ws)) = switched_to {
            self.trigger_workspace_transition_for_output(&owner_name, from_ws, to_ws);
        } else {
            self.sync_output_workspace(&owner_name, None, false);
        }
    }

    /// Move focus spatially (`Left`/`Right`/`Up`/`Down`) on the active output.
    pub fn focus_direction(&mut self, dir: FocusDirection) -> Option<Window> {
        let active = self.active_output.clone();
        let next_id = self.outputs.get_mut(&active)?.engine.focus_direction(dir)?;
        self.sync_output_workspace(&active, None, false);
        self.windows.get(&next_id).cloned()
    }

    /// Move the focused tiled column left (`-1`) or right (`+1`) on the active output.
    pub fn move_column(&mut self, delta: i32) -> bool {
        let active = self.active_output.clone();
        let moved = self
            .outputs
            .get_mut(&active)
            .is_some_and(|s| s.engine.move_column(delta));
        if moved {
            self.sync_output_workspace(&active, None, false);
            true
        } else {
            false
        }
    }

    /// Cycle the focused tiled column's width preset on the active output.
    pub fn cycle_column_width(&mut self) -> Option<ColumnWidthPreset> {
        let active = self.active_output.clone();
        let preset = self
            .outputs
            .get_mut(&active)?
            .engine
            .cycle_column_width()?;
        self.sync_output_workspace(&active, None, false);
        Some(preset)
    }

    /// Stack the focused column into its left neighbor or expel back to a column on the active output.
    pub fn toggle_stack_with_left(&mut self) -> bool {
        let active = self.active_output.clone();
        let changed = self
            .outputs
            .get_mut(&active)
            .is_some_and(|s| s.engine.toggle_stack_with_left());
        if changed {
            self.sync_output_workspace(&active, None, false);
            true
        } else {
            false
        }
    }

    /// Toggle `window` between tiled Flow column and floating layer on its owning output.
    pub fn toggle_floating(&mut self, window: &Window) -> Option<bool> {
        let id = window.wl_surface()?.id();
        let owner_name = self.owner_name_for_id(&id)?;
        let out_state = self.outputs.get_mut(&owner_name)?;
        let was_floating = out_state.engine.is_floating(&id);
        self.auto_floating_natural.remove(&id);
        self.auto_float_evaluated.insert(id.clone());
        let now_floating = out_state.engine.toggle_floating(&id)?;
        if !was_floating && now_floating {
            let (_, app_id) = window_title_and_app_id(window);
            if app_id.eq_ignore_ascii_case("org.veyra.Files") {
                let usable = out_state.engine.viewport();
                let tiled_size = out_state
                    .engine
                    .placement_for(&id)
                    .map(|p| p.rect.size)
                    .filter(|s| s.w > 0 && s.h > 0)
                    .unwrap_or(usable.size);
                let compact = compact_files_floating_rect(tiled_size, usable);
                out_state.engine.set_floating_rect(&id, compact);
            }
        }
        self.sync_output_workspace(&owner_name, None, false);
        Some(now_floating)
    }

    /// Effective placement layer (`Tiled`, `Floating`, `Maximized`, `Fullscreen`) for `window`.
    pub fn window_layer(&self, window: &Window) -> Option<WindowLayer> {
        let id = window.wl_surface()?.id();
        let owner = self.window_output.get(&id)?;
        self.outputs.get(owner)?.engine.placement_for(&id).map(|p| p.layer)
    }

    /// Linearly resize the tiled column owning `window` to `width_px` logical pixels
    /// without converting it to floating.
    pub fn resize_tiled_column_width(
        &mut self,
        window: &Window,
        width_px: i32,
        anchor_right_edge: bool,
    ) -> Option<i32> {
        let id = window.wl_surface()?.id();
        let owner = self.owner_name_for_id(&id)?;
        let applied = self
            .outputs
            .get_mut(&owner)?
            .engine
            .set_tiled_column_width_px(&id, width_px, anchor_right_edge)?;
        self.sync_output_workspace(&owner, None, true);
        Some(applied)
    }

    /// Move a floating window to `new_visual_loc` without re-configuring or spring lag.
    pub fn move_floating_window(&mut self, window: &Window, new_visual_loc: Point<i32, Logical>) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let id = surface.id();
        let Some(owner) = self.owner_name_for_id(&id) else {
            return;
        };
        if self
            .outputs
            .get_mut(&owner)
            .is_some_and(|s| s.engine.set_floating_location(&id, new_visual_loc))
        {
            if let Some(anim) = self.window_anims.get_mut(&id) {
                anim.uses_camera = false;
                anim.x.jump_to(f64::from(new_visual_loc.x));
                anim.y.jump_to(f64::from(new_visual_loc.y));
            }
            self.space
                .map_element(window.clone(), new_visual_loc, false);
        }
    }

    /// Transfer a dragged floating window into `target_output`'s active workspace at `visual_loc`
    /// and make `target_output` active without disturbing window size or position.
    pub fn transfer_floating_window_to_output(
        &mut self,
        window: &Window,
        target_output: &str,
        visual_loc: Point<i32, Logical>,
    ) -> bool {
        let Some(surface) = window.wl_surface() else {
            return false;
        };
        let id = surface.id();
        let Some(old_owner) = self.owner_name_for_id(&id) else {
            return false;
        };
        if old_owner == target_output || !self.outputs.contains_key(target_output) {
            return false;
        }
        let current_size = self
            .window_visual_rect(window)
            .map(|r| r.size)
            .filter(|s| s.w > 0 && s.h > 0)
            .unwrap_or_else(|| window.geometry().size);
        let Some(src_state) = self.outputs.get_mut(&old_owner) else {
            return false;
        };
        if src_state.engine.extract_window(&id).is_none() {
            return false;
        }
        let next_rect = Rectangle::new(visual_loc, current_size);
        if let Some(dst_state) = self.outputs.get_mut(target_output) {
            dst_state.engine.insert_floating_window_at(id.clone(), next_rect);
        }
        self.window_output.insert(id.clone(), target_output.to_string());
        if let Some(anim) = self.window_anims.get_mut(&id) {
            anim.uses_camera = false;
            anim.x.jump_to(f64::from(visual_loc.x));
            anim.y.jump_to(f64::from(visual_loc.y));
        }
        self.active_output = target_output.to_string();
        self.sync_output_workspace(&old_owner, None, false);
        self.sync_output_workspace(target_output, None, true);
        self.space.map_element(window.clone(), visual_loc, false);
        self.space.raise_element(window, false);
        true
    }

    /// Update a floating window's stored rectangle after a client-committed resize.
    pub fn update_floating_rect(&mut self, window: &Window, visual_rect: Rectangle<i32, Logical>) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let id = surface.id();
        let Some(owner) = self.owner_name_for_id(&id) else {
            return;
        };
        if self
            .outputs
            .get_mut(&owner)
            .is_some_and(|s| s.engine.set_floating_rect(&id, visual_rect))
        {
            if let Some(anim) = self.window_anims.get_mut(&id) {
                anim.uses_camera = false;
                anim.x.jump_to(f64::from(visual_rect.loc.x));
                anim.y.jump_to(f64::from(visual_rect.loc.y));
            }
            self.space
                .map_element(window.clone(), visual_rect.loc, false);
        }
    }

    /// Set or clear maximized state on `window`.
    pub fn set_window_maximized(&mut self, window: &Window, maximize: bool) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let id = surface.id();
        let Some(owner) = self.owner_name_for_id(&id) else {
            return;
        };
        if self
            .outputs
            .get_mut(&owner)
            .is_some_and(|s| s.engine.set_maximized(&id, maximize))
        {
            self.sync_output_workspace(&owner, None, false);
        }
    }

    /// Toggle maximized state on `window`.
    pub fn toggle_maximize_window(&mut self, window: &Window) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let id = surface.id();
        let Some(owner) = self.owner_name_for_id(&id) else {
            return;
        };
        let changed = self.outputs.get_mut(&owner).is_some_and(|s| {
            let next = !s.engine.is_maximized(&id);
            s.engine.set_maximized(&id, next)
        });
        if changed {
            self.sync_output_workspace(&owner, None, false);
        }
    }

    /// Set or clear fullscreen state on `window`.
    pub fn set_window_fullscreen(&mut self, window: &Window, fullscreen: bool) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let id = surface.id();
        let Some(owner) = self.owner_name_for_id(&id) else {
            return;
        };
        if self
            .outputs
            .get_mut(&owner)
            .is_some_and(|s| s.engine.set_fullscreen(&id, fullscreen))
        {
            self.sync_output_workspace(&owner, None, false);
        }
    }

    /// Toggle fullscreen state on `window`.
    pub fn toggle_fullscreen_window(&mut self, window: &Window) {
        let Some(surface) = window.wl_surface() else {
            return;
        };
        let id = surface.id();
        let Some(owner) = self.owner_name_for_id(&id) else {
            return;
        };
        let changed = self.outputs.get_mut(&owner).is_some_and(|s| {
            let next = !s.engine.is_fullscreen(&id);
            s.engine.set_fullscreen(&id, next)
        });
        if changed {
            self.sync_output_workspace(&owner, None, false);
        }
    }

    /// Switch active workspace on the active output to `index`.
    pub fn switch_workspace(&mut self, index: usize) -> Option<Option<Window>> {
        let active = self.active_output.clone();
        self.switch_workspace_on_output(&active, index)
    }

    /// Switch active workspace on `output_name` to `index`, returning `Some(focused_window)` on change.
    pub fn switch_workspace_on_output(
        &mut self,
        output_name: &str,
        index: usize,
    ) -> Option<Option<Window>> {
        let (old_ws, switched, focused_id) = {
            let out_state = self.outputs.get_mut(output_name)?;
            let old_ws = out_state.engine.active_workspace_index();
            if index == old_ws {
                return None;
            }
            capture_outgoing_for_output(
                out_state,
                &self.windows,
                &self.window_snapshots,
                &self.window_anims,
                None,
            );
            if !out_state.engine.switch_workspace(index) {
                out_state.outgoing_ws_windows.clear();
                return None;
            }
            (old_ws, index, out_state.engine.active_focused())
        };
        self.trigger_workspace_transition_for_output(output_name, old_ws, switched);
        Some(focused_id.and_then(|id| self.windows.get(&id).cloned()))
    }

    /// Move the active output's focused window to `target_index` and switch to it.
    pub fn move_focused_to_workspace(&mut self, target_index: usize) -> Option<Window> {
        let active = self.active_output.clone();
        let moved_id = {
            let out_state = self.outputs.get_mut(&active)?;
            let old_ws = out_state.engine.active_workspace_index();
            if target_index == old_ws {
                return None;
            }
            let moving_id = out_state.engine.active_focused()?;
            capture_outgoing_for_output(
                out_state,
                &self.windows,
                &self.window_snapshots,
                &self.window_anims,
                Some(&moving_id),
            );
            let Some(moved_id) = out_state.engine.move_focused_to_workspace(target_index) else {
                out_state.outgoing_ws_windows.clear();
                return None;
            };
            (old_ws, moved_id)
        };
        self.trigger_workspace_transition_for_output(&active, moved_id.0, target_index);
        self.windows.get(&moved_id.1).cloned()
    }

    /// Move the active output's focused window to `target_output`'s active workspace,
    /// switch `active_output` to `target_output`, and return the moved window.
    pub fn move_focused_window_to_output(&mut self, target_output: &str) -> Option<Window> {
        let src_output = self.active_output.clone();
        if src_output == target_output || !self.outputs.contains_key(target_output) {
            return None;
        }
        let moving_id = self.outputs.get(&src_output)?.engine.active_focused()?;
        let extracted = self
            .outputs
            .get_mut(&src_output)?
            .engine
            .extract_window(&moving_id)?;
        if let Some(dst_state) = self.outputs.get_mut(target_output) {
            dst_state
                .engine
                .insert_extracted_window(moving_id.clone(), extracted, None);
        }
        self.window_output
            .insert(moving_id.clone(), target_output.to_string());
        self.window_anims.remove(&moving_id);
        self.border_elements.remove(&moving_id);
        self.active_output = target_output.to_string();
        self.sync_output_workspace(&src_output, None, false);
        self.sync_output_workspace(target_output, Some(&moving_id), true);
        self.windows.get(&moving_id).cloned()
    }

    /// Horizontally scroll the active output's active workspace camera by `delta_x` logical pixels.
    pub fn scroll_by(&mut self, delta_x: i32) -> i32 {
        let active = self.active_output.clone();
        let offset = self
            .outputs
            .get_mut(&active)
            .map_or(0, |s| s.engine.scroll_by(delta_x));
        self.sync_output_workspace(&active, None, false);
        offset
    }

    /// Center the focused tiled column horizontally in the active output's viewport.
    pub fn center_focused_column(&mut self) -> bool {
        let active = self.active_output.clone();
        let centered = self
            .outputs
            .get_mut(&active)
            .is_some_and(|s| s.engine.center_focused_column());
        if centered {
            self.sync_output_workspace(&active, None, false);
            true
        } else {
            false
        }
    }

    /// Active workspace zero-based index on the active output.
    pub fn active_workspace_index(&self) -> usize {
        self.active_flow().engine.active_workspace_index()
    }

    /// Configured workspace count.
    pub fn workspace_count(&self) -> usize {
        self.active_flow().engine.workspace_count()
    }

    /// Active output's horizontal camera offset in logical pixels.
    pub fn active_scroll_offset(&self) -> i32 {
        self.active_flow().engine.active_scroll_offset()
    }

    /// Effective target visual rectangle for `window` on its owning output's active workspace.
    pub fn window_visual_rect(&self, window: &Window) -> Option<Rectangle<i32, Logical>> {
        let id = window.wl_surface()?.id();
        let owner = self.window_output.get(&id)?;
        self.outputs.get(owner)?.engine.placement_for(&id).map(|p| p.rect)
    }

    /// Visual top-left logical coordinate currently occupied by `window` in `Space`.
    pub fn window_visual_origin(&self, window: &Window) -> Option<Point<i32, Logical>> {
        self.space.element_location(window)
    }

    /// Query the current element location of `window` in `Space`.
    pub fn window_location(&self, window: &Window) -> Option<Point<i32, Logical>> {
        self.space.element_location(window)
    }

    fn window_belongs_to_or_floats_onto(&self, window: &Window, out_name: &str) -> bool {
        if self.window_layer(window) == Some(WindowLayer::Floating) {
            return true;
        }
        window
            .wl_surface()
            .and_then(|s| self.window_output.get(&s.id()))
            .is_some_and(|owner| owner == out_name)
    }

    /// Find the topmost window and its logical origin under `point`, strictly respecting
    /// per-output ownership for non-floating windows so off-screen tiled columns cannot
    /// intercept clicks on adjacent displays.
    pub fn window_under(
        &self,
        point: Point<f64, Logical>,
    ) -> Option<(Window, Point<i32, Logical>)> {
        let out_name = self.output_for_point(point).map(|o| o.name());
        for window in self.space.elements().rev() {
            if let Some(ref name) = out_name
                && !self.window_belongs_to_or_floats_onto(window, name)
            {
                continue;
            }
            let Some(loc) = self.space.element_location(window) else {
                continue;
            };
            let render_loc = window_surface_render_origin(loc, window.geometry().loc);
            if window
                .surface_under(point - render_loc.to_f64(), WindowSurfaceType::ALL)
                .is_some()
            {
                return Some((window.clone(), loc));
            }
        }
        None
    }

    /// Find the descriptor of the topmost mapped window directly beneath `point`
    /// (returning `None` if an overlay/top layer-shell surface occludes `point`).
    pub fn window_descriptor_under(&self, point: Point<f64, Logical>) -> Option<WindowDescriptor> {
        if self
            .layer_surface_under(point, &[WlrLayer::Overlay, WlrLayer::Top])
            .is_some()
        {
            return None;
        }
        let out_name = self
            .output_for_point(point)
            .map(|o| o.name())
            .unwrap_or_else(|| self.active_output.clone());
        let target_window = if self.has_active_fullscreen_on_name(&out_name) {
            let out_state = self.outputs.get(&out_name)?;
            out_state
                .engine
                .compute_active_placements()
                .into_iter()
                .find_map(|placement| {
                    if placement.layer != WindowLayer::Fullscreen {
                        return None;
                    }
                    let window = self.windows.get(&placement.id)?.clone();
                    let rect = self.window_visual_rect(&window).unwrap_or_else(|| {
                        compute_animated_visual_rect(
                            &placement,
                            &window,
                            self.window_anims.get(&placement.id),
                            &out_state.camera_x,
                            &out_state.workspace_slide_y,
                        )
                    });
                    rect.to_f64().contains(point).then_some(window)
                })?
        } else {
            self.window_under(point).map(|(w, _)| w)?
        };
        let target_id = target_window.wl_surface()?.id();
        let owner_name = self.window_output.get(&target_id)?.clone();
        let out_state = self.outputs.get(&owner_name)?;
        let is_active_out = owner_name == self.active_output;
        out_state
            .engine
            .all_window_entries()
            .into_iter()
            .find(|(_, id, _, _)| *id == target_id)
            .map(|(workspace, id, layer, focused)| {
                self.build_window_descriptor(
                    &owner_name,
                    workspace,
                    &id,
                    layer,
                    focused && is_active_out,
                    &target_window,
                )
            })
    }

    /// Check whether `point` lies on a resizable edge of a visible window on the output
    /// under `point`. Floating windows support all 8 edges/corners; tiled windows only support
    /// left/right horizontal column resizing; maximized and fullscreen windows return `None`.
    pub fn resizable_edge_under(
        &self,
        point: Point<f64, Logical>,
    ) -> Option<(Window, WindowLayer, xdg_toplevel::ResizeEdge)> {
        let out = self.output_for_point(point);
        let out_name = out
            .as_ref()
            .map(Output::name)
            .unwrap_or_else(|| self.active_output.clone());
        if self.has_active_fullscreen_on_name(&out_name)
            || self.ime_popup_surface_under(point).is_some()
            || self
                .layer_surface_under(point, &[WlrLayer::Overlay, WlrLayer::Top])
                .is_some()
        {
            return None;
        }

        // Check floating windows first in topmost-first Space order so underlying windows
        // cannot be grabbed through an overlapping floating window.
        for window in self.space.elements().rev() {
            if self.window_layer(window) != Some(WindowLayer::Floating) {
                continue;
            }
            let Some(rect) = self.window_visual_rect(window) else {
                continue;
            };
            let rect_f = rect.to_f64();
            if let Some(edge) =
                detect_resize_edge(rect_f, point, WindowLayer::Floating, 5.0, 6.0)
            {
                return Some((window.clone(), WindowLayer::Floating, edge));
            }
            if rect_f.contains(point) {
                return None;
            }
        }

        let out_state = self.outputs.get(&out_name)?;
        let tiled_outer = (f64::from(out_state.engine.config().column_gap) * 0.45).clamp(2.0, 5.0);
        for placement in out_state.engine.compute_active_placements() {
            if placement.layer != WindowLayer::Tiled {
                continue;
            }
            let Some(window) = self.windows.get(&placement.id) else {
                continue;
            };
            let rect_f = self
                .window_visual_rect(window)
                .unwrap_or(placement.rect)
                .to_f64();
            if let Some(edge) =
                detect_resize_edge(rect_f, point, WindowLayer::Tiled, tiled_outer, 5.0)
            {
                return Some((window.clone(), WindowLayer::Tiled, edge));
            }
        }
        None
    }

    /// Find the exact Wayland surface (including popups and subsurfaces), its
    /// logical origin, and owning `Window` under `point`.
    pub fn surface_under(
        &self,
        point: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>, Window)> {
        let out_name = self
            .output_for_point(point)
            .map(|o| o.name())
            .unwrap_or_else(|| self.active_output.clone());
        if self.has_active_fullscreen_on_name(&out_name) {
            let out_state = self.outputs.get(&out_name)?;
            for placement in out_state.engine.compute_active_placements() {
                if placement.layer != WindowLayer::Fullscreen {
                    continue;
                }
                let Some(window) = self.windows.get(&placement.id).cloned() else {
                    continue;
                };
                let loc = self.space.element_location(&window).unwrap_or_else(|| {
                    compute_animated_visual_rect(
                        &placement,
                        &window,
                        self.window_anims.get(&placement.id),
                        &out_state.camera_x,
                        &out_state.workspace_slide_y,
                    )
                    .loc
                });
                let render_loc = window_surface_render_origin(loc, window.geometry().loc);
                return window
                    .surface_under(point - render_loc.to_f64(), WindowSurfaceType::ALL)
                    .map(|(surface, surface_loc)| {
                        (surface, (render_loc + surface_loc).to_f64(), window.clone())
                    });
            }
            return None;
        }
        for window in self.space.elements().rev() {
            if !self.window_belongs_to_or_floats_onto(window, &out_name) {
                continue;
            }
            let Some(loc) = self.space.element_location(window) else {
                continue;
            };
            let render_loc = window_surface_render_origin(loc, window.geometry().loc);
            if let Some((surface, surface_loc)) =
                window.surface_under(point - render_loc.to_f64(), WindowSurfaceType::ALL)
            {
                return Some((surface, (render_loc + surface_loc).to_f64(), window.clone()));
            }
        }
        None
    }

    /// Find the topmost `zwlr_layer_surface_v1` (respecting `wl_surface::set_input_region`
    /// masks) across `layers` under global logical `point`.
    pub fn layer_surface_under(
        &self,
        point: Point<f64, Logical>,
        layers: &[WlrLayer],
    ) -> Option<(WlSurface, Point<f64, Logical>, DesktopLayerSurface)> {
        let output = self.output_for_point(point)?;
        let output_geo = self.output_geometry(&output)?;
        let map = layer_map_for_output(&output);
        for &band in layers {
            for layer in map.layers_on(band).rev() {
                let Some(layer_geo) = map.layer_geometry(layer) else {
                    continue;
                };
                let local_pt = Point::from((
                    point.x - f64::from(output_geo.loc.x + layer_geo.loc.x),
                    point.y - f64::from(output_geo.loc.y + layer_geo.loc.y),
                ));
                if let Some((wl_surface, surf_loc)) =
                    layer.surface_under(local_pt, WindowSurfaceType::ALL)
                {
                    let origin = (output_geo.loc + layer_geo.loc + surf_loc).to_f64();
                    return Some((wl_surface, origin, layer.clone()));
                }
            }
        }
        None
    }

    /// Find any mapped `Window` (across all workspaces) whose root surface matches `surface`.
    pub fn window_for_surface(&self, surface: &WlSurface) -> Option<Window> {
        self.windows.get(&surface.id()).cloned()
    }

    /// Iterate over windows currently mapped into `Space` (active workspaces across outputs).
    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        self.space.elements()
    }

    /// Iterate over mapped windows currently active on `output_name`.
    pub fn windows_on_output(&self, output_name: &str) -> Vec<Window> {
        let Some(out_state) = self.outputs.get(output_name) else {
            return Vec::new();
        };
        out_state
            .engine
            .compute_active_placements()
            .into_iter()
            .filter_map(|p| self.windows.get(&p.id).cloned())
            .collect()
    }

    /// Iterate over all mapped windows across every output and workspace.
    pub fn all_windows(&self) -> impl Iterator<Item = &Window> {
        self.windows.values()
    }

    /// Total mapped window count across every output and workspace.
    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    /// Number of windows currently visible on the active output's active workspace.
    pub fn active_window_count(&self) -> usize {
        self.active_flow().engine.compute_active_placements().len()
    }

    fn trigger_workspace_transition_for_output(
        &mut self,
        output_name: &str,
        from_ws: usize,
        to_ws: usize,
    ) {
        if let Some(out_state) = self.outputs.get_mut(output_name) {
            out_state
                .camera_x
                .jump_to(f64::from(out_state.engine.active_scroll_offset()));
            let slide_dist = f64::from(out_state.engine.viewport().size.h.max(1));
            let slide_start = if to_ws > from_ws {
                slide_dist
            } else {
                -slide_dist
            };
            out_state.outgoing_ws_slide_start = slide_start;
            out_state.workspace_slide_y.impulse_from(slide_start, 0.0);
        }
        self.sync_output_workspace(output_name, None, true);
        if self.has_active_animations() && self.last_anim_tick.is_none() {
            self.last_anim_tick = Some(Instant::now());
        }
    }

    fn sync_output_workspace(
        &mut self,
        output_name: &str,
        newly_inserted: Option<&ObjectId>,
        snap_windows: bool,
    ) {
        let is_active_out = output_name == self.active_output;
        let out_geo = self
            .space
            .outputs()
            .find(|o| o.name() == output_name)
            .and_then(|o| self.space.output_geometry(o));
        let Some(out_state) = self.outputs.get_mut(output_name) else {
            return;
        };

        let placements = out_state.engine.compute_active_placements();
        let active_scroll = out_state.engine.active_scroll_offset();
        let bounds = out_state.engine.viewport().size;
        if snap_windows {
            out_state.camera_x.jump_to(f64::from(active_scroll));
        } else {
            out_state.camera_x.set_target(f64::from(active_scroll));
        }

        let active_ids: Vec<ObjectId> = placements.iter().map(|p| p.id.clone()).collect();
        let to_unmap: Vec<Window> = self
            .space
            .elements()
            .filter(|w| {
                w.wl_surface().is_some_and(|surface| {
                    let id = surface.id();
                    self.window_output.get(&id).is_some_and(|n| n == output_name)
                        && !active_ids.contains(&id)
                })
            })
            .cloned()
            .collect();
        for window in to_unmap {
            self.space.unmap_elem(&window);
        }

        for placement in &placements {
            let Some(window) = self.windows.get(&placement.id).cloned() else {
                continue;
            };

            let uses_camera = placement.layer == WindowLayer::Tiled;
            let target_x = if uses_camera {
                f64::from(placement.rect.loc.x + active_scroll)
            } else {
                f64::from(placement.rect.loc.x)
            };
            let target_y = f64::from(placement.rect.loc.y);
            let is_new = newly_inserted.is_some_and(|id| id == &placement.id);

            match self.window_anims.get_mut(&placement.id) {
                Some(anim) => {
                    if let CsdGeomNudge::Pulsed { target } = anim.csd_geom_nudge
                        && placement.rect.size != target
                    {
                        anim.csd_geom_nudge = CsdGeomNudge::Done;
                    }
                    if snap_windows || placement.layer == WindowLayer::Fullscreen {
                        anim.uses_camera = uses_camera;
                        anim.x.jump_to(target_x);
                        anim.y.jump_to(target_y);
                        if placement.layer == WindowLayer::Fullscreen {
                            anim.open_progress.jump_to(1.0);
                        }
                    } else {
                        if anim.uses_camera != uses_camera {
                            let current_screen_x = if anim.uses_camera {
                                anim.x.value() - out_state.camera_x.value()
                            } else {
                                anim.x.value()
                            };
                            let new_cur_x = if uses_camera {
                                current_screen_x + f64::from(active_scroll)
                            } else {
                                current_screen_x
                            };
                            anim.x.jump_to(new_cur_x);
                            anim.uses_camera = uses_camera;
                        }
                        anim.x.set_target(target_x);
                        anim.y.set_target(target_y);
                    }
                }
                None => {
                    let has_buffer = window.geometry().size.w > 0 && window.geometry().size.h > 0;
                    let already_shown = self.shown_windows.contains(&placement.id);
                    let mut x = Spring::new_settled(target_x, WINDOW_SPRING_OMEGA);
                    let mut y = Spring::new_settled(target_y, WINDOW_SPRING_OMEGA);
                    let mut open_progress = Spring::new_settled_unit(1.0, WINDOW_OPEN_SPRING_OMEGA);
                    let mut open_generation = 0u16;
                    let mut has_shown = already_shown;
                    if !already_shown && has_buffer {
                        has_shown = true;
                        self.shown_windows.insert(placement.id.clone());
                        if is_new && !snap_windows {
                            x.jump_to(target_x);
                            y.jump_to(target_y);
                            open_progress.impulse_from(0.0, 1.0);
                            open_generation = 1;
                        }
                    }
                    self.window_anims.insert(
                        placement.id.clone(),
                        WindowAnim {
                            x,
                            y,
                            open_progress,
                            open_generation,
                            has_shown,
                            uses_camera,
                            csd_geom_nudge: CsdGeomNudge::Idle,
                        },
                    );
                }
            }

            let effective = compute_animated_visual_rect(
                placement,
                &window,
                self.window_anims.get(&placement.id),
                &out_state.camera_x,
                &out_state.workspace_slide_y,
            );
            let visible_on_owner = placement.layer != WindowLayer::Tiled
                || out_geo.is_none_or(|geo| geo.overlaps(effective));
            if visible_on_owner {
                self.space.map_element(window.clone(), effective.loc, false);
                self.space.raise_element(&window, false);
            } else {
                self.space.unmap_elem(&window);
            }

            let natural_size = self.auto_floating_natural.contains(&placement.id);
            if let Some(toplevel) = window.toplevel().cloned() {
                configure_toplevel_for_placement(
                    &toplevel,
                    placement,
                    bounds,
                    natural_size,
                    is_active_out,
                );
            }
        }

        if self.has_active_animations() && self.last_anim_tick.is_none() {
            self.last_anim_tick = Some(Instant::now());
        }
    }

    fn apply_animated_space_locations(&mut self) {
        let mut mapped_geos: HashMap<String, Rectangle<i32, Logical>> = HashMap::new();
        for out in self.space.outputs() {
            if let Some(geo) = self.space.output_geometry(out) {
                mapped_geos.insert(out.name(), geo);
            }
        }
        for (out_name, out_state) in &self.outputs {
            let out_geo = mapped_geos.get(out_name).copied();
            let placements = out_state.engine.compute_active_placements();
            for placement in &placements {
                let Some(window) = self.windows.get(&placement.id).cloned() else {
                    continue;
                };
                let effective = compute_animated_visual_rect(
                    placement,
                    &window,
                    self.window_anims.get(&placement.id),
                    &out_state.camera_x,
                    &out_state.workspace_slide_y,
                );
                let visible_on_owner = placement.layer != WindowLayer::Tiled
                    || out_geo.is_none_or(|geo| geo.overlaps(effective));
                if visible_on_owner {
                    if self.space.element_location(&window) != Some(effective.loc) {
                        self.space.map_element(window, effective.loc, false);
                    }
                } else if self.space.element_location(&window).is_some() {
                    self.space.unmap_elem(&window);
                }
            }
        }
    }
}

fn capture_outgoing_for_output(
    out_state: &mut OutputFlowState,
    windows: &HashMap<ObjectId, Window>,
    window_snapshots: &HashMap<ObjectId, WindowSnapshot>,
    window_anims: &HashMap<ObjectId, WindowAnim>,
    exclude_id: Option<&ObjectId>,
) {
    let placements = out_state.engine.compute_active_placements();
    out_state.outgoing_ws_windows.clear();
    for placement in &placements {
        if exclude_id.is_some_and(|ex| ex == &placement.id) {
            continue;
        }
        let Some(snap) = window_snapshots.get(&placement.id) else {
            continue;
        };
        if snap.surfaces.is_empty() {
            continue;
        }
        let rect = windows
            .get(&placement.id)
            .map(|w| {
                compute_animated_visual_rect(
                    placement,
                    w,
                    window_anims.get(&placement.id),
                    &out_state.camera_x,
                    &out_state.workspace_slide_y,
                )
            })
            .unwrap_or(snap.visual_rect);
        let surfaces = snap
            .surfaces
            .iter()
            .map(|cap| (Id::new(), cap.clone()))
            .collect();
        out_state.outgoing_ws_windows.push(OutgoingWorkspaceWindow {
            base_x: rect.loc.x,
            base_y: rect.loc.y,
            size: snap.visual_rect.size,
            fullscreen: placement.layer == WindowLayer::Fullscreen,
            corner_radius: snap.corner_radius,
            border_thickness: snap.border_thickness,
            border_color: snap.border_color,
            border_elem: None,
            surfaces,
            generation: 1,
        });
    }
}

fn compute_animated_visual_rect(
    placement: &WindowPlacement<ObjectId>,
    window: &Window,
    anim: Option<&WindowAnim>,
    camera_x: &Spring,
    workspace_slide_y: &Spring,
) -> Rectangle<i32, Logical> {
    let (base_x, base_y) = match anim {
        Some(anim) => {
            let sx = if anim.uses_camera {
                anim.x.value_i32() - camera_x.value_i32()
            } else {
                anim.x.value_i32()
            };
            let sy = anim.y.value_i32() + workspace_slide_y.value_i32();
            (sx, sy)
        }
        None => (placement.rect.loc.x, placement.rect.loc.y),
    };

    if placement.layer == WindowLayer::Tiled {
        let geom = window.geometry();
        let bbox = window.bbox();
        let is_plain_quantized_surface =
            geom.loc.x == 0 && geom.loc.y == 0 && bbox.size == geom.size;
        let committed = geom.size;
        let dw = placement.rect.size.w - committed.w;
        let dh = placement.rect.size.h - committed.h;
        let dx = if is_plain_quantized_surface && committed.w > 0 && (1..=32).contains(&dw) {
            dw / 2
        } else {
            0
        };
        let dy = if is_plain_quantized_surface && committed.h > 0 && (1..=32).contains(&dh) {
            dh / 2
        } else {
            0
        };
        let w = if dx > 0 {
            committed.w
        } else {
            placement.rect.size.w
        };
        let h = if dy > 0 {
            committed.h
        } else {
            placement.rect.size.h
        };
        Rectangle::new((base_x + dx, base_y + dy).into(), (w, h).into())
    } else {
        let committed = window.geometry().size;
        let w = if committed.w > 0 {
            committed.w
        } else {
            placement.rect.size.w
        };
        let h = if committed.h > 0 {
            committed.h
        } else {
            placement.rect.size.h
        };
        Rectangle::new((base_x, base_y).into(), (w, h).into())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct FloatingChromeHints {
    has_xdg_decoration: bool,
    has_opaque_region: bool,
    has_title: bool,
}

fn floating_chrome_hints(window: &Window) -> FloatingChromeHints {
    let has_xdg_decoration = window.toplevel().is_some_and(|tl| {
        tl.with_pending_state(|s| s.decoration_mode).is_some()
            || tl.current_state().decoration_mode.is_some()
    });
    let has_opaque_region = window.wl_surface().is_some_and(|wl_surface| {
        with_states(&wl_surface, |states| {
            let mut attrs = states.cached_state.get::<SurfaceAttributes>();
            attrs
                .current()
                .opaque_region
                .as_ref()
                .is_some_and(|r| !r.rects.is_empty())
        })
    });
    let has_title = !window_title_and_app_id(window).0.trim().is_empty();
    FloatingChromeHints {
        has_xdg_decoration,
        has_opaque_region,
        has_title,
    }
}

fn is_floating_overlay_hud<K>(
    placement: &WindowPlacement<K>,
    visual_rect: Rectangle<i32, Logical>,
    hints: FloatingChromeHints,
) -> bool {
    if placement.layer != WindowLayer::Floating
        || visual_rect.size.w <= 0
        || visual_rect.size.h <= 0
    {
        return false;
    }
    if visual_rect.size.h <= COMPACT_FLOATING_OVERLAY_MAX_H {
        return true;
    }
    if !hints.has_xdg_decoration && visual_rect.size.w <= FLOATING_TOOLBAR_STRIP_MAX_W {
        return true;
    }
    !hints.has_xdg_decoration
        && !hints.has_opaque_region
        && !hints.has_title
        && visual_rect.size.w <= FRAMELESS_TRANSLUCENT_HUD_MAX_W
        && visual_rect.size.h <= FRAMELESS_TRANSLUCENT_HUD_MAX_H
}

fn border_thickness_for<K>(
    placement: &WindowPlacement<K>,
    visual_rect: Rectangle<i32, Logical>,
    hints: FloatingChromeHints,
    is_active_output: bool,
) -> i32 {
    if placement.layer == WindowLayer::Fullscreen
        || is_floating_overlay_hud(placement, visual_rect, hints)
    {
        0
    } else if placement.focused && is_active_output {
        FOCUSED_BORDER_THICKNESS
    } else {
        UNFOCUSED_BORDER_THICKNESS
    }
}

fn collect_layer_band(
    map: &smithay::desktop::LayerMap,
    band: WlrLayer,
) -> Vec<(DesktopLayerSurface, Point<i32, Logical>)> {
    map.layers_on(band)
        .rev()
        .filter_map(|layer| {
            let geo = map.layer_geometry(layer)?;
            Some((layer.clone(), geo.loc))
        })
        .collect()
}

fn push_plain_layers(
    renderer: &mut GlesRenderer,
    layers: Vec<(DesktopLayerSurface, Point<i32, Logical>)>,
    scale: Scale<f64>,
    elements: &mut Vec<VeyraRenderElement>,
) {
    for (layer, loc) in layers {
        elements.extend(layer.render_elements::<VeyraRenderElement>(
            renderer,
            loc.to_physical_precise_round(scale),
            scale,
            1.0,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn push_layer_band_with_blur(
    renderer: &mut GlesRenderer,
    layers: Vec<(DesktopLayerSurface, Point<i32, Logical>)>,
    scale: Scale<f64>,
    effects: Option<&VeyraEffectPipeline>,
    allow_frosted: bool,
    blur_ignore_alpha: f32,
    output_physical_size: Size<i32, Physical>,
    elements: &mut Vec<VeyraRenderElement>,
) {
    let blur_tex = if allow_frosted {
        effects.and_then(VeyraEffectPipeline::blur_texture_id)
    } else {
        None
    };

    for (layer, loc) in layers {
        let surfs = layer.render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
            renderer,
            loc.to_physical_precise_round(scale),
            scale,
            1.0,
        );
        if let (Some(eff), Some(blur_tex_id)) = (effects, blur_tex) {
            for surf in surfs {
                elements.push(VeyraRenderElement::FrostedLayer(
                    FrostedLayerRenderElement {
                        inner: surf,
                        program: eff.frosted_layer_program.clone(),
                        blur_tex_id,
                        output_physical_size,
                        ignore_alpha: blur_ignore_alpha,
                        blur_generation: eff.blur_generation(),
                    },
                ));
            }
        } else {
            elements.extend(surfs.into_iter().map(VeyraRenderElement::Surface));
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::mutable_key_type)]
fn push_window_placements(
    renderer: &mut GlesRenderer,
    want_fullscreen: bool,
    is_owner_output: bool,
    is_active_output: bool,
    placements: &[WindowPlacement<ObjectId>],
    output_geo: Rectangle<i32, Logical>,
    scale: Scale<f64>,
    corner_radius_logical: f32,
    focused_border_color: [f32; 4],
    unfocused_border_color: [f32; 4],
    windows: &HashMap<ObjectId, Window>,
    border_buffers: &mut HashMap<ObjectId, SolidColorBuffer>,
    border_elements: &mut HashMap<ObjectId, CachedBorderElement>,
    window_snapshots: &mut HashMap<ObjectId, WindowSnapshot>,
    window_anims: &HashMap<ObjectId, WindowAnim>,
    camera_x: &Spring,
    workspace_slide_y: &Spring,
    effects: Option<&VeyraEffectPipeline>,
    window_blur: Option<(f32, Size<i32, Physical>)>,
    elements: &mut Vec<VeyraRenderElement>,
) {
    for placement in placements.iter().rev() {
        if (placement.layer == WindowLayer::Fullscreen) != want_fullscreen {
            continue;
        }
        let Some(window) = windows.get(&placement.id).cloned() else {
            continue;
        };
        let Some(wl_surface) = window.wl_surface() else {
            continue;
        };

        let anim = window_anims.get(&placement.id);
        let visual_rect =
            compute_animated_visual_rect(placement, &window, anim, camera_x, workspace_slide_y);
        let chrome_hints = floating_chrome_hints(&window);
        let suppress_chrome = is_floating_overlay_hud(placement, visual_rect, chrome_hints);
        let border_thickness =
            border_thickness_for(placement, visual_rect, chrome_hints, is_active_output);
        let border_rect = Rectangle::new(
            (
                visual_rect.loc.x - border_thickness,
                visual_rect.loc.y - border_thickness,
            )
                .into(),
            (
                visual_rect.size.w + border_thickness * 2,
                visual_rect.size.h + border_thickness * 2,
            )
                .into(),
        );

        let win_geom_loc = window.geometry().loc;
        let mut culling_bbox = window.bbox_with_popups();
        culling_bbox.loc += visual_rect.loc - win_geom_loc;
        let expanded_bbox = union_rects(culling_bbox, border_rect);
        if !output_geo.overlaps(expanded_bbox) {
            continue;
        }

        let anim_generation = anim.map_or(0, |a| a.open_generation);
        let (open_scale, open_alpha) = match anim {
            Some(a) if a.open_progress.is_active() || !a.has_shown => {
                let p = if a.has_shown {
                    a.open_progress.value().clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                (
                    WINDOW_POPIN_MIN_SCALE + (1.0 - WINDOW_POPIN_MIN_SCALE) * p,
                    (p * 1.35).clamp(0.0, 1.0),
                )
            }
            _ => (1.0, 1.0),
        };

        let corner_radius = if want_fullscreen || suppress_chrome {
            0.0
        } else {
            corner_radius_logical
        };
        let win_local_rect = Rectangle::new(visual_rect.loc - output_geo.loc, visual_rect.size);
        let surface_render_loc = visual_rect.loc - win_geom_loc - output_geo.loc;
        let base_phys_loc = surface_render_loc.to_physical_precise_round(scale);

        // Render popups on top of the toplevel, without window corner clipping or open-scale.
        for (popup, popup_offset) in PopupManager::popups_for_surface(&wl_surface) {
            let offset = (win_geom_loc + popup_offset - popup.geometry().loc)
                .to_physical_precise_round(scale);
            let popup_elems =
                render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
                    renderer,
                    popup.wl_surface(),
                    base_phys_loc + offset,
                    scale,
                    1.0,
                    Kind::Unspecified,
                );
            elements.extend(popup_elems.into_iter().map(VeyraRenderElement::Surface));
        }

        let raw_surfs =
            render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
                renderer,
                &wl_surface,
                base_phys_loc,
                scale,
                1.0,
                Kind::Unspecified,
            );
        let has_surface_elems = !raw_surfs.is_empty();

        let base_color = if placement.focused && is_active_output {
            focused_border_color
        } else {
            unfocused_border_color
        };
        if is_owner_output && anim.is_some_and(|a| a.has_shown) && !raw_surfs.is_empty() {
            let captured = capture_window_snapshot(
                &raw_surfs,
                win_local_rect,
                visual_rect,
                scale,
                corner_radius,
                border_thickness,
                base_color,
            );
            if !captured.surfaces.is_empty() {
                window_snapshots.insert(placement.id.clone(), captured);
            }
        }

        if let Some(eff) = effects {
            let win_blur_tex = if !want_fullscreen && !suppress_chrome {
                window_blur.and_then(|(ignore_alpha, out_phys)| {
                    eff.window_blur_texture_id()
                        .map(|tex_id| (tex_id, ignore_alpha, out_phys))
                })
            } else {
                None
            };
            for surf in raw_surfs {
                if let Some((blur_tex_id, ignore_alpha, output_physical_size)) = win_blur_tex {
                    elements.push(VeyraRenderElement::FrostedRoundedSurface(
                        FrostedRoundedSurfaceRenderElement {
                            inner: surf,
                            program: eff.frosted_rounded_window_program.clone(),
                            blur_tex_id,
                            window_rect_output_local: win_local_rect,
                            render_scale: scale.x,
                            corner_radius_logical: corner_radius,
                            open_scale,
                            open_alpha,
                            anim_generation,
                            output_physical_size,
                            ignore_alpha,
                            blur_generation: eff.window_blur_generation(),
                        },
                    ));
                } else {
                    elements.push(VeyraRenderElement::RoundedSurface(
                        RoundedSurfaceRenderElement {
                            inner: surf,
                            program: eff.rounded_window_program.clone(),
                            window_rect_output_local: win_local_rect,
                            render_scale: scale.x,
                            corner_radius_logical: corner_radius,
                            open_scale,
                            open_alpha,
                            anim_generation,
                        },
                    ));
                }
            }
        } else {
            elements.extend(raw_surfs.into_iter().map(VeyraRenderElement::Surface));
        }

        if border_thickness > 0 && has_surface_elems {
            if let Some(eff) = effects {
                if is_owner_output {
                    let cached = border_elements
                        .entry(placement.id.clone())
                        .or_insert_with(|| {
                            new_cached_border_element(
                                eff,
                                win_local_rect,
                                scale.x,
                                corner_radius,
                                border_thickness,
                                open_scale,
                                open_alpha,
                                base_color,
                            )
                        });
                    update_cached_border_element(
                        cached,
                        win_local_rect,
                        scale.x,
                        corner_radius,
                        border_thickness,
                        open_scale,
                        open_alpha,
                        base_color,
                    );
                    elements.push(VeyraRenderElement::RoundedBorder(cached.elem.clone()));
                } else {
                    let transient = new_cached_border_element(
                        eff,
                        win_local_rect,
                        scale.x,
                        corner_radius,
                        border_thickness,
                        open_scale,
                        open_alpha,
                        base_color,
                    );
                    elements.push(VeyraRenderElement::RoundedBorder(transient.elem));
                }
            } else {
                let local_border_rect =
                    Rectangle::new(border_rect.loc - output_geo.loc, border_rect.size);
                if is_owner_output {
                    let buffer = border_buffers
                        .entry(placement.id.clone())
                        .or_insert_with(|| SolidColorBuffer::new(border_rect.size, base_color));
                    buffer.update(border_rect.size, Color32F::from(base_color));
                    elements.push(VeyraRenderElement::Solid(
                        SolidColorRenderElement::from_buffer(
                            buffer,
                            local_border_rect.loc.to_physical_precise_round(scale),
                            scale,
                            1.0,
                            Kind::Unspecified,
                        ),
                    ));
                } else {
                    let buffer = SolidColorBuffer::new(border_rect.size, base_color);
                    elements.push(VeyraRenderElement::Solid(
                        SolidColorRenderElement::from_buffer(
                            &buffer,
                            local_border_rect.loc.to_physical_precise_round(scale),
                            scale,
                            1.0,
                            Kind::Unspecified,
                        ),
                    ));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_captured_window_elements(
    eff: &VeyraEffectPipeline,
    output_geo: Rectangle<i32, Logical>,
    scale: Scale<f64>,
    visual_rect: Rectangle<i32, Logical>,
    corner_radius: f32,
    border_thickness: i32,
    border_color: [f32; 4],
    border_elem: &mut Option<CachedBorderElement>,
    surfaces: &[(Id, CapturedSurface)],
    anim_scale: f32,
    anim_alpha: f32,
    generation: u16,
    elements: &mut Vec<VeyraRenderElement>,
) {
    let cull_rect = Rectangle::new(
        (
            visual_rect.loc.x - border_thickness,
            visual_rect.loc.y - border_thickness,
        )
            .into(),
        (
            visual_rect.size.w + border_thickness * 2,
            visual_rect.size.h + border_thickness * 2,
        )
            .into(),
    );
    if !output_geo.overlaps(cull_rect) {
        return;
    }

    let win_local_rect = Rectangle::new(visual_rect.loc - output_geo.loc, visual_rect.size);
    for (surf_id, cap) in surfaces {
        let elem_rect_output_local = Rectangle::new(
            (
                f64::from(win_local_rect.loc.x) + cap.rel_rect_logical.loc.x,
                f64::from(win_local_rect.loc.y) + cap.rel_rect_logical.loc.y,
            )
                .into(),
            cap.rel_rect_logical.size,
        );
        elements.push(VeyraRenderElement::ClosingSurface(
            ClosingSurfaceRenderElement {
                id: surf_id.clone(),
                texture: cap.texture.clone(),
                program: eff.rounded_window_program.clone(),
                src: cap.src,
                transform: cap.transform,
                base_alpha: cap.alpha,
                elem_rect_output_local,
                window_rect_output_local: win_local_rect,
                render_scale: scale.x,
                corner_radius_logical: corner_radius,
                anim_scale,
                anim_alpha,
                anim_generation: generation,
            },
        ));
    }

    if border_thickness > 0 {
        let cached = border_elem.get_or_insert_with(|| {
            new_cached_border_element(
                eff,
                win_local_rect,
                scale.x,
                corner_radius,
                border_thickness,
                anim_scale,
                anim_alpha,
                border_color,
            )
        });
        update_cached_border_element(
            cached,
            win_local_rect,
            scale.x,
            corner_radius,
            border_thickness,
            anim_scale,
            anim_alpha,
            border_color,
        );
        elements.push(VeyraRenderElement::RoundedBorder(cached.elem.clone()));
    }
}

#[allow(clippy::too_many_arguments)]
fn push_outgoing_workspace_windows(
    fullscreen_only: bool,
    outgoing: &mut [OutgoingWorkspaceWindow],
    output_geo: Rectangle<i32, Logical>,
    scale: Scale<f64>,
    workspace_slide_y: &Spring,
    outgoing_ws_slide_start: f64,
    effects: Option<&VeyraEffectPipeline>,
    elements: &mut Vec<VeyraRenderElement>,
) {
    let Some(eff) = effects else {
        return;
    };
    let outgoing_dy = (workspace_slide_y.value() - outgoing_ws_slide_start).round() as i32;
    for out_win in outgoing.iter_mut().rev() {
        if out_win.fullscreen != fullscreen_only {
            continue;
        }
        let visual_rect = Rectangle::new(
            (out_win.base_x, out_win.base_y + outgoing_dy).into(),
            out_win.size,
        );
        push_captured_window_elements(
            eff,
            output_geo,
            scale,
            visual_rect,
            out_win.corner_radius,
            out_win.border_thickness,
            out_win.border_color,
            &mut out_win.border_elem,
            &out_win.surfaces,
            1.0,
            1.0,
            out_win.generation,
            elements,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn push_closing_windows(
    output_name: &str,
    active_workspace: usize,
    floating_only: bool,
    closing_windows: &mut [ClosingWindow],
    output_geo: Rectangle<i32, Logical>,
    scale: Scale<f64>,
    camera_x: &Spring,
    workspace_slide_y: &Spring,
    effects: Option<&VeyraEffectPipeline>,
    elements: &mut Vec<VeyraRenderElement>,
) {
    let Some(eff) = effects else {
        return;
    };
    for closing in closing_windows.iter_mut().rev() {
        if closing.output_name != output_name
            || closing.workspace != active_workspace
            || (!closing.uses_camera) != floating_only
        {
            continue;
        }
        let cur_x = if closing.uses_camera {
            closing.base_x.round() as i32 - camera_x.value_i32()
        } else {
            closing.base_x.round() as i32
        };
        let cur_y = closing.base_y.round() as i32 + workspace_slide_y.value_i32();
        let visual_rect = Rectangle::new((cur_x, cur_y).into(), closing.size);
        let p = closing.progress.value().clamp(0.0, 1.0) as f32;
        let close_scale = WINDOW_POPIN_MIN_SCALE + (1.0 - WINDOW_POPIN_MIN_SCALE) * p;
        let close_alpha = p;
        push_captured_window_elements(
            eff,
            output_geo,
            scale,
            visual_rect,
            closing.corner_radius,
            closing.border_thickness,
            closing.border_color,
            &mut closing.border_elem,
            &closing.surfaces,
            close_scale,
            close_alpha,
            closing.generation,
            elements,
        );
    }
}

fn capture_window_snapshot(
    raw_surfs: &[WaylandSurfaceRenderElement<GlesRenderer>],
    win_local_rect: Rectangle<i32, Logical>,
    visual_rect: Rectangle<i32, Logical>,
    scale: Scale<f64>,
    corner_radius: f32,
    border_thickness: i32,
    border_color: [f32; 4],
) -> WindowSnapshot {
    let win_phys: Rectangle<i32, Physical> = win_local_rect.to_physical_precise_round(scale);
    let sx = scale.x.max(0.5);
    let sy = scale.y.max(0.5);
    let surfaces = raw_surfs
        .iter()
        .map(|surf| {
            let surf_phys = surf.geometry(scale);
            let rel_rect_logical = Rectangle::new(
                (
                    f64::from(surf_phys.loc.x - win_phys.loc.x) / sx,
                    f64::from(surf_phys.loc.y - win_phys.loc.y) / sy,
                )
                    .into(),
                (
                    f64::from(surf_phys.size.w) / sx,
                    f64::from(surf_phys.size.h) / sy,
                )
                    .into(),
            );
            let texture = match surf.texture() {
                WaylandSurfaceTexture::Texture(tex) => CapturedTexture::Texture(tex.clone()),
                WaylandSurfaceTexture::SolidColor(color) => CapturedTexture::SolidColor(*color),
            };
            CapturedSurface {
                texture,
                src: surf.src(),
                rel_rect_logical,
                transform: surf.transform(),
                alpha: surf.alpha(),
            }
        })
        .collect();

    WindowSnapshot {
        surfaces,
        visual_rect,
        corner_radius,
        border_thickness,
        border_color,
    }
}

#[allow(clippy::too_many_arguments)]
fn new_cached_border_element(
    eff: &VeyraEffectPipeline,
    win_rect: Rectangle<i32, Logical>,
    render_scale: f64,
    corner_radius: f32,
    border_thickness: i32,
    anim_scale: f32,
    anim_alpha: f32,
    color: [f32; 4],
) -> CachedBorderElement {
    let id = Id::new();
    let commit = CommitCounter::default();
    let elem = RoundedBorderRenderElement {
        id: id.clone(),
        program: eff.rounded_border_program.clone(),
        window_rect_output_local: win_rect,
        render_scale,
        corner_radius_logical: corner_radius,
        thickness_logical: border_thickness as f32,
        color,
        anim_scale,
        anim_alpha,
        commit,
    };
    CachedBorderElement {
        id,
        commit,
        elem,
        win_rect,
        scale_bits: render_scale.to_bits(),
        radius_bits: corner_radius.to_bits(),
        thickness: border_thickness,
        anim_scale_bits: anim_scale.to_bits(),
        anim_alpha_bits: anim_alpha.to_bits(),
        color_bits: color.map(f32::to_bits),
    }
}

#[allow(clippy::too_many_arguments)]
fn update_cached_border_element(
    cached: &mut CachedBorderElement,
    win_rect: Rectangle<i32, Logical>,
    render_scale: f64,
    corner_radius: f32,
    border_thickness: i32,
    anim_scale: f32,
    anim_alpha: f32,
    color: [f32; 4],
) {
    let scale_bits = render_scale.to_bits();
    let radius_bits = corner_radius.to_bits();
    let anim_scale_bits = anim_scale.to_bits();
    let anim_alpha_bits = anim_alpha.to_bits();
    let color_bits = color.map(f32::to_bits);
    if (
        cached.win_rect,
        cached.scale_bits,
        cached.radius_bits,
        cached.thickness,
        cached.anim_scale_bits,
        cached.anim_alpha_bits,
        cached.color_bits,
    ) != (
        win_rect,
        scale_bits,
        radius_bits,
        border_thickness,
        anim_scale_bits,
        anim_alpha_bits,
        color_bits,
    ) {
        cached.commit.increment();
        cached.win_rect = win_rect;
        cached.scale_bits = scale_bits;
        cached.radius_bits = radius_bits;
        cached.thickness = border_thickness;
        cached.anim_scale_bits = anim_scale_bits;
        cached.anim_alpha_bits = anim_alpha_bits;
        cached.color_bits = color_bits;
        cached.elem = RoundedBorderRenderElement {
            id: cached.id.clone(),
            program: cached.elem.program.clone(),
            window_rect_output_local: win_rect,
            render_scale,
            corner_radius_logical: corner_radius,
            thickness_logical: border_thickness as f32,
            color,
            anim_scale,
            anim_alpha,
            commit: cached.commit,
        };
    }
}

/// Compute the global logical origin where the window's root Wayland surface `(0, 0)`
/// is rendered, accounting for non-zero `xdg_surface.set_window_geometry` insets (e.g. CSD shadows).
#[inline]
fn window_surface_render_origin(
    visual_loc: Point<i32, Logical>,
    window_geometry_loc: Point<i32, Logical>,
) -> Point<i32, Logical> {
    visual_loc - window_geometry_loc
}

fn ime_popup_belongs_to_output(
    popup: &ImePopupSurface,
    output_name: &str,
    output_geo: Rectangle<i32, Logical>,
    active_output: &str,
) -> bool {
    if let Some(parent) = popup.get_parent() {
        let center = Point::from((
            parent.location.loc.x + parent.location.size.w / 2,
            parent.location.loc.y + parent.location.size.h / 2,
        ));
        output_geo.contains(center)
    } else {
        output_name == active_output
    }
}

fn ime_popup_local_origin(
    popup: &ImePopupSurface,
    output_geo: Rectangle<i32, Logical>,
) -> Point<i32, Logical> {
    let anchor = if let Some(parent) = popup.get_parent() {
        let cursor = popup.text_input_rectangle();
        Point::from((
            parent.location.loc.x + cursor.loc.x,
            parent.location.loc.y + cursor.loc.y + cursor.size.h,
        ))
    } else {
        output_geo.loc + Point::from((48, 48))
    };
    Point::from((
        (anchor.x - output_geo.loc.x).clamp(0, (output_geo.size.w - 32).max(0)),
        (anchor.y - output_geo.loc.y).clamp(0, (output_geo.size.h - 32).max(0)),
    ))
}

fn union_rects(a: Rectangle<i32, Logical>, b: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    if a.size.w <= 0 || a.size.h <= 0 {
        return b;
    }
    if b.size.w <= 0 || b.size.h <= 0 {
        return a;
    }
    let min_x = a.loc.x.min(b.loc.x);
    let min_y = a.loc.y.min(b.loc.y);
    let max_x = (a.loc.x + a.size.w).max(b.loc.x + b.size.w);
    let max_y = (a.loc.y + a.size.h).max(b.loc.y + b.size.h);
    Rectangle::new((min_x, min_y).into(), (max_x - min_x, max_y - min_y).into())
}

pub(crate) fn should_auto_float_dialog(
    has_parent: bool,
    app_id: &str,
    min_size: Size<i32, Logical>,
    max_size: Size<i32, Logical>,
    viewport_size: Size<i32, Logical>,
) -> bool {
    if has_parent {
        return true;
    }
    if (min_size.w > 0 && max_size.w > 0 && min_size.w == max_size.w)
        || (min_size.h > 0 && max_size.h > 0 && min_size.h == max_size.h)
    {
        return true;
    }
    if (max_size.w > 0 && viewport_size.w > 0 && max_size.w < viewport_size.w * 2 / 3)
        || (max_size.h > 0 && viewport_size.h > 0 && max_size.h < viewport_size.h * 2 / 3)
    {
        return true;
    }
    let lower = app_id.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "org.veyra.appchooser"
            | "org.veyra.portaldialog"
            | "org.veyra.consentdialog"
            | "org.veyra.filechooser"
            | "org.veyra.polkitagent"
    ) || lower.starts_with("xdg-desktop-portal")
        || lower.starts_with("polkit-")
        || lower.starts_with("org.gnome.polkit")
}

fn window_title_and_app_id(window: &Window) -> (String, String) {
    window
        .toplevel()
        .map(|tl| {
            with_states(tl.wl_surface(), |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|m| m.lock().ok())
                    .map(|guard| {
                        (
                            guard.title.clone().unwrap_or_default(),
                            guard.app_id.clone().unwrap_or_default(),
                        )
                    })
                    .unwrap_or_default()
            })
        })
        .unwrap_or_default()
}

fn detect_resize_edge(
    rect: Rectangle<f64, Logical>,
    point: Point<f64, Logical>,
    layer: WindowLayer,
    outer_margin: f64,
    inner_margin: f64,
) -> Option<xdg_toplevel::ResizeEdge> {
    use xdg_toplevel::ResizeEdge;

    if rect.size.w <= 0.0 || rect.size.h <= 0.0 {
        return None;
    }

    let left = rect.loc.x;
    let right = rect.loc.x + rect.size.w;
    let top = rect.loc.y;
    let bottom = rect.loc.y + rect.size.h;

    match layer {
        WindowLayer::Maximized | WindowLayer::Fullscreen => None,
        WindowLayer::Tiled => {
            if point.y < top || point.y > bottom {
                return None;
            }
            if point.x >= left - outer_margin && point.x <= left + inner_margin {
                Some(ResizeEdge::Left)
            } else if point.x >= right - inner_margin && point.x <= right + outer_margin {
                Some(ResizeEdge::Right)
            } else {
                None
            }
        }
        WindowLayer::Floating => {
            if point.x < left - outer_margin
                || point.x > right + outer_margin
                || point.y < top - outer_margin
                || point.y > bottom + outer_margin
            {
                return None;
            }
            let on_left = point.x <= left + inner_margin;
            let on_right = point.x >= right - inner_margin;
            let on_top = point.y <= top + inner_margin;
            let on_bottom = point.y >= bottom - inner_margin;

            let corner_band = (14.0_f64).min(rect.size.w * 0.25).min(rect.size.h * 0.25);
            let near_top = point.y <= top + corner_band;
            let near_bottom = point.y >= bottom - corner_band;
            let near_left = point.x <= left + corner_band;
            let near_right = point.x >= right - corner_band;

            match (on_left, on_right, on_top, on_bottom) {
                (true, _, true, _) => Some(ResizeEdge::TopLeft),
                (true, _, _, true) => Some(ResizeEdge::BottomLeft),
                (_, true, true, _) => Some(ResizeEdge::TopRight),
                (_, true, _, true) => Some(ResizeEdge::BottomRight),
                (true, _, false, false) => {
                    if near_top {
                        Some(ResizeEdge::TopLeft)
                    } else if near_bottom {
                        Some(ResizeEdge::BottomLeft)
                    } else {
                        Some(ResizeEdge::Left)
                    }
                }
                (_, true, false, false) => {
                    if near_top {
                        Some(ResizeEdge::TopRight)
                    } else if near_bottom {
                        Some(ResizeEdge::BottomRight)
                    } else {
                        Some(ResizeEdge::Right)
                    }
                }
                (false, false, true, _) => {
                    if near_left {
                        Some(ResizeEdge::TopLeft)
                    } else if near_right {
                        Some(ResizeEdge::TopRight)
                    } else {
                        Some(ResizeEdge::Top)
                    }
                }
                (false, false, _, true) => {
                    if near_left {
                        Some(ResizeEdge::BottomLeft)
                    } else if near_right {
                        Some(ResizeEdge::BottomRight)
                    } else {
                        Some(ResizeEdge::Bottom)
                    }
                }
                (false, false, false, false) => None,
            }
        }
    }
}

fn compact_files_floating_rect(
    tiled_size: Size<i32, Logical>,
    usable: Rectangle<i32, Logical>,
) -> Rectangle<i32, Logical> {
    let base_w = f64::from(tiled_size.w.max(320));
    let base_h = f64::from(tiled_size.h.max(240));
    let max_w = f64::from((usable.size.w - 32).max(320));
    let max_h = f64::from((usable.size.h - 32).max(240));

    let mut scale = 0.62_f64;
    scale = scale.min(max_w / base_w).min(max_h / base_h);
    let min_scale = (560.0 / base_w).max(420.0 / base_h);
    if min_scale > scale {
        scale = min_scale.min(max_w / base_w).min(max_h / base_h);
    }

    let w = (base_w * scale).round() as i32;
    let h = (base_h * scale).round() as i32;
    let x = usable.loc.x + (usable.size.w - w - 36).max(16);
    let y = usable.loc.y + ((usable.size.h - h) / 2).max(16);
    Rectangle::new((x, y).into(), (w, h).into())
}

fn inspect_toplevel_dialog_hints(
    toplevel: &smithay::wayland::shell::xdg::ToplevelSurface,
) -> (bool, String, Size<i32, Logical>, Size<i32, Logical>) {
    let has_parent = toplevel.parent().is_some();
    with_states(toplevel.wl_surface(), |states| {
        let app_id = states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .and_then(|m| m.lock().ok())
            .and_then(|guard| guard.app_id.clone())
            .unwrap_or_default();
        let mut size_guard = states.cached_state.get::<SurfaceCachedState>();
        let cached = size_guard.current();
        (has_parent, app_id, cached.min_size, cached.max_size)
    })
}

fn configure_toplevel_for_placement(
    toplevel: &smithay::wayland::shell::xdg::ToplevelSurface,
    placement: &WindowPlacement<ObjectId>,
    bounds: Size<i32, Logical>,
    natural_size: bool,
    is_active_output: bool,
) {
    let target_size = placement.rect.size;
    toplevel.with_pending_state(|state| {
        state.bounds = Some(bounds);
        if placement.focused && is_active_output {
            state.states.set(xdg_toplevel::State::Activated);
        } else {
            state.states.unset(xdg_toplevel::State::Activated);
        }

        match placement.layer {
            WindowLayer::Tiled => {
                state.states.unset(xdg_toplevel::State::Maximized);
                state.states.unset(xdg_toplevel::State::Fullscreen);
                set_tiled_states(&mut state.states, true);
                state.size = Some(target_size);
            }
            WindowLayer::Floating => {
                state.states.unset(xdg_toplevel::State::Maximized);
                state.states.unset(xdg_toplevel::State::Fullscreen);
                set_tiled_states(&mut state.states, false);
                if natural_size {
                    state.size = None;
                } else if state.size.is_none() || state.size != Some(target_size) {
                    state.size = Some(target_size);
                }
            }
            WindowLayer::Maximized => {
                state.states.set(xdg_toplevel::State::Maximized);
                state.states.unset(xdg_toplevel::State::Fullscreen);
                set_tiled_states(&mut state.states, false);
                state.size = Some(target_size);
            }
            WindowLayer::Fullscreen => {
                state.states.set(xdg_toplevel::State::Fullscreen);
                state.states.unset(xdg_toplevel::State::Maximized);
                set_tiled_states(&mut state.states, false);
                state.size = Some(target_size);
            }
        }
    });

    if toplevel.is_initial_configure_sent() {
        toplevel.send_pending_configure();
    }
}

fn set_tiled_states(states: &mut smithay::wayland::shell::xdg::ToplevelStateSet, tiled: bool) {
    let edges = [
        xdg_toplevel::State::TiledLeft,
        xdg_toplevel::State::TiledRight,
        xdg_toplevel::State::TiledTop,
        xdg_toplevel::State::TiledBottom,
    ];
    for edge in edges {
        if tiled {
            states.set(edge);
        } else {
            states.unset(edge);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_open_animation_activates_increments_generation_and_settles() {
        let mut anim = WindowAnim {
            x: Spring::new_settled(0.0, WINDOW_SPRING_OMEGA),
            y: Spring::new_settled(0.0, WINDOW_SPRING_OMEGA),
            open_progress: Spring::new_settled_unit(1.0, WINDOW_OPEN_SPRING_OMEGA),
            open_generation: 0,
            has_shown: false,
            uses_camera: true,
            csd_geom_nudge: CsdGeomNudge::Idle,
        };
        assert!(!anim.is_active());

        let initial_gen = anim.open_generation;
        anim.has_shown = true;
        anim.x.jump_to(12.0);
        anim.y.jump_to(24.0);
        anim.open_progress.impulse_from(0.0, 1.0);
        anim.open_generation = anim.open_generation.wrapping_add(1).max(1);

        assert!(anim.is_active());
        assert!(
            !anim.y.is_active(),
            "open animation must not slide vertically"
        );
        assert_ne!(anim.open_generation, initial_gen);

        let mut saw_mid_alpha = false;
        let mut min_scale = f32::MAX;
        for _ in 0..120 {
            if anim.open_progress.tick(1.0 / 60.0) {
                anim.open_generation = anim.open_generation.wrapping_add(1).max(1);
            }
            let p = anim.open_progress.value().clamp(0.0, 1.0) as f32;
            let scale = WINDOW_POPIN_MIN_SCALE + (1.0 - WINDOW_POPIN_MIN_SCALE) * p;
            min_scale = min_scale.min(scale);
            if p > 0.70 && p < 0.98 {
                saw_mid_alpha = true;
            }
        }

        assert!(
            (WINDOW_POPIN_MIN_SCALE..0.95).contains(&min_scale),
            "open scale should smoothly pop in from {WINDOW_POPIN_MIN_SCALE}: min_scale={min_scale}"
        );
        assert!(
            saw_mid_alpha,
            "open_progress should smoothly traverse (0.70, 0.98) without early 0.65 snap"
        );
        assert!(!anim.is_active());
        assert!((anim.open_progress.value() - 1.0).abs() < 1e-4);
        assert_eq!(anim.y.value(), 24.0);
    }

    #[test]
    fn closing_window_progress_scales_down_fades_and_prunes() {
        let mut layout =
            FlowLayout::new("TEST-1", Rectangle::new((0, 0).into(), (1280, 800).into()));
        let mut progress = Spring::new_settled_unit(1.0, WINDOW_CLOSE_SPRING_OMEGA);
        progress.impulse_from(1.0, 0.0);

        layout.closing_windows.push(ClosingWindow {
            output_name: "TEST-1".to_string(),
            workspace: 0,
            uses_camera: true,
            base_x: 12.0,
            base_y: 12.0,
            size: (622, 776).into(),
            corner_radius: WINDOW_CORNER_RADIUS_LOGICAL,
            border_thickness: FOCUSED_BORDER_THICKNESS,
            border_color: FOCUSED_BORDER_COLOR,
            border_elem: None,
            surfaces: Vec::new(),
            progress,
            generation: 1,
        });
        let start = Instant::now();
        layout.last_anim_tick = Some(start);
        assert!(layout.has_active_animations());

        let mut now = start;
        let mut saw_mid = false;
        let mut last_gen = 1u16;
        for _ in 0..120 {
            now += std::time::Duration::from_millis(16);
            if !layout.tick_animations(now) && !layout.has_active_animations() {
                break;
            }
            if let Some(closing) = layout.closing_windows.first() {
                last_gen = closing.generation;
                let p = closing.progress.value() as f32;
                let scale = WINDOW_POPIN_MIN_SCALE + (1.0 - WINDOW_POPIN_MIN_SCALE) * p;
                assert!(
                    (WINDOW_POPIN_MIN_SCALE - 1e-3..=1.0).contains(&scale),
                    "closing scale out of bounds: {scale}"
                );
                if p > 0.15 && p < 0.85 {
                    saw_mid = true;
                }
            }
        }

        assert!(
            saw_mid,
            "closing progress should animate smoothly through (0.15, 0.85)"
        );
        assert!(
            last_gen > 1,
            "closing generation should increment across ticks"
        );
        assert!(
            layout.closing_windows.is_empty(),
            "settled closing window must be pruned automatically"
        );
        assert!(!layout.has_active_animations());
    }

    #[test]
    fn closing_floating_and_tiled_windows_partition_cleanly() {
        let mut layout =
            FlowLayout::new("TEST-1", Rectangle::new((0, 0).into(), (1280, 800).into()));
        let mut float_progress = Spring::new_settled_unit(1.0, WINDOW_CLOSE_SPRING_OMEGA);
        float_progress.impulse_from(1.0, 0.0);
        let mut tiled_progress = Spring::new_settled_unit(1.0, WINDOW_CLOSE_SPRING_OMEGA);
        tiled_progress.impulse_from(1.0, 0.0);

        // Floating window (e.g. org.veyra.FileChooser) does not use camera scroll
        layout.closing_windows.push(ClosingWindow {
            output_name: "TEST-1".to_string(),
            workspace: 0,
            uses_camera: false,
            base_x: 100.0,
            base_y: 40.0,
            size: (1080, 720).into(),
            corner_radius: WINDOW_CORNER_RADIUS_LOGICAL,
            border_thickness: FOCUSED_BORDER_THICKNESS,
            border_color: FOCUSED_BORDER_COLOR,
            border_elem: None,
            surfaces: Vec::new(),
            progress: float_progress,
            generation: 1,
        });
        // Tiled window underneath uses camera scroll
        layout.closing_windows.push(ClosingWindow {
            output_name: "TEST-1".to_string(),
            workspace: 0,
            uses_camera: true,
            base_x: 12.0,
            base_y: 12.0,
            size: (622, 776).into(),
            corner_radius: WINDOW_CORNER_RADIUS_LOGICAL,
            border_thickness: FOCUSED_BORDER_THICKNESS,
            border_color: FOCUSED_BORDER_COLOR,
            border_elem: None,
            surfaces: Vec::new(),
            progress: tiled_progress,
            generation: 1,
        });

        let floating_partition: Vec<_> = layout
            .closing_windows
            .iter()
            .filter(|c| !c.uses_camera)
            .collect();
        let tiled_partition: Vec<_> = layout
            .closing_windows
            .iter()
            .filter(|c| c.uses_camera)
            .collect();
        assert_eq!(floating_partition.len(), 1);
        assert_eq!(tiled_partition.len(), 1);
        assert_eq!(floating_partition[0].size, (1080, 720).into());
        assert_eq!(tiled_partition[0].size, (622, 776).into());

        let start = Instant::now();
        layout.last_anim_tick = Some(start);
        assert!(layout.has_active_animations());
        let mut now = start;
        for _ in 0..120 {
            now += std::time::Duration::from_millis(16);
            if !layout.tick_animations(now) && !layout.has_active_animations() {
                break;
            }
        }
        assert!(layout.closing_windows.is_empty());
        assert!(!layout.has_active_animations());
    }

    #[test]
    fn session_lock_clears_closing_windows_and_blocks_blur() {
        let mut layout =
            FlowLayout::new("TEST-1", Rectangle::new((0, 0).into(), (1280, 800).into()));
        let mut progress = Spring::new_settled(1.0, WINDOW_OPEN_SPRING_OMEGA);
        progress.impulse_from(1.0, 0.0);
        layout.closing_windows.push(ClosingWindow {
            output_name: "TEST-1".to_string(),
            workspace: 0,
            uses_camera: true,
            base_x: 0.0,
            base_y: 0.0,
            size: (640, 800).into(),
            corner_radius: WINDOW_CORNER_RADIUS_LOGICAL,
            border_thickness: FOCUSED_BORDER_THICKNESS,
            border_color: FOCUSED_BORDER_COLOR,
            border_elem: None,
            surfaces: Vec::new(),
            progress,
            generation: 1,
        });

        let output = Output::new(
            "TEST-1".to_string(),
            smithay::output::PhysicalProperties {
                size: (0, 0).into(),
                subpixel: smithay::output::Subpixel::Unknown,
                make: "Veyra".into(),
                model: "Test".into(),
            },
        );
        assert!(!layout.is_session_locked());
        layout.set_session_locked(true);
        assert!(layout.is_session_locked());
        assert!(layout.closing_windows.is_empty());
        assert!(!layout.has_blur_layer_surfaces(&output));
        assert_eq!(layout.lock_surface_count(), 0);

        layout.set_session_locked(false);
        assert!(!layout.is_session_locked());
    }

    #[test]
    fn workspace_slide_animates_full_height_bidirectionally_and_prunes_outgoing() {
        let mut layout =
            FlowLayout::new("TEST-1", Rectangle::new((0, 0).into(), (1280, 800).into()));
        let mut progress = Spring::new_settled_unit(1.0, WINDOW_OPEN_SPRING_OMEGA);
        progress.jump_to(1.0);

        // Switch 0 -> 1: incoming slides upward from +800 -> 0 while outgoing slides 0 -> -800.
        layout
            .active_flow_mut()
            .outgoing_ws_windows
            .push(OutgoingWorkspaceWindow {
                base_x: 12,
                base_y: 12,
                size: (622, 776).into(),
                fullscreen: false,
                corner_radius: WINDOW_CORNER_RADIUS_LOGICAL,
                border_thickness: FOCUSED_BORDER_THICKNESS,
                border_color: FOCUSED_BORDER_COLOR,
                border_elem: None,
                surfaces: Vec::new(),
                generation: 1,
            });
        layout.trigger_workspace_transition_for_output("TEST-1", 0, 1);
        assert_eq!(layout.active_flow().workspace_slide_y.value(), 800.0);
        assert_eq!(layout.active_flow().outgoing_ws_slide_start, 800.0);
        assert!(layout.has_active_animations());

        let start = Instant::now();
        layout.last_anim_tick = Some(start);
        let mut now = start;
        let mut saw_mid = false;
        for _ in 0..120 {
            now += std::time::Duration::from_millis(16);
            if !layout.tick_animations(now) && !layout.has_active_animations() {
                break;
            }
            let incoming_y = layout.active_flow().workspace_slide_y.value();
            let outgoing_dy = incoming_y - layout.active_flow().outgoing_ws_slide_start;
            if incoming_y > 100.0 && incoming_y < 700.0 {
                assert!(
                    outgoing_dy < -100.0 && outgoing_dy > -700.0,
                    "outgoing_dy should slide upward in lockstep: {outgoing_dy}"
                );
                saw_mid = true;
            }
        }
        assert!(
            saw_mid,
            "workspace 0 -> 1 should pass smoothly through intermediate y offsets"
        );
        assert!(
            layout.active_flow().outgoing_ws_windows.is_empty(),
            "settled workspace slide must prune outgoing snapshots"
        );
        assert_eq!(layout.active_flow().workspace_slide_y.value(), 0.0);
        assert!(!layout.has_active_animations());

        // Switch 1 -> 0: incoming slides downward from -800 -> 0 while outgoing slides 0 -> +800.
        layout
            .active_flow_mut()
            .outgoing_ws_windows
            .push(OutgoingWorkspaceWindow {
                base_x: 12,
                base_y: 12,
                size: (622, 776).into(),
                fullscreen: false,
                corner_radius: WINDOW_CORNER_RADIUS_LOGICAL,
                border_thickness: FOCUSED_BORDER_THICKNESS,
                border_color: FOCUSED_BORDER_COLOR,
                border_elem: None,
                surfaces: Vec::new(),
                generation: 1,
            });
        layout.trigger_workspace_transition_for_output("TEST-1", 1, 0);
        assert_eq!(layout.active_flow().workspace_slide_y.value(), -800.0);
        assert_eq!(layout.active_flow().outgoing_ws_slide_start, -800.0);

        now += std::time::Duration::from_millis(64);
        layout.last_anim_tick = Some(now);
        now += std::time::Duration::from_millis(64);
        assert!(layout.tick_animations(now));
        let incoming_y = layout.active_flow().workspace_slide_y.value();
        let outgoing_dy = incoming_y - layout.active_flow().outgoing_ws_slide_start;
        assert!(incoming_y > -800.0 && incoming_y < 0.0);
        assert!(outgoing_dy > 0.0 && outgoing_dy < 800.0);

        // Locking session must immediately clear outgoing snapshots and snap slide offset.
        layout.set_session_locked(true);
        assert!(layout.active_flow().outgoing_ws_windows.is_empty());
        assert_eq!(layout.active_flow().workspace_slide_y.value(), 0.0);
    }

    #[test]
    fn auto_float_dialog_detects_dialogs_and_keeps_normal_apps_tiled() {
        let vp: Size<i32, Logical> = (1280, 800).into();
        // Transient parent dialog
        assert!(should_auto_float_dialog(
            true,
            "org.example.App",
            (0, 0).into(),
            (0, 0).into(),
            vp
        ));
        // Fixed size (min == max)
        assert!(should_auto_float_dialog(
            false,
            "org.example.App",
            (460, 280).into(),
            (460, 280).into(),
            vp
        ));
        // Small max_size constraint
        assert!(should_auto_float_dialog(
            false,
            "org.example.App",
            (380, 240).into(),
            (540, 560).into(),
            vp
        ));
        // Known portal / polkit app IDs
        for id in [
            "org.veyra.AppChooser",
            "org.veyra.PortalDialog",
            "org.veyra.ConsentDialog",
            "org.veyra.FileChooser",
            "org.veyra.PolkitAgent",
            "xdg-desktop-portal-gtk",
            "polkit-gnome-authentication-agent-1",
            "org.gnome.PolicyKit1.AuthenticationAgent",
        ] {
            let expected = id != "org.gnome.PolicyKit1.AuthenticationAgent";
            assert_eq!(
                should_auto_float_dialog(false, id, (0, 0).into(), (0, 0).into(), vp),
                expected,
                "unexpected result for {id}"
            );
        }
        assert!(should_auto_float_dialog(
            false,
            "org.gnome.polkit-agent",
            (0, 0).into(),
            (0, 0).into(),
            vp
        ));
        // Normal resizable app stays tiled
        assert!(!should_auto_float_dialog(
            false,
            "org.veyra.Terminal",
            (200, 150).into(),
            (0, 0).into(),
            vp
        ));
    }

    #[test]
    fn compact_files_floating_rect_shrinks_and_right_aligns() {
        let usable = Rectangle::new((0, 44).into(), (2560, 1396).into());
        let tiled_size: Size<i32, Logical> = (2020, 1396).into();
        let rect = compact_files_floating_rect(tiled_size, usable);
        assert_eq!(rect.size.w, 1252);
        assert_eq!(rect.size.h, 866);
        let tiled_aspect = f64::from(tiled_size.w) / f64::from(tiled_size.h);
        let float_aspect = f64::from(rect.size.w) / f64::from(rect.size.h);
        assert!((tiled_aspect - float_aspect).abs() < 0.02);
        assert!(rect.loc.x + rect.size.w <= usable.loc.x + usable.size.w);
        assert!(rect.loc.y >= usable.loc.y);
    }

    #[test]
    fn detect_resize_edge_enforces_horizontal_only_for_tiled_and_all_edges_for_floating() {
        use xdg_toplevel::ResizeEdge;
        let rect = Rectangle::new((100.0, 50.0).into(), (800.0, 600.0).into());

        // Tiled: left and right hit; top, bottom, and interior rejected
        assert_eq!(
            detect_resize_edge(rect, (100.0, 300.0).into(), WindowLayer::Tiled, 4.0, 5.0),
            Some(ResizeEdge::Left)
        );
        assert_eq!(
            detect_resize_edge(rect, (901.0, 300.0).into(), WindowLayer::Tiled, 4.0, 5.0),
            Some(ResizeEdge::Right)
        );
        assert_eq!(
            detect_resize_edge(rect, (500.0, 50.0).into(), WindowLayer::Tiled, 4.0, 5.0),
            None
        );
        assert_eq!(
            detect_resize_edge(rect, (500.0, 650.0).into(), WindowLayer::Tiled, 4.0, 5.0),
            None
        );
        assert_eq!(
            detect_resize_edge(rect, (500.0, 300.0).into(), WindowLayer::Tiled, 4.0, 5.0),
            None
        );

        // Floating: all 4 edges + all 4 corners + interior rejected
        assert_eq!(
            detect_resize_edge(rect, (99.0, 300.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::Left)
        );
        assert_eq!(
            detect_resize_edge(rect, (901.0, 300.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::Right)
        );
        assert_eq!(
            detect_resize_edge(rect, (500.0, 49.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::Top)
        );
        assert_eq!(
            detect_resize_edge(rect, (500.0, 651.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::Bottom)
        );
        assert_eq!(
            detect_resize_edge(rect, (101.0, 51.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::TopLeft)
        );
        assert_eq!(
            detect_resize_edge(rect, (899.0, 51.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::TopRight)
        );
        assert_eq!(
            detect_resize_edge(rect, (101.0, 649.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::BottomLeft)
        );
        assert_eq!(
            detect_resize_edge(rect, (899.0, 649.0).into(), WindowLayer::Floating, 5.0, 6.0),
            Some(ResizeEdge::BottomRight)
        );
        assert_eq!(
            detect_resize_edge(rect, (500.0, 300.0).into(), WindowLayer::Floating, 5.0, 6.0),
            None
        );

        // Maximized and Fullscreen are never edge-resizable
        assert_eq!(
            detect_resize_edge(rect, (100.0, 300.0).into(), WindowLayer::Maximized, 5.0, 6.0),
            None
        );
        assert_eq!(
            detect_resize_edge(rect, (100.0, 300.0).into(), WindowLayer::Fullscreen, 5.0, 6.0),
            None
        );
    }

    #[test]
    fn compact_floating_overlay_skips_compositor_border() {
        let frameless_translucent = FloatingChromeHints {
            has_xdg_decoration: false,
            has_opaque_region: false,
            has_title: false,
        };
        let decorated = FloatingChromeHints {
            has_xdg_decoration: true,
            has_opaque_region: true,
            has_title: true,
        };
        let titled_csd = FloatingChromeHints {
            has_xdg_decoration: false,
            has_opaque_region: false,
            has_title: true,
        };

        let bar_rect = Rectangle::new((1160, 1280).into(), (240, 52).into());
        let bar = WindowPlacement {
            id: 1u32,
            rect: bar_rect,
            layer: WindowLayer::Floating,
            focused: true,
        };
        assert_eq!(
            border_thickness_for(&bar, bar_rect, frameless_translucent, true),
            0
        );

        let share_toolbar_rect = Rectangle::new((900, 16).into(), (682, 129).into());
        let share_toolbar = WindowPlacement {
            id: 2u32,
            rect: share_toolbar_rect,
            layer: WindowLayer::Floating,
            focused: true,
        };
        assert_eq!(
            border_thickness_for(&share_toolbar, share_toolbar_rect, frameless_translucent, true),
            0
        );

        let vertical_toolbar_rect = Rectangle::new((24, 300).into(), (84, 360).into());
        let vertical_toolbar = WindowPlacement {
            id: 3u32,
            rect: vertical_toolbar_rect,
            layer: WindowLayer::Floating,
            focused: true,
        };
        assert_eq!(
            border_thickness_for(&vertical_toolbar, vertical_toolbar_rect, frameless_translucent, true),
            0
        );

        let hud_card_rect = Rectangle::new((1120, 600).into(), (320, 210).into());
        let hud_card = WindowPlacement {
            id: 4u32,
            rect: hud_card_rect,
            layer: WindowLayer::Floating,
            focused: true,
        };
        assert_eq!(
            border_thickness_for(&hud_card, hud_card_rect, frameless_translucent, true),
            0
        );

        let consent_rect = Rectangle::new((1050, 600).into(), (460, 242).into());
        let consent = WindowPlacement {
            id: 5u32,
            rect: consent_rect,
            layer: WindowLayer::Floating,
            focused: true,
        };
        assert_eq!(
            border_thickness_for(&consent, consent_rect, decorated, true),
            FOCUSED_BORDER_THICKNESS
        );

        let regular_csd_rect = Rectangle::new((880, 420).into(), (800, 600).into());
        let regular_csd = WindowPlacement {
            id: 6u32,
            rect: regular_csd_rect,
            layer: WindowLayer::Floating,
            focused: true,
        };
        assert_eq!(
            border_thickness_for(&regular_csd, regular_csd_rect, titled_csd, true),
            FOCUSED_BORDER_THICKNESS
        );

        let titled_dialog_rect = Rectangle::new((939, 474).into(), (682, 491).into());
        let titled_dialog = WindowPlacement {
            id: 7u32,
            rect: titled_dialog_rect,
            layer: WindowLayer::Floating,
            focused: true,
        };
        assert_eq!(
            border_thickness_for(&titled_dialog, titled_dialog_rect, titled_csd, true),
            FOCUSED_BORDER_THICKNESS
        );

        let tiled = WindowPlacement {
            id: 8u32,
            rect: share_toolbar_rect,
            layer: WindowLayer::Tiled,
            focused: false,
        };
        assert_eq!(
            border_thickness_for(&tiled, share_toolbar_rect, frameless_translucent, true),
            UNFOCUSED_BORDER_THICKNESS
        );
    }

    #[test]
    fn csd_window_geometry_inset_aligns_render_origin_and_pointer_hit_testing() {
        let visual_loc: Point<i32, Logical> = (100, 68).into();
        let win_geom_loc: Point<i32, Logical> = (16, 24).into();
        let render_loc = window_surface_render_origin(visual_loc, win_geom_loc);
        assert_eq!(render_loc, (84, 44).into());

        // Top-level surface coordinate drawn at render_loc + local_pt maps back to local_pt.
        let button_local_pt: Point<f64, Logical> = (420.5, 110.25).into();
        let global_pointer = render_loc.to_f64() + button_local_pt;
        let hit_test_input = global_pointer - render_loc.to_f64();
        assert!((hit_test_input.x - button_local_pt.x).abs() < 1e-6);
        assert!((hit_test_input.y - button_local_pt.y).abs() < 1e-6);

        // Popup offset relative to parent geometry follows the same inverse relation.
        let popup_loc: Point<i32, Logical> = (200, 80).into();
        let popup_geom_loc: Point<i32, Logical> = (8, 8).into();
        let popup_render_offset = win_geom_loc + popup_loc - popup_geom_loc;
        let popup_origin = render_loc + popup_render_offset;
        assert_eq!(popup_origin, visual_loc + popup_loc - popup_geom_loc);

        // Windows with zero geometry inset keep render_loc == visual_loc.
        assert_eq!(
            window_surface_render_origin(visual_loc, (0, 0).into()),
            visual_loc
        );
    }
}
