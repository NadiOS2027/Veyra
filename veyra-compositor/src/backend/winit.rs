//! Nested `winit` + `GlesRenderer` backend for Phase 2 Prism evaluation.

use std::{
    os::{fd::OwnedFd, unix::fs::MetadataExt},
    time::{Duration, Instant},
};

use smithay::{
    backend::{
        drm::DrmDeviceFd,
        egl::EGLDevice,
        renderer::{ImportDma, ImportEgl, gles::GlesRenderer},
        winit::{self, WinitEvent, WinitGraphicsBackend},
    },
    reexports::{
        calloop::{
            EventLoop,
            signals::{Signal, Signals},
        },
        wayland_server::Display,
    },
    utils::DeviceFd,
};
use tracing::{debug, info, warn};

use crate::{
    handoff::HandoffConfig,
    input::process_input_event,
    ipc::{IpcServer, default_ipc_socket_path},
    prism::PrismPipeline,
    state::{
        AsLoopData, LoopData, PrismConfig, VeyraState, register_wayland_sources,
        spawn_optional_client,
    },
};

const CLEAR_COLOR: [f32; 4] = [0.10, 0.12, 0.16, 1.0];

struct WinitSession {
    backend: WinitGraphicsBackend<GlesRenderer>,
    pipeline: PrismPipeline,
    swap_interval_configured: bool,
    surface_bound: bool,
}

struct WinitLoopData {
    loop_data: LoopData,
    session: WinitSession,
    redraw_requested: bool,
    rendered_initial_frame: bool,
}

impl AsLoopData for WinitLoopData {
    fn loop_data_mut(&mut self) -> &mut LoopData {
        &mut self.loop_data
    }

    fn after_dispatch(&mut self) {
        process_pending_dmabuf_imports(&mut self.session, &mut self.loop_data);
    }
}

