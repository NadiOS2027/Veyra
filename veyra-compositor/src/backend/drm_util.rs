//! Pure-logic DRM/KMS mode selection, CRTC assignment, multi-output logical
//! layout helpers, capability reporting, and software cursor image construction.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Candidate DRM card discovered on the seat during startup enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmCardCandidate {
    pub dev_id: u64,
    pub path: PathBuf,
    pub has_connected_output: bool,
}

/// Select the best DRM card candidate for standalone KMS scanout.
///
/// Preference order:
/// 1. Primary GPU if it has at least one connected display.
/// 2. Any other GPU that has at least one connected display.
/// 3. Only when `allow_disconnected_fallback` is `true` (final startup attempt):
///    primary GPU, then first available candidate.
///
/// Returning `None` when `allow_disconnected_fallback` is `false` tells the startup
/// loop to wait and re-enumerate udev so slower dGPU drivers (e.g. `nouveau` or
/// `nvidia-drm` GSP firmware init) are not beaten by a headless iGPU.
pub fn choose_drm_card_candidate(
    candidates: &[DrmCardCandidate],
    primary: Option<&Path>,
    allow_disconnected_fallback: bool,
) -> Option<(PathBuf, u64)> {
    if let Some(primary_path) = primary
        && let Some(cand) = candidates
            .iter()
            .find(|c| c.path == primary_path && c.has_connected_output)
    {
        return Some((cand.path.clone(), cand.dev_id));
    }

    if let Some(cand) = candidates.iter().find(|c| c.has_connected_output) {
        return Some((cand.path.clone(), cand.dev_id));
    }

    if !allow_disconnected_fallback {
        return None;
    }

    if let Some(primary_path) = primary
        && let Some(cand) = candidates.iter().find(|c| c.path == primary_path)
    {
        return Some((cand.path.clone(), cand.dev_id));
    }

    candidates
        .first()
        .map(|cand| (cand.path.clone(), cand.dev_id))
}

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    utils::{Buffer as BufferCoord, Logical, Point, Size, Transform},
};

/// Candidate display mode extracted from a DRM connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrmModeCandidate {
    pub width: u16,
    pub height: u16,
    pub refresh_mhz: u32,
    pub preferred: bool,
}

/// Connector -> CRTC assignment planned prior to KMS output initialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorAssignment {
    pub connector_name: String,
    pub crtc_index: usize,
}

/// Reason a connected DRM connector was skipped during CRTC planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedConnector {
    pub connector_name: String,
    pub reason: &'static str,
}

/// Startup capability and policy report logged once the standalone DRM device is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmCapabilityReport {
    pub card_path: String,
    pub render_node: String,
    pub atomic_modesetting: bool,
    pub gl_renderer: String,
    pub dmabuf_formats: usize,
    pub cursor_size: (u32, u32),
    pub hw_cursor_enabled: bool,
    pub hw_cursor_planes: usize,
    pub cursor_mode: &'static str,
    pub scanout_policy: &'static str,
}

impl DrmCapabilityReport {
    /// Human-readable cursor mode label matching hardware capability & user flags.
    pub fn cursor_mode_label(atomic_modesetting: bool, hw_cursor_enabled: bool) -> &'static str {
        if atomic_modesetting && hw_cursor_enabled {
            "drm-hardware-cursor-plane-with-software-fallback"
        } else {
            "composited-software-element"
        }
    }
}

const MAX_VBLANK_SAMPLES: usize = 4096;

/// Maximum duration to wait for a pending DRM VBlank before resetting output buffers.
pub const DRM_VBLANK_WATCHDOG_TIMEOUT: Duration = Duration::from_millis(1000);
/// Minimum cooldown after a DRM render/flip error before retrying scanout.
pub const DRM_FLIP_ERROR_BACKOFF: Duration = Duration::from_millis(50);
/// Minimum interval between connector rescans when no active DRM surfaces exist.
pub const DRM_EMPTY_OUTPUT_RETRY_INTERVAL: Duration = Duration::from_millis(250);

