use std::path::Path;

use smithay::{
    backend::{
        allocator::Fourcc,
        egl::{
            EGLContext, EGLDevice, EGLDisplay,
            context::{GlAttributes, PixelFormatRequirements},
            native::EGLSurfacelessDisplay,
        },
        renderer::{
            Bind, Color32F, ExportMem, Frame, ImportMem, Offscreen, Renderer, Texture,
            TextureFilter,
            damage::OutputDamageTracker,
            element::{
                Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            },
            gles::{GlesRenderer, GlesTexture, Uniform, ffi},
        },
    },
    output::{Mode, Output, PhysicalProperties, Scale as OutputScale, Subpixel},
    utils::{Buffer as BufferCoord, Physical, Point, Rectangle, Scale, Size, Transform},
};
use veyra_compositor::prism::{
    GpuTimerPool, OutputRenderPolicy, PrismBudget, PrismMode, ScaleStrategy, VeyraEffectPipeline,
};

fn create_headless_gles_renderer() -> Option<(GlesRenderer, String)> {
    if let Ok(devices) = EGLDevice::enumerate() {
        let mut device_list: Vec<EGLDevice> = devices.collect();
        // Prefer renderD129 (NVIDIA RTX 5060 Ti on target host) if present.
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

    let display = unsafe { EGLDisplay::new(EGLSurfacelessDisplay) }.ok()?;
    let context = EGLContext::new(&display).ok()?;
    let renderer = unsafe { GlesRenderer::new(context) }.ok()?;
    Some((renderer, "surfaceless".to_string()))
}

fn read_pixel_rgba(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
    x: i32,
    y: i32,
) -> anyhow::Result<[u8; 4]> {
    let mapping = renderer.copy_texture(
        texture,
        Rectangle::new((x, y).into(), (1, 1).into()),
        Fourcc::Abgr8888,
    )?;
    let bytes = renderer.map_texture(&mapping)?;
    Ok([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn make_solid_element(
    renderer: &mut GlesRenderer,
    rgba: [u8; 4],
    location: Point<f64, Physical>,
    size: Size<i32, BufferCoord>,
) -> anyhow::Result<MemoryRenderBufferRenderElement<GlesRenderer>> {
    let mut bytes = Vec::with_capacity((size.w * size.h * 4) as usize);
    for _ in 0..(size.w * size.h) {
        bytes.extend_from_slice(&rgba);
    }
    let buf =
        MemoryRenderBuffer::from_slice(&bytes, Fourcc::Abgr8888, size, 1, Transform::Normal, None);
    let elem = MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        location,
        &buf,
        Some(1.0),
        None,
        None,
        Kind::Unspecified,
    )?;
    Ok(elem)
}

#[test]
fn gles_prism_offscreen_and_resolve_pixels() {
    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!("SKIP gles_prism_offscreen_and_resolve_pixels: headless EGL/GLES unavailable");
        return;
    };

    let mut gl_renderer_str = String::new();
    let mut gl_version_str = String::new();
    let _ = renderer.with_context(|gl| unsafe {
        let r = gl.GetString(ffi::RENDERER) as *const std::os::raw::c_char;
        let v = gl.GetString(ffi::VERSION) as *const std::os::raw::c_char;
        if !r.is_null() {
            gl_renderer_str = std::ffi::CStr::from_ptr(r).to_string_lossy().into_owned();
        }
        if !v.is_null() {
            gl_version_str = std::ffi::CStr::from_ptr(v).to_string_lossy().into_owned();
        }
        while gl.GetError() != ffi::NO_ERROR {}
    });
    eprintln!(
        "Running GLES Prism pixel test on device={device_label} GL_VERSION={gl_version_str:?} GL_RENDERER={gl_renderer_str:?}"
    );

    let clear_color = [0.10_f32, 0.12, 0.16, 1.0];
    let offscreen_size: Size<i32, BufferCoord> = (640, 400).into();
    let offscreen_phys: Size<i32, Physical> = (640, 400).into();
    let dst_size: Size<i32, BufferCoord> = (320, 200).into();
    let dst_phys: Size<i32, Physical> = (320, 200).into();

    let elem_top_left = make_solid_element(
        &mut renderer,
        [255, 40, 20, 255],
        (40.0, 40.0).into(),
        (60, 60).into(),
    )
    .expect("top-left element");
    let elem_bottom_right = make_solid_element(
        &mut renderer,
        [20, 220, 40, 255],
        (520.0, 300.0).into(),
        (60, 60).into(),
    )
    .expect("bottom-right element");
    let elements = [elem_top_left, elem_bottom_right];

    // 1. Direct reference target (mimicking render_direct with Output Transform::Flipped180).
    let output = Output::new(
        "test-out".into(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Veyra".into(),
            model: "Test".into(),
        },
    );
    let mode = Mode {
        size: dst_phys,
        refresh: 60_000,
    };
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        Some(OutputScale::Integer(1)),
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    let mut ref_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, dst_size)
            .expect("create ref_tex");
    let mut ref_tracker = OutputDamageTracker::from_output(&output);
    let ref_elem_tl = make_solid_element(
        &mut renderer,
        [255, 40, 20, 255],
        (20.0, 20.0).into(),
        (30, 30).into(),
    )
    .expect("ref tl");
    let ref_elem_br = make_solid_element(
        &mut renderer,
        [20, 220, 40, 255],
        (260.0, 150.0).into(),
        (30, 30).into(),
    )
    .expect("ref br");
    {
        let mut ref_fb = renderer.bind(&mut ref_tex).expect("bind ref_tex");
        ref_tracker
            .render_output(
                &mut renderer,
                &mut ref_fb,
                0,
                &[ref_elem_tl, ref_elem_br],
                clear_color,
            )
            .expect("render ref");
    }
    let ref_bg = read_pixel_rgba(&mut renderer, &ref_tex, 160, 100).unwrap();
    let ref_tl_y35 = read_pixel_rgba(&mut renderer, &ref_tex, 35, 35).unwrap();
    let ref_tl_y165 = read_pixel_rgba(&mut renderer, &ref_tex, 35, 165).unwrap();
    let ref_br_y165 = read_pixel_rgba(&mut renderer, &ref_tex, 275, 165).unwrap();
    let ref_br_y35 = read_pixel_rgba(&mut renderer, &ref_tex, 275, 35).unwrap();
    eprintln!(
        "DIRECT REF (Flipped180 output): bg={ref_bg:?} (35,35)={ref_tl_y35:?} (35,165)={ref_tl_y165:?} (275,165)={ref_br_y165:?} (275,35)={ref_br_y35:?}"
    );

    // 2. Exact current PrismPipeline reproduction:
    //    Offscreen Abgr8888 + OutputDamageTracker::new(..., Transform::Normal),
    //    then resolve onto dst_tex using Transform::Flipped180.
    let mut offscreen_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, offscreen_size)
            .expect("create offscreen_tex");
    let mut offscreen_tracker =
        OutputDamageTracker::new(offscreen_phys, Scale::from(3.0), Transform::Normal);
    {
        let mut offscreen_fb = renderer
            .bind(&mut offscreen_tex)
            .expect("bind offscreen_tex");
        offscreen_tracker
            .render_output(&mut renderer, &mut offscreen_fb, 0, &elements, clear_color)
            .expect("render offscreen");
    }
    let off_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    let off_bg = read_pixel_rgba(&mut renderer, &offscreen_tex, 320, 200).unwrap();
    let off_y70_tl = read_pixel_rgba(&mut renderer, &offscreen_tex, 70, 70).unwrap();
    let off_y330_tl = read_pixel_rgba(&mut renderer, &offscreen_tex, 70, 330).unwrap();
    let off_y330_br = read_pixel_rgba(&mut renderer, &offscreen_tex, 550, 330).unwrap();
    let off_y70_br = read_pixel_rgba(&mut renderer, &offscreen_tex, 550, 70).unwrap();
    eprintln!(
        "OFFSCREEN Abgr8888 (glErr=0x{off_err:x}): bg={off_bg:?} (70,70)={off_y70_tl:?} (70,330)={off_y330_tl:?} (550,330)={off_y330_br:?} (550,70)={off_y70_br:?}"
    );

    let mut dst_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, dst_size)
            .expect("create dst_tex");
    {
        let mut dst_fb = renderer.bind(&mut dst_tex).expect("bind dst_tex");
        renderer
            .downscale_filter(TextureFilter::Linear)
            .expect("downscale_filter");
        let dst_rect = Rectangle::from_size(dst_phys);
        let mut frame = renderer
            .render(&mut dst_fb, dst_phys, Transform::Flipped180)
            .expect("render begin");
        frame
            .clear(Color32F::from(clear_color), &[dst_rect])
            .expect("clear");
        let src_rect =
            Rectangle::from_size((offscreen_size.w as f64, offscreen_size.h as f64).into());
        Frame::render_texture_from_to(
            &mut frame,
            &offscreen_tex,
            src_rect,
            dst_rect,
            &[dst_rect],
            &[dst_rect],
            Transform::Normal,
            1.0,
        )
        .expect("render_texture_from_to");
        let _sync = frame.finish().expect("finish");
    }
    let dst_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    let dst_bg = read_pixel_rgba(&mut renderer, &dst_tex, 160, 100).unwrap();
    let dst_y35_tl = read_pixel_rgba(&mut renderer, &dst_tex, 35, 35).unwrap();
    let dst_y165_tl = read_pixel_rgba(&mut renderer, &dst_tex, 35, 165).unwrap();
    let dst_y165_br = read_pixel_rgba(&mut renderer, &dst_tex, 275, 165).unwrap();
    let dst_y35_br = read_pixel_rgba(&mut renderer, &dst_tex, 275, 35).unwrap();
    eprintln!(
        "RESOLVED dst_tex Abgr8888 (glErr=0x{dst_err:x}): bg={dst_bg:?} (35,35)={dst_y35_tl:?} (35,165)={dst_y165_tl:?} (275,165)={dst_y165_br:?} (275,35)={dst_y35_br:?}"
    );

    // 3. Test 6646x4200 -> 3323x2100 with Fourcc::Xbgr8888 + explicit wrap/filter setup.
    let big_off_size: Size<i32, BufferCoord> = (6646, 4200).into();
    let big_off_phys: Size<i32, Physical> = (6646, 4200).into();
    let big_dst_size: Size<i32, BufferCoord> = (3323, 2100).into();
    let big_dst_phys: Size<i32, Physical> = (3323, 2100).into();
    let mut big_off =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Xbgr8888, big_off_size)
            .expect("create big_off");
    let tex_id = big_off.tex_id();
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
    let mut big_tracker =
        OutputDamageTracker::new(big_off_phys, Scale::from(3.0), Transform::Normal);
    let big_tl = make_solid_element(
        &mut renderer,
        [255, 40, 20, 255],
        (100.0, 100.0).into(),
        (120, 120).into(),
    )
    .expect("big_tl");
    {
        let mut off_fb = renderer.bind(&mut big_off).expect("bind big_off");
        big_tracker
            .render_output(&mut renderer, &mut off_fb, 0, &[big_tl], clear_color)
            .expect("render big_off");
    }
    let mut big_dst =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, big_dst_size)
            .expect("create big_dst");
    {
        let mut dst_fb = renderer.bind(&mut big_dst).expect("bind big_dst");
        renderer
            .downscale_filter(TextureFilter::Linear)
            .expect("downscale_filter");
        let dst_rect = Rectangle::from_size(big_dst_phys);
        let mut frame = renderer
            .render(&mut dst_fb, big_dst_phys, Transform::Flipped180)
            .expect("big render begin");
        frame
            .clear(Color32F::from(clear_color), &[dst_rect])
            .expect("big clear");
        let src_rect = Rectangle::from_size((big_off_size.w as f64, big_off_size.h as f64).into());
        Frame::render_texture_from_to(
            &mut frame,
            &big_off,
            src_rect,
            dst_rect,
            &[dst_rect],
            &[],
            Transform::Normal,
            1.0,
        )
        .expect("big render_texture_from_to");
        let _sync = frame.finish().expect("big finish");
    }
    let big_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    let big_bg = read_pixel_rgba(&mut renderer, &big_dst, 1600, 1000).unwrap();
    let big_tl_px = read_pixel_rgba(&mut renderer, &big_dst, 80, 2100 - 80).unwrap();
    eprintln!(
        "BIG RESOLVED (6646x4200->3323x2100 glErr=0x{big_err:x}): bg={big_bg:?} tl={big_tl_px:?}"
    );

    assert_eq!(off_err, ffi::NO_ERROR, "offscreen pass produced GL error");
    assert_eq!(dst_err, ffi::NO_ERROR, "resolve pass produced GL error");
    assert_eq!(
        big_err,
        ffi::NO_ERROR,
        "6646x4200 resolve produced GL error"
    );

    assert_rgba_near(ref_bg, [25, 31, 41, 255], "direct ref background");
    assert_rgba_near(dst_bg, [25, 31, 41, 255], "resolved Abgr8888 background");
    assert_rgba_near(
        big_bg,
        [25, 31, 41, 255],
        "resolved Xbgr8888 6646x4200 background",
    );

    assert_eq!(
        dst_y165_tl, ref_tl_y165,
        "top-left element orientation mismatch"
    );
    assert_eq!(
        dst_y35_br, ref_br_y35,
        "bottom-right element orientation mismatch"
    );
    assert_rgba_near(dst_y165_tl, [255, 40, 20, 255], "top-left element color");
    assert_rgba_near(dst_y35_br, [20, 220, 40, 255], "bottom-right element color");
    assert_rgba_near(
        big_tl_px,
        [255, 40, 20, 255],
        "6646x4200 top-left element color",
    );

    // 4. Verify semi-transparent window blended over opaque clear_color inside Xbgr8888
    //    resolves with alpha=255 (never transparent).
    let translucent_elem = make_solid_element(
        &mut renderer,
        [100, 150, 200, 128],
        (200.0, 100.0).into(),
        (80, 80).into(),
    )
    .expect("translucent element");
    {
        let mut off_fb = renderer.bind(&mut big_off).expect("bind big_off 2");
        big_tracker
            .render_output(
                &mut renderer,
                &mut off_fb,
                1,
                &[translucent_elem],
                clear_color,
            )
            .expect("render translucent big_off");
    }
    {
        let mut dst_fb = renderer.bind(&mut big_dst).expect("bind big_dst 2");
        let dst_rect = Rectangle::from_size(big_dst_phys);
        let mut frame = renderer
            .render(&mut dst_fb, big_dst_phys, Transform::Flipped180)
            .expect("big render 2 begin");
        let src_rect = Rectangle::from_size((big_off_size.w as f64, big_off_size.h as f64).into());
        Frame::render_texture_from_to(
            &mut frame,
            &big_off,
            src_rect,
            dst_rect,
            &[dst_rect],
            &[],
            Transform::Normal,
            1.0,
        )
        .expect("big render_texture_from_to 2");
        let _sync = frame.finish().expect("big finish 2");
    }
    let translucent_px = read_pixel_rgba(&mut renderer, &big_dst, 120, 2100 - 70).unwrap();
    eprintln!("TRANSLUCENT OVERLAY RESOLVED (Xbgr8888): px={translucent_px:?}");
    assert_eq!(
        translucent_px[3], 255,
        "resolved Xbgr8888 pixel must stay opaque"
    );
}

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], label: &str) {
    for i in 0..3 {
        let diff = actual[i].abs_diff(expected[i]);
        assert!(
            diff <= 2,
            "{label} channel {i} mismatch: actual={actual:?} expected={expected:?}"
        );
    }
    assert_eq!(
        actual[3], expected[3],
        "{label} alpha mismatch: actual={actual:?} expected={expected:?}"
    );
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

fn make_solid_buffer(rgba: [u8; 4], size: Size<i32, BufferCoord>) -> MemoryRenderBuffer {
    let mut bytes = Vec::with_capacity((size.w * size.h * 4) as usize);
    for _ in 0..(size.w * size.h) {
        bytes.extend_from_slice(&rgba);
    }
    MemoryRenderBuffer::from_slice(&bytes, Fourcc::Abgr8888, size, 1, Transform::Normal, None)
}

fn read_texture_rgba_bytes(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
    size: Size<i32, BufferCoord>,
) -> anyhow::Result<Vec<u8>> {
    let mapping = renderer.copy_texture(texture, Rectangle::from_size(size), Fourcc::Abgr8888)?;
    let bytes = renderer.map_texture(&mapping)?;
    Ok(bytes.to_vec())
}

fn resolve_offscreen_to_dst(
    renderer: &mut GlesRenderer,
    offscreen: &GlesTexture,
    dst_tex: &mut GlesTexture,
    clear_color: [f32; 4],
) -> anyhow::Result<()> {
    let off_size = offscreen.size();
    let dst_size = dst_tex.size();
    let dst_phys: Size<i32, Physical> = (dst_size.w, dst_size.h).into();
    let dst_rect = Rectangle::from_size(dst_phys);

    let mut dst_fb = renderer.bind(dst_tex)?;
    renderer.downscale_filter(TextureFilter::Linear)?;
    let mut frame = renderer.render(&mut dst_fb, dst_phys, Transform::Flipped180)?;
    frame.clear(Color32F::from(clear_color), &[dst_rect])?;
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
    )?;
    let _sync = frame.finish()?;
    Ok(())
}

