#[path = "support/legacy_chart_painters.rs"]
mod legacy_chart_painters;
#[allow(dead_code)]
#[path = "../../../examples/support/workspace_canary.rs"]
mod workspace_canary;

use panel_kit_core::badge::{display_label, BadgeAction, BadgeClickKind, BadgeKind, BadgeSpec};
use panel_kit_core::widgets::charts::{
    BoxItemView, FiveNum, FlameSpanModel, GaugeModel, SeriesView,
};
use panel_kit_core::widgets::meter::{self as core_meter, MeterModel};
use panel_kit_core::widgets::status::{StatusModel, StatusState};
use panel_kit_core::widgets::data_table::TableState;
use panel_kit_core::widgets::table::{
    ColumnWidth, TableCell, TableColumn, TableModel, TableRow, TableView, TextAlign,
};
use panel_kit_core::widgets::data_table::ColumnKind;
use panel_kit_tui::scroll::PanelScroll;
use panel_kit_tui::{badge, charts, meter, status, table, ResolvedTuiTheme};
use ratatui::backend::TestBackend;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row};
use ratatui::Terminal;

#[test]
fn badge_actions_match_across_backends() {
    let mut spec = BadgeSpec::new("tag", "browser-tui", BadgeKind::Tag);
    spec.click_kind = BadgeClickKind::Clicked;
    spec.with_plus = true;
    spec.with_x = true;
    spec.emit_hover = true;

    assert_eq!(
        spec.primary_action(),
        BadgeAction::Clicked {
            field: "tag".into(),
            value: "browser-tui".into(),
        }
    );
    assert_eq!(
        spec.plus_action(),
        BadgeAction::AddFilter {
            field: "tag".into(),
            value: "browser-tui".into(),
        }
    );
    assert_eq!(
        spec.x_action(),
        BadgeAction::Toggle {
            field: "tag".into(),
            value: "browser-tui".into(),
        }
    );
    assert_eq!(
        spec.hover_action(),
        Some(BadgeAction::Hovered {
            field: "tag".into(),
            value: "browser-tui".into(),
        })
    );

    let theme = ResolvedTuiTheme::default();
    let spans = badge::spans(&spec, &theme);

    assert_eq!(badge::width(&spec), 13);
    assert_eq!(spans.len(), 3);
}