/// Run the nested `winit` Wayland compositor until exit is requested via window
/// close, `Ctrl+Shift+Escape`, `SIGINT`, or `SIGTERM`.
#[allow(clippy::too_many_arguments)]
pub fn run_winit_compositor(
    socket_name: Option<&str>,
    spawn_cmd: &[String],
    probe_egl_wl_display: bool,
    enable_dmabuf: bool,
    mut prism_config: PrismConfig,
    ready_fd: Option<i32>,
    start_locked: bool,
    handoff: HandoffConfig,
    num_lock_override: Option<bool>,
) -> anyhow::Result<()> {
    let mut event_loop: EventLoop<'static, WinitLoopData> = EventLoop::try_new()?;
    let loop_signal = event_loop.get_signal();

    let (mut backend, winit_events) = winit::init::<GlesRenderer>()
        .map_err(|err| anyhow::anyhow!("failed to initialize winit backend: {err}"))?;

    let mut display: Display<VeyraState> = Display::new()?;
    let display_handle = display.handle();

    if probe_egl_wl_display {
        match backend.renderer().bind_wl_display(&display_handle) {
            Ok(()) => info!("Bound EGL wl_display capability probe"),
            Err(err) => warn!(
                ?err,
                "EGL wl_display binding unavailable; continuing with wl_shm/dmabuf paths"
            ),
        }
    }

    let bound_socket = register_wayland_sources(&mut event_loop, &mut display, socket_name)?;

    let initial_size = backend.window_size();
    let host_scale = backend.scale_factor();
    if prism_config.requested_scale.is_none() {
        prism_config.requested_scale = Some(host_scale);
    }
    backend
        .window()
        .set_title(&format!("Veyra Nested ({bound_socket})"));

    let mut state = VeyraState::new(
        display_handle,
        loop_signal.clone(),
        "veyra-winit-0",
        initial_size,
        prism_config,
        bound_socket.clone(),
    )?;
    if start_locked {
        state.layout.set_session_locked(true);
        state.pending_redraw = true;
    }
    state.greeter_mode = handoff.greeter_mode;
    state.apply_startup_num_lock(handoff.greeter_mode, num_lock_override);

    if enable_dmabuf {
        configure_dmabuf(&mut backend, &mut state);
    } else {
        info!("zwp_linux_dmabuf_v1 disabled via --disable-dmabuf");
    }

    let pipeline = PrismPipeline::new(&state.output, &state.render_policy);
    let ipc_path = default_ipc_socket_path(&bound_socket);
    let mut ipc_server = IpcServer::bind(ipc_path.clone())?;
    crate::readiness::notify_ready(&bound_socket, &ipc_path, ready_fd);

    info!(
        wayland_display = %bound_socket,
        ipc_socket = %ipc_path.display(),
        physical_w = initial_size.w,
        physical_h = initial_size.h,
        host_scale_factor = host_scale,
        requested_scale = state.render_policy.requested_scale,
        requested_mode = ?state.render_policy.requested_mode,
        effective_strategy = ?state.render_policy.effective_strategy,
        preferred_client_scale = state.render_policy.preferred_client_scale,
        preferred_buffer_scale = state.render_policy.preferred_buffer_scale,
        logical_w = state.output_geometry.logical_size_i32().w,
        logical_h = state.output_geometry.logical_size_i32().h,
        target_w = state.render_policy.render_target_size.w,
        target_h = state.render_policy.render_target_size.h,
        estimated_mb = state.render_policy.estimated_target_bytes / (1024 * 1024),
        fallback_reason = ?state.render_policy.fallback_reason,
        dmabuf_enabled = state.dmabuf_global.is_some(),
        syncobj_enabled = state.syncobj_state.is_some(),
        "Veyra nested compositor ready"
    );
    info!(
        "Shortcuts: Super+D / Super+Space (Launcher) | Super+H/L/K/J (Flow Focus) | Super+C (Center) | Shift+Super+H/L (Move Col) | Super+R (Width) | Super+S (Stack) | Super+F (Float) | Super+1..0 / Super+Up/Down (Workspaces)"
    );
    info!(
        "Shortcuts: Super+P (Prism A/B) | Super+M (Max) | Super+N (Full) | Super+X (Close) | Super+Q (Lock) | Super+Escape (Quit)"
    );
    info!(
        "Run in another terminal: WAYLAND_DISPLAY={bound_socket} wayland-info | grep -E \"wl_compositor|wl_shm|xdg_wm_base|wl_seat|wl_output|zwp_linux_dmabuf_v1|wp_fractional_scale_manager_v1|wp_viewporter\""
    );
    info!(
        "Run smoke client:       WAYLAND_DISPLAY={bound_socket} cargo run --example shm_smoke_client"
    );

    let session = WinitSession {
        backend,
        pipeline,
        swap_interval_configured: false,
        surface_bound: false,
    };

    let handle = event_loop.handle();
    handle.insert_source(
        Signals::new(&[Signal::SIGINT, Signal::SIGTERM])?,
        |signal, _, data| {
            info!(?signal, "Received termination signal; shutting down");
            data.loop_data.state.loop_signal.stop();
        },
    )?;

    handle
        .insert_source(winit_events, |event, _, data| match event {
            WinitEvent::Resized { size, scale_factor } => {
                debug!(
                    physical_w = size.w,
                    physical_h = size.h,
                    scale_factor,
                    "Host winit window resized"
                );
                data.loop_data.state.update_output_size(size, scale_factor);
                data.loop_data.state.notify_all_surfaces_scale_preferences();
                data.loop_data.state.pending_redraw = true;
                if !data.redraw_requested {
                    data.session.backend.window().request_redraw();
                    data.redraw_requested = true;
                }
            }
            WinitEvent::Input(input_event) => {
                process_input_event(&mut data.loop_data.state, input_event);
                data.loop_data.state.pending_redraw = true;
                if !data.redraw_requested {
                    data.session.backend.window().request_redraw();
                    data.redraw_requested = true;
                }
            }
            WinitEvent::Focus(focused) => {
                debug!(focused, "Host winit window focus changed");
            }
            WinitEvent::CloseRequested => {
                info!("Host winit window close requested; stopping compositor");
                data.loop_data.state.loop_signal.stop();
            }
            WinitEvent::Redraw => {
                data.redraw_requested = false;
                data.loop_data.state.prune_dead_lock_surfaces();
                process_pending_dmabuf_imports(&mut data.session, &mut data.loop_data);
                let anim_stepped = data.loop_data.state.layout.tick_animations(Instant::now());
                if data.loop_data.state.pending_redraw
                    || data.loop_data.state.cursor_dirty
                    || anim_stepped
                    || !data.rendered_initial_frame
                {
                    debug!(
                        frame = data.loop_data.state.frame_stats.frame_count + 1,
                        "Processing WinitEvent::Redraw"
                    );
                    if let Err(err) = render_frame(
                        &mut data.session,
                        &mut data.loop_data,
                        data.rendered_initial_frame,
                    ) {
                        warn!(?err, "Error rendering winit frame");
                    } else {
                        data.rendered_initial_frame = true;
                    }
                } else {
                    debug!("Skipped idle WinitEvent::Redraw");
                }
                if data.loop_data.state.layout.has_active_animations() && !data.redraw_requested {
                    data.loop_data.state.pending_redraw = true;
                    data.session.backend.window().request_redraw();
                    data.redraw_requested = true;
                }
            }
        })
        .map_err(|err| anyhow::anyhow!("failed to insert winit event source: {}", err.error))?;

    let mut winit_data = WinitLoopData {
        loop_data: LoopData { display, state },
        session,
        redraw_requested: false,
        rendered_initial_frame: false,
    };

    let mut child = spawn_optional_client(spawn_cmd, &bound_socket, Some(&ipc_path))?;

    event_loop.run(Some(Duration::from_millis(8)), &mut winit_data, |data| {
        data.loop_data.state.prune_dead_lock_surfaces();
        let _ = data.loop_data.state.tick_idle(Instant::now());
        ipc_server.poll(&mut data.loop_data.state);
        process_pending_dmabuf_imports(&mut data.session, &mut data.loop_data);
        if let Err(err) = data.loop_data.display.flush_clients() {
            warn!(?err, "Failed flushing Wayland clients");
        }
        if let Some(next_focus) = data.loop_data.state.layout.refresh() {
            data.loop_data
                .state
                .sync_keyboard_focus(next_focus.as_ref());
        }

        let needs_redraw = data.loop_data.state.pending_redraw
            || data.loop_data.state.cursor_dirty
            || data.loop_data.state.layout.has_active_animations()
            || !data.rendered_initial_frame;
        if needs_redraw && !data.redraw_requested {
            debug!("Requesting on-demand host winit redraw");
            data.session.backend.window().request_redraw();
            data.redraw_requested = true;
        }
        ipc_server.poll(&mut data.loop_data.state);
    })?;

    if let Some(ref mut proc_child) = child {
        let _ = proc_child.kill();
        let _ = proc_child.wait();
    }

    info!(
        frames = winit_data.loop_data.state.frame_stats.frame_count,
        strategy = ?winit_data.loop_data.state.render_policy.effective_strategy,
        gpu_timers_supported = winit_data.session.pipeline.gpu_timers_supported(),
        avg_render_us = winit_data.loop_data.state.frame_stats.avg_render_us(),
        max_render_us = winit_data.loop_data.state.frame_stats.max_render_us,
        avg_resolve_us = winit_data.loop_data.state.frame_stats.avg_resolve_us(),
        max_resolve_us = winit_data.loop_data.state.frame_stats.max_resolve_us,
        avg_submit_us = winit_data.loop_data.state.frame_stats.avg_submit_us(),
        max_submit_us = winit_data.loop_data.state.frame_stats.max_submit_us,
        "Veyra nested compositor stopped cleanly"
    );

    for (strategy, offscreen_bytes, bucket) in
        winit_data.loop_data.state.frame_stats.strategy_summaries()
    {
        info!(
            ?strategy,
            frames = bucket.frame_count,
            offscreen_mb = offscreen_bytes / (1024 * 1024),
            cpu_render_avg_us = bucket.avg_render_us(),
            cpu_render_p50_us = bucket.p50_render_us(),
            cpu_render_p95_us = bucket.p95_render_us(),
            cpu_render_p99_us = bucket.p99_render_us(),
            cpu_render_max_us = bucket.max_render_us,
            cpu_resolve_avg_us = bucket.avg_resolve_us(),
            cpu_resolve_p50_us = bucket.p50_resolve_us(),
            cpu_resolve_p95_us = bucket.p95_resolve_us(),
            cpu_resolve_p99_us = bucket.p99_resolve_us(),
            cpu_resolve_max_us = bucket.max_resolve_us,
            cpu_submit_avg_us = bucket.avg_submit_us(),
            cpu_submit_p50_us = bucket.p50_submit_us(),
            cpu_submit_p95_us = bucket.p95_submit_us(),
            cpu_submit_p99_us = bucket.p99_submit_us(),
            cpu_submit_max_us = bucket.max_submit_us,
            gpu_render_samples = bucket.gpu_render_us_samples.len(),
            gpu_render_avg_us = bucket.avg_gpu_render_us(),
            gpu_render_p50_us = bucket.p50_gpu_render_us(),
            gpu_render_p95_us = bucket.p95_gpu_render_us(),
            gpu_render_p99_us = bucket.p99_gpu_render_us(),
            gpu_render_max_us = bucket.max_gpu_render_us,
            gpu_resolve_samples = bucket.gpu_resolve_us_samples.len(),
            gpu_resolve_avg_us = bucket.avg_gpu_resolve_us(),
            gpu_resolve_p50_us = bucket.p50_gpu_resolve_us(),
            gpu_resolve_p95_us = bucket.p95_gpu_resolve_us(),
            gpu_resolve_p99_us = bucket.p99_gpu_resolve_us(),
            gpu_resolve_max_us = bucket.max_gpu_resolve_us,
            "Prism per-strategy session timing summary"
        );
    }

    Ok(())
}

