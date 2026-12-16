//! Real-GPU Prism benchmark harness for `veyra-compositor` (Phase 7 M7.2).
//!
//! Runs controlled offscreen GLES workloads (preferring `/dev/dri/renderD129`
//! when available) measuring:
//! - Render-target dimensions, area ratio `(R/S)^2`, and allocated intermediate bytes
//! - CPU `render` / `resolve` durations (p50 / p95 / avg microseconds)
//! - Hardware `GL_TIME_ELAPSED_EXT` GPU `render` / `resolve` durations (p50 / p95 / p99 / avg µs)
//!
//! Note: Headless surfaceless EGL benchmarks do not include KMS scanout /
//! presentation latency or board power telemetry, and do not extrapolate
//! theoretical memory bandwidth into claimed GPU utilization (`PLAN.md` §6).

use std::{
    ffi::{CStr, c_char},
    path::Path,
    time::{Duration, Instant},
};

use smithay::{
    backend::{
        allocator::Fourcc,
        egl::{
            EGLContext, EGLDevice, EGLDisplay,
            context::{GlAttributes, PixelFormatRequirements},
            native::EGLSurfacelessDisplay,
        },
        renderer::{
            Bind, Color32F, Frame, Offscreen, Renderer, Texture, TextureFilter,
            damage::OutputDamageTracker,
            element::{
                Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            },
            gles::{GlesRenderer, GlesTexture, ffi},
        },
    },
    utils::{Buffer as BufferCoord, Physical, Point, Rectangle, Scale, Size, Transform},
};
use veyra_compositor::prism::{
    FrameTimingStats, GpuTimerPool, OutputRenderPolicy, PrismBudget, PrismMode, ScaleStrategy,
    TimingBucket,
};

struct BenchArgs {
    frames: usize,
    warmup: usize,
    json: bool,
    render_node: Option<String>,
}

impl Default for BenchArgs {
    fn default() -> Self {
        Self {
            frames: 60,
            warmup: 10,
            json: false,
            render_node: None,
        }
    }
}

fn parse_args() -> Result<BenchArgs, String> {
    let mut args = BenchArgs::default();
    let mut iter = std::env::args().skip(1);
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--frames" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--frames requires an integer".to_string())?;
                args.frames = val
                    .parse::<usize>()
                    .map_err(|e| format!("invalid --frames '{val}': {e}"))?
                    .max(1);
            }
            "--warmup" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--warmup requires an integer".to_string())?;
                args.warmup = val
                    .parse::<usize>()
                    .map_err(|e| format!("invalid --warmup '{val}': {e}"))?;
            }
            "--json" => args.json = true,
            "--render-node" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--render-node requires a device path".to_string())?;
                args.render_node = Some(val);
            }
            "-h" | "--help" => {
                println!(
                    "Usage: prism_benchmark [--frames N] [--warmup N] [--render-node PATH] [--json]\n\
                     Defaults: --frames 60 --warmup 10"
                );
                std::process::exit(0);
            }
            other => return Err(format!("Unknown argument: {other}")),
        }
    }
    Ok(args)
}

