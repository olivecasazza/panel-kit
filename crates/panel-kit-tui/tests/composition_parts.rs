#[path = "support/composition.rs"]
mod support;

use panel_kit_core::frame::{
    project_dock_into, project_panel, ChromeProjectionInput, PanelProjectionInput, Placement,
    ProjectionBuffer, RowHeights, TileGridProjection, MAX_TILE_ROWS,
};
use panel_kit_core::reducer::{HitTarget, PanelPart, Snapshot, Viewport};
use panel_kit_core::{
    ChromeMetrics, Clamp, LayoutBuilder, Mode, PanelCatalog, Region, Units, WinState,
};
use panel_kit_tui::widgets::{self, TuiHitBuffer};
use panel_kit_tui::{ResolvedTuiTheme, TerminalCharset};
use ratatui::layout::{Position, Rect};
use ratatui::widgets::Paragraph;

use support::{
    buffer_contains, fixed_snapshot, project_cells, rect_from_region, regular_cells_surface,
    render_to_buffer, TestPanel,
};

#[test]
fn tui_panel_inner_matches_projection() {
    let (snapshot, catalog) = fixed_snapshot(Mode::Floating);
    let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
    let projected = project_cells(&snapshot, &mut scratch);
    let panel = projected
        .panels
        .iter()
        .find(|panel| panel.key == TestPanel::Alpha)
        .copied()
        .expect("alpha projects");
    let meta = catalog.get(panel.key).expect("alpha metadata exists");
    let mut hit_buffer = TuiHitBuffer::with_capacity(1, 0);
    let expected = rect_from_region(panel.chrome.body);
    let mut actual = None;

    render_to_buffer(80, 24, |frame| {
        actual = Some(widgets::panel::draw_panel_chrome(
            frame,
            panel,
            meta,
            &ResolvedTuiTheme::default(),
            TerminalCharset::Ascii,
            &mut hit_buffer,
        ));
    });

    assert_eq!(actual, Some(expected));
}
#[test]
fn tui_panel_title_and_traffic_lights_do_not_collide() {
    let (snapshot, catalog) = fixed_snapshot(Mode::Floating);
    let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
    let projected = project_cells(&snapshot, &mut scratch);
    let panel = projected
        .panels
        .iter()
        .find(|panel| panel.key == TestPanel::Alpha)
        .copied()
        .expect("alpha projects");
    let meta = catalog.get(panel.key).expect("alpha metadata exists");
    let mut hit_buffer = TuiHitBuffer::with_capacity(1, 0);
    let theme = ResolvedTuiTheme::default();

    let buffer = render_to_buffer(80, 24, |frame| {
        widgets::panel::draw_panel_surface(
            frame,
            panel,
            &theme,
            TerminalCharset::Ascii,
            &mut hit_buffer,
        );
        widgets::panel::draw_panel_chrome(
            frame,
            panel,
            meta,
            &theme,
            TerminalCharset::Ascii,
            &mut hit_buffer,
        );
        widgets::panel::draw_traffic_lights(
            frame,
            panel,
            projected.mode,
            None,
            &theme,
            TerminalCharset::Ascii,
            &mut hit_buffer,
        );
    });

    // Title "Alpha" must be present uncorrupted in the rendered buffer
    assert!(
        buffer_contains(&buffer, "Alpha"),
        "Title 'Alpha' must not be overwritten by traffic lights: {:?}",
        (0..buffer.area.height)
            .map(|y| (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>())
            .collect::<Vec<_>>()
    );
}

#[test]
fn unicode_chrome_is_square_like_the_web_chrome() {
    let (snapshot, catalog) = fixed_snapshot(Mode::Floating);
    let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
    let projected = project_cells(&snapshot, &mut scratch);
    let panel = projected
        .panels
        .iter()
        .find(|panel| panel.key == TestPanel::Alpha)
        .copied()
        .expect("alpha projects");
    let meta = catalog.get(panel.key).expect("alpha metadata exists");
    let mut hit_buffer = TuiHitBuffer::with_capacity(1, 0);
    let theme = ResolvedTuiTheme::default();

    let buffer = render_to_buffer(80, 24, |frame| {
        widgets::panel::draw_panel_surface(
            frame,
            panel,
            &theme,
            TerminalCharset::Unicode,
            &mut hit_buffer,
        );
        widgets::panel::draw_panel_chrome(
            frame,
            panel,
            meta,
            &theme,
            TerminalCharset::Unicode,
            &mut hit_buffer,
        );
        widgets::panel::draw_traffic_lights(
            frame,
            panel,
            projected.mode,
            None,
            &theme,
            TerminalCharset::Unicode,
            &mut hit_buffer,
        );
    });

    let outer = rect_from_region(panel.chrome.outer);
    let corners = [
        buffer[(outer.left(), outer.top())].symbol(),
        buffer[(outer.right() - 1, outer.top())].symbol(),
        buffer[(outer.left(), outer.bottom() - 1)].symbol(),
        buffer[(outer.right() - 1, outer.bottom() - 1)].symbol(),
    ];
    assert_eq!(corners, ["┌", "┐", "└", "┘"]);
    let cells: Vec<&str> = (0..buffer.area.height)
        .flat_map(|y| (0..buffer.area.width).map(move |x| (x, y)))
        .map(|at| buffer[at].symbol())
        .collect();
    let lights = cells.iter().filter(|cell| **cell == "■").count();
    assert!(lights > 0, "the lights draw as squares");
    assert!(!cells.iter().any(|cell| ["●", "◉", "╭", "╮"].contains(cell)));
}
#[test]
fn tui_panel_resize_grip_aligns_with_bottom_right_border() {
    let (snapshot, catalog) = fixed_snapshot(Mode::Floating);
    let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
    let projected = project_cells(&snapshot, &mut scratch);
    let panel = projected
        .panels
        .iter()
        .find(|panel| panel.key == TestPanel::Alpha)
        .copied()
        .expect("alpha projects");
    let meta = catalog.get(panel.key).expect("alpha metadata exists");
    let mut hit_buffer = TuiHitBuffer::with_capacity(1, 0);
    let theme = ResolvedTuiTheme::default();

    let outer = rect_from_region(panel.chrome.outer);
    let resize_hit = panel.chrome.resize_hit.map(rect_from_region).unwrap();
    eprintln!("outer: {outer:?}, resize_hit: {resize_hit:?}");

    // Hover directly on resize_hit
    let hover = Some(ratatui::layout::Position::new(resize_hit.x, resize_hit.y));
    let buffer = render_to_buffer(80, 24, |frame| {
        widgets::panel::draw_panel_surface(
            frame,
            panel,
            &theme,
            TerminalCharset::Ascii,
            &mut hit_buffer,
        );
        widgets::panel::draw_panel_chrome(
            frame,
            panel,
            meta,
            &theme,
            TerminalCharset::Ascii,
            &mut hit_buffer,
        );
        widgets::panel::draw_resize_grip(frame, panel, hover, &theme, &mut hit_buffer);
    });

    // The glyph '+' must be drawn exactly at (outer.right() - 1, outer.bottom() - 1)
    let expected_x = outer.right().saturating_sub(1);
    let expected_y = outer.bottom().saturating_sub(1);
    eprintln!("expected: ({expected_x}, {expected_y})");
    assert_eq!(buffer[(expected_x, expected_y)].symbol(), "+");
}

#[test]
fn standalone_panel_surface_draws_no_implicit_chrome_or_dock() {
    let mut layout = LayoutBuilder::new();
    let panel = layout.at(TestPanel::Alpha, 2.0, 1.0, 14.0, 5.0);
    let chrome = ChromeProjectionInput::surface_only(ChromeMetrics::CELLS);
    let projected = project_panel(
        &panel,
        0,
        PanelProjectionInput {
            viewport: Region::new(0.0, 0.0, 40.0, 12.0),
            preferred_mode: Mode::Floating,
            surface: regular_cells_surface(),
            focused: true,
            pointer_dragging: false,
            tile_role: panel_kit_core::tile_drag::TileRole::Resting,
            workspace_scroll: 0.0,
            clamp: &Clamp::CELLS,
            chrome: &chrome,
            tile_grid: None,
            tiled_placement: None,
        },
    )
    .expect("surface-only panel projects");
    let mut hit_buffer = TuiHitBuffer::with_capacity(1, 0);
    let expected = rect_from_region(projected.region);
    let mut actual = None;

    let buffer = render_to_buffer(40, 12, |frame| {
        let body = widgets::panel::draw_panel_surface(
            frame,
            projected,
            &ResolvedTuiTheme::default(),
            TerminalCharset::Ascii,
            &mut hit_buffer,
        );
        actual = Some(body);
        frame.render_widget(Paragraph::new("BODY"), body);
    });

    assert_eq!(actual, Some(expected));
    assert_cells(&buffer, expected.x, expected.y, "BODY");
    assert_row_is_blank(&buffer, expected.x, expected.y + 1, expected.width);
    assert!(!buffer_contains(&buffer, "Alpha"));
    assert!(!buffer_contains(&buffer, "dock:"));
    assert_eq!(
        hit_buffer.hit_test((expected.x as f64, expected.y as f64)),
        Some(HitTarget::Panel {
            key: TestPanel::Alpha,
            part: PanelPart::Surface
        })
    );
}

#[test]
fn draw_dock_is_callable_alone_for_replace_only_dock_composition() {
    let mut layout = LayoutBuilder::new();
    let mut panels = vec![
        layout.at(TestPanel::Alpha, 0.0, 0.0, 20.0, 5.0),
        layout.at(TestPanel::Docked, 0.0, 0.0, 20.0, 5.0),
    ];
    panels[1].state = WinState::Minimized;
    let catalog = PanelCatalog::from_panel_kind_layout(&panels).expect("catalog builds");
    let dock_region = Region::new(0.0, 8.0, 40.0, 3.0);
    let mut dock = Vec::with_capacity(1);
    project_dock_into(&panels, dock_region, &mut dock);
    let mut hit_buffer = TuiHitBuffer::with_capacity(0, 1);

    let theme = ResolvedTuiTheme::default();
    let buffer = render_to_buffer(40, 12, |frame| {
        widgets::dock::draw_dock(
            frame,
            rect_from_region(dock_region),
            &dock,
            widgets::dock::DockRenderContext {
                catalog: &catalog,
                label: "dock:",
                theme: &theme,
                charset: TerminalCharset::Ascii,
            },
            &mut hit_buffer,
        );
    });

    assert!(buffer_contains(&buffer, "dock:"));
    assert!(buffer_contains(&buffer, "Docked"));
    // The chip " [Docked]" is rendered at x=6..16, y=9.
    // Clicking the chip text hits the docked panel.
    assert_eq!(
        hit_buffer.hit_test((8.5, 9.5)),
        Some(HitTarget::Dock {
            key: TestPanel::Docked
        })
    );
}

#[test]
fn parameterized_dock_chips_are_clickable_for_all_docked_panels() {
    let mut layout = LayoutBuilder::new();
    let mut panels = vec![
        layout.at(TestPanel::Alpha, 0.0, 0.0, 20.0, 5.0),
        layout.at(TestPanel::Beta, 0.0, 0.0, 20.0, 5.0),
        layout.at(TestPanel::Docked, 0.0, 0.0, 20.0, 5.0),
    ];
    panels[0].state = WinState::Minimized;
    panels[2].state = WinState::Minimized;
    let catalog = PanelCatalog::from_panel_kind_layout(&panels).expect("catalog builds");
    let dock_region = Region::new(0.0, 10.0, 60.0, 3.0);
    let mut dock = Vec::new();
    project_dock_into(&panels, dock_region, &mut dock);
    assert_eq!(dock.len(), 2);

    let mut hit_buffer = TuiHitBuffer::with_capacity(0, 2);
    let theme = ResolvedTuiTheme::default();
    let buffer = render_to_buffer(60, 14, |frame| {
        widgets::dock::draw_dock(
            frame,
            rect_from_region(dock_region),
            &dock,
            widgets::dock::DockRenderContext {
                catalog: &catalog,
                label: "dock:",
                theme: &theme,
                charset: TerminalCharset::Ascii,
            },
            &mut hit_buffer,
        );
    });

    assert!(buffer_contains(&buffer, "[Alpha]"));
    assert!(buffer_contains(&buffer, "[Docked]"));

    // Both Alpha and Docked must be clickable in their recorded hit zones
    let alpha_hit = hit_buffer.hit_test((8.0, 11.0));
    assert_eq!(
        alpha_hit,
        Some(HitTarget::Dock {
            key: TestPanel::Alpha
        })
    );

    let docked_hit = hit_buffer.hit_test((17.0, 11.0));
    assert_eq!(
        docked_hit,
        Some(HitTarget::Dock {
            key: TestPanel::Docked
        })
    );
}

#[test]
fn parameterized_resize_grip_aligns_across_modes_and_dimensions() {
    for mode in [Mode::Floating, Mode::Tiling] {
        for (w, h) in [(20.0, 8.0), (35.0, 12.0), (46.0, 9.0)] {
            let mut layout = LayoutBuilder::new();
            let panels = vec![layout.at(TestPanel::Alpha, 2.0, 1.0, w, h).with_tile(2, 2)];
            let snapshot = Snapshot::from_defaults(
                panels,
                mode,
                Viewport {
                    width: 100.0,
                    height: 30.0,
                    units: Units::Cells,
                },
            );
            let mut scratch = ProjectionBuffer::with_panel_capacity(1);
            let projected = project_cells(&snapshot, &mut scratch);
            let panel = projected.panels[0];
            let catalog = PanelCatalog::from_panel_kind_layout(&snapshot.panels).unwrap();
            let meta = catalog.get(panel.key).unwrap();
            let mut hit_buffer = TuiHitBuffer::with_capacity(1, 0);
            let theme = ResolvedTuiTheme::default();
            let outer = rect_from_region(panel.chrome.outer);

            let buffer = render_to_buffer(100, 30, |frame| {
                widgets::panel::draw_panel_surface(
                    frame,
                    panel,
                    &theme,
                    TerminalCharset::Ascii,
                    &mut hit_buffer,
                );
                widgets::panel::draw_panel_chrome(
                    frame,
                    panel,
                    meta,
                    &theme,
                    TerminalCharset::Ascii,
                    &mut hit_buffer,
                );
                // Hover at bottom-right corner to activate glyph
                let hover = Some(Position::new(outer.right() - 1, outer.bottom() - 1));
                widgets::panel::draw_resize_grip(frame, panel, hover, &theme, &mut hit_buffer);
            });

            // The corner cell must be the glyph '+'
            assert_eq!(
                buffer[(outer.right() - 1, outer.bottom() - 1)].symbol(),
                "+",
                "Mode {mode:?}, size ({w}, {h}): resize grip must align exactly with bottom-right border"
            );
        }
    }
}

#[test]
fn panels_extending_below_or_outside_frame_area_never_panic() {
    let mut layout = LayoutBuilder::new();
    // Panel Beta extends down to y = 35 + 15 = 50, well past the 39-row buffer limit
    let panels = vec![
        layout.at(TestPanel::Alpha, 2.0, 1.0, 30.0, 10.0),
        layout.at(TestPanel::Beta, 2.0, 35.0, 30.0, 15.0),
    ];
    let snapshot = Snapshot::from_defaults(
        panels,
        Mode::Floating,
        Viewport {
            width: 67.0,
            height: 39.0,
            units: Units::Cells,
        },
    );
    let mut scratch = ProjectionBuffer::with_panel_capacity(2);
    let projected = project_cells(&snapshot, &mut scratch);
    let catalog = PanelCatalog::from_panel_kind_layout(&snapshot.panels).unwrap();
    let mut hit_buffer = TuiHitBuffer::with_capacity(2, 0);
    let theme = ResolvedTuiTheme::default();

    // Render into the exact buffer size from the panic (width: 67, height: 39)
    render_to_buffer(67, 39, |frame| {
        for panel in projected.panels.iter().copied() {
            let meta = catalog.get(panel.key).unwrap();
            widgets::panel::draw_panel_surface(
                frame,
                panel,
                &theme,
                TerminalCharset::Ascii,
                &mut hit_buffer,
            );
            widgets::panel::draw_panel_chrome(
                frame,
                panel,
                meta,
                &theme,
                TerminalCharset::Ascii,
                &mut hit_buffer,
            );
            widgets::panel::draw_traffic_lights(
                frame,
                panel,
                projected.mode,
                None,
                &theme,
                TerminalCharset::Ascii,
                &mut hit_buffer,
            );
            widgets::panel::draw_resize_grip(frame, panel, None, &theme, &mut hit_buffer);
        }
    });
}

#[test]
fn web_and_tui_use_same_tile_grid_projection() {
    // Uniform tracks: the row offset is still the sum of the rows above it,
    // and with equal rows that is `row * track_h`.
    let uniform = TileGridProjection {
        columns: 4,
        rows: 3,
        track_w: 5.0,
        row_heights: RowHeights([2.0; MAX_TILE_ROWS]),
        gap: 1.0,
        padding: 1.0,
    };
    let placement = Placement::Tiled {
        column: 1,
        row: 2,
        column_span: 2,
        row_span: 1,
    };

    assert_eq!(
        widgets::panel::tiled_cell_rect(placement, uniform, Rect::new(10, 5, 30, 10), 1.0),
        Some(Rect::new(17, 11, 11, 2))
    );

    // Non-uniform tracks: the same placement must land lower, because row 1
    // is taller than row 0. A shared track height could not express this.
    let mut heights = [1.0; MAX_TILE_ROWS];
    heights[1] = 2.0;
    heights[2] = 4.0;
    let non_uniform = TileGridProjection {
        columns: 4,
        rows: 3,
        track_w: 5.0,
        row_heights: RowHeights(heights),
        gap: 1.0,
        padding: 1.0,
    };
    assert_eq!(
        widgets::panel::tiled_cell_rect(placement, non_uniform, Rect::new(10, 5, 30, 10), 1.0),
        Some(Rect::new(17, 10, 11, 4))
    );
    // A panel on row 0 sits directly under the padding, unaffected by the
    // taller rows below it.
    assert_eq!(
        widgets::panel::tiled_cell_rect(
            Placement::Tiled {
                column: 0,
                row: 0,
                column_span: 1,
                row_span: 1,
            },
            non_uniform,
            Rect::new(10, 5, 30, 10),
            1.0,
        ),
        Some(Rect::new(11, 5, 5, 1))
    );
}

fn assert_cells(buffer: &ratatui::buffer::Buffer, x: u16, y: u16, expected: &str) {
    for (offset, ch) in expected.chars().enumerate() {
        assert_eq!(buffer[(x + offset as u16, y)].symbol(), ch.to_string());
    }
}

fn assert_row_is_blank(buffer: &ratatui::buffer::Buffer, x: u16, y: u16, width: u16) {
    for offset in 0..width {
        assert_eq!(buffer[(x + offset, y)].symbol(), " ");
    }
}

#[test]
fn fractional_tracks_snap_to_shared_cell_edges() {
    // 118 cells over 4 columns and 41 rows over 3 shelves: neither divides
    // evenly, so truncating origin and size separately opens 1-cell seams.
    let grid = TileGridProjection {
        columns: 4,
        rows: 3,
        track_w: 29.5,
        row_heights: RowHeights([41.0 / 3.0; MAX_TILE_ROWS]),
        gap: 0.0,
        padding: 0.0,
    };
    let workspace = Rect::new(1, 1, 118, 41);
    let cell = |column, row| {
        widgets::panel::tiled_cell_rect(
            Placement::Tiled {
                column,
                row,
                column_span: 1,
                row_span: 1,
            },
            grid,
            workspace,
            0.0,
        )
        .expect("tiled placement converts")
    };

    for column in 0..3 {
        assert_eq!(
            cell(column, 0).right(),
            cell(column + 1, 0).x,
            "column {column} seam"
        );
    }
    for row in 0..2 {
        assert_eq!(cell(0, row).bottom(), cell(0, row + 1).y, "row {row} seam");
    }
    assert_eq!(
        cell(3, 0).right(),
        workspace.right(),
        "last column reaches the edge"
    );
    assert_eq!(
        cell(0, 2).bottom(),
        workspace.bottom(),
        "last row reaches the edge"
    );
}

#[test]
fn panels_overflowing_the_workspace_leave_the_dock_rows_untouched() {
    let (snapshot, catalog) = fixed_snapshot(Mode::Floating);
    let mut scratch = ProjectionBuffer::with_panel_capacity(snapshot.panels.len());
    let projected = project_cells(&snapshot, &mut scratch);
    let panel = projected
        .panels
        .iter()
        .find(|panel| panel.key == TestPanel::Alpha)
        .copied()
        .expect("alpha projects");
    let meta = catalog.get(panel.key).expect("alpha metadata exists");
    let outer = rect_from_region(panel.chrome.outer);
    // A workspace that ends halfway down the panel, with a dock row below it.
    let clip = Rect::new(0, 0, 80, outer.y + outer.height / 2);
    let dock_row = clip.bottom();
    let mut hits = TuiHitBuffer::with_capacity(1, 0);
    let mut clip_scratch = widgets::ClipScratch::default();

    let buffer = render_to_buffer(80, 24, |frame| {
        frame.render_widget(
            Paragraph::new("~".repeat(80 * 24)).wrap(ratatui::widgets::Wrap { trim: false }),
            frame.area(),
        );
        widgets::paint_clipped(frame, clip, &mut clip_scratch, |frame| {
            widgets::panel::draw_panel_surface(
                frame,
                panel,
                &ResolvedTuiTheme::default(),
                TerminalCharset::Ascii,
                &mut hits,
            );
            widgets::panel::draw_panel_chrome(
                frame,
                panel,
                meta,
                &ResolvedTuiTheme::default(),
                TerminalCharset::Ascii,
                &mut hits,
            );
        });
    });
    hits.clip_panels(clip);

    for x in outer.x..outer.right() {
        assert_eq!(
            buffer[(x, dock_row)].symbol(),
            "~",
            "panel painted over row {dock_row} at column {x}"
        );
        assert_ne!(
            buffer[(x, outer.y)].symbol(),
            "~",
            "panel top edge must still paint at column {x}"
        );
    }
    let below = (f64::from(outer.x + 1), f64::from(dock_row));
    assert_eq!(
        hits.hit_test(below),
        None,
        "a clipped-away panel part must not answer hits"
    );
}