fn configure_dmabuf(backend: &mut WinitGraphicsBackend<GlesRenderer>, state: &mut VeyraState) {
    let formats: Vec<_> = backend.renderer().dmabuf_formats().into_iter().collect();
    if formats.is_empty() {
        warn!("GlesRenderer reported no DMA-BUF formats; skipping zwp_linux_dmabuf_v1");
        return;
    }

    let device_node = EGLDevice::device_for_display(backend.renderer().egl_context().display())
        .ok()
        .and_then(|dev| {
            let path = dev
                .render_device_path()
                .or_else(|_| dev.drm_device_path())
                .ok()?;
            let meta = std::fs::metadata(&path).ok()?;
            Some((path, meta.rdev()))
        });

    if let Some((path, rdev)) = device_node {
        info!(node = %path.display(), rdev, "Resolved EGL render device for DMA-BUF feedback");
        state.init_dmabuf_v4(rdev, formats);
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        {
            Ok(file) => {
                let drm_fd = DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file)));
                let _ = state.init_drm_syncobj(drm_fd);
            }
            Err(err) => {
                warn!(
                    node = %path.display(),
                    ?err,
                    "Failed opening DRM render node for winit explicit sync; continuing with implicit sync"
                );
            }
        }
    } else {
        warn!("Could not resolve DRM render node from EGLDisplay; using DMA-BUF v3 global");
        state.init_dmabuf_v3(formats);
    }
}

