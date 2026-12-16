//! Prism adaptive HiDPI rendering policy and timing inside `veyra-compositor`.
//!
//! Phase 2 Milestone 2.1 implements:
//! - `NativeInteger` direct rendering when requested scale `S` is an integer
//!   (`R = S`, zero supersampling target/resolve overhead per ADR-011).
//! - `IntegerSupersampling { render_scale: R }` reference composition (`T = L * R`)
//!   followed by a filtered `2:1` (or `R/S`) resolve pass when fractional `S` fits
//!   within `PrismBudget`.
//! - `NativeFractional` direct fallback/baseline (`W x H`, zero offscreen target).

pub mod effects;
pub mod gpu_timer;
pub mod pipeline;

use std::time::Duration;

use smithay::{
    backend::renderer::{gles::GlesRenderer, sync::SyncPoint},
    output::Scale as OutputScale,
    utils::{Logical, Physical, Size},
};
use tracing::warn;

pub use effects::{
    CapturedTexture, ClosingSurfaceRenderElement, FrostedLayerRenderElement,
    FrostedRoundedSurfaceRenderElement, RoundedBorderRenderElement, RoundedSurfaceRenderElement,
    VeyraEffectPipeline, ensure_effects_initialized,
};
pub use gpu_timer::GpuTimerPool;
pub use pipeline::PrismPipeline;

/// Wait for an explicit synchronization fence [`SyncPoint`] up to 3 attempts
/// if interrupted by `EINTR`. Returns `true` when signaled (or fence-less).
pub fn wait_sync_point_only(sync: &SyncPoint) -> bool {
    if !sync.contains_fence() {
        return true;
    }
    for _attempt in 0..3 {
        if sync.wait().is_ok() {
            return true;
        }
    }
    warn!("SyncPoint wait remained interrupted after retries");
    false
}

/// Wait for GPU rendering represented by `sync` to finish before releasing
/// client buffer references (`InnerBuffer::drop()`). Falls back to
/// `glFinish()` if waiting is interrupted or if the backend produced
/// damage without an exportable EGL fence.
pub fn wait_sync_point(sync: &SyncPoint, renderer: &mut GlesRenderer, had_damage: bool) {
    if sync.contains_fence() {
        if !wait_sync_point_only(sync) {
            let _ = renderer.with_context(|gl| unsafe {
                gl.Finish();
            });
        }
    } else if had_damage {
        let _ = renderer.with_context(|gl| unsafe {
            gl.Finish();
        });
    }
}

/// User/session-requested Prism policy mode for an output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrismMode {
    /// Automatically prefer `NativeInteger` for integer scales, and bounded
    /// `IntegerSupersampling` (with `NativeFractional` fallback) for fractional scales.
    Auto,
    /// Force `NativeInteger` (fallback to `NativeFractional` if requested scale is non-integer).
    NativeInteger,
    /// Force direct `NativeFractional` rendering without an offscreen supersampling target.
    NativeFractional,
    /// Prefer `IntegerSupersampling` when requested scale is fractional (still bounded by `max_render_width`/`height`).
    Supersample,
}

/// Resource safety limits applied before allocating an offscreen supersampling target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrismBudget {
    pub max_render_width: i32,
    pub max_render_height: i32,
    /// Maximum `(R / S)^2` pixel-area multiplier allowed in `Auto` mode.
    /// Default `4.05` permits 4K @ 150% (`R=3`, `4.0x` area) while conservatively
    /// rejecting 125% (`R=5`, `16.0x` area) in `Auto` mode per ADR-006.
    pub max_area_ratio: f64,
}

impl Default for PrismBudget {
    fn default() -> Self {
        Self {
            max_render_width: 8192,
            max_render_height: 8192,
            max_area_ratio: 4.05,
        }
    }
}

/// Effective per-output HiDPI rendering strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleStrategy {
    /// Render directly at native integer scale (`R = S`, no supersampling resolve).
    NativeInteger,
    /// Render directly at physical output dimensions with fractional client scale.
    NativeFractional,
    /// Render scene at integer multiplier `render_scale` (`T = L * R`) and resolve to physical output.
    IntegerSupersampling { render_scale: i32 },
}

/// Recommend a UI scale factor from output pixel dimensions and EDID physical size (mm).
pub fn effective_physical_mm(connector_name: &str, physical_mm: (u32, u32)) -> (u32, u32) {
    if connector_name.starts_with("Virtual-") {
        (0, 0)
    } else {
        physical_mm
    }
}