#[test]
fn canary_providers_return_core_widget_models() {
    let badges: Vec<BadgeSpec> = workspace_canary::demo_badges();
    let table: TableModel = workspace_canary::node_rows();
    let metrics = workspace_canary::Metrics::new();
    let series: [SeriesView<'_>; 2] = metrics.series();
    let boxes: Vec<BoxItemView<'_>> = metrics.boxes();
    let flame: Vec<FlameSpanModel> = metrics.flame();
    let gauges: [GaugeModel; 4] = workspace_canary::capacity_items();

    assert_eq!(badges[0].value, "browser-tui");
    assert_eq!(table.columns[0].title, "node");
    assert_eq!(series[0].name, "eval/ms");
    assert_eq!(boxes.len(), workspace_canary::STAGES.len());
    assert_eq!(flame[0].label, "session");
    assert_eq!(gauges[0].label, "vfs");
}

#[test]
fn canary_node_table_is_buffer_identical_after_core_model_switch() {
    let theme = ResolvedTuiTheme::default();
    let model = workspace_canary::node_rows();
    let area = Rect::new(0, 0, 38, 4);
    let view = TableView {
        columns: &model.columns,
        rows: &model.rows.iter().collect::<Vec<_>>(),
    };

    let mut panels = test_registry();
    let core_buffer = render_to_buffer(|frame| {
        table::table(frame, area, &theme, &TestKey::One, &mut panels, view, &TableState::default());
    });
    let native_rows = native_rows_from_core_table(&model);
    let native_widths = [
        Constraint::Length(12),
        Constraint::Length(10),
        Constraint::Length(10),
    ];
    let native_buffer = render_to_buffer(|frame| {
        table::table_native(
            frame,
            area,
            &theme,
            &["node", "load", ""],
            &native_widths,
            native_rows.clone(),
        )
    });

    assert_eq!(
        without_scrollbar_column(&core_buffer, area.right() - 1),
        without_scrollbar_column(&native_buffer, area.right() - 1)
    );
}

#[test]
fn a_columns_declared_alignment_is_painted_whatever_its_kind() {
    let theme = ResolvedTuiTheme::default();
    let column = |key: &str, kind, align| TableColumn {
        key: key.into(),
        title: key.into(),
        width: ColumnWidth::Fixed { value: 8 },
        align,
        kind,
    };
    let columns = vec![
        column("name", ColumnKind::Text, TextAlign::Left),
        column("count", ColumnKind::Number, TextAlign::Right),
        column("plain", ColumnKind::Number, TextAlign::Left),
    ];
    let rows = [TableRow {
        id: "r1".into(),
        tags: Vec::new(),
        cells: vec![TableCell::Text("ab".into()), TableCell::Text("42".into()), TableCell::Text("7".into())],
    }];
    let view = TableView { columns: &columns, rows: &rows.iter().collect::<Vec<_>>() };
    let area = Rect::new(0, 0, 26, 2);

    let mut panels = test_registry();
    let buffer = render_to_buffer_size(26, 2, |frame| {
        table::table(frame, area, &theme, &TestKey::One, &mut panels, view, &TableState::default());
    });
    let line = |y| (0..26).map(|x| buffer[(x, y)].symbol().to_owned()).collect::<String>();

    // A number declared left stays left; one declared right is flush right.
    assert_eq!(line(0), format!("{:<8} {:>8} {:<8}", "name", "count", "plain"));
    assert_eq!(line(1), format!("{:<8} {:>8} {:<8}", "ab", "42", "7"));
}

#[test]
fn canary_provider_widgets_are_buffer_identical_after_core_model_switch() {
    let core_model_buffer = render_core_canary_provider_buffer();
    let legacy_buffer = render_legacy_canary_provider_buffer();

    assert_eq!(
        without_scrollbar_column(&core_model_buffer, 37),
        without_scrollbar_column(&legacy_buffer, 37)
    );
}

#[test]
fn widget_painters_render_core_models_to_test_backend() {
    let theme = ResolvedTuiTheme::default();
    let mut terminal = Terminal::new(TestBackend::new(64, 16)).expect("test backend initializes");
    let columns = vec![
        TableColumn {
            key: "node".into(),
            title: "node".into(),
            width: ColumnWidth::Fixed { value: 12 },
            align: TextAlign::Left,
            kind: ColumnKind::Text,
        },
        TableColumn {
            key: "load".into(),
            title: "load".into(),
            width: ColumnWidth::Fixed { value: 10 },
            align: TextAlign::Left,
            kind: ColumnKind::Text,
        },
        TableColumn {
            key: "detail".into(),
            title: "detail".into(),
            width: ColumnWidth::Flex { weight: 1 },
            align: TextAlign::Left,
            kind: ColumnKind::Text,
        },
    ];
    let rows = [TableRow {
        id: "r1".into(),
        tags: Vec::new(),
        cells: vec![
            TableCell::Status {
                label: "pdx-01".into(),
                color: (39, 201, 63),
            },
            TableCell::Meter {
                ratio: 0.5,
                text: "50%".into(),
                color: Some((39, 201, 63)),
            },
            TableCell::Text("leader".into()),
        ],
    }];
    let view = TableView {
        columns: &columns,
        rows: &rows.iter().collect::<Vec<_>>(),
    };
    let status_model = StatusModel {
        label: "ready".into(),
        state: StatusState::Ok,
        color: (39, 201, 63),
    };
    let meter_model = MeterModel {
        label: "queue".into(),
        ratio: 0.5,
        text: "50%".into(),
        color: Some((39, 201, 63)),
    };
    let series = [SeriesView {
        name: "eval/ms",
        points: &[(0.0, 1.0), (1.0, 2.0)],
    }];
    let gauges = [GaugeModel {
        label: "queue".into(),
        ratio: 0.5,
        text: "50%".into(),
    }];
    let flame = [FlameSpanModel {
        label: "root".into(),
        depth: 0,
        value: 1.0,
        color: None,
    }];
    let boxes = [BoxItemView {
        label: "stage",
        summary: FiveNum {
            min: 1.0,
            q1: 2.0,
            median: 3.0,
            q3: 4.0,
            max: 5.0,
        },
        color: None,
    }];

    terminal
        .draw(|frame| {
            let mut panels = test_registry();
            table::table(
                frame,
                Rect::new(0, 0, 38, 4),
                &theme,
                &TestKey::One,
                &mut panels,
                view,
                &TableState::default(),
            );
            let status_line = status::line(&status_model);
            frame.render_widget(
                ratatui::widgets::Paragraph::new(status_line),
                Rect::new(40, 0, 20, 1),
            );
            let meter_span = meter::span_model(&meter_model, 8);
            frame.render_widget(
                ratatui::widgets::Paragraph::new(meter_span),
                Rect::new(40, 1, 20, 1),
            );
            charts::time_series(frame, Rect::new(0, 5, 20, 5), &theme, "ms", &series);
            charts::gauges(frame, Rect::new(22, 5, 20, 2), &theme, &gauges);
            charts::flame(frame, Rect::new(44, 5, 12, 2), &theme, &flame);
            charts::boxplot(frame, Rect::new(0, 11, 20, 5), &theme, &boxes);
        })
        .expect("core model painters render");

    let buffer = terminal.backend().buffer();
    assert_cells(buffer, 0, 0, "node");
    assert_eq!(buffer[(40, 0)].symbol(), "●");
    assert_eq!(buffer[(40, 1)].symbol(), "█");
}

fn assert_cells(buffer: &ratatui::buffer::Buffer, x: u16, y: u16, expected: &str) {
    for (offset, ch) in expected.chars().enumerate() {
        assert_eq!(buffer[(x + offset as u16, y)].symbol(), ch.to_string());
    }
}

fn render_to_buffer(render: impl FnMut(&mut ratatui::Frame)) -> ratatui::buffer::Buffer {
    render_to_buffer_size(64, 16, render)
}

fn render_to_buffer_size(
    width: u16,
    height: u16,
    mut render: impl FnMut(&mut ratatui::Frame),
) -> ratatui::buffer::Buffer {
    let mut terminal =
        Terminal::new(TestBackend::new(width, height)).expect("test backend initializes");
    terminal
        .draw(|frame| render(frame))
        .expect("render succeeds");
    terminal.backend().buffer().clone()
}


/// The registry-backed table painter marks overflow in the body's rightmost
/// column, which the hand-built native table painter has no equivalent for.
/// Parity assertions compare the table cells themselves.
fn without_scrollbar_column(
    buffer: &ratatui::buffer::Buffer,
    column: u16,
) -> ratatui::buffer::Buffer {
    let mut stripped = buffer.clone();
    for y in 0..stripped.area.height {
        stripped[(column, y)] = ratatui::buffer::Cell::default();
    }
    stripped
}

/// Painter test key: one panel identity is enough for registry-scoped painters.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TestKey {
    One,
}

