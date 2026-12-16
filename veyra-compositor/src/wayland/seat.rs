//! `wl_seat` and `wl_data_device` protocol handlers, plus `SurfaceFocus` wrapper
//! supporting both toplevel and popup seat grabs.

use std::borrow::Cow;

use smithay::{
    delegate_cursor_shape, delegate_data_control, delegate_data_device, delegate_ext_data_control,
    delegate_seat,
    desktop::PopupKind,
    input::{
        Seat, SeatHandler, SeatState,
        keyboard::{KeyboardTarget, KeysymHandle, ModifiersState},
        pointer::{
            AxisFrame, ButtonEvent, CursorImageStatus, GestureHoldBeginEvent, GestureHoldEndEvent,
            GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent,
            GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent, MotionEvent,
            PointerTarget, RelativeMotionEvent,
        },
        touch::{
            DownEvent, MotionEvent as TouchMotionEvent, OrientationEvent, ShapeEvent, TouchTarget,
            UpEvent,
        },
    },
    reexports::wayland_server::{
        Resource,
        protocol::{wl_data_source::WlDataSource, wl_surface::WlSurface},
    },
    utils::{IsAlive, Serial},
    wayland::{
        seat::WaylandFocus,
        selection::{
            SelectionHandler, SelectionSource, SelectionTarget,
            data_device::{
                ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
            },
            ext_data_control::{
                DataControlHandler as ExtDataControlHandler,
                DataControlState as ExtDataControlState,
            },
            wlr_data_control::{
                DataControlHandler, DataControlState as WlrDataControlState,
            },
        },
        tablet_manager::TabletSeatHandler,
        text_input::TextInputSeat,
    },
};

use crate::state::{SurfaceFocus, VeyraState};

impl From<WlSurface> for SurfaceFocus {
    fn from(surface: WlSurface) -> Self {
        Self(surface)
    }
}

impl From<PopupKind> for SurfaceFocus {
    fn from(popup: PopupKind) -> Self {
        Self(popup.wl_surface().clone())
    }
}

impl IsAlive for SurfaceFocus {
    fn alive(&self) -> bool {
        self.0.alive()
    }
}

impl WaylandFocus for SurfaceFocus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        Some(Cow::Borrowed(&self.0))
    }
}

impl KeyboardTarget<VeyraState> for SurfaceFocus {
    fn enter(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        KeyboardTarget::enter(&self.0, seat, data, keys, serial);
        if data.is_session_locked() {
            seat.text_input().leave();
            seat.text_input().set_focus(None);
        }
    }

    fn leave(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, serial: Serial) {
        KeyboardTarget::leave(&self.0, seat, data, serial);
    }

    fn key(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        key: KeysymHandle<'_>,
        state: smithay::backend::input::KeyState,
        serial: Serial,
        time: u32,
    ) {
        KeyboardTarget::key(&self.0, seat, data, key, state, serial, time);
    }

    fn modifiers(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        modifiers: ModifiersState,
        serial: Serial,
    ) {
        KeyboardTarget::modifiers(&self.0, seat, data, modifiers, serial);
    }
}

impl PointerTarget<VeyraState> for SurfaceFocus {
    fn enter(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, event: &MotionEvent) {
        PointerTarget::enter(&self.0, seat, data, event);
    }

    fn leave(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, serial: Serial, time: u32) {
        PointerTarget::leave(&self.0, seat, data, serial, time);
    }

    fn motion(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, event: &MotionEvent) {
        PointerTarget::motion(&self.0, seat, data, event);
    }

    fn relative_motion(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &RelativeMotionEvent,
    ) {
        PointerTarget::relative_motion(&self.0, seat, data, event);
    }

    fn button(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, event: &ButtonEvent) {
        PointerTarget::button(&self.0, seat, data, event);
    }

    fn axis(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, details: AxisFrame) {
        PointerTarget::axis(&self.0, seat, data, details);
    }

    fn frame(&self, seat: &Seat<VeyraState>, data: &mut VeyraState) {
        PointerTarget::frame(&self.0, seat, data);
    }

    fn gesture_swipe_begin(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GestureSwipeBeginEvent,
    ) {
        PointerTarget::gesture_swipe_begin(&self.0, seat, data, event);
    }

    fn gesture_swipe_update(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GestureSwipeUpdateEvent,
    ) {
        PointerTarget::gesture_swipe_update(&self.0, seat, data, event);
    }

    fn gesture_swipe_end(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GestureSwipeEndEvent,
    ) {
        PointerTarget::gesture_swipe_end(&self.0, seat, data, event);
    }

    fn gesture_pinch_begin(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GesturePinchBeginEvent,
    ) {
        PointerTarget::gesture_pinch_begin(&self.0, seat, data, event);
    }

