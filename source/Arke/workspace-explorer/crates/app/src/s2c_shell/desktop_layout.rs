//! R3 (desktop icons cannot be moved): persisted free/grid icon positions for the Progman desktop.
//! OWNER: desktop team. Internal to desktop.rs; no cross-team contract.
//!
//! Everything in here is pure (no Win32 calls besides file I/O for persistence), so the whole
//! Win7 placement model is unit-testable:
//! - positions are persisted per stable key (classic icons by CLSID GUID, files by lowercase
//!   full path) in DIPs relative to the work-area origin, so they survive DPI / resolution /
//!   taskbar-edge changes and are clamped back into the visible grid on load;
//! - "将图标与网格对齐" snaps to the nearest free cell, drops onto an occupied cell swap (single
//!   icon) or shift the occupant to the nearest free cell (multi-selection);
//! - "自动排列图标" keeps icons packed column-major; dragging reorders;
//! - choosing a sort order re-flows all icons column-major in the new order.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Current on-disk schema version of `desktop_layout.json`.
pub const LAYOUT_VERSION: u32 = 1;

/// Persisted desktop view settings + icon positions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutFile {
    pub version: u32,
    /// "自动排列图标" (Win7 default: off).
    pub auto_arrange: bool,
    /// "将图标与网格对齐" (Win7 default: on).
    pub snap_to_grid: bool,
    /// 0 = small, 1 = medium, 2 = large.
    pub icon_size: u8,
    /// 0 = name, 1 = kind, 2 = modified.
    pub sort: u8,
    /// Stable key -> `[x, y]` in DIPs relative to the work-area origin.
    pub positions: BTreeMap<String, [i32; 2]>,
}

impl Default for LayoutFile {
    fn default() -> Self {
        Self {
            version: LAYOUT_VERSION,
            auto_arrange: false,
            snap_to_grid: true,
            icon_size: 1,
            sort: 0,
            positions: BTreeMap::new(),
        }
    }
}

/// `%LOCALAPPDATA%\S2C\desktop_layout.json` (fallback `%USERPROFILE%\AppData\Local\...`).
pub fn default_layout_path() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("LOCALAPPDATA")
        && !v.trim().is_empty()
    {
        return Some(
            PathBuf::from(v.trim())
                .join("S2C")
                .join("desktop_layout.json"),
        );
    }
    if let Ok(v) = std::env::var("USERPROFILE")
        && !v.trim().is_empty()
    {
        return Some(
            PathBuf::from(v.trim())
                .join(r"AppData\Local\S2C")
                .join("desktop_layout.json"),
        );
    }
    None
}

/// Loads the layout file; any missing / corrupt file yields Win7 defaults (never panics).
pub fn load_from(path: &Path) -> LayoutFile {
    let Ok(bytes) = std::fs::read(path) else {
        return LayoutFile::default();
    };
    let mut lf: LayoutFile = serde_json::from_slice(&bytes).unwrap_or_default();
    if lf.icon_size > 2 {
        lf.icon_size = 1;
    }
    if lf.sort > 2 {
        lf.sort = 0;
    }
    lf.version = LAYOUT_VERSION;
    lf
}

/// Atomically writes the layout (`.tmp` + rename) so a crash mid-write never corrupts it.
pub fn save_to(path: &Path, lf: &LayoutFile) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "layout path has no parent".to_owned())?;
    std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    let json = serde_json::to_vec_pretty(lf).map_err(|e| format!("serialize layout: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("rename {}: {e}", path.display())
        })?;
    }
    Ok(())
}

pub fn load() -> LayoutFile {
    default_layout_path().map_or_else(LayoutFile::default, |p| load_from(&p))
}

pub fn save(lf: &LayoutFile) -> Result<(), String> {
    let p = default_layout_path().ok_or_else(|| "no LOCALAPPDATA".to_owned())?;
    save_to(&p, lf)
}