impl panel_kit_core::PanelKey for TestKey {}

fn test_registry() -> PanelScroll<TestKey> {
    PanelScroll::new()
}

fn native_rows_from_core_table(model: &TableModel) -> Vec<Row<'_>> {
    model
        .rows
        .iter()
        .map(|row| Row::new(row.cells.iter().map(native_cell_from_core_cell)))
        .collect()
}

fn native_cell_from_core_cell(cell: &TableCell) -> Cell<'_> {
    match cell {
        TableCell::Text(text) => Cell::from(text.as_str()),
        TableCell::Status { label, color } => {
            Cell::from(panel_kit_tui::status::labeled_borrowed(*color, label))
        }
        TableCell::Meter { ratio, text, color } => {
            let span = match color {
                Some(color) => panel_kit_tui::meter::span(*ratio, 8, *color),
                None => ratatui::text::Span::raw(core_meter::bar(*ratio, 8)),
            };
            if text.is_empty() {
                return Cell::from(ratatui::text::Line::from(span));
            }
            Cell::from(ratatui::text::Line::from(vec![
                span,
                ratatui::text::Span::raw(" "),
                ratatui::text::Span::raw(text.as_str()),
            ]))
        }
    }
}

fn render_core_canary_provider_buffer() -> ratatui::buffer::Buffer {
    let theme = ResolvedTuiTheme::default();
    let badges = workspace_canary::demo_badges();
    let table_model = workspace_canary::node_rows();
    let metrics = workspace_canary::Metrics::new();
    let capacity = workspace_canary::capacity_items();
    let series = metrics.series();
    let flame = metrics.flame();
    let boxes = metrics.boxes();
    let table_view = TableView {
        columns: &table_model.columns,
        rows: &table_model.rows.iter().collect::<Vec<_>>(),
    };

    render_to_buffer_size(96, 24, |frame| {
        render_badges(
            frame,
            Rect::new(0, 0, 36, 11),
            &theme,
            &badges,
            badge::spans,
        );
        charts::time_series(frame, Rect::new(38, 0, 30, 7), &theme, "ms", &series);
        charts::gauges(frame, Rect::new(70, 0, 25, 4), &theme, &capacity);
        charts::flame(frame, Rect::new(38, 8, 40, 4), &theme, &flame);
        let mut panels = test_registry();
        table::table(
            frame,
            Rect::new(0, 12, 38, 5),
            &theme,
            &TestKey::One,
            &mut panels,
            table_view,
            &TableState::default(),
        );
        charts::boxplot(frame, Rect::new(40, 13, 50, 7), &theme, &boxes);
    })
}