#[test]
fn gles_prism_partial_damage_matches_full_repaint() {
    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_prism_partial_damage_matches_full_repaint: headless EGL/GLES unavailable"
        );
        return;
    };
    let _ = renderer.with_context(|gl| unsafe { while gl.GetError() != ffi::NO_ERROR {} });

    let clear_color = [0.10_f32, 0.12, 0.16, 1.0];
    let off_size: Size<i32, BufferCoord> = (640, 400).into();
    let off_phys: Size<i32, Physical> = (640, 400).into();
    let dst_size: Size<i32, BufferCoord> = (320, 200).into();

    let static_buf = make_solid_buffer([230, 50, 40, 255], (80, 80).into());
    let moving_buf = make_solid_buffer([40, 210, 90, 255], (90, 90).into());

    // Path A: Render Frame 1 at P1=(140, 80), then Frame 2 with age=1 partial damage at P2=(360, 220).
    let mut off_partial =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Xbgr8888, off_size)
            .expect("create off_partial");
    configure_offscreen_texture(&mut renderer, &off_partial);
    let mut partial_tracker =
        OutputDamageTracker::new(off_phys, Scale::from(3.0), Transform::Normal);

    let frame1_elems = [
        MemoryRenderBufferRenderElement::from_buffer(
            &mut renderer,
            (40.0, 40.0),
            &static_buf,
            Some(1.0),
            None,
            None,
            Kind::Unspecified,
        )
        .unwrap(),
        MemoryRenderBufferRenderElement::from_buffer(
            &mut renderer,
            (140.0, 80.0),
            &moving_buf,
            Some(1.0),
            None,
            None,
            Kind::Unspecified,
        )
        .unwrap(),
    ];
    {
        let mut fb = renderer.bind(&mut off_partial).unwrap();
        partial_tracker
            .render_output(&mut renderer, &mut fb, 0, &frame1_elems, clear_color)
            .unwrap();
    }

    let frame2_elems_partial = [
        MemoryRenderBufferRenderElement::from_buffer(
            &mut renderer,
            (40.0, 40.0),
            &static_buf,
            Some(1.0),
            None,
            None,
            Kind::Unspecified,
        )
        .unwrap(),
        MemoryRenderBufferRenderElement::from_buffer(
            &mut renderer,
            (360.0, 220.0),
            &moving_buf,
            Some(1.0),
            None,
            None,
            Kind::Unspecified,
        )
        .unwrap(),
    ];
    {
        let mut fb = renderer.bind(&mut off_partial).unwrap();
        let res = partial_tracker
            .render_output(
                &mut renderer,
                &mut fb,
                1,
                &frame2_elems_partial,
                clear_color,
            )
            .unwrap();
        assert!(
            res.damage.is_some(),
            "moved element must generate partial damage"
        );
    }

    let mut dst_partial =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, dst_size)
            .expect("create dst_partial");
    resolve_offscreen_to_dst(&mut renderer, &off_partial, &mut dst_partial, clear_color).unwrap();
    let partial_bytes = read_texture_rgba_bytes(&mut renderer, &dst_partial, dst_size).unwrap();

    // Path B: Fresh full repaint (age=0) of the identical Frame 2 scene at P2=(360, 220).
    let mut off_full =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Xbgr8888, off_size)
            .expect("create off_full");
    configure_offscreen_texture(&mut renderer, &off_full);
    let mut full_tracker = OutputDamageTracker::new(off_phys, Scale::from(3.0), Transform::Normal);
    let frame2_elems_full = [
        MemoryRenderBufferRenderElement::from_buffer(
            &mut renderer,
            (40.0, 40.0),
            &static_buf,
            Some(1.0),
            None,
            None,
            Kind::Unspecified,
        )
        .unwrap(),
        MemoryRenderBufferRenderElement::from_buffer(
            &mut renderer,
            (360.0, 220.0),
            &moving_buf,
            Some(1.0),
            None,
            None,
            Kind::Unspecified,
        )
        .unwrap(),
    ];
    {
        let mut fb = renderer.bind(&mut off_full).unwrap();
        full_tracker
            .render_output(&mut renderer, &mut fb, 0, &frame2_elems_full, clear_color)
            .unwrap();
    }
    let mut dst_full =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, dst_size)
            .expect("create dst_full");
    resolve_offscreen_to_dst(&mut renderer, &off_full, &mut dst_full, clear_color).unwrap();
    let full_bytes = read_texture_rgba_bytes(&mut renderer, &dst_full, dst_size).unwrap();

    let gl_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    assert_eq!(gl_err, ffi::NO_ERROR, "partial vs full repaint GL error");
    assert_eq!(partial_bytes.len(), (dst_size.w * dst_size.h * 4) as usize);
    assert_eq!(
        partial_bytes, full_bytes,
        "partial damage offscreen+resolve output must match full repaint byte-for-byte"
    );
    eprintln!(
        "PARTIAL DAMAGE EQUIVALENCE ({device_label}): {len} bytes exact match (glErr=0x{gl_err:x})",
        len = partial_bytes.len()
    );
}

