//! Standalone DRM/KMS + GBM + `libinput` + `libseat` backend (Phase 3 M3.2).
//!
//! Runs directly on a Linux virtual terminal without a host compositor,
//! driving physical connectors via `DrmOutputManager`, hardware input via
//! `LibinputInputBackend`, session/VT lifecycle via `LibSeatSession`, GPU
//! hotplug via `UdevBackend`, and per-output Prism scaling + Flow layout.

use std::{
    collections::{HashMap, HashSet},
    os::unix::io::AsFd,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use smithay::{
    backend::{
        allocator::{
            Allocator, Fourcc, Modifier,
            dmabuf::{AsDmabuf, Dmabuf},
            gbm::{GbmAllocator, GbmBuffer, GbmBufferFlags, GbmDevice},
        },
        drm::{
            DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, NodeType,
            compositor::{FrameFlags, PrimaryPlaneElement},
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager},
        },
        egl::{EGLContext, EGLDisplay},
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            Bind, Color32F, ImportDma, Offscreen, Renderer, TextureFilter,
            damage::OutputDamageTracker,
            element::{
                Element, Id, Kind, RenderElementPresentationState,
                memory::MemoryRenderBufferRenderElement,
                surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
                texture::{TextureRenderBuffer, TextureRenderElement},
            },
            gles::{GlesRenderer, GlesTexture, ffi},
        },
        session::{Event as SessionEvent, Session, libseat::LibSeatSession},
        udev::{self, UdevBackend, UdevEvent},
    },
    input::pointer::{CursorImageStatus, CursorImageSurfaceData},
    output::{Mode as OutputMode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::{
            EventLoop, RegistrationToken,
            signals::{Signal, Signals},
        },
        drm::control::{Device as ControlDevice, connector, crtc},
        input as libinput,
        rustix::fs::OFlags,
        wayland_protocols_wlr::export_dmabuf::v1::server::zwlr_export_dmabuf_frame_v1::CancelReason,
        wayland_server::{Display, Resource},
    },
    render_elements,
    utils::{
        Buffer as BufferCoord, DeviceFd, IsAlive, Logical, Physical, Point, Rectangle, Scale,
        Size, Transform,
    },
    wayland::compositor::with_states,
};
use tracing::{debug, error, info, warn};

use crate::{
    backend::drm_util::{
        DRM_EMPTY_OUTPUT_RETRY_INTERVAL, DRM_FLIP_ERROR_BACKOFF, DrmCapabilityReport,
        DrmCardCandidate, DrmModeCandidate, DrmOutputTelemetry, calculate_refresh_mhz,
        choose_drm_card_candidate, drm_preferred_mode_changed, is_retry_backoff_elapsed,
        is_vblank_watchdog_expired, plan_connector_crtcs, select_preferred_mode,
    },
    cursor::CursorThemeCache,
    handoff::{HandoffConfig, HandoffListener, notify_handoff_ready, send_handoff_done},
    input::process_input_event,
    ipc::{IpcServer, default_ipc_socket_path},
    layout::VeyraRenderElement,
    prism::{
        FrameTimingStats, GpuTimerPool, OutputRenderPolicy, ScaleStrategy, VeyraEffectPipeline,
        ensure_effects_initialized, wait_sync_point, wait_sync_point_only,
    },
    state::{
        AsLoopData, LoopData, OutputConnectorInfo, OutputModeInfo, PendingVirtualOutputOp,
        PrismConfig, VeyraState, oriented_logical_size, register_wayland_sources,
        spawn_optional_client,
    },
    wayland::{
        export_dmabuf::{send_dmabuf_frame, timestamp_parts},
        screencopy::{
            PendingScreencopy, ScreencopyTarget, finish_screencopy_frame,
            timestamp_parts as screencopy_timestamp_parts,
        },
    },
};

const CLEAR_COLOR: [f32; 4] = [0.10, 0.12, 0.16, 1.0];

type GbmDrmOutputManager = DrmOutputManager<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    (),
    DrmDeviceFd,
>;
type GbmDrmOutput =
    DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

render_elements! {
    /// Unified render element for standalone DRM scanout & supersampled resolve.
    pub DrmRenderElement<=GlesRenderer>;
    Flow = VeyraRenderElement,
    Resolved = TextureRenderElement<GlesTexture>,
    CursorSurface = WaylandSurfaceRenderElement<GlesRenderer>,
    CursorMem = MemoryRenderBufferRenderElement<GlesRenderer>,
}

struct DrmOffscreenTarget {
    render_buffer: TextureRenderBuffer<GlesTexture>,
    damage_tracker: OutputDamageTracker,
    size: Size<i32, BufferCoord>,
    render_scale: i32,
    output_scale: f64,
    has_drawn_frame: bool,
}

#[allow(clippy::too_many_arguments)]
fn draw_drm_backdrop_target<E>(
    slot: &mut Option<DrmOffscreenTarget>,
    renderer: &mut GlesRenderer,
    target_size: Size<i32, BufferCoord>,
    physical_size: Size<i32, Physical>,
    render_scale: i32,
    output_scale: Scale<f64>,
    elements: &[E],
    label: &str,
) -> anyhow::Result<(u32, bool)>
where
    E: Element + smithay::backend::renderer::element::RenderElement<GlesRenderer>,
{
    let need_new = slot.as_ref().is_none_or(|b| {
        b.size != target_size
            || b.render_scale != render_scale
            || (b.output_scale - output_scale.x).abs() > 1e-4
    });
    if need_new {
        let texture = match Offscreen::<GlesTexture>::create_buffer(
            renderer,
            Fourcc::Xbgr8888,
            target_size,
        ) {
            Ok(tex) => tex,
            Err(_) => {
                Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, target_size)
                    .map_err(|err| anyhow::anyhow!("{label} alloc failed: {err}"))?
            }
        };
        configure_offscreen_texture(renderer, &texture);
        let opaque = vec![Rectangle::from_size(target_size)];
        let render_buffer = TextureRenderBuffer::from_texture(
            renderer,
            texture,
            1,
            Transform::Normal,
            Some(opaque),
        );
        *slot = Some(DrmOffscreenTarget {
            render_buffer,
            damage_tracker: OutputDamageTracker::new(
                physical_size,
                output_scale,
                Transform::Normal,
            ),
            size: target_size,
            render_scale,
            output_scale: output_scale.x,
            has_drawn_frame: false,
        });
    }

    let backdrop = slot.as_mut().expect("DRM backdrop initialized");
    let age = usize::from(backdrop.has_drawn_frame);
    let mut tex_id = 0u32;
    let mut damaged = false;
    {
        let tracker = &mut backdrop.damage_tracker;
        let mut ctx = backdrop.render_buffer.render();
        ctx.draw::<_, anyhow::Error>(|tex| {
            tex_id = tex.tex_id();
            let mut fb = renderer
                .bind(tex)
                .map_err(|err| anyhow::anyhow!("failed to bind {label}: {err}"))?;
            let res = tracker
                .render_output(renderer, &mut fb, age, elements, CLEAR_COLOR)
                .map_err(|err| anyhow::anyhow!("{label} render failed: {err:?}"))?;
            damaged = res.damage.is_some();
            let expanded = expand_buffer_damage(res.damage.map(Vec::as_slice), target_size);
            drop(fb);
            wait_sync_point(&res.sync, renderer, damaged);
            Ok(expanded)
        })?;
    }
    backdrop.has_drawn_frame = true;
    Ok((tex_id, damaged))
}

struct DrmSurfaceEntry {
    connector: connector::Handle,
    connector_name: String,
    output: Output,
    drm_output: GbmDrmOutput,
    policy: OutputRenderPolicy,
    offscreen: Option<DrmOffscreenTarget>,
    wallpaper_backdrop: Option<DrmOffscreenTarget>,
    direct_backdrop: Option<DrmOffscreenTarget>,
    waiting_for_vblank: bool,
    vblank_wait_started_at: Option<Instant>,
    last_flip_error_at: Option<Instant>,
    pending_render: bool,
    scene_dirty: bool,
    has_hw_cursor_plane: bool,
    frame_stats: FrameTimingStats,
    telemetry: DrmOutputTelemetry,
    last_vblank_at: Option<Instant>,
    first_flip_completed: bool,
}

struct ExportDmabufSlot {
    _bo: GbmBuffer,
    dmabuf: Dmabuf,
}

struct ExportDmabufRing {
    size: Size<i32, Physical>,
    slots: [ExportDmabufSlot; 2],
    next_idx: usize,
}

struct DrmVirtualSurfaceEntry {
    name: String,
    output: Output,
    policy: OutputRenderPolicy,
    refresh_mhz: i32,
    last_render_at: Option<Instant>,
    pending_render: bool,
    scene_dirty: bool,
}

struct DrmBackendState {
    card_path: PathBuf,
    card_dev_id: u64,
    session: Option<LibSeatSession>,
    libinput_ctx: Option<libinput::Libinput>,
    libinput_keyboards: Vec<libinput::Device>,
    libinput_token: Option<RegistrationToken>,
    session_token: Option<RegistrationToken>,
    renderer: GlesRenderer,
    output_manager: GbmDrmOutputManager,
    virtual_allocator: GbmAllocator<DrmDeviceFd>,
    dmabuf_formats: Vec<smithay::backend::allocator::Format>,
    surfaces: HashMap<crtc::Handle, DrmSurfaceEntry>,
    virtual_surfaces: HashMap<String, DrmVirtualSurfaceEntry>,
    export_buffers: HashMap<String, ExportDmabufRing>,
    disabled_connectors: HashMap<String, connector::Handle>,
    connector_modes: HashMap<String, Vec<smithay::reexports::drm::control::Mode>>,
    effects: Option<VeyraEffectPipeline>,
    last_blur_output: Option<String>,
    last_window_blur_output: Option<String>,
    gpu_timers: Option<GpuTimerPool>,
    last_primary_strategy: Option<ScaleStrategy>,
    cursor_cache: CursorThemeCache,
    placeholder_replaced: bool,
    primary_crtc: Option<crtc::Handle>,
    suspended: bool,
    last_connector_retry_at: Option<Instant>,
    enable_hw_cursor: bool,
    defer_first_flip: bool,
    startup_instant: Instant,
    handoff_config: HandoffConfig,
    handoff_listener: Option<HandoffListener>,
    handoff_done_sent: bool,
    first_flip_at: Option<Instant>,
}

struct DrmLoopData {
    loop_data: LoopData,
    drm: DrmBackendState,
}

impl AsLoopData for DrmLoopData {
    fn loop_data_mut(&mut self) -> &mut LoopData {
        &mut self.loop_data
    }

    fn after_dispatch(&mut self) {
        process_pending_dmabuf_imports(&mut self.drm.renderer, &mut self.loop_data);
    }
}

