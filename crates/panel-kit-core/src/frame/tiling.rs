use crate::reducer::Snapshot;
use crate::{
    clamp_scroll, effective_rect, floating_content_height, Mode, PanelKey, PanelWin, Region,
    WinState, TILE_H_MAX, TILE_W_MAX,
};

use super::scratch::{ProjectionBuffer, TilePlacement};
use super::{
    Placement, ProjectionInput, RowHeights, TileFillOrder, TileGridProjection, TileLayoutMetrics,
    MAX_TILE_ROWS,
};

pub(super) struct PanelRegionContext<'a, 'b, K: PanelKey> {
    pub(super) workspace: Region,
    pub(super) mode: Mode,
    pub(super) tile_grid: Option<TileGridProjection>,
    pub(super) scroll: f64,
    pub(super) input: ProjectionInput<'a, K>,
    pub(super) tile_rows: &'b [TilePlacement],
}

pub(super) fn project_tiles<K: PanelKey>(
    snapshot: &Snapshot<K>,
    workspace: Region,
    metrics: &TileLayoutMetrics,
    scratch: &mut ProjectionBuffer<K>,
) -> TileGridProjection {
    pack_tiles(&snapshot.panels, workspace, metrics, &mut scratch.tile_rows)
}

/// Pack `panels`, in slice order, into tile placements appended to `rows`.
/// Placement `source_index` values index `panels`.
pub(super) fn pack_tiles<K: PanelKey>(
    panels: &[PanelWin<K>],
    workspace: Region,
    metrics: &TileLayoutMetrics,
    rows_out: &mut Vec<TilePlacement>,
) -> TileGridProjection {
    let cap = metrics.columns.clamp(1, TILE_W_MAX);
    let start = rows_out.len();
    let rows = match metrics.fill_order {
        TileFillOrder::RowMajor => project_row_major(panels, cap, rows_out),
        TileFillOrder::ColumnMajor => project_column_major(panels, cap, rows_out),
    };
    // Declare only the columns a tile reaches: the packers stretch a shelf or a
    // column to fill its own span, so the tracks the spans do not reach would
    // otherwise sit empty at the right edge while every tile is narrower for it.
    let columns = reached_columns(&rows_out[start..]).min(cap).max(1);
    let usable_w =
        (workspace.w - metrics.padding * 2.0 - metrics.gap * columns.saturating_sub(1) as f64)
            .max(0.0);
    let usable_h =
        (workspace.h - metrics.padding * 2.0 - metrics.gap * rows.saturating_sub(1) as f64)
            .max(0.0);
    let track_w = (usable_w / columns as f64)
        .max(metrics.resize.col_floor)
        .max(0.0);
    let natural_h = metrics.row_min.max(0.0);
    let row_heights = project_row_heights(rows, natural_h, usable_h, metrics.fill_viewport);

    TileGridProjection {
        columns,
        rows,
        track_w,
        row_heights,
        gap: metrics.gap.max(0.0),
        padding: metrics.padding.max(0.0),
    }
}

/// Columns the placements reach: the furthest tile edge, at least one.
fn reached_columns(placements: &[TilePlacement]) -> u8 {
    placements
        .iter()
        .map(|placement| placement.column as u16 + placement.column_span as u16)
        .max()
        .unwrap_or(1)
        .min(u8::MAX as u16) as u8
}

/// Size each row from the panels actually in it.
///
/// `natural` is the floor every row respects. When `fill_viewport` is set, the
/// slack between the rows' natural heights and `usable_h` is shared out over
/// the rows rather than applied as one uniform track height. Sharing it evenly
/// preserves relative row heights, which is the whole point: under the old
/// single `track_h`, growing one panel's `row_span` raised `rows`, shrank
/// `usable_h / rows`, and so shrank every other row with it.
fn project_row_heights(rows: u16, natural: f64, usable_h: f64, fill_viewport: bool) -> RowHeights {
    let count = (rows as usize).clamp(1, MAX_TILE_ROWS);

    // Every row is exactly `natural`. A panel with row_span = N is rendered as
    // the SUM of the N rows it covers, so it receives N * natural by covering
    // them - it must NOT also scale its anchor row by N. Doing both made a
    // span-N panel occupy natural * (2N - 1) instead of N.
    let mut heights = [natural; MAX_TILE_ROWS];

    if fill_viewport {
        // Share the leftover band evenly. Even sharing keeps every row's
        // height independent of the row COUNT, which is the whole point:
        // under the old single `track_h = max(natural, usable_h / rows)`,
        // adding a row deflated `usable_h / rows` and so shrank every existing
        // row - resizing one tile silently resized its neighbours.
        let base: f64 = heights[..count].iter().sum();
        let slack = usable_h - base;
        if slack > 0.0 {
            let each = slack / count as f64;
            for h in heights.iter_mut().take(count) {
                *h += each;
            }
        }
    }

    RowHeights(heights)
}

/// The panel's authored column span on the active grid: spans authored for a
/// wider grid scale proportionally before packing (min 1). Halves round to
/// even so a shelf the author filled keeps its sum — 5+3=8 on the full grid
/// scales to 2+2=4 on the halved one instead of overflowing — while other
/// fractions round to the nearest column. Exact integer arithmetic: no float
/// drift between backends.
fn column_span_at(tile_w: u8, columns: u8) -> u8 {
    if columns >= TILE_W_MAX {
        return tile_w.clamp(1, columns);
    }
    let numerator = tile_w as u32 * columns as u32;
    let denominator = TILE_W_MAX as u32;
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let rounded = if remainder * 2 > denominator
        || (remainder * 2 == denominator && quotient % 2 == 1)
    {
        quotient + 1
    } else {
        quotient
    };
    rounded.max(1).min(columns as u32) as u8
}

/// One column band of the open shelf: its contiguous column range, the rows
/// its tiles have claimed so far, and the index of its lowest tile.
#[derive(Clone, Copy)]
struct Band {
    column: u8,
    width: u8,
    used: u8,
    last: usize,
}