/// Stable layout key for a file-system desktop item: lowercase full path.
pub fn file_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// px -> DIP.
pub fn to_dip(px: i32, dpi: i32) -> i32 {
    let dpi = dpi.max(1);
    let v = i64::from(px) * 96;
    let d = i64::from(dpi);
    (if v >= 0 {
        (v + d / 2) / d
    } else {
        (v - d / 2) / d
    })
    .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// DIP -> px.
pub fn from_dip(dip: i32, dpi: i32) -> i32 {
    let v = i64::from(dip) * i64::from(dpi.max(1));
    (if v >= 0 { (v + 48) / 96 } else { (v - 48) / 96 })
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// A monitor's usable rectangle and its place in the desktop's column-major
/// sequence. Work areas stay separate. The bounding virtual screen includes
/// gaps with no physical display, and cannot safely be used as a drop target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Region {
    area: (i32, i32, i32, i32),
    origin: (i32, i32),
    cols: i32,
    rows: i32,
    first_col: i32,
    first_slot: i32,
}

impl Region {
    fn end_col(self) -> i32 {
        self.first_col.saturating_add(self.cols)
    }
    fn end_slot(self) -> i32 {
        self.first_slot
            .saturating_add(self.cols.saturating_mul(self.rows))
    }

    fn clamped(self, point: (i32, i32), cell: (i32, i32)) -> (i32, i32) {
        let (left, top, right, bottom) = self.area;
        (
            point.0.clamp(left, (right - cell.0).max(left)),
            point.1.clamp(top, (bottom - cell.1).max(top)),
        )
    }
}

fn distance(a: (i32, i32), b: (i32, i32)) -> u64 {
    let dx = u64::from(a.0.abs_diff(b.0));
    let dy = u64::from(a.1.abs_diff(b.1));
    (dx * dx).saturating_add(dy * dy)
}

/// Icon grid in client pixels. `origin` is the top-left of cell (0, 0); cells are `cell` sized and
/// repeat every `pitch`. `area` is the visible work area (client coordinates).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub area_left: i32,
    pub area_top: i32,
    pub area_right: i32,
    pub area_bottom: i32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub pitch_x: i32,
    pub pitch_y: i32,
    pub cell_w: i32,
    pub cell_h: i32,
    pub cols: i32,
    pub rows: i32,
    secondary: Vec<Region>,
}

impl Grid {
    /// Builds the grid for a work area (client px). `pad` is the margin before cell (0,0),
    /// `cell` the icon cell size, `gap` the space between cells. `bottom_reserve` keeps the last
    /// row clear of e.g. Safe Mode watermarks.
    pub fn new(
        area: (i32, i32, i32, i32),
        pad: (i32, i32),
        cell: (i32, i32),
        gap: (i32, i32),
        bottom_reserve: i32,
    ) -> Self {
        let (l, t, r, b) = area;
        let cell_w = cell.0.max(1);
        let cell_h = cell.1.max(1);
        let pitch_x = (cell_w + gap.0).max(1);
        let pitch_y = (cell_h + gap.1).max(1);
        let origin_x = l + pad.0;
        let origin_y = t + pad.1;
        let usable_w = (r - origin_x).max(cell_w);
        let usable_h = (b - bottom_reserve - origin_y).max(cell_h);
        let cols = ((usable_w - cell_w) / pitch_x + 1).max(1);
        let rows = ((usable_h - cell_h) / pitch_y + 1).max(1);
        Self {
            area_left: l,
            area_top: t,
            area_right: r,
            area_bottom: b,
            origin_x,
            origin_y,
            pitch_x,
            pitch_y,
            cell_w,
            cell_h,
            cols,
            rows,
            secondary: Vec::new(),
        }
    }

    fn primary(&self) -> Region {
        Region {
            area: (
                self.area_left,
                self.area_top,
                self.area_right,
                self.area_bottom,
            ),
            origin: (self.origin_x, self.origin_y),
            cols: self.cols,
            rows: self.rows,
            first_col: 0,
            first_slot: 0,
        }
    }

