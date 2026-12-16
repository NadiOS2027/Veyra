//! Compositor-side XCursor theme discovery, nominal-size selection, and render buffer cache.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use smithay::{
    backend::renderer::element::memory::MemoryRenderBuffer,
    input::pointer::CursorIcon,
    utils::{Buffer as BufferCoord, Logical, Point, Size, Transform},
};
use tracing::debug;

use crate::backend::drm_util::{DEFAULT_CURSOR_FORMAT, build_default_cursor_buffer};

/// Resolved cursor bitmap, source buffer dimensions, target logical size, and hotspot.
#[derive(Clone)]
pub struct ResolvedCursor {
    pub buffer: MemoryRenderBuffer,
    pub buffer_size: Size<i32, Logical>,
    pub logical_size: Size<i32, Logical>,
    pub hotspot: Point<f64, Logical>,
}

/// Decoded cursor image metadata + pixel buffer selected for a target physical size.
struct DecodedCursor {
    buffer: MemoryRenderBuffer,
    buffer_size: Size<i32, Logical>,
    logical_size: Size<i32, Logical>,
    hotspot: Point<f64, Logical>,
}

/// Cache mapping `(CursorIcon, target_physical_px)` to ready-to-submit `MemoryRenderBuffer`s.
pub struct CursorThemeCache {
    theme_name: String,
    logical_size: u32,
    generation: u64,
    search_dirs: Vec<PathBuf>,
    entries: HashMap<(CursorIcon, u32), ResolvedCursor>,
    fallback: MemoryRenderBuffer,
}

impl CursorThemeCache {
    /// Construct a new cursor cache with explicit `search_dirs` (or system defaults when empty).
    pub fn with_search_dirs(
        theme_name: impl Into<String>,
        logical_size: u32,
        search_dirs: Vec<PathBuf>,
    ) -> Self {
        let search_dirs = if search_dirs.is_empty() {
            default_icon_search_dirs()
        } else {
            search_dirs
        };
        Self {
            theme_name: theme_name.into(),
            logical_size: logical_size.clamp(12, 128),
            generation: 0,
            search_dirs,
            entries: HashMap::new(),
            fallback: build_default_cursor_buffer(),
        }
    }

    /// Construct a cache discovering XCursor themes from environment and system icon directories.
    pub fn new(theme_name: impl Into<String>, logical_size: u32) -> Self {
        Self::with_search_dirs(theme_name, logical_size, Vec::new())
    }

    /// Synchronize active theme name, logical cursor size, and generation counter, clearing stale entries.
    pub fn sync_config(&mut self, theme_name: &str, logical_size: u32, generation: u64) {
        let clamped = logical_size.clamp(12, 128);
        if self.theme_name != theme_name
            || self.logical_size != clamped
            || self.generation != generation
        {
            debug!(
                prev_theme = %self.theme_name,
                next_theme = %theme_name,
                prev_size = self.logical_size,
                next_size = clamped,
                "Updating compositor cursor theme cache"
            );
            self.theme_name = theme_name.to_string();
            self.logical_size = clamped;
            self.generation = generation;
            self.entries.clear();
        }
    }

    /// Resolve a cursor icon for an output at `output_scale`.
    pub fn resolve(&mut self, icon: CursorIcon, output_scale: f64) -> &ResolvedCursor {
        let safe_scale = if output_scale.is_finite() && output_scale > 0.0 {
            output_scale
        } else {
            1.0
        };
        let target_px = (f64::from(self.logical_size) * safe_scale)
            .round()
            .clamp(12.0, 256.0) as u32;
        let key = (icon, target_px);

        if !self.entries.contains_key(&key) {
            let resolved = self
                .load_from_themes(icon, target_px)
                .map(|d| ResolvedCursor {
                    buffer: d.buffer,
                    buffer_size: d.buffer_size,
                    logical_size: d.logical_size,
                    hotspot: d.hotspot,
                })
                .unwrap_or_else(|| self.fallback_resolved());
            self.entries.insert(key, resolved);
        }

        self.entries.get(&key).expect("cursor entry inserted")
    }