/// Bands per shelf: one per column at most, and columns never exceed
/// `TILE_W_MAX`. A fixed array keeps the projector allocation-free.
const BANDS_MAX: usize = TILE_W_MAX as usize;

fn project_row_major<K: PanelKey>(
    panels: &[PanelWin<K>],
    columns: u8,
    tile_rows: &mut Vec<TilePlacement>,
) -> u16 {
    let mut used = 0_u8;
    let mut row = 0_u16;
    let mut shelf_h = 0_u8;
    let mut shelf_start = tile_rows.len();
    let mut bands = [const { Option::<Band>::None }; BANDS_MAX];
    let mut band_count = 0_usize;

    for (source_index, panel) in panels.iter().enumerate() {
        if panel.state != WinState::Floating {
            continue;
        }

        let column_span = column_span_at(panel.tile_w, columns);
        let row_span = panel.tile_h.clamp(1, TILE_H_MAX);
        if used + column_span > columns {
            // A tile too wide for the shelf's remaining columns stacks under
            // the shelf band of exactly its width that still has room, so a
            // column can carry two different heights beside a taller
            // neighbour instead of wrapping the whole shelf.
            let stacked = bands[..band_count].iter().flatten().position(|band| {
                band.width == column_span
                    && band.used.saturating_add(row_span) <= shelf_h
            });
            if let Some(band_index) = stacked {
                let band = bands[band_index].expect("positioned band");
                tile_rows.push(TilePlacement {
                    source_index,
                    column: band.column,
                    row: row + u16::from(band.used),
                    column_span,
                    row_span,
                });
                if let Some(band) = bands[band_index].as_mut() {
                    band.used += row_span;
                    band.last = tile_rows.len() - 1;
                }
                continue;
            }

            close_shelf(
                tile_rows,
                shelf_start,
                bands[..band_count].iter().flatten(),
                shelf_h,
                columns,
                used,
            );
            band_count = 0;
            row = row.saturating_add(shelf_h.max(1) as u16);
            used = 0;
            shelf_h = 0;
            shelf_start = tile_rows.len();
        }

        tile_rows.push(TilePlacement {
            source_index,
            column: used,
            row,
            column_span,
            row_span,
        });
        if band_count < BANDS_MAX {
            bands[band_count] = Some(Band {
                column: used,
                width: column_span,
                used: row_span,
                last: tile_rows.len() - 1,
            });
            band_count += 1;
        }
        used += column_span;
        shelf_h = shelf_h.max(row_span);
    }
    close_shelf(
        tile_rows,
        shelf_start,
        bands[..band_count].iter().flatten(),
        shelf_h,
        columns,
        used,
    );

    row.saturating_add(shelf_h as u16).max(1)
}

/// Finish a shelf: each band's lowest tile stretches over the rows its stack
/// left empty, and the last band absorbs the columns the shelf left unused —
/// every stacked member together, so the trailing strip is covered at every
/// row and a closed shelf never leaves a hole.
fn close_shelf<'b>(
    tile_rows: &mut [TilePlacement],
    shelf_start: usize,
    bands: impl Iterator<Item = &'b Band> + Clone,
    shelf_h: u8,
    columns: u8,
    used: u8,
) {
    let shelf = &mut tile_rows[shelf_start..];
    for band in bands.clone() {
        if let Some(placement) = shelf.get_mut(band.last - shelf_start) {
            placement.row_span = placement
                .row_span
                .saturating_add(shelf_h.saturating_sub(band.used));
        }
    }
    let slack = columns.saturating_sub(used);
    if slack > 0 {
        if let Some(band) = bands.last() {
            for placement in shelf.iter_mut().filter(|p| p.column == band.column) {
                placement.column_span = placement.column_span.saturating_add(slack);
            }
        }
    }
}

fn project_column_major<K: PanelKey>(
    panels: &[PanelWin<K>],
    columns: u8,
    tile_rows: &mut Vec<TilePlacement>,
) -> u16 {
    let mut rows = column_major_rows_lower_bound(panels, columns);
    while column_major_columns(panels, rows, columns) > columns as u16 && rows < u16::MAX {
        rows += 1;
    }

    let mut column = 0_u16;
    let mut used = 0_u16;
    let mut column_w = 0_u8;
    let mut column_last = None;
    let mut column_start = tile_rows.len();
    for (source_index, panel) in panels.iter().enumerate() {
        if panel.state != WinState::Floating {
            continue;
        }

        let column_span = column_span_at(panel.tile_w, columns);
        let row_span = panel.tile_h.clamp(1, TILE_H_MAX);
        if used > 0 && used.saturating_add(row_span as u16) > rows {
            close_column(tile_rows, column_start, column_last, used, rows, column_w);
            column = column.saturating_add(column_w.max(1) as u16);
            used = 0;
            column_w = 0;
            column_start = tile_rows.len();
        }

        tile_rows.push(TilePlacement {
            source_index,
            column: column.min(u8::MAX as u16) as u8,
            row: used,
            column_span,
            row_span,
        });
        column_last = Some(tile_rows.len() - 1);
        used = used.saturating_add(row_span as u16);
        column_w = column_w.max(column_span);
    }
    close_column(tile_rows, column_start, column_last, used, rows, column_w);
    rows
}

/// Finish one column: its bottom panel takes the rows the column left empty
/// and every member takes the column's width, so a narrow tile in a wide
/// column never leaves a gap beside it.
fn close_column(
    tile_rows: &mut [TilePlacement],
    start: usize,
    last: Option<usize>,
    used: u16,
    rows: u16,
    width: u8,
) {
    fill_column(tile_rows, last, used, rows);
    stretch_column(&mut tile_rows[start..], width);
}

/// Widen every placement in one column to the column's width.
fn stretch_column(placements: &mut [TilePlacement], width: u8) {
    for placement in placements {
        placement.column_span = placement.column_span.max(width);
    }
}