/// Recommend a UI scale factor from output pixel dimensions and EDID physical size (mm).
pub fn recommend_scale(physical_size: Size<i32, Physical>, physical_mm: (u32, u32)) -> f64 {
    const STEPS: [f64; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];
    let w = physical_size.w.max(0) as f64;
    let h = physical_size.h.max(0) as f64;
    let (mm_w, mm_h) = physical_mm;

    if (120..=2500).contains(&mm_w) && (70..=1500).contains(&mm_h) && w > 0.0 && h > 0.0 {
        let diag_px = (w * w + h * h).sqrt();
        let diag_in =
            ((f64::from(mm_w) * f64::from(mm_w) + f64::from(mm_h) * f64::from(mm_h)).sqrt()) / 25.4;
        if diag_in > 1.0 {
            let dpi = diag_px / diag_in;
            let raw = (dpi / 110.0).clamp(1.0, 2.0);
            let mut best = STEPS[0];
            let mut best_dist = (raw - best).abs();
            for &candidate in &STEPS[1..] {
                let dist = (raw - candidate).abs();
                if dist < best_dist {
                    best = candidate;
                    best_dist = dist;
                }
            }
            return best;
        }
    }

    if physical_size.w >= 5120 || physical_size.h >= 2880 {
        2.0
    } else if physical_size.w >= 3840 || physical_size.h >= 2160 {
        1.5
    } else {
        1.0
    }
}

/// Effective rendering policy and geometry contract for a single output.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputRenderPolicy {
    pub physical_size: Size<i32, Physical>,
    pub requested_scale: f64,
    pub requested_mode: PrismMode,
    pub effective_strategy: ScaleStrategy,
    /// Scale reported to `wp_fractional_scale_v1` clients (`preferred_scale`).
    pub preferred_client_scale: f64,
    /// Scale reported to `wl_surface::preferred_buffer_scale` (`wl_compositor` v6).
    pub preferred_buffer_scale: i32,
    pub logical_size: Size<f64, Logical>,
    pub render_target_size: Size<i32, crate::coords::Render>,
    /// Estimated offscreen intermediate RGBA8 target bytes (`0` for direct paths).
    pub estimated_target_bytes: u64,
    pub fallback_reason: Option<String>,
}

impl OutputRenderPolicy {
    /// Resolve per-output rendering policy from physical dimensions, requested UI
    /// scale `S > 0`, requested mode, optional explicit `R`, and resource budget.
    pub fn resolve(
        physical_size: Size<i32, Physical>,
        requested_scale: f64,
        requested_mode: PrismMode,
        explicit_render_scale: Option<i32>,
        budget: PrismBudget,
    ) -> Self {
        let s = if requested_scale.is_finite() && requested_scale > 0.0 {
            requested_scale
        } else {
            1.0
        };
        let logical_size: Size<f64, Logical> =
            Size::from((physical_size.w as f64 / s, physical_size.h as f64 / s));
        let is_integer = (s - s.round()).abs() < 1e-4 && s >= 0.999;

        // ADR-011: Prefer native integer rendering whenever requested scale is an integer.
        if is_integer && matches!(requested_mode, PrismMode::Auto | PrismMode::NativeInteger) {
            let r = s.round().max(1.0) as i32;
            return Self {
                physical_size,
                requested_scale: s,
                requested_mode,
                effective_strategy: ScaleStrategy::NativeInteger,
                preferred_client_scale: f64::from(r),
                preferred_buffer_scale: r,
                logical_size,
                render_target_size: Size::from((physical_size.w, physical_size.h)),
                estimated_target_bytes: 0,
                fallback_reason: None,
            };
        }

        if matches!(requested_mode, PrismMode::NativeInteger) && !is_integer {
            return Self::direct_fractional(
                physical_size,
                logical_size,
                s,
                requested_mode,
                Some(format!(
                    "Requested scale {s:.3} is fractional; fell back from NativeInteger to NativeFractional"
                )),
            );
        }

        if matches!(requested_mode, PrismMode::NativeFractional) {
            return Self::direct_fractional(physical_size, logical_size, s, requested_mode, None);
        }

        // Candidate integer supersampling multiplier `R` for fractional `S` (or explicit Supersample).
        let candidate_r = explicit_render_scale
            .unwrap_or_else(|| select_candidate_render_scale(s))
            .max(1);
        let target_w = ((physical_size.w as f64) * f64::from(candidate_r) / s).round() as i32;
        let target_h = ((physical_size.h as f64) * f64::from(candidate_r) / s).round() as i32;
        let ratio = f64::from(candidate_r) / s;
        let area_ratio = ratio * ratio;

        if target_w <= 0 || target_h <= 0 {
            return Self::direct_fractional(
                physical_size,
                logical_size,
                s,
                requested_mode,
                Some("Invalid supersampling dimensions; fell back to NativeFractional".to_string()),
            );
        }

        if target_w > budget.max_render_width || target_h > budget.max_render_height {
            return Self::direct_fractional(
                physical_size,
                logical_size,
                s,
                requested_mode,
                Some(format!(
                    "Target {target_w}x{target_h} exceeds budget {}x{}",
                    budget.max_render_width, budget.max_render_height
                )),
            );
        }

        if matches!(requested_mode, PrismMode::Auto) && area_ratio > budget.max_area_ratio {
            return Self::direct_fractional(
                physical_size,
                logical_size,
                s,
                requested_mode,
                Some(format!(
                    "Area ratio {area_ratio:.2}x for R={candidate_r} at S={s:.2} exceeds auto budget {:.2}x",
                    budget.max_area_ratio
                )),
            );
        }

        let estimated_target_bytes = (target_w.max(0) as u64)
            .saturating_mul(target_h.max(0) as u64)
            .saturating_mul(4);

        Self {
            physical_size,
            requested_scale: s,
            requested_mode,
            effective_strategy: ScaleStrategy::IntegerSupersampling {
                render_scale: candidate_r,
            },
            preferred_client_scale: f64::from(candidate_r),
            preferred_buffer_scale: candidate_r,
            logical_size,
            render_target_size: Size::from((target_w, target_h)),
            estimated_target_bytes,
            fallback_reason: None,
        }
    }

