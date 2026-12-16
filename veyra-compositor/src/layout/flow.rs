//! Pure logical Veyra Flow scrolling layout engine.
//!
//! Coordinates here are strictly `Logical`, independent of output scale or
//! Prism render scale. Each workspace maintains a horizontal strip of columns
//! containing vertically stacked tiled windows, a floating window layer, and
//! optional single-window maximized/fullscreen overrides.

use std::collections::HashMap;

use smithay::utils::{Logical, Point, Rectangle, Size};

/// Gap and padding configuration for Flow tiled placement (in logical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowConfig {
    pub outer_gap: i32,
    pub column_gap: i32,
    pub row_gap: i32,
    pub default_column_width: ColumnWidthPreset,
    pub center_on_focus: bool,
}

impl Default for FlowConfig {
    fn default() -> Self {
        Self {
            outer_gap: 12,
            column_gap: 12,
            row_gap: 12,
            default_column_width: ColumnWidthPreset::Percent(80),
            center_on_focus: false,
        }
    }
}

/// Column width fraction presets cycled via `Ctrl+Shift+R` or set freely as 1..=100%.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnWidthPreset {
    OneThird,
    Half,
    TwoThirds,
    Full,
    Percent(u8),
}

impl ColumnWidthPreset {
    /// Parse a canonical preset name or percentage (`"1".."100"` / `"75%"`) from configuration/IPC.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "one-third" => Some(Self::OneThird),
            "half" => Some(Self::Half),
            "two-thirds" => Some(Self::TwoThirds),
            "full" => Some(Self::Full),
            other => {
                let trimmed = other.strip_suffix('%').unwrap_or(other);
                trimmed.parse::<u8>().ok().and_then(Self::from_percent)
            }
        }
    }

    /// Construct a percentage column width preset clamped to `1..=100`.
    pub fn from_percent(percent: u8) -> Option<Self> {
        (1..=100)
            .contains(&percent)
            .then_some(Self::Percent(percent))
    }

    /// Canonical lowercase configuration/IPC name for this preset.
    pub fn as_name(self) -> &'static str {
        match self {
            Self::OneThird => "one-third",
            Self::Half => "half",
            Self::TwoThirds => "two-thirds",
            Self::Full => "full",
            Self::Percent(_) => "percent",
        }
    }

    /// Integer percentage (`1..=100`) represented by this preset.
    pub fn as_percent(self) -> u8 {
        match self {
            Self::OneThird => 33,
            Self::Half => 50,
            Self::TwoThirds => 67,
            Self::Full => 100,
            Self::Percent(pct) => pct.clamp(1, 100),
        }
    }

    /// Advance to the next width preset in the cycle.
    pub fn next(self) -> Self {
        match self {
            Self::OneThird => Self::Half,
            Self::Half => Self::TwoThirds,
            Self::TwoThirds => Self::Full,
            Self::Full => Self::OneThird,
            Self::Percent(pct) => {
                if pct < 33 {
                    Self::OneThird
                } else if pct < 50 {
                    Self::Half
                } else if pct < 67 {
                    Self::TwoThirds
                } else if pct < 100 {
                    Self::Full
                } else {
                    Self::OneThird
                }
            }
        }
    }

    /// Compute the logical column width for `viewport_w` and `cfg`.
    pub fn width_for_viewport(self, viewport_w: i32, cfg: FlowConfig) -> i32 {
        let usable_w = (viewport_w - 2 * cfg.outer_gap).max(120);
        let one_third = ((usable_w - 2 * cfg.column_gap) / 3).max(120);
        match self {
            Self::OneThird => one_third,
            Self::Half => ((usable_w - cfg.column_gap) / 2).max(120),
            Self::TwoThirds => (usable_w - cfg.column_gap - one_third).max(120),
            Self::Full => usable_w,
            Self::Percent(pct) => {
                let p = i32::from(pct.clamp(1, 100));
                ((usable_w * p + 50) / 100).clamp(80.min(usable_w), usable_w)
            }
        }
    }
}

/// Spatial navigation direction inside a Flow workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusDirection {
    Left,
    Right,
    Up,
    Down,
}

/// Effective window layer within a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowLayer {
    Tiled,
    Floating,
    Maximized,
    Fullscreen,
}

/// Preserved per-window state when moving a window across output-local Flow engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractedWindowState {
    pub layer: WindowLayer,
    pub width_preset: ColumnWidthPreset,
    pub custom_width_px: Option<i32>,
    pub floating_rect: Option<Rectangle<i32, Logical>>,
    pub was_floating_before_override: bool,
}

/// Computed logical placement and layer metadata for one visible window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowPlacement<K> {
    pub id: K,
    pub rect: Rectangle<i32, Logical>,
    pub layer: WindowLayer,
    pub focused: bool,
}

#[derive(Debug, Clone)]
struct FlowColumn<K> {
    windows: Vec<K>,
    width_preset: ColumnWidthPreset,
    custom_width_px: Option<i32>,
}

impl<K> FlowColumn<K> {
    fn resolved_width(&self, viewport_w: i32, cfg: FlowConfig) -> i32 {
        let usable_w = (viewport_w - 2 * cfg.outer_gap).max(120);
        match self.custom_width_px {
            Some(px) => px.clamp(160.min(usable_w), usable_w),
            None => self.width_preset.width_for_viewport(viewport_w, cfg),
        }
    }
}

#[derive(Debug, Clone)]
struct FloatingEntry<K> {
    id: K,
    rect: Rectangle<i32, Logical>,
}

#[derive(Debug, Clone)]
struct FlowWorkspace<K> {
    columns: Vec<FlowColumn<K>>,
    floating: Vec<FloatingEntry<K>>,
    fullscreen: Option<K>,
    maximized: Option<K>,
    focused: Option<K>,
    focus_history: Vec<K>,
    scroll_offset_x: i32,
}

impl<K> Default for FlowWorkspace<K> {
    fn default() -> Self {
        Self {
            columns: Vec::new(),
            floating: Vec::new(),
            fullscreen: None,
            maximized: None,
            focused: None,
            focus_history: Vec::new(),
            scroll_offset_x: 0,
        }
    }
}

impl<K: Clone + Eq> FlowWorkspace<K> {
    fn contains(&self, id: &K) -> bool {
        self.find_tiled(id).is_some() || self.find_floating(id).is_some()
    }

    fn set_focused(&mut self, id: Option<K>) {
        if let Some(ref win) = id {
            self.focus_history.retain(|w| w != win);
            self.focus_history.push(win.clone());
        }
        self.focused = id;
    }

    fn remove_from_history(&mut self, id: &K) {
        self.focus_history.retain(|w| w != id);
    }

    fn find_tiled(&self, id: &K) -> Option<(usize, usize)> {
        for (col_idx, col) in self.columns.iter().enumerate() {
            if let Some(row_idx) = col.windows.iter().position(|w| w == id) {
                return Some((col_idx, row_idx));
            }
        }
        None
    }

    fn find_floating(&self, id: &K) -> Option<usize> {
        self.floating.iter().position(|entry| &entry.id == id)
    }

    fn clear_empty_columns(&mut self) {
        self.columns.retain(|col| !col.windows.is_empty());
    }

    fn first_available_window(&self) -> Option<K> {
        self.columns
            .first()
            .and_then(|c| c.windows.first())
            .cloned()
            .or_else(|| self.floating.last().map(|f| f.id.clone()))
    }

    fn most_recent_available_window(&self) -> Option<K> {
        self.focus_history
            .iter()
            .rev()
            .find(|w| self.contains(w))
            .cloned()
            .or_else(|| self.floating.last().map(|f| f.id.clone()))
            .or_else(|| self.first_available_window())
    }

    fn pick_neighbor_after_tiled_removal(&self, col_idx: usize, row_idx: usize) -> Option<K> {
        if let Some(col) = self.columns.get(col_idx)
            && !col.windows.is_empty()
        {
            let next_row = row_idx.min(col.windows.len() - 1);
            return Some(col.windows[next_row].clone());
        }
        if col_idx > 0
            && let Some(prev_col) = self.columns.get(col_idx - 1)
            && let Some(last) = prev_col.windows.last()
        {
            return Some(last.clone());
        }
        self.first_available_window()
    }
}

/// Pure multi-workspace Veyra Flow scrolling layout engine in logical coordinates.
#[derive(Debug, Clone)]
pub struct FlowEngine<K> {
    workspaces: Vec<FlowWorkspace<K>>,
    active_workspace: usize,
    viewport: Rectangle<i32, Logical>,
    fullscreen_viewport: Rectangle<i32, Logical>,
    config: FlowConfig,
}

impl<K: Clone + Eq + std::hash::Hash + std::fmt::Debug> FlowEngine<K> {
    /// Create a Flow engine with `workspace_count` (clamped to >= 1) workspaces.
    pub fn new(
        workspace_count: usize,
        viewport: Rectangle<i32, Logical>,
        config: FlowConfig,
    ) -> Self {
        let count = workspace_count.max(1);
        let workspaces = (0..count).map(|_| FlowWorkspace::default()).collect();
        let norm = normalize_viewport(viewport);
        Self {
            workspaces,
            active_workspace: 0,
            viewport: norm,
            fullscreen_viewport: norm,
            config,
        }
    }