/// Stretch a column's bottom panel over the rows the column left empty, so
/// a short column never leaves a gap at the bottom of the grid.
fn fill_column(placements: &mut [TilePlacement], last: Option<usize>, used: u16, rows: u16) {
    if let Some(placement) = last.and_then(|index| placements.get_mut(index)) {
        let span = placement.row_span as u16 + rows.saturating_sub(used);
        placement.row_span = span.min(u8::MAX as u16) as u8;
    }
}

/// Smallest row count a column-major fill could need: every panel must fit
/// inside one column, and the total cell area must fit the grid. The fit
/// loop in [`project_column_major`] raises it until the packing closes.
fn column_major_rows_lower_bound<K: PanelKey>(panels: &[PanelWin<K>], columns: u8) -> u16 {
    let mut tallest = 0_u16;
    let mut area = 0_u32;

    for panel in panels {
        if panel.state != WinState::Floating {
            continue;
        }
        let column_span = column_span_at(panel.tile_w, columns) as u32;
        let row_span = panel.tile_h.clamp(1, TILE_H_MAX) as u32;
        tallest = tallest.max(row_span as u16);
        area += column_span * row_span;
    }

    let by_area = area.div_ceil(columns.max(1) as u32) as u16;
    tallest.max(by_area).max(1)
}

fn column_major_columns<K: PanelKey>(
    panels: &[PanelWin<K>],
    rows: u16,
    columns: u8,
) -> u16 {
    let mut column = 0_u16;
    let mut used = 0_u16;
    let mut column_w = 0_u8;

    for panel in panels {
        if panel.state != WinState::Floating {
            continue;
        }
        let column_span = column_span_at(panel.tile_w, columns);
        let row_span = panel.tile_h.clamp(1, TILE_H_MAX) as u16;
        if used > 0 && used.saturating_add(row_span) > rows {
            column = column.saturating_add(column_w.max(1) as u16);
            used = 0;
            column_w = 0;
        }
        used = used.saturating_add(row_span);
        column_w = column_w.max(column_span);
    }

    column.saturating_add(column_w as u16)
}

pub(super) fn panel_region<K: PanelKey>(
    panel: crate::PanelWin<K>,
    source_index: usize,
    context: PanelRegionContext<'_, '_, K>,
) -> (Region, Placement) {
    if panel.state == WinState::Maximized {
        return (context.workspace, Placement::Maximized);
    }

    if context.mode == Mode::Tiling {
        return context
            .tile_rows
            .iter()
            .find(|placement| placement.source_index == source_index)
            .and_then(|placement| {
                context
                    .tile_grid
                    .map(|grid| tile_region(context.workspace, grid, *placement, context.scroll))
            })
            .unwrap_or((
                Region::default(),
                Placement::Tiled {
                    column: 0,
                    row: 0,
                    column_span: 1,
                    row_span: 1,
                },
            ));
    }

    let (x, y, w, h) = effective_rect(
        &panel,
        context.workspace.w,
        context.workspace.h,
        context.input.clamp,
    );
    (
        Region::new(
            context.workspace.x + x,
            context.workspace.y + y - context.scroll,
            w.min(context.workspace.w),
            h.min(context.workspace.h),
        ),
        Placement::Floating,
    )
}

pub(super) fn projected_scroll<K: PanelKey>(
    snapshot: &Snapshot<K>,
    mode: Mode,
    workspace: Region,
    tile_grid: Option<TileGridProjection>,
    scratch: &ProjectionBuffer<K>,
) -> f64 {
    let content_h =
        projected_content_height(snapshot, mode, workspace, tile_grid, &scratch.panel_order);
    clamp_scroll(snapshot.workspace_scroll, content_h, workspace.h)
}

pub(super) fn content_extent<K: PanelKey>(
    snapshot: &Snapshot<K>,
    mode: Mode,
    workspace: Region,
    tile_grid: Option<TileGridProjection>,
    order: &[usize],
) -> Region {
    let h = projected_content_height(snapshot, mode, workspace, tile_grid, order);
    Region::new(workspace.x, workspace.y, workspace.w, h.max(0.0))
}

pub(super) fn tile_region(
    workspace: Region,
    grid: TileGridProjection,
    placement: TilePlacement,
    scroll: f64,
) -> (Region, Placement) {
    let x = workspace.x + grid.padding + placement.column as f64 * (grid.track_w + grid.gap);
    // Rows accumulate their own heights, so a row's offset no longer depends
    // on every other row sharing one track height.
    let rows_above = grid.row_heights.total(placement.row);
    let y = workspace.y + grid.padding + rows_above + placement.row as f64 * grid.gap - scroll;
    let w = placement.column_span as f64 * grid.track_w
        + placement.column_span.saturating_sub(1) as f64 * grid.gap;
    let h = grid
        .row_heights
        .total(placement.row + placement.row_span as u16)
        - rows_above
        + placement.row_span.saturating_sub(1) as f64 * grid.gap;

    (
        Region::new(x, y, w.max(0.0), h.max(0.0)),
        Placement::Tiled {
            column: placement.column,
            row: placement.row,
            column_span: placement.column_span,
            row_span: placement.row_span,
        },
    )
}