/// Return `true` when `waiting_for_vblank` has exceeded [`DRM_VBLANK_WATCHDOG_TIMEOUT`].
pub fn is_vblank_watchdog_expired(
    waiting_for_vblank: bool,
    wait_started_at: Option<Instant>,
    now: Instant,
) -> bool {
    waiting_for_vblank
        && wait_started_at.is_some_and(|started| {
            now.saturating_duration_since(started) >= DRM_VBLANK_WATCHDOG_TIMEOUT
        })
}

/// Return `true` when no prior attempt is recorded or `min_interval` has elapsed since `last_attempt_at`.
pub fn is_retry_backoff_elapsed(
    last_attempt_at: Option<Instant>,
    min_interval: Duration,
    now: Instant,
) -> bool {
    last_attempt_at.is_none_or(|last| now.saturating_duration_since(last) >= min_interval)
}

/// Per-output runtime presentation, hardware cursor, and VBlank pacing telemetry.
#[derive(Debug, Default, Clone)]
pub struct DrmOutputTelemetry {
    pub hw_cursor_frames: u64,
    pub sw_cursor_frames: u64,
    pub cursor_only_frames: u64,
    pub direct_scanout_frames: u64,
    pub composited_frames: u64,
    pub vblank_intervals_us: Vec<u64>,
}

impl DrmOutputTelemetry {
    /// Record one non-zero VBlank-to-VBlank interval in microseconds (capped at 4096 samples).
    pub fn record_vblank_interval(&mut self, interval_us: u64) {
        if interval_us > 0 && self.vblank_intervals_us.len() < MAX_VBLANK_SAMPLES {
            self.vblank_intervals_us.push(interval_us);
        }
    }

    pub fn vblank_p50_us(&self) -> u64 {
        crate::prism::percentile_us(&self.vblank_intervals_us, 50.0)
    }

    pub fn vblank_p95_us(&self) -> u64 {
        crate::prism::percentile_us(&self.vblank_intervals_us, 95.0)
    }

    pub fn vblank_p99_us(&self) -> u64 {
        crate::prism::percentile_us(&self.vblank_intervals_us, 99.0)
    }
}

/// Compute DRM mode refresh rate in millihertz from panel timings.
pub fn calculate_refresh_mhz(clock_khz: u32, htotal: u16, vtotal: u16, vscan: u16) -> u32 {
    let denom = u64::from(htotal) * u64::from(vtotal) * u64::from(vscan.max(1));
    if clock_khz == 0 || denom == 0 {
        return 60_000;
    }
    let mhz = (u64::from(clock_khz) * 1_000_000) / denom;
    mhz.clamp(1, u64::from(u32::MAX)) as u32
}

/// Return `true` when an existing output's active `(width, height, refresh_mhz)` differs from the newly preferred mode.
pub fn drm_preferred_mode_changed(current: Option<(i32, i32, i32)>, next: (i32, i32, i32)) -> bool {
    current != Some(next)
}

/// Select the preferred display mode index, preferring firmware/EDID `preferred`
/// flags first and breaking ties by highest pixel area and refresh rate.
pub fn select_preferred_mode(modes: &[DrmModeCandidate]) -> Option<usize> {
    modes
        .iter()
        .enumerate()
        .max_by_key(|(_, mode)| {
            let area = u64::from(mode.width) * u64::from(mode.height);
            (mode.preferred, area, mode.refresh_mhz)
        })
        .map(|(idx, _)| idx)
}

/// Assign free CRTC indices deterministically to connected connectors.
///
/// Each tuple in `connectors` is `(connector_name, current_crtc_idx, compatible_crtc_indices)`.
pub fn plan_connector_crtcs(
    connectors: &[(String, Option<usize>, Vec<usize>)],
) -> (Vec<ConnectorAssignment>, Vec<SkippedConnector>) {
    let mut used_crtcs = HashSet::new();
    let mut assigned = Vec::new();
    let mut skipped = Vec::new();

    for (name, current_crtc, compatible) in connectors {
        if compatible.is_empty() {
            skipped.push(SkippedConnector {
                connector_name: name.clone(),
                reason: "no compatible CRTCs reported by encoder",
            });
            continue;
        }

        let preferred_free =
            current_crtc.filter(|crtc| compatible.contains(crtc) && !used_crtcs.contains(crtc));
        let chosen = preferred_free.or_else(|| {
            compatible
                .iter()
                .copied()
                .find(|crtc| !used_crtcs.contains(crtc))
        });

        match chosen {
            Some(crtc_index) => {
                used_crtcs.insert(crtc_index);
                assigned.push(ConnectorAssignment {
                    connector_name: name.clone(),
                    crtc_index,
                });
            }
            None => {
                skipped.push(SkippedConnector {
                    connector_name: name.clone(),
                    reason: "all compatible CRTCs are already assigned",
                });
            }
        }
    }

    (assigned, skipped)
}