/// Run the standalone DRM/KMS + `libinput` + `libseat` Wayland compositor.
fn sync_keyboard_leds(drm: &mut DrmBackendState, state: &mut VeyraState) {
    state.keyboard_led_dirty = false;
    let Some(kb) = state.seat.get_keyboard() else {
        return;
    };
    let leds: libinput::Led = kb.led_state().into();
    for dev in &mut drm.libinput_keyboards {
        dev.led_update(leds);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_drm_compositor(
    socket_name: Option<&str>,
    spawn_cmd: &[String],
    drm_device_override: Option<&Path>,
    enable_dmabuf: bool,
    enable_hw_cursor: bool,
    prism_config: PrismConfig,
    ready_fd: Option<i32>,
    start_locked: bool,
    defer_first_flip: bool,
    handoff: HandoffConfig,
    num_lock_override: Option<bool>,
) -> anyhow::Result<()> {
    let mut event_loop: EventLoop<'static, DrmLoopData> = EventLoop::try_new()?;
    let loop_signal = event_loop.get_signal();

    let (mut session, session_notifier) = LibSeatSession::new().map_err(|err| {
        anyhow::anyhow!(
            "failed to open libseat session (ensure seatd or logind is active on a VT): {err:?}"
        )
    })?;
    let seat_name = session.seat();

    let (udev, card_path, card_dev_id, drm_fd) = {
        const MAX_STARTUP_ATTEMPTS: usize = 40;
        let mut last_err = None;
        let mut opened = None;
        for attempt in 1..=MAX_STARTUP_ATTEMPTS {
            let allow_fallback = drm_device_override.is_some() || attempt == MAX_STARTUP_ATTEMPTS;
            let step = UdevBackend::new(&seat_name)
                .map_err(|err| anyhow::anyhow!("failed to initialize udev DRM monitor: {err}"))
                .and_then(|udev| {
                    select_drm_card(&udev, &seat_name, drm_device_override, allow_fallback)
                        .and_then(|(path, dev_id)| {
                            open_drm_device_fd(&mut session, &path)
                                .map(|fd| (udev, path, dev_id, fd))
                        })
                });
            match step {
                Ok(found) => {
                    opened = Some(found);
                    break;
                }
                Err(err) => {
                    warn!(
                        attempt,
                        max_attempts = MAX_STARTUP_ATTEMPTS,
                        ?err,
                        "Transient DRM startup failure; retrying"
                    );
                    last_err = Some(err);
                    if attempt < MAX_STARTUP_ATTEMPTS {
                        std::thread::sleep(Duration::from_millis(150));
                    }
                }
            }
        }
        match opened {
            Some(found) => found,
            None => return Err(last_err.expect("at least one DRM startup attempt")),
        }
    };
    info!(
        seat = %seat_name,
        card = %card_path.display(),
        dev_id = card_dev_id,
        "Selected DRM KMS device for standalone session"
    );
    let (drm_device, drm_notifier) = DrmDevice::new(drm_fd.clone(), false)
        .map_err(|err| anyhow::anyhow!("failed to initialize DrmDevice: {err}"))?;
    let is_atomic = drm_device.is_atomic();
    let cursor_size = drm_device.cursor_size();

    let gbm = GbmDevice::new(drm_fd.clone())
        .map_err(|err| anyhow::anyhow!("failed to initialize GBM device: {err}"))?;

    // SAFETY: `gbm` is a newly initialized valid GBM DRM display handle and outlives
    // `egl_display` / `egl_context` via `GlesRenderer`.
    let egl_display = unsafe { EGLDisplay::new(gbm.clone()) }
        .map_err(|err| anyhow::anyhow!("failed to create EGLDisplay from GBM: {err}"))?;
    let egl_context = EGLContext::new(&egl_display)
        .map_err(|err| anyhow::anyhow!("failed to create EGLContext from GBM display: {err}"))?;
    // SAFETY: `egl_context` is an initialized GLES context on `egl_display`.
    let mut renderer = unsafe { GlesRenderer::new(egl_context) }
        .map_err(|err| anyhow::anyhow!("failed to initialize GlesRenderer: {err}"))?;

    let primary_node = DrmNode::from_file(drm_device.as_fd())
        .map_err(|err| anyhow::anyhow!("failed to resolve DrmNode from device fd: {err}"))?;
    let render_node = match primary_node.node_with_type(NodeType::Render) {
        Some(Ok(node)) => node,
        Some(Err(err)) => {
            warn!(
                ?err,
                "Could not resolve DRM render node; using primary node"
            );
            primary_node
        }
        None => primary_node,
    };
    let render_node_path = render_node
        .dev_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| format!("dev:{}", render_node.dev_id()));

    let renderer_formats: Vec<_> = renderer.dmabuf_formats().into_iter().collect();
    let dmabuf_format_count = renderer_formats.len();
    let allocator = GbmAllocator::new(
        gbm.clone(),
        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
    );
    let virtual_allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING);
    let exporter = GbmFramebufferExporter::new(gbm.clone(), Some(render_node));
    let output_manager = DrmOutputManager::new(
        drm_device,
        allocator,
        exporter,
        Some(gbm),
        [Fourcc::Xrgb8888, Fourcc::Argb8888],
        renderer_formats.clone(),
    );

    let mut libinput_ctx = libinput::Libinput::new_with_udev::<
        LibinputSessionInterface<LibSeatSession>,
    >(session.clone().into());
    libinput_ctx
        .udev_assign_seat(&seat_name)
        .map_err(|()| anyhow::anyhow!("failed to assign udev seat '{seat_name}' to libinput"))?;
    let libinput_backend = LibinputInputBackend::new(libinput_ctx.clone());

    let mut display: Display<VeyraState> = Display::new()?;
    let display_handle = display.handle();
    let bound_socket = register_wayland_sources(&mut event_loop, &mut display, socket_name)?;

    let mut state = VeyraState::new(
        display_handle,
        loop_signal.clone(),
        "veyra-drm-pending",
        (1920, 1080).into(),
        prism_config,
        bound_socket.clone(),
    )?;
    if start_locked {
        state.layout.set_session_locked(true);
        state.pending_redraw = true;
    }
    state.greeter_mode = handoff.is_greeter();
    state.apply_startup_num_lock(handoff.is_greeter(), num_lock_override);

    let handoff_listener = if handoff.is_greeter() {
        match handoff.socket_path.as_ref() {
            Some(path) => Some(HandoffListener::bind(path.clone())?),
            None => None,
        }
    } else {
        None
    };

    if enable_dmabuf && !renderer_formats.is_empty() {
        state.init_dmabuf_v4(render_node.dev_id(), renderer_formats.clone());
    } else if !enable_dmabuf {
        info!("zwp_linux_dmabuf_v1 disabled via --disable-dmabuf");
    }
    let syncobj_enabled = state.init_drm_syncobj(drm_fd.clone());

    let gl_renderer = query_gl_renderer_name(&mut renderer);
    let gpu_timers = renderer.with_context(GpuTimerPool::init_current).ok();
    let _ = renderer.egl_context().unbind();

    let session_active = session.is_active();
    info!(active = session_active, "Opened libseat session");

    state.drm_backend_active = true;
    let mut drm_state = DrmBackendState {
        card_path: card_path.clone(),
        card_dev_id,
        session: Some(session),
        libinput_ctx: Some(libinput_ctx),
        libinput_keyboards: Vec::new(),
        libinput_token: None,
        session_token: None,
        renderer,
        output_manager,
        virtual_allocator,
        dmabuf_formats: renderer_formats,
        surfaces: HashMap::new(),
        virtual_surfaces: HashMap::new(),
        export_buffers: HashMap::new(),
        disabled_connectors: HashMap::new(),
        connector_modes: HashMap::new(),
        effects: None,
        last_blur_output: None,
        last_window_blur_output: None,
        gpu_timers,
        last_primary_strategy: None,
        cursor_cache: CursorThemeCache::new(state.cursor_theme.clone(), state.cursor_size),
        placeholder_replaced: false,
        primary_crtc: None,
        suspended: !session_active,
        last_connector_retry_at: None,
        enable_hw_cursor,
        defer_first_flip,
        startup_instant: Instant::now(),
        handoff_config: handoff.clone(),
        handoff_listener,
        handoff_done_sent: false,
        first_flip_at: None,
    };

    if !drm_state.suspended {
        if let Err(err) = scan_connectors(&mut drm_state, &mut state, true) {
            warn!(?err, "Initial DRM connector scan encountered errors");
        }
        if drm_state.surfaces.is_empty() {
            const MAX_CONNECTOR_RETRIES: usize = 15;
            for attempt in 1..=MAX_CONNECTOR_RETRIES {
                warn!(
                    attempt,
                    max_attempts = MAX_CONNECTOR_RETRIES,
                    "No active DRM outputs initialized yet; reactivating DRM device and retrying connector scan"
                );
                std::thread::sleep(Duration::from_millis(150));
                let _ = drm_state.output_manager.device_mut().activate(false);
                if let Err(err) = scan_connectors(&mut drm_state, &mut state, true) {
                    warn!(attempt, ?err, "Retry DRM connector scan encountered errors");
                }
                if !drm_state.surfaces.is_empty() {
                    break;
                }
            }
        }
    } else {
        warn!(
            "LibSeat session started inactive; deferring initial DRM connector scan until ActivateSession"
        );
    }
    if drm_state.surfaces.is_empty() {
        warn!("No active DRM connectors found at startup; waiting for hotplug/retry events");
    }

    let hw_cursor_planes = drm_state
        .surfaces
        .values()
        .filter(|s| s.has_hw_cursor_plane)
        .count();
    let report = DrmCapabilityReport {
        card_path: card_path.display().to_string(),
        render_node: render_node_path,
        atomic_modesetting: is_atomic,
        gl_renderer,
        dmabuf_formats: dmabuf_format_count,
        cursor_size: (cursor_size.w, cursor_size.h),
        hw_cursor_enabled: is_atomic && enable_hw_cursor,
        hw_cursor_planes,
        cursor_mode: DrmCapabilityReport::cursor_mode_label(is_atomic, enable_hw_cursor),
        scanout_policy: "direct-when-native-composited-when-supersampling",
    };
    info!(
        card = %report.card_path,
        render_node = %report.render_node,
        atomic_modesetting = report.atomic_modesetting,
        gl_renderer = %report.gl_renderer,
        dmabuf_formats = report.dmabuf_formats,
        cursor_w = report.cursor_size.0,
        cursor_h = report.cursor_size.1,
        hw_cursor_enabled = report.hw_cursor_enabled,
        hw_cursor_planes = report.hw_cursor_planes,
        cursor_mode = report.cursor_mode,
        scanout_policy = report.scanout_policy,
        syncobj_enabled,
        gpu_timers_supported = drm_state
            .gpu_timers
            .as_ref()
            .is_some_and(GpuTimerPool::is_supported),
        "Standalone DRM/KMS capability report"
    );

    let ipc_path = default_ipc_socket_path(&bound_socket);
    let mut ipc_server = IpcServer::bind(ipc_path.clone())?;
    crate::readiness::notify_ready(&bound_socket, &ipc_path, ready_fd);

    info!(
        wayland_display = %bound_socket,
        ipc_socket = %ipc_path.display(),
        active_outputs = drm_state.surfaces.len(),
        "Veyra standalone DRM compositor ready"
    );
    info!(
        "Shortcuts: Super+D / Super+Space (Launcher) | Super+H/L/K/J (Focus) | Super+C (Center) | Super+O / Shift+Super+O (Output / Move) | Super+R (Width) | Shift+Super+H/L (Move Col) | Super+F (Float) | Super+1..0 / Super+Up/Down (Workspaces) | Super+P (Prism A/B) | Super+Q (Lock) | Ctrl+Alt+F1..F12 (Switch VT) | Super+Escape (Quit)"
    );

    let mut loop_data = DrmLoopData {
        loop_data: LoopData { display, state },
        drm: drm_state,
    };

    let handle = event_loop.handle();
    if handoff.is_greeter() {
        handle.insert_source(Signals::new(&[Signal::SIGHUP])?, |_, _, _| {})?;
    }
    handle.insert_source(
        Signals::new(&[Signal::SIGINT, Signal::SIGTERM])?,
        |signal, _, data| {
            info!(
                ?signal,
                "Received termination signal; stopping DRM compositor"
            );
            data.loop_data.state.loop_signal.stop();
        },
    )?;

    handle
        .insert_source(drm_notifier, |event, _meta, data| match event {
            DrmEvent::VBlank(crtc) => {
                if let Some(surface) = data.drm.surfaces.get_mut(&crtc) {
                    if let Err(err) = surface.drm_output.frame_submitted() {
                        debug!(?crtc, ?err, "frame_submitted returned error on vblank");
                    }
                    let now = Instant::now();
                    if let Some(prev) = surface.last_vblank_at.replace(now) {
                        let interval_us =
                            now.duration_since(prev)
                                .as_micros()
                                .min(u128::from(u64::MAX)) as u64;
                        surface.telemetry.record_vblank_interval(interval_us);
                    }
                    surface.waiting_for_vblank = false;
                    surface.vblank_wait_started_at = None;
                    surface.last_flip_error_at = None;
                    if data.drm.handoff_config.is_receiver()
                        && !data.drm.handoff_done_sent
                        && surface.first_flip_completed
                        && let Some(ref sock_path) = data.drm.handoff_config.socket_path
                    {
                        let first_flip_ms = data.drm.first_flip_at.map_or(0, |t| {
                            t.duration_since(data.drm.startup_instant).as_millis() as u64
                        });
                        let ok = send_handoff_done(sock_path, first_flip_ms).is_ok();
                        data.drm.handoff_done_sent = true;
                        info!(
                            first_flip_ms,
                            vblank_ms = data.drm.startup_instant.elapsed().as_millis() as u64,
                            handoff_notified = ok,
                            "Veyra DRM handoff receiver atomic swap completed"
                        );
                    }
                    let out = surface.output.clone();
                    data.loop_data.state.send_frame_callbacks(&out);
                    let scene_dirty = data.loop_data.state.pending_redraw
                        || data.loop_data.state.layout.has_active_animations();
                    surface.scene_dirty |= scene_dirty;
                    surface.pending_render |= scene_dirty || data.loop_data.state.cursor_dirty;
                }
            }
            DrmEvent::Error(err) => {
                warn!(
                    ?err,
                    "DRM device event error; resetting output buffers for recovery"
                );
                let now = Instant::now();
                for surface in data.drm.surfaces.values_mut() {
                    surface.drm_output.reset_buffers();
                    surface.waiting_for_vblank = false;
                    surface.vblank_wait_started_at = None;
                    surface.last_flip_error_at = Some(now);
                    surface.scene_dirty = true;
                    surface.pending_render = true;
                }
            }
        })
        .map_err(|err| anyhow::anyhow!("failed to insert DRM notifier source: {}", err.error))?;

    handle
        .insert_source(udev, |event, _, data| match event {
            UdevEvent::Added { device_id, path }
                if device_id != data.drm.card_dev_id
                    && data.drm.surfaces.is_empty()
                    && card_has_connected_output(&path) =>
            {
                warn!(
                    new_card = %path.display(),
                    current_card = %data.drm.card_path.display(),
                    "DRM card with connected display appeared while active card has 0 outputs; stopping compositor for restart onto display GPU"
                );
                data.loop_data.state.loop_signal.stop();
            }
            UdevEvent::Changed { device_id } if device_id == data.drm.card_dev_id => {
                info!("DRM udev change event detected; re-scanning connectors");
                if let Err(err) = scan_connectors(&mut data.drm, &mut data.loop_data.state, true) {
                    warn!(?err, "DRM connector rescan failed after udev change");
                }
            }
            UdevEvent::Removed { device_id } if device_id == data.drm.card_dev_id => {
                error!("Active DRM device removed; shutting down compositor cleanly");
                data.loop_data.state.loop_signal.stop();
            }
            _ => {}
        })
        .map_err(|err| anyhow::anyhow!("failed to insert udev source: {}", err.error))?;

    let libinput_token = handle
        .insert_source(libinput_backend, |event, _, data| {
            match &event {
                InputEvent::DeviceAdded { device } => {
                    if device.has_capability(libinput::DeviceCapability::Keyboard) {
                        let mut dev = device.clone();
                        if let Some(kb) = data.loop_data.state.seat.get_keyboard() {
                            dev.led_update(kb.led_state().into());
                        }
                        if !data.drm.libinput_keyboards.contains(&dev) {
                            data.drm.libinput_keyboards.push(dev);
                        }
                    }
                }
                InputEvent::DeviceRemoved { device } => {
                    data.drm.libinput_keyboards.retain(|d| d != device);
                }
                _ => {}
            }
            process_input_event(&mut data.loop_data.state, event);
            if data.loop_data.state.keyboard_led_dirty {
                sync_keyboard_leds(&mut data.drm, &mut data.loop_data.state);
            }
            if let Some(vt) = data.loop_data.state.vt_switch_request.take()
                && let Some(ref mut sess) = data.drm.session
                && let Err(err) = sess.change_vt(vt)
            {
                warn!(vt, ?err, "libseat change_vt failed");
            }
            let scene_dirty = data.loop_data.state.pending_redraw;
            let cursor_dirty = data.loop_data.state.cursor_dirty;
            if scene_dirty || cursor_dirty {
                for surface in data.drm.surfaces.values_mut() {
                    if scene_dirty {
                        surface.scene_dirty = true;
                    }
                    surface.pending_render = true;
                }
            }
        })
        .map_err(|err| anyhow::anyhow!("failed to insert libinput source: {}", err.error))?;
    loop_data.drm.libinput_token = Some(libinput_token);

    let session_token = handle
        .insert_source(session_notifier, |event, _, data| match event {
            SessionEvent::PauseSession => {
                info!("Pausing standalone libseat session (VT switched away)");
                data.drm.suspended = true;
                if let Some(ref mut li) = data.drm.libinput_ctx {
                    li.suspend();
                }
                data.drm.output_manager.pause();
            }
            SessionEvent::ActivateSession => {
                info!("Resuming standalone libseat session (VT active)");
                data.drm.suspended = false;
                if let Err(err) = data.drm.output_manager.device_mut().activate(false) {
                    warn!(?err, "Failed to reactivate DRM device on VT resume");
                }
                if let Some(ref mut li) = data.drm.libinput_ctx
                    && let Err(err) = li.resume()
                {
                    warn!(?err, "Failed to resume libinput on VT resume");
                }
                data.loop_data.state.keyboard_led_dirty = true;
                for surface in data.drm.surfaces.values_mut() {
                    surface.drm_output.reset_buffers();
                    surface.waiting_for_vblank = false;
                    surface.vblank_wait_started_at = None;
                    surface.last_flip_error_at = None;
                    surface.last_vblank_at = None;
                    surface.scene_dirty = true;
                    surface.pending_render = true;
                    if let Some(ref mut off) = surface.offscreen {
                        off.has_drawn_frame = false;
                    }
                }
                if let Err(err) = scan_connectors(&mut data.drm, &mut data.loop_data.state, true) {
                    warn!(?err, "Connector rescan after VT resume failed");
                }
                data.loop_data.state.pending_redraw = true;
            }
        })
        .map_err(|err| {
            anyhow::anyhow!("failed to insert libseat notifier source: {}", err.error)
        })?;
    loop_data.drm.session_token = Some(session_token);

    let mut child = spawn_optional_client(spawn_cmd, &bound_socket, Some(&ipc_path))?;

    event_loop.run(Some(Duration::from_millis(8)), &mut loop_data, |data| {
        if data.drm.suspended {
            return;
        }
        let now = Instant::now();
        if data.drm.surfaces.is_empty()
            && is_retry_backoff_elapsed(
                data.drm.last_connector_retry_at,
                DRM_EMPTY_OUTPUT_RETRY_INTERVAL,
                now,
            )
        {
            data.drm.last_connector_retry_at = Some(now);
            let _ = data.drm.output_manager.device_mut().activate(false);
            if let Err(err) = scan_connectors(&mut data.drm, &mut data.loop_data.state, true) {
                warn!(?err, "Periodic DRM connector rescan encountered errors");
            }
        }
        data.loop_data.state.prune_dead_lock_surfaces();
        let _ = data.loop_data.state.tick_idle(Instant::now());
        ipc_server.poll(&mut data.loop_data.state);
        if !data.drm.suspended && !data.loop_data.state.pending_virtual_output_ops.is_empty() {
            apply_pending_drm_virtual_ops(&mut data.drm, &mut data.loop_data.state);
        }
        if !data.drm.suspended && !data.loop_data.state.pending_output_reconfigs.is_empty() {
            apply_pending_drm_output_reconfigs(&mut data.drm, &mut data.loop_data.state);
        }
        if data.loop_data.state.keyboard_led_dirty {
            sync_keyboard_leds(&mut data.drm, &mut data.loop_data.state);
        }
        process_pending_dmabuf_imports(&mut data.drm.renderer, &mut data.loop_data);
        if let Err(err) = data.loop_data.display.flush_clients() {
            warn!(?err, "Failed flushing Wayland clients");
        }
        if let Some(next_focus) = data.loop_data.state.layout.refresh() {
            data.loop_data
                .state
                .sync_keyboard_focus(next_focus.as_ref());
            data.loop_data.state.pending_redraw = true;
        }

        let anim_stepped = data.loop_data.state.layout.tick_animations(Instant::now());
        let scene_dirty = data.loop_data.state.pending_redraw || anim_stepped;
        let cursor_dirty = data.loop_data.state.cursor_dirty;
        if scene_dirty || cursor_dirty {
            for surface in data.drm.surfaces.values_mut() {
                if scene_dirty {
                    surface.scene_dirty = true;
                }
                surface.pending_render = true;
            }
            for vsurface in data.drm.virtual_surfaces.values_mut() {
                if scene_dirty {
                    vsurface.scene_dirty = true;
                }
                vsurface.pending_render = true;
            }
            data.loop_data.state.pending_redraw = false;
            data.loop_data.state.cursor_dirty = false;
        }

        render_all_drm_outputs(&mut data.drm, &mut data.loop_data);
        render_virtual_outputs_and_fulfill_dmabuf_exports(&mut data.drm, &mut data.loop_data.state);
        if data.drm.handoff_config.is_receiver()
            && !data.drm.handoff_done_sent
            && data
                .drm
                .first_flip_at
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(80))
            && let Some(ref sock_path) = data.drm.handoff_config.socket_path
        {
            let first_flip_ms = data.drm.first_flip_at.map_or(0, |t| {
                t.duration_since(data.drm.startup_instant).as_millis() as u64
            });
            let ok = send_handoff_done(sock_path, first_flip_ms).is_ok();
            data.drm.handoff_done_sent = true;
            info!(
                first_flip_ms,
                vblank_ms = data.drm.startup_instant.elapsed().as_millis() as u64,
                handoff_notified = ok,
                "Veyra DRM handoff receiver atomic swap completed (post-flip fallback)"
            );
        }
        if !data.loop_data.state.pending_screencopies.is_empty() {
            fulfill_pending_dmabuf_screencopies_drm(&mut data.drm, &mut data.loop_data.state);
        }
        if !data.loop_data.state.pending_screencopies.is_empty() {
            crate::wayland::screencopy::fulfill_pending_screencopies_gles(
                &mut data.drm.renderer,
                &mut data.loop_data.state,
                data.drm.effects.as_ref(),
                CLEAR_COLOR,
            );
        }
        if data.loop_data.state.pending_window_preview.is_some() {
            crate::wayland::screencopy::fulfill_pending_window_preview_gles(
                &mut data.drm.renderer,
                &mut data.loop_data.state,
            );
        }
        ipc_server.poll(&mut data.loop_data.state);
        if !data.drm.suspended && !data.loop_data.state.pending_virtual_output_ops.is_empty() {
            apply_pending_drm_virtual_ops(&mut data.drm, &mut data.loop_data.state);
        }
        if !data.drm.suspended && !data.loop_data.state.pending_output_reconfigs.is_empty() {
            apply_pending_drm_output_reconfigs(&mut data.drm, &mut data.loop_data.state);
        }
        let _ = data.loop_data.display.flush_clients();
    })?;

    if loop_data.loop_data.state.handoff_requested {
        let handoff_start = Instant::now();
        if let Some(tok) = loop_data.drm.libinput_token.take() {
            event_loop.handle().remove(tok);
        }
        if let Some(tok) = loop_data.drm.session_token.take() {
            event_loop.handle().remove(tok);
        }
        if let Some(li) = loop_data.drm.libinput_ctx.take() {
            li.suspend();
        }
        loop_data.drm.session.take();
        loop_data.drm.output_manager.pause();

        if let Some(ref mut proc_child) = child {
            let _ = proc_child.try_wait();
        }

        notify_handoff_ready(loop_data.drm.handoff_config.ready_fd);

        let timeout = loop_data.drm.handoff_config.timeout;
        if let Some(listener) = loop_data.drm.handoff_listener.take() {
            let outcome = listener.wait_for_done(handoff_start, timeout);
            info!(
                outcome = if outcome.completed {
                    "handoff_done"
                } else {
                    "timeout_fallback"
                },
                hold_ms = outcome.hold_ms,
                incoming_first_flip_ms = ?outcome.receiver_first_flip_ms,
                total_handoff_ms = handoff_start.elapsed().as_millis() as u64,
                "Veyra DRM greeter handoff completed"
            );
        }
        drop(ipc_server);
    } else if let Some(ref mut proc_child) = child {
        let _ = proc_child.kill();
        let _ = proc_child.wait();
    }

    if let Some(ref mut timers) = loop_data.drm.gpu_timers {
        let _ = loop_data
            .drm
            .renderer
            .with_context(|_| timers.destroy_current());
    }

    log_session_summary(&loop_data.drm, &loop_data.loop_data.state);
    Ok(())
}

