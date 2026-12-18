//! `zwlr-virtual-pointer-unstable-v1` (v2) protocol handler for remote desktop pointer injection.
//!
//! Translates virtual pointer relative/absolute motion, button clicks, and scroll axis
//! frames into `VeyraState` seat pointer events, respecting Flow multi-output bounds and
//! fail-closed session lock policy (`allow_remote_lock_screen`).

use std::sync::Mutex;

use smithay::{
    backend::input::{Axis, AxisSource, ButtonState},
    input::pointer::AxisFrame,
    output::Output,
    reexports::{
        wayland_protocols_wlr::virtual_pointer::v1::server::{
            zwlr_virtual_pointer_manager_v1::{self, ZwlrVirtualPointerManagerV1},
            zwlr_virtual_pointer_v1::{self, ZwlrVirtualPointerV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, WEnum,
            protocol::wl_pointer,
        },
    },
    utils::Point,
};
use tracing::debug;

use crate::state::VeyraState;

#[derive(Debug, Default)]
struct PendingVirtualAxis {
    has_events: bool,
    time: u32,
    source: Option<AxisSource>,
    horizontal: f64,
    vertical: f64,
    horizontal_v120: Option<i32>,
    vertical_v120: Option<i32>,
    stop_horizontal: bool,
    stop_vertical: bool,
}

/// Per-resource state attached to each `zwlr_virtual_pointer_v1` instance.
#[derive(Debug)]
pub struct VirtualPointerData {
    output: Option<Output>,
    pending_axis: Mutex<PendingVirtualAxis>,
}

impl VirtualPointerData {
    fn new(output: Option<Output>) -> Self {
        Self {
            output,
            pending_axis: Mutex::new(PendingVirtualAxis::default()),
        }
    }

    fn reset_pending_axis(&self) {
        let mut pending = self
            .pending_axis
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *pending = PendingVirtualAxis::default();
    }
}

impl GlobalDispatch<ZwlrVirtualPointerManagerV1, ()> for VeyraState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrVirtualPointerManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for VeyraState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ZwlrVirtualPointerManagerV1,
        request: zwlr_virtual_pointer_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointer { id, .. } => {
                data_init.init(id, VirtualPointerData::new(None));
            }
            zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointerWithOutput {
                output,
                id,
                ..
            } => {
                let bound_output = output.as_ref().and_then(Output::from_resource);
                data_init.init(id, VirtualPointerData::new(bound_output));
            }
            zwlr_virtual_pointer_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

fn map_button_state(state: WEnum<wl_pointer::ButtonState>) -> Option<ButtonState> {
    match state.into_result() {
        Ok(wl_pointer::ButtonState::Pressed) => Some(ButtonState::Pressed),
        Ok(wl_pointer::ButtonState::Released) => Some(ButtonState::Released),
        _ => None,
    }
}

fn map_axis(axis: WEnum<wl_pointer::Axis>) -> Option<Axis> {
    match axis.into_result() {
        Ok(wl_pointer::Axis::VerticalScroll) => Some(Axis::Vertical),
        Ok(wl_pointer::Axis::HorizontalScroll) => Some(Axis::Horizontal),
        _ => None,
    }
}

fn map_axis_source(source: WEnum<wl_pointer::AxisSource>) -> Option<AxisSource> {
    match source.into_result() {
        Ok(wl_pointer::AxisSource::Wheel) => Some(AxisSource::Wheel),
        Ok(wl_pointer::AxisSource::Finger) => Some(AxisSource::Finger),
        Ok(wl_pointer::AxisSource::Continuous) => Some(AxisSource::Continuous),
        Ok(wl_pointer::AxisSource::WheelTilt) => Some(AxisSource::WheelTilt),
        _ => None,
    }
}

impl Dispatch<ZwlrVirtualPointerV1, VirtualPointerData> for VeyraState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _pointer: &ZwlrVirtualPointerV1,
        request: zwlr_virtual_pointer_v1::Request,
        data: &VirtualPointerData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, zwlr_virtual_pointer_v1::Request::Destroy) {
            data.reset_pending_axis();
            return;
        }

        if state.is_session_locked() && !state.allow_remote_lock_screen {
            debug!("Ignoring zwlr_virtual_pointer_v1 request while session locked");
            data.reset_pending_axis();
            return;
        }

        match request {
            zwlr_virtual_pointer_v1::Request::Motion { time, dx, dy } => {
                state.record_user_activity();
                crate::input::process_pointer_motion_relative(
                    state,
                    (dx, dy).into(),
                    (dx, dy).into(),
                    time,
                    u64::from(time) * 1000,
                );
            }
            zwlr_virtual_pointer_v1::Request::MotionAbsolute {
                time,
                x,
                y,
                x_extent,
                y_extent,
            } => {
                if x_extent == 0 || y_extent == 0 {
                    return;
                }
                let rect = data
                    .output
                    .as_ref()
                    .and_then(|o| state.layout.output_geometry(o))
                    .map(|r| r.to_f64())
                    .unwrap_or_else(|| state.pointer_bounds_logical());
                let norm_x = (f64::from(x) / f64::from(x_extent)).clamp(0.0, 1.0);
                let norm_y = (f64::from(y) / f64::from(y_extent)).clamp(0.0, 1.0);
                let target = Point::from((
                    rect.loc.x + norm_x * rect.size.w,
                    rect.loc.y + norm_y * rect.size.h,
                ));
                let pos = state.clamp_point_to_outputs(target);
                state.record_user_activity();
                crate::input::process_pointer_motion_at(state, pos, time);
            }
            zwlr_virtual_pointer_v1::Request::Button {
                time,
                button,
                state: btn_state,
            } => {
                if let Some(mapped) = map_button_state(btn_state) {
                    state.record_user_activity();
                    crate::input::process_pointer_button(state, button, mapped, time);
                }
            }
            zwlr_virtual_pointer_v1::Request::AxisSource { axis_source } => {
                if let Some(source) = map_axis_source(axis_source) {
                    let mut pending = data
                        .pending_axis
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    pending.source = Some(source);
                }
            }
            zwlr_virtual_pointer_v1::Request::Axis { time, axis, value } => {
                if let Some(axis) = map_axis(axis) {
                    let mut pending = data
                        .pending_axis
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    pending.has_events = true;
                    pending.time = time;
                    match axis {
                        Axis::Horizontal => pending.horizontal += value,
                        Axis::Vertical => pending.vertical += value,
                    }
                }
            }
            zwlr_virtual_pointer_v1::Request::AxisDiscrete {
                time,
                axis,
                value,
                discrete,
            } => {
                if let Some(axis) = map_axis(axis) {
                    let mut pending = data
                        .pending_axis
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    pending.has_events = true;
                    pending.time = time;
                    let v120 = discrete.saturating_mul(120);
                    match axis {
                        Axis::Horizontal => {
                            pending.horizontal += value;
                            pending.horizontal_v120 =
                                Some(pending.horizontal_v120.unwrap_or(0).saturating_add(v120));
                        }
                        Axis::Vertical => {
                            pending.vertical += value;
                            pending.vertical_v120 =
                                Some(pending.vertical_v120.unwrap_or(0).saturating_add(v120));
                        }
                    }
                }
            }
            zwlr_virtual_pointer_v1::Request::AxisStop { time, axis } => {
                if let Some(axis) = map_axis(axis) {
                    let mut pending = data
                        .pending_axis
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    pending.has_events = true;
                    pending.time = time;
                    match axis {
                        Axis::Horizontal => pending.stop_horizontal = true,
                        Axis::Vertical => pending.stop_vertical = true,
                    }
                }
            }
            zwlr_virtual_pointer_v1::Request::Frame => {
                let pending = {
                    let mut guard = data
                        .pending_axis
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    std::mem::take(&mut *guard)
                };
                if pending.has_events {
                    let mut frame = AxisFrame::new(pending.time);
                    if let Some(source) = pending.source {
                        frame = frame.source(source);
                    }
                    if pending.horizontal != 0.0 {
                        frame = frame.value(Axis::Horizontal, pending.horizontal);
                    }
                    if let Some(v120) = pending.horizontal_v120 {
                        frame = frame.v120(Axis::Horizontal, v120);
                    }
                    if pending.vertical != 0.0 {
                        frame = frame.value(Axis::Vertical, pending.vertical);
                    }
                    if let Some(v120) = pending.vertical_v120 {
                        frame = frame.v120(Axis::Vertical, v120);
                    }
                    if pending.stop_horizontal {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if pending.stop_vertical {
                        frame = frame.stop(Axis::Vertical);
                    }
                    state.record_user_activity();
                    crate::input::process_virtual_pointer_axis(state, frame);
                }
            }
            zwlr_virtual_pointer_v1::Request::Destroy => {}
            _ => {}
        }
    }
}