fn process_pending_dmabuf_imports(session: &mut WinitSession, data: &mut LoopData) {
    if data.state.pending_dmabuf_imports.is_empty() {
        return;
    }
    // `import_dmabuf()` calls `egl.make_current()` (surfaceless), unbinding
    // the nested window's draw surface until the next rendered frame.
    session.surface_bound = false;
    let pending = std::mem::take(&mut data.state.pending_dmabuf_imports);
    for (dmabuf, notifier) in pending {
        match session.backend.renderer().import_dmabuf(&dmabuf, None) {
            Ok(_) => {
                if let Err(err) = notifier.successful::<VeyraState>() {
                    debug!(?err, "Client closed before DMA-BUF import completion");
                }
            }
            Err(err) => {
                warn!(?err, "Failed to import client DMA-BUF into GlesRenderer");
                notifier.failed();
            }
        }
    }
}

fn disable_egl_swap_interval(renderer: &GlesRenderer) -> bool {
    use smithay::backend::egl::ffi::egl;

    if !egl::SwapInterval::is_loaded() {
        warn!("eglSwapInterval symbol not loaded; host swap_buffers may block when occluded");
        return false;
    }

    let dpy = **renderer.egl_context().display().get_display_handle();
    // SAFETY: The render pass just bound the active `EGLSurface` on the calling
    // thread, and `dpy` remains valid while the renderer's `EGLDisplayHandle` lives.
    let ok = unsafe { egl::SwapInterval(dpy, 0) } == egl::TRUE;
    if ok {
        info!("Configured eglSwapInterval(0) on nested winit EGL surface");
    } else {
        warn!("eglSwapInterval(0) returned FALSE; host swap_buffers may block when occluded");
    }
    ok
}