fn create_headless_gles_renderer(
    requested_render_node: Option<&str>,
) -> Option<(GlesRenderer, String)> {
    if let Ok(devices) = EGLDevice::enumerate() {
        let mut device_list: Vec<EGLDevice> = devices.collect();
        if let Some(target) = requested_render_node {
            device_list.retain(|dev| {
                let render = dev
                    .render_device_path()
                    .ok()
                    .and_then(|p| p.to_str().map(str::to_string));
                let drm = dev
                    .drm_device_path()
                    .ok()
                    .and_then(|p| p.to_str().map(str::to_string));
                render.as_deref() == Some(target) || drm.as_deref() == Some(target)
            });
        }
        device_list.sort_by_key(|dev| {
            let path = dev
                .render_device_path()
                .ok()
                .or_else(|| dev.drm_device_path().ok());
            match path.as_deref().and_then(Path::to_str) {
                Some("/dev/dri/renderD129") => 0,
                Some(_) => 1,
                None => 2,
            }
        });

        for dev in device_list {
            let label = dev
                .render_device_path()
                .ok()
                .or_else(|| dev.drm_device_path().ok())
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "egl-device".to_string());
            let Ok(display) = (unsafe { EGLDisplay::new(dev) }) else {
                continue;
            };
            let gl_attr = GlAttributes {
                version: (3, 0),
                profile: None,
                debug: false,
                vsync: false,
            };
            let Ok(context) =
                EGLContext::new_with_config(&display, gl_attr, PixelFormatRequirements::_8_bit())
                    .or_else(|_| EGLContext::new(&display))
            else {
                continue;
            };
            let Ok(renderer) = (unsafe { GlesRenderer::new(context) }) else {
                continue;
            };
            return Some((renderer, label));
        }
    }

    if requested_render_node.is_some() {
        return None;
    }

    let display = unsafe { EGLDisplay::new(EGLSurfacelessDisplay) }.ok()?;
    let context = EGLContext::new(&display).ok()?;
    let renderer = unsafe { GlesRenderer::new(context) }.ok()?;
    Some((renderer, "surfaceless".to_string()))
}

unsafe fn query_gl_string(gl: &ffi::Gles2, name: u32) -> String {
    let ptr = unsafe { gl.GetString(name) };
    if ptr.is_null() {
        "unknown".to_string()
    } else {
        unsafe { CStr::from_ptr(ptr as *const c_char) }
            .to_string_lossy()
            .into_owned()
    }
}

fn configure_linear_clamp(renderer: &mut GlesRenderer, texture: &GlesTexture) {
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

fn make_solid_buffer(rgba: [u8; 4], size: Size<i32, BufferCoord>) -> MemoryRenderBuffer {
    let mut bytes = Vec::with_capacity((size.w * size.h * 4) as usize);
    for _ in 0..(size.w * size.h) {
        bytes.extend_from_slice(&rgba);
    }
    MemoryRenderBuffer::from_slice(&bytes, Fourcc::Abgr8888, size, 1, Transform::Normal, None)
}

struct SceneBuffers {
    windows: Vec<(MemoryRenderBuffer, Point<f64, Physical>)>,
    patch: MemoryRenderBuffer,
    logical_w: i32,
    logical_h: i32,
    scale: f64,
}

impl SceneBuffers {
    fn new(logical_w: i32, logical_h: i32, scale: f64) -> Self {
        let px = |v: i32| ((f64::from(v) * scale).round() as i32).max(16);
        let windows = vec![
            (
                make_solid_buffer([28, 34, 48, 255], (px(800), px(1280)).into()),
                Point::from((f64::from(px(40)), f64::from(px(80)))),
            ),
            (
                make_solid_buffer([44, 96, 175, 255], (px(820), px(1280)).into()),
                Point::from((f64::from(px(870)), f64::from(px(80)))),
            ),
            (
                make_solid_buffer([64, 152, 128, 255], (px(780), px(900)).into()),
                Point::from((f64::from(px(1720)), f64::from(px(80)))),
            ),
            (
                make_solid_buffer([180, 72, 110, 210], (px(620), px(360)).into()),
                Point::from((f64::from(px(1740)), f64::from(px(1010)))),
            ),
        ];
        let patch = make_solid_buffer([235, 190, 55, 255], (px(320), px(180)).into());
        Self {
            windows,
            patch,
            logical_w,
            logical_h,
            scale,
        }
    }

    fn elements(
        &self,
        renderer: &mut GlesRenderer,
        frame_idx: usize,
    ) -> Vec<MemoryRenderBufferRenderElement<GlesRenderer>> {
        let mut out = Vec::with_capacity(self.windows.len() + 1);
        let max_x = (self.logical_w - 320).max(1);
        let max_y = (self.logical_h - 180).max(1);
        let lx = ((frame_idx * 47) % (max_x as usize)) as f64;
        let ly = ((frame_idx * 31) % (max_y as usize)) as f64;
        let patch_loc = Point::from(((lx * self.scale).round(), (ly * self.scale).round()));

        if let Ok(patch_el) = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            patch_loc,
            &self.patch,
            Some(1.0),
            None,
            None,
            Kind::Unspecified,
        ) {
            out.push(patch_el);
        }
        for (buf, loc) in &self.windows {
            if let Ok(el) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                *loc,
                buf,
                Some(1.0),
                None,
                None,
                Kind::Unspecified,
            ) {
                out.push(el);
            }
        }
        out
    }
}