    /// Current logical viewport geometry.
    pub fn viewport(&self) -> Rectangle<i32, Logical> {
        self.viewport
    }

    /// Layout gap/padding configuration.
    pub fn config(&self) -> FlowConfig {
        self.config
    }

    /// Update layout gap/padding/default-width configuration and re-clamp scroll offsets.
    pub fn set_config(&mut self, config: FlowConfig) {
        if self.config == config {
            return;
        }
        let old_default = self.config.default_column_width;
        self.config = config;
        for ws_idx in 0..self.workspaces.len() {
            if old_default != config.default_column_width {
                for col in &mut self.workspaces[ws_idx].columns {
                    let matches_old = col.width_preset == old_default
                        || (old_default == ColumnWidthPreset::Half
                            && col.width_preset == ColumnWidthPreset::Percent(50))
                        || (old_default == ColumnWidthPreset::Percent(50)
                            && col.width_preset == ColumnWidthPreset::Half);
                    if matches_old {
                        col.width_preset = config.default_column_width;
                    }
                }
            }
            if let Some(focused) = self.workspaces[ws_idx].focused.clone()
                && let Some((col_idx, _)) = self.workspaces[ws_idx].find_tiled(&focused)
            {
                self.ensure_column_visible(ws_idx, col_idx);
            } else {
                self.clamp_scroll(ws_idx);
            }
        }
    }

    /// Total workspace count.
    pub fn workspace_count(&self) -> usize {
        self.workspaces.len()
    }

    /// Zero-based active workspace index.
    pub fn active_workspace_index(&self) -> usize {
        self.active_workspace
    }

    /// Current horizontal camera offset (in logical pixels) on the active workspace.
    pub fn active_scroll_offset(&self) -> i32 {
        self.workspaces[self.active_workspace].scroll_offset_x
    }

    /// Update the active workspace's horizontal camera offset and clamp it to valid bounds.
    pub fn set_active_scroll_offset(&mut self, offset: i32) {
        let ws_idx = self.active_workspace;
        self.workspaces[ws_idx].scroll_offset_x = offset;
        self.clamp_scroll(ws_idx);
    }

    /// Focused window ID on the active workspace, if any.
    pub fn active_focused(&self) -> Option<K> {
        self.workspaces[self.active_workspace].focused.clone()
    }

    /// Update both usable tiled/maximized viewport and full output fullscreen bounds.
    /// Returns `true` if either viewport rectangle changed.
    pub fn set_viewports(
        &mut self,
        usable: Rectangle<i32, Logical>,
        fullscreen: Rectangle<i32, Logical>,
    ) -> bool {
        let norm_usable = normalize_viewport(usable);
        let norm_full = normalize_viewport(fullscreen);
        if self.viewport == norm_usable && self.fullscreen_viewport == norm_full {
            return false;
        }
        self.viewport = norm_usable;
        self.fullscreen_viewport = norm_full;
        for ws_idx in 0..self.workspaces.len() {
            if let Some(focused) = self.workspaces[ws_idx].focused.clone()
                && let Some((col_idx, _)) = self.workspaces[ws_idx].find_tiled(&focused)
            {
                self.ensure_column_visible(ws_idx, col_idx);
            } else {
                self.clamp_scroll(ws_idx);
            }
        }
        true
    }

    /// Update the logical viewport geometry (for output resize or scale change),
    /// clamping scroll offsets and keeping each workspace's focused column visible.
    /// Returns `true` if either viewport rectangle changed.
    pub fn set_viewport(&mut self, viewport: Rectangle<i32, Logical>) -> bool {
        self.set_viewports(viewport, viewport)
    }

    /// Whether the active workspace currently has a fullscreen window override.
    pub fn has_active_fullscreen(&self) -> bool {
        self.workspaces[self.active_workspace].fullscreen.is_some()
    }

    /// Total mapped windows per workspace (tiled + floating).
    pub fn workspace_window_counts(&self) -> Vec<usize> {
        self.workspaces
            .iter()
            .map(|ws| {
                let tiled: usize = ws.columns.iter().map(|c| c.windows.len()).sum();
                tiled + ws.floating.len()
            })
            .collect()
    }

    /// Snapshot all window IDs, effective layers, and active focus across workspaces.
    pub fn all_window_entries(&self) -> Vec<(usize, K, WindowLayer, bool)> {
        let mut out = Vec::new();
        for (ws_idx, ws) in self.workspaces.iter().enumerate() {
            let active_focused = (ws_idx == self.active_workspace)
                .then_some(ws.focused.as_ref())
                .flatten();
            let mut add = |id: &K, default_layer: WindowLayer| {
                let layer = if ws.fullscreen.as_ref() == Some(id) {
                    WindowLayer::Fullscreen
                } else if ws.maximized.as_ref() == Some(id) {
                    WindowLayer::Maximized
                } else {
                    default_layer
                };
                out.push((ws_idx, id.clone(), layer, active_focused == Some(id)));
            };
            for col in &ws.columns {
                for id in &col.windows {
                    add(id, WindowLayer::Tiled);
                }
            }
            for entry in &ws.floating {
                add(&entry.id, WindowLayer::Floating);
            }
        }
        out
    }

    /// Insert a new window as a `Half` column immediately to the right of the
    /// currently focused column on the active workspace and focus it.
    pub fn insert_window(&mut self, id: K) {
        if self.find_window_workspace(&id).is_some() {
            self.focus_window(&id);
            return;
        }

        let ws_idx = self.active_workspace;
        let insert_col = {
            let ws = &self.workspaces[ws_idx];
            match ws.focused.as_ref().and_then(|f| ws.find_tiled(f)) {
                Some((col_idx, _)) => col_idx + 1,
                None => ws.columns.len(),
            }
        };

        self.workspaces[ws_idx].columns.insert(
            insert_col,
            FlowColumn {
                windows: vec![id.clone()],
                width_preset: self.config.default_column_width,
                custom_width_px: None,
            },
        );
        self.workspaces[ws_idx].set_focused(Some(id));
        self.ensure_column_visible(ws_idx, insert_col);
    }

    /// Remove `id` from whichever workspace owns it and return the active
    /// workspace's currently focused window afterward.
    pub fn remove_window(&mut self, id: &K) -> Option<K> {
        if let Some(ws_idx) = self.find_window_workspace(id) {
            self.remove_from_workspace(ws_idx, id);
        }
        self.workspaces[self.active_workspace].focused.clone()
    }

    /// Remove `id` from this engine while capturing its layer, column sizing,
    /// and floating geometry so it can be inserted into another output's engine.
    pub fn extract_window(&mut self, id: &K) -> Option<ExtractedWindowState> {
        let ws_idx = self.find_window_workspace(id)?;
        let ws = &self.workspaces[ws_idx];
        let is_fullscreen = ws.fullscreen.as_ref() == Some(id);
        let is_maximized = ws.maximized.as_ref() == Some(id);
        let floating_rect = ws.find_floating(id).map(|pos| ws.floating[pos].rect);
        let (width_preset, custom_width_px) = ws
            .find_tiled(id)
            .map(|(col_idx, _)| {
                let col = &ws.columns[col_idx];
                (col.width_preset, col.custom_width_px)
            })
            .unwrap_or((self.config.default_column_width, None));

        let was_floating_before_override = floating_rect.is_some();
        let layer = if is_fullscreen {
            WindowLayer::Fullscreen
        } else if is_maximized {
            WindowLayer::Maximized
        } else if was_floating_before_override {
            WindowLayer::Floating
        } else {
            WindowLayer::Tiled
        };

        self.remove_from_workspace(ws_idx, id);
        Some(ExtractedWindowState {
            layer,
            width_preset,
            custom_width_px,
            floating_rect,
            was_floating_before_override,
        })
    }

