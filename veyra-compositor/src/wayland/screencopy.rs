//! `zwlr-screencopy-unstable-v1` protocol handler with fail-closed lock-screen enforcement.

use std::{
    collections::HashMap,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use smithay::{
    backend::{
        allocator::{Buffer as _, Fourcc, dmabuf::Dmabuf},
        renderer::{
            Bind, ExportMem, Offscreen,
            damage::OutputDamageTracker,
            element::{
                Kind,
                surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
            },
            gles::{GlesRenderer, GlesTexture},
        },
    },
    output::Output,
    reexports::{
        wayland_protocols_wlr::screencopy::v1::server::{
            zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
            zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            protocol::{wl_buffer, wl_shm},
        },
    },
    utils::{Buffer as BufferCoord, Logical, Physical, Point, Rectangle, Scale, Size, Transform},
    wayland::{
        dmabuf::get_dmabuf,
        shm::{with_buffer_contents, with_buffer_contents_mut},
    },
};
use tracing::{debug, warn};

use crate::{prism::VeyraEffectPipeline, state::VeyraState};

/// Destination buffer supplied by a `zwlr_screencopy_frame_v1` client.
#[derive(Debug, Clone)]
pub enum ScreencopyTarget {
    Shm(wl_buffer::WlBuffer),
    Dmabuf(Dmabuf),
}

/// Queued `zwlr_screencopy_frame_v1` copy operation waiting for the next frame readout.
#[derive(Debug, Clone)]
pub struct PendingScreencopy {
    pub frame: ZwlrScreencopyFrameV1,
    pub target: ScreencopyTarget,
    pub output: Output,
    pub rect: Rectangle<i32, Physical>,
    pub stride: u32,
    pub overlay_cursor: bool,
    pub with_damage: bool,
}

/// Queued offscreen preview snapshot request for the currently focused toplevel window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingWindowPreview {
    pub max_width: i32,
    pub max_height: i32,
}