    fn gesture_pinch_update(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GesturePinchUpdateEvent,
    ) {
        PointerTarget::gesture_pinch_update(&self.0, seat, data, event);
    }

    fn gesture_pinch_end(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GesturePinchEndEvent,
    ) {
        PointerTarget::gesture_pinch_end(&self.0, seat, data, event);
    }

    fn gesture_hold_begin(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GestureHoldBeginEvent,
    ) {
        PointerTarget::gesture_hold_begin(&self.0, seat, data, event);
    }

    fn gesture_hold_end(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &GestureHoldEndEvent,
    ) {
        PointerTarget::gesture_hold_end(&self.0, seat, data, event);
    }
}

impl TouchTarget<VeyraState> for SurfaceFocus {
    fn down(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, event: &DownEvent, seq: Serial) {
        TouchTarget::down(&self.0, seat, data, event, seq);
    }

    fn up(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, event: &UpEvent, seq: Serial) {
        TouchTarget::up(&self.0, seat, data, event, seq);
    }

    fn motion(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &TouchMotionEvent,
        seq: Serial,
    ) {
        TouchTarget::motion(&self.0, seat, data, event, seq);
    }

    fn frame(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, seq: Serial) {
        TouchTarget::frame(&self.0, seat, data, seq);
    }

    fn cancel(&self, seat: &Seat<VeyraState>, data: &mut VeyraState, seq: Serial) {
        TouchTarget::cancel(&self.0, seat, data, seq);
    }

    fn shape(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &ShapeEvent,
        seq: Serial,
    ) {
        TouchTarget::shape(&self.0, seat, data, event, seq);
    }

    fn orientation(
        &self,
        seat: &Seat<VeyraState>,
        data: &mut VeyraState,
        event: &OrientationEvent,
        seq: Serial,
    ) {
        TouchTarget::orientation(&self.0, seat, data, event, seq);
    }
}

impl SeatHandler for VeyraState {
    type KeyboardFocus = SurfaceFocus;
    type PointerFocus = SurfaceFocus;
    type TouchFocus = SurfaceFocus;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&SurfaceFocus>) {
        let client = focused.and_then(|s| s.0.client());
        smithay::wayland::selection::data_device::set_data_device_focus(
            &self.display_handle,
            seat,
            client,
        );
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        if let CursorImageStatus::Surface(ref surface) = image {
            let target_out = self.output_at_pointer();
            target_out.enter(surface);
            self.send_surface_scale_preferences_for_output(surface, &target_out);
        }
        self.cursor_status = image;
        self.cursor_dirty = true;
    }

    fn led_state_changed(
        &mut self,
        _seat: &Seat<Self>,
        _led_state: smithay::input::keyboard::LedState,
    ) {
        self.keyboard_led_dirty = true;
    }
}

impl TabletSeatHandler for VeyraState {}

impl SelectionHandler for VeyraState {
    type SelectionUserData = ();

    fn new_selection(
        &mut self,
        ty: SelectionTarget,
        source: Option<SelectionSource>,
        _seat: Seat<Self>,
    ) {
        if ty == SelectionTarget::Clipboard
            && !self.is_session_locked()
            && let Some(source) = source
        {
            let mime_types = source.mime_types();
            if !mime_types.is_empty() {
                self.pending_ipc_events
                    .push(crate::ipc::serialize_clipboard_changed(&mime_types));
            }
        }
    }
}

impl ClientDndGrabHandler for VeyraState {
    fn started(
        &mut self,
        _source: Option<WlDataSource>,
        icon: Option<WlSurface>,
        _seat: Seat<Self>,
    ) {
        if let Some(ref surface) = icon {
            let target_out = self.output_at_pointer();
            target_out.enter(surface);
            self.send_surface_scale_preferences_for_output(surface, &target_out);
        }
        self.dnd_icon = icon;
        self.cursor_dirty = true;
    }

    fn dropped(&mut self, _target: Option<WlSurface>, _validated: bool, _seat: Seat<Self>) {
        self.dnd_icon = None;
        self.cursor_dirty = true;
    }
}
impl ServerDndGrabHandler for VeyraState {}

impl DataDeviceHandler for VeyraState {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl DataControlHandler for VeyraState {
    fn data_control_state(&self) -> &WlrDataControlState {
        &self.data_control_state
    }
}

impl ExtDataControlHandler for VeyraState {
    fn data_control_state(&self) -> &ExtDataControlState {
        &self.ext_data_control_state
    }
}

delegate_seat!(VeyraState);
delegate_data_device!(VeyraState);
delegate_data_control!(VeyraState);
delegate_ext_data_control!(VeyraState);
delegate_cursor_shape!(VeyraState);