    /// Insert a previously extracted window into `target_workspace` (or the
    /// active workspace when `None`), adapting geometry to this engine's viewport.
    pub fn insert_extracted_window(
        &mut self,
        id: K,
        state: ExtractedWindowState,
        target_workspace: Option<usize>,
    ) {
        if self.find_window_workspace(&id).is_some() {
            self.focus_window(&id);
            return;
        }
        let ws_idx = target_workspace
            .filter(|&idx| idx < self.workspaces.len())
            .unwrap_or(self.active_workspace);

        if state.was_floating_before_override {
            let max_w = (self.viewport.size.w - 32).max(160);
            let max_h = (self.viewport.size.h - 32).max(120);
            let rect = match state.floating_rect {
                Some(prev) if prev.size.w > 0 && prev.size.h > 0 => {
                    let w = prev.size.w.clamp(160.min(max_w), max_w);
                    let h = prev.size.h.clamp(120.min(max_h), max_h);
                    let x = self.viewport.loc.x + (self.viewport.size.w - w) / 2;
                    let y = self.viewport.loc.y + (self.viewport.size.h - h) / 2;
                    Rectangle::new((x, y).into(), (w, h).into())
                }
                _ => self.default_floating_rect(),
            };
            self.workspaces[ws_idx].floating.push(FloatingEntry {
                id: id.clone(),
                rect,
            });
        } else {
            let insert_col = {
                let ws = &self.workspaces[ws_idx];
                match ws.focused.as_ref().and_then(|f| ws.find_tiled(f)) {
                    Some((col_idx, _)) => col_idx + 1,
                    None => ws.columns.len(),
                }
            };
            self.workspaces[ws_idx].columns.insert(
                insert_col,
                FlowColumn {
                    windows: vec![id.clone()],
                    width_preset: state.width_preset,
                    custom_width_px: state.custom_width_px,
                },
            );
            self.ensure_column_visible(ws_idx, insert_col);
        }

        match state.layer {
            WindowLayer::Maximized => {
                self.workspaces[ws_idx].maximized = Some(id.clone());
            }
            WindowLayer::Fullscreen => {
                self.workspaces[ws_idx].fullscreen = Some(id.clone());
            }
            WindowLayer::Tiled | WindowLayer::Floating => {}
        }
        self.workspaces[ws_idx].set_focused(Some(id));
    }

    /// Insert `id` as a floating window at `rect` on the active workspace without
    /// recentering or resetting its coordinates (used for cross-output drag handoff).
    pub fn insert_floating_window_at(&mut self, id: K, rect: Rectangle<i32, Logical>) {
        if self.find_window_workspace(&id).is_some() {
            let _ = self.set_floating_rect(&id, rect);
            let _ = self.focus_window(&id);
            return;
        }
        let ws_idx = self.active_workspace;
        self.workspaces[ws_idx].floating.push(FloatingEntry {
            id: id.clone(),
            rect,
        });
        self.workspaces[ws_idx].set_focused(Some(id));
    }

    /// Drain all windows across every workspace in deterministic order for hotplug rescue.
    pub fn take_all_windows_for_rescue(&mut self) -> Vec<(usize, K, ExtractedWindowState)> {
        let mut ordered = Vec::new();
        for (ws_idx, ws) in self.workspaces.iter().enumerate() {
            for col in &ws.columns {
                for id in &col.windows {
                    ordered.push((ws_idx, id.clone()));
                }
            }
            for entry in &ws.floating {
                ordered.push((ws_idx, entry.id.clone()));
            }
        }
        let mut rescued = Vec::with_capacity(ordered.len());
        for (ws_idx, id) in ordered {
            if let Some(extracted) = self.extract_window(&id) {
                rescued.push((ws_idx, id, extracted));
            }
        }
        rescued
    }

    /// Mark `id` as focused in its owning workspace and ensure visibility if active.
    pub fn focus_window(&mut self, id: &K) -> bool {
        let Some(ws_idx) = self.find_window_workspace(id) else {
            return false;
        };
        self.workspaces[ws_idx].set_focused(Some(id.clone()));
        if let Some(pos) = self.workspaces[ws_idx].find_floating(id) {
            let entry = self.workspaces[ws_idx].floating.remove(pos);
            self.workspaces[ws_idx].floating.push(entry);
        } else if let Some((col_idx, _)) = self.workspaces[ws_idx].find_tiled(id) {
            self.ensure_column_visible(ws_idx, col_idx);
        }
        true
    }

    /// Move focus left/right across columns or up/down within a column on the
    /// active workspace, scrolling the camera if needed.
    pub fn focus_direction(&mut self, dir: FocusDirection) -> Option<K> {
        let ws_idx = self.active_workspace;
        let (target, col_to_show) = {
            let ws = &self.workspaces[ws_idx];
            if ws.columns.is_empty() {
                return ws.focused.clone();
            }

            match ws.focused.as_ref().and_then(|f| ws.find_tiled(f)) {
                Some((col_idx, row_idx)) => match dir {
                    FocusDirection::Left => {
                        if col_idx == 0 {
                            return Some(ws.columns[col_idx].windows[row_idx].clone());
                        }
                        let new_col = col_idx - 1;
                        let new_row = row_idx.min(ws.columns[new_col].windows.len() - 1);
                        (
                            Some(ws.columns[new_col].windows[new_row].clone()),
                            Some(new_col),
                        )
                    }
                    FocusDirection::Right => {
                        if col_idx + 1 >= ws.columns.len() {
                            return Some(ws.columns[col_idx].windows[row_idx].clone());
                        }
                        let new_col = col_idx + 1;
                        let new_row = row_idx.min(ws.columns[new_col].windows.len() - 1);
                        (
                            Some(ws.columns[new_col].windows[new_row].clone()),
                            Some(new_col),
                        )
                    }
                    FocusDirection::Up => {
                        if row_idx == 0 {
                            return Some(ws.columns[col_idx].windows[row_idx].clone());
                        }
                        (
                            Some(ws.columns[col_idx].windows[row_idx - 1].clone()),
                            Some(col_idx),
                        )
                    }
                    FocusDirection::Down => {
                        if row_idx + 1 >= ws.columns[col_idx].windows.len() {
                            return Some(ws.columns[col_idx].windows[row_idx].clone());
                        }
                        (
                            Some(ws.columns[col_idx].windows[row_idx + 1].clone()),
                            Some(col_idx),
                        )
                    }
                },
                None => {
                    let first = ws.columns[0].windows[0].clone();
                    (Some(first), Some(0))
                }
            }
        };

        if let Some(ref next_id) = target {
            self.workspaces[ws_idx].set_focused(Some(next_id.clone()));
            if let Some(col_idx) = col_to_show {
                self.ensure_column_visible(ws_idx, col_idx);
            }
        }
        target
    }

    /// Move the focused tiled column left (`-1`) or right (`+1`) on the active workspace.
    pub fn move_column(&mut self, delta: i32) -> bool {
        if delta == 0 {
            return false;
        }
        let ws_idx = self.active_workspace;
        let Some((col_idx, _)) = self.workspaces[ws_idx]
            .focused
            .as_ref()
            .and_then(|f| self.workspaces[ws_idx].find_tiled(f))
        else {
            return false;
        };

        let target_idx = (col_idx as isize + delta.signum() as isize)
            .clamp(0, (self.workspaces[ws_idx].columns.len() - 1) as isize)
            as usize;
        if target_idx == col_idx {
            return false;
        }

        let col = self.workspaces[ws_idx].columns.remove(col_idx);
        self.workspaces[ws_idx].columns.insert(target_idx, col);
        self.ensure_column_visible(ws_idx, target_idx);
        true
    }

    /// Cycle the focused tiled column's width preset (`1/3 -> 1/2 -> 2/3 -> 1.0`).
    pub fn cycle_column_width(&mut self) -> Option<ColumnWidthPreset> {
        let ws_idx = self.active_workspace;
        let (col_idx, _) = self.workspaces[ws_idx]
            .focused
            .as_ref()
            .and_then(|f| self.workspaces[ws_idx].find_tiled(f))?;

        let next_preset = self.workspaces[ws_idx].columns[col_idx].width_preset.next();
        self.workspaces[ws_idx].columns[col_idx].width_preset = next_preset;
        self.workspaces[ws_idx].columns[col_idx].custom_width_px = None;
        self.ensure_column_visible(ws_idx, col_idx);
        Some(next_preset)
    }

    /// Linearly set a tiled column's pixel width (clamped to `[min(160, usable), usable]`)
    /// without promoting windows to floating. When `anchor_right_edge` is true (e.g., dragging
    /// the left edge), adjust `scroll_offset_x` by the width delta so the right edge stays anchored
    /// when scroll headroom exists.
    pub fn set_tiled_column_width_px(
        &mut self,
        id: &K,
        width_px: i32,
        anchor_right_edge: bool,
    ) -> Option<i32> {
        let ws_idx = self.find_window_workspace(id)?;
        if self.workspaces[ws_idx].find_floating(id).is_some()
            || self.workspaces[ws_idx].maximized.as_ref() == Some(id)
            || self.workspaces[ws_idx].fullscreen.as_ref() == Some(id)
        {
            return None;
        }
        let (col_idx, _) = self.workspaces[ws_idx].find_tiled(id)?;
        let usable_w = (self.viewport.size.w - 2 * self.config.outer_gap).max(120);
        let old_w = self.workspaces[ws_idx].columns[col_idx]
            .resolved_width(self.viewport.size.w, self.config);
        let new_w = width_px.clamp(160.min(usable_w), usable_w);
        self.workspaces[ws_idx].columns[col_idx].custom_width_px = Some(new_w);
        if anchor_right_edge {
            self.workspaces[ws_idx].scroll_offset_x += new_w - old_w;
        }
        self.clamp_scroll(ws_idx);
        Some(new_w)
    }

