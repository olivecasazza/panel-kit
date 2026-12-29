//! Independently callable ratatui composition parts.
//!
//! Hosts project a borrowed frame with `panel-kit-core`, then call whichever
//! pieces they want in their own render order: root shell, panel surface,
//! optional chrome, traffic lights, resize grip, dock, and scrollbar.

mod border;
pub(crate) use border::draw_border;

pub mod dock;
pub mod panel;
pub mod root;

use panel_kit_core::frame::nearest_tile_slot;
use panel_kit_core::reducer::{HitTarget, PanelPart};
use panel_kit_core::tile_drag::TileRole;
use panel_kit_core::{PanelKey, Region};
use ratatui::buffer::Cell;
use ratatui::layout::Rect;
use ratatui::Frame;

/// Caller-owned scratch for [`paint_clipped`]; reuse it across frames.
#[derive(Debug, Default)]
pub struct ClipScratch {
    cells: Vec<Cell>,
}

/// Run `paint`, then restore every cell outside `clip`, so panels overflowing a
/// scrolled workspace never draw over the header, dock, or root border.
pub fn paint_clipped<R>(
    frame: &mut Frame,
    clip: Rect,
    scratch: &mut ClipScratch,
    paint: impl FnOnce(&mut Frame) -> R,
) -> R {
    let area = frame.buffer_mut().area;
    let clip = clip.intersection(area);
    scratch.cells.clear();
    let buffer = frame.buffer_mut();
    for position in area
        .positions()
        .filter(|position| !clip.contains(*position))
    {
        scratch.cells.push(buffer[position].clone());
    }
    let result = paint(frame);
    let buffer = frame.buffer_mut();
    let outside = area
        .positions()
        .filter(|position| !clip.contains(*position));
    for (position, cell) in outside.zip(scratch.cells.drain(..)) {
        buffer[position] = cell;
    }
    result
}

/// Reusable, caller-owned storage for TUI hit regions recorded by parts.
///
/// Painters clear lengths between frames while retaining capacity. Hosts should
/// reserve once for the largest expected frame, then reuse the buffer to avoid
/// per-frame panel/dock scratch vectors.
#[derive(Debug)]
pub struct TuiHitBuffer<K: PanelKey> {
    panels: Vec<TuiPanelHit<K>>,
    docks: Vec<TuiDockHit<K>>,
}

impl<K: PanelKey> TuiHitBuffer<K> {
    /// Create an empty hit buffer with explicit panel and dock capacities.
    pub fn with_capacity(panel_capacity: usize, dock_capacity: usize) -> Self {
        Self {
            panels: Vec::with_capacity(panel_capacity),
            docks: Vec::with_capacity(dock_capacity),
        }
    }

    /// Clear frame-local hit records while keeping allocated capacity.
    pub fn clear(&mut self) {
        self.panels.clear();
        self.docks.clear();
    }

    /// Ensure the reusable storage can hold the next frame without reallocating.
    pub fn reserve(&mut self, panel_capacity: usize, dock_capacity: usize) {
        self.panels
            .reserve(panel_capacity.saturating_sub(self.panels.capacity()));
        self.docks
            .reserve(dock_capacity.saturating_sub(self.docks.capacity()));
    }

    /// Clip every recorded panel region to `clip`; parts scrolled outside the
    /// workspace stop answering hits.
    pub fn clip_panels(&mut self, clip: Rect) {
        for panel in &mut self.panels {
            for region in [
                &mut panel.outer,
                &mut panel.body,
                &mut panel.header,
                &mut panel.mode,
                &mut panel.minimize,
                &mut panel.maximize,
                &mut panel.resize,
            ] {
                *region = region.and_then(|rect| visible_rect(rect.intersection(clip)));
            }
        }
    }

    /// Resolve a terminal-cell point against recorded dock, control, header, and body hits.
    ///
    /// While a recorded tile is held or lifted, every point resolves to the
    /// nearest resting tile slot instead, matching core's
    /// [`hit_test`](panel_kit_core::frame::hit_test).
    pub fn hit_test(&self, point: (f64, f64)) -> Option<HitTarget<K>> {
        if self
            .panels
            .iter()
            .any(|panel| panel.tile_role.tracks_pointer())
        {
            let slots = self.panels.iter().filter_map(|panel| {
                let slot = panel.slot?;
                Some((
                    panel.key,
                    Region::new(
                        f64::from(slot.x),
                        f64::from(slot.y),
                        f64::from(slot.width),
                        f64::from(slot.height),
                    ),
                ))
            });
            return nearest_tile_slot(slots, point).map(|key| HitTarget::Panel {
                key,
                part: PanelPart::Surface,
            });
        }

        for dock in self.docks.iter().rev() {
            if contains(dock.region, point) {
                return Some(HitTarget::Dock { key: dock.key });
            }
        }

        for panel in self.panels.iter().rev() {
            if let Some(part) = panel.hit_test(point) {
                return Some(HitTarget::Panel {
                    key: panel.key,
                    part,
                });
            }
        }

        None
    }