    fn regions(&self) -> impl Iterator<Item = Region> + '_ {
        std::iter::once(self.primary()).chain(self.secondary.iter().copied())
    }

    pub fn work_areas(&self) -> impl Iterator<Item = (i32, i32, i32, i32)> + '_ {
        self.regions().map(|region| region.area)
    }

    pub fn add_monitor(&mut self, other: &Self) {
        let mut region = other.primary();
        let (_, _, right, bottom) = region.area;
        if self.work_areas().any(|area| area == region.area)
            || region.origin.0.saturating_add(self.cell_w) > right
            || region.origin.1.saturating_add(self.cell_h) > bottom
            || (self.cell_w, self.cell_h, self.pitch_x, self.pitch_y)
                != (other.cell_w, other.cell_h, other.pitch_x, other.pitch_y)
        {
            return;
        }
        let previous = self
            .secondary
            .last()
            .copied()
            .unwrap_or_else(|| self.primary());
        region.first_col = previous.end_col();
        region.first_slot = previous.end_slot();
        self.secondary.push(region);
    }

    fn for_column(&self, column: i32) -> Region {
        self.regions()
            .find(|r| column < r.end_col())
            .unwrap_or_else(|| self.primary())
    }

    fn nearest_region(&self, p: (i32, i32)) -> Region {
        self.regions()
            .min_by_key(|r| distance(p, r.clamped(p, (self.cell_w, self.cell_h))))
            .unwrap_or_else(|| self.primary())
    }

    pub fn capacity(&self) -> i32 {
        self.secondary
            .last()
            .copied()
            .unwrap_or_else(|| self.primary())
            .end_slot()
    }

    /// A logical column belongs to just one monitor, even if the corresponding
    /// physical monitors are vertically stacked or use different resolutions.
    pub fn cell_pos(&self, c: (i32, i32)) -> (i32, i32) {
        let region = self.for_column(c.0);
        (
            region.origin.0 + (c.0 - region.first_col) * self.pitch_x,
            region.origin.1 + c.1 * self.pitch_y,
        )
    }

    pub fn nearest_cell(&self, p: (i32, i32)) -> (i32, i32) {
        let region = self.nearest_region(p);
        let fx = p.0.saturating_sub(region.origin.0) as f32 / self.pitch_x as f32;
        let fy = p.1.saturating_sub(region.origin.1) as f32 / self.pitch_y as f32;
        (
            region.first_col + (fx.round() as i32).clamp(0, region.cols - 1),
            (fy.round() as i32).clamp(0, region.rows - 1),
        )
    }

    /// Overflow stacks at the last available cell. Clamp before narrowing.
    pub fn seq_cell(&self, i: usize) -> (i32, i32) {
        let slot = i.min((self.capacity() - 1) as usize) as i32;
        let region = self
            .regions()
            .find(|r| slot < r.end_slot())
            .unwrap_or_else(|| self.primary());
        let index = slot - region.first_slot;
        (region.first_col + index / region.rows, index % region.rows)
    }

    pub fn seq_index(&self, c: (i32, i32)) -> i32 {
        let region = self.for_column(c.0);
        region.first_slot + (c.0 - region.first_col) * region.rows + c.1
    }

    /// Keep the entire icon in the closest real work area.
    pub fn clamp_free(&self, p: (i32, i32)) -> (i32, i32) {
        self.nearest_region(p)
            .clamped(p, (self.cell_w, self.cell_h))
    }

    fn overlaps(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        (a.0 - b.0).abs() < self.cell_w && (a.1 - b.1).abs() < self.cell_h
    }

    pub fn cell_free(&self, c: (i32, i32), placed: &[(i32, i32)]) -> bool {
        let p = self.cell_pos(c);
        !placed.iter().any(|q| self.overlaps(p, *q))
    }

    /// First free cell in column-major order (Win7 "new items take the first free cell").
    pub fn first_free(&self, placed: &[(i32, i32)]) -> (i32, i32) {
        (0..self.capacity() as usize)
            .map(|i| self.seq_cell(i))
            .find(|c| self.cell_free(*c, placed))
            .unwrap_or_else(|| self.seq_cell(usize::MAX))
    }

    /// Prefer vacant cells on the destination monitor, then physical distance.
    pub fn nearest_free(&self, c: (i32, i32), placed: &[(i32, i32)]) -> (i32, i32) {
        if self.cell_free(c, placed) {
            return c;
        }
        let mut best = None;
        let dest = self.for_column(c.0);
        let target = self.cell_pos(c);
        for i in 0..self.capacity() as usize {
            let cand = self.seq_cell(i);
            let d = (
                self.for_column(cand.0) != dest,
                distance(self.cell_pos(cand), target),
            );
            if best.is_some_and(|(_, bd)| d >= bd) {
                continue;
            }
            if self.cell_free(cand, placed) {
                best = Some((cand, d));
            }
        }
        best.map_or(c, |(b, _)| b)
    }

    /// Persisted DIP (relative to work-area origin) -> client px.
    pub fn dip_to_px(&self, dip: [i32; 2], dpi: i32) -> (i32, i32) {
        (
            self.area_left.saturating_add(from_dip(dip[0], dpi)),
            self.area_top.saturating_add(from_dip(dip[1], dpi)),
        )
    }

    /// Client px -> persisted DIP (relative to work-area origin).
    pub fn px_to_dip(&self, p: (i32, i32), dpi: i32) -> [i32; 2] {
        [
            to_dip(p.0 - self.area_left, dpi),
            to_dip(p.1 - self.area_top, dpi),
        ]
    }
}