fn render_legacy_canary_provider_buffer() -> ratatui::buffer::Buffer {
    let theme = ResolvedTuiTheme::default();
    let badges = workspace_canary::demo_badges();
    let table_model = workspace_canary::node_rows();
    let metrics = workspace_canary::Metrics::new();
    let capacity = workspace_canary::capacity_items();
    let series = metrics.series();
    let flame = metrics.flame();
    let boxes = metrics.boxes();
    let header: Vec<&str> = table_model
        .columns
        .iter()
        .map(|column| column.title.as_str())
        .collect();
    let widths: Vec<Constraint> = table_model
        .columns
        .iter()
        .map(|column| native_width_from_core_column(column.width))
        .collect();
    let rows = native_rows_from_core_table(&table_model);

    render_to_buffer_size(96, 24, |frame| {
        render_badges(
            frame,
            Rect::new(0, 0, 36, 11),
            &theme,
            &badges,
            legacy_badge_spans,
        );
        legacy_chart_painters::time_series(frame, Rect::new(38, 0, 30, 7), &theme, "ms", &series);
        legacy_chart_painters::gauges(frame, Rect::new(70, 0, 25, 4), &theme, &capacity);
        legacy_chart_painters::flame(frame, Rect::new(38, 8, 40, 4), &theme, &flame);
        table::table_native(
            frame,
            Rect::new(0, 12, 38, 5),
            &theme,
            &header,
            &widths,
            rows.clone(),
        );
        legacy_chart_painters::boxplot(frame, Rect::new(40, 13, 50, 7), &theme, &boxes);
    })
}

fn render_badges(
    frame: &mut ratatui::Frame,
    area: Rect,
    theme: &ResolvedTuiTheme,
    badges: &[BadgeSpec],
    spans: fn(&BadgeSpec, &ResolvedTuiTheme) -> Vec<Span<'static>>,
) {
    for (row, spec) in badges.iter().take(area.height as usize).enumerate() {
        let rect = Rect::new(
            area.x,
            area.y + row as u16,
            badge::width(spec).min(area.width),
            1,
        );
        frame.render_widget(Paragraph::new(Line::from(spans(spec, theme))), rect);
    }
}

fn legacy_badge_spans(spec: &BadgeSpec, theme: &ResolvedTuiTheme) -> Vec<Span<'static>> {
    let mut style = Style::default().fg(legacy_badge_color(spec, theme));
    if spec.active {
        style = style.add_modifier(Modifier::REVERSED);
    }

    vec![
        Span::styled("[", Style::default().fg(theme.border)),
        Span::styled(display_label(&spec.kind, &spec.value), style),
        Span::styled("]", Style::default().fg(theme.border)),
    ]
}

