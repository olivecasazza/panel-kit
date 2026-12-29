//! Bevy UI port of panel-kit core's statechart (Linear Statechart Notation).
//!
//! Core lays the chart out in cells; [`CELL_PX`] x [`ROW_PX`] scales them to
//! the pixels the web painter uses, so every rail, guide and lane lands where
//! the SVG draws it. Bevy UI has rectangles and rounded boxes only, so lines
//! are 1px rectangles, arrowheads small squares on the target rail, region
//! guides a fainter tint (the web dashes them) and the choice diamond a
//! bordered square. Highlights come from core's [`Marks`], never computed here.

use bevy::prelude::*;

use panel_kit_core::widgets::statechart::layout::{
    Arrow, End, Layout, Mark, Marks, Row, RowKind, CELL_PX, GAP_PX, INDENT, PAD_PX, ROW_PX, STUB,
};

use crate::theme::BevyTheme;

/// Opacity of unmarked rows while something is focused.
const DIM_ALPHA: f32 = 0.3;
/// Opacity of a region's nesting guide.
const REGION_ALPHA: f32 = 0.5;
/// Side of an arrowhead.
const HEAD_PX: f32 = 7.0;
/// Label size, the web painter's 13px.
const FONT_PX: f32 = 13.0;

/// Root entity of a statechart canvas.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatechartCanvas;

/// One row's label.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct StatechartRow {
    /// Element key (core `statechart::key`).
    pub key: String,
    /// Core row kind, snake case.
    pub kind: &'static str,
    /// Part of the run's active configuration.
    pub active: bool,
}

/// One rail line of a state row; a parallel state has two.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct StatechartRail {
    /// The state's key.
    pub key: String,
}

/// One transition lane's vertical run.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct StatechartLane {
    /// Source row.
    pub row: usize,
    /// Target row.
    pub target: usize,
    /// Left edge in canvas px.
    pub x: f32,
}

/// The arrowhead of a lane on its target's rail.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatechartArrow {
    /// Target row.
    pub target: usize,
}

fn x_px(cells: u32) -> f32 {
    cells as f32 * CELL_PX
}

fn row_y(index: usize) -> f32 {
    PAD_PX + index as f32 * ROW_PX + ROW_PX / 2.0
}

fn boxed(left: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        top: Val::Px(top),
        width: Val::Px(width.max(0.0)),
        height: Val::Px(height.max(0.0)),
        ..default()
    }
}

/// A horizontal line from `x0` to `x1` at centre `y`.
fn hline(
    parent: &mut ChildSpawnerCommands,
    x0: f32,
    x1: f32,
    y: f32,
    thick: f32,
    tint: Color,
    tag: impl Bundle,
) {
    parent.spawn((
        boxed(x0, y - thick / 2.0, x1 - x0, thick),
        BackgroundColor(tint),
        tag,
    ));
}

/// A vertical line from `y0` to `y1` at centre `x`.
fn vline(
    parent: &mut ChildSpawnerCommands,
    x: f32,
    y0: f32,
    y1: f32,
    tint: Color,
    tag: impl Bundle,
) {
    let (top, bottom) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    parent.spawn((
        boxed(x - 0.5, top, 1.0, bottom - top),
        BackgroundColor(tint),
        tag,
    ));
}

fn tint(theme: &BevyTheme, mark: Mark, idle: Color) -> Color {
    if mark.hot {
        theme.primary
    } else if mark.fired {
        theme.tertiary
    } else if mark.active {
        theme.success
    } else if mark.lit {
        theme.primary
    } else {
        idle
    }
}