/// Packs `n` icons column-major from cell (0,0).
pub fn reflow_sequential(n: usize, grid: &Grid) -> Vec<(i32, i32)> {
    (0..n).map(|i| grid.cell_pos(grid.seq_cell(i))).collect()
}

/// Computes client-px positions for `keys` (in scan/sort order).
/// - auto-arrange: items with saved positions keep their relative column-major order, new items
///   are appended, then everything is packed;
/// - otherwise: saved positions are converted, clamped into the work area and (with snap) moved to
///   the nearest free cell; new items take the first free cell.
pub fn arrange(
    keys: &[String],
    saved: &BTreeMap<String, [i32; 2]>,
    grid: &Grid,
    dpi: i32,
    auto_arrange: bool,
    snap: bool,
) -> Vec<(i32, i32)> {
    if auto_arrange {
        let mut order: Vec<(i32, usize)> = keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let rank = saved.get(k).map_or(i32::MAX, |d| {
                    grid.seq_index(grid.nearest_cell(grid.dip_to_px(*d, dpi)))
                });
                (rank, i)
            })
            .collect();
        order.sort_unstable();
        let mut out = vec![(0, 0); keys.len()];
        for (seq, (_, i)) in order.into_iter().enumerate() {
            out[i] = grid.cell_pos(grid.seq_cell(seq));
        }
        return out;
    }
    let mut out: Vec<Option<(i32, i32)>> = vec![None; keys.len()];
    let mut placed: Vec<(i32, i32)> = Vec::with_capacity(keys.len());
    for (i, k) in keys.iter().enumerate() {
        let Some(d) = saved.get(k) else {
            continue;
        };
        let px = grid.dip_to_px(*d, dpi);
        let pos = if snap {
            let c = grid.nearest_free(grid.nearest_cell(px), &placed);
            grid.cell_pos(c)
        } else {
            grid.clamp_free(px)
        };
        placed.push(pos);
        out[i] = Some(pos);
    }
    for slot in &mut out {
        if slot.is_none() {
            let pos = grid.cell_pos(grid.first_free(&placed));
            placed.push(pos);
            *slot = Some(pos);
        }
    }
    out.into_iter()
        .map(|p| p.unwrap_or((grid.origin_x, grid.origin_y)))
        .collect()
}