fn legacy_badge_color(spec: &BadgeSpec, theme: &ResolvedTuiTheme) -> Color {
    if let Some((r, g, b)) = spec.override_color {
        return Color::Rgb(r, g, b);
    }

    match &spec.kind {
        BadgeKind::Tag => theme.info,
        BadgeKind::Doctype | BadgeKind::Author => theme.info,
        BadgeKind::Folder => theme.text_muted,
        BadgeKind::Entity { .. } | BadgeKind::Date => theme.tertiary,
        BadgeKind::Wikilink { resolved: true, .. } => theme.info,
        BadgeKind::Wikilink {
            resolved: false, ..
        } => theme.error,
        BadgeKind::Url { .. } | BadgeKind::Status => theme.success,
        BadgeKind::Generic => theme.border,
    }
}

fn native_width_from_core_column(width: ColumnWidth) -> Constraint {
    match width {
        ColumnWidth::Fixed { value } => Constraint::Length(value),
        ColumnWidth::Flex { weight } => Constraint::Fill(weight),
    }
}

#[test]
fn flame_chart_safely_handles_buffer_overflow_boundaries() {
    let metrics = workspace_canary::Metrics::new();
    let spans = metrics.flame();
    let theme = ResolvedTuiTheme::default();

    // Reproduce the exact boundary from the panic: buffer is 95x15, area exceeds or touches boundary
    for (buf_w, buf_h) in [(95, 15), (40, 5), (80, 24)] {
        for (area_y, area_h) in [(0, 15), (2, 15), (10, 20)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                charts::flame(f, Rect::new(0, area_y, buf_w, area_h), &theme, &spans);
            }).expect("flame chart must not panic when area exceeds frame buffer");
        }
    }
}

#[test]
fn boxplot_chart_safely_handles_buffer_overflow_boundaries() {
    let metrics = workspace_canary::Metrics::new();
    let boxes = metrics.boxes();
    let theme = ResolvedTuiTheme::default();

    for (buf_w, buf_h) in [(95, 15), (40, 5), (80, 24)] {
        for (area_y, area_h) in [(0, 15), (2, 15), (10, 20)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                charts::boxplot(f, Rect::new(0, area_y, buf_w, area_h), &theme, &boxes);
            }).expect("boxplot chart must not panic when area exceeds frame buffer");
        }
    }
}

#[test]
fn scroll_lines_safely_handles_buffer_overflow_boundaries() {
    let theme = ResolvedTuiTheme::default();
    let lines_content: Vec<Line> = (0..50).map(|i| Line::from(format!("Line {i}"))).collect();

    // Reproduce the exact boundary from the panic: buffer is 95x15, area exceeds frame buffer (e.g. y=1, h=15 -> bottom=16)
    for (buf_w, buf_h) in [(95, 15), (40, 5), (80, 24)] {
        for (area_y, area_h) in [(0, 15), (1, 15), (2, 15), (5, 20)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                let rect = Rect::new(0, area_y, buf_w, area_h);
                let mut panels = test_registry();
                panel_kit_tui::scroll::lines(
                    f,
                    rect,
                    &theme,
                    &TestKey::One,
                    &mut panels,
                    lines_content.clone(),
                );
            }).expect("scroll::lines must never panic when area overflows frame buffer");
        }
    }
}

#[test]
fn gauges_safely_handles_buffer_overflow_boundaries() {
    let theme = ResolvedTuiTheme::default();
    let items = workspace_canary::capacity_items();

    for (buf_w, buf_h) in [(95, 15), (40, 5), (80, 24)] {
        for (area_y, area_h) in [(0, 15), (1, 15), (2, 15), (5, 20)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                let rect = Rect::new(0, area_y, buf_w, area_h);
                charts::gauges(f, rect, &theme, &items);
            }).expect("gauges must never panic when area overflows frame buffer");
        }
    }
}