    /// Consume the focused single-window column into the left neighbor column, or
    /// expel the focused window from a stacked column into its own column right.
    pub fn toggle_stack_with_left(&mut self) -> bool {
        let ws_idx = self.active_workspace;
        let Some(focused) = self.workspaces[ws_idx].focused.clone() else {
            return false;
        };
        let Some((col_idx, row_idx)) = self.workspaces[ws_idx].find_tiled(&focused) else {
            return false;
        };

        let col_len = self.workspaces[ws_idx].columns[col_idx].windows.len();
        if col_len > 1 {
            let win = self.workspaces[ws_idx].columns[col_idx]
                .windows
                .remove(row_idx);
            let new_col = col_idx + 1;
            self.workspaces[ws_idx].columns.insert(
                new_col,
                FlowColumn {
                    windows: vec![win],
                    width_preset: self.config.default_column_width,
                    custom_width_px: None,
                },
            );
            self.ensure_column_visible(ws_idx, new_col);
            true
        } else if col_idx > 0 {
            let win = self.workspaces[ws_idx].columns[col_idx]
                .windows
                .remove(row_idx);
            self.workspaces[ws_idx].clear_empty_columns();
            let target_col = col_idx - 1;
            self.workspaces[ws_idx].columns[target_col]
                .windows
                .push(win);
            self.ensure_column_visible(ws_idx, target_col);
            true
        } else {
            false
        }
    }

    /// Query whether `id` currently sits on the floating layer.
    pub fn is_floating(&self, id: &K) -> bool {
        self.find_window_workspace(id)
            .is_some_and(|ws_idx| self.workspaces[ws_idx].find_floating(id).is_some())
    }

    /// Query whether `id` is currently maximized.
    pub fn is_maximized(&self, id: &K) -> bool {
        self.find_window_workspace(id)
            .is_some_and(|ws_idx| self.workspaces[ws_idx].maximized.as_ref() == Some(id))
    }

    /// Query whether `id` is currently fullscreen.
    pub fn is_fullscreen(&self, id: &K) -> bool {
        self.find_window_workspace(id)
            .is_some_and(|ws_idx| self.workspaces[ws_idx].fullscreen.as_ref() == Some(id))
    }

    /// Toggle `id` between tiled Flow column membership and floating layer.
    /// Returns `Some(true)` if now floating, `Some(false)` if now tiled.
    pub fn toggle_floating(&mut self, id: &K) -> Option<bool> {
        let ws_idx = self.find_window_workspace(id)?;
        if self.workspaces[ws_idx].find_floating(id).is_some() {
            let pos = self.workspaces[ws_idx].find_floating(id)?;
            self.workspaces[ws_idx].floating.remove(pos);
            if self.workspaces[ws_idx].fullscreen.as_ref() == Some(id) {
                self.workspaces[ws_idx].fullscreen = None;
            }
            if self.workspaces[ws_idx].maximized.as_ref() == Some(id) {
                self.workspaces[ws_idx].maximized = None;
            }
            let insert_col = self.workspaces[ws_idx].columns.len();
            self.workspaces[ws_idx].columns.push(FlowColumn {
                windows: vec![id.clone()],
                width_preset: self.config.default_column_width,
                custom_width_px: None,
            });
            self.workspaces[ws_idx].set_focused(Some(id.clone()));
            self.ensure_column_visible(ws_idx, insert_col);
            Some(false)
        } else {
            let rect = self
                .compute_tiled_rect(ws_idx, id)
                .unwrap_or_else(|| self.default_floating_rect());
            self.move_tiled_to_floating(ws_idx, id, rect);
            Some(true)
        }
    }

    /// Promote `id` to floating (using `override_rect` or its current computed rect)
    /// when starting interactive move/resize on a tiled or maximized window.
    /// Returns `true` if `id` is now on the floating layer.
    pub fn ensure_floating(
        &mut self,
        id: &K,
        override_rect: Option<Rectangle<i32, Logical>>,
    ) -> bool {
        self.ensure_floating_preserving(id, override_rect, true, None, None)
    }

    /// Promote `id` to floating while optionally preserving scroll offset and focus.
    pub fn ensure_floating_preserving(
        &mut self,
        id: &K,
        override_rect: Option<Rectangle<i32, Logical>>,
        focus_it: bool,
        restore_scroll: Option<i32>,
        fallback_focus: Option<&K>,
    ) -> bool {
        let Some(ws_idx) = self.find_window_workspace(id) else {
            return false;
        };
        if self.workspaces[ws_idx].maximized.as_ref() == Some(id) {
            self.workspaces[ws_idx].maximized = None;
        }
        if let Some(pos) = self.workspaces[ws_idx].find_floating(id) {
            if let Some(rect) = override_rect {
                self.workspaces[ws_idx].floating[pos].rect = rect;
            }
            if focus_it {
                let entry = self.workspaces[ws_idx].floating.remove(pos);
                self.workspaces[ws_idx].floating.push(entry);
                self.workspaces[ws_idx].set_focused(Some(id.clone()));
            }
            return true;
        }
        let rect = override_rect
            .or_else(|| self.compute_tiled_rect(ws_idx, id))
            .unwrap_or_else(|| self.default_floating_rect());
        self.move_tiled_to_floating(ws_idx, id, rect);
        if let Some(scroll) = restore_scroll {
            self.workspaces[ws_idx].scroll_offset_x = scroll;
            self.clamp_scroll(ws_idx);
        }
        if !focus_it
            && let Some(fb) = fallback_focus
            && self.workspaces[ws_idx].contains(fb)
        {
            self.workspaces[ws_idx].set_focused(Some(fb.clone()));
        }
        true
    }

    /// Update a floating window's logical origin without resizing it.
    pub fn set_floating_location(&mut self, id: &K, loc: Point<i32, Logical>) -> bool {
        let Some(ws_idx) = self.find_window_workspace(id) else {
            return false;
        };
        let Some(pos) = self.workspaces[ws_idx].find_floating(id) else {
            return false;
        };
        self.workspaces[ws_idx].floating[pos].rect.loc = loc;
        true
    }

    /// Update a floating window's complete logical rectangle (location + size).
    pub fn set_floating_rect(&mut self, id: &K, rect: Rectangle<i32, Logical>) -> bool {
        let Some(ws_idx) = self.find_window_workspace(id) else {
            return false;
        };
        let Some(pos) = self.workspaces[ws_idx].find_floating(id) else {
            return false;
        };
        self.workspaces[ws_idx].floating[pos].rect = rect;
        true
    }

    /// Set or clear maximized override for `id` (preserving column/floating placement).
    pub fn set_maximized(&mut self, id: &K, maximize: bool) -> bool {
        let Some(ws_idx) = self.find_window_workspace(id) else {
            return false;
        };
        let ws = &mut self.workspaces[ws_idx];
        if maximize {
            ws.fullscreen = ws.fullscreen.take().filter(|f| f != id);
            ws.maximized = Some(id.clone());
            ws.set_focused(Some(id.clone()));
        } else if ws.maximized.as_ref() == Some(id) {
            ws.maximized = None;
            if let Some((col_idx, _)) = ws.find_tiled(id) {
                self.ensure_column_visible(ws_idx, col_idx);
            }
        }
        true
    }

    /// Set or clear fullscreen override for `id` (preserving column/floating placement).
    pub fn set_fullscreen(&mut self, id: &K, fullscreen: bool) -> bool {
        let Some(ws_idx) = self.find_window_workspace(id) else {
            return false;
        };
        let ws = &mut self.workspaces[ws_idx];
        if fullscreen {
            ws.fullscreen = Some(id.clone());
            ws.set_focused(Some(id.clone()));
        } else if ws.fullscreen.as_ref() == Some(id) {
            ws.fullscreen = None;
            if let Some((col_idx, _)) = ws.find_tiled(id) {
                self.ensure_column_visible(ws_idx, col_idx);
            }
        }
        true
    }

    /// Switch active workspace to `index` (`0..workspace_count()`).
    pub fn switch_workspace(&mut self, index: usize) -> bool {
        if index >= self.workspaces.len() {
            return false;
        }
        self.active_workspace = index;
        if let Some(focused) = self.workspaces[index].focused.clone()
            && let Some((col_idx, _)) = self.workspaces[index].find_tiled(&focused)
        {
            self.ensure_column_visible(index, col_idx);
        } else {
            self.clamp_scroll(index);
        }
        true
    }

    /// Move the active workspace's focused window to `target_index`, switching to it.
    pub fn move_focused_to_workspace(&mut self, target_index: usize) -> Option<K> {
        if target_index >= self.workspaces.len() || target_index == self.active_workspace {
            return None;
        }
        let src_ws = self.active_workspace;
        let focused = self.workspaces[src_ws].focused.clone()?;
        let floating_entry = self.workspaces[src_ws]
            .find_floating(&focused)
            .map(|idx| self.workspaces[src_ws].floating[idx].rect);
        let col_style = self.workspaces[src_ws]
            .find_tiled(&focused)
            .map(|(col_idx, _)| {
                let c = &self.workspaces[src_ws].columns[col_idx];
                (c.width_preset, c.custom_width_px)
            });

        self.remove_from_workspace(src_ws, &focused);

        self.active_workspace = target_index;
        if let Some(rect) = floating_entry {
            self.workspaces[target_index].floating.push(FloatingEntry {
                id: focused.clone(),
                rect,
            });
            self.workspaces[target_index].set_focused(Some(focused.clone()));
        } else {
            let (preset, custom_width_px) =
                col_style.unwrap_or((self.config.default_column_width, None));
            let col_idx = self.workspaces[target_index].columns.len();
            self.workspaces[target_index].columns.push(FlowColumn {
                windows: vec![focused.clone()],
                width_preset: preset,
                custom_width_px,
            });
            self.workspaces[target_index].set_focused(Some(focused.clone()));
            self.ensure_column_visible(target_index, col_idx);
        }
        Some(focused)
    }

