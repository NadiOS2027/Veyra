//! Prism reference rendering pipeline inside `veyra-compositor`.
//!
//! - `NativeInteger` / `NativeFractional`: composes directly into the output
//!   framebuffer with `space::render_output` (or via a physical-sized backdrop
//!   buffer when frosted glass backdrop blur is active on `Top`/`Overlay` shell surfaces).
//! - `IntegerSupersampling { render_scale: R }`: composes the scene into an
//!   offscreen `GlesTexture` sized `T = L * R` (`Transform::Normal`), updates
//!   Dual-Kawase backdrop blur when needed, and resolves into the physical
//!   output framebuffer (`W x H`, `Transform::Flipped180`) with `TextureFilter::Linear`
//!   underneath frosted `Top`/`Overlay` shell layers.

use std::time::{Duration, Instant};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, Color32F, Frame, Offscreen, Renderer, TextureFilter,
            damage::OutputDamageTracker,
            element::{
                Kind,
                texture::{TextureRenderBuffer, TextureRenderElement},
            },
            gles::{GlesRenderer, GlesTexture, ffi},
        },
        winit::WinitGraphicsBackend,
    },
    output::Output,
    render_elements,
    utils::{Buffer as BufferCoord, Physical, Rectangle, Scale, Size, Transform},
};
use tracing::{debug, info, warn};

use crate::{
    layout::{FlowLayout, VeyraRenderElement},
    prism::{
        GpuTimerPool, OutputRenderPolicy, ScaleStrategy, VeyraEffectPipeline,
        ensure_effects_initialized, wait_sync_point,
    },
};

render_elements! {
    CompositeElement<=GlesRenderer>;
    Flow = VeyraRenderElement,
    Backdrop = TextureRenderElement<GlesTexture>,
}

struct OffscreenSupersampleTarget {
    texture: GlesTexture,
    render_buffer: TextureRenderBuffer<GlesTexture>,
    size: Size<i32, BufferCoord>,
    render_scale: i32,
    is_opaque: bool,
    damage_tracker: OutputDamageTracker,
    has_drawn_frame: bool,
}

struct DirectBackdropTarget {
    render_buffer: TextureRenderBuffer<GlesTexture>,
    size: Size<i32, BufferCoord>,
    output_scale: f64,
    damage_tracker: OutputDamageTracker,
    has_drawn_frame: bool,
}

#[allow(clippy::too_many_arguments)]
fn draw_direct_backdrop_target<E>(
    slot: &mut Option<DirectBackdropTarget>,
    renderer: &mut GlesRenderer,
    target_size: Size<i32, BufferCoord>,
    physical_size: Size<i32, Physical>,
    output_scale: Scale<f64>,
    elements: &[E],
    clear_color: [f32; 4],
    label: &str,
) -> anyhow::Result<(u32, bool)>
where
    E: smithay::backend::renderer::element::Element
        + smithay::backend::renderer::element::RenderElement<GlesRenderer>,
{
    let recreate = slot
        .as_ref()
        .is_none_or(|b| b.size != target_size || (b.output_scale - output_scale.x).abs() > 1e-4);
    if recreate {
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
        configure_linear_clamp_texture(renderer, &texture)?;
        let render_buffer = TextureRenderBuffer::from_texture(
            renderer,
            texture,
            1,
            Transform::Normal,
            Some(vec![Rectangle::from_size(target_size)]),
        );
        *slot = Some(DirectBackdropTarget {
            render_buffer,
            size: target_size,
            output_scale: output_scale.x,
            damage_tracker: OutputDamageTracker::new(
                physical_size,
                output_scale,
                Transform::Normal,
            ),
            has_drawn_frame: false,
        });
    }

    let backdrop = slot.as_mut().expect("backdrop initialized");
    let age = usize::from(backdrop.has_drawn_frame);
    let mut backdrop_tex_id = 0u32;
    let mut damaged = false;
    {
        let tracker = &mut backdrop.damage_tracker;
        let mut ctx = backdrop.render_buffer.render();
        ctx.draw::<_, anyhow::Error>(|tex| {
            backdrop_tex_id = tex.tex_id();
            let mut fb = renderer
                .bind(tex)
                .map_err(|err| anyhow::anyhow!("failed to bind {label}: {err}"))?;
            let res = tracker
                .render_output(renderer, &mut fb, age, elements, clear_color)
                .map_err(|err| anyhow::anyhow!("{label} render failed: {err:?}"))?;
            damaged = res.damage.is_some();
            let out_rects = res
                .damage
                .map(|rects| {
                    rects
                        .iter()
                        .map(|r| {
                            Rectangle::new((r.loc.x, r.loc.y).into(), (r.size.w, r.size.h).into())
                        })
                        .collect()
                })
                .unwrap_or_default();
            drop(fb);
            wait_sync_point(&res.sync, renderer, damaged);
            Ok(out_rects)
        })?;
    }
    backdrop.has_drawn_frame = true;
    Ok((backdrop_tex_id, damaged))
}