fn select_drm_card(
    udev: &UdevBackend,
    seat_name: &str,
    explicit_path: Option<&Path>,
    allow_disconnected_fallback: bool,
) -> anyhow::Result<(PathBuf, u64)> {
    if let Some(path) = explicit_path {
        let stat = smithay::reexports::rustix::fs::stat(path).map_err(|err| {
            anyhow::anyhow!("failed to stat --drm-device '{}': {err}", path.display())
        })?;
        return Ok((path.to_path_buf(), stat.st_rdev));
    }

    let primary = udev::primary_gpu(seat_name).ok().flatten();
    let candidates: Vec<DrmCardCandidate> = udev
        .device_list()
        .map(|(id, p)| {
            let path = p.to_path_buf();
            let has_connected_output = card_has_connected_output(&path);
            DrmCardCandidate {
                dev_id: id,
                path,
                has_connected_output,
            }
        })
        .collect();
    info!(
        ?candidates,
        ?primary,
        allow_disconnected_fallback,
        "Enumerated DRM card candidates on seat"
    );

    choose_drm_card_candidate(&candidates, primary.as_deref(), allow_disconnected_fallback)
        .ok_or_else(|| {
            if candidates.is_empty() {
                anyhow::anyhow!(
                    "no DRM devices found on seat '{seat_name}'; check udev permissions or pass --drm-device"
                )
            } else {
                anyhow::anyhow!(
                    "no DRM device on seat '{seat_name}' reports a connected display yet; waiting for GPU/connector readiness"
                )
            }
        })
}

fn card_has_connected_output(card_path: &Path) -> bool {
    let Some(card_name) = card_path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let prefix = format!("{card_name}-");
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(&prefix) {
            continue;
        }
        if let Ok(status) = std::fs::read_to_string(entry.path().join("status"))
            && status.trim() == "connected"
        {
            return true;
        }
    }
    false
}

fn open_drm_device_fd(
    session: &mut LibSeatSession,
    card_path: &Path,
) -> anyhow::Result<DrmDeviceFd> {
    let fd = session
        .open(
            card_path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )
        .map_err(|err| {
            anyhow::anyhow!(
                "failed to open DRM device '{}' via libseat: {err:?}",
                card_path.display()
            )
        })?;
    Ok(DrmDeviceFd::new(DeviceFd::from(fd)))
}