struct ScenarioResult {
    name: &'static str,
    physical_w: i32,
    physical_h: i32,
    render_w: i32,
    render_h: i32,
    area_ratio: f64,
    allocated_offscreen_bytes: u64,
    partial_damage: bool,
    frames: usize,
    bucket: TimingBucket,
    gl_errors: u32,
}

fn drain_timers_with_finish(
    renderer: &mut GlesRenderer,
    timers: &mut GpuTimerPool,
) -> (Vec<u64>, Vec<u64>, u32) {
    renderer
        .with_context(|gl| unsafe {
            gl.Finish();
            let (r, res) = timers.drain_completed();
            let err = gl.GetError();
            (r, res, err)
        })
        .unwrap_or_default()
}

fn resolve_pass(
    renderer: &mut GlesRenderer,
    offscreen: &GlesTexture,
    dst_tex: &mut GlesTexture,
    clear_color: [f32; 4],
) {
    let off_size = offscreen.size();
    let dst_size = dst_tex.size();
    let dst_phys: Size<i32, Physical> = (dst_size.w, dst_size.h).into();
    let dst_rect = Rectangle::from_size(dst_phys);

    let mut dst_fb = renderer.bind(dst_tex).expect("bind resolve dst");
    renderer
        .downscale_filter(TextureFilter::Linear)
        .expect("downscale_filter");
    let mut frame = renderer
        .render(&mut dst_fb, dst_phys, Transform::Flipped180)
        .expect("begin resolve frame");
    frame
        .clear(Color32F::from(clear_color), &[dst_rect])
        .expect("clear resolve dst");
    let src_rect = Rectangle::from_size((off_size.w as f64, off_size.h as f64).into());
    Frame::render_texture_from_to(
        &mut frame,
        offscreen,
        src_rect,
        dst_rect,
        &[dst_rect],
        &[],
        Transform::Normal,
        1.0,
    )
    .expect("resolve blit");
    let _ = frame.finish().expect("finish resolve frame");
}