#[test]
fn time_series_safely_handles_buffer_overflow_boundaries() {
    let metrics = workspace_canary::Metrics::new();
    let series = metrics.series();
    let theme = ResolvedTuiTheme::default();

    for (buf_w, buf_h) in [(95, 15), (40, 5), (80, 24)] {
        for (area_y, area_h) in [(0, 15), (1, 15), (2, 15), (5, 20)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                let rect = Rect::new(0, area_y, buf_w, area_h);
                charts::time_series(f, rect, &theme, "ms", &series);
            }).expect("time_series must never panic when area overflows frame buffer");
        }
    }
}

#[test]
fn histogram_safely_handles_buffer_overflow_boundaries() {
    let binned = workspace_canary::Metrics::new().frame_histogram().binned();
    let theme = ResolvedTuiTheme::default();

    for (buf_w, buf_h) in [(95, 15), (40, 5), (29, 17), (80, 24)] {
        for (area_y, area_h) in [(0, 15), (1, 15), (2, 15), (5, 20), (0, 1), (0, 2)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                let rect = Rect::new(0, area_y, buf_w, area_h);
                charts::histogram(f, rect, &theme, &binned, "ms");
            }).expect("histogram must never panic when area overflows frame buffer");
        }
    }
}

#[test]
fn histogram_paints_the_shared_caption_edges_and_note_in_cells() {
    use panel_kit_core::widgets::histogram::histogram as bin;
    let theme = ResolvedTuiTheme::default();
    // (case, samples, rows tall, text that must appear, text that must not)
    type Case = (&'static str, Vec<f64>, u16, Vec<String>, Vec<&'static str>);
    let cases: [Case; 3] = [
        (
            "caption, one row per bin, counts",
            vec![0.0, 0.0, 0.0, 2.0],
            6,
            vec!["Histogram (ms), n=4, bin 1.0".into(), "0.0-1.0 ms".into(), "1.0-2.0 ms".into()],
            vec!["left out"],
        ),
        ("empty chart says why", vec![], 4, vec!["no finite samples".into()], vec![]),
        (
            "dropped samples noted on the last row",
            vec![1.0, 2.0, f64::NAN],
            6,
            vec!["1 non-finite sample left out".into()],
            vec![],
        ),
    ];
    for (case, samples, rows, present, absent) in cases {
        let binned = bin(&samples, 2);
        let mut terminal = Terminal::new(TestBackend::new(40, rows)).unwrap();
        terminal
            .draw(|f| charts::histogram(f, Rect::new(0, 0, 40, rows), &theme, &binned, "ms"))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let text: String = (0..rows)
            .map(|y| (0..40).map(|x| buffer[(x, y)].symbol().to_owned()).collect::<String>() + "\n")
            .collect();
        for needle in &present {
            assert!(text.contains(needle.as_str()), "{case}: missing {needle:?} in\n{text}");
        }
        for needle in &absent {
            assert!(!text.contains(needle), "{case}: unexpected {needle:?} in\n{text}");
        }
    }
}

#[test]
fn funnel_safely_handles_buffer_overflow_boundaries() {
    let funnel = panel_kit_core::widgets::funnel::Funnel::new(&workspace_canary::dataset_funnel());
    let theme = ResolvedTuiTheme::default();

    for (buf_w, buf_h) in [(95, 15), (40, 5), (29, 12), (80, 24)] {
        for (area_y, area_h) in [(0, 15), (1, 15), (2, 15), (5, 20), (0, 1), (0, 2)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                let rect = Rect::new(0, area_y, buf_w, area_h);
                charts::funnel(f, rect, &theme, &funnel);
            }).expect("funnel must never panic when area overflows frame buffer");
        }
    }
}