#[derive(Debug)]
pub struct ScreencopyFrameData {
    output: Output,
    rect: Rectangle<i32, Physical>,
    stride: u32,
    overlay_cursor: bool,
    valid: bool,
    copied: AtomicBool,
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for VeyraState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrScreencopyManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for VeyraState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => {
                let target_output =
                    Output::from_resource(&output).unwrap_or_else(|| state.output.clone());
                let phys_size = output_physical_size(state, &target_output);
                let rect = Rectangle::from_size(phys_size);
                init_screencopy_frame(
                    state,
                    data_init,
                    frame,
                    target_output,
                    rect,
                    overlay_cursor != 0,
                );
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                x,
                y,
                width,
                height,
            } => {
                let target_output =
                    Output::from_resource(&output).unwrap_or_else(|| state.output.clone());
                let phys_size = output_physical_size(state, &target_output);
                let scale = state.policy_for_output(&target_output).requested_scale;
                let logical_req =
                    Rectangle::<i32, Logical>::new((x, y).into(), (width, height).into());
                let phys_req = logical_req.to_physical_precise_round(Scale::from(scale));
                let clamped = phys_req
                    .intersection(Rectangle::from_size(phys_size))
                    .unwrap_or_else(|| Rectangle::new((0, 0).into(), (0, 0).into()));
                init_screencopy_frame(
                    state,
                    data_init,
                    frame,
                    target_output,
                    clamped,
                    overlay_cursor != 0,
                );
            }
            zwlr_screencopy_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ScreencopyFrameData> for VeyraState {
    fn request(
        state: &mut Self,
        _client: &Client,
        frame: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        data: &ScreencopyFrameData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer } => {
                queue_screencopy_copy(state, frame, data, buffer, false);
            }
            zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => {
                queue_screencopy_copy(state, frame, data, buffer, true);
            }
            zwlr_screencopy_frame_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

/// Return whether screencopy requests targeting `output_name` must fail closed while locked.
pub(crate) fn is_screencopy_lock_blocked(state: &VeyraState, output_name: &str) -> bool {
    state.is_session_locked()
        && !(state.allow_remote_lock_screen && state.virtual_outputs.contains(output_name))
}

fn queue_screencopy_copy(
    state: &mut VeyraState,
    frame: &ZwlrScreencopyFrameV1,
    data: &ScreencopyFrameData,
    buffer: wl_buffer::WlBuffer,
    with_damage: bool,
) {
    if data.copied.swap(true, Ordering::SeqCst) {
        frame.post_error(
            zwlr_screencopy_frame_v1::Error::AlreadyUsed,
            "screencopy frame already used",
        );
        return;
    }
    let dmabuf_opt = get_dmabuf(&buffer).ok().cloned();
    if !data.valid || is_screencopy_lock_blocked(state, &data.output.name()) {
        frame.failed();
        return;
    }

    let target = if let Some(dmabuf) = dmabuf_opt {
        let size = dmabuf.size();
        if size.w != data.rect.size.w || size.h != data.rect.size.h {
            frame.post_error(
                zwlr_screencopy_frame_v1::Error::InvalidBuffer,
                "screencopy linux_dmabuf buffer dimensions mismatch",
            );
            return;
        }
        ScreencopyTarget::Dmabuf(dmabuf)
    } else {
        let ok_buf = with_buffer_contents(&buffer, |_, _, spec| {
            spec.format == wl_shm::Format::Argb8888
                && spec.width == data.rect.size.w
                && spec.height == data.rect.size.h
                && spec.stride >= data.stride as i32
        })
        .unwrap_or(false);
        if !ok_buf {
            frame.post_error(
                zwlr_screencopy_frame_v1::Error::InvalidBuffer,
                "screencopy wl_shm buffer dimensions/format mismatch",
            );
            return;
        }
        ScreencopyTarget::Shm(buffer)
    };

    state.pending_screencopies.push(PendingScreencopy {
        frame: frame.clone(),
        target,
        output: data.output.clone(),
        rect: data.rect,
        stride: data.stride,
        overlay_cursor: data.overlay_cursor,
        with_damage,
    });
    state.pending_redraw = true;
}

fn output_physical_size(state: &VeyraState, output: &Output) -> Size<i32, Physical> {
    state.policy_for_output(output).physical_size
}

fn init_screencopy_frame(
    state: &VeyraState,
    data_init: &mut DataInit<'_, VeyraState>,
    frame_new: New<ZwlrScreencopyFrameV1>,
    output: Output,
    rect: Rectangle<i32, Physical>,
    overlay_cursor: bool,
) {
    let valid = !is_screencopy_lock_blocked(state, &output.name())
        && rect.size.w > 0
        && rect.size.h > 0;
    let stride = (rect.size.w.max(0) as u32) * 4;
    let frame = data_init.init(
        frame_new,
        ScreencopyFrameData {
            output,
            rect,
            stride,
            overlay_cursor,
            valid,
            copied: AtomicBool::new(false),
        },
    );
    if !valid {
        debug!(
            ?rect,
            locked = state.is_session_locked(),
            "Failing zwlr_screencopy_frame_v1 fail-closed"
        );
        frame.failed();
        return;
    }
    frame.buffer(
        wl_shm::Format::Argb8888,
        rect.size.w as u32,
        rect.size.h as u32,
        stride,
    );
    if frame.version() >= 3 {
        if state.dmabuf_global.is_some() && rect.loc == (0, 0).into() {
            frame.linux_dmabuf(
                Fourcc::Xrgb8888 as u32,
                rect.size.w as u32,
                rect.size.h as u32,
            );
        }
        frame.buffer_done();
    }
}

pub(crate) fn timestamp_parts(state: &VeyraState) -> (u32, u32, u32) {
    let elapsed = state.elapsed();
    let secs = elapsed.as_secs();
    let tv_sec_hi = (secs >> 32) as u32;
    let tv_sec_lo = (secs & 0xFFFF_FFFF) as u32;
    let tv_nsec = elapsed.subsec_nanos();
    (tv_sec_hi, tv_sec_lo, tv_nsec)
}

pub(crate) fn finish_screencopy_frame(req: &PendingScreencopy, ts: (u32, u32, u32)) {
    req.frame.flags(zwlr_screencopy_frame_v1::Flags::empty());
    if req.with_damage {
        req.frame.damage(
            0,
            0,
            req.rect.size.w.max(0) as u32,
            req.rect.size.h.max(0) as u32,
        );
    }
    req.frame.ready(ts.0, ts.1, ts.2);
}

fn write_solid_argb_to_shm(
    req: &PendingScreencopy,
    buffer: &wl_buffer::WlBuffer,
    pixel_bgra: [u8; 4],
    ts: (u32, u32, u32),
) {
    let w = req.rect.size.w.max(0) as usize;
    let h = req.rect.size.h.max(0) as usize;
    let write_res = with_buffer_contents_mut(buffer, |ptr, len, spec| {
        let stride = spec.stride.max(0) as usize;
        for row in 0..h {
            let row_start = row.saturating_mul(stride);
            if row_start + w * 4 > len {
                break;
            }
            // SAFETY: Bounds checked against `len` bytes of the mapped shm pool.
            let slice = unsafe { std::slice::from_raw_parts_mut(ptr.add(row_start), w * 4) };
            for px in slice.chunks_exact_mut(4) {
                px.copy_from_slice(&pixel_bgra);
            }
        }
    });
    match write_res {
        Ok(()) => finish_screencopy_frame(req, ts),
        Err(err) => {
            warn!(?err, "Failed writing screencopy solid pixels to wl_shm");
            req.frame.failed();
        }
    }
}

/// Fulfill pending `zwlr_screencopy_frame_v1` capture requests by rendering the
/// active output scene via `GlesRenderer` into an offscreen target and copying the
/// requested physical region into each client's `wl_shm` buffer.
pub fn fulfill_pending_screencopies_gles(
    renderer: &mut GlesRenderer,
    state: &mut VeyraState,
    effects: Option<&VeyraEffectPipeline>,
    clear_color: [f32; 4],
) {
    let pending = std::mem::take(&mut state.pending_screencopies);
    if pending.is_empty() {
        return;
    }

    let ts = timestamp_parts(state);
    let mut rendered_outputs: HashMap<String, GlesTexture> = HashMap::new();
    for mut req in pending {
        if !req.frame.is_alive() {
            continue;
        }
        let out_name = req.output.name();
        if is_screencopy_lock_blocked(state, &out_name) {
            req.frame.failed();
            continue;
        }

        if let ScreencopyTarget::Dmabuf(ref mut dmabuf) = req.target {
            let phys_size = output_physical_size(state, &req.output);
            let output_scale = Scale::from(state.policy_for_output(&req.output).requested_scale);
            let out_transform = req.output.current_transform();
            let elements =
                state
                    .layout
                    .render_elements(renderer, &req.output, output_scale, effects);
            let mut tracker = OutputDamageTracker::new(phys_size, output_scale, out_transform);
            let render_ok = {
                let mut fb = match renderer.bind(dmabuf) {
                    Ok(fb) => fb,
                    Err(err) => {
                        warn!(?err, "Failed binding DMABUF screencopy target");
                        req.frame.failed();
                        continue;
                    }
                };
                match tracker.render_output(renderer, &mut fb, 0, &elements, clear_color) {
                    Ok(res) => {
                        drop(fb);
                        crate::prism::wait_sync_point(&res.sync, renderer, res.damage.is_some());
                        Ok(())
                    }
                    Err(err) => Err(err),
                }
            };
            match render_ok {
                Ok(()) => finish_screencopy_frame(&req, ts),
                Err(err) => {
                    warn!(?err, "GLES DMABUF screencopy render_output failed");
                    req.frame.failed();
                }
            }
            continue;
        }

        let ScreencopyTarget::Shm(ref buffer) = req.target else {
            continue;
        };

        if state.idle.dpms_off && !state.virtual_outputs.contains(&out_name) {
            write_solid_argb_to_shm(&req, buffer, [0, 0, 0, 255], ts);
            continue;
        }

        if !rendered_outputs.contains_key(&out_name) {
            let phys_size = output_physical_size(state, &req.output);
            let buf_size: Size<i32, BufferCoord> = (phys_size.w, phys_size.h).into();
            let output_scale = Scale::from(state.policy_for_output(&req.output).requested_scale);
            let mut tex =
                match Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size)
                {
                    Ok(t) => t,
                    Err(err) => {
                        warn!(?err, "Failed allocating GLES screencopy offscreen target");
                        req.frame.failed();
                        continue;
                    }
                };
            let elements =
                state
                    .layout
                    .render_elements(renderer, &req.output, output_scale, effects);
            let mut tracker = OutputDamageTracker::new(phys_size, output_scale, Transform::Normal);
            let render_ok = {
                let mut fb = match renderer.bind(&mut tex) {
                    Ok(fb) => fb,
                    Err(err) => {
                        warn!(?err, "Failed binding GLES screencopy framebuffer");
                        req.frame.failed();
                        continue;
                    }
                };
                match tracker.render_output(renderer, &mut fb, 0, &elements, clear_color) {
                    Ok(res) => {
                        drop(fb);
                        crate::prism::wait_sync_point(&res.sync, renderer, res.damage.is_some());
                        Ok(())
                    }
                    Err(err) => Err(err),
                }
            };
            if let Err(err) = render_ok {
                warn!(?err, "GLES screencopy offscreen render_output failed");
                req.frame.failed();
                continue;
            }
            rendered_outputs.insert(out_name.clone(), tex);
        }

        let Some(tex) = rendered_outputs.get(&out_name) else {
            req.frame.failed();
            continue;
        };
        let copy_rect: Rectangle<i32, BufferCoord> = Rectangle::new(
            (req.rect.loc.x, req.rect.loc.y).into(),
            (req.rect.size.w, req.rect.size.h).into(),
        );
        let mapping = match renderer.copy_texture(tex, copy_rect, Fourcc::Abgr8888) {
            Ok(m) => m,
            Err(err) => {
                warn!(?err, "copy_texture failed for screencopy");
                req.frame.failed();
                continue;
            }
        };
        let rgba_bytes = match renderer.map_texture(&mapping) {
            Ok(b) => b,
            Err(err) => {
                warn!(?err, "map_texture failed for screencopy");
                req.frame.failed();
                continue;
            }
        };

        let w = req.rect.size.w.max(0) as usize;
        let h = req.rect.size.h.max(0) as usize;
        let write_res = with_buffer_contents_mut(buffer, |ptr, len, spec| {
            let dst_stride = spec.stride.max(0) as usize;
            let src_stride = w * 4;
            for row in 0..h {
                let src_start = row * src_stride;
                let dst_start = row * dst_stride;
                if src_start + src_stride > rgba_bytes.len() || dst_start + src_stride > len {
                    break;
                }
                // SAFETY: Bounds validated above against mapped `rgba_bytes` and shm `len`.
                let dst_row =
                    unsafe { std::slice::from_raw_parts_mut(ptr.add(dst_start), src_stride) };
                for (dst_px, src_px) in dst_row
                    .chunks_exact_mut(4)
                    .zip(rgba_bytes[src_start..src_start + src_stride].chunks_exact(4))
                {
                    // Fourcc::Abgr8888 is RGBA bytes; wl_shm::Format::Argb8888 on little-endian is BGRA.
                    dst_px[0] = src_px[2];
                    dst_px[1] = src_px[1];
                    dst_px[2] = src_px[0];
                    dst_px[3] = 255;
                }
            }
        });
        match write_res {
            Ok(()) => {
                finish_screencopy_frame(&req, ts);
                if state.virtual_outputs.contains(&out_name) {
                    state.send_frame_callbacks(&req.output);
                }
            }
            Err(err) => {
                warn!(?err, "with_buffer_contents_mut failed for screencopy");
                req.frame.failed();
            }
        }
    }
}

/// Deterministic headless fulfillment for `tests/headless_protocol.rs`:
/// fails closed while session-locked, otherwise writes opaque non-zero BGRA pixels.
pub fn fulfill_pending_screencopies_headless(state: &mut VeyraState) {
    let pending = std::mem::take(&mut state.pending_screencopies);
    if pending.is_empty() {
        return;
    }
    let ts = timestamp_parts(state);
    for req in pending {
        if !req.frame.is_alive() {
            continue;
        }
        let out_name = req.output.name();
        if is_screencopy_lock_blocked(state, &out_name) {
            req.frame.failed();
            continue;
        }
        let bgra = if state.idle.dpms_off && !state.virtual_outputs.contains(&out_name) {
            [0u8, 0, 0, 255]
        } else {
            // Non-zero BGRA pixel matching clear color aesthetic
            [41u8, 31, 25, 255]
        };
        match req.target {
            ScreencopyTarget::Shm(ref buffer) => write_solid_argb_to_shm(&req, buffer, bgra, ts),
            ScreencopyTarget::Dmabuf(_) => req.frame.failed(),
        }
    }
}

fn preview_output_path(wayland_display: &str, slot: u64) -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let clean_disp: String = wayland_display
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    base.join(format!("veyra-window-preview-{clean_disp}-{}.bmp", slot & 1))
}