/// Timings and swap damage returned by one `PrismPipeline::render_scene` pass.
pub struct RenderPassOutcome {
    pub damage: Option<Vec<Rectangle<i32, Physical>>>,
    pub render_elapsed: Duration,
    pub resolve_elapsed: Duration,
    pub completed_gpu_render_us: Vec<u64>,
    pub completed_gpu_resolve_us: Vec<u64>,
    pub surface_bound: bool,
    pub swap_interval_configured: bool,
}

/// Per-output Prism rendering pipeline managing direct vs supersample+resolve paths.
pub struct PrismPipeline {
    direct_damage_tracker: OutputDamageTracker,
    composite_damage_tracker: OutputDamageTracker,
    offscreen: Option<OffscreenSupersampleTarget>,
    wallpaper_backdrop: Option<DirectBackdropTarget>,
    direct_backdrop: Option<DirectBackdropTarget>,
    effects: Option<VeyraEffectPipeline>,
    gpu_timers: Option<GpuTimerPool>,
    last_strategy: Option<ScaleStrategy>,
    last_output_scale: f64,
    last_physical_size: Size<i32, Physical>,
}

impl PrismPipeline {
    /// Construct a pipeline anchored to `output` and `policy` for direct or supersampled rendering.
    pub fn new(output: &Output, policy: &OutputRenderPolicy) -> Self {
        let tracker = || {
            OutputDamageTracker::new(
                policy.physical_size,
                Scale::from(policy.requested_scale),
                output.current_transform(),
            )
        };
        Self {
            direct_damage_tracker: tracker(),
            composite_damage_tracker: tracker(),
            offscreen: None,
            wallpaper_backdrop: None,
            direct_backdrop: None,
            effects: None,
            gpu_timers: None,
            last_strategy: None,
            last_output_scale: policy.requested_scale,
            last_physical_size: policy.physical_size,
        }
    }

    /// Whether hardware `GL_TIME_ELAPSED_EXT` GPU timing is supported on this renderer.
    pub fn gpu_timers_supported(&self) -> bool {
        self.gpu_timers
            .as_ref()
            .is_some_and(GpuTimerPool::is_supported)
    }