fn query_gl_renderer_name(renderer: &mut GlesRenderer) -> String {
    renderer
        .with_context(|gl| unsafe {
            let ptr = gl.GetString(ffi::RENDERER) as *const std::os::raw::c_char;
            if ptr.is_null() {
                "unknown-gles".to_string()
            } else {
                std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        })
        .unwrap_or_else(|_| "unknown-gles".to_string())
}

fn build_connector_candidates(
    info: &connector::Info,
) -> (Vec<DrmModeCandidate>, Vec<OutputModeInfo>) {
    let mut candidates = Vec::with_capacity(info.modes().len());
    let mut dedup: Vec<OutputModeInfo> = Vec::new();
    for m in info.modes() {
        let refresh_mhz =
            calculate_refresh_mhz(m.clock(), m.hsync().2, m.vsync().2, m.vscan()) as i32;
        let preferred = m
            .mode_type()
            .contains(smithay::reexports::drm::control::ModeTypeFlags::PREFERRED);
        let w = i32::from(m.size().0);
        let h = i32::from(m.size().1);
        candidates.push(DrmModeCandidate {
            width: m.size().0,
            height: m.size().1,
            refresh_mhz: refresh_mhz.max(1) as u32,
            preferred,
        });
        if let Some(existing) = dedup.iter_mut().find(|item| {
            item.width == w && item.height == h && (item.refresh_mhz - refresh_mhz).abs() <= 1500
        }) {
            if preferred {
                existing.preferred = true;
            }
        } else {
            dedup.push(OutputModeInfo {
                width: w,
                height: h,
                refresh_mhz,
                preferred,
            });
        }
    }
    dedup.sort_by(|a, b| {
        (b.width * b.height)
            .cmp(&(a.width * a.height))
            .then_with(|| b.refresh_mhz.cmp(&a.refresh_mhz))
    });
    (candidates, dedup)
}

fn pick_connector_mode_idx(
    candidates: &[DrmModeCandidate],
    desired: Option<&crate::state::OutputConfigRequest>,
) -> Option<usize> {
    if let Some(req) = desired
        && let (Some(w), Some(h)) = (req.width, req.height)
    {
        let mut best: Option<(usize, u32)> = None;
        for (idx, c) in candidates.iter().enumerate() {
            if i32::from(c.width) == w && i32::from(c.height) == h {
                let diff = req
                    .refresh_mhz
                    .map_or(0, |hz| (c.refresh_mhz as i64 - i64::from(hz)).unsigned_abs() as u32);
                if best.is_none_or(|(_, best_diff)| diff < best_diff) {
                    best = Some((idx, diff));
                }
            }
        }
        if let Some((idx, _)) = best {
            return Some(idx);
        }
    }
    select_preferred_mode(candidates)
}

fn scan_connectors(
    drm: &mut DrmBackendState,
    state: &mut VeyraState,
    force_probe: bool,
) -> anyhow::Result<()> {
    let resources = drm
        .output_manager
        .device()
        .resource_handles()
        .map_err(|err| anyhow::anyhow!("failed to read DRM resource handles: {err}"))?;

    let crtc_handles: Vec<crtc::Handle> = resources.crtcs().to_vec();
    let mut connected_handles: HashSet<connector::Handle> = HashSet::new();
    let mut connected_names: HashSet<String> = HashSet::new();
    let mut connector_infos = Vec::new();

    for &conn_handle in resources.connectors() {
        let Ok(info) = drm
            .output_manager
            .device()
            .get_connector(conn_handle, force_probe)
        else {
            continue;
        };
        if info.state() == connector::State::Connected && !info.modes().is_empty() {
            let name = format!("{}-{}", info.interface().as_str(), info.interface_id());
            connected_handles.insert(conn_handle);
            connected_names.insert(name);
            connector_infos.push(info);
        }
    }

    drm.disabled_connectors
        .retain(|name, handle| connected_handles.contains(handle) && connected_names.contains(name));
    state
        .connector_infos
        .retain(|name, _| connected_names.contains(name));
    drm.connector_modes
        .retain(|name, _| connected_names.contains(name));

    // Remove disconnected connectors first so CRTCs become available again.
    let disconnected_crtcs: Vec<crtc::Handle> = drm
        .surfaces
        .iter()
        .filter_map(|(crtc_h, entry)| {
            (!connected_handles.contains(&entry.connector)).then_some(*crtc_h)
        })
        .collect();
    for crtc_h in disconnected_crtcs {
        if let Some(removed) = drm.surfaces.remove(&crtc_h) {
            info!(connector = %removed.connector_name, ?crtc_h, "DRM connector disconnected");
            let surviving = drm.surfaces.values().next().map(|e| e.output.clone());
            state.handle_output_disconnected(&removed.output, surviving.as_ref());
            if drm.primary_crtc == Some(crtc_h) {
                drm.primary_crtc = None;
            }
        }
    }

    let existing_crtcs: HashSet<crtc::Handle> = drm.surfaces.keys().copied().collect();
    let existing_connector_crtcs: HashMap<connector::Handle, crtc::Handle> = drm
        .surfaces
        .iter()
        .map(|(&crtc_h, entry)| (entry.connector, crtc_h))
        .collect();

    let mut plan_inputs = Vec::new();
    let mut new_connectors_by_name = HashMap::new();

    for info in connector_infos {
        let name = format!("{}-{}", info.interface().as_str(), info.interface_id());
        let (candidates, mode_list) = build_connector_candidates(&info);
        drm.connector_modes
            .insert(name.clone(), info.modes().to_vec());

        let phys_mm = info.size().unwrap_or((0, 0));
        let desired_opt = state.desired_output_configs.get(&name).cloned();

        if let Some(&crtc_h) = existing_connector_crtcs.get(&info.handle()) {
            let Some(mode_idx) = pick_connector_mode_idx(&candidates, desired_opt.as_ref()) else {
                continue;
            };
            let drm_mode = info.modes()[mode_idx];
            let cand = candidates[mode_idx];
            let new_physical_size: Size<i32, Physical> =
                (i32::from(cand.width), i32::from(cand.height)).into();
            let new_wayland_mode = OutputMode {
                size: new_physical_size,
                refresh: cand.refresh_mhz as i32,
            };
            let (cur_phys_w, cur_phys_h, cur_refresh, cur_transform) = drm
                .surfaces
                .get(&crtc_h)
                .map(|s| {
                    (
                        s.policy.physical_size.w,
                        s.policy.physical_size.h,
                        s.output.current_mode().map_or(60_000, |m| m.refresh),
                        s.output.current_transform(),
                    )
                })
                .unwrap_or((new_physical_size.w, new_physical_size.h, new_wayland_mode.refresh, Transform::Normal));

            state.connector_infos.insert(
                name.clone(),
                OutputConnectorInfo {
                    name: name.clone(),
                    enabled: true,
                    is_virtual: false,
                    physical_w: cur_phys_w,
                    physical_h: cur_phys_h,
                    physical_mm_w: phys_mm.0 as i32,
                    physical_mm_h: phys_mm.1 as i32,
                    refresh_mhz: cur_refresh,
                    transform: cur_transform,
                    make: "Veyra".to_string(),
                    model: name.clone(),
                    modes: mode_list.clone(),
                },
            );

            let current_mode_tuple = Some((cur_phys_w, cur_phys_h, cur_refresh));
            let next_mode_tuple = (
                new_wayland_mode.size.w,
                new_wayland_mode.size.h,
                new_wayland_mode.refresh,
            );
            if !drm_preferred_mode_changed(current_mode_tuple, next_mode_tuple) {
                continue;
            }

            let init_elements = smithay::backend::drm::output::DrmOutputRenderElements::<
                GlesRenderer,
                DrmRenderElement,
            >::new();
            let mut mode_updated = None;
            if let Some(entry) = drm.surfaces.get_mut(&crtc_h) {
                if let Err(err) =
                    entry
                        .drm_output
                        .use_mode(drm_mode, &mut drm.renderer, &init_elements)
                {
                    warn!(
                        connector = %entry.connector_name,
                        ?crtc_h,
                        width = cand.width,
                        height = cand.height,
                        ?err,
                        "Failed to switch existing DRM connector mode"
                    );
                    continue;
                }
                let explicit_render_scale = if drm.primary_crtc == Some(crtc_h) {
                    state.prism_config.explicit_render_scale
                } else {
                    None
                };
                let new_policy = OutputRenderPolicy::resolve(
                    new_physical_size,
                    entry.policy.requested_scale,
                    entry.policy.requested_mode,
                    explicit_render_scale,
                    state.prism_config.budget,
                );
                entry.policy = new_policy.clone();
                entry.offscreen = None;
                entry.wallpaper_backdrop = None;
                entry.direct_backdrop = None;
                entry.drm_output.reset_buffers();
                entry.waiting_for_vblank = false;
                entry.vblank_wait_started_at = None;
                entry.last_vblank_at = None;
                entry.last_flip_error_at = None;
                entry.scene_dirty = true;
                entry.pending_render = true;
                mode_updated = Some((
                    entry.output.clone(),
                    entry.connector_name.clone(),
                    new_policy,
                ));
            }
            if let Some((out, connector_name, new_policy)) = mode_updated {
                if let Some(ref mut effects) = drm.effects {
                    effects.invalidate_blur();
                }
                state.apply_output_mode_change(&out, new_wayland_mode, new_policy);
                if let Some(c) = state.connector_infos.get_mut(&connector_name) {
                    c.physical_w = new_physical_size.w;
                    c.physical_h = new_physical_size.h;
                    c.refresh_mhz = new_wayland_mode.refresh;
                }
                info!(
                    connector = %connector_name,
                    ?crtc_h,
                    width = cand.width,
                    height = cand.height,
                    refresh_hz = format_args!("{:.2}", f64::from(cand.refresh_mhz) / 1000.0),
                    "Updated existing standalone DRM output mode"
                );
            }
            continue;
        }

        let is_disabled = drm.disabled_connectors.contains_key(&name)
            || (desired_opt.as_ref().and_then(|d| d.enabled) == Some(false)
                && !drm.surfaces.is_empty());
        if is_disabled {
            drm.disabled_connectors.insert(name.clone(), info.handle());
            let fallback_cand = pick_connector_mode_idx(&candidates, desired_opt.as_ref())
                .map(|idx| candidates[idx]);
            state.connector_infos.insert(
                name.clone(),
                OutputConnectorInfo {
                    name: name.clone(),
                    enabled: false,
                    is_virtual: false,
                    physical_w: fallback_cand.map_or(1920, |c| i32::from(c.width)),
                    physical_h: fallback_cand.map_or(1080, |c| i32::from(c.height)),
                    physical_mm_w: phys_mm.0 as i32,
                    physical_mm_h: phys_mm.1 as i32,
                    refresh_mhz: fallback_cand.map_or(60_000, |c| c.refresh_mhz as i32),
                    transform: desired_opt
                        .as_ref()
                        .and_then(|d| d.transform)
                        .unwrap_or(Transform::Normal),
                    make: "Veyra".to_string(),
                    model: name.clone(),
                    modes: mode_list,
                },
            );
            continue;
        }

        let current_crtc_idx = info
            .current_encoder()
            .and_then(|enc| drm.output_manager.device().get_encoder(enc).ok())
            .and_then(|enc_info| enc_info.crtc())
            .and_then(|c| crtc_handles.iter().position(|&h| h == c));

        let mut compat_indices = Vec::new();
        for &enc_h in info.encoders() {
            if let Ok(enc_info) = drm.output_manager.device().get_encoder(enc_h) {
                for crtc_h in resources.filter_crtcs(enc_info.possible_crtcs()) {
                    if !existing_crtcs.contains(&crtc_h)
                        && let Some(idx) = crtc_handles.iter().position(|&h| h == crtc_h)
                        && !compat_indices.contains(&idx)
                    {
                        compat_indices.push(idx);
                    }
                }
            }
        }

        plan_inputs.push((name.clone(), current_crtc_idx, compat_indices));
        new_connectors_by_name.insert(name, (info, candidates, mode_list));
    }

    let (assignments, skipped) = plan_connector_crtcs(&plan_inputs);
    for skip in skipped {
        warn!(
            connector = %skip.connector_name,
            reason = skip.reason,
            "Skipped connected DRM connector"
        );
    }

    for assign in assignments {
        let Some((info, candidates, mode_list)) = new_connectors_by_name.remove(&assign.connector_name)
        else {
            continue;
        };
        let crtc_h = crtc_handles[assign.crtc_index];
        let desired_opt = state
            .desired_output_configs
            .get(&assign.connector_name)
            .cloned();
        let Some(mode_idx) = pick_connector_mode_idx(&candidates, desired_opt.as_ref()) else {
            continue;
        };
        let drm_mode = info.modes()[mode_idx];
        let cand = candidates[mode_idx];
        let physical_size: Size<i32, Physical> =
            (i32::from(cand.width), i32::from(cand.height)).into();
        let phys_mm = info.size().unwrap_or((0, 0));
        let requested_scale = desired_opt
            .as_ref()
            .and_then(|d| d.scale)
            .unwrap_or_else(|| {
                if state.prism_config.auto_scale {
                    crate::prism::recommend_scale(
                        physical_size,
                        crate::prism::effective_physical_mm(&assign.connector_name, phys_mm),
                    )
                } else {
                    state.prism_config.requested_scale.unwrap_or(1.0)
                }
            });
        let requested_mode = desired_opt
            .as_ref()
            .and_then(|d| d.prism_mode)
            .unwrap_or(state.prism_config.requested_mode);
        let explicit_render_scale = desired_opt
            .as_ref()
            .and_then(|d| d.render_scale)
            .unwrap_or(state.prism_config.explicit_render_scale);
        let policy = OutputRenderPolicy::resolve(
            physical_size,
            requested_scale,
            requested_mode,
            explicit_render_scale,
            state.prism_config.budget,
        );
        let initial_transform = desired_opt
            .as_ref()
            .and_then(|d| d.transform)
            .unwrap_or(Transform::Normal);

        let output = Output::new(
            assign.connector_name.clone(),
            PhysicalProperties {
                size: (phys_mm.0 as i32, phys_mm.1 as i32).into(),
                subpixel: Subpixel::Unknown,
                make: "Veyra".into(),
                model: assign.connector_name.clone(),
            },
        );
        let output_global = output.create_global::<VeyraState>(&state.display_handle);
        state.register_output_global(output.name(), output_global);
        let client_mode = OutputMode {
            size: policy.client_output_mode_size(),
            refresh: cand.refresh_mhz as i32,
        };
        output.change_current_state(
            Some(client_mode),
            Some(initial_transform),
            Some(policy.client_output_scale()),
            Some((0, 0).into()),
        );
        output.set_preferred(client_mode);

        let init_elements = smithay::backend::drm::output::DrmOutputRenderElements::<
            GlesRenderer,
            DrmRenderElement,
        >::new();
        let drm_output = match drm.output_manager.initialize_output(
            crtc_h,
            drm_mode,
            &[info.handle()],
            &output,
            None,
            &mut drm.renderer,
            &init_elements,
        ) {
            Ok(out) => out,
            Err(err) => {
                warn!(
                    connector = %assign.connector_name,
                    ?crtc_h,
                    ?err,
                    "Failed to initialize DRM CRTC output"
                );
                continue;
            }
        };

        let has_hw_cursor_plane =
            drm_output.with_compositor(|c| !c.surface().planes().cursor.is_empty());

        if !drm.placeholder_replaced {
            state.replace_primary_output_for_drm(output.clone(), physical_size, policy.clone());
            drm.placeholder_replaced = true;
            drm.primary_crtc = Some(crtc_h);
        } else {
            state.register_output_policy(output.name(), policy.clone());
            state.layout.map_output(&output, (0, 0).into());
            if drm.primary_crtc.is_none() {
                drm.primary_crtc = Some(crtc_h);
            }
        }

        state.connector_infos.insert(
            assign.connector_name.clone(),
            OutputConnectorInfo {
                name: assign.connector_name.clone(),
                enabled: true,
                is_virtual: false,
                physical_w: physical_size.w,
                physical_h: physical_size.h,
                physical_mm_w: phys_mm.0 as i32,
                physical_mm_h: phys_mm.1 as i32,
                refresh_mhz: cand.refresh_mhz as i32,
                transform: initial_transform,
                make: "Veyra".to_string(),
                model: assign.connector_name.clone(),
                modes: mode_list,
            },
        );

        info!(
            connector = %assign.connector_name,
            ?crtc_h,
            width = cand.width,
            height = cand.height,
            refresh_hz = format_args!("{:.2}", f64::from(cand.refresh_mhz) / 1000.0),
            requested_scale = policy.requested_scale,
            strategy = ?policy.effective_strategy,
            target_w = policy.render_target_size.w,
            target_h = policy.render_target_size.h,
            has_hw_cursor_plane,
            "Initialized standalone DRM output"
        );

        drm.surfaces.insert(
            crtc_h,
            DrmSurfaceEntry {
                connector: info.handle(),
                connector_name: assign.connector_name,
                output,
                drm_output,
                policy,
                offscreen: None,
                wallpaper_backdrop: None,
                direct_backdrop: None,
                waiting_for_vblank: false,
                vblank_wait_started_at: None,
                last_flip_error_at: None,
                pending_render: true,
                scene_dirty: true,
                has_hw_cursor_plane,
                frame_stats: FrameTimingStats::default(),
                telemetry: DrmOutputTelemetry::default(),
                last_vblank_at: None,
                first_flip_completed: false,
            },
        );
    }

    apply_output_positions(drm, state);

    if drm
        .primary_crtc
        .is_none_or(|c| !drm.surfaces.contains_key(&c))
    {
        let mut ordered: Vec<crtc::Handle> = drm.surfaces.keys().copied().collect();
        ordered.sort_by(|a, b| {
            drm.surfaces[a]
                .connector_name
                .cmp(&drm.surfaces[b].connector_name)
        });
        if let Some(promoted) = ordered.into_iter().next() {
            drm.primary_crtc = Some(promoted);
            let entry = &drm.surfaces[&promoted];
            let origin = state
                .layout
                .output_geometry(&entry.output)
                .map_or((0, 0).into(), |g| g.loc);
            let phys_size = entry.policy.physical_size;
            state.set_active_primary_output(
                entry.output.clone(),
                phys_size,
                origin,
                entry.policy.clone(),
            );
            info!(
                connector = %entry.connector_name,
                ?promoted,
                "Promoted surviving DRM connector to primary output"
            );
        }
    }

    state.clamp_pointer_to_outputs();
    for surface in drm.surfaces.values_mut() {
        surface.scene_dirty = true;
        surface.pending_render = true;
    }
    Ok(())
}

fn apply_output_positions(drm: &mut DrmBackendState, state: &mut VeyraState) {
    let mut ordered_phys: Vec<crtc::Handle> = drm.surfaces.keys().copied().collect();
    ordered_phys.sort_by(|a, b| {
        drm.surfaces[a]
            .connector_name
            .cmp(&drm.surfaces[b].connector_name)
    });
    let mut ordered_virt: Vec<String> = drm.virtual_surfaces.keys().cloned().collect();
    ordered_virt.sort();

    let mut placed_max_x = 0i32;
    let mut has_explicit = false;
    let mut unplaced_phys: Vec<crtc::Handle> = Vec::new();
    let mut unplaced_virt: Vec<String> = Vec::new();

    for crtc_h in &ordered_phys {
        let entry = &drm.surfaces[crtc_h];
        if let Some(cfg) = state.desired_output_configs.get(&entry.connector_name)
            && let (Some(x), Some(y)) = (cfg.x, cfg.y)
        {
            has_explicit = true;
            let origin: Point<i32, Logical> = (x, y).into();
            let sz = oriented_logical_size(&entry.policy, entry.output.current_transform());
            placed_max_x = placed_max_x.max(x + sz.w);
            entry
                .output
                .change_current_state(None, None, None, Some(origin));
            state.layout.map_output(&entry.output, origin);
            continue;
        }
        unplaced_phys.push(*crtc_h);
    }
    for vname in &ordered_virt {
        let entry = &drm.virtual_surfaces[vname];
        if let Some(cfg) = state.desired_output_configs.get(&entry.name)
            && let (Some(x), Some(y)) = (cfg.x, cfg.y)
        {
            has_explicit = true;
            let origin: Point<i32, Logical> = (x, y).into();
            let sz = oriented_logical_size(&entry.policy, entry.output.current_transform());
            placed_max_x = placed_max_x.max(x + sz.w);
            entry
                .output
                .change_current_state(None, None, None, Some(origin));
            state.layout.map_output(&entry.output, origin);
            continue;
        }
        unplaced_virt.push(vname.clone());
    }

    let mut cursor_x = if has_explicit { placed_max_x } else { 0 };
    for crtc_h in unplaced_phys {
        let entry = &drm.surfaces[&crtc_h];
        let origin: Point<i32, Logical> = (cursor_x, 0).into();
        let sz = oriented_logical_size(&entry.policy, entry.output.current_transform());
        entry
            .output
            .change_current_state(None, None, None, Some(origin));
        state.layout.map_output(&entry.output, origin);
        cursor_x += sz.w;
    }
    for vname in unplaced_virt {
        let entry = &drm.virtual_surfaces[&vname];
        let origin: Point<i32, Logical> = (cursor_x, 0).into();
        let sz = oriented_logical_size(&entry.policy, entry.output.current_transform());
        entry
            .output
            .change_current_state(None, None, None, Some(origin));
        state.layout.map_output(&entry.output, origin);
        cursor_x += sz.w;
    }

    let mut outputs: Vec<Output> = drm.surfaces.values().map(|e| e.output.clone()).collect();
    outputs.extend(drm.virtual_surfaces.values().map(|e| e.output.clone()));
    for out in outputs {
        state.recompute_usable_viewport(&out);
        state.layout.reconfigure_lock_surface_for_output(&out);
    }
    state.layout.sync_active_workspace_now();
    state.clamp_pointer_to_outputs();
}

fn apply_pending_drm_virtual_ops(drm: &mut DrmBackendState, state: &mut VeyraState) {
    let ops = std::mem::take(&mut state.pending_virtual_output_ops);
    if ops.is_empty() {
        return;
    }
    let mut changed = false;
    for op in ops {
        match op {
            PendingVirtualOutputOp::Create(spec) => {
                let (output, policy) = state.install_virtual_output(&spec);
                drm.export_buffers.remove(&spec.name);
                drm.virtual_surfaces.insert(
                    spec.name.clone(),
                    DrmVirtualSurfaceEntry {
                        name: spec.name,
                        output,
                        policy,
                        refresh_mhz: spec.refresh_mhz,
                        last_render_at: None,
                        pending_render: true,
                        scene_dirty: true,
                    },
                );
                changed = true;
            }
            PendingVirtualOutputOp::Destroy { name } => {
                drm.virtual_surfaces.remove(&name);
                drm.export_buffers.remove(&name);
                state.uninstall_virtual_output(&name);
                changed = true;
            }
        }
    }
    if changed {
        apply_output_positions(drm, state);
        if let Some(ref mut effects) = drm.effects {
            effects.invalidate_blur();
        }
        for surface in drm.surfaces.values_mut() {
            surface.scene_dirty = true;
            surface.pending_render = true;
        }
        state.pending_redraw = true;
        state.cursor_dirty = true;
    }
}

fn ensure_export_dmabuf_ring<'a>(
    virtual_allocator: &mut GbmAllocator<DrmDeviceFd>,
    dmabuf_formats: &[smithay::backend::allocator::Format],
    export_buffers: &'a mut HashMap<String, ExportDmabufRing>,
    name: &str,
    size: Size<i32, Physical>,
) -> Option<&'a mut ExportDmabufRing> {
    let needs_alloc = export_buffers
        .get(name)
        .is_none_or(|ring| ring.size != size);
    if needs_alloc {
        export_buffers.remove(name);
        let mut allocated: Option<ExportDmabufRing> = None;
        for fourcc in [Fourcc::Xrgb8888, Fourcc::Argb8888] {
            let mut mods: Vec<Modifier> = dmabuf_formats
                .iter()
                .filter(|f| f.code == fourcc && f.modifier != Modifier::Invalid)
                .map(|f| f.modifier)
                .collect();
            if mods.is_empty() {
                mods.push(Modifier::Invalid);
            }
            let Ok(bo0) = virtual_allocator.create_buffer(size.w as u32, size.h as u32, fourcc, &mods)
            else {
                continue;
            };
            let Ok(bo1) = virtual_allocator.create_buffer(size.w as u32, size.h as u32, fourcc, &mods)
            else {
                continue;
            };
            let (Ok(d0), Ok(d1)) = (bo0.export(), bo1.export()) else {
                continue;
            };
            allocated = Some(ExportDmabufRing {
                size,
                slots: [
                    ExportDmabufSlot {
                        _bo: bo0,
                        dmabuf: d0,
                    },
                    ExportDmabufSlot {
                        _bo: bo1,
                        dmabuf: d1,
                    },
                ],
                next_idx: 0,
            });
            break;
        }
        let ring = allocated?;
        export_buffers.insert(name.to_string(), ring);
    }
    export_buffers.get_mut(name)
}