/// Encode tightly packed RGBA (`Fourcc::Abgr8888`) rows into a 32-bit top-down BGRA BMP.
pub fn encode_topdown_bgra_bmp(width: u32, height: u32, rgba_bytes: &[u8]) -> Option<Vec<u8>> {
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    let pixel_bytes = w.checked_mul(h)?.checked_mul(4)?;
    if rgba_bytes.len() < pixel_bytes {
        return None;
    }
    let file_size = u32::try_from(54usize.checked_add(pixel_bytes)?).ok()?;
    let image_size = u32::try_from(pixel_bytes).ok()?;
    let neg_height = -(i32::try_from(height).ok()?);

    let mut out = Vec::with_capacity(54 + pixel_bytes);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&neg_height.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for px in rgba_bytes[..pixel_bytes].chunks_exact(4) {
        out.push(px[2]);
        out.push(px[1]);
        out.push(px[0]);
        out.push(255);
    }
    Some(out)
}

fn write_preview_bmp_atomic(path: &Path, bmp_bytes: &[u8]) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("/tmp"));
    let tmp = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("preview.bmp")
    ));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bmp_bytes)?;
    f.flush()?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Render only the focused window surface tree offscreen (unobstructed by panels or popouts)
/// and emit a `window_preview` IPC event pointing at the updated BMP thumbnail.
pub fn fulfill_pending_window_preview_gles(renderer: &mut GlesRenderer, state: &mut VeyraState) {
    let Some(req) = state.pending_window_preview.take() else {
        return;
    };
    if state.is_session_locked() || state.idle.dpms_off {
        return;
    }
    let Some((win_id, wl_surface, geo)) = state.layout.focused_window_preview_target() else {
        return;
    };
    if geo.size.w <= 0 || geo.size.h <= 0 {
        return;
    }

    let scale_f = (f64::from(req.max_width) / f64::from(geo.size.w))
        .min(f64::from(req.max_height) / f64::from(geo.size.h))
        .clamp(0.05, 1.0);
    let cap_w = ((f64::from(geo.size.w) * scale_f).round() as i32).clamp(1, req.max_width);
    let cap_h = ((f64::from(geo.size.h) * scale_f).round() as i32).clamp(1, req.max_height);

    let buf_size: Size<i32, BufferCoord> = (cap_w, cap_h).into();
    let mut tex = match Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size)
    {
        Ok(t) => t,
        Err(err) => {
            warn!(?err, "Failed allocating window preview offscreen texture");
            return;
        }
    };

    let render_scale = Scale::from(scale_f);
    let origin = Point::<i32, Logical>::from((-geo.loc.x, -geo.loc.y))
        .to_physical_precise_round(render_scale);
    let elements =
        render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
            renderer,
            &wl_surface,
            origin,
            render_scale,
            1.0,
            Kind::Unspecified,
        );
    let cap_phys: Size<i32, Physical> = (cap_w, cap_h).into();
    let mut tracker = OutputDamageTracker::new(cap_phys, render_scale, Transform::Normal);
    let render_res = {
        let mut fb = match renderer.bind(&mut tex) {
            Ok(fb) => fb,
            Err(err) => {
                warn!(?err, "Failed binding window preview offscreen framebuffer");
                return;
            }
        };
        match tracker.render_output(renderer, &mut fb, 0, &elements, [0.10, 0.10, 0.13, 1.0]) {
            Ok(res) => {
                drop(fb);
                crate::prism::wait_sync_point(&res.sync, renderer, res.damage.is_some());
                Ok(())
            }
            Err(err) => Err(err),
        }
    };
    if let Err(err) = render_res {
        warn!(?err, "Window preview offscreen render failed");
        return;
    }

    let copy_rect: Rectangle<i32, BufferCoord> = Rectangle::from_size(buf_size);
    let mapping = match renderer.copy_texture(&tex, copy_rect, Fourcc::Abgr8888) {
        Ok(m) => m,
        Err(err) => {
            warn!(?err, "copy_texture failed for window preview");
            return;
        }
    };
    let rgba_bytes = match renderer.map_texture(&mapping) {
        Ok(b) => b,
        Err(err) => {
            warn!(?err, "map_texture failed for window preview");
            return;
        }
    };
    let Some(bmp) = encode_topdown_bgra_bmp(cap_w as u32, cap_h as u32, rgba_bytes) else {
        return;
    };

    let next_seq = state.preview_seq.wrapping_add(1);
    let out_path = preview_output_path(&state.socket_name, next_seq & 1);
    if let Err(err) = write_preview_bmp_atomic(&out_path, &bmp) {
        warn!(path = %out_path.display(), ?err, "Failed writing window preview BMP");
        return;
    }

    state.preview_seq = next_seq;
    let path_str = out_path.to_string_lossy();
    state
        .pending_ipc_events
        .push(crate::ipc::serialize_window_preview(
            &win_id,
            &path_str,
            cap_w,
            cap_h,
            state.preview_seq,
        ));
}