    pub(crate) fn record_panel_surface(
        &mut self,
        key: K,
        source_index: usize,
        outer: Rect,
        body: Rect,
    ) {
        self.panel_hit_mut(key, source_index)
            .record_surface(outer, body);
    }

    pub(crate) fn record_panel_header(&mut self, key: K, source_index: usize, header: Rect) {
        self.panel_hit_mut(key, source_index).header = visible_rect(header);
    }

    pub(crate) fn record_panel_slot(
        &mut self,
        key: K,
        source_index: usize,
        slot: Rect,
        tile_role: TileRole,
    ) {
        let hit = self.panel_hit_mut(key, source_index);
        hit.slot = visible_rect(slot);
        hit.tile_role = tile_role;
    }

    pub(crate) fn record_panel_part(
        &mut self,
        key: K,
        source_index: usize,
        part: PanelPart,
        region: Rect,
    ) {
        self.panel_hit_mut(key, source_index)
            .record_part(part, region);
    }

    pub(crate) fn record_dock(&mut self, key: K, source_index: usize, region: Rect) {
        self.docks.push(TuiDockHit {
            key,
            source_index,
            region,
        });
    }

    fn panel_hit_mut(&mut self, key: K, source_index: usize) -> &mut TuiPanelHit<K> {
        if let Some(index) = self
            .panels
            .iter()
            .position(|panel| panel.key == key && panel.source_index == source_index)
        {
            return &mut self.panels[index];
        }

        self.panels.push(TuiPanelHit::new(key, source_index));
        self.panels.last_mut().expect("panel hit was just pushed")
    }
}

#[derive(Clone, Copy, Debug)]
struct TuiPanelHit<K: PanelKey> {
    key: K,
    source_index: usize,
    outer: Option<Rect>,
    body: Option<Rect>,
    header: Option<Rect>,
    mode: Option<Rect>,
    minimize: Option<Rect>,
    maximize: Option<Rect>,
    resize: Option<Rect>,
    slot: Option<Rect>,
    tile_role: TileRole,
}

impl<K: PanelKey> TuiPanelHit<K> {
    fn new(key: K, source_index: usize) -> Self {
        Self {
            key,
            source_index,
            outer: None,
            body: None,
            header: None,
            mode: None,
            minimize: None,
            maximize: None,
            resize: None,
            slot: None,
            tile_role: TileRole::Resting,
        }
    }

    fn record_surface(&mut self, outer: Rect, body: Rect) {
        self.outer = visible_rect(outer);
        self.body = visible_rect(body);
    }

    fn record_part(&mut self, part: PanelPart, region: Rect) {
        let visible = visible_rect(region);
        match part {
            PanelPart::Surface => self.body = visible,
            PanelPart::Header => self.header = visible,
            PanelPart::ModeControl => self.mode = visible,
            PanelPart::MinimizeControl => self.minimize = visible,
            PanelPart::MaximizeControl => self.maximize = visible,
            PanelPart::ResizeGrip => self.resize = visible,
        }
    }

    fn hit_test(&self, point: (f64, f64)) -> Option<PanelPart> {
        if self.resize.is_some_and(|region| contains(region, point)) {
            return Some(PanelPart::ResizeGrip);
        }
        if self.maximize.is_some_and(|region| contains(region, point)) {
            return Some(PanelPart::MaximizeControl);
        }
        if self.minimize.is_some_and(|region| contains(region, point)) {
            return Some(PanelPart::MinimizeControl);
        }
        if self.mode.is_some_and(|region| contains(region, point)) {
            return Some(PanelPart::ModeControl);
        }
        if self.header.is_some_and(|region| contains(region, point)) {
            return Some(PanelPart::Header);
        }
        if self.body.is_some_and(|region| contains(region, point)) {
            return Some(PanelPart::Surface);
        }
        None
    }
}

#[derive(Clone, Copy, Debug)]
struct TuiDockHit<K: PanelKey> {
    key: K,
    #[allow(dead_code)]
    source_index: usize,
    region: Rect,
}

fn visible_rect(rect: Rect) -> Option<Rect> {
    (rect.width > 0 && rect.height > 0).then_some(rect)
}

fn contains(rect: Rect, (x, y): (f64, f64)) -> bool {
    x >= rect.x as f64 && y >= rect.y as f64 && x < rect.right() as f64 && y < rect.bottom() as f64
}
