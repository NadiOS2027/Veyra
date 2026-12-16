//! `zwlr-export-dmabuf-unstable-v1` protocol handler for zero-copy GPU screen capture.
//!
//! Exports GPU-resident `Dmabuf` frames (for both physical DRM outputs and dynamic
//! virtual outputs) to authorized capture clients such as Sunshine (`capture = wlr`),
//! respecting session lock policy (`allow_remote_lock_screen`).

use smithay::{
    backend::allocator::{Buffer as _, dmabuf::Dmabuf},
    output::Output,
    reexports::{
        rustix::fs::fstat,
        wayland_protocols_wlr::export_dmabuf::v1::server::{
            zwlr_export_dmabuf_frame_v1::{self, CancelReason, Flags, ZwlrExportDmabufFrameV1},
            zwlr_export_dmabuf_manager_v1::{self, ZwlrExportDmabufManagerV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
        },
    },
};
use tracing::{debug, warn};

use crate::state::VeyraState;

/// Queued `zwlr_export_dmabuf_frame_v1` capture operation waiting for the next output frame.
#[derive(Debug, Clone)]
pub struct PendingDmabufExport {
    pub frame: ZwlrExportDmabufFrameV1,
    pub output: Output,
    pub overlay_cursor: bool,
}

impl GlobalDispatch<ZwlrExportDmabufManagerV1, ()> for VeyraState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrExportDmabufManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrExportDmabufManagerV1, ()> for VeyraState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &ZwlrExportDmabufManagerV1,
        request: zwlr_export_dmabuf_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_export_dmabuf_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => {
                let target_output =
                    Output::from_resource(&output).unwrap_or_else(|| state.output.clone());
                let frame_res = data_init.init(frame, ());
                if state.is_session_locked() && !state.allow_remote_lock_screen {
                    debug!(
                        output = %target_output.name(),
                        "Cancelling zwlr_export_dmabuf capture while session locked"
                    );
                    frame_res.cancel(CancelReason::Temporary);
                    return;
                }
                state.pending_dmabuf_exports.push(PendingDmabufExport {
                    frame: frame_res,
                    output: target_output,
                    overlay_cursor: overlay_cursor != 0,
                });
                state.pending_redraw = true;
            }
            zwlr_export_dmabuf_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl Dispatch<ZwlrExportDmabufFrameV1, ()> for VeyraState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _frame: &ZwlrExportDmabufFrameV1,
        request: zwlr_export_dmabuf_frame_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_export_dmabuf_frame_v1::Request::Destroy = request {}
    }
}

/// Split compositor elapsed duration into Wayland `(tv_sec_hi, tv_sec_lo, tv_nsec)`.
pub fn timestamp_parts(state: &VeyraState) -> (u32, u32, u32) {
    let elapsed = state.start_time.elapsed();
    let secs = elapsed.as_secs();
    ((secs >> 32) as u32, (secs & 0xFFFF_FFFF) as u32, elapsed.subsec_nanos())
}

/// Emit `frame`, `object*`, and `ready` events for a GPU-backed `Dmabuf` onto `frame`.
pub fn send_dmabuf_frame(
    frame: &ZwlrExportDmabufFrameV1,
    dmabuf: &Dmabuf,
    ts: (u32, u32, u32),
) {
    if !frame.is_alive() {
        return;
    }

    let size = dmabuf.size();
    let w = size.w.max(0) as u32;
    let h = size.h.max(0) as u32;
    if w == 0 || h == 0 {
        frame.cancel(CancelReason::Permanent);
        return;
    }

    let fmt = dmabuf.format();
    let fourcc = fmt.code as u32;
    let modifier: u64 = fmt.modifier.into();
    let mod_high = (modifier >> 32) as u32;
    let mod_low = (modifier & 0xFFFF_FFFF) as u32;

    let handles: Vec<_> = dmabuf.handles().collect();
    let offsets: Vec<u32> = dmabuf.offsets().collect();
    let strides: Vec<u32> = dmabuf.strides().collect();
    let plane_count = handles.len().min(offsets.len()).min(strides.len());

    if plane_count == 0 || plane_count > 4 {
        warn!(plane_count, "Unsupported DMABUF plane count for export");
        frame.cancel(CancelReason::Temporary);
        return;
    }

    frame.frame(
        w,
        h,
        0,
        0,
        0,
        Flags::Transient,
        fourcc,
        mod_high,
        mod_low,
        plane_count as u32,
    );

    for idx in 0..plane_count {
        let fd = handles[idx];
        let offset = offsets[idx];
        let stride = strides[idx];
        let byte_size = fstat(fd)
            .ok()
            .and_then(|st| u32::try_from(st.st_size).ok())
            .filter(|&sz| sz > 0)
            .unwrap_or_else(|| stride.saturating_mul(h));
        frame.object(idx as u32, fd, byte_size, offset, stride, idx as u32);
    }

    frame.ready(ts.0, ts.1, ts.2);
}

/// Deterministic headless handler for `tests/headless_protocol.rs` (cancels cleanly
/// with `Temporary` because headless has no GBM GPU allocator).
pub fn fulfill_pending_dmabuf_exports_headless(state: &mut VeyraState) {
    let pending = std::mem::take(&mut state.pending_dmabuf_exports);
    for req in pending {
        if req.frame.is_alive() {
            req.frame.cancel(CancelReason::Temporary);
        }
    }
}