#[test]
fn gles_prism_gpu_timer_queries_measure_render_and_resolve() {
    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_prism_gpu_timer_queries_measure_render_and_resolve: headless EGL/GLES unavailable"
        );
        return;
    };
    let mut timers = renderer
        .with_context(|gl| unsafe {
            while gl.GetError() != ffi::NO_ERROR {}
            GpuTimerPool::init_current(gl)
        })
        .expect("init gpu timer pool");
    if !timers.is_supported() {
        eprintln!(
            "SKIP gles_prism_gpu_timer_queries_measure_render_and_resolve on {device_label}: timer queries unsupported"
        );
        return;
    }

    let clear_color = [0.10_f32, 0.12, 0.16, 1.0];
    let off_size: Size<i32, BufferCoord> = (1920, 1200).into();
    let off_phys: Size<i32, Physical> = (1920, 1200).into();
    let dst_size: Size<i32, BufferCoord> = (960, 600).into();

    let mut off_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Xbgr8888, off_size)
            .expect("create timer offscreen");
    configure_offscreen_texture(&mut renderer, &off_tex);
    let mut tracker = OutputDamageTracker::new(off_phys, Scale::from(3.0), Transform::Normal);
    let elem = make_solid_element(
        &mut renderer,
        [200, 120, 40, 255],
        (100.0, 100.0).into(),
        (400, 300).into(),
    )
    .expect("timer elem");

    let _ = renderer.with_context(|_| timers.begin_render());
    {
        let mut fb = renderer.bind(&mut off_tex).unwrap();
        tracker
            .render_output(&mut renderer, &mut fb, 0, &[elem], clear_color)
            .unwrap();
    }
    let _ = renderer.with_context(|_| timers.end_render());

    let mut dst_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, dst_size)
            .expect("create timer dst");
    let _ = renderer.with_context(|_| timers.begin_resolve());
    resolve_offscreen_to_dst(&mut renderer, &off_tex, &mut dst_tex, clear_color).unwrap();
    let (render_samples, resolve_samples, gl_err) = renderer
        .with_context(|gl| unsafe {
            timers.end_resolve();
            gl.Finish();
            let (r, res) = timers.drain_completed();
            let err = gl.GetError();
            (r, res, err)
        })
        .unwrap();

    assert_eq!(
        gl_err,
        ffi::NO_ERROR,
        "GPU timer query pass produced GL error"
    );
    assert_eq!(render_samples.len(), 1, "expected 1 GPU render sample");
    assert_eq!(resolve_samples.len(), 1, "expected 1 GPU resolve sample");
    assert!(
        render_samples[0] > 0,
        "expected positive GPU render time, got {render_samples:?}"
    );
    assert!(
        resolve_samples[0] > 0,
        "expected positive GPU resolve time, got {resolve_samples:?}"
    );
    eprintln!(
        "GPU TIMER QUERIES ({device_label}): render_us={} resolve_us={} (glErr=0x{gl_err:x})",
        render_samples[0], resolve_samples[0]
    );

    // Issue another render+resolve pair, then mark in-flight queries discarded (simulating
    // a strategy switch) before completion and verify zero samples are attributed afterward.
    let _ = renderer.with_context(|_| timers.begin_render());
    let empty_elems: [MemoryRenderBufferRenderElement<GlesRenderer>; 0] = [];
    {
        let mut fb = renderer.bind(&mut off_tex).unwrap();
        tracker
            .render_output(&mut renderer, &mut fb, 1, &empty_elems, clear_color)
            .unwrap();
    }
    let _ = renderer.with_context(|_| timers.end_render());
    let _ = renderer.with_context(|_| timers.begin_resolve());
    resolve_offscreen_to_dst(&mut renderer, &off_tex, &mut dst_tex, clear_color).unwrap();
    let (discarded_render, discarded_resolve, discard_gl_err) = renderer
        .with_context(|gl| unsafe {
            timers.end_resolve();
            timers.discard_in_flight();
            gl.Finish();
            let (r, res) = timers.drain_completed();
            let err = gl.GetError();
            timers.destroy_current();
            (r, res, err)
        })
        .unwrap();
    assert_eq!(
        discard_gl_err,
        ffi::NO_ERROR,
        "discarded GPU timer query pass produced GL error"
    );
    assert!(
        discarded_render.is_empty(),
        "discard_in_flight() must suppress render samples, got {discarded_render:?}"
    );
    assert!(
        discarded_resolve.is_empty(),
        "discard_in_flight() must suppress resolve samples, got {discarded_resolve:?}"
    );
}

