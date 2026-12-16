//! Interactive pointer grabs for window move and resize.

use smithay::{
    desktop::Window,
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
        GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent,
        GestureSwipeEndEvent, GestureSwipeUpdateEvent, GrabStartData as PointerGrabStartData,
        MotionEvent, PointerGrab, PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::{wayland_protocols::xdg::shell::server::xdg_toplevel, wayland_server::Resource},
    utils::{IsAlive, Logical, Point, Size},
    wayland::{compositor::with_states, shell::xdg::SurfaceCachedState},
};
use tracing::debug;

use crate::state::{ResizeAnchor, SurfaceFocus, VeyraState};

/// Interactive window move grab driven by `xdg_toplevel::move`.
pub struct MoveSurfaceGrab {
    pub start_data: PointerGrabStartData<VeyraState>,
    pub window: Window,
    pub initial_window_location: Point<i32, Logical>,
}

impl PointerGrab<VeyraState> for MoveSurfaceGrab {
    fn motion(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        _focus: Option<(SurfaceFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        handle.motion(data, None, event);

        if !self.window.alive() {
            handle.unset_grab(self, data, event.serial, event.time, true);
            return;
        }

        let delta = event.location - self.start_data.location;
        let new_loc: Point<i32, Logical> = (
            self.initial_window_location.x + delta.x.round() as i32,
            self.initial_window_location.y + delta.y.round() as i32,
        )
            .into();

        data.layout.move_floating_window(&self.window, new_loc);
        let size = data
            .layout
            .window_visual_rect(&self.window)
            .map(|r| r.size)
            .filter(|s| s.w > 0 && s.h > 0)
            .unwrap_or_else(|| self.window.geometry().size);
        let center: Point<f64, Logical> = (
            f64::from(new_loc.x) + f64::from(size.w.max(1)) * 0.5,
            f64::from(new_loc.y) + f64::from(size.h.max(1)) * 0.5,
        )
            .into();
        if let Some(target_out) = data.layout.output_for_point(center)
            && data.layout.output_name_for_window(&self.window) != Some(target_out.name().as_str())
        {
            data.transfer_floating_window_to_output(&self.window, &target_out, new_loc);
        }
        data.pending_redraw = true;
    }

    fn relative_motion(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        focus: Option<(SurfaceFocus, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if !handle.current_pressed().contains(&self.start_data.button) {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        details: AxisFrame,
    ) {
        handle.axis(data, details);
    }

    fn frame(&mut self, data: &mut VeyraState, handle: &mut PointerInnerHandle<'_, VeyraState>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event);
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event);
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event);
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event);
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event);
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event);
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event);
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event);
    }

    fn start_data(&self) -> &PointerGrabStartData<VeyraState> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut VeyraState) {
        data.set_compositor_cursor_override(None);
        debug!("MoveSurfaceGrab ended");
    }
}

/// Interactive resize behavior depending on whether the target window is floating or tiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeMode {
    Floating,
    TiledHorizontal,
}

/// Interactive window resize grab driven by border drag or `xdg_toplevel::resize`.
pub struct ResizeSurfaceGrab {
    pub start_data: PointerGrabStartData<VeyraState>,
    pub window: Window,
    pub mode: ResizeMode,
    pub edges: xdg_toplevel::ResizeEdge,
    pub initial_window_size: Size<i32, Logical>,
    pub initial_window_location: Point<i32, Logical>,
    pub last_window_size: Size<i32, Logical>,
}

impl ResizeSurfaceGrab {
    pub fn start(
        start_data: PointerGrabStartData<VeyraState>,
        window: Window,
        mode: ResizeMode,
        edges: xdg_toplevel::ResizeEdge,
        initial_window_location: Point<i32, Logical>,
        initial_window_size: Size<i32, Logical>,
    ) -> Self {
        Self {
            start_data,
            window,
            mode,
            edges,
            initial_window_size,
            initial_window_location,
            last_window_size: initial_window_size,
        }
    }
}

