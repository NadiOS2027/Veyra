//! `wl_compositor`, `wl_buffer`, `wl_shm`, `wp_fractional_scale_v1`, and
//! `wp_viewporter` protocol handlers.

use smithay::{
    backend::renderer::{
        BufferType, buffer_dimensions, buffer_type, sync::Fence, utils::on_commit_buffer_handler,
    },
    delegate_compositor, delegate_fractional_scale, delegate_shm, delegate_viewporter,
    desktop::{WindowSurfaceType, layer_map_for_output},
    input::pointer::CursorImageStatus,
    output::Output,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            Client, Resource,
            protocol::{wl_buffer, wl_surface::WlSurface},
        },
    },
    utils::{Point, Rectangle},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            BufferAssignment, CompositorClientState, CompositorHandler, CompositorState,
            SurfaceAttributes, add_blocker, add_pre_commit_hook, get_parent, with_states,
        },
        drm_syncobj::DrmSyncobjCachedState,
        fractional_scale::{FractionalScaleHandler, with_fractional_scale},
        shm::{ShmHandler, ShmState},
        viewporter::ViewportCachedState,
    },
};
use tracing::debug;

use crate::state::{ClientState, VeyraState};

impl CompositorHandler for VeyraState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("client must have ClientState")
            .compositor_state
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        self.send_surface_scale_preferences(surface);
        add_pre_commit_hook::<Self, _>(surface, |state, _dh, surface| {
            let acquire_point = with_states(surface, |states| {
                let mut cached = states.cached_state.get::<DrmSyncobjCachedState>();
                cached.pending().acquire_point.clone()
            });
            if let Some(acquire) = acquire_point
                && !acquire.is_signaled()
            {
                match acquire.generate_blocker() {
                    Ok((blocker, source)) => {
                        add_blocker(surface, blocker);
                        state.pending_sync_sources.push((surface.clone(), source));
                    }
                    Err(err) => {
                        tracing::warn!(
                            ?err,
                            "Failed creating DrmSyncPointBlocker; falling back to synchronous wait"
                        );
                        let _ = acquire.wait(100_000_000);
                    }
                }
            }
        });
    }

    fn commit(&mut self, surface: &WlSurface) {
        self.log_committed_buffer(surface);
        on_commit_buffer_handler::<Self>(surface);

        self.popups.commit(surface);

        if let Some(window) = self.layout.window_for_surface(surface) {
            let target_out = self.primary_output_for_window(&window);
            target_out.enter(surface);
            self.send_surface_scale_preferences_for_output(surface, &target_out);
            window.on_commit();

            if let Some(toplevel) = window.toplevel().cloned() {
                let surface_id = toplevel.wl_surface().id();
                if let Some(anchor) = self.resize_anchors.get(&surface_id).copied() {
                    let committed_size = window.geometry().size;
                    let mut new_loc = self
                        .layout
                        .window_visual_origin(&window)
                        .unwrap_or(anchor.initial_location);

                    use xdg_toplevel::ResizeEdge;
                    if matches!(
                        anchor.edges,
                        ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft
                    ) {
                        new_loc.x =
                            anchor.initial_location.x + (anchor.initial_size.w - committed_size.w);
                    }
                    if matches!(
                        anchor.edges,
                        ResizeEdge::Top | ResizeEdge::TopLeft | ResizeEdge::TopRight
                    ) {
                        new_loc.y =
                            anchor.initial_location.y + (anchor.initial_size.h - committed_size.h);
                    }
                    let adjusted: Point<i32, _> = (new_loc.x, new_loc.y).into();
                    self.layout
                        .update_floating_rect(&window, Rectangle::new(adjusted, committed_size));

                    if !anchor.active {
                        self.resize_anchors.remove(&surface_id);
                    }
                } else if self.layout.on_window_commit(&window) {
                    self.sync_keyboard_focus(self.layout.active_focused_window().as_ref());
                }

                if !toplevel.is_initial_configure_sent() {
                    toplevel.send_configure();
                }
            }
        } else if let Some(popup) = self
            .xdg_shell_state
            .popup_surfaces()
            .iter()
            .find(|p| p.wl_surface() == surface)
            && !popup.is_initial_configure_sent()
        {
            self.send_surface_scale_preferences(surface);
            let _ = popup.send_configure();
        } else if let Some(window) = {
            let root = root_surface_of(surface);
            (root != *surface)
                .then(|| self.layout.window_for_surface(&root))
                .flatten()
        } {
            let target_out = self.primary_output_for_window(&window);
            target_out.enter(surface);
            self.send_surface_scale_preferences_for_output(surface, &target_out);
            window.on_commit();
            if self.layout.on_window_commit(&window) {
                self.sync_keyboard_focus(self.layout.active_focused_window().as_ref());
            }
        } else if let Some(lock_out) = self.layout.output_for_lock_surface(surface) {
            lock_out.enter(surface);
            self.send_surface_scale_preferences_for_output(surface, &lock_out);
            self.sync_lock_keyboard_focus();
        } else if matches!(&self.cursor_status, CursorImageStatus::Surface(s) if s == surface) {
            let target_out = self.output_at_pointer();
            target_out.enter(surface);
            self.send_surface_scale_preferences_for_output(surface, &target_out);
            self.cursor_dirty = true;
        } else if self.dnd_icon.as_ref() == Some(surface) {
            let target_out = self.output_at_pointer();
            target_out.enter(surface);
            self.send_surface_scale_preferences_for_output(surface, &target_out);
            self.cursor_dirty = true;
        } else {
            let outs: Vec<Output> = self.layout.space().outputs().cloned().collect();
            for out in outs {
                let found_layer = {
                    let mut map = layer_map_for_output(&out);
                    let layer = map
                        .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                        .cloned();
                    if layer.is_some() {
                        map.arrange();
                    }
                    layer
                };
                if let Some(layer) = found_layer {
                    self.send_surface_scale_preferences_for_output(surface, &out);
                    self.recompute_usable_viewport(&out);
                    self.sync_layer_keyboard_focus();
                    let _ = layer.layer_surface().send_pending_configure();
                    break;
                }
            }
        }

        self.popups.cleanup();
        self.pending_redraw = true;
    }
}