fn projected_content_height<K: PanelKey>(
    snapshot: &Snapshot<K>,
    mode: Mode,
    workspace: Region,
    tile_grid: Option<TileGridProjection>,
    order: &[usize],
) -> f64 {
    match (mode, tile_grid) {
        (Mode::Floating, _) => floating_content_height(&snapshot.panels, order),
        (Mode::Tiling, Some(grid)) => {
            grid.padding * 2.0
                + grid.row_heights.total(grid.rows)
                + grid.rows.saturating_sub(1) as f64 * grid.gap
        }
        (Mode::Tiling, None) => workspace.h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reducer::Viewport;
    use crate::{
        LayoutBuilder, PanelKind, SurfaceCapabilities, SurfaceProfile, TileMetrics, Units,
        CELLS_COMPACT_MAX, CELLS_TABLET_MAX,
    };
    use proptest::prelude::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
    enum TestPanel {
        One,
        Two,
        Three,
        Four,
    }

    impl PanelKind for TestPanel {
        fn title(self) -> &'static str {
            match self {
                Self::One => "One",
                Self::Two => "Two",
                Self::Three => "Three",
                Self::Four => "Four",
            }
        }
    }

    #[test]
    fn column_major_fill_places_panels_down_columns_first() {
        let mut layout = LayoutBuilder::new();
        let panels = vec![
            layout
                .at(TestPanel::One, 0.0, 0.0, 20.0, 10.0)
                .with_tile(1, 1),
            layout
                .at(TestPanel::Two, 0.0, 0.0, 20.0, 10.0)
                .with_tile(1, 1),
            layout
                .at(TestPanel::Three, 0.0, 0.0, 20.0, 10.0)
                .with_tile(1, 1),
            layout
                .at(TestPanel::Four, 0.0, 0.0, 20.0, 10.0)
                .with_tile(1, 1),
        ];
        let snapshot = Snapshot::from_defaults(
            panels,
            Mode::Tiling,
            Viewport {
                width: 80.0,
                height: 24.0,
                units: Units::Cells,
            },
        );
        let surface = SurfaceProfile::from_logical_width(
            80.0,
            CELLS_COMPACT_MAX,
            CELLS_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let mut metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::CELLS, surface);
        assert_eq!(metrics.fill_order, TileFillOrder::RowMajor);
        metrics.columns = 2;
        metrics.row_min = 1.0;
        metrics.fill_order = TileFillOrder::ColumnMajor;
        let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
        let workspace = Region::new(0.0, 0.0, 80.0, 24.0);
        let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
        let placements = scratch
            .tile_rows
            .iter()
            .map(|placement| tile_region(workspace, grid, *placement, 0.0).1)
            .collect::<Vec<_>>();

        assert_eq!(grid.rows, 2);
        assert_eq!(
            placements,
            vec![
                Placement::Tiled {
                    column: 0,
                    row: 0,
                    column_span: 1,
                    row_span: 1,
                },
                Placement::Tiled {
                    column: 0,
                    row: 1,
                    column_span: 1,
                    row_span: 1,
                },
                Placement::Tiled {
                    column: 1,
                    row: 0,
                    column_span: 1,
                    row_span: 1,
                },
                Placement::Tiled {
                    column: 1,
                    row: 1,
                    column_span: 1,
                    row_span: 1,
                },
            ]
        );
    }

    #[test]
    fn default_tile_metrics_expand_tracks_to_fill_the_workspace_band() {
        // The pre-1.0 tiling renderer sized rows with `1fr`: tiles always
        // expanded to fill the screen. Hosts build metrics through
        // `TileLayoutMetrics::from_tile_metrics`, so that constructor's
        // default must preserve the expanding behavior — fixed `row_min`
        // tracks leave panels huddled at the top of the viewport.
        let mut layout = LayoutBuilder::new();
        let panels = vec![
            layout
                .at(TestPanel::One, 0.0, 0.0, 20.0, 10.0)
                .with_tile(8, 1),
            layout
                .at(TestPanel::Two, 0.0, 0.0, 20.0, 10.0)
                .with_tile(8, 1),
        ];
        let snapshot = Snapshot::from_defaults(
            panels,
            Mode::Tiling,
            Viewport {
                width: 1000.0,
                height: 600.0,
                units: Units::CssPx,
            },
        );
        let surface = SurfaceProfile::from_logical_width(
            1000.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
        let workspace = Region::new(0.0, 0.0, 1000.0, 600.0);
        let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
        let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
        assert_eq!(grid.rows, 2);

        let heights = scratch
            .tile_rows
            .iter()
            .map(|placement| tile_region(workspace, grid, *placement, 0.0).0.h)
            .collect::<Vec<_>>();
        assert_eq!(
            heights,
            vec![298.5, 298.5],
            "default metrics must stretch tile tracks to fill the workspace band \
             inside the default 1px gap and padding"
        );
    }

    #[test]
    fn web_tile_metrics_default_to_a_one_pixel_gap_and_padding() {
        let surface = SurfaceProfile::from_logical_width(
            1400.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
        assert_eq!(
            metrics.gap, 1.0,
            "web tiles must not ship flush against each other"
        );
        assert_eq!(
            metrics.padding, 1.0,
            "web tiles must not ship flush against the band edges"
        );
    }

    #[test]
    fn cell_tile_metrics_default_to_no_gap_or_padding() {
        let surface = SurfaceProfile::from_logical_width(
            120.0,
            CELLS_COMPACT_MAX,
            CELLS_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::CELLS, surface);
        assert_eq!(
            metrics.gap, 0.0,
            "cell borders already separate terminal tiles"
        );
        assert_eq!(metrics.padding, 0.0);
    }

    #[test]
    fn default_gap_and_padding_inset_tracks_from_the_band_edges() {
        let surface = SurfaceProfile::from_logical_width(
            1400.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let mut layout = LayoutBuilder::new();
        let panels = vec![
            layout
                .at(TestPanel::One, 0.0, 0.0, 20.0, 10.0)
                .with_tile(1, 1),
            layout
                .at(TestPanel::Two, 0.0, 0.0, 20.0, 10.0)
                .with_tile(1, 1),
        ];
        let snapshot = Snapshot::from_defaults(
            panels,
            Mode::Tiling,
            Viewport {
                width: 1400.0,
                height: 900.0,
                units: Units::CssPx,
            },
        );
        let metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
        let mut scratch = ProjectionBuffer::with_panel_capacity(2);
        let workspace = Region::new(0.0, 0.0, 1400.0, 900.0);
        let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);

        assert_eq!(grid.padding, 1.0);
        assert_eq!(grid.gap, 1.0);
        let first = tile_region(workspace, grid, scratch.tile_rows[0], 0.0).0;
        assert_eq!(
            (first.x, first.y),
            (1.0, 1.0),
            "the first tile must sit one pixel inside the band"
        );
    }

    #[test]
    fn parameterized_surface_classes_stack_equal_rows_and_fill_the_band() {
        let cases = [
            ("mobile", 400.0, 1_u8),
            ("tablet", 900.0, 4_u8),
            ("desktop", 1400.0, crate::TILE_W_MAX),
        ];
        let workspace = Region::new(0.0, 0.0, 1400.0, 900.0);

        for (name, width, expected_columns) in cases {
            let surface = SurfaceProfile::from_logical_width(
                width,
                crate::WEB_COMPACT_MAX,
                crate::WEB_TABLET_MAX,
                SurfaceCapabilities {
                    coarse_pointer: false,
                    hover: true,
                    keyboard: true,
                },
            );
            let mut layout = LayoutBuilder::new();
            let panels = vec![
                layout
                    .at(TestPanel::One, 0.0, 0.0, 20.0, 10.0)
                    .with_tile(8, 1),
                layout
                    .at(TestPanel::Two, 0.0, 0.0, 20.0, 10.0)
                    .with_tile(8, 1),
            ];
            let snapshot = Snapshot::from_defaults(
                panels,
                Mode::Tiling,
                Viewport {
                    width,
                    height: workspace.h,
                    units: Units::CssPx,
                },
            );
            let metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
            let mut scratch = ProjectionBuffer::with_panel_capacity(2);
            let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
            let regions = scratch
                .tile_rows
                .iter()
                .map(|placement| tile_region(workspace, grid, *placement, 0.0).0)
                .collect::<Vec<_>>();

            assert_eq!(grid.columns, expected_columns, "{name}: column policy");
            assert_eq!(grid.rows, 2, "{name}: two equal rows");
            assert_eq!(regions.len(), 2, "{name}: both panels are visible");
            assert_eq!(regions[0].x, 1.0, "{name}: leading padding");
            assert_eq!(regions[0].y, 1.0, "{name}: leading padding");
            assert_eq!(regions[0].w, regions[1].w, "{name}: equal widths");
            assert_eq!(regions[0].h, regions[1].h, "{name}: equal heights");
            assert!(
                (regions[0].h * 2.0 + grid.gap + grid.padding * 2.0 - workspace.h).abs() < 1e-9,
                "{name}: rows fill the band"
            );
        }
    }
    #[test]
    fn multi_column_asymmetric_spans_match_total_height() {
        // Row 0: two side-by-side panels of span (4, 1) and (4, 1) -> one row.
        // Below them a single panel of span (4, 2) -> two rows.
        // The tall panel must project to exactly the two short panels' total
        // height plus the row gap, filling the workspace band either way.
        let workspace = Region::new(0.0, 0.0, 1400.0, 900.0);
        let surface = SurfaceProfile::from_logical_width(
            1400.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let mut layout = LayoutBuilder::new();
        let panels = vec![
            layout
                .at(TestPanel::One, 0.0, 0.0, 20.0, 10.0)
                .with_tile(4, 1),
            layout
                .at(TestPanel::Two, 0.0, 0.0, 20.0, 10.0)
                .with_tile(4, 1),
            layout
                .at(TestPanel::Three, 0.0, 0.0, 20.0, 10.0)
                .with_tile(4, 2),
        ];
        let snapshot = Snapshot::from_defaults(
            panels,
            Mode::Tiling,
            Viewport {
                width: 1400.0,
                height: 900.0,
                units: Units::CssPx,
            },
        );
        let metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
        let mut scratch = ProjectionBuffer::with_panel_capacity(3);
        let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
        let regions = scratch
            .tile_rows
            .iter()
            .map(|placement| tile_region(workspace, grid, *placement, 0.0).0)
            .collect::<Vec<_>>();

        assert_eq!(grid.rows, 3);
        // Panel 3 spans both rows: its height should equal regions[0].h + grid.gap + regions[1].h
        let col0_total_h = regions[0].h + grid.gap + regions[1].h;
        assert!(
            (regions[2].h - col0_total_h).abs() < 1e-9,
            "asymmetric multi-column total heights must match"
        );
    }

    /// Project `spans` row-major onto a gapless 1200x900 four-column band
    /// and return each visible panel's region in panel order.
    fn row_major_band(spans: &[(u8, u8)]) -> Vec<Region> {
        let kinds = [
            TestPanel::One,
            TestPanel::Two,
            TestPanel::Three,
            TestPanel::Four,
        ];
        let mut layout = LayoutBuilder::new();
        let panels = spans
            .iter()
            .enumerate()
            .map(|(index, &(w, h))| {
                layout
                    .at(kinds[index], 0.0, 0.0, 20.0, 10.0)
                    .with_tile(w, h)
            })
            .collect::<Vec<_>>();
        let snapshot = Snapshot::from_defaults(
            panels,
            Mode::Tiling,
            Viewport {
                width: 1200.0,
                height: 900.0,
                units: Units::CssPx,
            },
        );
        let surface = SurfaceProfile::from_logical_width(
            1200.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let mut metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
        metrics.gap = 0.0;
        metrics.padding = 0.0;
        let workspace = Region::new(0.0, 0.0, 1200.0, 900.0);
        let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
        let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
        scratch
            .tile_rows
            .iter()
            .map(|placement| tile_region(workspace, grid, *placement, 0.0).0)
            .collect()
    }

    #[test]
    fn row_major_shelves_never_leave_gaps_under_shorter_panels() {
        let cases: [&[(u8, u8)]; 3] = [
            &[(2, 2), (2, 1), (4, 1)],
            &[(1, 1), (1, 3), (2, 2), (4, 2)],
            &[(2, 3), (1, 1), (1, 2)],
        ];
        for spans in cases {
            let regions = row_major_band(spans);
            for a in &regions {
                for b in regions.iter().filter(|b| b.y == a.y) {
                    assert_eq!(a.h, b.h, "{spans:?}: shelf siblings must share one height");
                }
            }
            let bottom = regions.iter().map(|r| r.y + r.h).fold(0.0, f64::max);
            assert_eq!(bottom, 900.0, "{spans:?}: shelves must tile the whole band");
        }
    }

    #[test]
    fn growing_a_panel_never_shortens_its_shelf_siblings() {
        let before = row_major_band(&[(2, 1), (2, 1), (4, 1)]);
        let after = row_major_band(&[(2, 2), (2, 1), (4, 1)]);
        assert_eq!(
            after[0].h, after[1].h,
            "the sibling stretches with the grown panel"
        );
        assert!(
            after[1].h >= before[1].h,
            "growing a panel shrank its sibling: {} -> {}",
            before[1].h,
            after[1].h
        );
    }

    /// Pack `spans` row-major on a `columns`-wide gapless band with natural
    /// row heights and return each visible panel's
    /// `(column, row, column_span, row_span)`.
    fn placements_on_band(spans: &[(u8, u8)], columns: u8) -> Vec<(u8, u16, u8, u8)> {
        let kinds = [TestPanel::One, TestPanel::Two, TestPanel::Three, TestPanel::Four];
        assert!(spans.len() <= kinds.len());
        let mut layout = LayoutBuilder::new();
        let panels = spans
            .iter()
            .enumerate()
            .map(|(index, &(w, h))| {
                layout
                    .at(kinds[index], 0.0, 0.0, 20.0, 10.0)
                    .with_tile(w, h)
            })
            .collect::<Vec<_>>();
        let snapshot = Snapshot::from_defaults(
            panels,
            Mode::Tiling,
            Viewport {
                width: 1200.0,
                height: 900.0,
                units: Units::CssPx,
            },
        );
        let surface = SurfaceProfile::from_logical_width(
            1200.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let mut metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
        metrics.columns = columns;
        metrics.gap = 0.0;
        metrics.padding = 0.0;
        metrics.fill_viewport = false;
        let workspace = Region::new(0.0, 0.0, 1200.0, 900.0);
        let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
        let _grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
        scratch
            .tile_rows
            .iter()
            .map(|placement| {
                (
                    placement.column,
                    placement.row,
                    placement.column_span,
                    placement.row_span,
                )
            })
            .collect()
    }

    #[test]
    fn the_triage_shelf_layout_stacks_shorter_tiles_under_their_neighbor() {
        // tickets(5w×3h) left; review(3w×1h) and statechart(3w×2h) stack in
        // the right column beside the taller left tile; activity(8w×2h)
        // takes the full-width bottom strip.
        let placements = placements_on_band(&[(5, 3), (3, 1), (3, 2), (8, 2)], 8);
        assert_eq!(
            placements,
            vec![(0, 0, 5, 3), (5, 0, 3, 1), (5, 1, 3, 2), (0, 3, 8, 2),],
            "a right column with two different heights beside a taller left \
             tile, then a full-width bottom strip"
        );
    }

    #[test]
    fn the_triage_layout_bands_on_a_real_tablet_surface() {
        // The live plugin case: a ~1080px mount classifies as tablet and
        // offers four columns. The 8-column authored design must survive the
        // halving as designed — tickets beside a right band with review
        // stacked over statechart, activity full-width below, five rows total.
        let surface = SurfaceProfile::from_logical_width(
            1080.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        assert_eq!(surface.tile_columns(), 4);
        let placements =
            placements_on_band(&[(5, 3), (3, 1), (3, 2), (8, 2)], surface.tile_columns());
        assert_eq!(
            placements,
            vec![(0, 0, 2, 3), (2, 0, 2, 1), (2, 1, 2, 2), (0, 3, 4, 2),],
            "one screen, banded, on the tablet tier"
        );
    }

    #[test]
    fn authored_spans_scale_proportionally_on_a_narrower_grid() {
        // The same layout authored on the 8-column grid, packed on a halved
        // (4-column) grid: spans scale by (tile_w × columns) / TILE_W_MAX,
        // nearest with halves to even, min 1. The shelf the author filled
        // (5+3=8) keeps its sum on the halved grid (2+2=4), so the design
        // survives the tier change instead of overflowing it.
        let placements = placements_on_band(&[(5, 3), (3, 1), (3, 2), (8, 2)], 4);
        assert_eq!(
            placements,
            vec![(0, 0, 2, 3), (2, 0, 2, 1), (2, 1, 2, 2), (0, 3, 4, 2),],
            "tickets takes the left half, review and statechart stack in the \
             right band beside it, activity keeps the full-width bottom strip"
        );
    }

    /// One projected layout expectation: the grid row count plus each
    /// visible panel's region, in panel order.
    struct LayoutCase {
        name: &'static str,
        /// `(tile_w, tile_h)` spans per panel.
        panels: &'static [(u8, u8)],
        /// Panel indices minimized before projection (excluded from track
        /// math).
        minimized: &'static [usize],
        /// Column-count override; `None` keeps the regular surface's grid.
        columns: Option<u8>,
        fill_order: TileFillOrder,
        fill_viewport: bool,
        expected_rows: u16,
        /// `(x, y, w, h)` per visible panel, in panel order.
        expected_regions: &'static [(f64, f64, f64, f64)],
    }

    /// The layout contract, exercised as a table: every case projects the
    /// same 1200x900 eight-column band with web metrics (150px natural rows,
    /// no gap or padding). These pin the behaviors that regressed on the
    /// path to 1.0 — expanding tracks, minimal column-major row counts,
    /// overflow scrolling, span clamping, and minimized-panel exclusion.
    #[test]
    fn tiling_layout_cases() {
        const ROW_MAJOR: TileFillOrder = TileFillOrder::RowMajor;
        const COLUMN_MAJOR: TileFillOrder = TileFillOrder::ColumnMajor;

        let cases = [
            LayoutCase {
                name: "row-major/side-by-side shares one stretched row",
                panels: &[(4, 1), (4, 1)],
                minimized: &[],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: true,
                expected_rows: 1,
                expected_regions: &[(0.0, 0.0, 600.0, 900.0), (600.0, 0.0, 600.0, 900.0)],
            },
            LayoutCase {
                name: "row-major/overflowing spans wrap to the next row",
                panels: &[(6, 1), (4, 1)],
                minimized: &[],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: true,
                expected_rows: 2,
                expected_regions: &[(0.0, 0.0, 1200.0, 450.0), (0.0, 450.0, 1200.0, 450.0)],
            },
            LayoutCase {
                name: "row-major/tall panel raises its row, later panels wrap",
                panels: &[(4, 2), (4, 1), (6, 1)],
                minimized: &[],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: true,
                expected_rows: 3,
                expected_regions: &[
                    (0.0, 0.0, 600.0, 600.0),
                    (600.0, 0.0, 600.0, 600.0),
                    (0.0, 600.0, 1200.0, 300.0),
                ],
            },
            LayoutCase {
                name: "row-major/single full-width panel fills the band",
                panels: &[(4, 1)],
                minimized: &[],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: true,
                expected_rows: 1,
                expected_regions: &[(0.0, 0.0, 1200.0, 900.0)],
            },
            LayoutCase {
                name: "row-major/fill never squashes overflowing content",
                panels: &[(4, 2), (4, 2), (4, 2), (4, 2)],
                minimized: &[],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: true,
                expected_rows: 4,
                expected_regions: &[
                    (0.0, 0.0, 600.0, 450.0),
                    (600.0, 0.0, 600.0, 450.0),
                    (0.0, 450.0, 600.0, 450.0),
                    (600.0, 450.0, 600.0, 450.0),
                ],
            },
            LayoutCase {
                name: "row-major/fill disabled keeps natural track heights",
                panels: &[(8, 1), (8, 1)],
                minimized: &[],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: false,
                expected_rows: 2,
                expected_regions: &[(0.0, 0.0, 1200.0, 150.0), (0.0, 150.0, 1200.0, 150.0)],
            },
            LayoutCase {
                name: "column-major/sidebar plus full-height neighbor uses minimal rows",
                panels: &[(2, 2), (2, 1), (2, 3)],
                minimized: &[],
                columns: None,
                fill_order: COLUMN_MAJOR,
                fill_viewport: true,
                expected_rows: 3,
                expected_regions: &[
                    (0.0, 0.0, 600.0, 600.0),
                    (0.0, 600.0, 600.0, 300.0),
                    (600.0, 0.0, 600.0, 900.0),
                ],
            },
            LayoutCase {
                name: "column-major/grows rows until the packing closes",
                panels: &[(2, 2), (2, 2), (2, 2)],
                minimized: &[],
                columns: Some(2),
                fill_order: COLUMN_MAJOR,
                fill_viewport: true,
                expected_rows: 4,
                expected_regions: &[
                    (0.0, 0.0, 600.0, 450.0),
                    (0.0, 450.0, 600.0, 450.0),
                    (600.0, 0.0, 600.0, 900.0),
                ],
            },
            LayoutCase {
                // A single span-2 panel in a 4-column grid fills the band, as
                // row-major has always done: the two columns no tile reaches
                // are not declared, so they cannot sit empty.
                name: "column-major/single panel fills its columns",
                panels: &[(2, 2)],
                minimized: &[],
                columns: None,
                fill_order: COLUMN_MAJOR,
                fill_viewport: true,
                expected_rows: 2,
                expected_regions: &[(0.0, 0.0, 1200.0, 900.0)],
            },
            LayoutCase {
                name: "spans/clamp to the grid maxima",
                panels: &[(9, 9)],
                minimized: &[],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: true,
                expected_rows: 6,
                expected_regions: &[(0.0, 0.0, 1200.0, 900.0)],
            },
            LayoutCase {
                name: "minimized/panels are excluded from track math",
                panels: &[(4, 1), (4, 1)],
                minimized: &[1],
                columns: None,
                fill_order: ROW_MAJOR,
                fill_viewport: true,
                expected_rows: 1,
                expected_regions: &[(0.0, 0.0, 1200.0, 900.0)],
            },
        ];

        let surface = SurfaceProfile::from_logical_width(
            1200.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let workspace = Region::new(0.0, 0.0, 1200.0, 900.0);
        for case in cases {
            let mut layout = LayoutBuilder::new();
            let kinds = [
                TestPanel::One,
                TestPanel::Two,
                TestPanel::Three,
                TestPanel::Four,
            ];
            let mut panels = case
                .panels
                .iter()
                .enumerate()
                .map(|(index, &(w, h))| {
                    layout
                        .at(kinds[index], 0.0, 0.0, 20.0, 10.0)
                        .with_tile(w, h)
                })
                .collect::<Vec<_>>();
            for &index in case.minimized {
                panels[index].state = crate::WinState::Minimized;
            }
            let snapshot = Snapshot::from_defaults(
                panels,
                Mode::Tiling,
                Viewport {
                    width: 1200.0,
                    height: 900.0,
                    units: Units::CssPx,
                },
            );
            let mut metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
            // This table isolates span packing. Default spacing has its own
            // contract tests above.
            metrics.gap = 0.0;
            metrics.padding = 0.0;
            metrics.fill_viewport = case.fill_viewport;
            metrics.fill_order = case.fill_order;
            if let Some(columns) = case.columns {
                metrics.columns = columns;
            }

            let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
            let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
            assert_eq!(grid.rows, case.expected_rows, "{}: grid rows", case.name);

            let regions = scratch
                .tile_rows
                .iter()
                .map(|placement| tile_region(workspace, grid, *placement, 0.0).0)
                .map(|region| (region.x, region.y, region.w, region.h))
                .collect::<Vec<_>>();
            assert_eq!(
                regions,
                case.expected_regions.to_vec(),
                "{}: panel regions",
                case.name
            );
        }
    }

    /// Growing one panel's `row_span` must not move or resize any panel in a
    /// different row.
    ///
    /// The old projector computed ONE `track_h = max(natural, usable_h / rows)`.
    /// Raising a panel's `row_span` raises `rows`, which lowers
    /// `usable_h / rows`, which lowered `track_h` — so resizing one tile
    /// silently shrank every other tile. Concretely, on a 1400x900 band with
    /// 1px gap and padding and 150px natural rows, three stacked 1-row tiles
    /// projected 298.667px rows; growing the last tile to `row_span: 2` made
    /// it 223.75px for ALL of them.
    #[test]
    fn resizing_one_panel_leaves_panels_in_other_rows_untouched() {
        let workspace = Region::new(0.0, 0.0, 1400.0, 900.0);
        let surface = SurfaceProfile::from_logical_width(
            1400.0,
            crate::WEB_COMPACT_MAX,
            crate::WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: false,
                hover: true,
                keyboard: true,
            },
        );
        let kinds = [TestPanel::One, TestPanel::Two, TestPanel::Three];

        // Project a three-tile single column, then the same layout with the
        // LAST tile grown to span two rows. Growing the last tile is the
        // trigger: the row count goes 3 -> 4, and the row it sits in is last,
        // so no other panel has any reason to move.
        let project = |spans: &[(u8, u8)]| {
            let mut layout = LayoutBuilder::new();
            let panels = spans
                .iter()
                .enumerate()
                .map(|(index, &(w, h))| {
                    layout
                        .at(kinds[index], 0.0, 0.0, 20.0, 10.0)
                        .with_tile(w, h)
                })
                .collect::<Vec<_>>();
            let snapshot = Snapshot::from_defaults(
                panels,
                Mode::Tiling,
                Viewport {
                    width: workspace.w,
                    height: workspace.h,
                    units: Units::CssPx,
                },
            );
            let mut metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
            metrics.columns = 1;
            // The invariant under test is row independence, not viewport
            // filling; slack sharing is a separate contract.
            metrics.fill_viewport = false;
            let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
            let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);
            let regions = scratch
                .tile_rows
                .iter()
                .map(|placement| {
                    let region = tile_region(workspace, grid, *placement, 0.0).0;
                    (region.x, region.y, region.w, region.h)
                })
                .collect::<Vec<_>>();
            (grid, regions)
        };

        let (before, before_regions) = project(&[(1, 1), (1, 1), (1, 1)]);
        let (after, after_regions) = project(&[(1, 1), (1, 1), (1, 2)]);

        assert_eq!(before.rows, 3, "three one-row tiles need three rows");
        assert_eq!(
            after.rows, 4,
            "growing the last tile's row_span must add a row — this is the \
             trigger that used to shrink every other row"
        );

        // Rows stay uniform at the natural height. A panel whose row_span
        // grows does NOT make its anchor row taller - it simply covers more
        // rows - so every other row keeps its height and its offset. This is
        // the invariant: row height must not depend on the row COUNT.
        assert_eq!(before.row_heights.get(0), before.row_heights.get(2));
        assert_eq!(
            after.row_heights.get(0),
            after.row_heights.get(1),
            "untouched rows still match each other"
        );
        assert_eq!(
            after.row_heights.get(0),
            before.row_heights.get(0),
            "adding a row must not resize the rows that already existed"
        );

        // The real payoff: panels outside the grown panel's row keep their
        // exact geometry, even though the grid gained a row.
        assert_eq!(
            &before_regions[..2],
            &after_regions[..2],
            "panels in earlier rows must be byte-identical after the resize"
        );

        // The invariant: every panel NOT in the resized panel's row keeps an
        // identical region. Under the old single `track_h` all three of these
        // changed from 298.667px tall to 223.75px tall.
        for index in 0..2 {
            assert_eq!(
                after_regions[index], before_regions[index],
                "panel {index} sits above the resized row and must not move"
            );
        }
        assert_ne!(
            after_regions[2], before_regions[2],
            "the resized panel itself must actually change"
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        /// Every declared cell has a tile on it: the packers stretch a shelf or
        /// a column to its full span and the grid declares only reached columns,
        /// whatever the author's spans ask for.
        #[test]
        fn every_declared_cell_holds_a_tile(
            spans in prop::collection::vec((1_u8..=3, 1_u8..=3), 1..=4),
            width in 240.0_f64..2400.0,
            column_major in any::<bool>(),
        ) {
            let mut layout = LayoutBuilder::new();
            let kinds = [TestPanel::One, TestPanel::Two, TestPanel::Three, TestPanel::Four];
            let panels = spans
                .iter()
                .enumerate()
                .map(|(index, &(w, h))| {
                    layout
                        .at(kinds[index], 0.0, 0.0, 20.0, 10.0)
                        .with_tile(w, h)
                })
                .collect::<Vec<_>>();
            let snapshot = Snapshot::from_defaults(
                panels,
                Mode::Tiling,
                Viewport { width, height: 900.0, units: Units::CssPx },
            );
            // The surface class picks the column count, so a width sweep is a
            // sweep of compact, tablet and regular layouts.
            let surface = SurfaceProfile::from_logical_width(
                width,
                crate::WEB_COMPACT_MAX,
                crate::WEB_TABLET_MAX,
                SurfaceCapabilities { coarse_pointer: false, hover: true, keyboard: true },
            );
            let mut metrics = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface);
            metrics.gap = 0.0;
            metrics.padding = 0.0;
            metrics.fill_order = if column_major {
                TileFillOrder::ColumnMajor
            } else {
                TileFillOrder::RowMajor
            };
            let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
            let declared = metrics.columns;
            let workspace = Region::new(0.0, 0.0, width, 900.0);
            let grid = project_tiles(&snapshot, workspace, &metrics, &mut scratch);

            prop_assert!(grid.columns >= 1 && grid.columns <= declared.max(1));
            let mut covered = vec![false; grid.rows as usize * grid.columns as usize];
            for placement in &scratch.tile_rows {
                prop_assert!(placement.column as u16 + placement.column_span as u16 <= grid.columns as u16);
                prop_assert!(placement.row + placement.row_span as u16 <= grid.rows);
                for row in placement.row..placement.row + placement.row_span as u16 {
                    for column in placement.column..placement.column + placement.column_span {
                        covered[row as usize * grid.columns as usize + column as usize] = true;
                    }
                }
            }
            prop_assert!(
                covered.iter().all(|cell| *cell),
                "uncovered cell with spans {:?}, width {}, column-major {}: {} rows x {} columns",
                spans, width, column_major, grid.rows, grid.columns
            );
        }
    }
}