#[test]
fn gles_rounded_window_clips_corners_and_preserves_interior() {
    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_rounded_window_clips_corners_and_preserves_interior: EGL/GLES unavailable"
        );
        return;
    };

    let effects = VeyraEffectPipeline::init(&mut renderer).expect("VeyraEffectPipeline::init");

    let win_size: Size<i32, BufferCoord> = (100, 100).into();
    let mut green_bytes = Vec::with_capacity(100 * 100 * 4);
    for _ in 0..(100 * 100) {
        green_bytes.extend_from_slice(&[20, 220, 40, 255]);
    }
    let src_tex = renderer
        .import_memory(&green_bytes, Fourcc::Abgr8888, win_size, false)
        .expect("import green src_tex");

    let out_size: Size<i32, BufferCoord> = (100, 100).into();
    let out_phys: Size<i32, Physical> = (100, 100).into();
    let mut dst_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, out_size)
            .expect("create dst_tex");

    {
        let mut fb = renderer.bind(&mut dst_tex).expect("bind dst_tex");
        let rect = Rectangle::from_size(out_phys);
        let mut frame = renderer
            .render(&mut fb, out_phys, Transform::Normal)
            .expect("begin frame");
        frame
            .clear(Color32F::from([0.04, 0.05, 0.06, 1.0]), &[rect])
            .expect("clear");
        frame
            .render_texture_from_to(
                &src_tex,
                Rectangle::from_size((100.0, 100.0).into()),
                rect,
                &[rect],
                &[],
                Transform::Normal,
                1.0,
                Some(&effects.rounded_window_program),
                &[
                    Uniform::new("u_uv_min", [0.0f32, 0.0f32]),
                    Uniform::new("u_uv_size", [1.0f32, 1.0f32]),
                    Uniform::new("u_surf_offset", [0.0f32, 0.0f32]),
                    Uniform::new("u_surf_size", [100.0f32, 100.0f32]),
                    Uniform::new("u_win_half", [50.0f32, 50.0f32]),
                    Uniform::new("u_radius", 24.0f32),
                ],
            )
            .expect("draw rounded window");
        let _ = frame.finish().expect("finish frame");
    }

    let gl_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    assert_eq!(gl_err, ffi::NO_ERROR, "GL error in rounded corner shader");

    let corner = read_pixel_rgba(&mut renderer, &dst_tex, 1, 1).unwrap();
    let center = read_pixel_rgba(&mut renderer, &dst_tex, 50, 50).unwrap();
    eprintln!("ROUNDED CORNER ({device_label}): corner={corner:?} center={center:?}");

    assert!(
        corner[1] < 40,
        "corner (1,1) should be clipped to dark background, got {corner:?}"
    );
    assert_eq!(
        center,
        [20, 220, 40, 255],
        "center interior pixel must remain exact opaque green"
    );
}

#[test]
fn gles_dual_kawase_frosted_blur_blurs_translucent_and_preserves_cutout() {
    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!("SKIP gles_dual_kawase_frosted_blur: EGL/GLES unavailable");
        return;
    };

    let mut effects = VeyraEffectPipeline::init(&mut renderer).expect("VeyraEffectPipeline::init");

    let size_buf: Size<i32, BufferCoord> = (256, 256).into();
    let size_phys: Size<i32, Physical> = (256, 256).into();

    // Backdrop: left half red, right half blue.
    let mut bg_bytes = Vec::with_capacity(256 * 256 * 4);
    for _y in 0..256 {
        for x in 0..256 {
            if x < 128 {
                bg_bytes.extend_from_slice(&[255, 0, 0, 255]);
            } else {
                bg_bytes.extend_from_slice(&[0, 0, 255, 255]);
            }
        }
    }
    let bg_src = renderer
        .import_memory(&bg_bytes, Fourcc::Abgr8888, size_buf, false)
        .expect("import bg_src");
    let mut backdrop_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Xbgr8888, size_buf)
            .expect("create backdrop_tex");
    {
        let mut fb = renderer.bind(&mut backdrop_tex).expect("bind backdrop");
        let rect = Rectangle::from_size(size_phys);
        let mut frame = renderer
            .render(&mut fb, size_phys, Transform::Normal)
            .expect("render bg");
        frame
            .render_texture_from_to(
                &bg_src,
                Rectangle::from_size((256.0, 256.0).into()),
                rect,
                &[rect],
                &[],
                Transform::Normal,
                1.0,
                None,
                &[],
            )
            .expect("blit bg");
        let _ = frame.finish().expect("finish bg");
    }

    effects
        .update_blur(&mut renderer, backdrop_tex.tex_id(), size_buf, size_phys)
        .expect("update_blur");
    let blur_tex_id = effects.blur_texture_id().expect("blur texture ready");

    // Layer: top half translucent dark glass (alpha=166 ~ 0.65), bottom half transparent cutout (alpha=0).
    let mut layer_bytes = Vec::with_capacity(256 * 256 * 4);
    for y in 0..256 {
        for _x in 0..256 {
            if y < 128 {
                layer_bytes.extend_from_slice(&[12, 12, 12, 166]);
            } else {
                layer_bytes.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    let layer_tex = renderer
        .import_memory(&layer_bytes, Fourcc::Abgr8888, size_buf, false)
        .expect("import layer_tex");

    let mut out_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, size_buf)
            .expect("create out_tex");
    {
        let mut fb = renderer.bind(&mut out_tex).expect("bind out_tex");
        let rect = Rectangle::from_size(size_phys);
        let mut frame = renderer
            .render(&mut fb, size_phys, Transform::Normal)
            .expect("render composite");
        frame
            .render_texture_from_to(
                &backdrop_tex,
                Rectangle::from_size((256.0, 256.0).into()),
                rect,
                &[rect],
                &[],
                Transform::Normal,
                1.0,
                None,
                &[],
            )
            .expect("blit backdrop");
        let _ = frame.with_context(|gl| unsafe {
            gl.ActiveTexture(ffi::TEXTURE1);
            gl.BindTexture(ffi::TEXTURE_2D, blur_tex_id);
            gl.ActiveTexture(ffi::TEXTURE0);
        });
        frame
            .render_texture_from_to(
                &layer_tex,
                Rectangle::from_size((256.0, 256.0).into()),
                rect,
                &[rect],
                &[],
                Transform::Normal,
                1.0,
                Some(&effects.frosted_layer_program),
                &[
                    Uniform::new("u_blur_tex", 1i32),
                    Uniform::new("u_uv_min", [0.0f32, 0.0f32]),
                    Uniform::new("u_uv_size", [1.0f32, 1.0f32]),
                    Uniform::new("u_dst_origin", [0.0f32, 0.0f32]),
                    Uniform::new("u_dst_size", [256.0f32, 256.0f32]),
                    Uniform::new("u_output_size", [256.0f32, 256.0f32]),
                    Uniform::new("u_ignore_alpha", 0.45f32),
                ],
            )
            .expect("draw frosted layer");
        let _ = frame.with_context(|gl| unsafe {
            gl.ActiveTexture(ffi::TEXTURE1);
            gl.BindTexture(ffi::TEXTURE_2D, 0);
            gl.ActiveTexture(ffi::TEXTURE0);
        });
        let _ = frame.finish().expect("finish composite");
    }

    let gl_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    assert_eq!(
        gl_err,
        ffi::NO_ERROR,
        "GL error in Dual-Kawase frosted blur"
    );

    let seam_glass = read_pixel_rgba(&mut renderer, &out_tex, 128, 64).unwrap();
    let red_cutout = read_pixel_rgba(&mut renderer, &out_tex, 40, 192).unwrap();
    let blue_cutout = read_pixel_rgba(&mut renderer, &out_tex, 216, 192).unwrap();
    eprintln!(
        "KAWASE BLUR ({device_label}): seam_glass={seam_glass:?} red_cutout={red_cutout:?} blue_cutout={blue_cutout:?}"
    );

    assert!(
        seam_glass[0] > 25 && seam_glass[2] > 25,
        "frosted glass at red/blue seam must blend both blurred channels, got {seam_glass:?}"
    );
    assert!(
        red_cutout[0] > 230 && red_cutout[2] < 10,
        "transparent cutout on red side must stay crisp unblurred red, got {red_cutout:?}"
    );
    assert!(
        blue_cutout[2] > 230 && blue_cutout[0] < 10,
        "transparent cutout on blue side must stay crisp unblurred blue, got {blue_cutout:?}"
    );
}

#[test]
fn gles_highp_rounded_corner_and_border_smooth_at_4k_coords() {
    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_highp_rounded_corner_and_border_smooth_at_4k_coords: EGL/GLES unavailable"
        );
        return;
    };

    let effects = VeyraEffectPipeline::init(&mut renderer).expect("VeyraEffectPipeline::init");

    let out_size: Size<i32, BufferCoord> = (2400, 1600).into();
    let out_phys: Size<i32, Physical> = (2400, 1600).into();
    let win_buf_size: Size<i32, BufferCoord> = (2200, 1400).into();
    let mut win_bytes = Vec::with_capacity(2200 * 1400 * 4);
    for _ in 0..(2200 * 1400) {
        win_bytes.extend_from_slice(&[20, 220, 40, 255]);
    }
    let src_tex = renderer
        .import_memory(&win_bytes, Fourcc::Abgr8888, win_buf_size, false)
        .expect("import 2200x1400 src_tex");

    let mut dst_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, out_size)
            .expect("create 2400x1600 dst_tex");

    let border_rect = Rectangle::new((96, 96).into(), (2208, 1408).into());
    let win_rect = Rectangle::new((100, 100).into(), (2200, 1400).into());
    {
        let mut fb = renderer.bind(&mut dst_tex).expect("bind dst_tex");
        let full = Rectangle::from_size(out_phys);
        let mut frame = renderer
            .render(&mut fb, out_phys, Transform::Normal)
            .expect("begin frame");
        frame
            .clear(Color32F::from([0.04, 0.05, 0.06, 1.0]), &[full])
            .expect("clear");
        // Draw focus border underneath window edge (same overlap behavior as compositor).
        frame
            .render_pixel_shader_to(
                &effects.rounded_border_program,
                Rectangle::from_size((2208.0, 1408.0).into()),
                border_rect,
                (2208, 1408).into(),
                Some(&[Rectangle::from_size(border_rect.size)]),
                1.0,
                &[
                    Uniform::new("u_win_offset", [4.0f32, 4.0f32]),
                    Uniform::new("u_win_half", [1100.0f32, 700.0f32]),
                    Uniform::new("u_radius", 12.0f32),
                    Uniform::new("u_thickness", 2.0f32),
                    Uniform::new("u_color", [1.0f32, 0.69, 0.79, 0.92]),
                ],
            )
            .expect("draw rounded border");
        frame
            .render_texture_from_to(
                &src_tex,
                Rectangle::from_size((2200.0, 1400.0).into()),
                win_rect,
                &[Rectangle::from_size(win_rect.size)],
                &[],
                Transform::Normal,
                1.0,
                Some(&effects.rounded_window_program),
                &[
                    Uniform::new("u_uv_min", [0.0f32, 0.0f32]),
                    Uniform::new("u_uv_size", [1.0f32, 1.0f32]),
                    Uniform::new("u_surf_offset", [0.0f32, 0.0f32]),
                    Uniform::new("u_surf_size", [2200.0f32, 1400.0f32]),
                    Uniform::new("u_win_half", [1100.0f32, 700.0f32]),
                    Uniform::new("u_radius", 12.0f32),
                ],
            )
            .expect("draw rounded window");
        let _ = frame.finish().expect("finish frame");
    }

    let gl_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    assert_eq!(gl_err, ffi::NO_ERROR, "GL error in 4K highp rounded pass");

    let outer_corner = read_pixel_rgba(&mut renderer, &dst_tex, 98, 98).unwrap();
    let straight_border = read_pixel_rgba(&mut renderer, &dst_tex, 98, 800).unwrap();
    let corner_aa_near = read_pixel_rgba(&mut renderer, &dst_tex, 102, 102).unwrap();
    let interior = read_pixel_rgba(&mut renderer, &dst_tex, 1200, 800).unwrap();
    eprintln!(
        "4K HIGHP ROUNDED ({device_label}): outer_corner={outer_corner:?} straight_border={straight_border:?} corner_aa_near={corner_aa_near:?} interior={interior:?}"
    );

    assert!(
        outer_corner[0] < 30 && outer_corner[1] < 30,
        "outer corner outside rounded border must remain background, got {outer_corner:?}"
    );
    assert!(
        straight_border[0] > 150 && straight_border[2] > 100,
        "border pixel must show warm pink border color without dark gap, got {straight_border:?}"
    );
    assert!(
        corner_aa_near[0] > 40 || corner_aa_near[1] > 40,
        "corner AA pixel at arc boundary should blend cleanly with border/window, got {corner_aa_near:?}"
    );
    assert_eq!(
        interior,
        [20, 220, 40, 255],
        "interior must remain exact opaque green"
    );
}