impl PointerGrab<VeyraState> for ResizeSurfaceGrab {
    fn motion(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        _focus: Option<(SurfaceFocus, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        handle.motion(data, None, event);

        let Some(toplevel) = self.window.toplevel() else {
            handle.unset_grab(self, data, event.serial, event.time, true);
            return;
        };
        if !self.window.alive() {
            handle.unset_grab(self, data, event.serial, event.time, true);
            return;
        }

        let delta = event.location - self.start_data.location;
        let dx = delta.x.round() as i32;
        let dy = delta.y.round() as i32;

        let (min_size, max_size) = with_states(toplevel.wl_surface(), |states| {
            let mut guard = states.cached_state.get::<SurfaceCachedState>();
            let cached = guard.current();
            (cached.min_size, cached.max_size)
        });

        use xdg_toplevel::ResizeEdge;
        if self.mode == ResizeMode::TiledHorizontal {
            let mut new_w = self.initial_window_size.w;
            match self.edges {
                ResizeEdge::Right | ResizeEdge::TopRight | ResizeEdge::BottomRight => {
                    new_w += dx;
                }
                ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft => {
                    new_w -= dx;
                }
                _ => {}
            }
            let min_w = min_size.w.max(160);
            let max_w = if max_size.w > 0 { max_size.w } else { i32::MAX };
            let clamped_w = new_w.clamp(min_w, max_w.max(min_w));
            if clamped_w != self.last_window_size.w {
                let anchor_right = matches!(
                    self.edges,
                    ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft
                );
                if let Some(applied_w) =
                    data.layout
                        .resize_tiled_column_width(&self.window, clamped_w, anchor_right)
                {
                    self.last_window_size.w = applied_w;
                    data.pending_redraw = true;
                }
            }
            return;
        }

        let mut new_w = self.initial_window_size.w;
        let mut new_h = self.initial_window_size.h;

        match self.edges {
            ResizeEdge::Right | ResizeEdge::TopRight | ResizeEdge::BottomRight => {
                new_w += dx;
            }
            ResizeEdge::Left | ResizeEdge::TopLeft | ResizeEdge::BottomLeft => {
                new_w -= dx;
            }
            _ => {}
        }
        match self.edges {
            ResizeEdge::Bottom | ResizeEdge::BottomLeft | ResizeEdge::BottomRight => {
                new_h += dy;
            }
            ResizeEdge::Top | ResizeEdge::TopLeft | ResizeEdge::TopRight => {
                new_h -= dy;
            }
            _ => {}
        }

        let min_w = min_size.w.max(120);
        let min_h = min_size.h.max(80);
        let max_w = if max_size.w > 0 { max_size.w } else { i32::MAX };
        let max_h = if max_size.h > 0 { max_size.h } else { i32::MAX };

        let clamped_w = new_w.clamp(min_w, max_w.max(min_w));
        let clamped_h = new_h.clamp(min_h, max_h.max(min_h));
        let target_size: Size<i32, Logical> = (clamped_w, clamped_h).into();

        if target_size != self.last_window_size {
            self.last_window_size = target_size;
            let surface_id = toplevel.wl_surface().id();
            data.resize_anchors.insert(
                surface_id,
                ResizeAnchor {
                    edges: self.edges,
                    initial_location: self.initial_window_location,
                    initial_size: self.initial_window_size,
                    active: true,
                },
            );
            toplevel.with_pending_state(|state| {
                state.states.set(xdg_toplevel::State::Resizing);
                state.size = Some(target_size);
            });
            toplevel.send_pending_configure();
        }
    }

    fn relative_motion(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        focus: Option<(SurfaceFocus, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if !handle.current_pressed().contains(&self.start_data.button) {
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        details: AxisFrame,
    ) {
        handle.axis(data, details);
    }

    fn frame(&mut self, data: &mut VeyraState, handle: &mut PointerInnerHandle<'_, VeyraState>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event);
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event);
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event);
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event);
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event);
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event);
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event);
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut VeyraState,
        handle: &mut PointerInnerHandle<'_, VeyraState>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event);
    }

    fn start_data(&self) -> &PointerGrabStartData<VeyraState> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut VeyraState) {
        data.set_compositor_cursor_override(None);
        if let Some(toplevel) = self.window.toplevel() {
            let surface_id = toplevel.wl_surface().id();
            if let Some(anchor) = data.resize_anchors.get_mut(&surface_id) {
                anchor.active = false;
            }
            toplevel.with_pending_state(|state| {
                state.states.unset(xdg_toplevel::State::Resizing);
                if self.mode == ResizeMode::Floating {
                    state.size = Some(self.last_window_size);
                }
            });
            toplevel.send_pending_configure();
        }
        debug!("ResizeSurfaceGrab ended");
    }
}