#[test]
fn funnel_paints_the_shared_caption_counts_and_growth_note_in_cells() {
    use panel_kit_core::widgets::funnel::{Funnel, FunnelStage};
    let theme = ResolvedTuiTheme::default();
    // (case, counts, rows tall, text that must appear)
    type Case = (&'static str, Vec<u64>, u16, Vec<&'static str>);
    let cases: [Case; 3] = [
        ("caption and kept share", vec![1000, 800], 5, vec!["Funnel 1000 -> 800 (80.0% overall)", "800 (80.0% of prev)"]),
        ("empty funnel says why", vec![], 4, vec!["no stages"]),
        ("growth noted on the last row", vec![10, 15], 6, vec!["grew +5", "s1 has more items"]),
    ];
    for (case, counts, rows, present) in cases {
        let stages: Vec<FunnelStage> = counts
            .iter()
            .enumerate()
            .map(|(i, &c)| FunnelStage::new(format!("s{i}"), c))
            .collect();
        let mut terminal = Terminal::new(TestBackend::new(60, rows)).unwrap();
        terminal
            .draw(|f| charts::funnel(f, Rect::new(0, 0, 60, rows), &theme, &Funnel::new(&stages)))
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let text: String = (0..rows)
            .map(|y| (0..60).map(|x| buffer[(x, y)].symbol().to_owned()).collect::<String>() + "\n")
            .collect();
        for needle in &present {
            assert!(text.contains(needle), "{case}: missing {needle:?} in\n{text}");
        }
    }
}

#[test]
fn forest_safely_handles_buffer_overflow_boundaries() {
    let forest = workspace_canary::adapter_estimates().view();
    let theme = ResolvedTuiTheme::default();

    for (buf_w, buf_h) in [(95, 15), (40, 5), (29, 15), (80, 24), (3, 3)] {
        for (area_y, area_h) in [(0, 15), (1, 15), (2, 15), (5, 20), (0, 1), (0, 2)] {
            let mut terminal = Terminal::new(TestBackend::new(buf_w, buf_h)).unwrap();
            terminal.draw(|f| {
                let rect = Rect::new(0, area_y, buf_w, area_h);
                charts::forest(f, rect, &theme, &forest, "pass@1");
            }).expect("forest must never panic when area overflows frame buffer");
        }
    }
}

#[test]
fn forest_marks_land_in_the_cells_core_computes() {
    use panel_kit_core::widgets::forest::{cell_at, cell_span, Estimate, ForestModel};
    let theme = ResolvedTuiTheme::default();
    let model = ForestModel {
        estimates: vec![
            Estimate { label: "base".into(), mean: 1.0, lo: 0.0, hi: 2.0, n: 5 },
            Estimate { label: "lora".into(), mean: 3.0, lo: 2.5, hi: 4.0, n: 5 },
        ],
        reference: Some(1.0),
    };
    let forest = model.view();
    let (w, h) = (40u16, 9u16);
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| charts::forest(f, Rect::new(0, 0, w, h), &theme, &forest, "pass@1")).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let row_text = |y: u16| (0..w).map(|x| buffer[(x, y)].symbol().to_owned()).collect::<String>();

    // Label column is the longest label (4), then one gap cell.
    let track_x = 5u16;
    let track_w = w - track_x;
    // (case, track row, estimate index)
    for (case, index) in [("base row", 0usize), ("lora row", 1)] {
        let row = &forest.rows[index];
        let y = (0..h).find(|&y| row_text(y).starts_with(&row.estimate.label)).expect(case);
        let line = row_text(y);
        let glyph = |cell: u16| buffer[(track_x + cell, y)].symbol().to_owned();
        assert!(line.starts_with(&row.estimate.label), "{case}: {line}");
        assert_eq!(glyph(cell_at(row.mean_frac, track_w)), "o", "{case}: point in\n{line}");
        let (start, end) = cell_span(row.lo_frac, row.hi_frac, track_w);
        for cell in start..end {
            assert!(matches!(glyph(cell).as_str(), "-" | "o" | "|"), "{case}: interval gap at {cell} in\n{line}");
        }
        let below = format!("{}\n{}", row_text(y + 1), row_text(y + 2));
        assert!(below.contains(&row.value), "{case}: value missing in\n{below}");
        if let Some(verdict) = &row.verdict {
            assert!(below.contains(verdict.as_str()), "{case}: verdict missing in\n{below}");
        }
    }
    let reference_cell = cell_at(forest.reference_frac.unwrap(), track_w);
    let lora_y = (0..h).find(|&y| row_text(y).starts_with("lora")).unwrap();
    assert_eq!(buffer[(track_x + reference_cell, lora_y)].symbol(), "|", "reference line on the lora row");
}