fn render_output_into_dmabuf(
    renderer: &mut GlesRenderer,
    effects: &mut Option<VeyraEffectPipeline>,
    cursor_cache: &mut CursorThemeCache,
    state: &mut VeyraState,
    output: &Output,
    dmabuf: &mut Dmabuf,
    overlay_cursor: bool,
) -> Result<(), String> {
    let out_name = output.name();
    let policy = state.policy_for_output(output).clone();
    let out_transform = output.current_transform();
    let oriented_phys = out_transform.transform_size(policy.physical_size);
    if oriented_phys.w <= 0 || oriented_phys.h <= 0 {
        return Err(format!("invalid output dimensions for {out_name}"));
    }

    ensure_effects_initialized(effects, renderer);
    cursor_cache.sync_config(
        &state.cursor_theme,
        state.cursor_size,
        state.cursor_theme_generation,
    );

    let output_scale = Scale::from(policy.requested_scale);
    let output_geo = state.layout.output_geometry(output).unwrap_or_else(|| {
        Rectangle::new(
            (0, 0).into(),
            (
                policy.logical_size.w.round() as i32,
                policy.logical_size.h.round() as i32,
            )
                .into(),
        )
    });

    let mut elements: Vec<DrmRenderElement> = Vec::new();
    if overlay_cursor {
        elements.extend(build_cursor_elements(
            renderer,
            state,
            cursor_cache,
            output_geo,
            output_scale,
        ));
    }
    elements.extend(build_dnd_icon_elements(
        renderer,
        state,
        output_geo,
        output_scale,
    ));
    let flow_elements =
        state
            .layout
            .render_elements(renderer, output, output_scale, effects.as_ref());
    elements.extend(flow_elements.into_iter().map(DrmRenderElement::Flow));

    let mut tracker = OutputDamageTracker::new(oriented_phys, output_scale, out_transform);
    let mut fb = renderer
        .bind(dmabuf)
        .map_err(|err| format!("failed binding DMABUF for {out_name}: {err}"))?;
    let res = tracker
        .render_output(renderer, &mut fb, 0, &elements, CLEAR_COLOR)
        .map_err(|err| format!("DMABUF render_output failed for {out_name}: {err:?}"))?;
    drop(fb);
    wait_sync_point(&res.sync, renderer, res.damage.is_some());
    Ok(())
}

fn fulfill_pending_dmabuf_screencopies_drm(drm: &mut DrmBackendState, state: &mut VeyraState) {
    let pending = std::mem::take(&mut state.pending_screencopies);
    if pending.is_empty() {
        return;
    }

    let now = Instant::now();
    let ts = screencopy_timestamp_parts(state);
    let mut remaining_shm: Vec<PendingScreencopy> = Vec::new();

    for mut req in pending {
        let is_dmabuf = matches!(req.target, ScreencopyTarget::Dmabuf(_));
        if !is_dmabuf {
            remaining_shm.push(req);
            continue;
        }
        if !req.frame.is_alive() {
            continue;
        }
        let out_name = req.output.name();
        let lock_blocked = state.is_session_locked()
            && !(state.allow_remote_lock_screen && state.virtual_outputs.contains(&out_name));
        if lock_blocked {
            req.frame.failed();
            continue;
        }

        let overlay_cursor = req.overlay_cursor;
        let render_res = {
            let ScreencopyTarget::Dmabuf(ref mut dmabuf) = req.target else {
                unreachable!();
            };
            render_output_into_dmabuf(
                &mut drm.renderer,
                &mut drm.effects,
                &mut drm.cursor_cache,
                state,
                &req.output,
                dmabuf,
                overlay_cursor,
            )
        };
        match render_res {
            Ok(()) => {
                finish_screencopy_frame(&req, ts);
                if let Some(vs) = drm.virtual_surfaces.get_mut(&out_name) {
                    vs.last_render_at = Some(now);
                    vs.pending_render = false;
                    vs.scene_dirty = false;
                    state.send_frame_callbacks(&req.output);
                }
            }
            Err(err) => {
                warn!(output = %out_name, %err, "DRM DMABUF screencopy failed");
                req.frame.failed();
            }
        }
    }

    state.pending_screencopies = remaining_shm;
}

fn render_virtual_outputs_and_fulfill_dmabuf_exports(
    drm: &mut DrmBackendState,
    state: &mut VeyraState,
) {
    let now = Instant::now();
    let pending = std::mem::take(&mut state.pending_dmabuf_exports);
    let ts = timestamp_parts(state);
    let mut serviced_virtual: HashSet<String> = HashSet::new();

    for req in pending {
        if !req.frame.is_alive() {
            continue;
        }
        if state.is_session_locked() && !state.allow_remote_lock_screen {
            req.frame.cancel(CancelReason::Temporary);
            continue;
        }
        let out_name = req.output.name();
        let policy = state.policy_for_output(&req.output).clone();
        let out_transform = req.output.current_transform();
        let oriented_phys = out_transform.transform_size(policy.physical_size);
        if oriented_phys.w <= 0 || oriented_phys.h <= 0 {
            req.frame.cancel(CancelReason::Permanent);
            continue;
        }

        let Some(ring) = ensure_export_dmabuf_ring(
            &mut drm.virtual_allocator,
            &drm.dmabuf_formats,
            &mut drm.export_buffers,
            &out_name,
            oriented_phys,
        ) else {
            warn!(output = %out_name, ?oriented_phys, "Failed allocating DMABUF export ring");
            req.frame.cancel(CancelReason::Temporary);
            continue;
        };

        let slot_idx = ring.next_idx % 2;
        ring.next_idx = (slot_idx + 1) % 2;
        let dmabuf_target = &mut ring.slots[slot_idx].dmabuf;

        if let Err(err) = render_output_into_dmabuf(
            &mut drm.renderer,
            &mut drm.effects,
            &mut drm.cursor_cache,
            state,
            &req.output,
            dmabuf_target,
            req.overlay_cursor,
        ) {
            warn!(output = %out_name, %err, "DMABUF export render_output failed");
            req.frame.cancel(CancelReason::Temporary);
            continue;
        }

        send_dmabuf_frame(&req.frame, dmabuf_target, ts);

        if let Some(vs) = drm.virtual_surfaces.get_mut(&out_name) {
            vs.last_render_at = Some(now);
            vs.pending_render = false;
            vs.scene_dirty = false;
            serviced_virtual.insert(out_name.clone());
        }
    }

    let virtual_names: Vec<String> = drm.virtual_surfaces.keys().cloned().collect();
    for vname in virtual_names {
        let should_pace = {
            let vs = &drm.virtual_surfaces[&vname];
            if !vs.pending_render && !vs.scene_dirty {
                false
            } else {
                let min_interval = Duration::from_secs_f64(
                    1000.0 / f64::from(vs.refresh_mhz.max(24_000)),
                );
                vs.last_render_at
                    .is_none_or(|t| now.saturating_duration_since(t) >= min_interval)
            }
        };
        if serviced_virtual.contains(&vname) || should_pace {
            let out = drm.virtual_surfaces[&vname].output.clone();
            if let Some(vs) = drm.virtual_surfaces.get_mut(&vname) {
                vs.last_render_at = Some(now);
                vs.pending_render = false;
                vs.scene_dirty = false;
            }
            state.send_frame_callbacks(&out);
        }
    }
}