#[test]
fn gles_rounded_corner_symmetry_and_crisp_straight_edges_at_fractional_scale() {
    use smithay::backend::renderer::{
        element::{
            Element, Id, RenderElement,
            texture::{TextureRenderBuffer, TextureRenderElement},
        },
        gles::{GlesError, GlesFrame, GlesTexProgram},
        utils::{CommitCounter, DamageSet, OpaqueRegions},
    };
    use smithay::utils::Logical;
    use std::io::Write;
    use veyra_compositor::prism::RoundedBorderRenderElement;

    #[derive(Clone)]
    struct TestRoundedWin {
        id: Id,
        tex: GlesTexture,
        program: GlesTexProgram,
        win_logical: Rectangle<i32, Logical>,
        radius_logical: f32,
        render_scale: f64,
    }

    impl Element for TestRoundedWin {
        fn id(&self) -> &Id {
            &self.id
        }
        fn current_commit(&self) -> CommitCounter {
            CommitCounter::default()
        }
        fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
            self.win_logical
                .to_physical_precise_round::<f64, i32>(scale)
        }
        fn transform(&self) -> Transform {
            Transform::Normal
        }
        fn src(&self) -> Rectangle<f64, BufferCoord> {
            let sz = self.tex.size();
            Rectangle::from_size((sz.w as f64, sz.h as f64).into())
        }
        fn damage_since(
            &self,
            scale: Scale<f64>,
            commit: Option<CommitCounter>,
        ) -> DamageSet<i32, Physical> {
            if commit.is_some() {
                DamageSet::default()
            } else {
                DamageSet::from_slice(&[Rectangle::from_size(self.geometry(scale).size)])
            }
        }
        fn opaque_regions(&self, _scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
            OpaqueRegions::default()
        }
        fn alpha(&self) -> f32 {
            1.0
        }
        fn kind(&self) -> Kind {
            Kind::Unspecified
        }
        fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
            self.geometry(scale).loc
        }
    }

    impl RenderElement<GlesRenderer> for TestRoundedWin {
        fn draw(
            &self,
            frame: &mut GlesFrame<'_, '_>,
            src: Rectangle<f64, BufferCoord>,
            dst: Rectangle<i32, Physical>,
            damage: &[Rectangle<i32, Physical>],
            opaque_regions: &[Rectangle<i32, Physical>],
        ) -> Result<(), GlesError> {
            let scale = Scale::from(self.render_scale);
            let win_phys: Rectangle<i32, Physical> = self
                .win_logical
                .to_physical_precise_round::<f64, i32>(scale);
            let radius_phys = self.radius_logical * (self.render_scale as f32);
            let tex_sz = self.tex.size();
            let tw = tex_sz.w.max(1) as f64;
            let th = tex_sz.h.max(1) as f64;
            let sign_y = if self.tex.is_y_inverted() { -1.0 } else { 1.0 };
            let uv_min = [(src.loc.x / tw) as f32, (sign_y * src.loc.y / th) as f32];
            let mut v_sz = (sign_y * src.size.h / th) as f32;
            if v_sz.abs() < 1e-5 {
                v_sz = if sign_y < 0.0 { -1e-5 } else { 1e-5 };
            }
            let uv_size = [((src.size.w / tw) as f32).max(1e-5), v_sz];
            let surf_offset = [
                (dst.loc.x - win_phys.loc.x) as f32,
                (dst.loc.y - win_phys.loc.y) as f32,
            ];
            let surf_size = [dst.size.w.max(1) as f32, dst.size.h.max(1) as f32];
            let win_half = [
                (win_phys.size.w as f32 * 0.5).max(1.0),
                (win_phys.size.h as f32 * 0.5).max(1.0),
            ];
            frame.render_texture_from_to(
                &self.tex,
                src,
                dst,
                damage,
                opaque_regions,
                Transform::Normal,
                1.0,
                Some(&self.program),
                &[
                    Uniform::new("u_uv_min", uv_min),
                    Uniform::new("u_uv_size", uv_size),
                    Uniform::new("u_surf_offset", surf_offset),
                    Uniform::new("u_surf_size", surf_size),
                    Uniform::new("u_win_half", win_half),
                    Uniform::new("u_radius", radius_phys),
                ],
            )
        }
    }

    smithay::render_elements! {
        CornerSceneElem<=GlesRenderer>;
        Win=TestRoundedWin,
        Border=RoundedBorderRenderElement,
        Tex=TextureRenderElement<GlesTexture>,
    }

    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_rounded_corner_symmetry_and_crisp_straight_edges_at_fractional_scale: EGL/GLES unavailable"
        );
        return;
    };
    let effects = VeyraEffectPipeline::init(&mut renderer).expect("VeyraEffectPipeline::init");

    let canvas_logical: Size<i32, Logical> = (1400, 1500).into();
    let dst_size: Size<i32, BufferCoord> = (2100, 2250).into();
    let dst_phys: Size<i32, Physical> = (2100, 2250).into();
    let off_size: Size<i32, BufferCoord> = (4200, 4500).into();
    let off_phys: Size<i32, Physical> = (4200, 4500).into();

    let win_local: Rectangle<i32, Logical> = Rectangle::new((68, 22).into(), (1247, 1416).into());
    let win_buf_size: Size<i32, BufferCoord> = (1871, 2124).into();
    let mut win_bytes = Vec::with_capacity((win_buf_size.w * win_buf_size.h * 4) as usize);
    for _ in 0..(win_buf_size.w * win_buf_size.h) {
        win_bytes.extend_from_slice(&[245, 245, 245, 255]);
    }
    let src_tex = renderer
        .import_memory(&win_bytes, Fourcc::Abgr8888, win_buf_size, false)
        .expect("import white window texture");

    let clear_color = [6.0_f32 / 255.0, 20.0_f32 / 255.0, 32.0_f32 / 255.0, 1.0];
    let corner_radius_logical = 12.0_f32;

    struct CaseCfg<'a> {
        label: &'a str,
        supersample: bool,
        thickness: f32,
        color: [f32; 4],
    }

    let cases = [
        CaseCfg {
            label: "C1_3to1.5_unfocused",
            supersample: true,
            thickness: 1.0,
            color: [0.32, 0.26, 0.28, 0.68],
        },
        CaseCfg {
            label: "C2_1.5_unfocused",
            supersample: false,
            thickness: 1.0,
            color: [0.32, 0.26, 0.28, 0.68],
        },
        CaseCfg {
            label: "C3_3to1.5_focused",
            supersample: true,
            thickness: 2.0,
            color: [1.0, 0.69, 0.79, 0.92],
        },
        CaseCfg {
            label: "C4_1.5_focused",
            supersample: false,
            thickness: 2.0,
            color: [1.0, 0.69, 0.79, 0.92],
        },
    ];

    let tl_origin = (96_i32, 27_i32);
    let br_origin = (1947_i32, 2131_i32);
    let patch_w = 32_usize;
    let patch_h = 32_usize;

    let mut tl_patches: Vec<[u8; 4]> = Vec::new();
    let mut br_patches: Vec<[u8; 4]> = Vec::new();

    for c in &cases {
        let render_scale = if c.supersample { 3.0_f64 } else { 1.5_f64 };
        let win_elem = TestRoundedWin {
            id: Id::new(),
            tex: src_tex.clone(),
            program: effects.rounded_window_program.clone(),
            win_logical: win_local,
            radius_logical: corner_radius_logical,
            render_scale,
        };
        let border_elem = RoundedBorderRenderElement {
            id: Id::new(),
            program: effects.rounded_border_program.clone(),
            window_rect_output_local: win_local,
            render_scale,
            corner_radius_logical,
            thickness_logical: c.thickness,
            color: c.color,
            anim_scale: 1.0,
            anim_alpha: 1.0,
            commit: CommitCounter::default(),
        };
        let scene_elems = vec![
            CornerSceneElem::Win(win_elem),
            CornerSceneElem::Border(border_elem),
        ];

        let mut dst_tex =
            Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, dst_size)
                .expect("create dst_tex");

        if c.supersample {
            let mut off_tex =
                Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Xbgr8888, off_size)
                    .expect("create off_tex");
            let mut off_tracker =
                OutputDamageTracker::new(off_phys, Scale::from(3.0), Transform::Normal);
            {
                let mut off_fb = renderer.bind(&mut off_tex).expect("bind off_tex");
                off_tracker
                    .render_output(&mut renderer, &mut off_fb, 0, &scene_elems, clear_color)
                    .expect("render offscreen 3x");
            }

            // Before 2:1 resolve, verify crisp straight edges and 32x32 TL/BR corner symmetry on 3x target.
            for (label_edge, px_coord) in [
                ("3x_tl_left", (204, 116)),
                ("3x_tl_top", (252, 66)),
                ("3x_br_right", (3944, 4262)),
                ("3x_br_bottom", (3896, 4313)),
            ] {
                let px = read_pixel_rgba(&mut renderer, &off_tex, px_coord.0, px_coord.1).unwrap();
                assert!(
                    px[0].abs_diff(245) <= 1
                        && px[1].abs_diff(245) <= 1
                        && px[2].abs_diff(245) <= 1,
                    "{}: {label_edge} at {px_coord:?} bleed: got {px:?}",
                    c.label
                );
            }
            let off_tl_map = renderer
                .copy_texture(
                    &off_tex,
                    Rectangle::new((192, 54).into(), (32, 32).into()),
                    Fourcc::Abgr8888,
                )
                .expect("copy 3x tl patch");
            let off_tl_raw = renderer
                .map_texture(&off_tl_map)
                .expect("map 3x tl")
                .to_vec();
            let off_br_map = renderer
                .copy_texture(
                    &off_tex,
                    Rectangle::new((3925, 4294).into(), (32, 32).into()),
                    Fourcc::Abgr8888,
                )
                .expect("copy 3x br patch");
            let off_br_raw = renderer
                .map_texture(&off_br_map)
                .expect("map 3x br")
                .to_vec();
            let off_tl_px: Vec<[u8; 4]> = off_tl_raw
                .chunks_exact(4)
                .map(|p| [p[0], p[1], p[2], p[3]])
                .collect();
            let off_br_px: Vec<[u8; 4]> = off_br_raw
                .chunks_exact(4)
                .map(|p| [p[0], p[1], p[2], p[3]])
                .collect();
            let mut off_max_delta = 0_u8;
            for y in 0..32_usize {
                for x in 0..32_usize {
                    let a = off_tl_px[y * 32 + x];
                    let b = off_br_px[(31 - y) * 32 + (31 - x)];
                    let d = a[0]
                        .abs_diff(b[0])
                        .max(a[1].abs_diff(b[1]))
                        .max(a[2].abs_diff(b[2]));
                    off_max_delta = off_max_delta.max(d);
                }
            }
            assert!(
                off_max_delta <= 2,
                "{}: 3x TL vs 180-deg BR corner mismatch: max_delta={off_max_delta}",
                c.label
            );

            let render_buffer = TextureRenderBuffer::from_texture(
                &renderer,
                off_tex,
                1,
                Transform::Normal,
                Some(vec![Rectangle::from_size(off_size)]),
            );
            let src_rect = Rectangle::from_size((off_size.w as f64, off_size.h as f64).into());
            let resolved_elem = TextureRenderElement::from_texture_render_buffer(
                (0.0, 0.0),
                &render_buffer,
                None,
                Some(src_rect),
                Some(canvas_logical),
                Kind::Unspecified,
            );
            renderer
                .downscale_filter(TextureFilter::Linear)
                .expect("downscale_filter");
            let mut dst_tracker =
                OutputDamageTracker::new(dst_phys, Scale::from(1.5), Transform::Normal);
            {
                let mut dst_fb = renderer.bind(&mut dst_tex).expect("bind dst_tex");
                dst_tracker
                    .render_output(
                        &mut renderer,
                        &mut dst_fb,
                        0,
                        &[CornerSceneElem::Tex(resolved_elem)],
                        clear_color,
                    )
                    .expect("resolve 3x->1.5x");
            }
        } else {
            let mut dst_tracker =
                OutputDamageTracker::new(dst_phys, Scale::from(1.5), Transform::Normal);
            {
                let mut dst_fb = renderer.bind(&mut dst_tex).expect("bind dst_tex");
                dst_tracker
                    .render_output(&mut renderer, &mut dst_fb, 0, &scene_elems, clear_color)
                    .expect("render 1.5x direct");
            }
        }

        let bg_sample = read_pixel_rgba(&mut renderer, &dst_tex, 20, 10).unwrap();
        let interior_sample = read_pixel_rgba(&mut renderer, &dst_tex, 500, 500).unwrap();
        let tl_left = read_pixel_rgba(&mut renderer, &dst_tex, 102, 58).unwrap();
        let tl_top = read_pixel_rgba(&mut renderer, &dst_tex, 126, 33).unwrap();
        let br_right = read_pixel_rgba(&mut renderer, &dst_tex, 1972, 2131).unwrap();
        let br_bottom = read_pixel_rgba(&mut renderer, &dst_tex, 1948, 2156).unwrap();
        assert_eq!(bg_sample[0..3], [6, 20, 32], "{}: bg mismatch", c.label);
        assert_eq!(
            interior_sample[0..3],
            [245, 245, 245],
            "{}: interior mismatch",
            c.label
        );
        for (edge_name, px) in [
            ("tl_left(102,58)", tl_left),
            ("tl_top(126,33)", tl_top),
            ("br_bottom(1948,2156)", br_bottom),
        ] {
            assert!(
                px[0].abs_diff(245) <= 1 && px[1].abs_diff(245) <= 1 && px[2].abs_diff(245) <= 1,
                "{}: {edge_name} bleed: got {px:?}",
                c.label
            );
        }
        if !c.supersample {
            assert!(
                br_right[0].abs_diff(245) <= 1
                    && br_right[1].abs_diff(245) <= 1
                    && br_right[2].abs_diff(245) <= 1,
                "{}: br_right(1972,2131) bleed: got {br_right:?}",
                c.label
            );
        }

        let tl_map = renderer
            .copy_texture(
                &dst_tex,
                Rectangle::new(tl_origin.into(), (patch_w as i32, patch_h as i32).into()),
                Fourcc::Abgr8888,
            )
            .expect("copy tl patch");
        let tl_raw = renderer.map_texture(&tl_map).expect("map tl").to_vec();
        let br_map = renderer
            .copy_texture(
                &dst_tex,
                Rectangle::new(br_origin.into(), (patch_w as i32, patch_h as i32).into()),
                Fourcc::Abgr8888,
            )
            .expect("copy br patch");
        let br_raw = renderer.map_texture(&br_map).expect("map br").to_vec();

        let tl_px: Vec<[u8; 4]> = tl_raw
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect();
        let br_px: Vec<[u8; 4]> = br_raw
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect();

        let mut max_delta = 0_u8;
        let mut diff_count = 0_usize;
        for y in 4..28_usize {
            for x in 4..28_usize {
                let a = tl_px[y * patch_w + x];
                let b = br_px[(31 - y) * patch_w + (31 - x)];
                let d = a[0]
                    .abs_diff(b[0])
                    .max(a[1].abs_diff(b[1]))
                    .max(a[2].abs_diff(b[2]));
                if d > 2 {
                    diff_count += 1;
                }
                max_delta = max_delta.max(d);
            }
        }

        let br_diag: Vec<[u8; 3]> = (0..18)
            .map(|k| {
                let p = br_px[(31 - k) * patch_w + (31 - k)];
                [p[0], p[1], p[2]]
            })
            .collect();

        eprintln!(
            "FIXED4K [{}] ({}): sym=(diff={},maxd={}) tl_left={:?} tl_top={:?} br_right={:?} br_bot={:?} br_diag={:?}",
            c.label,
            device_label,
            diff_count,
            max_delta,
            &tl_left[0..3],
            &tl_top[0..3],
            &br_right[0..3],
            &br_bottom[0..3],
            br_diag,
        );

        if !c.supersample {
            assert!(
                max_delta <= 2,
                "{}: TL vs 180-deg BR corner mismatch: diff_count={diff_count} max_delta={max_delta}",
                c.label
            );
        }

        tl_patches.extend(tl_px);
        br_patches.extend(br_px);
    }

    if let Ok(ppm_path) = std::env::var("VEYRA_DUMP_CORNER_PPM") {
        let w_total = patch_w * 4;
        let h_total = patch_h * 2;
        let mut f = std::fs::File::create(&ppm_path).expect("create VEYRA_DUMP_CORNER_PPM");
        writeln!(f, "P6\n{} {}\n255", w_total, h_total).unwrap();
        let stride = patch_w * patch_h;
        for y in 0..patch_h {
            for col in 0..4 {
                for x in 0..patch_w {
                    let p = tl_patches[col * stride + y * patch_w + x];
                    f.write_all(&[p[0], p[1], p[2]]).unwrap();
                }
            }
        }
        for y in 0..patch_h {
            for col in 0..4 {
                for x in 0..patch_w {
                    let p = br_patches[col * stride + y * patch_w + x];
                    f.write_all(&[p[0], p[1], p[2]]).unwrap();
                }
            }
        }
    }
}