/// Applies a drag of `moving` (indices into `positions`) by `delta` px.
/// - free mode: moved icons are just clamped into the work area;
/// - snap mode: moved icons snap to the nearest cell; a single icon dropped onto an occupied cell
///   swaps with the occupant, otherwise occupants shift to the nearest free cell;
/// - auto-arrange: dropped icons are inserted before the icon at the target cell and everything
///   is re-packed column-major.
pub fn apply_drop(
    positions: &mut [(i32, i32)],
    moving: &[usize],
    delta: (i32, i32),
    grid: &Grid,
    snap: bool,
    auto_arrange: bool,
) {
    let n = positions.len();
    let mut is_moving = vec![false; n];
    for &i in moving {
        if i < n {
            is_moving[i] = true;
        }
    }
    let moving: Vec<usize> = (0..n).filter(|i| is_moving[*i]).collect();
    if moving.is_empty() {
        return;
    }
    if !snap && !auto_arrange {
        for &i in &moving {
            let p = positions[i];
            positions[i] = grid.clamp_free((p.0 + delta.0, p.1 + delta.1));
        }
        return;
    }
    let original = positions.to_vec();
    // 1. Target cells for the dragged icons (never two on the same cell).
    let mut taken: Vec<(i32, i32)> = Vec::with_capacity(moving.len());
    for &i in &moving {
        let p = original[i];
        let want = grid.nearest_cell((p.0 + delta.0, p.1 + delta.1));
        let c = if taken.contains(&want) {
            let taken_px: Vec<(i32, i32)> = taken.iter().map(|c| grid.cell_pos(*c)).collect();
            grid.nearest_free(want, &taken_px)
        } else {
            want
        };
        taken.push(c);
        positions[i] = grid.cell_pos(c);
    }
    if auto_arrange {
        // Insert dropped icons before whatever sits on the target cell, then pack.
        let mut order: Vec<(i32, u8, usize)> = (0..n)
            .map(|i| {
                let c = grid.nearest_cell(positions[i]);
                (grid.seq_index(c), u8::from(!is_moving[i]), i)
            })
            .collect();
        order.sort_unstable();
        for (seq, (_, _, i)) in order.into_iter().enumerate() {
            positions[i] = grid.cell_pos(grid.seq_cell(seq));
        }
        return;
    }
    // 2. Resolve occupants of the target cells.
    let single_origin = (moving.len() == 1).then(|| grid.nearest_cell(original[moving[0]]));
    let target_px: Vec<(i32, i32)> = taken.iter().map(|c| grid.cell_pos(*c)).collect();
    let mut placed: Vec<(i32, i32)> = target_px.clone();
    let mut displaced: Vec<usize> = Vec::new();
    for i in 0..n {
        if is_moving[i] {
            continue;
        }
        if target_px.iter().any(|t| grid.overlaps(*t, original[i])) {
            displaced.push(i);
        } else {
            placed.push(original[i]);
        }
    }
    for i in displaced {
        let swap_ok = single_origin.filter(|o| grid.cell_free(*o, &placed));
        let c =
            swap_ok.unwrap_or_else(|| grid.nearest_free(grid.nearest_cell(original[i]), &placed));
        let pos = grid.cell_pos(c);
        positions[i] = pos;
        placed.push(pos);
    }
}

/// Writes positions back into the persisted map (DIP relative to work-area origin). With `whole`,
/// `keys` is every item there is, and the places of those that no longer exist are dropped.
pub fn record_all(
    saved: &mut BTreeMap<String, [i32; 2]>,
    keys: &[String],
    positions: &[(i32, i32)],
    grid: &Grid,
    dpi: i32,
    whole: bool,
) {
    if whole {
        saved.retain(|k, _| keys.iter().any(|x| x == k));
    }
    for (k, p) in keys.iter().zip(positions) {
        saved.insert(k.clone(), grid.px_to_dip(*p, dpi));
    }
}