fn apply_pending_drm_output_reconfigs(drm: &mut DrmBackendState, state: &mut VeyraState) {
    let reqs = std::mem::take(&mut state.pending_output_reconfigs);
    if reqs.is_empty() {
        return;
    }

    let mut need_rescan = false;
    let mut need_reposition = false;
    let mut any_changed = false;

    for req in reqs {
        if req.enabled == Some(false) {
            if let Some((&crtc_h, _)) = drm
                .surfaces
                .iter()
                .find(|(_, e)| e.connector_name == req.name)
            {
                if drm.surfaces.len() <= 1 {
                    warn!(connector = %req.name, "Refusing to disable last active DRM output");
                    continue;
                }
                if let Some(removed) = drm.surfaces.remove(&crtc_h) {
                    drm.disabled_connectors
                        .insert(removed.connector_name.clone(), removed.connector);
                    if let Some(c) = state.connector_infos.get_mut(&removed.connector_name) {
                        c.enabled = false;
                    }
                    let surviving = drm.surfaces.values().next().map(|e| e.output.clone());
                    state.handle_output_disconnected(&removed.output, surviving.as_ref());
                    if drm.primary_crtc == Some(crtc_h) {
                        drm.primary_crtc = drm.surfaces.keys().next().copied();
                    }
                    info!(connector = %removed.connector_name, ?crtc_h, "Disabled DRM output on request");
                    need_reposition = true;
                    any_changed = true;
                }
            }
            continue;
        }

        if req.enabled == Some(true) && drm.disabled_connectors.contains_key(&req.name) {
            drm.disabled_connectors.remove(&req.name);
            need_rescan = true;
            any_changed = true;
            continue;
        }

        let Some((&crtc_h, _)) = drm
            .surfaces
            .iter()
            .find(|(_, e)| e.connector_name == req.name)
        else {
            if let Some(vs) = drm.virtual_surfaces.get_mut(&req.name) {
                let mut virt_changed = false;
                if let (Some(req_w), Some(req_h)) = (req.width, req.height)
                    && (320..=7680).contains(&req_w)
                    && (240..=4320).contains(&req_h)
                {
                    let cur_w = vs.policy.physical_size.w;
                    let cur_h = vs.policy.physical_size.h;
                    let target_hz = req.refresh_mhz.unwrap_or(vs.refresh_mhz).clamp(24_000, 240_000);
                    if cur_w != req_w || cur_h != req_h || vs.refresh_mhz != target_hz {
                        let new_phys: Size<i32, Physical> = (req_w, req_h).into();
                        let new_policy = OutputRenderPolicy::resolve(
                            new_phys,
                            vs.policy.requested_scale,
                            vs.policy.requested_mode,
                            None,
                            state.prism_config.budget,
                        );
                        vs.policy = new_policy.clone();
                        vs.refresh_mhz = target_hz;
                        let out_clone = vs.output.clone();
                        state.apply_output_mode_change(
                            &out_clone,
                            OutputMode {
                                size: new_phys,
                                refresh: target_hz,
                            },
                            new_policy,
                        );
                        if let Some(c) = state.connector_infos.get_mut(&req.name) {
                            c.physical_w = req_w;
                            c.physical_h = req_h;
                            c.refresh_mhz = target_hz;
                        }
                        drm.export_buffers.remove(&req.name);
                        need_reposition = true;
                        virt_changed = true;
                    }
                }
                if (req.scale.is_some() || req.prism_mode.is_some() || req.render_scale.is_some())
                    && let Ok(new_policy) = state.set_output_policy(
                        Some(&req.name),
                        req.scale,
                        req.prism_mode,
                        req.render_scale,
                    )
                    && let Some(vs) = drm.virtual_surfaces.get_mut(&req.name)
                {
                    vs.policy = new_policy;
                    need_reposition = true;
                    virt_changed = true;
                }
                if let Some(next_transform) = req.transform
                    && let Some(vs) = drm.virtual_surfaces.get_mut(&req.name)
                    && vs.output.current_transform() != next_transform
                {
                    vs.output
                        .change_current_state(None, Some(next_transform), None, None);
                    if let Some(c) = state.connector_infos.get_mut(&req.name) {
                        c.transform = next_transform;
                    }
                    drm.export_buffers.remove(&req.name);
                    need_reposition = true;
                    virt_changed = true;
                }
                if req.x.is_some() || req.y.is_some() {
                    need_reposition = true;
                    virt_changed = true;
                }
                if virt_changed {
                    if let Some(vs) = drm.virtual_surfaces.get_mut(&req.name) {
                        vs.scene_dirty = true;
                        vs.pending_render = true;
                    }
                    any_changed = true;
                }
            }
            continue;
        };

        if let (Some(req_w), Some(req_h)) = (req.width, req.height)
            && let Some(raw_modes) = drm.connector_modes.get(&req.name)
        {
            let cur_w = drm.surfaces[&crtc_h].policy.physical_size.w;
            let cur_h = drm.surfaces[&crtc_h].policy.physical_size.h;
            let cur_hz = drm.surfaces[&crtc_h]
                .output
                .current_mode()
                .map_or(60_000, |m| m.refresh);
            let target_hz = req.refresh_mhz.unwrap_or(cur_hz);
            let mut best_mode: Option<(smithay::reexports::drm::control::Mode, i32, u32)> = None;
            for &m in raw_modes {
                if i32::from(m.size().0) == req_w && i32::from(m.size().1) == req_h {
                    let m_hz =
                        calculate_refresh_mhz(m.clock(), m.hsync().2, m.vsync().2, m.vscan()) as i32;
                    let diff = (m_hz - target_hz).unsigned_abs();
                    if best_mode.is_none_or(|(_, _, b)| diff < b) {
                        best_mode = Some((m, m_hz, diff));
                    }
                }
            }
            if let Some((drm_mode, actual_hz, _)) = best_mode
                && (cur_w != req_w || cur_h != req_h || (cur_hz - actual_hz).abs() > 1500)
            {
                let init_elements = smithay::backend::drm::output::DrmOutputRenderElements::<
                    GlesRenderer,
                    DrmRenderElement,
                >::new();
                let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
                match entry
                    .drm_output
                    .use_mode(drm_mode, &mut drm.renderer, &init_elements)
                {
                    Ok(()) => {
                        let new_phys: Size<i32, Physical> = (req_w, req_h).into();
                        let explicit = if drm.primary_crtc == Some(crtc_h) {
                            state.prism_config.explicit_render_scale
                        } else {
                            None
                        };
                        let new_policy = OutputRenderPolicy::resolve(
                            new_phys,
                            entry.policy.requested_scale,
                            entry.policy.requested_mode,
                            explicit,
                            state.prism_config.budget,
                        );
                        entry.policy = new_policy.clone();
                        entry.offscreen = None;
                        entry.wallpaper_backdrop = None;
                        entry.direct_backdrop = None;
                        entry.drm_output.reset_buffers();
                        entry.waiting_for_vblank = false;
                        entry.vblank_wait_started_at = None;
                        entry.last_vblank_at = None;
                        entry.last_flip_error_at = None;
                        entry.scene_dirty = true;
                        entry.pending_render = true;
                        let out_clone = entry.output.clone();
                        state.apply_output_mode_change(
                            &out_clone,
                            OutputMode {
                                size: new_phys,
                                refresh: actual_hz,
                            },
                            new_policy,
                        );
                        if let Some(c) = state.connector_infos.get_mut(&req.name) {
                            c.physical_w = req_w;
                            c.physical_h = req_h;
                            c.refresh_mhz = actual_hz;
                        }
                        need_reposition = true;
                        any_changed = true;
                    }
                    Err(err) => {
                        warn!(connector = %req.name, req_w, req_h, ?err, "DRM mode switch rejected");
                    }
                }
            }
        }

        if req.scale.is_some() || req.prism_mode.is_some() || req.render_scale.is_some() {
            if let Ok(new_policy) = state.set_output_policy(
                Some(&req.name),
                req.scale,
                req.prism_mode,
                req.render_scale,
            ) {
                if let Some(entry) = drm.surfaces.get_mut(&crtc_h) {
                    entry.policy = new_policy;
                    entry.offscreen = None;
                    entry.wallpaper_backdrop = None;
                    entry.direct_backdrop = None;
                    entry.scene_dirty = true;
                    entry.pending_render = true;
                }
                need_reposition = true;
                any_changed = true;
            }
        }

        if let Some(next_transform) = req.transform {
            let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
            if entry.output.current_transform() != next_transform {
                entry
                    .output
                    .change_current_state(None, Some(next_transform), None, None);
                entry.offscreen = None;
                entry.wallpaper_backdrop = None;
                entry.direct_backdrop = None;
                entry.scene_dirty = true;
                entry.pending_render = true;
                if let Some(c) = state.connector_infos.get_mut(&req.name) {
                    c.transform = next_transform;
                }
                need_reposition = true;
                any_changed = true;
            }
        }

        if req.x.is_some() || req.y.is_some() {
            need_reposition = true;
            any_changed = true;
        }
    }

    if need_rescan {
        if let Err(err) = scan_connectors(drm, state, false) {
            warn!(?err, "DRM connector rescan after re-enable failed");
        }
    } else if need_reposition && (!drm.surfaces.is_empty() || !drm.virtual_surfaces.is_empty()) {
        apply_output_positions(drm, state);
    }

    if any_changed {
        if let Some(ref mut effects) = drm.effects {
            effects.invalidate_blur();
        }
        state.notify_all_surfaces_scale_preferences();
        state.pending_redraw = true;
        state.cursor_dirty = true;
        for surface in drm.surfaces.values_mut() {
            surface.scene_dirty = true;
            surface.pending_render = true;
        }
        for vsurface in drm.virtual_surfaces.values_mut() {
            vsurface.scene_dirty = true;
            vsurface.pending_render = true;
        }
    }
}

fn drm_frame_flags(is_supersampling: bool, enable_hw_cursor: bool) -> FrameFlags {
    if is_supersampling {
        if enable_hw_cursor {
            FrameFlags::ALLOW_CURSOR_PLANE_SCANOUT
        } else {
            FrameFlags::empty()
        }
    } else if enable_hw_cursor {
        FrameFlags::DEFAULT
    } else {
        FrameFlags::DEFAULT.difference(FrameFlags::ALLOW_CURSOR_PLANE_SCANOUT)
    }
}

fn render_all_drm_outputs(drm: &mut DrmBackendState, loop_data: &mut LoopData) {
    let mut any_policy_changed = false;
    let mut any_logical_changed = false;
    let crtcs: Vec<crtc::Handle> = drm.surfaces.keys().copied().collect();
    for &crtc_h in &crtcs {
        if let Some(entry) = drm.surfaces.get_mut(&crtc_h) {
            let next_policy = loop_data.state.policy_for_output(&entry.output).clone();
            if entry.policy != next_policy {
                any_policy_changed = true;
                if entry.policy.logical_size != next_policy.logical_size {
                    any_logical_changed = true;
                }
                entry.offscreen = None;
                entry.wallpaper_backdrop = None;
                entry.direct_backdrop = None;
                entry.scene_dirty = true;
                entry.pending_render = true;
                entry.policy = next_policy;
            }
        }
    }
    if any_policy_changed && let Some(ref mut effects) = drm.effects {
        effects.invalidate_blur();
    }
    if any_logical_changed && drm.surfaces.len() > 1 {
        apply_output_positions(drm, &mut loop_data.state);
    }

    let now = Instant::now();
    for crtc_h in crtcs {
        let mut expired_output = None;
        let should_render = if let Some(entry) = drm.surfaces.get_mut(&crtc_h) {
            if is_vblank_watchdog_expired(
                entry.waiting_for_vblank,
                entry.vblank_wait_started_at,
                now,
            ) {
                warn!(
                    connector = %entry.connector_name,
                    "DRM VBlank watchdog expired; resetting output buffers to recover scanout"
                );
                entry.drm_output.reset_buffers();
                entry.waiting_for_vblank = false;
                entry.vblank_wait_started_at = None;
                entry.last_vblank_at = None;
                entry.last_flip_error_at = None;
                entry.scene_dirty = true;
                entry.pending_render = true;
                expired_output = Some(entry.output.clone());
            }
            entry.pending_render
                && !entry.waiting_for_vblank
                && is_retry_backoff_elapsed(entry.last_flip_error_at, DRM_FLIP_ERROR_BACKOFF, now)
        } else {
            false
        };
        if let Some(ref out) = expired_output {
            loop_data.state.send_frame_callbacks(out);
        }
        if !should_render {
            continue;
        }
        let (output, first_flip_completed) = {
            let entry = &drm.surfaces[&crtc_h];
            (entry.output.clone(), entry.first_flip_completed)
        };
        let output_name = output.name();
        if drm.defer_first_flip && !first_flip_completed {
            let is_locked = loop_data.state.is_session_locked();
            let timeout = if is_locked {
                Duration::from_millis(2500)
            } else {
                drm.handoff_config.timeout
            };
            let surface_ready = if is_locked {
                loop_data
                    .state
                    .layout
                    .has_committed_lock_surface(&output_name)
            } else {
                loop_data.state.layout.has_committed_layer_surface(&output)
            };
            let timed_out = drm.startup_instant.elapsed() >= timeout;
            if !surface_ready && !timed_out {
                continue;
            }
            if !surface_ready && timed_out {
                warn!(
                    output = %output_name,
                    timeout_ms = timeout.as_millis() as u64,
                    "Timed out waiting for initial surface commit; flipping fail-closed backdrop"
                );
            }
        }

        if let Err(err) = render_single_drm_output(drm, &mut loop_data.state, crtc_h) {
            warn!(?crtc_h, ?err, "Error rendering standalone DRM output frame");
        }
    }
}