    fn load_from_themes(&self, icon: CursorIcon, target_px: u32) -> Option<DecodedCursor> {
        let names = candidate_cursor_names(icon);
        if let Some(bytes) = find_cursor_file_bytes(&self.theme_name, &names, &self.search_dirs)
            && let Some(decoded) = decode_best_xcursor(&bytes, target_px, self.logical_size)
        {
            return Some(decoded);
        }

        if icon != CursorIcon::Default {
            let default_names = candidate_cursor_names(CursorIcon::Default);
            if let Some(bytes) =
                find_cursor_file_bytes(&self.theme_name, &default_names, &self.search_dirs)
                && let Some(decoded) = decode_best_xcursor(&bytes, target_px, self.logical_size)
            {
                return Some(decoded);
            }
        }

        None
    }

    fn fallback_resolved(&self) -> ResolvedCursor {
        let sz = self.logical_size as i32;
        ResolvedCursor {
            buffer: self.fallback.clone(),
            buffer_size: (18, 18).into(),
            logical_size: (sz, sz).into(),
            hotspot: (1.0, 1.0).into(),
        }
    }
}

/// Ordered list of XCursor file names to try for a `CursorIcon`.
pub fn candidate_cursor_names(icon: CursorIcon) -> Vec<&'static str> {
    let mut names = Vec::new();
    names.push(icon.name());
    for &alt in icon.alt_names() {
        if !names.contains(&alt) {
            names.push(alt);
        }
    }
    let extra: &[&str] = match icon {
        CursorIcon::Default => &["left_ptr", "arrow"],
        CursorIcon::Text => &["xterm", "ibeam"],
        CursorIcon::Pointer => &["hand2", "hand1", "pointing_hand"],
        CursorIcon::Progress => &["left_ptr_watch", "half-busy"],
        CursorIcon::Wait => &["watch"],
        CursorIcon::Crosshair => &["cross", "tcross"],
        CursorIcon::Grab => &["openhand", "hand1"],
        CursorIcon::Grabbing => &["closedhand", "fleur"],
        CursorIcon::Move => &["fleur", "size_all"],
        CursorIcon::EwResize => &["ew-resize", "h_double_arrow", "sb_h_double_arrow", "col-resize"],
        CursorIcon::NsResize => &["ns-resize", "v_double_arrow", "sb_v_double_arrow", "row-resize"],
        CursorIcon::NwseResize => &[
            "nwse-resize",
            "bd_double_arrow",
            "size_fdiag",
            "top_left_corner",
            "bottom_right_corner",
        ],
        CursorIcon::NeswResize => &[
            "nesw-resize",
            "fd_double_arrow",
            "size_bdiag",
            "top_right_corner",
            "bottom_left_corner",
        ],
        CursorIcon::NotAllowed | CursorIcon::NoDrop => &["crossed_circle", "forbidden"],
        _ => &[],
    };
    for &name in extra {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Standard icon search directories in lookup priority order.
pub fn default_icon_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !dirs.contains(&p) {
            dirs.push(p);
        }
    };

    if let Some(xcursor_path) = std::env::var_os("XCURSOR_PATH") {
        for raw in std::env::split_paths(&xcursor_path) {
            push_unique(raw);
        }
    }
    if let Some(xdg_data_home) = std::env::var_os("XDG_DATA_HOME") {
        push_unique(PathBuf::from(xdg_data_home).join("icons"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home_path = PathBuf::from(&home);
        push_unique(home_path.join(".local/share/icons"));
        push_unique(home_path.join(".icons"));
    }
    if let Some(xdg_data_dirs) = std::env::var_os("XDG_DATA_DIRS") {
        for raw in std::env::split_paths(&xdg_data_dirs) {
            push_unique(raw.join("icons"));
        }
    }
    push_unique(PathBuf::from("/run/current-system/sw/share/icons"));
    if let Some(user) = std::env::var_os("USER") {
        push_unique(
            PathBuf::from("/etc/profiles/per-user")
                .join(user)
                .join("share/icons"),
        );
    }
    push_unique(PathBuf::from("/usr/local/share/icons"));
    push_unique(PathBuf::from("/usr/share/icons"));
    dirs
}

fn find_cursor_file_bytes(
    initial_theme: &str,
    names: &[&str],
    search_dirs: &[PathBuf],
) -> Option<Vec<u8>> {
    let mut queue = Vec::new();
    if !initial_theme.trim().is_empty() {
        queue.push(initial_theme.trim().to_string());
    }
    if !queue.iter().any(|t| t == "default") {
        queue.push("default".to_string());
    }

    let mut visited = HashSet::new();
    let mut idx = 0;
    while idx < queue.len() {
        let theme = queue[idx].clone();
        idx += 1;
        if !visited.insert(theme.clone()) {
            continue;
        }

        for base_dir in search_dirs {
            let theme_dir = base_dir.join(&theme);
            if !theme_dir.is_dir() {
                continue;
            }
            let cursors_dir = theme_dir.join("cursors");
            for &name in names {
                let candidate = cursors_dir.join(name);
                if candidate.is_file()
                    && let Ok(bytes) = fs::read(&candidate)
                {
                    return Some(bytes);
                }
            }
            for inherited in read_theme_inherits(&theme_dir.join("index.theme")) {
                if !visited.contains(&inherited) {
                    queue.push(inherited);
                }
            }
        }
    }
    None
}

fn read_theme_inherits(index_path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(index_path) else {
        return Vec::new();
    };
    let mut inherits = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Inherits=") {
            for part in rest.split([';', ',']) {
                let name = part.trim();
                if !name.is_empty() {
                    inherits.push(name.to_string());
                }
            }
        }
    }
    inherits
}