    /// Horizontally scroll the active workspace camera by `delta_x` logical pixels.
    pub fn scroll_by(&mut self, delta_x: i32) -> i32 {
        let ws_idx = self.active_workspace;
        self.workspaces[ws_idx].scroll_offset_x += delta_x;
        self.clamp_scroll(ws_idx);
        self.workspaces[ws_idx].scroll_offset_x
    }

    /// Center the focused tiled column horizontally in the viewport (allowing
    /// single or edge columns to center symmetrically), returning `false` if
    /// no tiled column is focused.
    pub fn center_focused_column(&mut self) -> bool {
        let ws_idx = self.active_workspace;
        let Some((col_idx, _)) = self.workspaces[ws_idx]
            .focused
            .as_ref()
            .and_then(|f| self.workspaces[ws_idx].find_tiled(f))
        else {
            return false;
        };
        let Some((col_left, col_right, _total_w)) = self.strip_span(ws_idx, col_idx) else {
            return false;
        };
        let (min_scroll, max_scroll) = self.centered_scroll_bounds(ws_idx);
        let col_center = (col_left + col_right) / 2;
        self.workspaces[ws_idx].scroll_offset_x =
            (col_center - self.viewport.size.w / 2).clamp(min_scroll, max_scroll);
        true
    }

    /// Compute the effective visual rectangle for every window on the active
    /// workspace in z-order: Tiled -> Floating -> Maximized -> Fullscreen.
    pub fn compute_active_placements(&self) -> Vec<WindowPlacement<K>> {
        self.compute_workspace_placements(self.active_workspace)
    }

    /// Look up the effective visual rectangle for `id` on the active workspace.
    pub fn placement_for(&self, id: &K) -> Option<WindowPlacement<K>> {
        self.compute_active_placements()
            .into_iter()
            .find(|p| &p.id == id)
    }

    /// Map every known window ID to its owning workspace index.
    pub fn workspace_of(&self, id: &K) -> Option<usize> {
        self.find_window_workspace(id)
    }

    fn compute_workspace_placements(&self, ws_idx: usize) -> Vec<WindowPlacement<K>> {
        let ws = &self.workspaces[ws_idx];
        let mut placements = Vec::new();
        let focused_id = ws.focused.as_ref();

        // Track layer overrides so each window appears at most once in its effective layer.
        let mut overridden: HashMap<K, WindowLayer> = HashMap::new();
        if let Some(ref max_id) = ws.maximized {
            overridden.insert(max_id.clone(), WindowLayer::Maximized);
        }
        if let Some(ref fs_id) = ws.fullscreen {
            overridden.insert(fs_id.clone(), WindowLayer::Fullscreen);
        }

        let mut x_cursor = self.config.outer_gap;
        let usable_h = (self.viewport.size.h - 2 * self.config.outer_gap).max(80);

        for col in &ws.columns {
            let col_w = col.resolved_width(self.viewport.size.w, self.config);
            let row_count = col.windows.len() as i32;
            let total_row_gaps = self.config.row_gap * (row_count - 1).max(0);
            let base_row_h = ((usable_h - total_row_gaps) / row_count.max(1)).max(64);
            let mut y_cursor = self.viewport.loc.y + self.config.outer_gap;

            for (row_idx, win_id) in col.windows.iter().enumerate() {
                let is_last = row_idx + 1 == col.windows.len();
                let row_h = if is_last {
                    (self.viewport.loc.y + self.viewport.size.h - self.config.outer_gap - y_cursor)
                        .max(64)
                } else {
                    base_row_h
                };

                if !overridden.contains_key(win_id) {
                    placements.push(WindowPlacement {
                        id: win_id.clone(),
                        rect: Rectangle::new(
                            (
                                self.viewport.loc.x + x_cursor - ws.scroll_offset_x,
                                y_cursor,
                            )
                                .into(),
                            (col_w, row_h).into(),
                        ),
                        layer: WindowLayer::Tiled,
                        focused: focused_id == Some(win_id),
                    });
                }
                y_cursor += row_h + self.config.row_gap;
            }

            x_cursor += col_w + self.config.column_gap;
        }

        for entry in &ws.floating {
            if !overridden.contains_key(&entry.id) {
                placements.push(WindowPlacement {
                    id: entry.id.clone(),
                    rect: entry.rect,
                    layer: WindowLayer::Floating,
                    focused: focused_id == Some(&entry.id),
                });
            }
        }

        if let Some(ref max_id) = ws.maximized
            && overridden.get(max_id) == Some(&WindowLayer::Maximized)
        {
            placements.push(WindowPlacement {
                id: max_id.clone(),
                rect: self.viewport,
                layer: WindowLayer::Maximized,
                focused: focused_id == Some(max_id),
            });
        }

        if let Some(ref fs_id) = ws.fullscreen {
            placements.push(WindowPlacement {
                id: fs_id.clone(),
                rect: self.fullscreen_viewport,
                layer: WindowLayer::Fullscreen,
                focused: focused_id == Some(fs_id),
            });
        }

        placements
    }

    fn compute_tiled_rect(&self, ws_idx: usize, id: &K) -> Option<Rectangle<i32, Logical>> {
        let ws = &self.workspaces[ws_idx];
        let mut x_cursor = self.config.outer_gap;
        let usable_h = (self.viewport.size.h - 2 * self.config.outer_gap).max(80);

        for col in &ws.columns {
            let col_w = col.resolved_width(self.viewport.size.w, self.config);
            let row_count = col.windows.len() as i32;
            let total_row_gaps = self.config.row_gap * (row_count - 1).max(0);
            let base_row_h = ((usable_h - total_row_gaps) / row_count.max(1)).max(64);
            let mut y_cursor = self.viewport.loc.y + self.config.outer_gap;

            for (row_idx, win_id) in col.windows.iter().enumerate() {
                let is_last = row_idx + 1 == col.windows.len();
                let row_h = if is_last {
                    (self.viewport.loc.y + self.viewport.size.h - self.config.outer_gap - y_cursor)
                        .max(64)
                } else {
                    base_row_h
                };

                if win_id == id {
                    return Some(Rectangle::new(
                        (
                            self.viewport.loc.x + x_cursor - ws.scroll_offset_x,
                            y_cursor,
                        )
                            .into(),
                        (col_w, row_h).into(),
                    ));
                }
                y_cursor += row_h + self.config.row_gap;
            }

            x_cursor += col_w + self.config.column_gap;
        }
        None
    }

    fn default_floating_rect(&self) -> Rectangle<i32, Logical> {
        let size: Size<i32, Logical> = (
            ((self.viewport.size.w * 7) / 10).max(240),
            ((self.viewport.size.h * 7) / 10).max(180),
        )
            .into();
        let loc: Point<i32, Logical> = (
            self.viewport.loc.x + (self.viewport.size.w - size.w) / 2,
            self.viewport.loc.y + (self.viewport.size.h - size.h) / 2,
        )
            .into();
        Rectangle::new(loc, size)
    }

    fn move_tiled_to_floating(&mut self, ws_idx: usize, id: &K, rect: Rectangle<i32, Logical>) {
        if let Some((col_idx, row_idx)) = self.workspaces[ws_idx].find_tiled(id) {
            self.workspaces[ws_idx].columns[col_idx]
                .windows
                .remove(row_idx);
            self.workspaces[ws_idx].clear_empty_columns();
        }
        self.workspaces[ws_idx].floating.push(FloatingEntry {
            id: id.clone(),
            rect,
        });
        self.workspaces[ws_idx].set_focused(Some(id.clone()));
        self.clamp_scroll(ws_idx);
    }

    fn find_window_workspace(&self, id: &K) -> Option<usize> {
        self.workspaces.iter().position(|ws| ws.contains(id))
    }