    /// Resolve M1-compatible policy with default budget and `Auto` mode.
    pub fn resolve_m1(requested_scale: f64) -> Self {
        Self::resolve(
            (1280, 800).into(),
            requested_scale,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        )
    }

    /// Toggle between `Supersample` and `NativeFractional` for live A/B comparison
    /// on outputs with a fractional requested scale.
    pub fn toggle_fractional_ab(
        &self,
        physical_size: Size<i32, Physical>,
        budget: PrismBudget,
    ) -> Option<Self> {
        let is_integer = (self.requested_scale - self.requested_scale.round()).abs() < 1e-4
            && self.requested_scale >= 0.999;
        if is_integer {
            return None;
        }
        let next_mode = match self.effective_strategy {
            ScaleStrategy::IntegerSupersampling { .. } => PrismMode::NativeFractional,
            ScaleStrategy::NativeFractional | ScaleStrategy::NativeInteger => {
                PrismMode::Supersample
            }
        };
        Some(Self::resolve(
            physical_size,
            self.requested_scale,
            next_mode,
            None,
            budget,
        ))
    }

    /// Construct a `NativeFractional` direct policy (`W x H`, zero offscreen allocation).
    pub fn direct_fractional(
        physical_size: Size<i32, Physical>,
        logical_size: Size<f64, Logical>,
        requested_scale: f64,
        requested_mode: PrismMode,
        fallback_reason: Option<String>,
    ) -> Self {
        Self {
            physical_size,
            requested_scale,
            requested_mode,
            effective_strategy: ScaleStrategy::NativeFractional,
            preferred_client_scale: requested_scale,
            preferred_buffer_scale: requested_scale.ceil().max(1.0) as i32,
            logical_size,
            render_target_size: Size::from((physical_size.w, physical_size.h)),
            estimated_target_bytes: 0,
            fallback_reason,
        }
    }

    /// Integer scene multiplier `R` for `OutputGeometry`.
    pub fn render_scale(&self) -> i32 {
        match self.effective_strategy {
            ScaleStrategy::NativeInteger => self.requested_scale.round().max(1.0) as i32,
            ScaleStrategy::NativeFractional => 1,
            ScaleStrategy::IntegerSupersampling { render_scale } => render_scale.max(1),
        }
    }

    /// Client-facing `wl_output::mode` dimensions (always the real physical display size).
    pub fn client_output_mode_size(&self) -> Size<i32, Physical> {
        self.physical_size
    }

    /// Client-facing `wl_output::scale` matching the real physical display.
    pub fn client_output_scale(&self) -> OutputScale {
        match self.effective_strategy {
            ScaleStrategy::NativeInteger => {
                OutputScale::Integer(self.requested_scale.round().max(1.0) as i32)
            }
            ScaleStrategy::NativeFractional | ScaleStrategy::IntegerSupersampling { .. } => {
                OutputScale::Fractional(self.requested_scale)
            }
        }
    }
}