#[cfg(test)]
mod tests {
    use super::{encode_topdown_bgra_bmp, preview_output_path};

    #[test]
    fn preview_output_path_alternates_ping_pong_slots() {
        let p0 = preview_output_path("wayland-1", 0);
        let p1 = preview_output_path("wayland-1", 1);
        let p2 = preview_output_path("wayland-1", 2);
        assert!(p0.ends_with("veyra-window-preview-wayland-1-0.bmp"));
        assert!(p1.ends_with("veyra-window-preview-wayland-1-1.bmp"));
        assert_eq!(p0, p2);
    }

    #[test]
    fn encodes_topdown_bgra_bmp_with_expected_header_and_pixels() {
        let rgba = [
            10u8, 20, 30, 128, // pixel 0: R=10, G=20, B=30
            200u8, 100, 50, 255, // pixel 1: R=200, G=100, B=50
        ];
        let bmp = encode_topdown_bgra_bmp(2, 1, &rgba).expect("valid 2x1 BMP");
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 8);
        let width = i32::from_le_bytes(bmp[18..22].try_into().unwrap());
        let height = i32::from_le_bytes(bmp[22..26].try_into().unwrap());
        assert_eq!(width, 2);
        assert_eq!(height, -1);
        assert_eq!(&bmp[54..62], &[30, 20, 10, 255, 50, 100, 200, 255]);
    }
}