#[test]
fn gles_frosted_rounded_window_blurs_translucent_interior_and_clips_corners() {
    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_frosted_rounded_window_blurs_translucent_interior_and_clips_corners: no headless EGL/GLES device"
        );
        return;
    };

    let mut effects = VeyraEffectPipeline::init(&mut renderer).expect("VeyraEffectPipeline::init");
    let size_buf: Size<i32, BufferCoord> = (256, 256).into();
    let size_phys: Size<i32, Physical> = (256, 256).into();

    // Backdrop: crisp vertical red | blue split across x=128.
    let mut bg_bytes = Vec::with_capacity(256 * 256 * 4);
    for _y in 0..256 {
        for x in 0..256 {
            if x < 128 {
                bg_bytes.extend_from_slice(&[240, 20, 20, 255]);
            } else {
                bg_bytes.extend_from_slice(&[20, 20, 240, 255]);
            }
        }
    }
    let backdrop_tex = renderer
        .import_memory(&bg_bytes, Fourcc::Abgr8888, size_buf, false)
        .expect("import backdrop_tex");

    effects
        .update_window_blur(&mut renderer, backdrop_tex.tex_id(), size_buf, size_phys)
        .expect("update_window_blur");
    let win_blur_id = effects
        .window_blur_texture_id()
        .expect("window blur texture ready");
    assert!(effects.blur_texture_id().is_none());

    // Translucent window 200x200 centered at (28, 28) with alpha ~0.65.
    let win_bytes = [12u8, 12, 12, 166].repeat(200 * 200);
    let win_buf_size: Size<i32, BufferCoord> = (200, 200).into();
    let win_tex = renderer
        .import_memory(&win_bytes, Fourcc::Abgr8888, win_buf_size, false)
        .expect("import win_tex");

    let mut out_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, size_buf)
            .expect("create out_tex");
    {
        let mut fb = renderer.bind(&mut out_tex).expect("bind out_tex");
        let full_rect = Rectangle::from_size(size_phys);
        let win_rect = Rectangle::new((28, 28).into(), (200, 200).into());
        let mut frame = renderer
            .render(&mut fb, size_phys, Transform::Normal)
            .expect("render composite");
        frame
            .render_texture_from_to(
                &backdrop_tex,
                Rectangle::from_size((256.0, 256.0).into()),
                full_rect,
                &[full_rect],
                &[],
                Transform::Normal,
                1.0,
                None,
                &[],
            )
            .expect("blit backdrop");
        let _ = frame.with_context(|gl| unsafe {
            gl.ActiveTexture(ffi::TEXTURE1);
            gl.BindTexture(ffi::TEXTURE_2D, win_blur_id);
            gl.ActiveTexture(ffi::TEXTURE0);
        });
        frame
            .render_texture_from_to(
                &win_tex,
                Rectangle::from_size((200.0, 200.0).into()),
                win_rect,
                &[win_rect],
                &[],
                Transform::Normal,
                1.0,
                Some(&effects.frosted_rounded_window_program),
                &[
                    Uniform::new("u_blur_tex", 1i32),
                    Uniform::new("u_uv_min", [0.0f32, 0.0f32]),
                    Uniform::new("u_uv_size", [1.0f32, 1.0f32]),
                    Uniform::new("u_surf_offset", [0.0f32, 0.0f32]),
                    Uniform::new("u_surf_size", [200.0f32, 200.0f32]),
                    Uniform::new("u_win_half", [100.0f32, 100.0f32]),
                    Uniform::new("u_radius", 24.0f32),
                    Uniform::new("u_dst_origin", [28.0f32, 28.0f32]),
                    Uniform::new("u_dst_size", [200.0f32, 200.0f32]),
                    Uniform::new("u_output_size", [256.0f32, 256.0f32]),
                    Uniform::new("u_ignore_alpha", 0.45f32),
                ],
            )
            .expect("draw frosted rounded window");
        let _ = frame.with_context(|gl| unsafe {
            gl.ActiveTexture(ffi::TEXTURE1);
            gl.BindTexture(ffi::TEXTURE_2D, 0);
            gl.ActiveTexture(ffi::TEXTURE0);
        });
        let _ = frame.finish().expect("finish composite");
    }

    let gl_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    assert_eq!(gl_err, ffi::NO_ERROR);

    let center_seam = read_pixel_rgba(&mut renderer, &out_tex, 128, 128).unwrap();
    let clipped_tl_corner = read_pixel_rgba(&mut renderer, &out_tex, 30, 30).unwrap();
    eprintln!(
        "WINDOW BLUR ({device_label}): center_seam={center_seam:?} clipped_tl_corner={clipped_tl_corner:?}"
    );
    assert!(
        center_seam[0] > 25 && center_seam[2] > 25,
        "translucent window center over red/blue seam must receive Dual-Kawase blur, got {center_seam:?}"
    );
    assert!(
        clipped_tl_corner[0] > 220 && clipped_tl_corner[2] < 25,
        "rounded window outside corner must stay clipped to crisp backdrop red, got {clipped_tl_corner:?}"
    );
}