/// Spawn the chart under `parent`: `layout.width` cells by `rows` rows.
pub fn statechart(
    parent: &mut ChildSpawnerCommands,
    theme: &BevyTheme,
    layout: &Layout,
    marks: &Marks,
) {
    let (width, height) = layout.size_px();
    let rail_end = x_px(layout.width) - CELL_PX;
    let mark = |i: usize| marks.rows.get(i).copied().unwrap_or_default();
    let shade = |i: usize, color: Color| {
        let m = mark(i);
        if marks.focused && !(m.hot || m.lit || m.active || m.fired) {
            color.with_alpha(DIM_ALPHA)
        } else {
            color
        }
    };
    parent
        .spawn((
            StatechartCanvas,
            Node {
                width: Val::Px(width),
                height: Val::Px(height),
                ..default()
            },
        ))
        .with_children(|canvas| {
            for (i, row) in layout.rows.iter().enumerate() {
                guides(canvas, theme, layout, i, row, &shade);
                if row.kind == RowKind::State {
                    let start = x_px(row.label_end) + GAP_PX + 2.0;
                    let color = shade(i, tint(theme, mark(i), theme.border));
                    let thick = if mark(i).active { 2.5 } else { 1.5 };
                    let offsets: &[f32] = if row.parallel { &[0.0, 3.0] } else { &[0.0] };
                    for dy in offsets {
                        let tag = StatechartRail {
                            key: row.key.clone(),
                        };
                        hline(canvas, start, rail_end, row_y(i) + dy, thick, color, tag);
                    }
                }
            }
            for link in &layout.links {
                let row = &layout.rows[link.row];
                let color = shade(link.row, tint(theme, mark(link.row), theme.text_muted));
                let (y, ty) = (row_y(link.row), row_y(link.target));
                let dir = if ty > y { 1.0 } else { -1.0 };
                let x = x_px(link.x);
                hline(canvas, x_px(row.label_end) + GAP_PX, x, y, 1.25, color, ());
                let stop = match link.arrow {
                    Arrow::Rail => ty - dir * HEAD_PX,
                    Arrow::History(_) => ty - dir * (6.5 + HEAD_PX),
                };
                let tag = StatechartLane {
                    row: link.row,
                    target: link.target,
                    x,
                };
                vline(canvas, x, y, stop, color, tag);
                let head_y = match link.arrow {
                    Arrow::Rail => ty - dir * HEAD_PX / 2.0 - HEAD_PX / 2.0,
                    Arrow::History(_) => ty - dir * (6.5 + HEAD_PX / 2.0) - HEAD_PX / 2.0,
                };
                canvas.spawn((
                    StatechartArrow {
                        target: link.target,
                    },
                    boxed(x - HEAD_PX / 2.0, head_y, HEAD_PX, HEAD_PX),
                    BackgroundColor(color),
                ));
                if let Arrow::History(kind) = link.arrow {
                    marker_text(
                        canvas,
                        theme,
                        x - 6.5,
                        ty,
                        kind.map_or("?", |k| k.mark()),
                        color,
                    );
                }
                if link.junction {
                    canvas.spawn((
                        boxed(x - 3.0, y - 3.0, 6.0, 6.0),
                        BorderRadius::MAX,
                        BackgroundColor(color),
                    ));
                }
            }
            for (i, row) in layout.rows.iter().enumerate() {
                label(canvas, theme, i, row, mark(i), &shade);
            }
        });
}

/// The nesting guide of a state row, or the spine of a choice segment.
fn guides(
    canvas: &mut ChildSpawnerCommands,
    theme: &BevyTheme,
    layout: &Layout,
    i: usize,
    row: &Row,
    shade: &dyn Fn(usize, Color) -> Color,
) {
    let y = row_y(i);
    if row.kind == RowKind::State && row.x >= INDENT {
        let x = x_px(row.x - INDENT) + 4.0;
        let y0 = row.super_row.map_or(2.0, |p| row_y(p) + 7.0);
        let base = if row.region {
            theme.divider.with_alpha(REGION_ALPHA)
        } else {
            theme.divider
        };
        let color = shade(i, base);
        vline(canvas, x, y0, y, color, ());
        hline(canvas, x, x_px(row.x) - 3.0, y, 1.0, color, ());
    }
    if let (RowKind::Branch, Some(p)) = (row.kind, row.parent_row) {
        let x = x_px(layout.rows[p].x) + 4.0;
        let color = shade(i, theme.text_muted);
        vline(canvas, x, row_y(p) + 7.0, y, color, ());
        hline(canvas, x, x_px(row.x) - 1.0, y, 1.0, color, ());
    }
}

fn marker_text(
    canvas: &mut ChildSpawnerCommands,
    theme: &BevyTheme,
    left: f32,
    y: f32,
    text: &str,
    color: Color,
) {
    canvas
        .spawn((
            BorderRadius::MAX,
            BorderColor(color),
            BackgroundColor(theme.background),
            Node {
                border: UiRect::all(Val::Px(1.25)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..boxed(left, y - 6.5, 13.0, 13.0)
            },
        ))
        .with_children(|m| {
            m.spawn((
                Text::new(text),
                TextFont {
                    font_size: 9.0,
                    ..default()
                },
                TextColor(color),
            ));
        });
}

/// A row's marker, label, action and stub.
fn label(
    canvas: &mut ChildSpawnerCommands,
    theme: &BevyTheme,
    i: usize,
    row: &Row,
    m: Mark,
    shade: &dyn Fn(usize, Color) -> Color,
) {
    let y = row_y(i);
    let x = x_px(row.x);
    let line = shade(i, tint(theme, m, theme.text_muted));
    if row.foldable {
        let glyph = if row.folded { "▸" } else { "▾" };
        text_at(canvas, x, y, glyph, shade(i, theme.text_muted));
    }
    match row.kind {
        RowKind::Initial => {
            canvas.spawn((
                boxed(x, y - 4.0, 8.0, 8.0),
                BorderRadius::MAX,
                BackgroundColor(line),
            ));
        }
        RowKind::History => marker_text(
            canvas,
            theme,
            x,
            y,
            row.history.map_or("H", |k| k.mark()),
            line,
        ),
        RowKind::Branch => {
            canvas.spawn((
                Node {
                    border: UiRect::all(Val::Px(1.25)),
                    ..boxed(x, y - 4.0, 8.0, 8.0)
                },
                BorderColor(line),
                BackgroundColor(theme.background),
            ));
        }
        _ => {}
    }
    let color = match row.kind {
        RowKind::State => tint(theme, m, theme.text),
        RowKind::Entry | RowKind::Exit => theme.text_muted,
        _ => tint(theme, m, theme.info),
    };
    canvas.spawn((
        StatechartRow {
            key: row.key.clone(),
            kind: row.kind.as_str(),
            active: m.active,
        },
        Text::new(row.label.clone()),
        TextFont {
            font_size: FONT_PX,
            ..default()
        },
        TextColor(shade(i, color)),
        boxed_text(x_px(row.text_x), y),
    ));
    if !row.action.is_empty() {
        let after = x_px(row.text_x) + row.label.chars().count() as f32 * CELL_PX;
        text_at(canvas, after, y, &row.action, shade(i, theme.text_muted));
    }
    let start = x_px(row.label_end) + GAP_PX;
    match &row.end {
        End::Internal => {
            hline(canvas, start, start + x_px(STUB), y, 1.25, line, ());
            canvas.spawn((
                boxed(start + x_px(STUB), y - 4.0, 8.0, 8.0),
                BackgroundColor(line),
            ));
        }
        End::Unresolved { target } => {
            hline(canvas, start, start + x_px(STUB), y, 1.25, line, ());
            text_at(
                canvas,
                start + x_px(STUB) + 3.0,
                y,
                &format!("? {target}"),
                theme.error,
            );
        }
        End::Choice { hidden: true } => text_at(canvas, start, y, "…", line),
        _ => {}
    }
}

fn boxed_text(left: f32, y: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        top: Val::Px(y - FONT_PX * 0.65),
        ..default()
    }
}

