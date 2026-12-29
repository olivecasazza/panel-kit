//! `StatechartView`: paints a core [`Layout`] (Linear Statechart Notation) as
//! one SVG: state rails, nesting guides, choice spines, transition lanes with
//! arrowheads, and the labels. Cells scale to pixels by [`CELL_PX`] x
//! [`ROW_PX`]; every label is stretched to its cell width (`textLength`), so
//! rails and lanes line up whatever monospace font the theme resolves.
//!
//! The host owns folds, hover, selection and the run; [`Marks`] carries their
//! highlights. Rows are keyboard buttons: Enter selects, ArrowLeft folds,
//! ArrowRight unfolds. Styled by the `pk-sc-*` rules in `assets/panel-kit.css`.

use dioxus::prelude::*;
use panel_kit_core::widgets::statechart::layout::{
    cells, Arrow, End, Layout, Link, Mark, Marks, Row, RowKind, CELL_PX, GAP_PX, INDENT, PAD_PX,
    ROW_PX, STUB,
};

use crate::widgets::trace::rails::svg_tip;

fn px(cells: u32) -> f32 {
    cells as f32 * CELL_PX
}

fn row_y(index: usize) -> f32 {
    PAD_PX + index as f32 * ROW_PX + ROW_PX / 2.0
}

/// Base class of a row's parts plus its highlight classes.
fn part(kind: RowKind, mark: Mark) -> String {
    let mut class = String::from(match kind {
        RowKind::State => "pk-sc-s",
        RowKind::Entry | RowKind::Exit => "pk-sc-ee",
        _ => "pk-sc-t",
    });
    for (on, name) in [
        (mark.hot, " hot"),
        (mark.lit, " lit"),
        (mark.active, " active"),
        (mark.fired, " fired"),
    ] {
        if on {
            class.push_str(name);
        }
    }
    class
}