#[test]
fn gles_five_k_native_integer_skips_supersampling_and_matches_direct_reference() {
    let policy = OutputRenderPolicy::resolve(
        (5120, 2880).into(),
        2.0,
        PrismMode::Auto,
        None,
        PrismBudget::default(),
    );
    assert_eq!(policy.effective_strategy, ScaleStrategy::NativeInteger);
    assert_eq!(policy.render_target_size, (5120, 2880).into());
    assert_eq!(policy.estimated_target_bytes, 0);

    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_five_k_native_integer_skips_supersampling_and_matches_direct_reference: headless EGL/GLES unavailable"
        );
        return;
    };
    let _ = renderer.with_context(|gl| unsafe { while gl.GetError() != ffi::NO_ERROR {} });

    let effects = VeyraEffectPipeline::init(&mut renderer).expect("VeyraEffectPipeline::init");
    let clear_color = [0.08_f32, 0.10, 0.14, 1.0];
    let target_buf: Size<i32, BufferCoord> = (5120, 2880).into();
    let target_phys: Size<i32, Physical> = (5120, 2880).into();

    let mut native_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, target_buf)
            .expect("create 5K native target");
    let mut tracker = OutputDamageTracker::new(target_phys, Scale::from(2.0), Transform::Normal);

    let opaque_elem = make_solid_element(
        &mut renderer,
        [45, 190, 95, 255],
        (400.0, 300.0).into(),
        (800, 600).into(),
    )
    .expect("5K opaque elem");
    let alpha_elem = make_solid_element(
        &mut renderer,
        [200, 60, 40, 128],
        (600.0, 400.0).into(),
        (400, 300).into(),
    )
    .expect("5K alpha elem");

    {
        let mut fb = renderer.bind(&mut native_tex).expect("bind 5K target");
        tracker
            .render_output(
                &mut renderer,
                &mut fb,
                0,
                &[alpha_elem, opaque_elem],
                clear_color,
            )
            .expect("render 5K direct scene");
    }

    // Also render a rounded-window corner test directly at 5K native coordinates with zero resolve.
    let card_size: Size<i32, BufferCoord> = (200, 200).into();
    let card_bytes = [30u8, 120, 230, 255].repeat(200 * 200);
    let card_tex = renderer
        .import_memory(&card_bytes, Fourcc::Abgr8888, card_size, false)
        .expect("import 5K rounded card");
    {
        let mut fb = renderer.bind(&mut native_tex).expect("rebind 5K target");
        let card_rect = Rectangle::new((2000, 1000).into(), (200, 200).into());
        let mut frame = renderer
            .render(&mut fb, target_phys, Transform::Normal)
            .expect("begin 5K frame");
        frame
            .render_texture_from_to(
                &card_tex,
                Rectangle::from_size((200.0, 200.0).into()),
                card_rect,
                &[Rectangle::from_size(card_rect.size)],
                &[],
                Transform::Normal,
                1.0,
                Some(&effects.rounded_window_program),
                &[
                    Uniform::new("u_uv_min", [0.0f32, 0.0f32]),
                    Uniform::new("u_uv_size", [1.0f32, 1.0f32]),
                    Uniform::new("u_surf_offset", [0.0f32, 0.0f32]),
                    Uniform::new("u_surf_size", [200.0f32, 200.0f32]),
                    Uniform::new("u_win_half", [100.0f32, 100.0f32]),
                    Uniform::new("u_radius", 24.0f32),
                ],
            )
            .expect("draw 5K rounded card");
        let _ = frame.finish().expect("finish 5K card");
    }

    let gl_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    assert_eq!(gl_err, ffi::NO_ERROR, "5K native render GL error");

    let bg_px = read_pixel_rgba(&mut renderer, &native_tex, 100, 100).unwrap();
    let opaque_px = read_pixel_rgba(&mut renderer, &native_tex, 450, 350).unwrap();
    let card_center = read_pixel_rgba(&mut renderer, &native_tex, 2100, 1100).unwrap();
    let card_corner = read_pixel_rgba(&mut renderer, &native_tex, 2001, 1001).unwrap();
    eprintln!(
        "5K NATIVE INTEGER ({device_label}): bg={bg_px:?} opaque={opaque_px:?} card_center={card_center:?} card_corner={card_corner:?}"
    );

    assert_rgba_near(bg_px, [20, 26, 36, 255], "5K native background");
    assert_eq!(opaque_px, [45, 190, 95, 255]);
    assert_eq!(card_center, [30, 120, 230, 255]);
    assert_rgba_near(card_corner, [20, 26, 36, 255], "5K rounded clipped corner");
}