/// Parse an XCursor file and select the best image for `target_px` at base `logical_size`.
fn decode_best_xcursor(
    bytes: &[u8],
    target_px: u32,
    logical_size: u32,
) -> Option<DecodedCursor> {
    let images = xcursor::parser::parse_xcursor(bytes)?;
    if images.is_empty() {
        return None;
    }

    let best_nominal = select_nominal_size(&images, target_px)?;
    let chosen = images
        .iter()
        .find(|img| img.size == best_nominal)
        .unwrap_or(&images[0]);

    let w = i32::try_from(chosen.width).ok()?;
    let h = i32::try_from(chosen.height).ok()?;
    if w <= 0 || h <= 0 {
        return None;
    }

    // `xcursor::parser::Image::pixels_rgba` stores raw little-endian bytes from the XCursor file
    // (`0xAARRGGBB` -> `[B, G, R, A]`), matching DRM/Wayland `Fourcc::Argb8888`.
    let buf_size: Size<i32, BufferCoord> = (w, h).into();
    let buffer = MemoryRenderBuffer::from_slice(
        &chosen.pixels_rgba,
        DEFAULT_CURSOR_FORMAT,
        buf_size,
        1,
        Transform::Normal,
        None,
    );

    let ratio = f64::from(logical_size.max(1)) / f64::from(chosen.size.max(1));
    let logical_w = (f64::from(w) * ratio).round().max(1.0) as i32;
    let logical_h = (f64::from(h) * ratio).round().max(1.0) as i32;
    let hotspot = Point::from((
        f64::from(chosen.xhot) * ratio,
        f64::from(chosen.yhot) * ratio,
    ));

    Some(DecodedCursor {
        buffer,
        buffer_size: (w, h).into(),
        logical_size: (logical_w, logical_h).into(),
        hotspot,
    })
}