fn fold_path(x: f32, y: f32, folded: bool) -> String {
    if folded {
        format!("M{x},{} L{},{y} L{x},{} z", y - 5.0, x + 8.0, y + 5.0)
    } else {
        format!(
            "M{},{} L{},{} L{},{} z",
            x - 1.0,
            y - 3.0,
            x + 9.0,
            y - 3.0,
            x + 4.0,
            y + 3.0
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Handlers {
    toggle: Option<EventHandler<String>>,
    hover: Option<EventHandler<Option<String>>>,
    select: Option<EventHandler<String>>,
}

impl Handlers {
    fn toggle(self, key: String) {
        if let Some(h) = self.toggle {
            h.call(key);
        }
    }
    fn hover(self, key: Option<String>) {
        if let Some(h) = self.hover {
            h.call(key);
        }
    }
    fn select(self, key: String) {
        if let Some(h) = self.select {
            h.call(key);
        }
    }
}

/// The SVG statechart.
#[component]
pub fn StatechartView(
    /// Laid-out chart from `statechart::layout::layout`.
    layout: Layout,
    /// Highlights from `Layout::marks`.
    marks: Marks,
    /// Accessible name.
    #[props(default = "statechart".to_owned())]
    label: String,
    /// Key of the selected row.
    #[props(default)]
    selected: Option<String>,
    /// Called with the key of a state or choice to fold or unfold.
    #[props(default)]
    on_toggle: Option<EventHandler<String>>,
    /// Called with the hovered or focused row's key, `None` on leave.
    #[props(default)]
    on_hover: Option<EventHandler<Option<String>>>,
    /// Called with the key of a clicked row.
    #[props(default)]
    on_select: Option<EventHandler<String>>,
) -> Element {
    let h = Handlers {
        toggle: on_toggle,
        hover: on_hover,
        select: on_select,
    };
    let (width, height) = layout.size_px();
    let rail_end = px(layout.width) - CELL_PX;
    let mark = |i: usize| marks.rows.get(i).copied().unwrap_or_default();
    let root_class = if marks.focused {
        "pk-sc-svg focus"
    } else {
        "pk-sc-svg"
    };
    let rows = &layout.rows;
    let is_selected = |row: &Row| selected.as_deref() == Some(row.key.as_str());
    // Hot lanes paint last so a shared lane's hot part stays on top.
    let mut order: Vec<&Link> = layout.links.iter().collect();
    order.sort_by_key(|link| mark(link.row).hot || mark(link.row).fired);

    rsx! {
        // No fixed width/height attrs: the `.pk-sc-svg` rule scales the
        // chart to the body's width and keeps the viewBox aspect, so the
        // panel's own overflow scrolls the rows.
        svg {
            class: "{root_class}",
            view_box: "0 0 {width} {height}",
            role: "group",
            "aria-label": "{label}",
            onmouseleave: move |_| h.hover(None),
            g {
                for (i, row) in rows.iter().enumerate() {
                    {hit(i, row, width, is_selected(row), h)}
                }
            }
            g {
                for (i, row) in rows.iter().enumerate() {
                    {lines(i, row, rows, mark(i), rail_end)}
                }
            }
            g {
                for link in order {
                    {lane(link, rows, mark(link.row), h)}
                }
            }
            g {
                for (i, row) in rows.iter().enumerate() {
                    {labels(i, row, mark(i), is_selected(row), h)}
                }
            }
        }
    }
}

fn hit(i: usize, row: &Row, width: f32, selected: bool, h: Handlers) -> Element {
    let y = row_y(i) - ROW_PX / 2.0;
    let class = if selected {
        "pk-sc-hit sel"
    } else {
        "pk-sc-hit"
    };
    let name = format!("{} {}{}", row.kind.as_str(), row.label, row.action);
    let tip = row.tip.as_deref().map(svg_tip).unwrap_or_default();
    let expanded = row.foldable.then(|| (!row.folded).to_string());
    let (enter, click, keys) = (row.key.clone(), row.key.clone(), row.key.clone());
    let (foldable, folded) = (row.foldable, row.folded);
    rsx! {
        rect {
            key: "{row.key}",
            class: "{class}",
            x: "0",
            y: "{y}",
            width: "{width}",
            height: "{ROW_PX}",
            tabindex: "0",
            role: "button",
            "aria-label": "{name}",
            "aria-expanded": expanded,
            "data-kind": "{row.kind.as_str()}",
            "data-key": "{row.key}",
            dangerous_inner_html: "{tip}",
            onmouseenter: move |_| h.hover(Some(enter.clone())),
            onfocus: move |_| h.hover(Some(keys.clone())),
            onclick: move |_| h.select(click.clone()),
            onkeydown: {
                let key = row.key.clone();
                move |e: KeyboardEvent| match e.key() {
                    Key::Enter => h.select(key.clone()),
                    Key::ArrowLeft if foldable && !folded => h.toggle(key.clone()),
                    Key::ArrowRight if foldable && folded => h.toggle(key.clone()),
                    _ => {}
                }
            },
        }
    }
}

fn lines(i: usize, row: &Row, rows: &[Row], mark: Mark, rail_end: f32) -> Element {
    let y = row_y(i);
    let class = part(row.kind, mark);
    let start = px(row.label_end) + GAP_PX;
    let guide = (row.kind == RowKind::State).then(|| {
        let x = px(row.x - INDENT) + 4.0;
        let y0 = row.super_row.map_or(2.0, |p| row_y(p) + 7.0);
        format!("{x},{y0} {x},{y} {},{y}", px(row.x) - 3.0)
    });
    let spine = row
        .parent_row
        .filter(|_| row.kind == RowKind::Branch)
        .map(|p| {
            let sx = px(rows[p].x) + 4.0;
            format!("{sx},{} {sx},{y} {},{y}", row_y(p) + 7.0, px(row.x) - 1.0)
        });
    let stub = match &row.end {
        End::Internal | End::Unresolved { .. } => Some(start + px(STUB)),
        _ => None,
    };
    let region = if row.region { " region" } else { "" };
    rsx! {
        g { key: "{row.key}",
            if row.kind == RowKind::State {
                line {
                    class: "pk-sc-rail {class}",
                    x1: "{start + 2.0}",
                    x2: "{rail_end}",
                    y1: "{y}",
                    y2: "{y}",
                }
            }
            // A parallel state's rail is doubled: its regions run together.
            if row.parallel {
                line {
                    class: "pk-sc-rail {class}",
                    x1: "{start + 2.0}",
                    x2: "{rail_end}",
                    y1: "{y + 3.0}",
                    y2: "{y + 3.0}",
                }
            }
            if let Some(points) = guide {
                polyline { class: "pk-sc-guide {class}{region}", points: "{points}" }
            }
            if let Some(points) = spine {
                polyline { class: "pk-sc-line {class}", points: "{points}" }
            }
            if let Some(x2) = stub {
                line { class: "pk-sc-line {class}", x1: "{start}", x2: "{x2}", y1: "{y}", y2: "{y}" }
            }
        }
    }
}

fn lane(link: &Link, rows: &[Row], mark: Mark, h: Handlers) -> Element {
    let row = &rows[link.row];
    let class = part(row.kind, mark);
    let (y, ty) = (row_y(link.row), row_y(link.target));
    let dir = if ty > y { 1.0 } else { -1.0 };
    let x = px(link.x);
    let start = px(row.label_end) + GAP_PX;
    let (end_y, head, marker) = match link.arrow {
        Arrow::Rail => (
            ty - dir * 7.0,
            format!(
                "M{},{} L{},{} L{x},{} z",
                x - 4.0,
                ty - dir * 8.0,
                x + 4.0,
                ty - dir * 8.0,
                ty - dir
            ),
            None,
        ),
        Arrow::History(kind) => {
            let tip = ty - dir * 6.5;
            let base = tip - dir * 7.0;
            (
                base,
                format!("M{},{base} L{},{base} L{x},{tip} z", x - 4.0, x + 4.0),
                Some(kind.map_or("?", |k| k.mark())),
            )
        }
    };
    let junction = link.junction;
    let (enter, click) = (row.key.clone(), row.key.clone());
    rsx! {
        g { key: "lane-{row.key}",
            line { class: "pk-sc-line {class}", x1: "{start}", x2: "{x}", y1: "{y}", y2: "{y}" }
            line { class: "pk-sc-halo", x1: "{x}", x2: "{x}", y1: "{y + dir * 6.0}", y2: "{end_y - dir * 2.0}" }
            line { class: "pk-sc-line {class}", x1: "{x}", x2: "{x}", y1: "{y}", y2: "{end_y}" }
            path { class: "pk-sc-head {class}", d: "{head}" }
            if let Some(text) = marker {
                circle { class: "pk-sc-hmark {class}", cx: "{x}", cy: "{ty}", r: "6.5" }
                text { class: "pk-sc-htext {class}", x: "{x}", y: "{ty + 3.0}", "{text}" }
            }
            if junction {
                circle { class: "pk-sc-head {class}", cx: "{x}", cy: "{y}", r: "3" }
            }
            line {
                class: "pk-sc-lanehit",
                x1: "{x}",
                x2: "{x}",
                y1: "{y}",
                y2: "{ty}",
                onmouseenter: move |_| h.hover(Some(enter.clone())),
                onclick: move |_| h.select(click.clone()),
            }
        }
    }
}

fn labels(i: usize, row: &Row, mark: Mark, selected: bool, h: Handlers) -> Element {
    let y = row_y(i);
    let x = px(row.x);
    let class = part(row.kind, mark);
    let sel = if selected { " sel" } else { "" };
    let region = if row.region { " region" } else { "" };
    let text_x = px(row.text_x);
    let label_px = px(cells(&row.label));
    let action_px = px(cells(&row.action));
    let toggle_key = row.key.clone();
    let fold = row.foldable.then(|| fold_path(x, y, row.folded));
    let name_class = match row.kind {
        RowKind::State => "pk-sc-name",
        RowKind::Entry | RowKind::Exit => "pk-sc-kw",
        _ => "pk-sc-trig",
    };
    let action_class = if row.brief {
        "pk-sc-action brief"
    } else {
        "pk-sc-action"
    };
    let ellipsis = matches!(row.end, End::Choice { hidden: true });
    let after = px(row.label_end) + GAP_PX;
    rsx! {
        g { key: "{row.key}",
            if let Some(d) = fold {
                path {
                    class: "pk-sc-fold",
                    d: "{d}",
                    onclick: move |e| {
                        e.stop_propagation();
                        h.toggle(toggle_key.clone());
                    },
                }
            }
            match row.kind {
                RowKind::Initial => rsx! {
                    circle { class: "pk-sc-dot {class}", cx: "{x + 4.0}", cy: "{y}", r: "4" }
                },
                RowKind::History => rsx! {
                    circle { class: "pk-sc-hmark {class}", cx: "{x + 6.0}", cy: "{y}", r: "6.5" }
                    text {
                        class: "pk-sc-htext {class}",
                        x: "{x + 6.0}",
                        y: "{y + 3.0}",
                        {row.history.map_or("H", |k| k.mark())}
                    }
                },
                RowKind::Branch => rsx! {
                    path {
                        class: "pk-sc-diamond {class}",
                        d: "M{x - 1.0},{y} L{x + 4.0},{y - 5.0} L{x + 9.0},{y} L{x + 4.0},{y + 5.0} z",
                    }
                },
                _ => rsx! {},
            }
            text { class: "pk-sc-label {class}{sel}{region}", x: "{text_x}", y: "{y + 4.5}",
                if !row.label.is_empty() {
                    tspan {
                        class: "{name_class}",
                        "textLength": "{label_px}",
                        "lengthAdjust": "spacing",
                        "{row.label}"
                    }
                }
                if !row.action.is_empty() {
                    tspan {
                        class: "{action_class}",
                        x: "{text_x + label_px}",
                        "textLength": "{action_px}",
                        "lengthAdjust": "spacing",
                        "{row.action}"
                    }
                }
            }
            if ellipsis {
                text { class: "pk-sc-action", x: "{after}", y: "{y + 4.5}", "…" }
            }
            if let End::Internal = row.end {
                rect {
                    class: "pk-sc-head {class}",
                    x: "{after + px(STUB)}",
                    y: "{y - 4.0}",
                    width: "8",
                    height: "8",
                }
            }
            if let End::Unresolved { target } = &row.end {
                text {
                    class: "pk-sc-bad",
                    x: "{after + px(STUB) + 3.0}",
                    y: "{y + 4.5}",
                    "? {target}"
                }
            }
        }
    }
}