#[allow(clippy::too_many_arguments)]
fn run_direct_scenario(
    renderer: &mut GlesRenderer,
    timers: &mut GpuTimerPool,
    name: &'static str,
    physical_w: i32,
    physical_h: i32,
    scale: f64,
    warmup: usize,
    frames: usize,
) -> ScenarioResult {
    let clear_color = [0.08_f32, 0.10, 0.14, 1.0];
    let buf_size: Size<i32, BufferCoord> = (physical_w, physical_h).into();
    let phys_size: Size<i32, Physical> = (physical_w, physical_h).into();
    let mut target = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, buf_size)
        .expect("create direct target");
    let mut tracker = OutputDamageTracker::new(phys_size, Scale::from(scale), Transform::Normal);
    let scene = SceneBuffers::new(
        (f64::from(physical_w) / scale).round() as i32,
        (f64::from(physical_h) / scale).round() as i32,
        scale,
    );

    let mut stats = FrameTimingStats::default();
    let mut gl_errors = 0u32;

    for i in 0..(warmup + frames) {
        let elements = scene.elements(renderer, i);
        let t0 = Instant::now();
        let _ = renderer.with_context(|_| timers.begin_render());
        {
            let mut fb = renderer.bind(&mut target).expect("bind direct target");
            tracker
                .render_output(renderer, &mut fb, 0, &elements, clear_color)
                .expect("direct render_output");
        }
        let _ = renderer.with_context(|_| timers.end_render());
        let render_elapsed = t0.elapsed();
        let (gpu_render, gpu_resolve, err) = drain_timers_with_finish(renderer, timers);
        if err != ffi::NO_ERROR {
            gl_errors += 1;
        }
        if i >= warmup {
            stats.record_for_strategy(
                ScaleStrategy::NativeInteger,
                0,
                render_elapsed,
                Duration::ZERO,
                Duration::ZERO,
                &gpu_render,
                &gpu_resolve,
            );
        }
    }
    let bucket = stats
        .strategy_summaries()
        .first()
        .map(|(_, _, b)| b.clone())
        .unwrap_or_default();

    ScenarioResult {
        name,
        physical_w,
        physical_h,
        render_w: physical_w,
        render_h: physical_h,
        area_ratio: 1.0,
        allocated_offscreen_bytes: 0,
        partial_damage: false,
        frames,
        bucket,
        gl_errors,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_supersample_scenario(
    renderer: &mut GlesRenderer,
    timers: &mut GpuTimerPool,
    name: &'static str,
    physical_w: i32,
    physical_h: i32,
    scale: f64,
    render_scale: i32,
    partial_damage: bool,
    warmup: usize,
    frames: usize,
) -> ScenarioResult {
    let clear_color = [0.08_f32, 0.10, 0.14, 1.0];
    let logical_w = (f64::from(physical_w) / scale).round() as i32;
    let logical_h = (f64::from(physical_h) / scale).round() as i32;
    let render_w = logical_w * render_scale;
    let render_h = logical_h * render_scale;
    let off_buf: Size<i32, BufferCoord> = (render_w, render_h).into();
    let off_phys: Size<i32, Physical> = (render_w, render_h).into();
    let dst_buf: Size<i32, BufferCoord> = (physical_w, physical_h).into();

    let mut off_tex = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Xbgr8888, off_buf)
        .expect("create supersample offscreen");
    configure_linear_clamp(renderer, &off_tex);
    let mut dst_tex = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, dst_buf)
        .expect("create supersample dst");
    let mut tracker = OutputDamageTracker::new(
        off_phys,
        Scale::from(f64::from(render_scale)),
        Transform::Normal,
    );
    let scene = SceneBuffers::new(logical_w, logical_h, f64::from(render_scale));
    let offscreen_bytes = (render_w as u64) * (render_h as u64) * 4;

    let mut stats = FrameTimingStats::default();
    let mut gl_errors = 0u32;

    for i in 0..(warmup + frames) {
        let age = usize::from(partial_damage && i > 0);
        let elements = scene.elements(renderer, i);
        let t_render = Instant::now();
        let _ = renderer.with_context(|_| timers.begin_render());
        {
            let mut fb = renderer.bind(&mut off_tex).expect("bind offscreen");
            tracker
                .render_output(renderer, &mut fb, age, &elements, clear_color)
                .expect("supersample render_output");
        }
        let _ = renderer.with_context(|_| timers.end_render());
        let render_elapsed = t_render.elapsed();

        let t_resolve = Instant::now();
        let _ = renderer.with_context(|_| timers.begin_resolve());
        resolve_pass(renderer, &off_tex, &mut dst_tex, clear_color);
        let _ = renderer.with_context(|_| timers.end_resolve());
        let resolve_elapsed = t_resolve.elapsed();

        let (gpu_render, gpu_resolve, err) = drain_timers_with_finish(renderer, timers);
        if err != ffi::NO_ERROR {
            gl_errors += 1;
        }
        if i >= warmup {
            stats.record_for_strategy(
                ScaleStrategy::IntegerSupersampling { render_scale },
                offscreen_bytes,
                render_elapsed,
                resolve_elapsed,
                Duration::ZERO,
                &gpu_render,
                &gpu_resolve,
            );
        }
    }
    let bucket = stats
        .strategy_summaries()
        .first()
        .map(|(_, _, b)| b.clone())
        .unwrap_or_default();

    let ratio = f64::from(render_scale) / scale;
    ScenarioResult {
        name,
        physical_w,
        physical_h,
        render_w,
        render_h,
        area_ratio: ratio * ratio,
        allocated_offscreen_bytes: offscreen_bytes,
        partial_damage,
        frames,
        bucket,
        gl_errors,
    }
}