    fn remove_from_workspace(&mut self, ws_idx: usize, id: &K) {
        let was_focused = self.workspaces[ws_idx].focused.as_ref() == Some(id);
        self.workspaces[ws_idx].remove_from_history(id);
        if self.workspaces[ws_idx].fullscreen.as_ref() == Some(id) {
            self.workspaces[ws_idx].fullscreen = None;
        }
        if self.workspaces[ws_idx].maximized.as_ref() == Some(id) {
            self.workspaces[ws_idx].maximized = None;
        }

        if let Some((col_idx, row_idx)) = self.workspaces[ws_idx].find_tiled(id) {
            self.workspaces[ws_idx].columns[col_idx]
                .windows
                .remove(row_idx);
            self.workspaces[ws_idx].clear_empty_columns();
            if was_focused {
                let next = self.workspaces[ws_idx].pick_neighbor_after_tiled_removal(col_idx, row_idx);
                self.workspaces[ws_idx].set_focused(next);
            }
        } else if let Some(pos) = self.workspaces[ws_idx].find_floating(id) {
            self.workspaces[ws_idx].floating.remove(pos);
            if was_focused {
                let next = self.workspaces[ws_idx].most_recent_available_window();
                self.workspaces[ws_idx].set_focused(next);
            }
        }

        if let Some(ref focused) = self.workspaces[ws_idx].focused.clone()
            && let Some((col_idx, _)) = self.workspaces[ws_idx].find_tiled(focused)
        {
            self.ensure_column_visible(ws_idx, col_idx);
        } else {
            self.clamp_scroll(ws_idx);
        }
    }

    fn strip_span(&self, ws_idx: usize, target_col_idx: usize) -> Option<(i32, i32, i32)> {
        let ws = &self.workspaces[ws_idx];
        if ws.columns.is_empty() {
            return None;
        }
        let mut x = self.config.outer_gap;
        let mut found = None;
        for (idx, col) in ws.columns.iter().enumerate() {
            let col_w = col.resolved_width(self.viewport.size.w, self.config);
            if idx == target_col_idx {
                found = Some((x, x + col_w));
            }
            x += col_w;
            if idx + 1 < ws.columns.len() {
                x += self.config.column_gap;
            }
        }
        let total_w = x + self.config.outer_gap;
        found.map(|(left, right)| (left, right, total_w))
    }

    fn total_strip_width(&self, ws_idx: usize) -> i32 {
        let ws = &self.workspaces[ws_idx];
        if ws.columns.is_empty() {
            return 0;
        }
        let mut total = self.config.outer_gap * 2;
        for (idx, col) in ws.columns.iter().enumerate() {
            total += col.resolved_width(self.viewport.size.w, self.config);
            if idx + 1 < ws.columns.len() {
                total += self.config.column_gap;
            }
        }
        total
    }

    fn centered_scroll_bounds(&self, ws_idx: usize) -> (i32, i32) {
        let ws = &self.workspaces[ws_idx];
        let total_w = self.total_strip_width(ws_idx);
        let base_max = (total_w - self.viewport.size.w).max(0);
        if ws.columns.is_empty() {
            return (0, 0);
        }
        let first_w = ws.columns[0].resolved_width(self.viewport.size.w, self.config);
        let last_w = ws.columns[ws.columns.len() - 1].resolved_width(self.viewport.size.w, self.config);
        let first_center = self.config.outer_gap + first_w / 2;
        let last_center = (total_w - self.config.outer_gap) - last_w / 2;
        let min_scroll = (first_center - self.viewport.size.w / 2).min(0);
        let max_scroll = (last_center - self.viewport.size.w / 2).max(base_max);
        (min_scroll, max_scroll)
    }

    fn scroll_bounds(&self, ws_idx: usize) -> (i32, i32) {
        if self.config.center_on_focus {
            self.centered_scroll_bounds(ws_idx)
        } else {
            let max_scroll = (self.total_strip_width(ws_idx) - self.viewport.size.w).max(0);
            (0, max_scroll)
        }
    }

    fn clamp_scroll(&mut self, ws_idx: usize) {
        let (min_scroll, max_scroll) = self.scroll_bounds(ws_idx);
        let ws = &mut self.workspaces[ws_idx];
        ws.scroll_offset_x = ws.scroll_offset_x.clamp(min_scroll, max_scroll);
    }

    fn ensure_column_visible(&mut self, ws_idx: usize, col_idx: usize) {
        let Some((col_left, col_right, _total_w)) = self.strip_span(ws_idx, col_idx) else {
            self.workspaces[ws_idx].scroll_offset_x = 0;
            return;
        };
        let min_visible_left = col_left - self.config.outer_gap;
        let max_visible_right = col_right + self.config.outer_gap;
        let (min_scroll, max_scroll) = self.scroll_bounds(ws_idx);
        let ws = &mut self.workspaces[ws_idx];

        if self.config.center_on_focus {
            let col_center = (col_left + col_right) / 2;
            ws.scroll_offset_x =
                (col_center - self.viewport.size.w / 2).clamp(min_scroll, max_scroll);
        } else {
            if min_visible_left < ws.scroll_offset_x {
                ws.scroll_offset_x = min_visible_left;
            } else if max_visible_right > ws.scroll_offset_x + self.viewport.size.w {
                ws.scroll_offset_x = max_visible_right - self.viewport.size.w;
            }
            ws.scroll_offset_x = ws.scroll_offset_x.clamp(min_scroll, max_scroll);
        }
    }
}