fn render_single_drm_output(
    drm: &mut DrmBackendState,
    state: &mut VeyraState,
    crtc_h: crtc::Handle,
) -> anyhow::Result<()> {
    let is_primary = drm.primary_crtc == Some(crtc_h);
    let (policy, entry_scene_dirty) = drm
        .surfaces
        .get(&crtc_h)
        .map(|s| (s.policy.clone(), s.scene_dirty))
        .ok_or_else(|| anyhow::anyhow!("missing DRM surface"))?;

    if is_primary {
        if drm
            .last_primary_strategy
            .is_some_and(|prev| prev != policy.effective_strategy)
            && let Some(ref mut timers) = drm.gpu_timers
        {
            timers.discard_in_flight();
        }
        drm.last_primary_strategy = Some(policy.effective_strategy);
    }

    let output = drm.surfaces[&crtc_h].output.clone();
    let out_name = output.name();
    if state.idle.dpms_off || state.remote_physical_dpms_off {
        let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
        let empty: [DrmRenderElement; 0] = [];
        let flags = drm_frame_flags(false, false);
        let frame_res = entry.drm_output.render_frame(
            &mut drm.renderer,
            &empty,
            Color32F::from([0.0, 0.0, 0.0, 1.0]),
            flags,
        );
        entry.scene_dirty = false;
        let _ = finish_drm_frame(entry, frame_res, &[], false)?;
        return Ok(());
    }
    let output_scale = Scale::from(policy.requested_scale);
    let output_geo = state.layout.output_geometry(&output).unwrap_or_else(|| {
        Rectangle::new(
            (0, 0).into(),
            (
                policy.logical_size.w.round() as i32,
                policy.logical_size.h.round() as i32,
            )
                .into(),
        )
    });

    drm.cursor_cache.sync_config(
        &state.cursor_theme,
        state.cursor_size,
        state.cursor_theme_generation,
    );
    let cursor_elements = build_cursor_elements(
        &mut drm.renderer,
        state,
        &mut drm.cursor_cache,
        output_geo,
        output_scale,
    );
    let dnd_icon_elements =
        build_dnd_icon_elements(&mut drm.renderer, state, output_geo, output_scale);
    let has_dnd_icon = !dnd_icon_elements.is_empty();
    let cursor_ids: Vec<Id> = cursor_elements.iter().map(Element::id).cloned().collect();

    ensure_effects_initialized(&mut drm.effects, &mut drm.renderer);
    let out_transform = output.current_transform();
    let physical_output_size = policy.physical_size;
    let oriented_phys = out_transform.transform_size(physical_output_size);
    let oriented_logical = oriented_logical_size(&policy, out_transform);
    let hw_cursor_ok = drm.enable_hw_cursor
        && drm.surfaces[&crtc_h].has_hw_cursor_plane
        && out_transform == Transform::Normal;
    let has_layer_blur = state.blur_enabled
        && drm.effects.is_some()
        && state.layout.has_blur_layer_surfaces(&output);
    let has_win_blur = state.blur_enabled
        && drm.effects.is_some()
        && state.layout.has_non_fullscreen_windows_on(&output);
    let blur_active = has_layer_blur;

    let render_start = Instant::now();
    let mut resolve_elapsed = Duration::ZERO;
    let mut gpu_render_us = Vec::new();
    let mut gpu_resolve_us = Vec::new();

    if let ScaleStrategy::IntegerSupersampling { render_scale } = policy.effective_strategy {
        drm.surfaces.get_mut(&crtc_h).unwrap().direct_backdrop = None;
        let oriented_target: Size<i32, BufferCoord> = out_transform
            .transform_size((policy.render_target_size.w, policy.render_target_size.h).into());
        let target_size = oriented_target;
        let target_phys: Size<i32, Physical> = (oriented_target.w, oriented_target.h).into();
        let super_scale = Scale::from(f64::from(render_scale));

        let can_reuse_offscreen = !entry_scene_dirty
            && drm.surfaces[&crtc_h].offscreen.as_ref().is_some_and(|o| {
                o.has_drawn_frame && o.size == target_size && o.render_scale == render_scale
            })
            && (!blur_active
                || (drm.last_blur_output.as_deref() == Some(&out_name)
                    && drm
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_blur_for(oriented_phys))))
            && (!has_win_blur
                || (drm.last_window_blur_output.as_deref() == Some(&out_name)
                    && drm
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_window_blur_for(target_phys))));

        let render_elapsed = if can_reuse_offscreen {
            Duration::ZERO
        } else {
            let need_new = drm.surfaces[&crtc_h]
                .offscreen
                .as_ref()
                .is_none_or(|o| o.size != target_size || o.render_scale != render_scale);
            if need_new {
                let texture = match Offscreen::<GlesTexture>::create_buffer(
                    &mut drm.renderer,
                    Fourcc::Xbgr8888,
                    target_size,
                ) {
                    Ok(tex) => tex,
                    Err(_) => match Offscreen::<GlesTexture>::create_buffer(
                        &mut drm.renderer,
                        Fourcc::Abgr8888,
                        target_size,
                    ) {
                        Ok(tex) => tex,
                        Err(err) => {
                            let reason = format!(
                                "DRM offscreen supersampling allocation failed ({}x{}): {err}; fell back to NativeFractional",
                                target_size.w, target_size.h
                            );
                            warn!("{reason}");
                            let fallback_policy = OutputRenderPolicy::direct_fractional(
                                physical_output_size,
                                policy.logical_size,
                                policy.requested_scale,
                                policy.requested_mode,
                                Some(reason),
                            );
                            if let Some(entry) = drm.surfaces.get_mut(&crtc_h) {
                                entry.policy = fallback_policy.clone();
                                entry.offscreen = None;
                                entry.wallpaper_backdrop = None;
                                entry.direct_backdrop = None;
                                entry.scene_dirty = true;
                                entry.pending_render = true;
                            }
                            let physical_mode = OutputMode {
                                size: physical_output_size,
                                refresh: output.current_mode().map_or(60_000, |m| m.refresh),
                            };
                            state.apply_output_mode_change(&output, physical_mode, fallback_policy);
                            return Ok(());
                        }
                    },
                };
                configure_offscreen_texture(&mut drm.renderer, &texture);
                let opaque = vec![Rectangle::from_size(target_size)];
                let render_buffer = TextureRenderBuffer::from_texture(
                    &drm.renderer,
                    texture,
                    1,
                    Transform::Normal,
                    Some(opaque),
                );
                drm.surfaces.get_mut(&crtc_h).unwrap().offscreen = Some(DrmOffscreenTarget {
                    render_buffer,
                    damage_tracker: OutputDamageTracker::new(
                        target_phys,
                        super_scale,
                        Transform::Normal,
                    ),
                    size: target_size,
                    render_scale,
                    output_scale: super_scale.x,
                    has_drawn_frame: false,
                });
            }

            let logical_target_size = oriented_logical;
            let scene_elements: Vec<DrmRenderElement> = if has_win_blur {
                let wp_elements =
                    state
                        .layout
                        .render_wallpaper_elements(&mut drm.renderer, &output, super_scale);
                let (wp_tex_id, wp_damaged) = {
                    let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
                    draw_drm_backdrop_target(
                        &mut entry.wallpaper_backdrop,
                        &mut drm.renderer,
                        target_size,
                        target_phys,
                        render_scale,
                        super_scale,
                        &wp_elements,
                        "DRM supersampling wallpaper backdrop",
                    )?
                };
                if (wp_damaged
                    || drm.last_window_blur_output.as_deref() != Some(&out_name)
                    || !drm
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_window_blur_for(target_phys)))
                    && let Some(ref mut effects) = drm.effects
                {
                    effects
                        .update_window_blur(&mut drm.renderer, wp_tex_id, target_size, target_phys)
                        .map_err(|err| {
                            anyhow::anyhow!("DRM supersampling window blur failed: {err:?}")
                        })?;
                    drm.last_window_blur_output = Some(out_name.clone());
                }
                let base_elems = if blur_active {
                    state.layout.render_window_layer_elements(
                        &mut drm.renderer,
                        &output,
                        super_scale,
                        drm.effects.as_ref(),
                        true,
                        state.blur_ignore_alpha,
                        target_phys,
                    )
                } else {
                    let mut above = state.layout.render_above_elements(
                        &mut drm.renderer,
                        &output,
                        super_scale,
                        drm.effects.as_ref(),
                        false,
                        state.blur_ignore_alpha,
                        target_phys,
                    );
                    above.extend(state.layout.render_window_layer_elements(
                        &mut drm.renderer,
                        &output,
                        super_scale,
                        drm.effects.as_ref(),
                        true,
                        state.blur_ignore_alpha,
                        target_phys,
                    ));
                    above
                };
                let mut combined: Vec<DrmRenderElement> =
                    base_elems.into_iter().map(DrmRenderElement::Flow).collect();
                let wp_src =
                    Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
                let wp_elem = TextureRenderElement::from_texture_render_buffer(
                    (0.0, 0.0),
                    &drm.surfaces[&crtc_h]
                        .wallpaper_backdrop
                        .as_ref()
                        .unwrap()
                        .render_buffer,
                    None,
                    Some(wp_src),
                    Some(logical_target_size),
                    Kind::Unspecified,
                );
                combined.push(DrmRenderElement::Resolved(wp_elem));
                combined
            } else {
                drm.surfaces.get_mut(&crtc_h).unwrap().wallpaper_backdrop = None;
                let flow_elems = if blur_active {
                    state.layout.render_below_elements(
                        &mut drm.renderer,
                        &output,
                        super_scale,
                        drm.effects.as_ref(),
                    )
                } else {
                    state.layout.render_elements(
                        &mut drm.renderer,
                        &output,
                        super_scale,
                        drm.effects.as_ref(),
                    )
                };
                flow_elems.into_iter().map(DrmRenderElement::Flow).collect()
            };

            if is_primary {
                let _ = drm.renderer.with_context(|_| {
                    if let Some(ref mut timers) = drm.gpu_timers {
                        timers.begin_render();
                    }
                });
            }

            let mut offscreen_tex_id = 0u32;
            let mut below_damaged = false;
            {
                let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
                let offscreen = entry.offscreen.as_mut().unwrap();
                let age = usize::from(offscreen.has_drawn_frame);
                let mut ctx = offscreen.render_buffer.render();
                let tracker = &mut offscreen.damage_tracker;
                let renderer = &mut drm.renderer;
                ctx.draw::<_, anyhow::Error>(|tex| {
                    offscreen_tex_id = tex.tex_id();
                    let mut fb = renderer.bind(tex).map_err(|err| {
                        anyhow::anyhow!("failed to bind DRM offscreen texture: {err}")
                    })?;
                    let res = tracker
                        .render_output(renderer, &mut fb, age, &scene_elements, CLEAR_COLOR)
                        .map_err(|err| {
                            anyhow::anyhow!("DRM supersampling render failed: {err:?}")
                        })?;
                    below_damaged = res.damage.is_some();
                    let expanded = expand_buffer_damage(res.damage.map(Vec::as_slice), target_size);
                    drop(fb);
                    wait_sync_point(&res.sync, renderer, below_damaged);
                    Ok(expanded)
                })?;
                offscreen.has_drawn_frame = true;
                entry.scene_dirty = false;
            }

            if blur_active
                && (below_damaged
                    || drm.last_blur_output.as_deref() != Some(&out_name)
                    || !drm
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_blur_for(oriented_phys)))
                && let Some(ref mut effects) = drm.effects
            {
                effects
                    .update_blur(
                        &mut drm.renderer,
                        offscreen_tex_id,
                        target_size,
                        oriented_phys,
                    )
                    .map_err(|err| anyhow::anyhow!("DRM Kawase blur failed: {err:?}"))?;
                drm.last_blur_output = Some(out_name.clone());
            }

            if is_primary {
                let _ = drm.renderer.with_context(|_| {
                    if let Some(ref mut timers) = drm.gpu_timers {
                        timers.end_render();
                    }
                });
            }

            render_start.elapsed()
        };

        let resolve_start = Instant::now();

        drm.renderer
            .downscale_filter(TextureFilter::Linear)
            .map_err(|err| anyhow::anyhow!("failed to set DRM downscale filter: {err}"))?;

        let logical_target_size = oriented_logical;
        let src_rect = Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
        let resolved_elem = TextureRenderElement::from_texture_render_buffer(
            (0.0, 0.0),
            &drm.surfaces[&crtc_h]
                .offscreen
                .as_ref()
                .unwrap()
                .render_buffer,
            None,
            Some(src_rect),
            Some(logical_target_size),
            Kind::Unspecified,
        );

        let mut elements: Vec<DrmRenderElement> = cursor_elements;
        elements.extend(dnd_icon_elements);
        if blur_active {
            let above_elements = state.layout.render_above_elements(
                &mut drm.renderer,
                &output,
                output_scale,
                drm.effects.as_ref(),
                true,
                state.blur_ignore_alpha,
                oriented_phys,
            );
            elements.extend(above_elements.into_iter().map(DrmRenderElement::Flow));
        }
        elements.push(DrmRenderElement::Resolved(resolved_elem));

        if is_primary && !can_reuse_offscreen {
            let _ = drm.renderer.with_context(|_| {
                if let Some(ref mut timers) = drm.gpu_timers {
                    timers.begin_resolve();
                }
            });
        }

        let submit_start = Instant::now();
        let flags = drm_frame_flags(true, hw_cursor_ok);
        let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
        let frame_res = entry.drm_output.render_frame(
            &mut drm.renderer,
            &elements,
            Color32F::from(CLEAR_COLOR),
            flags,
        );
        if is_primary {
            let _ = drm.renderer.with_context(|_| {
                if let Some(ref mut timers) = drm.gpu_timers {
                    if !can_reuse_offscreen {
                        timers.end_resolve();
                    }
                    let (r, res) = timers.drain_completed();
                    gpu_render_us = r;
                    gpu_resolve_us = res;
                }
            });
        }
        resolve_elapsed = resolve_start.elapsed();

        let is_cursor_only = can_reuse_offscreen && !has_dnd_icon;
        let queued = finish_drm_frame(entry, frame_res, &cursor_ids, is_cursor_only)?;
        if queued {
            entry.first_flip_completed = true;
            if drm.first_flip_at.is_none() {
                drm.first_flip_at = Some(Instant::now());
            }
        } else {
            state.send_frame_callbacks(&output);
        }
        let submit_elapsed = if queued {
            submit_start.elapsed()
        } else {
            Duration::ZERO
        };

        entry.frame_stats.record_for_strategy(
            policy.effective_strategy,
            policy.estimated_target_bytes,
            render_elapsed,
            resolve_elapsed,
            submit_elapsed,
            &gpu_render_us,
            &gpu_resolve_us,
        );
        if is_primary {
            state.frame_stats.record_for_strategy(
                policy.effective_strategy,
                policy.estimated_target_bytes,
                render_elapsed,
                resolve_elapsed,
                submit_elapsed,
                &gpu_render_us,
                &gpu_resolve_us,
            );
        }
        return Ok(());
    }

    // Direct NativeInteger / NativeFractional path (allows hardware direct scanout + cursor plane
    // when blur surfaces are absent/disabled, or splits through physical backdrop buffer(s) when blur is active).
    let mut elements: Vec<DrmRenderElement> = cursor_elements;
    elements.extend(dnd_icon_elements);
    if blur_active || has_win_blur {
        let target_size: Size<i32, BufferCoord> = (oriented_phys.w, oriented_phys.h).into();
        let logical_target_size = oriented_logical;

        let below_elements: Vec<DrmRenderElement> = if has_win_blur {
            let wp_elements =
                state
                    .layout
                    .render_wallpaper_elements(&mut drm.renderer, &output, output_scale);
            let (wp_tex_id, wp_damaged) = {
                let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
                draw_drm_backdrop_target(
                    &mut entry.wallpaper_backdrop,
                    &mut drm.renderer,
                    target_size,
                    oriented_phys,
                    1,
                    output_scale,
                    &wp_elements,
                    "DRM direct wallpaper backdrop",
                )?
            };
            if (wp_damaged
                || drm.last_window_blur_output.as_deref() != Some(&out_name)
                || !drm
                    .effects
                    .as_ref()
                    .is_some_and(|e| e.has_valid_window_blur_for(oriented_phys)))
                && let Some(ref mut effects) = drm.effects
            {
                effects
                    .update_window_blur(&mut drm.renderer, wp_tex_id, target_size, oriented_phys)
                    .map_err(|err| anyhow::anyhow!("DRM direct window blur failed: {err:?}"))?;
                drm.last_window_blur_output = Some(out_name.clone());
            }
            let mut combined: Vec<DrmRenderElement> = state
                .layout
                .render_window_layer_elements(
                    &mut drm.renderer,
                    &output,
                    output_scale,
                    drm.effects.as_ref(),
                    true,
                    state.blur_ignore_alpha,
                    oriented_phys,
                )
                .into_iter()
                .map(DrmRenderElement::Flow)
                .collect();
            let wp_src = Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
            let wp_elem = TextureRenderElement::from_texture_render_buffer(
                (0.0, 0.0),
                &drm.surfaces[&crtc_h]
                    .wallpaper_backdrop
                    .as_ref()
                    .unwrap()
                    .render_buffer,
                None,
                Some(wp_src),
                Some(logical_target_size),
                Kind::Unspecified,
            );
            combined.push(DrmRenderElement::Resolved(wp_elem));
            combined
        } else {
            drm.surfaces.get_mut(&crtc_h).unwrap().wallpaper_backdrop = None;
            state
                .layout
                .render_below_elements(
                    &mut drm.renderer,
                    &output,
                    output_scale,
                    drm.effects.as_ref(),
                )
                .into_iter()
                .map(DrmRenderElement::Flow)
                .collect()
        };

        let (backdrop_tex_id, below_damaged) = {
            let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
            draw_drm_backdrop_target(
                &mut entry.direct_backdrop,
                &mut drm.renderer,
                target_size,
                oriented_phys,
                1,
                output_scale,
                &below_elements,
                "DRM direct backdrop",
            )?
        };
        if blur_active
            && (below_damaged
                || drm.last_blur_output.as_deref() != Some(&out_name)
                || !drm
                    .effects
                    .as_ref()
                    .is_some_and(|e| e.has_valid_blur_for(oriented_phys)))
            && let Some(ref mut effects) = drm.effects
        {
            effects
                .update_blur(
                    &mut drm.renderer,
                    backdrop_tex_id,
                    target_size,
                    oriented_phys,
                )
                .map_err(|err| anyhow::anyhow!("DRM direct Kawase blur failed: {err:?}"))?;
            drm.last_blur_output = Some(out_name.clone());
        }
        let above_elements = state.layout.render_above_elements(
            &mut drm.renderer,
            &output,
            output_scale,
            drm.effects.as_ref(),
            blur_active,
            state.blur_ignore_alpha,
            oriented_phys,
        );
        elements.extend(above_elements.into_iter().map(DrmRenderElement::Flow));

        let src_rect = Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
        let resolved_elem = TextureRenderElement::from_texture_render_buffer(
            (0.0, 0.0),
            &drm.surfaces[&crtc_h]
                .direct_backdrop
                .as_ref()
                .unwrap()
                .render_buffer,
            None,
            Some(src_rect),
            Some(logical_target_size),
            Kind::Unspecified,
        );
        elements.push(DrmRenderElement::Resolved(resolved_elem));
    } else {
        let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
        entry.wallpaper_backdrop = None;
        entry.direct_backdrop = None;
        let flow_elements = state.layout.render_elements(
            &mut drm.renderer,
            &output,
            output_scale,
            drm.effects.as_ref(),
        );
        elements.extend(flow_elements.into_iter().map(DrmRenderElement::Flow));
    }

    if is_primary {
        let _ = drm.renderer.with_context(|_| {
            if let Some(ref mut timers) = drm.gpu_timers {
                timers.begin_render();
            }
        });
    }

    let flags = drm_frame_flags(false, hw_cursor_ok);
    let entry = drm.surfaces.get_mut(&crtc_h).unwrap();
    let frame_res = entry.drm_output.render_frame(
        &mut drm.renderer,
        &elements,
        Color32F::from(CLEAR_COLOR),
        flags,
    );
    if is_primary {
        let _ = drm.renderer.with_context(|_| {
            if let Some(ref mut timers) = drm.gpu_timers {
                timers.end_render();
                let (r, res) = timers.drain_completed();
                gpu_render_us = r;
                gpu_resolve_us = res;
            }
        });
    }
    let render_elapsed = render_start.elapsed();

    let submit_start = Instant::now();
    let queued = finish_drm_frame(entry, frame_res, &cursor_ids, false)?;
    entry.scene_dirty = false;
    if queued {
        entry.first_flip_completed = true;
        if drm.first_flip_at.is_none() {
            drm.first_flip_at = Some(Instant::now());
        }
    } else {
        state.send_frame_callbacks(&output);
    }
    let submit_elapsed = if queued {
        submit_start.elapsed()
    } else {
        Duration::ZERO
    };

    entry.frame_stats.record_for_strategy(
        policy.effective_strategy,
        policy.estimated_target_bytes,
        render_elapsed,
        resolve_elapsed,
        submit_elapsed,
        &gpu_render_us,
        &gpu_resolve_us,
    );
    if is_primary {
        state.frame_stats.record_for_strategy(
            policy.effective_strategy,
            policy.estimated_target_bytes,
            render_elapsed,
            resolve_elapsed,
            submit_elapsed,
            &gpu_render_us,
            &gpu_resolve_us,
        );
    }

    Ok(())
}