fn render_frame(
    session: &mut WinitSession,
    data: &mut LoopData,
    rendered_initial_frame: bool,
) -> anyhow::Result<()> {
    let frame_num = data.state.frame_stats.frame_count + 1;
    let output = data.state.output.clone();

    if !data.state.pending_screencopies.is_empty() {
        session.surface_bound = false;
        crate::wayland::screencopy::fulfill_pending_screencopies_gles(
            session.backend.renderer(),
            &mut data.state,
            None,
            CLEAR_COLOR,
        );
    }
    if data.state.pending_window_preview.is_some() {
        session.surface_bound = false;
        crate::wayland::screencopy::fulfill_pending_window_preview_gles(
            session.backend.renderer(),
            &mut data.state,
        );
    }

    let outcome = session.pipeline.render_scene(
        &mut session.backend,
        &output,
        &mut data.state.layout,
        &data.state.render_policy,
        CLEAR_COLOR,
        session.surface_bound,
        session.swap_interval_configured,
        data.state.blur_enabled,
        data.state.blur_ignore_alpha,
        disable_egl_swap_interval,
    )?;

    session.surface_bound = outcome.surface_bound;
    session.swap_interval_configured = outcome.swap_interval_configured;

    let submit_elapsed = if rendered_initial_frame && outcome.damage.is_none() {
        debug!(frame_num, "Skipping winit backend.submit() with no damage");
        Duration::ZERO
    } else {
        debug!(
            frame_num,
            damage_rects = outcome.damage.as_ref().map_or(0, Vec::len),
            "Calling winit backend.submit()"
        );
        let submit_start = Instant::now();
        session
            .backend
            .submit(outcome.damage.as_deref())
            .map_err(|err| anyhow::anyhow!("winit submit failed: {err:?}"))?;
        submit_start.elapsed()
    };

    data.state.send_frame_callbacks(&output);

    if let Some(next_focus) = data.state.layout.refresh() {
        data.state.sync_keyboard_focus(next_focus.as_ref());
    }
    data.display.flush_clients()?;
    data.state.pending_redraw = false;
    data.state.cursor_dirty = false;
    data.state.frame_stats.record_for_strategy(
        data.state.render_policy.effective_strategy,
        data.state.render_policy.estimated_target_bytes,
        outcome.render_elapsed,
        outcome.resolve_elapsed,
        submit_elapsed,
        &outcome.completed_gpu_render_us,
        &outcome.completed_gpu_resolve_us,
    );

    debug!(
        frame_num,
        render_us = data.state.frame_stats.last_render_us,
        resolve_us = data.state.frame_stats.last_resolve_us,
        submit_us = data.state.frame_stats.last_submit_us,
        "Completed winit frame"
    );

    Ok(())
}