/// Records only items that had no saved position yet (new items keep their first free cell when
/// other icons are added later). Clamped items keep their original saved position so they return
/// when the resolution goes back up. Returns `true` if anything changed.
pub fn record_new(
    saved: &mut BTreeMap<String, [i32; 2]>,
    keys: &[String],
    positions: &[(i32, i32)],
    grid: &Grid,
    dpi: i32,
) -> bool {
    let mut changed = false;
    for (k, p) in keys.iter().zip(positions) {
        if !saved.contains_key(k) {
            saved.insert(k.clone(), grid.px_to_dip(*p, dpi));
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Grid {
        // 1000x500 work area, 100x100 cells, no gaps, no padding -> 10 cols x 5 rows.
        Grid::new((0, 0, 1000, 500), (0, 0), (100, 100), (0, 0), 0)
    }

    fn keys(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("k{i}")).collect()
    }

    #[test]
    fn desktop_layout_grid_dimensions_and_snap() {
        let g = grid();
        assert_eq!((g.cols, g.rows), (10, 5));
        assert_eq!(g.nearest_cell((149, 251)), (1, 3));
        assert_eq!(g.nearest_cell((-500, 9_999)), (0, 4));
        assert_eq!(g.seq_cell(7), (1, 2));
        assert_eq!(g.seq_index((1, 2)), 7);
        assert_eq!(g.seq_cell(10_000), (9, 4));
    }

    #[test]
    fn secondary_monitor_positions_survive_negative_origin_and_reconnect() {
        // Client x=600 is the primary monitor's screen coordinate x=0.
        let primary = Grid::new((600, 0, 1600, 500), (0, 0), (100, 100), (0, 0), 0);
        let left = Grid::new((0, 100, 600, 500), (0, 0), (100, 100), (0, 0), 0);
        let mut grid = primary.clone();
        grid.add_monitor(&left);
        grid.add_monitor(&left);
        assert_eq!(grid.capacity(), 50 + 24);
        let mut positions = vec![(600, 0), (800, 100)];
        apply_drop(&mut positions, &[1], (-600, 200), &grid, true, false);
        assert_eq!(positions[1], (200, 300));
        let names = keys(2);
        let mut saved = BTreeMap::new();
        record_all(&mut saved, &names, &positions, &grid, 96, true);
        assert_eq!(saved[&names[1]], [-400, 300]);
        let unplugged = arrange(&names, &saved, &primary, 96, false, true);
        assert_eq!(unplugged[1], (600, 300));
        assert!(!record_new(&mut saved, &names, &unplugged, &primary, 96));
        assert_eq!(arrange(&names, &saved, &grid, 96, false, true), positions);
        assert_eq!(grid.cell_pos(grid.seq_cell(50)), (0, 100));
        assert_eq!(grid.cell_pos(grid.seq_cell(usize::MAX)), (500, 400));
        for i in 0..grid.capacity() {
            let c = grid.seq_cell(i as usize);
            assert_eq!(grid.seq_index(c), i);
            assert_eq!(grid.nearest_cell(grid.cell_pos(c)), c);
        }
    }

    #[test]
    fn free_drops_cannot_land_in_virtual_screen_gaps_or_appbar_space() {
        let mut grid = grid();
        let lower = Grid::new((400, 600, 1000, 860), (0, 0), (100, 100), (0, 0), 0);
        grid.add_monitor(&lower);
        assert_eq!(grid.clamp_free((748, 729)), (748, 729));
        assert_eq!(grid.clamp_free((761, 861)), (761, 760));
        assert_eq!(grid.clamp_free((132, 518)), (132, 400));
        assert_eq!(grid.clamp_free((776, 581)), (776, 600));
        assert_eq!(grid.clamp_free((i32::MIN, i32::MIN)), (0, 0));
        let mut positions = vec![(0, 0), (700, 700)];
        apply_drop(&mut positions, &[0], (700, 700), &grid, true, false);
        assert_eq!(positions, [(700, 700), (0, 0)]);
    }

    #[test]
    fn desktop_layout_dip_roundtrip_across_dpi() {
        for dpi in [96, 120, 144, 192] {
            for v in [0, 1, 37, 108, 1000] {
                let px = from_dip(v, dpi);
                assert!((to_dip(px, dpi) - v).abs() <= 1, "dpi {dpi} v {v}");
            }
        }
        assert_eq!(from_dip(100, 192), 200);
        assert_eq!(to_dip(200, 192), 100);
    }

    #[test]
    fn desktop_layout_new_items_take_first_free_cell() {
        let g = grid();
        let k = keys(3);
        let mut saved = BTreeMap::new();
        saved.insert("k0".to_owned(), [0, 0]);
        saved.insert("k1".to_owned(), [0, 200]); // cell (0,2)
        let pos = arrange(&k, &saved, &g, 96, false, true);
        assert_eq!(pos[0], (0, 0));
        assert_eq!(pos[1], (0, 200));
        assert_eq!(pos[2], (0, 100), "new item fills the first free cell (0,1)");
    }

    #[test]
    fn desktop_layout_positions_clamp_into_smaller_work_area() {
        let g = grid();
        let k = keys(2);
        let mut saved = BTreeMap::new();
        saved.insert("k0".to_owned(), [3000, 3000]); // off-screen after a resolution drop
        saved.insert("k1".to_owned(), [-400, 50]);
        let pos = arrange(&k, &saved, &g, 96, false, true);
        assert_eq!(pos[0], (900, 400));
        assert_eq!(pos[1], (0, 100));
        let free = arrange(&k, &saved, &g, 96, false, false);
        assert_eq!(free[0], (900, 400));
        assert_eq!(free[1], (0, 50));
        // Doubling DPI maps 300 DIP to 600 px.
        let mut s2 = BTreeMap::new();
        s2.insert("k0".to_owned(), [300, 0]);
        let hi = arrange(&k[..1], &s2, &g, 192, false, true);
        assert_eq!(hi[0], (600, 0));
    }

    #[test]
    fn desktop_layout_colliding_saved_positions_never_overlap() {
        let g = grid();
        let k = keys(3);
        let mut saved = BTreeMap::new();
        for kk in &k {
            saved.insert(kk.clone(), [210, 210]);
        }
        let pos = arrange(&k, &saved, &g, 96, false, true);
        assert_eq!(pos[0], (200, 200));
        assert_ne!(pos[1], pos[0]);
        assert_ne!(pos[2], pos[0]);
        assert_ne!(pos[2], pos[1]);
    }

    #[test]
    fn desktop_layout_single_drop_on_occupied_cell_swaps() {
        let g = grid();
        let mut pos = reflow_sequential(3, &g); // (0,0) (0,100) (0,200)
        apply_drop(&mut pos, &[0], (5, 195), &g, true, false);
        assert_eq!(pos[0], (0, 200), "dragged icon lands on the target cell");
        assert_eq!(pos[2], (0, 0), "occupant swaps into the vacated cell");
        assert_eq!(pos[1], (0, 100));
    }

    #[test]
    fn desktop_layout_multi_drop_shifts_occupants_and_moves_whole_selection() {
        let g = grid();
        let mut pos = reflow_sequential(4, &g); // column 0, rows 0..3
        apply_drop(&mut pos, &[0, 1], (0, 200), &g, true, false);
        assert_eq!(pos[0], (0, 200));
        assert_eq!(pos[1], (0, 300));
        let mut all = pos.clone();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 4, "no two icons share a cell: {pos:?}");
    }

    #[test]
    fn desktop_layout_free_mode_drop_keeps_exact_offset() {
        let g = grid();
        let mut pos = reflow_sequential(2, &g);
        apply_drop(&mut pos, &[1], (333, 17), &g, false, false);
        assert_eq!(pos[1], (333, 117));
        apply_drop(&mut pos, &[1], (5_000, 5_000), &g, false, false);
        assert_eq!(pos[1], (900, 400));
    }

    #[test]
    fn desktop_layout_auto_arrange_packs_and_drag_reorders() {
        let g = grid();
        let k = keys(3);
        let mut saved = BTreeMap::new();
        saved.insert("k0".to_owned(), [500, 300]);
        saved.insert("k1".to_owned(), [100, 0]);
        let pos = arrange(&k, &saved, &g, 96, true, true);
        assert_eq!(pos[1], (0, 0), "k1 is first in column-major order");
        assert_eq!(pos[0], (0, 100));
        assert_eq!(pos[2], (0, 200), "new item appended");

        let mut p = reflow_sequential(3, &g);
        apply_drop(&mut p, &[2], (0, -200), &g, true, true);
        assert_eq!(p[2], (0, 0), "dropped icon inserted before the occupant");
        assert_eq!(p[0], (0, 100));
        assert_eq!(p[1], (0, 200));
    }

    #[test]
    fn desktop_layout_record_and_persist_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("S2C").join("desktop_layout.json");
        let g = Grid::new((0, 40, 1000, 540), (12, 12), (96, 90), (8, 6), 0);
        let k = keys(2);
        let mut lf = LayoutFile::default();
        assert!(lf.snap_to_grid && !lf.auto_arrange);
        let pos = arrange(&k, &lf.positions, &g, 144, false, true);
        assert!(record_new(&mut lf.positions, &k, &pos, &g, 144));
        assert!(!record_new(&mut lf.positions, &k, &pos, &g, 144));
        lf.auto_arrange = true;
        save_to(&path, &lf).expect("save");
        let back = load_from(&path);
        assert_eq!(back, lf);
        let again = arrange(&k, &back.positions, &g, 144, false, true);
        assert_eq!(again, pos);
        // The files are not there yet: the user may move an icon all the same, and theirs stay.
        record_all(&mut lf.positions, &k[..1], &pos[..1], &g, 144, false);
        assert_eq!(lf.positions, back.positions);
        // Removed items are pruned by record_all.
        record_all(&mut lf.positions, &k[..1], &pos[..1], &g, 144, true);
        assert_eq!(lf.positions.len(), 1);
        // Corrupt file -> defaults, never a panic.
        std::fs::write(&path, b"{not json").expect("write");
        assert_eq!(load_from(&path), LayoutFile::default());
    }

    #[test]
    fn desktop_layout_file_key_is_lowercase_full_path() {
        assert_eq!(
            file_key(Path::new(r"C:\Users\Public\Desktop\Foo.LNK")),
            r"c:\users\public\desktop\foo.lnk"
        );
    }
}