type DrmRenderFrameOutcome<'a> = Result<
    smithay::backend::drm::compositor::RenderFrameResult<
        'a,
        smithay::backend::allocator::gbm::GbmBuffer,
        smithay::backend::drm::gbm::GbmFramebuffer,
        DrmRenderElement,
    >,
    smithay::backend::drm::compositor::RenderFrameError<
        <GbmAllocator<DrmDeviceFd> as smithay::backend::allocator::Allocator>::Error,
        smithay::backend::allocator::gbm::GbmConvertError,
        smithay::backend::drm::exporter::gbm::Error,
        smithay::backend::renderer::gles::GlesError,
    >,
>;

fn expand_buffer_damage(
    damage: Option<&[Rectangle<i32, Physical>]>,
    target_size: Size<i32, BufferCoord>,
) -> Vec<Rectangle<i32, BufferCoord>> {
    const PAD: i32 = 2;
    let Some(rects) = damage else {
        return Vec::new();
    };
    rects
        .iter()
        .filter_map(|r| {
            let x0 = (r.loc.x - PAD).max(0);
            let y0 = (r.loc.y - PAD).max(0);
            let x1 = (r.loc.x + r.size.w + PAD).min(target_size.w);
            let y1 = (r.loc.y + r.size.h + PAD).min(target_size.h);
            (x1 > x0 && y1 > y0).then(|| Rectangle::new((x0, y0).into(), (x1 - x0, y1 - y0).into()))
        })
        .collect()
}

fn mark_drm_frame_error(entry: &mut DrmSurfaceEntry) {
    entry.drm_output.reset_buffers();
    entry.waiting_for_vblank = false;
    entry.vblank_wait_started_at = None;
    entry.last_flip_error_at = Some(Instant::now());
    entry.scene_dirty = true;
    entry.pending_render = true;
}

fn finish_drm_frame(
    entry: &mut DrmSurfaceEntry,
    frame_res: DrmRenderFrameOutcome<'_>,
    cursor_ids: &[Id],
    is_cursor_only: bool,
) -> anyhow::Result<bool> {
    let result = match frame_res {
        Ok(res) => res,
        Err(err) => {
            mark_drm_frame_error(entry);
            return Err(anyhow::anyhow!("DRM render_frame failed: {err:?}"));
        }
    };
    if result.is_empty {
        entry.pending_render = false;
        entry.last_flip_error_at = None;
        return Ok(false);
    }

    if !cursor_ids.is_empty() {
        let used_hw_cursor = cursor_ids.iter().all(|id| {
            result
                .states
                .element_render_state(id.clone())
                .is_some_and(|s| s.presentation_state == RenderElementPresentationState::ZeroCopy)
        });
        if used_hw_cursor {
            entry.telemetry.hw_cursor_frames += 1;
        } else {
            entry.telemetry.sw_cursor_frames += 1;
        }
    }
    if is_cursor_only {
        entry.telemetry.cursor_only_frames += 1;
    }
    match result.primary_element {
        PrimaryPlaneElement::Element(_) => entry.telemetry.direct_scanout_frames += 1,
        PrimaryPlaneElement::Swapchain(swap_elem) => {
            entry.telemetry.composited_frames += 1;
            let _ = wait_sync_point_only(&swap_elem.sync);
        }
    }

    match entry.drm_output.queue_frame(()) {
        Ok(()) => {
            entry.waiting_for_vblank = true;
            entry.vblank_wait_started_at = Some(Instant::now());
            entry.last_flip_error_at = None;
            entry.pending_render = false;
            Ok(true)
        }
        Err(smithay::backend::drm::compositor::FrameError::EmptyFrame) => {
            entry.pending_render = false;
            entry.last_flip_error_at = None;
            Ok(false)
        }
        Err(err) => {
            mark_drm_frame_error(entry);
            Err(anyhow::anyhow!("DRM queue_frame failed: {err:?}"))
        }
    }
}

fn build_dnd_icon_elements(
    renderer: &mut GlesRenderer,
    state: &VeyraState,
    output_geo: Rectangle<i32, Logical>,
    scale: Scale<f64>,
) -> Vec<DrmRenderElement> {
    let Some(ref dnd_surface) = state.dnd_icon else {
        return Vec::new();
    };
    if !dnd_surface.alive() {
        return Vec::new();
    }
    let Some(pointer) = state.seat.get_pointer() else {
        return Vec::new();
    };
    let pos = pointer.current_location();
    if !output_geo.to_f64().contains(pos) {
        return Vec::new();
    }
    let draw_loc = Point::from((
        pos.x - f64::from(output_geo.loc.x) + 12.0,
        pos.y - f64::from(output_geo.loc.y) + 12.0,
    ))
    .to_physical_precise_round(scale);
    render_elements_from_surface_tree::<_, DrmRenderElement>(
        renderer,
        dnd_surface,
        draw_loc,
        scale,
        1.0,
        Kind::Unspecified,
    )
}

fn build_cursor_elements(
    renderer: &mut GlesRenderer,
    state: &VeyraState,
    cursor_cache: &mut CursorThemeCache,
    output_geo: Rectangle<i32, Logical>,
    scale: Scale<f64>,
) -> Vec<DrmRenderElement> {
    let Some(pointer) = state.seat.get_pointer() else {
        return Vec::new();
    };
    let pos = pointer.current_location();
    if !output_geo.to_f64().contains(pos) {
        return Vec::new();
    }

    let local_pos: Point<f64, Logical> = Point::from((
        pos.x - f64::from(output_geo.loc.x),
        pos.y - f64::from(output_geo.loc.y),
    ));

    if let Some(icon) = state.compositor_cursor_override {
        let resolved = cursor_cache.resolve(icon, scale.x);
        let draw_loc = Point::from((
            local_pos.x - resolved.hotspot.x,
            local_pos.y - resolved.hotspot.y,
        ))
        .to_physical_precise_round(scale);
        let src_rect = Rectangle::from_size(resolved.buffer_size.to_f64());
        let Ok(elem) = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            draw_loc,
            &resolved.buffer,
            None,
            Some(src_rect),
            Some(resolved.logical_size),
            Kind::Cursor,
        ) else {
            return Vec::new();
        };
        return vec![DrmRenderElement::CursorMem(elem)];
    }

    match &state.cursor_status {
        CursorImageStatus::Hidden => Vec::new(),
        CursorImageStatus::Surface(surface) => {
            let hotspot = with_states(surface, |states| {
                states
                    .data_map
                    .get::<CursorImageSurfaceData>()
                    .map(|m| m.lock().unwrap().hotspot)
                    .unwrap_or_default()
            });
            let draw_loc = Point::from((
                local_pos.x - f64::from(hotspot.x),
                local_pos.y - f64::from(hotspot.y),
            ))
            .to_physical_precise_round(scale);

            render_elements_from_surface_tree::<_, DrmRenderElement>(
                renderer,
                surface,
                draw_loc,
                scale,
                1.0,
                Kind::Cursor,
            )
        }
        CursorImageStatus::Named(icon) => {
            let resolved = cursor_cache.resolve(*icon, scale.x);
            let draw_loc = Point::from((
                local_pos.x - resolved.hotspot.x,
                local_pos.y - resolved.hotspot.y,
            ))
            .to_physical_precise_round(scale);
            let src_rect = Rectangle::from_size(resolved.buffer_size.to_f64());
            let Ok(elem) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                draw_loc,
                &resolved.buffer,
                None,
                Some(src_rect),
                Some(resolved.logical_size),
                Kind::Cursor,
            ) else {
                return Vec::new();
            };
            vec![DrmRenderElement::CursorMem(elem)]
        }
    }
}

fn configure_offscreen_texture(renderer: &mut GlesRenderer, texture: &GlesTexture) {
    let tex_id = texture.tex_id();
    let _ = renderer.with_context(|gl| unsafe {
        gl.BindTexture(ffi::TEXTURE_2D, tex_id);
        gl.TexParameteri(
            ffi::TEXTURE_2D,
            ffi::TEXTURE_WRAP_S,
            ffi::CLAMP_TO_EDGE as i32,
        );
        gl.TexParameteri(
            ffi::TEXTURE_2D,
            ffi::TEXTURE_WRAP_T,
            ffi::CLAMP_TO_EDGE as i32,
        );
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MIN_FILTER, ffi::LINEAR as i32);
        gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MAG_FILTER, ffi::LINEAR as i32);
        gl.BindTexture(ffi::TEXTURE_2D, 0);
    });
}

fn process_pending_dmabuf_imports(renderer: &mut GlesRenderer, data: &mut LoopData) {
    if data.state.pending_dmabuf_imports.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut data.state.pending_dmabuf_imports);
    for (dmabuf, notifier) in pending {
        match renderer.import_dmabuf(&dmabuf, None) {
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

fn log_session_summary(drm: &DrmBackendState, state: &VeyraState) {
    info!(
        card = %drm.card_path.display(),
        frames = state.frame_stats.frame_count,
        strategy = ?state.render_policy.effective_strategy,
        gpu_timers_supported = drm.gpu_timers.as_ref().is_some_and(GpuTimerPool::is_supported),
        avg_render_us = state.frame_stats.avg_render_us(),
        max_render_us = state.frame_stats.max_render_us,
        avg_resolve_us = state.frame_stats.avg_resolve_us(),
        max_resolve_us = state.frame_stats.max_resolve_us,
        avg_submit_us = state.frame_stats.avg_submit_us(),
        max_submit_us = state.frame_stats.max_submit_us,
        "Veyra standalone DRM compositor stopped cleanly"
    );

    for (strategy, offscreen_bytes, bucket) in state.frame_stats.strategy_summaries() {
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
            "Prism per-strategy DRM session timing summary"
        );
    }

    let mut entries: Vec<&DrmSurfaceEntry> = drm.surfaces.values().collect();
    entries.sort_by(|a, b| a.connector_name.cmp(&b.connector_name));
    for entry in entries {
        info!(
            connector = %entry.connector_name,
            strategy = ?entry.policy.effective_strategy,
            has_hw_cursor_plane = entry.has_hw_cursor_plane,
            hw_cursor_frames = entry.telemetry.hw_cursor_frames,
            sw_cursor_frames = entry.telemetry.sw_cursor_frames,
            cursor_only_frames = entry.telemetry.cursor_only_frames,
            direct_scanout_frames = entry.telemetry.direct_scanout_frames,
            composited_frames = entry.telemetry.composited_frames,
            vblank_samples = entry.telemetry.vblank_intervals_us.len(),
            vblank_p50_us = entry.telemetry.vblank_p50_us(),
            vblank_p95_us = entry.telemetry.vblank_p95_us(),
            vblank_p99_us = entry.telemetry.vblank_p99_us(),
            "Standalone DRM per-output telemetry summary"
        );
        for (strategy, offscreen_bytes, bucket) in entry.frame_stats.strategy_summaries() {
            info!(
                connector = %entry.connector_name,
                ?strategy,
                frames = bucket.frame_count,
                offscreen_mb = offscreen_bytes / (1024 * 1024),
                cpu_render_p50_us = bucket.p50_render_us(),
                cpu_render_p95_us = bucket.p95_render_us(),
                cpu_render_p99_us = bucket.p99_render_us(),
                cpu_resolve_p50_us = bucket.p50_resolve_us(),
                cpu_resolve_p95_us = bucket.p95_resolve_us(),
                cpu_resolve_p99_us = bucket.p99_resolve_us(),
                "Standalone DRM per-output Prism timing summary"
            );
        }
    }
}