fn select_candidate_render_scale(scale: f64) -> i32 {
    for q in [1_i32, 2, 3, 4] {
        let scaled = scale * f64::from(q);
        if (scaled - scaled.round()).abs() < 1e-3 {
            return (scaled.round() as i32).max(1);
        }
    }
    (scale * 2.0).round().max(2.0) as i32
}

const MAX_TIMING_SAMPLES: usize = 100_000;

/// Compute a sorted nearest-rank percentile (e.g. `50.0`, `95.0`, `99.0`) in microseconds.
pub fn percentile_us(samples: &[u64], percentile: f64) -> u64 {
    if samples.is_empty() {
        return 0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let clamped = percentile.clamp(0.0, 100.0);
    if clamped == 0.0 {
        return sorted[0];
    }
    let rank = ((clamped / 100.0) * sorted.len() as f64).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[idx]
}

fn push_capped_sample(samples: &mut Vec<u64>, value: u64) {
    if samples.len() < MAX_TIMING_SAMPLES {
        samples.push(value);
    }
}

fn avg_of(samples: &[u64]) -> u64 {
    if samples.is_empty() {
        0
    } else {
        let sum: u128 = samples.iter().copied().map(u128::from).sum();
        (sum / samples.len() as u128) as u64
    }
}

/// CPU and GPU timing distribution samples for one Prism strategy bucket.
#[derive(Debug, Default, Clone)]
pub struct TimingBucket {
    pub frame_count: u64,
    pub render_us_samples: Vec<u64>,
    pub resolve_us_samples: Vec<u64>,
    pub submit_us_samples: Vec<u64>,
    pub gpu_render_us_samples: Vec<u64>,
    pub gpu_resolve_us_samples: Vec<u64>,
    pub max_render_us: u64,
    pub max_resolve_us: u64,
    pub max_submit_us: u64,
    pub max_gpu_render_us: u64,
    pub max_gpu_resolve_us: u64,
}

impl TimingBucket {
    fn record_frame(
        &mut self,
        render_us: u64,
        resolve_us: u64,
        submit_us: u64,
        gpu_render_us: &[u64],
        gpu_resolve_us: &[u64],
    ) {
        self.frame_count += 1;

        self.max_render_us = self.max_render_us.max(render_us);
        push_capped_sample(&mut self.render_us_samples, render_us);

        self.max_resolve_us = self.max_resolve_us.max(resolve_us);
        push_capped_sample(&mut self.resolve_us_samples, resolve_us);

        self.max_submit_us = self.max_submit_us.max(submit_us);
        push_capped_sample(&mut self.submit_us_samples, submit_us);

        for &sample in gpu_render_us {
            self.max_gpu_render_us = self.max_gpu_render_us.max(sample);
            push_capped_sample(&mut self.gpu_render_us_samples, sample);
        }
        for &sample in gpu_resolve_us {
            self.max_gpu_resolve_us = self.max_gpu_resolve_us.max(sample);
            push_capped_sample(&mut self.gpu_resolve_us_samples, sample);
        }
    }

    pub fn avg_render_us(&self) -> u64 {
        avg_of(&self.render_us_samples)
    }

    pub fn p50_render_us(&self) -> u64 {
        percentile_us(&self.render_us_samples, 50.0)
    }

    pub fn p95_render_us(&self) -> u64 {
        percentile_us(&self.render_us_samples, 95.0)
    }

    pub fn p99_render_us(&self) -> u64 {
        percentile_us(&self.render_us_samples, 99.0)
    }

    pub fn avg_resolve_us(&self) -> u64 {
        avg_of(&self.resolve_us_samples)
    }

    pub fn p50_resolve_us(&self) -> u64 {
        percentile_us(&self.resolve_us_samples, 50.0)
    }

    pub fn p95_resolve_us(&self) -> u64 {
        percentile_us(&self.resolve_us_samples, 95.0)
    }

    pub fn p99_resolve_us(&self) -> u64 {
        percentile_us(&self.resolve_us_samples, 99.0)
    }

    pub fn avg_submit_us(&self) -> u64 {
        avg_of(&self.submit_us_samples)
    }

    pub fn p50_submit_us(&self) -> u64 {
        percentile_us(&self.submit_us_samples, 50.0)
    }

    pub fn p95_submit_us(&self) -> u64 {
        percentile_us(&self.submit_us_samples, 95.0)
    }

    pub fn p99_submit_us(&self) -> u64 {
        percentile_us(&self.submit_us_samples, 99.0)
    }

    pub fn avg_gpu_render_us(&self) -> u64 {
        avg_of(&self.gpu_render_us_samples)
    }

    pub fn p50_gpu_render_us(&self) -> u64 {
        percentile_us(&self.gpu_render_us_samples, 50.0)
    }

    pub fn p95_gpu_render_us(&self) -> u64 {
        percentile_us(&self.gpu_render_us_samples, 95.0)
    }

    pub fn p99_gpu_render_us(&self) -> u64 {
        percentile_us(&self.gpu_render_us_samples, 99.0)
    }

    pub fn avg_gpu_resolve_us(&self) -> u64 {
        avg_of(&self.gpu_resolve_us_samples)
    }

    pub fn p50_gpu_resolve_us(&self) -> u64 {
        percentile_us(&self.gpu_resolve_us_samples, 50.0)
    }

    pub fn p95_gpu_resolve_us(&self) -> u64 {
        percentile_us(&self.gpu_resolve_us_samples, 95.0)
    }

    pub fn p99_gpu_resolve_us(&self) -> u64 {
        percentile_us(&self.gpu_resolve_us_samples, 99.0)
    }
}

/// Per-frame scene render, Prism resolve, and host submit timing accumulator.
#[derive(Debug, Default, Clone)]
pub struct FrameTimingStats {
    pub frame_count: u64,
    pub last_render_us: u64,
    pub max_render_us: u64,
    pub total_render_us: u128,
    pub last_resolve_us: u64,
    pub max_resolve_us: u64,
    pub total_resolve_us: u128,
    pub last_submit_us: u64,
    pub max_submit_us: u64,
    pub total_submit_us: u128,
    strategies: Vec<(ScaleStrategy, u64, TimingBucket)>,
}

impl FrameTimingStats {
    /// Record one frame's scene composition (`render_elapsed`), Prism resolve
    /// downscale pass (`resolve_elapsed`), and host swap wait (`submit_elapsed`).
    pub fn record(
        &mut self,
        render_elapsed: Duration,
        resolve_elapsed: Duration,
        submit_elapsed: Duration,
    ) {
        let render_us = render_elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
        let resolve_us = resolve_elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
        let submit_us = submit_elapsed.as_micros().min(u128::from(u64::MAX)) as u64;

        self.frame_count += 1;

        self.last_render_us = render_us;
        self.max_render_us = self.max_render_us.max(render_us);
        self.total_render_us += u128::from(render_us);

        self.last_resolve_us = resolve_us;
        self.max_resolve_us = self.max_resolve_us.max(resolve_us);
        self.total_resolve_us += u128::from(resolve_us);

        self.last_submit_us = submit_us;
        self.max_submit_us = self.max_submit_us.max(submit_us);
        self.total_submit_us += u128::from(submit_us);
    }

    /// Record one frame into both overall accumulators and the per-strategy A/B
    /// benchmark bucket (including any newly completed GPU timer query samples).
    #[allow(clippy::too_many_arguments)]
    pub fn record_for_strategy(
        &mut self,
        strategy: ScaleStrategy,
        offscreen_bytes: u64,
        render_elapsed: Duration,
        resolve_elapsed: Duration,
        submit_elapsed: Duration,
        gpu_render_us: &[u64],
        gpu_resolve_us: &[u64],
    ) {
        self.record(render_elapsed, resolve_elapsed, submit_elapsed);

        let render_us = render_elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
        let resolve_us = resolve_elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
        let submit_us = submit_elapsed.as_micros().min(u128::from(u64::MAX)) as u64;

        if let Some((_, max_bytes, bucket)) = self
            .strategies
            .iter_mut()
            .find(|(existing, _, _)| *existing == strategy)
        {
            *max_bytes = (*max_bytes).max(offscreen_bytes);
            bucket.record_frame(
                render_us,
                resolve_us,
                submit_us,
                gpu_render_us,
                gpu_resolve_us,
            );
        } else {
            let mut bucket = TimingBucket::default();
            bucket.record_frame(
                render_us,
                resolve_us,
                submit_us,
                gpu_render_us,
                gpu_resolve_us,
            );
            self.strategies.push((strategy, offscreen_bytes, bucket));
        }
    }

    /// Per-strategy timing buckets in order of first observation during the session.
    pub fn strategy_summaries(&self) -> &[(ScaleStrategy, u64, TimingBucket)] {
        &self.strategies
    }

    /// Average scene render duration in microseconds, or `0` if no frames recorded.
    pub fn avg_render_us(&self) -> u64 {
        if self.frame_count == 0 {
            0
        } else {
            (self.total_render_us / u128::from(self.frame_count)) as u64
        }
    }

    /// Average Prism resolve duration in microseconds, or `0` if no frames recorded.
    pub fn avg_resolve_us(&self) -> u64 {
        if self.frame_count == 0 {
            0
        } else {
            (self.total_resolve_us / u128::from(self.frame_count)) as u64
        }
    }

    /// Average submit/presentation wait duration in microseconds, or `0` if no frames recorded.
    pub fn avg_submit_us(&self) -> u64 {
        if self.frame_count == 0 {
            0
        } else {
            (self.total_submit_us / u128::from(self.frame_count)) as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_k_200_percent_uses_native_integer_without_supersampling() {
        // ADR-011: 5120x2880 @ 200% -> logical 2560x1440, native target 5120x2880, zero resolve target
        let policy = OutputRenderPolicy::resolve(
            (5120, 2880).into(),
            2.0,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        assert_eq!(policy.effective_strategy, ScaleStrategy::NativeInteger);
        assert_eq!(policy.logical_size, Size::from((2560.0, 1440.0)));
        assert_eq!(policy.render_target_size, Size::from((5120, 2880)));
        assert_eq!(policy.preferred_client_scale, 2.0);
        assert_eq!(policy.preferred_buffer_scale, 2);
        assert_eq!(policy.estimated_target_bytes, 0);
        assert_eq!(policy.fallback_reason, None);
    }

    #[test]
    fn four_k_150_percent_auto_selects_8k_supersampling_reference() {
        // PLAN.md §6 & ADR-006: 3840x2160 @ 150% -> R=3, logical 2560x1440, target 7680x4320
        let policy = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            1.5,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        assert_eq!(
            policy.effective_strategy,
            ScaleStrategy::IntegerSupersampling { render_scale: 3 }
        );
        assert_eq!(policy.logical_size, Size::from((2560.0, 1440.0)));
        assert_eq!(policy.render_target_size, Size::from((7680, 4320)));
        assert_eq!(policy.preferred_client_scale, 3.0);
        assert_eq!(policy.preferred_buffer_scale, 3);
        assert_eq!(policy.estimated_target_bytes, 7680 * 4320 * 4);
        assert_eq!(policy.fallback_reason, None);
    }

    #[test]
    fn four_k_125_percent_auto_falls_back_conservatively_to_native_fractional() {
        // ADR-006: 125% (5/4) with R=5 gives 16x area ratio -> exceeds auto budget -> fallback
        let policy = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            1.25,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        assert_eq!(policy.effective_strategy, ScaleStrategy::NativeFractional);
        assert_eq!(policy.render_target_size, Size::from((3840, 2160)));
        assert_eq!(policy.preferred_client_scale, 1.25);
        assert_eq!(policy.preferred_buffer_scale, 2);
        assert_eq!(policy.estimated_target_bytes, 0);
        assert!(policy.fallback_reason.is_some());
    }

    #[test]
    fn mixed_outputs_do_not_promote_5k_to_8k() {
        let budget = PrismBudget::default();
        let out_5k =
            OutputRenderPolicy::resolve((5120, 2880).into(), 2.0, PrismMode::Auto, None, budget);
        let out_4k =
            OutputRenderPolicy::resolve((3840, 2160).into(), 1.5, PrismMode::Auto, None, budget);

        assert_eq!(out_5k.effective_strategy, ScaleStrategy::NativeInteger);
        assert_eq!(out_5k.render_target_size, Size::from((5120, 2880)));
        assert_eq!(
            out_4k.effective_strategy,
            ScaleStrategy::IntegerSupersampling { render_scale: 3 }
        );
        assert_eq!(out_4k.render_target_size, Size::from((7680, 4320)));
    }

    #[test]
    fn native_fractional_baseline_keeps_direct_target() {
        let policy = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            1.5,
            PrismMode::NativeFractional,
            None,
            PrismBudget::default(),
        );
        assert_eq!(policy.effective_strategy, ScaleStrategy::NativeFractional);
        assert_eq!(policy.preferred_client_scale, 1.5);
        assert_eq!(policy.preferred_buffer_scale, 2);
        assert_eq!(policy.estimated_target_bytes, 0);
    }

    #[test]
    fn frame_timing_tracks_render_resolve_and_submit_independently() {
        let mut stats = FrameTimingStats::default();
        stats.record(
            Duration::from_micros(500),
            Duration::from_micros(250),
            Duration::from_micros(8_000),
        );
        stats.record(
            Duration::from_micros(1_500),
            Duration::from_micros(750),
            Duration::from_micros(16_000),
        );

        assert_eq!(stats.frame_count, 2);
        assert_eq!(stats.last_render_us, 1_500);
        assert_eq!(stats.max_render_us, 1_500);
        assert_eq!(stats.avg_render_us(), 1_000);

        assert_eq!(stats.last_resolve_us, 750);
        assert_eq!(stats.max_resolve_us, 750);
        assert_eq!(stats.avg_resolve_us(), 500);

        assert_eq!(stats.last_submit_us, 16_000);
        assert_eq!(stats.max_submit_us, 16_000);
        assert_eq!(stats.avg_submit_us(), 12_000);
    }

    #[test]
    fn percentile_us_computes_empty_single_and_hundred_samples() {
        assert_eq!(percentile_us(&[], 50.0), 0);
        assert_eq!(percentile_us(&[], 99.0), 0);
        assert_eq!(percentile_us(&[42], 50.0), 42);
        assert_eq!(percentile_us(&[42], 95.0), 42);

        let mut reversed: Vec<u64> = (1..=100).rev().collect();
        assert_eq!(percentile_us(&reversed, 50.0), 50);
        assert_eq!(percentile_us(&reversed, 95.0), 95);
        assert_eq!(percentile_us(&reversed, 99.0), 99);
        reversed[0] = 500;
        assert_eq!(percentile_us(&reversed, 99.0), 99);
    }

    #[test]
    fn frame_timing_records_per_strategy_cpu_and_gpu_buckets() {
        let mut stats = FrameTimingStats::default();
        let supersample = ScaleStrategy::IntegerSupersampling { render_scale: 3 };

        stats.record_for_strategy(
            supersample,
            106 * 1024 * 1024,
            Duration::from_micros(900),
            Duration::from_micros(300),
            Duration::from_micros(500),
            &[1_200],
            &[400],
        );
        stats.record_for_strategy(
            supersample,
            106 * 1024 * 1024,
            Duration::from_micros(1_100),
            Duration::from_micros(500),
            Duration::from_micros(700),
            &[1_600],
            &[600],
        );
        stats.record_for_strategy(
            ScaleStrategy::NativeFractional,
            0,
            Duration::from_micros(250),
            Duration::ZERO,
            Duration::from_micros(200),
            &[300],
            &[],
        );

        assert_eq!(stats.frame_count, 3);
        let summaries = stats.strategy_summaries();
        assert_eq!(summaries.len(), 2);

        assert_eq!(summaries[0].0, supersample);
        assert_eq!(summaries[0].1, 106 * 1024 * 1024);
        assert_eq!(summaries[0].2.frame_count, 2);
        assert_eq!(summaries[0].2.avg_render_us(), 1_000);
        assert_eq!(summaries[0].2.p50_render_us(), 900);
        assert_eq!(summaries[0].2.p95_render_us(), 1_100);
        assert_eq!(summaries[0].2.avg_gpu_render_us(), 1_400);
        assert_eq!(summaries[0].2.p95_gpu_resolve_us(), 600);

        assert_eq!(summaries[1].0, ScaleStrategy::NativeFractional);
        assert_eq!(summaries[1].1, 0);
        assert_eq!(summaries[1].2.frame_count, 1);
        assert_eq!(summaries[1].2.p99_render_us(), 250);
        assert_eq!(summaries[1].2.avg_gpu_render_us(), 300);
        assert_eq!(summaries[1].2.gpu_resolve_us_samples.len(), 0);
    }

    #[test]
    fn recommend_scale_matches_physical_dpi_and_resolution_fallbacks() {
        // 27" 4K (3840x2160, 597x336 mm -> ~163 DPI -> 1.5)
        let scale_4k27 = recommend_scale((3840, 2160).into(), (597, 336));
        assert_eq!(scale_4k27, 1.5);
        let policy_4k27 = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            scale_4k27,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        assert_eq!(
            policy_4k27.effective_strategy,
            ScaleStrategy::IntegerSupersampling { render_scale: 3 }
        );

        // 27" 5K -> 2.0 NativeInteger
        assert_eq!(recommend_scale((5120, 2880).into(), (597, 336)), 2.0);
        // 27" 1440p -> 1.0
        assert_eq!(recommend_scale((2560, 1440).into(), (597, 336)), 1.0);
        // 24" 1080p -> 1.0
        assert_eq!(recommend_scale((1920, 1080).into(), (527, 296)), 1.0);
        // 15.6" 1080p laptop -> 1.25
        assert_eq!(recommend_scale((1920, 1080).into(), (344, 193)), 1.25);
        // 14" 2.8K laptop -> 2.0
        assert_eq!(recommend_scale((2880, 1800).into(), (302, 189)), 2.0);

        // Missing EDID fallbacks (e.g. QEMU/headless)
        assert_eq!(recommend_scale((1280, 800).into(), (0, 0)), 1.0);
        assert_eq!(recommend_scale((3840, 2160).into(), (0, 0)), 1.5);
        assert_eq!(recommend_scale((5120, 2880).into(), (0, 0)), 2.0);
        assert_eq!(effective_physical_mm("Virtual-1", (970, 540)), (0, 0));
        assert_eq!(effective_physical_mm("DP-1", (597, 336)), (597, 336));
    }

    #[derive(Debug)]
    struct MockFence {
        calls: std::sync::atomic::AtomicUsize,
        succeed_on_call: Option<usize>,
    }

    impl smithay::backend::renderer::sync::Fence for MockFence {
        fn is_signaled(&self) -> bool {
            false
        }

        fn wait(&self) -> Result<(), smithay::backend::renderer::sync::Interrupted> {
            let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            if self.succeed_on_call == Some(call) {
                Ok(())
            } else {
                Err(smithay::backend::renderer::sync::Interrupted)
            }
        }

        fn is_exportable(&self) -> bool {
            false
        }

        fn export(&self) -> Option<std::os::unix::io::OwnedFd> {
            None
        }
    }

    #[test]
    fn wait_sync_point_only_handles_signaled_and_interrupted_fences() {
        assert!(wait_sync_point_only(&SyncPoint::signaled()));

        let retry_fence = std::sync::Arc::new(MockFence {
            calls: std::sync::atomic::AtomicUsize::new(0),
            succeed_on_call: Some(3),
        });
        let retry_sync = SyncPoint::from(MockFenceProxy(retry_fence.clone()));
        assert!(wait_sync_point_only(&retry_sync));
        assert_eq!(
            retry_fence.calls.load(std::sync::atomic::Ordering::SeqCst),
            3
        );

        let failing_fence = std::sync::Arc::new(MockFence {
            calls: std::sync::atomic::AtomicUsize::new(0),
            succeed_on_call: None,
        });
        let failing_sync = SyncPoint::from(MockFenceProxy(failing_fence.clone()));
        assert!(!wait_sync_point_only(&failing_sync));
        assert_eq!(
            failing_fence
                .calls
                .load(std::sync::atomic::Ordering::SeqCst),
            3
        );
    }

    #[test]
    fn client_output_mode_and_scale_match_strategy_consistently() {
        let auto_r3 = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            1.5,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        assert_eq!(auto_r3.physical_size, (3840, 2160).into());
        assert_eq!(auto_r3.client_output_mode_size(), (3840, 2160).into());
        assert!(matches!(
            auto_r3.client_output_scale(),
            OutputScale::Fractional(s) if (s - 1.5).abs() < 1e-4
        ));

        let super_r2 = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            1.5,
            PrismMode::Supersample,
            Some(2),
            PrismBudget::default(),
        );
        assert_eq!(super_r2.physical_size, (3840, 2160).into());
        assert_eq!(super_r2.client_output_mode_size(), (3840, 2160).into());
        assert!(matches!(
            super_r2.client_output_scale(),
            OutputScale::Fractional(s) if (s - 1.5).abs() < 1e-4
        ));

        let frac = OutputRenderPolicy::resolve(
            (3840, 2160).into(),
            1.5,
            PrismMode::NativeFractional,
            None,
            PrismBudget::default(),
        );
        assert_eq!(frac.physical_size, (3840, 2160).into());
        assert_eq!(frac.client_output_mode_size(), (3840, 2160).into());
        assert!(matches!(
            frac.client_output_scale(),
            OutputScale::Fractional(s) if (s - 1.5).abs() < 1e-4
        ));

        let five_k = OutputRenderPolicy::resolve(
            (5120, 2880).into(),
            2.0,
            PrismMode::Auto,
            None,
            PrismBudget::default(),
        );
        assert_eq!(five_k.physical_size, (5120, 2880).into());
        assert_eq!(five_k.client_output_mode_size(), (5120, 2880).into());
        assert!(matches!(
            five_k.client_output_scale(),
            OutputScale::Integer(2)
        ));
    }

    #[derive(Debug)]
    struct MockFenceProxy(std::sync::Arc<MockFence>);

    impl smithay::backend::renderer::sync::Fence for MockFenceProxy {
        fn is_signaled(&self) -> bool {
            self.0.is_signaled()
        }

        fn wait(&self) -> Result<(), smithay::backend::renderer::sync::Interrupted> {
            self.0.wait()
        }

        fn is_exportable(&self) -> bool {
            self.0.is_exportable()
        }

        fn export(&self) -> Option<std::os::unix::io::OwnedFd> {
            self.0.export()
        }
    }
}