fn root_surface_of(surface: &WlSurface) -> WlSurface {
    let mut cur = surface.clone();
    while let Some(parent) = get_parent(&cur) {
        cur = parent;
    }
    cur
}

impl VeyraState {
    fn log_committed_buffer(&self, surface: &WlSurface) {
        let info_snapshot = with_states(surface, |states| {
            let mut attrs_guard = states.cached_state.get::<SurfaceAttributes>();
            let attrs = attrs_guard.current();
            let buffer_scale = attrs.buffer_scale;

            let mut vp_guard = states.cached_state.get::<ViewportCachedState>();
            let vp_dst = vp_guard.current().dst;

            match &attrs.buffer {
                Some(BufferAssignment::NewBuffer(buf)) => {
                    let ty = match buffer_type(buf) {
                        Some(BufferType::Shm) => "shm",
                        Some(BufferType::Dma) => "dmabuf",
                        _ => "other",
                    };
                    let dims = buffer_dimensions(buf);
                    Some((ty, dims, buffer_scale, vp_dst))
                }
                _ => None,
            }
        });

        if let Some((kind, dims, buffer_scale, vp_dst)) = info_snapshot {
            debug!(
                buffer_type = kind,
                buffer_w = dims.map_or(0, |d| d.w),
                buffer_h = dims.map_or(0, |d| d.h),
                buffer_scale,
                viewport_dst = ?vp_dst,
                requested_client_scale = self.render_policy.preferred_client_scale,
                effective_strategy = ?self.render_policy.effective_strategy,
                "Client surface committed new buffer"
            );
        }
    }
}

impl BufferHandler for VeyraState {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for VeyraState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl FractionalScaleHandler for VeyraState {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let client_scale = self.render_policy.preferred_client_scale;
        with_states(&surface, |states| {
            with_fractional_scale(states, |fs| {
                fs.set_preferred_scale(client_scale);
            });
        });
    }
}

delegate_compositor!(VeyraState);
delegate_shm!(VeyraState);
delegate_fractional_scale!(VeyraState);
delegate_viewporter!(VeyraState);