fn normalize_viewport(viewport: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    Rectangle::new(
        viewport.loc,
        (viewport.size.w.max(160), viewport.size.h.max(120)).into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_engine(w: i32, h: i32) -> FlowEngine<u32> {
        FlowEngine::new(
            4,
            Rectangle::new((0, 0).into(), (w, h).into()),
            FlowConfig {
                default_column_width: ColumnWidthPreset::Half,
                ..FlowConfig::default()
            },
        )
    }

    #[test]
    fn default_flow_config_uses_80_percent_column_width() {
        let cfg = FlowConfig::default();
        assert_eq!(cfg.default_column_width, ColumnWidthPreset::Percent(80));
        let mut flow = FlowEngine::new(4, Rectangle::new((0, 0).into(), (1280, 800).into()), cfg);
        flow.insert_window(1);
        let p = flow.placement_for(&1).unwrap();
        assert_eq!(
            p.rect.size.w,
            ColumnWidthPreset::Percent(80).width_for_viewport(1280, cfg)
        );
    }

    #[test]
    fn two_half_columns_fit_side_by_side_without_scroll() {
        let mut flow = test_engine(1280, 800);
        flow.insert_window(1);
        flow.insert_window(2);

        assert_eq!(flow.active_scroll_offset(), 0);
        let placements = flow.compute_active_placements();
        assert_eq!(placements.len(), 2);
        assert_eq!(
            placements[0].rect,
            Rectangle::new((12, 12).into(), (622, 776).into())
        );
        assert_eq!(
            placements[1].rect,
            Rectangle::new((646, 12).into(), (622, 776).into())
        );
        assert!(!placements[0].focused);
        assert!(placements[1].focused);
    }

    #[test]
    fn third_column_scrolls_camera_and_focus_left_returns() {
        let mut flow = test_engine(1280, 800);
        flow.insert_window(1);
        flow.insert_window(2);
        flow.insert_window(3);

        // Col 2 extends to 1902 + 12 outer = 1914 -> scroll = 1914 - 1280 = 634
        assert_eq!(flow.active_scroll_offset(), 634);
        let p3 = flow.placement_for(&3).unwrap();
        assert_eq!(p3.rect, Rectangle::new((646, 12).into(), (622, 776).into()));

        assert_eq!(flow.focus_direction(FocusDirection::Left), Some(2));
        // Col 1 is already inside [12..1268] at offset 634, so camera holds steady.
        assert_eq!(flow.active_scroll_offset(), 634);

        assert_eq!(flow.focus_direction(FocusDirection::Left), Some(1));
        assert_eq!(flow.active_scroll_offset(), 0);
    }

    #[test]
    fn cycle_column_width_updates_presets_and_remainder() {
        let mut flow = test_engine(1280, 800);
        flow.insert_window(1);

        assert_eq!(
            flow.cycle_column_width(),
            Some(ColumnWidthPreset::TwoThirds)
        );
        assert_eq!(flow.placement_for(&1).unwrap().rect.size, (834, 776).into());

        assert_eq!(flow.cycle_column_width(), Some(ColumnWidthPreset::Full));
        assert_eq!(
            flow.placement_for(&1).unwrap().rect.size,
            (1256, 776).into()
        );

        assert_eq!(flow.cycle_column_width(), Some(ColumnWidthPreset::OneThird));
        assert_eq!(flow.placement_for(&1).unwrap().rect.size, (410, 776).into());
    }

    #[test]
    fn stack_and_expel_windows_preserve_vertical_focus_and_flush_bottom() {
        let mut flow = test_engine(1280, 801);
        flow.insert_window(1);
        flow.insert_window(2);

        // Stack window 2 into column 0 below window 1.
        assert!(flow.toggle_stack_with_left());
        let p1 = flow.placement_for(&1).unwrap();
        let p2 = flow.placement_for(&2).unwrap();
        assert_eq!(p1.rect.loc, (12, 12).into());
        assert_eq!(p2.rect.loc.x, 12);
        // Odd usable height (777 - 12 gap = 765): 382 + 12 + 383 = 777 -> bottom = 12 + 777 = 789 = 801 - 12.
        assert_eq!(p1.rect.size.h, 382);
        assert_eq!(p2.rect.size.h, 383);
        assert_eq!(p2.rect.loc.y + p2.rect.size.h, 801 - 12);

        assert_eq!(flow.focus_direction(FocusDirection::Up), Some(1));
        assert_eq!(flow.focus_direction(FocusDirection::Down), Some(2));

        // Expel window 2 back to its own column right of column 0.
        assert!(flow.toggle_stack_with_left());
        assert_eq!(flow.placement_for(&1).unwrap().rect.size, (622, 777).into());
        assert_eq!(flow.placement_for(&2).unwrap().rect.loc, (646, 12).into());
    }

    #[test]
    fn move_column_reorders_strip_and_keeps_focus() {
        let mut flow = test_engine(1280, 800);
        flow.insert_window(1);
        flow.insert_window(2);
        flow.insert_window(3);
        assert_eq!(flow.active_focused(), Some(3));

        assert!(flow.move_column(-1));
        assert!(flow.move_column(-1));
        assert!(!flow.move_column(-1));

        let placements = flow.compute_active_placements();
        let ids: Vec<u32> = placements.into_iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![3, 1, 2]);
        assert_eq!(flow.active_focused(), Some(3));
        assert_eq!(flow.active_scroll_offset(), 0);
    }

    #[test]
    fn floating_maximized_and_fullscreen_preserve_underlying_geometry() {
        let mut flow = test_engine(1280, 800);
        flow.insert_window(1);
        flow.insert_window(2);

        assert_eq!(flow.toggle_floating(&2), Some(true));
        assert!(flow.is_floating(&2));
        let custom_rect = Rectangle::new((200, 140).into(), (500, 360).into());
        assert!(flow.set_floating_rect(&2, custom_rect));
        assert_eq!(flow.placement_for(&2).unwrap().layer, WindowLayer::Floating);
        assert_eq!(flow.placement_for(&2).unwrap().rect, custom_rect);

        // Maximizing & unmaximizing a floating window restores its custom floating rect.
        assert!(flow.set_maximized(&2, true));
        assert_eq!(
            flow.placement_for(&2).unwrap().layer,
            WindowLayer::Maximized
        );
        assert_eq!(
            flow.placement_for(&2).unwrap().rect,
            Rectangle::new((0, 0).into(), (1280, 800).into())
        );
        assert!(flow.set_maximized(&2, false));
        assert_eq!(flow.placement_for(&2).unwrap().layer, WindowLayer::Floating);
        assert_eq!(flow.placement_for(&2).unwrap().rect, custom_rect);

        // Fullscreen on tiled window 1 restores exact tiled placement afterward.
        let tiled_before = flow.placement_for(&1).unwrap().rect;
        assert!(flow.set_fullscreen(&1, true));
        assert_eq!(
            flow.placement_for(&1).unwrap().layer,
            WindowLayer::Fullscreen
        );
        assert_eq!(
            flow.placement_for(&1).unwrap().rect,
            Rectangle::new((0, 0).into(), (1280, 800).into())
        );
        assert!(flow.set_fullscreen(&1, false));
        assert_eq!(flow.placement_for(&1).unwrap().layer, WindowLayer::Tiled);
        assert_eq!(flow.placement_for(&1).unwrap().rect, tiled_before);
    }

    #[test]
    fn workspaces_isolate_windows_and_move_focused_across_workspaces() {
        let mut flow = test_engine(1280, 800);
        flow.insert_window(1);
        flow.insert_window(2);

        assert!(flow.switch_workspace(1));
        assert_eq!(flow.active_workspace_index(), 1);
        assert!(flow.compute_active_placements().is_empty());

        flow.insert_window(3);
        assert_eq!(flow.compute_active_placements().len(), 1);

        assert!(flow.switch_workspace(0));
        assert_eq!(flow.active_focused(), Some(2));
        assert_eq!(flow.move_focused_to_workspace(2), Some(2));
        assert_eq!(flow.active_workspace_index(), 2);
        assert_eq!(flow.compute_active_placements().len(), 1);
        assert_eq!(flow.active_focused(), Some(2));

        assert!(flow.switch_workspace(0));
        assert_eq!(flow.compute_active_placements().len(), 1);
        assert_eq!(flow.active_focused(), Some(1));
    }

    #[test]
    fn flow_logical_geometry_matches_across_4k_150_and_5k_200_outputs() {
        // Both 4K@1.5x and 5K@2.0x map to a 2560x1440 logical desktop.
        let mut flow_4k = test_engine(2560, 1440);
        let mut flow_5k = test_engine(2560, 1440);
        for id in [10, 20, 30] {
            flow_4k.insert_window(id);
            flow_5k.insert_window(id);
        }
        assert_eq!(
            flow_4k.compute_active_placements(),
            flow_5k.compute_active_placements()
        );
        let p = flow_4k.placement_for(&20).unwrap();
        assert_eq!(p.rect.size, (1262, 1416).into());
    }

    #[test]
    fn center_focused_column_centers_middle_column_within_clamped_bounds() {
        let mut flow = test_engine(1280, 800);
        for id in [1, 2, 3, 4] {
            flow.insert_window(id);
        }
        assert!(flow.focus_window(&3));
        assert!(flow.center_focused_column());

        // Column 2 (id=3) left=12+622+12+622+12=1280, right=1280+622=1902, center=1591 -> 1591-640=951.
        assert_eq!(flow.active_scroll_offset(), 951);
        let p3 = flow.placement_for(&3).unwrap();
        assert!(p3.rect.loc.x >= 0 && p3.rect.loc.x + p3.rect.size.w <= 1280);

        // Edge columns also center symmetrically rather than clamping at 0.
        assert!(flow.focus_window(&1));
        assert!(flow.center_focused_column());
        let p1 = flow.placement_for(&1).unwrap();
        let center_x = p1.rect.loc.x + p1.rect.size.w / 2;
        assert!(
            (center_x - 640).abs() <= 1,
            "edge column 1 should center at viewport midpoint 640, got center_x={center_x}"
        );
    }

    #[test]
    fn set_viewports_returns_false_when_unchanged_and_true_on_change() {
        let mut flow = test_engine(1280, 800);
        let initial = Rectangle::new((0, 0).into(), (1280, 800).into());
        assert!(
            !flow.set_viewport(initial),
            "repeating identical viewport must be a no-op"
        );
        assert!(!flow.set_viewports(initial, initial));

        let bar_usable = Rectangle::new((0, 32).into(), (1280, 768).into());
        assert!(flow.set_viewports(bar_usable, initial));
        assert!(!flow.set_viewports(bar_usable, initial));

        let resized_full = Rectangle::new((0, 0).into(), (1920, 1080).into());
        assert!(flow.set_viewports(bar_usable, resized_full));
        assert!(!flow.set_viewports(bar_usable, resized_full));
    }

    #[test]
    fn set_config_updates_default_column_width_and_center_on_focus() {
        let mut flow = test_engine(1280, 800);
        flow.insert_window(1);
        flow.insert_window(2);
        flow.focus_window(&1);
        // Explicitly cycle column 0 away from Half to OneThird
        assert_eq!(
            flow.cycle_column_width(),
            Some(ColumnWidthPreset::TwoThirds)
        );
        assert_eq!(flow.cycle_column_width(), Some(ColumnWidthPreset::Full));
        assert_eq!(flow.cycle_column_width(), Some(ColumnWidthPreset::OneThird));

        // Changing default from Half -> TwoThirds updates column 1 (still on Half) and future windows,
        // while keeping column 0's explicit OneThird preset intact.
        flow.set_config(FlowConfig {
            default_column_width: ColumnWidthPreset::TwoThirds,
            center_on_focus: true,
            ..FlowConfig::default()
        });
        let p1 = flow.placement_for(&1).unwrap();
        let p2 = flow.placement_for(&2).unwrap();
        assert_eq!(
            p1.rect.size.w,
            ColumnWidthPreset::OneThird.width_for_viewport(1280, flow.config())
        );
        assert_eq!(
            p2.rect.size.w,
            ColumnWidthPreset::TwoThirds.width_for_viewport(1280, flow.config())
        );

        flow.insert_window(3);
        let p3 = flow.placement_for(&3).unwrap();
        assert_eq!(
            p3.rect.size.w,
            ColumnWidthPreset::TwoThirds.width_for_viewport(1280, flow.config())
        );

        // Focusing middle column 1 with center_on_focus centers it within the viewport.
        assert!(flow.focus_window(&2));
        assert!(flow.active_scroll_offset() > 0);
    }

    #[test]
    fn center_on_focus_centers_single_and_edge_columns_and_percent_presets_work() {
        let mut flow = FlowEngine::new(
            4,
            Rectangle::new((0, 0).into(), (1280, 800).into()),
            FlowConfig {
                default_column_width: ColumnWidthPreset::from_percent(40).unwrap(),
                center_on_focus: true,
                ..FlowConfig::default()
            },
        );
        flow.insert_window(1);
        let p1 = flow.placement_for(&1).unwrap();
        let expected_w = ColumnWidthPreset::Percent(40).width_for_viewport(1280, flow.config());
        assert_eq!(p1.rect.size.w, expected_w);
        assert!(
            (p1.rect.loc.x + p1.rect.size.w / 2 - 640).abs() <= 1,
            "single column must be horizontally centered when center_on_focus=true, rect={:?}",
            p1.rect
        );

        // Toggle center_on_focus dynamically -> shifts immediately to centered / left-aligned.
        flow.set_config(FlowConfig {
            center_on_focus: false,
            ..flow.config()
        });
        assert_eq!(flow.active_scroll_offset(), 0);
        flow.set_config(FlowConfig {
            center_on_focus: true,
            ..flow.config()
        });
        assert!(flow.active_scroll_offset() < 0);
    }

    #[test]
    fn toggle_floating_and_set_floating_rect_updates_placement() {
        let mut flow = FlowEngine::new(
            2,
            Rectangle::new((0, 0).into(), (1920, 1080).into()),
            FlowConfig::default(),
        );
        flow.insert_window(1);
        assert!(!flow.is_floating(&1));
        assert_eq!(flow.toggle_floating(&1), Some(true));
        assert!(flow.is_floating(&1));

        let compact = Rectangle::new((1332, 194).into(), (560, 680).into());
        assert!(flow.set_floating_rect(&1, compact));
        let placement = flow.placement_for(&1).unwrap();
        assert_eq!(placement.layer, WindowLayer::Floating);
        assert_eq!(placement.rect, compact);

        assert_eq!(flow.toggle_floating(&1), Some(false));
        assert!(!flow.is_floating(&1));
    }

    #[test]
    fn tiled_column_linear_width_persists_across_moves_and_ignores_floating() {
        let mut flow = FlowEngine::new(
            4,
            Rectangle::new((0, 0).into(), (1280, 800).into()),
            FlowConfig::default(),
        );
        flow.insert_window(1);
        flow.insert_window(2);

        // Linear resize keeps window 1 tiled with exact pixel width
        assert_eq!(flow.set_tiled_column_width_px(&1, 820, false), Some(820));
        let p1 = flow.placement_for(&1).unwrap();
        assert_eq!(p1.layer, WindowLayer::Tiled);
        assert_eq!(p1.rect.size.w, 820);
        assert!(!flow.is_floating(&1));

        // Anchoring right edge while scroll headroom exists keeps right edge fixed
        let _ = flow.focus_window(&2);
        let before2 = flow.placement_for(&2).unwrap();
        let before2_right = before2.rect.loc.x + before2.rect.size.w;
        assert_eq!(flow.set_tiled_column_width_px(&2, 610, true), Some(610));
        let after2 = flow.placement_for(&2).unwrap();
        assert_eq!(after2.rect.size.w, 610);
        assert_eq!(after2.rect.loc.x + after2.rect.size.w, before2_right);

        // Preserved when moved to workspace 3, and cleared on cycle_column_width
        assert_eq!(flow.move_focused_to_workspace(2), Some(2));
        assert_eq!(flow.active_workspace_index(), 2);
        assert_eq!(flow.placement_for(&2).unwrap().rect.size.w, 610);
        assert!(flow.cycle_column_width().is_some());
        assert_ne!(flow.placement_for(&2).unwrap().rect.size.w, 610);

        // Floating window returns None for tiled column resize
        assert_eq!(flow.toggle_floating(&2), Some(true));
        assert_eq!(flow.set_tiled_column_width_px(&2, 500, false), None);
    }

    #[test]
    fn extract_and_insert_across_engines_preserves_layer_and_rescues_all() {
        let mut left = FlowEngine::new(
            4,
            Rectangle::new((0, 0).into(), (2560, 1440).into()),
            FlowConfig::default(),
        );
        let mut right = FlowEngine::new(
            4,
            Rectangle::new((2560, 0).into(), (1920, 1080).into()),
            FlowConfig::default(),
        );

        left.insert_window(1);
        assert_eq!(left.set_tiled_column_width_px(&1, 900, false), Some(900));
        left.insert_window(2);
        assert_eq!(left.toggle_floating(&2), Some(true));
        assert!(left.set_floating_rect(&2, Rectangle::new((200, 150).into(), (800, 600).into())));
        assert!(left.set_maximized(&2, true));

        // Move floating+maximized window 2 to right output active workspace
        let ext2 = left.extract_window(&2).expect("extract window 2");
        assert_eq!(ext2.layer, WindowLayer::Maximized);
        assert!(ext2.was_floating_before_override);
        right.insert_extracted_window(2, ext2, None);

        let p2 = right.placement_for(&2).expect("placed on right");
        assert_eq!(p2.layer, WindowLayer::Maximized);
        assert_eq!(p2.rect, Rectangle::new((2560, 0).into(), (1920, 1080).into()));
        // Unmaximize preserves floating nature inside right viewport
        assert!(right.set_maximized(&2, false));
        let p2_float = right.placement_for(&2).expect("floating after unmax");
        assert_eq!(p2_float.layer, WindowLayer::Floating);
        assert_eq!(p2_float.rect.size, (800, 600).into());
        assert!(p2_float.rect.loc.x >= 2560);

        // Move tiled window 1 to right output
        let ext1 = left.extract_window(&1).expect("extract window 1");
        assert_eq!(ext1.layer, WindowLayer::Tiled);
        assert_eq!(ext1.custom_width_px, Some(900));
        right.insert_extracted_window(1, ext1, None);
        let p1 = right.placement_for(&1).expect("tiled on right");
        assert_eq!(p1.layer, WindowLayer::Tiled);
        assert_eq!(p1.rect.size.w, 900);

        // Cross-output drag floating handoff places window at exact global coords
        let drag_rect = Rectangle::new((100, 200).into(), (500, 400).into());
        right.extract_window(&2);
        left.insert_floating_window_at(2, drag_rect);
        let p2_drag = left.placement_for(&2).expect("dragged floating");
        assert_eq!(p2_drag.rect, drag_rect);

        // Rescue drains all workspaces cleanly
        right.switch_workspace(2);
        right.insert_window(3);
        let rescued = right.take_all_windows_for_rescue();
        assert_eq!(rescued.len(), 2);
        assert!(right.workspace_window_counts().iter().all(|&c| c == 0));
    }

    #[test]
    fn ensure_floating_preserving_restores_scroll_and_focus() {
        let vp = Rectangle::new((0, 0).into(), (1280, 800).into());
        let mut flow = FlowEngine::new(3, vp, FlowConfig::default());
        flow.insert_window(1);
        flow.insert_window(2);
        assert!(flow.focus_window(&1));
        let prev_scroll = flow.active_scroll_offset();
        let prev_focus = flow.active_focused().expect("focused window 1");

        // Inserting window 3 scrolls the strip away from window 1
        flow.insert_window(3);
        assert_ne!(flow.active_scroll_offset(), prev_scroll);
        assert_eq!(flow.active_focused(), Some(3));

        // Promoting window 3 while preserving scroll & fallback focus restores both
        assert!(flow.ensure_floating_preserving(
            &3,
            Some(Rectangle::new((100, 100).into(), (240, 52).into())),
            false,
            Some(prev_scroll),
            Some(&prev_focus),
        ));
        assert!(flow.is_floating(&3));
        assert_eq!(flow.active_scroll_offset(), prev_scroll);
        assert_eq!(flow.active_focused(), Some(1));
    }

    #[test]
    fn closing_floating_dialog_restores_previous_tiled_column_and_scroll() {
        let vp = Rectangle::new((0, 0).into(), (1280, 800).into());
        let mut flow = FlowEngine::new(3, vp, FlowConfig::default());

        // Three tiled columns: column 1 (other app), column 2, column 3 (wemeet on the right)
        flow.insert_window(1);
        flow.insert_window(2);
        flow.insert_window(3);
        let w3_scroll = flow.active_scroll_offset();
        assert!(w3_scroll > 0);
        assert_eq!(flow.active_focused(), Some(3));

        // Open floating settings dialog while keeping wemeet's column scroll
        flow.insert_window(10);
        assert!(flow.ensure_floating_preserving(
            &10,
            Some(Rectangle::new((140, 80).into(), (900, 620).into())),
            true,
            Some(w3_scroll),
            None,
        ));
        assert_eq!(flow.active_focused(), Some(10));
        assert_eq!(flow.active_scroll_offset(), w3_scroll);

        // Nested floating child dialog opened over settings
        flow.insert_window(11);
        assert!(flow.ensure_floating_preserving(
            &11,
            Some(Rectangle::new((340, 200).into(), (420, 260).into())),
            true,
            Some(w3_scroll),
            None,
        ));
        assert_eq!(flow.active_focused(), Some(11));

        // Closing nested floating dialog returns to settings
        assert_eq!(flow.remove_window(&11), Some(10));
        assert_eq!(flow.active_scroll_offset(), w3_scroll);

        // Closing settings returns to w3 (NOT leftmost column 1) and keeps scroll position
        assert_eq!(flow.remove_window(&10), Some(3));
        assert_eq!(flow.active_scroll_offset(), w3_scroll);
    }
}