/// Lay out connected outputs left-to-right in logical desktop space.
pub fn compute_horizontal_output_origins(
    logical_sizes: &[Size<i32, Logical>],
) -> Vec<Point<i32, Logical>> {
    let mut origins = Vec::with_capacity(logical_sizes.len());
    let mut x_cursor = 0_i32;
    for size in logical_sizes {
        origins.push(Point::from((x_cursor, 0)));
        x_cursor += size.w.max(1);
    }
    origins
}

/// KMS-compatible format used for the default compositor pointer cursor (`DrmFourcc::Argb8888`).
pub const DEFAULT_CURSOR_FORMAT: Fourcc = Fourcc::Argb8888;

/// Build an 18x18 high-contrast default arrow cursor (`Fourcc::Argb8888`)
/// for standalone DRM presentation when no client surface cursor is active.
pub fn build_default_cursor_buffer() -> MemoryRenderBuffer {
    const ROWS: [&str; 18] = [
        "XX................",
        "XWX...............",
        "XWWX..............",
        "XWWWX.............",
        "XWWWWX............",
        "XWWWWWX...........",
        "XWWWWWWX..........",
        "XWWWWWWWX.........",
        "XWWWWWWWWX........",
        "XWWWWWWWWWX.......",
        "XWWWWWWWWWWX......",
        "XWWWWWWXXXXXX.....",
        "XWWWXWWX..........",
        "XWWX.XWWX.........",
        "XWX..XWWX.........",
        "XX....XWWX........",
        "......XWWX........",
        ".......XX.........",
    ];

    let w = 18_i32;
    let h = 18_i32;
    // Little-endian Argb8888 byte order: [B, G, R, A].
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for row in ROWS {
        for ch in row.bytes() {
            match ch {
                b'W' => bgra.extend_from_slice(&[252, 250, 250, 255]),
                b'X' => bgra.extend_from_slice(&[28, 22, 18, 255]),
                _ => bgra.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }

    let size: Size<i32, BufferCoord> = (w, h).into();
    MemoryRenderBuffer::from_slice(
        &bgra,
        DEFAULT_CURSOR_FORMAT,
        size,
        1,
        Transform::Normal,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prism::{OutputRenderPolicy, PrismBudget, PrismMode, ScaleStrategy};

    #[test]
    fn calculate_refresh_mhz_matches_standard_timings() {
        // 1920x1080@60Hz CEA: 148.5 MHz / (2200 * 1125) = 60_000 mHz
        assert_eq!(calculate_refresh_mhz(148_500, 2200, 1125, 1), 60_000);
        // 3840x2160@120Hz CVT-RBv2 (~1065.0 MHz / (4000 * 2222) ~= 119_824 mHz)
        let r = calculate_refresh_mhz(1_065_000, 4000, 2222, 1);
        assert!((119_500..=120_500).contains(&r));
    }

    #[test]
    fn select_preferred_mode_prefers_native_flag_then_largest_fastest() {
        let modes = [
            DrmModeCandidate {
                width: 1920,
                height: 1080,
                refresh_mhz: 120_000,
                preferred: false,
            },
            DrmModeCandidate {
                width: 3840,
                height: 2160,
                refresh_mhz: 60_000,
                preferred: true,
            },
            DrmModeCandidate {
                width: 3840,
                height: 2160,
                refresh_mhz: 120_000,
                preferred: false,
            },
        ];
        assert_eq!(select_preferred_mode(&modes), Some(1));

        let no_preferred = [
            DrmModeCandidate {
                width: 2560,
                height: 1440,
                refresh_mhz: 144_000,
                preferred: false,
            },
            DrmModeCandidate {
                width: 3840,
                height: 2160,
                refresh_mhz: 120_000,
                preferred: false,
            },
        ];
        assert_eq!(select_preferred_mode(&no_preferred), Some(1));
    }

    #[test]
    fn plan_connector_crtcs_avoids_conflicts_and_skips_exhausted() {
        let input = vec![
            ("DP-1".to_string(), Some(1), vec![0, 1]),
            ("DP-2".to_string(), Some(1), vec![0, 1]),
            ("HDMI-A-1".to_string(), None, vec![0, 1]),
        ];
        let (assigned, skipped) = plan_connector_crtcs(&input);
        assert_eq!(
            assigned,
            vec![
                ConnectorAssignment {
                    connector_name: "DP-1".to_string(),
                    crtc_index: 1,
                },
                ConnectorAssignment {
                    connector_name: "DP-2".to_string(),
                    crtc_index: 0,
                },
            ]
        );
        assert_eq!(
            skipped,
            vec![SkippedConnector {
                connector_name: "HDMI-A-1".to_string(),
                reason: "all compatible CRTCs are already assigned",
            }]
        );
    }

    #[test]
    fn horizontal_output_origins_pack_mixed_dpi_displays() {
        let origins =
            compute_horizontal_output_origins(&[(2560, 1440).into(), (2560, 1440).into()]);
        assert_eq!(origins, vec![Point::from((0, 0)), Point::from((2560, 0))]);
    }

    #[test]
    fn default_cursor_buffer_uses_argb8888_for_kms_cursor_plane() {
        assert_eq!(DEFAULT_CURSOR_FORMAT, Fourcc::Argb8888);
        assert_eq!(
            DrmCapabilityReport::cursor_mode_label(true, true),
            "drm-hardware-cursor-plane-with-software-fallback"
        );
        assert_eq!(
            DrmCapabilityReport::cursor_mode_label(false, true),
            "composited-software-element"
        );
        let _buf = build_default_cursor_buffer();
    }

    #[test]
    fn drm_output_telemetry_computes_vblank_percentiles_and_caps_samples() {
        let mut telemetry = DrmOutputTelemetry::default();
        telemetry.record_vblank_interval(0);
        assert!(telemetry.vblank_intervals_us.is_empty());

        for _ in 0..95 {
            telemetry.record_vblank_interval(8_333);
        }
        for _ in 0..4 {
            telemetry.record_vblank_interval(12_500);
        }
        telemetry.record_vblank_interval(16_667);

        assert_eq!(telemetry.vblank_intervals_us.len(), 100);
        assert_eq!(telemetry.vblank_p50_us(), 8_333);
        assert_eq!(telemetry.vblank_p95_us(), 8_333);
        assert_eq!(telemetry.vblank_p99_us(), 12_500);

        for _ in 0..5_000 {
            telemetry.record_vblank_interval(8_333);
        }
        assert_eq!(telemetry.vblank_intervals_us.len(), MAX_VBLANK_SAMPLES);
    }

    #[test]
    fn drm_multi_output_prism_keeps_5k_native_and_4k_supersampled() {
        let budget = PrismBudget::default();
        let five_k =
            OutputRenderPolicy::resolve((5120, 2880).into(), 2.0, PrismMode::Auto, None, budget);
        let four_k =
            OutputRenderPolicy::resolve((3840, 2160).into(), 1.5, PrismMode::Auto, None, budget);

        assert_eq!(five_k.effective_strategy, ScaleStrategy::NativeInteger);
        assert_eq!(five_k.estimated_target_bytes, 0);
        assert_eq!(
            four_k.effective_strategy,
            ScaleStrategy::IntegerSupersampling { render_scale: 3 }
        );
        assert_eq!(four_k.render_target_size, (7680, 4320).into());
    }

    #[test]
    fn drm_vblank_watchdog_checks_waiting_flag_and_timeout() {
        let t0 = Instant::now();
        assert!(!is_vblank_watchdog_expired(
            false,
            Some(t0),
            t0 + DRM_VBLANK_WATCHDOG_TIMEOUT
        ));
        assert!(!is_vblank_watchdog_expired(
            true,
            None,
            t0 + DRM_VBLANK_WATCHDOG_TIMEOUT
        ));
        assert!(!is_vblank_watchdog_expired(
            true,
            Some(t0),
            t0 + DRM_VBLANK_WATCHDOG_TIMEOUT - Duration::from_millis(1)
        ));
        assert!(is_vblank_watchdog_expired(
            true,
            Some(t0),
            t0 + DRM_VBLANK_WATCHDOG_TIMEOUT
        ));
        assert!(is_vblank_watchdog_expired(
            true,
            Some(t0),
            t0 + DRM_VBLANK_WATCHDOG_TIMEOUT + Duration::from_millis(250)
        ));
    }

    #[test]
    fn drm_retry_backoff_respects_cooldown_interval() {
        let t0 = Instant::now();
        assert!(is_retry_backoff_elapsed(None, DRM_FLIP_ERROR_BACKOFF, t0));
        assert!(!is_retry_backoff_elapsed(
            Some(t0),
            DRM_FLIP_ERROR_BACKOFF,
            t0 + DRM_FLIP_ERROR_BACKOFF - Duration::from_millis(1)
        ));
        assert!(is_retry_backoff_elapsed(
            Some(t0),
            DRM_FLIP_ERROR_BACKOFF,
            t0 + DRM_FLIP_ERROR_BACKOFF
        ));
    }

    #[test]
    fn drm_preferred_mode_changed_detects_resolution_and_refresh_updates() {
        assert!(drm_preferred_mode_changed(None, (1600, 900, 60_000)));
        assert!(!drm_preferred_mode_changed(
            Some((1600, 900, 60_000)),
            (1600, 900, 60_000)
        ));
        assert!(drm_preferred_mode_changed(
            Some((960, 600, 60_000)),
            (1600, 900, 60_000)
        ));
        assert!(drm_preferred_mode_changed(
            Some((1600, 900, 60_000)),
            (1600, 900, 120_000)
        ));
    }

    #[test]
    fn choose_drm_card_prefers_connected_dgpu_over_disconnected_igpu() {
        let candidates = vec![
            DrmCardCandidate {
                dev_id: 57857,
                path: PathBuf::from("/dev/dri/card1"),
                has_connected_output: false,
            },
            DrmCardCandidate {
                dev_id: 57856,
                path: PathBuf::from("/dev/dri/card0"),
                has_connected_output: true,
            },
        ];
        assert_eq!(
            choose_drm_card_candidate(&candidates, Some(Path::new("/dev/dri/card1")), false),
            Some((PathBuf::from("/dev/dri/card0"), 57856))
        );
    }

    #[test]
    fn choose_drm_card_defers_disconnected_only_until_fallback_allowed() {
        let candidates = vec![DrmCardCandidate {
            dev_id: 57857,
            path: PathBuf::from("/dev/dri/card1"),
            has_connected_output: false,
        }];
        assert_eq!(
            choose_drm_card_candidate(&candidates, Some(Path::new("/dev/dri/card1")), false),
            None
        );
        assert_eq!(
            choose_drm_card_candidate(&candidates, Some(Path::new("/dev/dri/card1")), true),
            Some((PathBuf::from("/dev/dri/card1"), 57857))
        );
    }

    #[test]
    fn choose_drm_card_prefers_primary_when_multiple_gpus_connected() {
        let candidates = vec![
            DrmCardCandidate {
                dev_id: 57857,
                path: PathBuf::from("/dev/dri/card1"),
                has_connected_output: true,
            },
            DrmCardCandidate {
                dev_id: 57856,
                path: PathBuf::from("/dev/dri/card0"),
                has_connected_output: true,
            },
        ];
        assert_eq!(
            choose_drm_card_candidate(&candidates, Some(Path::new("/dev/dri/card0")), false),
            Some((PathBuf::from("/dev/dri/card0"), 57856))
        );
    }
}