    /// Render `layout` for `output` according to `policy`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene<F>(
        &mut self,
        backend: &mut WinitGraphicsBackend<GlesRenderer>,
        output: &Output,
        layout: &mut FlowLayout,
        policy: &OutputRenderPolicy,
        clear_color: [f32; 4],
        surface_bound: bool,
        mut swap_interval_configured: bool,
        blur_enabled: bool,
        blur_ignore_alpha: f32,
        mut on_first_surface_bind: F,
    ) -> anyhow::Result<RenderPassOutcome>
    where
        F: FnMut(&GlesRenderer) -> bool,
    {
        let mut reset_direct_age = false;
        let strategy_changed = self
            .last_strategy
            .is_some_and(|prev| prev != policy.effective_strategy);
        let scale_changed = (policy.requested_scale - self.last_output_scale).abs() > 1e-4;
        let physical_size_changed = policy.physical_size != self.last_physical_size;
        if strategy_changed || scale_changed || physical_size_changed {
            if strategy_changed && let Some(ref mut timers) = self.gpu_timers {
                // Discard async queries from the previous strategy so they are never
                // attributed to the newly selected strategy bucket.
                timers.discard_in_flight();
            }
            let tracker = || {
                OutputDamageTracker::new(
                    policy.physical_size,
                    Scale::from(policy.requested_scale),
                    output.current_transform(),
                )
            };
            self.direct_damage_tracker = tracker();
            self.composite_damage_tracker = tracker();
            self.wallpaper_backdrop = None;
            self.direct_backdrop = None;
            if let Some(ref mut eff) = self.effects {
                eff.invalidate_blur();
            }
            reset_direct_age = true;
        }
        self.last_strategy = Some(policy.effective_strategy);
        self.last_output_scale = policy.requested_scale;
        self.last_physical_size = policy.physical_size;

        ensure_effects_initialized(&mut self.effects, backend.renderer());

        if let ScaleStrategy::IntegerSupersampling { render_scale } = policy.effective_strategy {
            self.direct_backdrop = None;
            match self.render_supersampled(
                backend,
                output,
                layout,
                policy,
                render_scale,
                clear_color,
                &mut swap_interval_configured,
                blur_enabled,
                blur_ignore_alpha,
                &mut on_first_surface_bind,
            ) {
                Ok(outcome) => return Ok(outcome),
                Err(err) => {
                    warn!(
                        ?err,
                        render_scale,
                        "Supersampling render/resolve failed; falling back to direct rendering"
                    );
                    self.offscreen = None;
                    reset_direct_age = true;
                }
            }
        } else if self.offscreen.take().is_some() {
            debug!("Released offscreen supersampling target after switching to direct strategy");
            reset_direct_age = true;
        }

        let blur_active = blur_enabled && layout.has_blur_surfaces(output);
        if blur_active && self.effects.is_some() {
            return self.render_direct_with_blur(
                backend,
                output,
                layout,
                policy.requested_scale,
                clear_color,
                surface_bound && !reset_direct_age,
                &mut swap_interval_configured,
                blur_ignore_alpha,
                &mut on_first_surface_bind,
            );
        }
        self.wallpaper_backdrop = None;
        self.direct_backdrop = None;

        self.render_direct(
            backend,
            output,
            layout,
            policy.requested_scale,
            clear_color,
            surface_bound && !reset_direct_age,
            &mut swap_interval_configured,
            &mut on_first_surface_bind,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_direct<F>(
        &mut self,
        backend: &mut WinitGraphicsBackend<GlesRenderer>,
        output: &Output,
        layout: &mut FlowLayout,
        requested_scale: f64,
        clear_color: [f32; 4],
        surface_bound: bool,
        swap_interval_configured: &mut bool,
        on_first_surface_bind: &mut F,
    ) -> anyhow::Result<RenderPassOutcome>
    where
        F: FnMut(&GlesRenderer) -> bool,
    {
        let age = if surface_bound {
            backend.buffer_age().unwrap_or(0)
        } else {
            if self.gpu_timers.is_none() {
                if let Ok(pool) = backend.renderer().with_context(GpuTimerPool::init_current) {
                    self.gpu_timers = Some(pool);
                }
                let _ = backend.renderer().egl_context().unbind();
            }
            0
        };

        let render_start = Instant::now();
        let mut next_surface_bound = surface_bound;
        let mut completed_gpu_render_us = Vec::new();
        let mut completed_gpu_resolve_us = Vec::new();
        let output_scale = Scale::from(requested_scale);
        let effects = self.effects.as_ref();
        let damage = {
            let (renderer, mut framebuffer) = backend
                .bind()
                .map_err(|err| anyhow::anyhow!("winit bind failed: {err:?}"))?;

            let can_time_gpu = surface_bound && renderer.egl_context().is_current();
            if can_time_gpu && let Some(ref mut timers) = self.gpu_timers {
                timers.begin_render();
            }

            let elements = layout.render_elements(renderer, output, output_scale, effects);
            let render_result = self
                .direct_damage_tracker
                .render_output(renderer, &mut framebuffer, age, &elements, clear_color)
                .map_err(|err| anyhow::anyhow!("render_output failed: {err:?}"))?;

            if can_time_gpu && let Some(ref mut timers) = self.gpu_timers {
                timers.end_render();
                let (r_samples, res_samples) = timers.drain_completed();
                completed_gpu_render_us = r_samples;
                completed_gpu_resolve_us = res_samples;
            }

            if !*swap_interval_configured {
                *swap_interval_configured = on_first_surface_bind(renderer);
            }

            if render_result.damage.is_some() {
                next_surface_bound = true;
            }
            let sync = render_result.sync;
            let damage = render_result.damage.map(|d| d.to_vec());
            drop(framebuffer);
            wait_sync_point(&sync, renderer, damage.is_some());
            damage
        };

        Ok(RenderPassOutcome {
            damage,
            render_elapsed: render_start.elapsed(),
            resolve_elapsed: Duration::ZERO,
            completed_gpu_render_us,
            completed_gpu_resolve_us,
            surface_bound: next_surface_bound,
            swap_interval_configured: *swap_interval_configured,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn render_direct_with_blur<F>(
        &mut self,
        backend: &mut WinitGraphicsBackend<GlesRenderer>,
        output: &Output,
        layout: &mut FlowLayout,
        requested_scale: f64,
        clear_color: [f32; 4],
        surface_bound: bool,
        swap_interval_configured: &mut bool,
        blur_ignore_alpha: f32,
        on_first_surface_bind: &mut F,
    ) -> anyhow::Result<RenderPassOutcome>
    where
        F: FnMut(&GlesRenderer) -> bool,
    {
        let physical_size = backend.window_size();
        let target_size: Size<i32, BufferCoord> = (physical_size.w, physical_size.h).into();
        let output_scale = Scale::from(requested_scale);
        let logical_size = layout
            .output_geometry(output)
            .map(|g| g.size)
            .unwrap_or_else(|| {
                physical_size
                    .to_f64()
                    .to_logical(output_scale)
                    .to_i32_round()
            });

        let render_start = Instant::now();
        let mut completed_gpu_render_us = Vec::new();
        let mut completed_gpu_resolve_us = Vec::new();
        let has_win_blur = layout.has_non_fullscreen_windows_on(output);
        let has_layer_blur = layout.has_blur_layer_surfaces(output);

        {
            let renderer = backend.renderer();
            let _ = renderer.with_context(|gl| {
                let timers = self
                    .gpu_timers
                    .get_or_insert_with(|| GpuTimerPool::init_current(gl));
                timers.begin_render();
            });

            let mut scene_elements: Vec<CompositeElement> = if has_win_blur {
                let wp_elements = layout.render_wallpaper_elements(renderer, output, output_scale);
                let (wp_tex_id, wp_damaged) = draw_direct_backdrop_target(
                    &mut self.wallpaper_backdrop,
                    renderer,
                    target_size,
                    physical_size,
                    output_scale,
                    &wp_elements,
                    clear_color,
                    "direct wallpaper backdrop",
                )?;
                if (wp_damaged
                    || !self
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_window_blur_for(physical_size)))
                    && let Some(ref mut effects) = self.effects
                {
                    effects
                        .update_window_blur(renderer, wp_tex_id, target_size, physical_size)
                        .map_err(|err| {
                            anyhow::anyhow!("direct window Kawase blur failed: {err:?}")
                        })?;
                }
                let mut combined: Vec<CompositeElement> = layout
                    .render_window_layer_elements(
                        renderer,
                        output,
                        output_scale,
                        self.effects.as_ref(),
                        true,
                        blur_ignore_alpha,
                        physical_size,
                    )
                    .into_iter()
                    .map(CompositeElement::Flow)
                    .collect();
                let wp_backdrop = self
                    .wallpaper_backdrop
                    .as_ref()
                    .expect("wallpaper backdrop present");
                let src_rect =
                    Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
                let wp_elem = TextureRenderElement::from_texture_render_buffer(
                    (0.0, 0.0),
                    &wp_backdrop.render_buffer,
                    None,
                    Some(src_rect),
                    Some(logical_size),
                    Kind::Unspecified,
                );
                combined.push(CompositeElement::Backdrop(wp_elem));
                combined
            } else {
                self.wallpaper_backdrop = None;
                layout
                    .render_below_elements(renderer, output, output_scale, self.effects.as_ref())
                    .into_iter()
                    .map(CompositeElement::Flow)
                    .collect()
            };

            let (backdrop_tex_id, damaged) = draw_direct_backdrop_target(
                &mut self.direct_backdrop,
                renderer,
                target_size,
                physical_size,
                output_scale,
                &scene_elements,
                clear_color,
                "direct backdrop",
            )?;
            scene_elements.clear();

            if has_layer_blur
                && (damaged
                    || !self
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_blur_for(physical_size)))
                && let Some(ref mut effects) = self.effects
            {
                effects
                    .update_blur(renderer, backdrop_tex_id, target_size, physical_size)
                    .map_err(|err| anyhow::anyhow!("direct Kawase blur failed: {err:?}"))?;
            }

            let _ = renderer.with_context(|gl| unsafe {
                if let Some(ref mut timers) = self.gpu_timers {
                    timers.end_render();
                    let (r_samples, res_samples) = timers.drain_completed();
                    completed_gpu_render_us.extend(r_samples);
                    completed_gpu_resolve_us.extend(res_samples);
                }
                gl.BindFramebuffer(ffi::FRAMEBUFFER, 0);
            });
            let _ = renderer.egl_context().unbind();
        }

        let render_elapsed = render_start.elapsed();
        let resolve_start = Instant::now();

        let age = if surface_bound {
            backend.buffer_age().unwrap_or(0)
        } else {
            0
        };
        let mut next_surface_bound = surface_bound;
        let damage = {
            let effects = self.effects.as_ref();
            let above = layout.render_above_elements(
                backend.renderer(),
                output,
                output_scale,
                effects,
                has_layer_blur,
                blur_ignore_alpha,
                physical_size,
            );
            let backdrop = self.direct_backdrop.as_ref().expect("backdrop present");
            let src_rect =
                Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
            let backdrop_elem = TextureRenderElement::from_texture_render_buffer(
                (0.0, 0.0),
                &backdrop.render_buffer,
                None,
                Some(src_rect),
                Some(logical_size),
                Kind::Unspecified,
            );
            let mut composite: Vec<CompositeElement> =
                above.into_iter().map(CompositeElement::Flow).collect();
            composite.push(CompositeElement::Backdrop(backdrop_elem));

            let (renderer, mut physical_fb) = backend
                .bind()
                .map_err(|err| anyhow::anyhow!("winit bind failed: {err:?}"))?;
            let _ = renderer.with_context(|gl| unsafe {
                if gl.DrawBuffers.is_loaded() {
                    let back = ffi::BACK;
                    gl.DrawBuffers(1, &back);
                }
                if gl.ReadBuffer.is_loaded() {
                    gl.ReadBuffer(ffi::BACK);
                }
            });
            let res = self
                .composite_damage_tracker
                .render_output(renderer, &mut physical_fb, age, &composite, clear_color)
                .map_err(|err| anyhow::anyhow!("direct blur composite failed: {err:?}"))?;

            if !*swap_interval_configured {
                *swap_interval_configured = on_first_surface_bind(renderer);
            }
            if res.damage.is_some() {
                next_surface_bound = true;
            }
            let sync = res.sync;
            let damage = res.damage.map(|d| d.to_vec());
            drop(physical_fb);
            wait_sync_point(&sync, renderer, damage.is_some());
            damage
        };

        Ok(RenderPassOutcome {
            damage,
            render_elapsed,
            resolve_elapsed: resolve_start.elapsed(),
            completed_gpu_render_us,
            completed_gpu_resolve_us,
            surface_bound: next_surface_bound,
            swap_interval_configured: *swap_interval_configured,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn render_supersampled<F>(
        &mut self,
        backend: &mut WinitGraphicsBackend<GlesRenderer>,
        output: &Output,
        layout: &mut FlowLayout,
        policy: &OutputRenderPolicy,
        render_scale: i32,
        clear_color: [f32; 4],
        swap_interval_configured: &mut bool,
        blur_enabled: bool,
        blur_ignore_alpha: f32,
        on_first_surface_bind: &mut F,
    ) -> anyhow::Result<RenderPassOutcome>
    where
        F: FnMut(&GlesRenderer) -> bool,
    {
        let physical_size = backend.window_size();
        let target_size: Size<i32, BufferCoord> =
            (policy.render_target_size.w, policy.render_target_size.h).into();
        let target_phys: Size<i32, Physical> =
            (policy.render_target_size.w, policy.render_target_size.h).into();
        let has_layer_blur =
            blur_enabled && self.effects.is_some() && layout.has_blur_layer_surfaces(output);
        let has_win_blur =
            blur_enabled && self.effects.is_some() && layout.has_non_fullscreen_windows_on(output);
        let blur_active = has_layer_blur;

        let render_start = Instant::now();
        let mut completed_gpu_render_us = Vec::new();
        let mut completed_gpu_resolve_us = Vec::new();

        // Perform all offscreen scene composition BEFORE `backend.bind()` so no
        // surfaceless `eglMakeCurrent(NO_SURFACE)` happens between
        // `wl_egl_window_resize` (`backend.bind()`) and `eglSwapBuffers` (`submit()`).
        let (recreated, need_resolve) = {
            let renderer = backend.renderer();
            let recreate = self
                .offscreen
                .as_ref()
                .is_none_or(|t| t.size != target_size || t.render_scale != render_scale);
            if recreate {
                let (texture, offscreen_format) = match Offscreen::<GlesTexture>::create_buffer(
                    renderer,
                    Fourcc::Xbgr8888,
                    target_size,
                ) {
                    Ok(tex) => (tex, Fourcc::Xbgr8888),
                    Err(err) => {
                        warn!(
                            ?err,
                            "Xbgr8888 offscreen allocation failed; falling back to Abgr8888"
                        );
                        let tex = Offscreen::<GlesTexture>::create_buffer(
                            renderer,
                            Fourcc::Abgr8888,
                            target_size,
                        )
                        .map_err(|err| {
                            anyhow::anyhow!("failed to allocate supersampling texture: {err}")
                        })?;
                        (tex, Fourcc::Abgr8888)
                    }
                };

                configure_linear_clamp_texture(renderer, &texture)?;

                let render_buffer = TextureRenderBuffer::from_texture(
                    renderer,
                    texture.clone(),
                    1,
                    Transform::Normal,
                    Some(vec![Rectangle::from_size(target_size)]),
                );

                info!(
                    target_w = target_size.w,
                    target_h = target_size.h,
                    render_scale,
                    format = ?offscreen_format,
                    estimated_mb = policy.estimated_target_bytes / (1024 * 1024),
                    "Allocated Prism supersampling offscreen render target"
                );
                self.offscreen = Some(OffscreenSupersampleTarget {
                    texture,
                    render_buffer,
                    size: target_size,
                    render_scale,
                    is_opaque: offscreen_format == Fourcc::Xbgr8888,
                    damage_tracker: OutputDamageTracker::new(
                        target_phys,
                        Scale::from(f64::from(render_scale)),
                        Transform::Normal,
                    ),
                    has_drawn_frame: false,
                });
            }

            let super_scale = Scale::from(f64::from(render_scale));
            let logical_target_size = layout
                .output_geometry(output)
                .map(|g| g.size)
                .unwrap_or_else(|| {
                    physical_size
                        .to_f64()
                        .to_logical(Scale::from(policy.requested_scale))
                        .to_i32_round()
                });
            let _ = renderer.with_context(|gl| {
                let timers = self
                    .gpu_timers
                    .get_or_insert_with(|| GpuTimerPool::init_current(gl));
                timers.begin_render();
            });

            let elements: Vec<CompositeElement> = if has_win_blur {
                let wp_elements = layout.render_wallpaper_elements(renderer, output, super_scale);
                let (wp_tex_id, wp_damaged) = draw_direct_backdrop_target(
                    &mut self.wallpaper_backdrop,
                    renderer,
                    target_size,
                    target_phys,
                    super_scale,
                    &wp_elements,
                    clear_color,
                    "supersampling wallpaper backdrop",
                )?;
                if (wp_damaged
                    || !self
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_window_blur_for(target_phys)))
                    && let Some(ref mut effects) = self.effects
                {
                    effects
                        .update_window_blur(renderer, wp_tex_id, target_size, target_phys)
                        .map_err(|err| {
                            anyhow::anyhow!("supersampling window Kawase blur failed: {err:?}")
                        })?;
                }
                let base_elems = if has_layer_blur {
                    layout.render_window_layer_elements(
                        renderer,
                        output,
                        super_scale,
                        self.effects.as_ref(),
                        true,
                        blur_ignore_alpha,
                        target_phys,
                    )
                } else {
                    let mut above = layout.render_above_elements(
                        renderer,
                        output,
                        super_scale,
                        self.effects.as_ref(),
                        false,
                        blur_ignore_alpha,
                        target_phys,
                    );
                    above.extend(layout.render_window_layer_elements(
                        renderer,
                        output,
                        super_scale,
                        self.effects.as_ref(),
                        true,
                        blur_ignore_alpha,
                        target_phys,
                    ));
                    above
                };
                let mut combined: Vec<CompositeElement> =
                    base_elems.into_iter().map(CompositeElement::Flow).collect();
                let wp_backdrop = self
                    .wallpaper_backdrop
                    .as_ref()
                    .expect("wallpaper backdrop present");
                let src_rect =
                    Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
                let wp_elem = TextureRenderElement::from_texture_render_buffer(
                    (0.0, 0.0),
                    &wp_backdrop.render_buffer,
                    None,
                    Some(src_rect),
                    Some(logical_target_size),
                    Kind::Unspecified,
                );
                combined.push(CompositeElement::Backdrop(wp_elem));
                combined
            } else {
                self.wallpaper_backdrop = None;
                let flow_elems = if blur_active {
                    layout.render_below_elements(
                        renderer,
                        output,
                        super_scale,
                        self.effects.as_ref(),
                    )
                } else {
                    layout.render_elements(renderer, output, super_scale, self.effects.as_ref())
                };
                flow_elems.into_iter().map(CompositeElement::Flow).collect()
            };

            let offscreen = self
                .offscreen
                .as_mut()
                .expect("offscreen target initialized");
            let offscreen_age = usize::from(offscreen.has_drawn_frame);
            let mut offscreen_tex_id = offscreen.texture.tex_id();
            let mut offscreen_damaged = false;
            {
                let tracker = &mut offscreen.damage_tracker;
                let mut ctx = offscreen.render_buffer.render();
                ctx.draw::<_, anyhow::Error>(|tex| {
                    offscreen_tex_id = tex.tex_id();
                    let mut offscreen_fb = renderer.bind(tex).map_err(|err| {
                        anyhow::anyhow!("failed to bind supersampling texture: {err}")
                    })?;
                    let res = tracker
                        .render_output(
                            renderer,
                            &mut offscreen_fb,
                            offscreen_age,
                            &elements,
                            clear_color,
                        )
                        .map_err(|err| {
                            anyhow::anyhow!("supersampling render_output failed: {err:?}")
                        })?;
                    offscreen_damaged = res.damage.is_some();
                    let out_rects = res
                        .damage
                        .map(|rects| {
                            rects
                                .iter()
                                .map(|r| {
                                    Rectangle::new(
                                        (r.loc.x, r.loc.y).into(),
                                        (r.size.w, r.size.h).into(),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    drop(offscreen_fb);
                    wait_sync_point(&res.sync, renderer, offscreen_damaged);
                    Ok(out_rects)
                })?;
            }

            if blur_active
                && (offscreen_damaged
                    || !self
                        .effects
                        .as_ref()
                        .is_some_and(|e| e.has_valid_blur_for(physical_size)))
                && let Some(ref mut effects) = self.effects
            {
                effects
                    .update_blur(renderer, offscreen_tex_id, target_size, physical_size)
                    .map_err(|err| anyhow::anyhow!("supersampling Kawase blur failed: {err:?}"))?;
            }

            // Reset `GL_FRAMEBUFFER` back to `0` and unbind the surfaceless context
            // before `backend.bind()`, matching the clean transition into `render_direct`.
            let _ = renderer.with_context(|gl| unsafe {
                if let Some(ref mut timers) = self.gpu_timers {
                    timers.end_render();
                    let (r_samples, res_samples) = timers.drain_completed();
                    completed_gpu_render_us.extend(r_samples);
                    completed_gpu_resolve_us.extend(res_samples);
                }
                gl.BindFramebuffer(ffi::FRAMEBUFFER, 0);
            });
            if let Err(err) = renderer.egl_context().unbind() {
                warn!(
                    ?err,
                    "Failed to unbind surfaceless EGL context before resolve pass"
                );
            }
            let need_resolve = blur_active || offscreen_damaged || !offscreen.has_drawn_frame;
            (recreate, need_resolve)
        };

        let render_elapsed = render_start.elapsed();
        let resolve_start = Instant::now();

        let dst_rect = Rectangle::from_size(physical_size);
        let damage = if need_resolve && blur_active {
            let output_scale = Scale::from(policy.requested_scale);
            let logical_target_size = layout
                .output_geometry(output)
                .map(|g| g.size)
                .unwrap_or_else(|| {
                    physical_size
                        .to_f64()
                        .to_logical(output_scale)
                        .to_i32_round()
                });

            let above = layout.render_above_elements(
                backend.renderer(),
                output,
                output_scale,
                self.effects.as_ref(),
                true,
                blur_ignore_alpha,
                physical_size,
            );

            let offscreen = self
                .offscreen
                .as_mut()
                .expect("offscreen target initialized");
            let src_rect =
                Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
            let resolved_elem = TextureRenderElement::from_texture_render_buffer(
                (0.0, 0.0),
                &offscreen.render_buffer,
                None,
                Some(src_rect),
                Some(logical_target_size),
                Kind::Unspecified,
            );
            let mut composite: Vec<CompositeElement> =
                above.into_iter().map(CompositeElement::Flow).collect();
            composite.push(CompositeElement::Backdrop(resolved_elem));

            let (renderer, mut physical_fb) = backend
                .bind()
                .map_err(|err| anyhow::anyhow!("winit bind failed: {err:?}"))?;

            renderer
                .downscale_filter(TextureFilter::Linear)
                .map_err(|err| anyhow::anyhow!("failed to set downscale filter: {err}"))?;
            let _ = renderer.with_context(|gl| unsafe {
                if gl.DrawBuffers.is_loaded() {
                    let back = ffi::BACK;
                    gl.DrawBuffers(1, &back);
                }
                if gl.ReadBuffer.is_loaded() {
                    gl.ReadBuffer(ffi::BACK);
                }
                let timers = self
                    .gpu_timers
                    .get_or_insert_with(|| GpuTimerPool::init_current(gl));
                timers.begin_resolve();
            });

            let res = self
                .composite_damage_tracker
                .render_output(renderer, &mut physical_fb, 0, &composite, clear_color)
                .map_err(|err| anyhow::anyhow!("supersampled blur composite failed: {err:?}"))?;

            let _ = renderer.with_context(|gl| unsafe {
                if let Some(ref mut timers) = self.gpu_timers {
                    timers.end_resolve();
                    let (r_samples, res_samples) = timers.drain_completed();
                    completed_gpu_render_us.extend(r_samples);
                    completed_gpu_resolve_us.extend(res_samples);
                }
                if recreated {
                    let gl_err = gl.GetError();
                    if gl_err != ffi::NO_ERROR {
                        warn!(
                            gl_err = format_args!("0x{gl_err:x}"),
                            "GL error observed after initial Prism supersampling blur pass"
                        );
                    }
                }
            });
            offscreen.has_drawn_frame = true;
            if !*swap_interval_configured {
                *swap_interval_configured = on_first_surface_bind(renderer);
            }
            let sync = res.sync;
            let damage = res.damage.map(|d| d.to_vec());
            drop(physical_fb);
            wait_sync_point(&sync, renderer, damage.is_some());
            damage
        } else if need_resolve {
            let offscreen = self
                .offscreen
                .as_mut()
                .expect("offscreen target initialized");
            let (renderer, mut physical_fb) = backend
                .bind()
                .map_err(|err| anyhow::anyhow!("winit bind failed: {err:?}"))?;

            renderer
                .downscale_filter(TextureFilter::Linear)
                .map_err(|err| anyhow::anyhow!("failed to set downscale filter: {err}"))?;
            let mut frame = renderer
                .render(&mut physical_fb, physical_size, Transform::Flipped180)
                .map_err(|err| anyhow::anyhow!("failed to begin resolve frame: {err}"))?;

            // Surfaceless -> EGLSurface transitions on NVIDIA GLES 3.2 can leave
            // the default framebuffer's draw/read buffer at `GL_NONE`.
            let _ = frame.with_context(|gl| unsafe {
                if gl.DrawBuffers.is_loaded() {
                    let back = ffi::BACK;
                    gl.DrawBuffers(1, &back);
                }
                if gl.ReadBuffer.is_loaded() {
                    gl.ReadBuffer(ffi::BACK);
                }
                let timers = self
                    .gpu_timers
                    .get_or_insert_with(|| GpuTimerPool::init_current(gl));
                timers.begin_resolve();
            });

            if !offscreen.is_opaque {
                frame
                    .clear(Color32F::from(clear_color), &[dst_rect])
                    .map_err(|err| anyhow::anyhow!("resolve clear failed: {err}"))?;
            }

            let src_rect =
                Rectangle::from_size((target_size.w as f64, target_size.h as f64).into());
            Frame::render_texture_from_to(
                &mut frame,
                &offscreen.texture,
                src_rect,
                dst_rect,
                &[dst_rect],
                &[],
                Transform::Normal,
                1.0,
            )
            .map_err(|err| anyhow::anyhow!("resolve render_texture_from_to failed: {err}"))?;

            let _ = frame.with_context(|gl| unsafe {
                if let Some(ref mut timers) = self.gpu_timers {
                    timers.end_resolve();
                    let (r_samples, res_samples) = timers.drain_completed();
                    completed_gpu_render_us.extend(r_samples);
                    completed_gpu_resolve_us.extend(res_samples);
                }
                if recreated {
                    let gl_err = gl.GetError();
                    if gl_err != ffi::NO_ERROR {
                        warn!(
                            gl_err = format_args!("0x{gl_err:x}"),
                            "GL error observed after initial Prism supersampling resolve pass"
                        );
                    }
                }
            });

            let sync = frame
                .finish()
                .map_err(|err| anyhow::anyhow!("resolve frame finish failed: {err}"))?;
            drop(physical_fb);
            wait_sync_point(&sync, renderer, true);

            offscreen.has_drawn_frame = true;
            if !*swap_interval_configured {
                *swap_interval_configured = on_first_surface_bind(renderer);
            }

            Some(vec![dst_rect])
        } else {
            None
        };

        let resolve_elapsed = resolve_start.elapsed();

        Ok(RenderPassOutcome {
            damage,
            render_elapsed,
            resolve_elapsed,
            completed_gpu_render_us,
            completed_gpu_resolve_us,
            surface_bound: need_resolve,
            swap_interval_configured: *swap_interval_configured,
        })
    }
}

fn configure_linear_clamp_texture(
    renderer: &mut GlesRenderer,
    texture: &GlesTexture,
) -> anyhow::Result<()> {
    let tex_id = texture.tex_id();
    renderer
        .with_context(|gl| unsafe {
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
        })
        .map_err(|err| anyhow::anyhow!("failed to configure offscreen texture state: {err}"))
}