fn run_mixed_dpi_concurrent_scenario(
    renderer: &mut GlesRenderer,
    timers: &mut GpuTimerPool,
    warmup: usize,
    frames: usize,
) -> ScenarioResult {
    let clear_color = [0.08_f32, 0.10, 0.14, 1.0];

    // Output A: 5K 5120x2880 @ 2.0x NativeInteger (direct, 0 supersample bytes)
    let a_buf: Size<i32, BufferCoord> = (5120, 2880).into();
    let a_phys: Size<i32, Physical> = (5120, 2880).into();
    let mut a_tex = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, a_buf)
        .expect("create mixed-DPI 5K target");
    let mut a_tracker = OutputDamageTracker::new(a_phys, Scale::from(2.0), Transform::Normal);
    let a_scene = SceneBuffers::new(2560, 1440, 2.0);

    // Output B: 4K 3840x2160 @ 1.5x R=3 Supersample (offscreen 7680x4320 -> 3840x2160)
    let b_off_buf: Size<i32, BufferCoord> = (7680, 4320).into();
    let b_off_phys: Size<i32, Physical> = (7680, 4320).into();
    let b_dst_buf: Size<i32, BufferCoord> = (3840, 2160).into();
    let mut b_off = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Xbgr8888, b_off_buf)
        .expect("create mixed-DPI 8K offscreen");
    configure_linear_clamp(renderer, &b_off);
    let mut b_dst = Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, b_dst_buf)
        .expect("create mixed-DPI 4K dst");
    let mut b_tracker = OutputDamageTracker::new(b_off_phys, Scale::from(3.0), Transform::Normal);
    let b_scene = SceneBuffers::new(2560, 1440, 3.0);

    let mut stats = FrameTimingStats::default();
    let mut gl_errors = 0u32;

    for i in 0..(warmup + frames) {
        let a_elems = a_scene.elements(renderer, i);
        let b_elems = b_scene.elements(renderer, i);
        let t_render = Instant::now();
        let _ = renderer.with_context(|_| timers.begin_render());
        {
            let mut fb_a = renderer.bind(&mut a_tex).expect("bind 5K target");
            a_tracker
                .render_output(renderer, &mut fb_a, 0, &a_elems, clear_color)
                .expect("5K render_output");
        }
        {
            let mut fb_b = renderer.bind(&mut b_off).expect("bind 8K offscreen");
            b_tracker
                .render_output(renderer, &mut fb_b, 0, &b_elems, clear_color)
                .expect("4K R=3 render_output");
        }
        let _ = renderer.with_context(|_| timers.end_render());
        let render_elapsed = t_render.elapsed();

        let t_resolve = Instant::now();
        let _ = renderer.with_context(|_| timers.begin_resolve());
        resolve_pass(renderer, &b_off, &mut b_dst, clear_color);
        let _ = renderer.with_context(|_| timers.end_resolve());
        let resolve_elapsed = t_resolve.elapsed();

        let (gpu_render, gpu_resolve, err) = drain_timers_with_finish(renderer, timers);
        if err != ffi::NO_ERROR {
            gl_errors += 1;
        }
        if i >= warmup {
            stats.record_for_strategy(
                ScaleStrategy::IntegerSupersampling { render_scale: 3 },
                7680 * 4320 * 4,
                render_elapsed,
                resolve_elapsed,
                Duration::ZERO,
                &gpu_render,
                &gpu_resolve,
            );
        }
    }
    let bucket = stats
        .strategy_summaries()
        .first()
        .map(|(_, _, b)| b.clone())
        .unwrap_or_default();

    ScenarioResult {
        name: "mixed_dpi_5k_native_plus_4k_r3_concurrent",
        physical_w: 5120,
        physical_h: 2880,
        render_w: 7680,
        render_h: 4320,
        area_ratio: 4.0,
        allocated_offscreen_bytes: 7680 * 4320 * 4,
        partial_damage: false,
        frames,
        bucket,
        gl_errors,
    }
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2);
        }
    };

    let Some((mut renderer, device_label)) =
        create_headless_gles_renderer(args.render_node.as_deref())
    else {
        if let Some(ref node) = args.render_node {
            eprintln!("Requested EGL/GLES device '{node}' unavailable.");
        } else {
            eprintln!("No headless EGL/GLES device available; cannot run Prism GPU benchmark.");
        }
        std::process::exit(1);
    };

    let (vendor, gl_renderer, gl_version, mut timers) = renderer
        .with_context(|gl| unsafe {
            while gl.GetError() != ffi::NO_ERROR {}
            let vendor = query_gl_string(gl, ffi::VENDOR);
            let gl_renderer = query_gl_string(gl, ffi::RENDERER);
            let gl_version = query_gl_string(gl, ffi::VERSION);
            let timers = GpuTimerPool::init_current(gl);
            (vendor, gl_renderer, gl_version, timers)
        })
        .expect("query GL info");

    if !timers.is_supported() {
        eprintln!(
            "GL_EXT_disjoint_timer_query unavailable on {device_label}; GPU timer samples will be 0."
        );
    }

    // Confirm policy resolution matches ADR-006 / ADR-011 before benchmarking.
    let budget = PrismBudget::default();
    let p5k = OutputRenderPolicy::resolve((5120, 2880).into(), 2.0, PrismMode::Auto, None, budget);
    let p4k_frac = OutputRenderPolicy::resolve(
        (3840, 2160).into(),
        1.5,
        PrismMode::NativeFractional,
        None,
        budget,
    );
    let p4k_ss =
        OutputRenderPolicy::resolve((3840, 2160).into(), 1.5, PrismMode::Auto, None, budget);
    assert_eq!(p5k.estimated_target_bytes, 0);
    assert_eq!(p4k_frac.estimated_target_bytes, 0);
    assert_eq!(p4k_ss.estimated_target_bytes, 7680 * 4320 * 4);

    let results = vec![
        run_direct_scenario(
            &mut renderer,
            &mut timers,
            "5K_200_native_integer_full",
            5120,
            2880,
            2.0,
            args.warmup,
            args.frames,
        ),
        run_direct_scenario(
            &mut renderer,
            &mut timers,
            "4K_150_native_fractional_full",
            3840,
            2160,
            1.5,
            args.warmup,
            args.frames,
        ),
        run_supersample_scenario(
            &mut renderer,
            &mut timers,
            "4K_150_supersample_r3_full",
            3840,
            2160,
            1.5,
            3,
            false,
            args.warmup,
            args.frames,
        ),
        run_supersample_scenario(
            &mut renderer,
            &mut timers,
            "4K_150_supersample_r3_partial",
            3840,
            2160,
            1.5,
            3,
            true,
            args.warmup,
            args.frames,
        ),
        run_mixed_dpi_concurrent_scenario(&mut renderer, &mut timers, args.warmup, args.frames),
    ];

    let _ = renderer.with_context(|_| timers.destroy_current());

    if args.json {
        println!("{{");
        println!("  \"device\": {:?},", device_label);
        println!("  \"gl_vendor\": {:?},", vendor);
        println!("  \"gl_renderer\": {:?},", gl_renderer);
        println!("  \"gl_version\": {:?},", gl_version);
        println!("  \"frames\": {},", args.frames);
        println!("  \"warmup\": {},", args.warmup);
        println!("  \"scenarios\": [");
        for (idx, r) in results.iter().enumerate() {
            let comma = if idx + 1 < results.len() { "," } else { "" };
            println!(
                "    {{\"name\": {:?}, \"frames\": {}, \"physical\": [{}, {}], \"render_target\": [{}, {}], \"area_ratio\": {:.2}, \"offscreen_bytes\": {}, \"partial_damage\": {}, \"cpu_render_p50_us\": {}, \"cpu_resolve_p50_us\": {}, \"gpu_render_avg_us\": {}, \"gpu_render_p50_us\": {}, \"gpu_render_p95_us\": {}, \"gpu_render_p99_us\": {}, \"gpu_resolve_avg_us\": {}, \"gpu_resolve_p50_us\": {}, \"gpu_resolve_p95_us\": {}, \"gpu_resolve_p99_us\": {}, \"gl_errors\": {}}}{comma}",
                r.name,
                r.frames,
                r.physical_w,
                r.physical_h,
                r.render_w,
                r.render_h,
                r.area_ratio,
                r.allocated_offscreen_bytes,
                r.partial_damage,
                r.bucket.p50_render_us(),
                r.bucket.p50_resolve_us(),
                r.bucket.avg_gpu_render_us(),
                r.bucket.p50_gpu_render_us(),
                r.bucket.p95_gpu_render_us(),
                r.bucket.p99_gpu_render_us(),
                r.bucket.avg_gpu_resolve_us(),
                r.bucket.p50_gpu_resolve_us(),
                r.bucket.p95_gpu_resolve_us(),
                r.bucket.p99_gpu_resolve_us(),
                r.gl_errors,
            );
        }
        println!("  ]");
        println!("}}");
        return;
    }

    println!("Prism Real-GPU Benchmark (Headless Surfaceless EGL/GLES)");
    println!("  EGL Device : {device_label}");
    println!("  GL Vendor  : {vendor}");
    println!("  GL Renderer: {gl_renderer}");
    println!("  GL Version : {gl_version}");
    println!(
        "  Workload   : 4 desktop surfaces + moving 320x180 logical patch (warmup={}, frames={})",
        args.warmup, args.frames
    );
    println!(
        "  Limits     : Excludes KMS presentation latency, panel scanout, power draw, and theoretical bandwidth %."
    );
    println!();
    println!(
        "| Scenario | Frames | Physical | Render Target | Area | Offscreen MiB | Damage | CPU r/res p50 (us) | GPU Render avg/p50/p95/p99 (us) | GPU Resolve avg/p50/p95/p99 (us) | GL Err |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for r in &results {
        let mib = (r.allocated_offscreen_bytes as f64) / (1024.0 * 1024.0);
        let dmg = if r.partial_damage { "Partial" } else { "Full" };
        println!(
            "| {} | {} | {}x{} | {}x{} | {:.2}x | {:.1} | {} | {}/{} | {}/{}/{}/{} | {}/{}/{}/{} | {} |",
            r.name,
            r.frames,
            r.physical_w,
            r.physical_h,
            r.render_w,
            r.render_h,
            r.area_ratio,
            mib,
            dmg,
            r.bucket.p50_render_us(),
            r.bucket.p50_resolve_us(),
            r.bucket.avg_gpu_render_us(),
            r.bucket.p50_gpu_render_us(),
            r.bucket.p95_gpu_render_us(),
            r.bucket.p99_gpu_render_us(),
            r.bucket.avg_gpu_resolve_us(),
            r.bucket.p50_gpu_resolve_us(),
            r.bucket.p95_gpu_resolve_us(),
            r.bucket.p99_gpu_resolve_us(),
            r.gl_errors,
        );
    }
    println!();
    println!(
        "Samples recorded per scenario: {} frames (total GPU queries per pass).",
        args.frames
    );
}