fn text_at(canvas: &mut ChildSpawnerCommands, left: f32, y: f32, text: &str, color: Color) {
    canvas.spawn((
        Text::new(text.to_owned()),
        TextFont {
            font_size: FONT_PX,
            ..default()
        },
        TextColor(color),
        boxed_text(left, y),
    ));
}

#[cfg(test)]
mod tests {
    use panel_kit_core::widgets::statechart::layout::{layout, Folds, Options};
    use panel_kit_core::widgets::statechart::{key, sample, Statechart};

    use super::*;

    #[derive(Resource)]
    struct Fixture {
        layout: Layout,
        marks: Marks,
    }

    fn draw(mut commands: Commands, fixture: Res<Fixture>) {
        let theme = BevyTheme::default();
        commands
            .spawn(Node::default())
            .with_children(move |parent| {
                statechart(parent, &theme, &fixture.layout, &fixture.marks)
            });
    }

    fn app(chart: &Statechart, active: &[String]) -> (App, Layout) {
        let lay = layout(chart, &Folds::new(), Options::default());
        let marks = lay.marks(chart, None, active, &[]);
        let mut app = App::new();
        app.insert_resource(Fixture {
            layout: lay.clone(),
            marks,
        });
        app.add_systems(Startup, draw);
        app.update();
        (app, lay)
    }

    #[test]
    fn every_state_has_a_rail_and_a_parallel_state_two() {
        let chart = sample::ticket();
        let (mut app, lay) = app(&chart, &[]);
        let mut rails: Vec<String> = app
            .world_mut()
            .query::<&StatechartRail>()
            .iter(app.world())
            .map(|r| r.key.clone())
            .collect();
        rails.sort();
        let states = lay.rows.iter().filter(|r| r.kind == RowKind::State).count();
        assert_eq!(rails.len(), states + 1);
        let ticket = key::state("Ticket");
        assert_eq!(rails.iter().filter(|k| **k == ticket).count(), 2);
    }

    #[test]
    fn lanes_sit_on_their_layout_column_and_end_in_an_arrow() {
        let chart = (sample::ALL[0].chart)();
        let (mut app, lay) = app(&chart, &[]);
        let lanes: Vec<StatechartLane> = app
            .world_mut()
            .query::<&StatechartLane>()
            .iter(app.world())
            .copied()
            .collect();
        assert_eq!(lanes.len(), lay.links.len());
        for link in &lay.links {
            let lane = lanes.iter().find(|l| l.row == link.row).unwrap();
            assert_eq!(lane.x, link.x as f32 * CELL_PX);
            assert_eq!(lane.target, link.target);
        }
        let arrows = app
            .world_mut()
            .query::<&StatechartArrow>()
            .iter(app.world())
            .count();
        assert_eq!(arrows, lay.links.len());
    }

    #[test]
    fn one_label_per_row_and_active_rows_flagged() {
        let chart = (sample::ALL[0].chart)();
        let active = vec!["doorClosed".to_owned(), "off".to_owned()];
        let (mut app, lay) = app(&chart, &active);
        let rows: Vec<StatechartRow> = app
            .world_mut()
            .query::<&StatechartRow>()
            .iter(app.world())
            .cloned()
            .collect();
        assert_eq!(rows.len(), lay.rows.len());
        let mut lit: Vec<&str> = rows
            .iter()
            .filter(|r| r.active)
            .map(|r| r.key.as_str())
            .collect();
        lit.sort();
        assert_eq!(lit, ["s/doorClosed", "s/off"]);
    }
}