#[test]
fn gles_concurrent_mixed_dpi_5k_native_and_4k_supersample_spanning_surface() {
    let budget = PrismBudget::default();
    let policy_a =
        OutputRenderPolicy::resolve((5120, 2880).into(), 2.0, PrismMode::Auto, None, budget);
    let policy_b =
        OutputRenderPolicy::resolve((3840, 2160).into(), 1.5, PrismMode::Auto, None, budget);
    assert_eq!(policy_a.effective_strategy, ScaleStrategy::NativeInteger);
    assert_eq!(
        policy_b.effective_strategy,
        ScaleStrategy::IntegerSupersampling { render_scale: 3 }
    );
    assert_eq!(policy_a.estimated_target_bytes, 0);
    assert_eq!(policy_b.render_target_size, (7680, 4320).into());

    let Some((mut renderer, device_label)) = create_headless_gles_renderer() else {
        eprintln!(
            "SKIP gles_concurrent_mixed_dpi_5k_native_and_4k_supersample_spanning_surface: headless EGL/GLES unavailable"
        );
        return;
    };
    let _ = renderer.with_context(|gl| unsafe { while gl.GetError() != ffi::NO_ERROR {} });

    let clear_color = [0.06_f32, 0.08, 0.12, 1.0];

    // Output A: 5K@2.0x NativeInteger, logical [0..2560, 0..1440], render at native 5120x2880.
    let out_a_buf: Size<i32, BufferCoord> = (5120, 2880).into();
    let out_a_phys: Size<i32, Physical> = (5120, 2880).into();
    let mut out_a_tex =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, out_a_buf)
            .expect("create Output A 5K target");
    let mut tracker_a = OutputDamageTracker::new(out_a_phys, Scale::from(2.0), Transform::Normal);

    // Output B: 4K@1.5x R=3 Supersample, logical [2560..5120, 0..1440], offscreen 7680x4320 -> 3840x2160.
    let out_b_off_buf: Size<i32, BufferCoord> = (7680, 4320).into();
    let out_b_off_phys: Size<i32, Physical> = (7680, 4320).into();
    let out_b_dst_buf: Size<i32, BufferCoord> = (3840, 2160).into();
    let mut out_b_off =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Xbgr8888, out_b_off_buf)
            .expect("create Output B 8K offscreen");
    configure_offscreen_texture(&mut renderer, &out_b_off);
    let mut tracker_b =
        OutputDamageTracker::new(out_b_off_phys, Scale::from(3.0), Transform::Normal);
    let mut out_b_dst =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, out_b_dst_buf)
            .expect("create Output B 4K dst");

    // Spanning logical surface x=[2360..2760], y=[400..800] (color [235, 140, 35, 255]):
    // - Slice on Output A: local logical [2360..2560, 400..800] -> render @ 2x = [(4720, 800), 400x800]
    // - Slice on Output B: local logical [0..200, 400..800] -> render @ 3x = [(0, 1200), 600x1200]
    let span_color = [235, 140, 35, 255];
    let elem_a = make_solid_element(
        &mut renderer,
        span_color,
        (4720.0, 800.0).into(),
        (400, 800).into(),
    )
    .expect("Output A spanning slice");
    let elem_b = make_solid_element(
        &mut renderer,
        span_color,
        (0.0, 1200.0).into(),
        (600, 1200).into(),
    )
    .expect("Output B spanning slice");

    {
        let mut fb_a = renderer.bind(&mut out_a_tex).expect("bind Output A");
        tracker_a
            .render_output(&mut renderer, &mut fb_a, 0, &[elem_a], clear_color)
            .expect("render Output A");
    }
    {
        let mut fb_b = renderer
            .bind(&mut out_b_off)
            .expect("bind Output B offscreen");
        tracker_b
            .render_output(&mut renderer, &mut fb_b, 0, &[elem_b], clear_color)
            .expect("render Output B offscreen");
    }
    resolve_offscreen_to_dst(&mut renderer, &out_b_off, &mut out_b_dst, clear_color)
        .expect("resolve Output B 8K->4K");

    let gl_err = renderer
        .with_context(|gl| unsafe { gl.GetError() })
        .unwrap();
    assert_eq!(gl_err, ffi::NO_ERROR, "mixed-DPI spanning render GL error");

    let a_span = read_pixel_rgba(&mut renderer, &out_a_tex, 5020, 1200).unwrap();
    let a_bg = read_pixel_rgba(&mut renderer, &out_a_tex, 100, 1200).unwrap();
    // Resolve writes Transform::Flipped180: logical y=600 -> physical 900 -> flipped 2160-900 = 1260
    let b_span = read_pixel_rgba(&mut renderer, &out_b_dst, 100, 1260).unwrap();
    let b_bg = read_pixel_rgba(&mut renderer, &out_b_dst, 1000, 1260).unwrap();

    eprintln!(
        "MIXED-DPI SPANNING ({device_label}): A_span={a_span:?} A_bg={a_bg:?} B_span={b_span:?} B_bg={b_bg:?}"
    );
    assert_eq!(a_span, span_color, "Output A spanning pixel mismatch");
    assert_rgba_near(a_bg, [15, 20, 31, 255], "Output A background");
    assert_rgba_near(
        b_span,
        span_color,
        "Output B resolved spanning pixel mismatch",
    );
    assert_rgba_near(b_bg, [15, 20, 31, 255], "Output B background");
}