/// Choose the nominal cursor size matching `target_px` cleanly:
/// exact match first, otherwise smallest nominal size >= `target_px`, else largest available.
pub fn select_nominal_size(images: &[xcursor::parser::Image], target_px: u32) -> Option<u32> {
    let mut sizes: Vec<u32> = images.iter().map(|img| img.size).collect();
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.is_empty() {
        return None;
    }
    if sizes.contains(&target_px) {
        return Some(target_px);
    }
    sizes
        .iter()
        .copied()
        .find(|&s| s >= target_px)
        .or_else(|| sizes.last().copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn build_test_xcursor(entries: &[(u32, u32, u32, u32, u32)]) -> Vec<u8> {
        // Header (16 bytes) + N * TOC (12 bytes each)
        let n = entries.len() as u32;
        let header_size = 16_u32;
        let toc_start = header_size;
        let data_start = toc_start + n * 12;

        let mut out = Vec::new();
        out.extend_from_slice(b"Xcur");
        out.extend_from_slice(&header_size.to_le_bytes());
        out.extend_from_slice(&0x0001_0000_u32.to_le_bytes());
        out.extend_from_slice(&n.to_le_bytes());

        let mut offsets = Vec::with_capacity(entries.len());
        let mut cursor_pos = data_start;
        for &(_nom, w, h, _xhot, _yhot) in entries {
            offsets.push(cursor_pos);
            cursor_pos += 36 + w * h * 4;
        }

        for (&(nom, _, _, _, _), &pos) in entries.iter().zip(&offsets) {
            out.extend_from_slice(&0xfffd_0002_u32.to_le_bytes());
            out.extend_from_slice(&nom.to_le_bytes());
            out.extend_from_slice(&pos.to_le_bytes());
        }

        for &(nom, w, h, xhot, yhot) in entries {
            out.extend_from_slice(&36_u32.to_le_bytes()); // chunk header size
            out.extend_from_slice(&0xfffd_0002_u32.to_le_bytes()); // image type
            out.extend_from_slice(&nom.to_le_bytes()); // nominal size
            out.extend_from_slice(&1_u32.to_le_bytes()); // image version
            out.extend_from_slice(&w.to_le_bytes());
            out.extend_from_slice(&h.to_le_bytes());
            out.extend_from_slice(&xhot.to_le_bytes());
            out.extend_from_slice(&yhot.to_le_bytes());
            out.extend_from_slice(&1_u32.to_le_bytes()); // delay
            for _ in 0..(w * h) {
                // [B, G, R, A] for #ffb0cb
                out.extend_from_slice(&[0xcb, 0xb0, 0xff, 0xff]);
            }
        }
        out
    }

    #[test]
    fn parse_xcursor_selects_exact_and_fractional_sizes_with_scaled_hotspots() {
        let bytes = build_test_xcursor(&[
            (24, 24, 24, 5, 1),
            (36, 36, 36, 7, 2),
            (48, 48, 48, 10, 3),
        ]);

        let at_1x = decode_best_xcursor(&bytes, 24, 24).expect("1x cursor");
        assert_eq!(at_1x.buffer_size, Size::from((24, 24)));
        assert_eq!(at_1x.logical_size, Size::from((24, 24)));
        assert!((at_1x.hotspot.x - 5.0).abs() < 1e-6);
        assert!((at_1x.hotspot.y - 1.0).abs() < 1e-6);

        let at_15x = decode_best_xcursor(&bytes, 36, 24).expect("1.5x cursor");
        assert_eq!(at_15x.buffer_size, Size::from((36, 36)));
        assert_eq!(at_15x.logical_size, Size::from((24, 24)));
        assert!((at_15x.hotspot.x - (7.0 * 24.0 / 36.0)).abs() < 1e-6);

        let at_125x = decode_best_xcursor(&bytes, 30, 24).expect("1.25x selects >= 30 -> 36");
        assert_eq!(at_125x.buffer_size, Size::from((36, 36)));
        assert_eq!(at_125x.logical_size, Size::from((24, 24)));

        let at_2x = decode_best_xcursor(&bytes, 48, 24).expect("2x cursor");
        assert_eq!(at_2x.buffer_size, Size::from((48, 48)));
        assert_eq!(at_2x.logical_size, Size::from((24, 24)));
        assert!((at_2x.hotspot.x - 5.0).abs() < 1e-6);
        assert!((at_2x.hotspot.y - 1.5).abs() < 1e-6);
    }

    #[test]
    fn theme_dir_resolution_follows_inherits_and_aliases() {
        let dir = TempDir::new().expect("temp dir");
        let parent_cursors = dir.path().join("Bibata-Material-Pink-Pastel/cursors");
        fs::create_dir_all(&parent_cursors).expect("parent cursors dir");
        let bytes = build_test_xcursor(&[(24, 24, 24, 4, 2), (48, 48, 48, 8, 4)]);
        fs::write(parent_cursors.join("left_ptr"), bytes).expect("write left_ptr");

        let default_dir = dir.path().join("default");
        fs::create_dir_all(&default_dir).expect("default dir");
        fs::write(
            default_dir.join("index.theme"),
            "[Icon Theme]\nName=Default\nInherits=Bibata-Material-Pink-Pastel\n",
        )
        .expect("write index.theme");

        let mut cache = CursorThemeCache::with_search_dirs(
            "default",
            24,
            vec![dir.path().to_path_buf()],
        );
        let resolved = cache.resolve(CursorIcon::Default, 2.0);
        assert_eq!(resolved.buffer_size, Size::from((48, 48)));
        assert_eq!(resolved.logical_size, Size::from((24, 24)));
        assert!((resolved.hotspot.x - 4.0).abs() < 1e-6);
    }
}
