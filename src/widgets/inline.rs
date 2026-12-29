//! Paint spec-authored panel content: every `ContentSpec` whose values are
//! inline, through [`content_view`]. Host-bound content
//! (`DataSource::Binding`, custom and editor bodies) is the host's to paint.

use dioxus::prelude::*;
use panel_kit_core::badge::{BadgeAction, BadgeSpec};
use panel_kit_core::widgets::charts::{
    five_num, BoxItemModel, BoxItemView, FlameSpanModel, GaugeModel, SeriesModel, SeriesView,
};
use panel_kit_core::widgets::forms::{FormModel, FormState};
use panel_kit_core::widgets::graph::{GraphLayout, GraphModel, GraphView};
use panel_kit_core::widgets::meter::MeterModel;
use panel_kit_core::widgets::status::StatusModel;
use panel_kit_core::widgets::table::{TableModel, TableView};
use panel_kit_core::widgets::{ContentSpec, ContentView, DataSource, ScrollPolicy};

use super::content_view;

/// Paint `content` authored for panel `id`; `None` when it waits on a host
/// binding ([`ContentSpec::binding`]).
pub fn inline_content(id: &str, content: &ContentSpec) -> Option<Element> {
    Some(match content {
        ContentSpec::Custom { .. } | ContentSpec::Editor { .. } => return None,
        ContentSpec::Text {
            source: DataSource::Inline { value },
            scroll,
        } => paint_text(&value.text, *scroll),
        ContentSpec::Badges {
            source: DataSource::Inline { value },
        } => paint_badges(value),
        ContentSpec::Table {
            source: DataSource::Inline { value },
        } => paint_table(id, value),
        ContentSpec::TimeSeries {
            source: DataSource::Inline { value },
            unit,
        } => paint_series(value, unit),
        ContentSpec::Gauges {
            source: DataSource::Inline { value },
        } => paint_gauges(value),
        ContentSpec::Flamegraph {
            source: DataSource::Inline { value },
        } => paint_flamegraph(value),
        ContentSpec::Boxplot {
            source: DataSource::Inline { value },
        } => paint_boxplot(value),
        ContentSpec::Meter {
            source: DataSource::Inline { value },
        } => paint_meter(value),
        ContentSpec::Status {
            source: DataSource::Inline { value },
        } => paint_status(value),
        ContentSpec::Spinner {
            label: DataSource::Inline { value },
        } => paint_spinner(value),
        ContentSpec::External {
            component,
            source: DataSource::Inline { value },
            layout,
        } => paint_external(component, "", layout, value),
        ContentSpec::Form {
            source: DataSource::Inline { value },
        } => rsx! {
            InlineForm { id: format!("pk-form-{id}"), seed: value.clone() }
        },
        _ => return None,
    })
}

/// A spec-authored inline form. The panel owns the values from mount on;
/// `seed` is only their starting point.
#[component]
fn InlineForm(id: String, seed: FormModel) -> Element {
    let model = use_signal(|| seed);
    let state = use_signal(FormState::default);
    rsx! { super::Form { model, state, id } }
}

pub(crate) fn paint_text(text: &str, scroll: ScrollPolicy) -> Element {
    content_view(ContentView::Text { text, scroll }, 0, noop_badge_action())
}

pub(crate) fn paint_custom(binding: &str) -> Element {
    content_view(ContentView::Custom { binding }, 0, noop_badge_action())
}

/// Paint the seam a host overlays for an external body: the same
/// `data-binding` hook `Custom` uses, named by its declared component.
pub(crate) fn paint_external(
    component: &str,
    binding: &str,
    layout: &GraphLayout,
    graph: &GraphModel,
) -> Element {
    content_view(
        ContentView::External {
            component,
            binding,
            layout,
            graph: GraphView {
                nodes: &graph.nodes,
                edges: &graph.edges,
            },
        },
        0,
        noop_badge_action(),
    )
}

pub(crate) fn paint_badges(specs: &[BadgeSpec]) -> Element {
    content_view(ContentView::Badges(specs), 0, noop_badge_action())
}

/// Every row of `table`, painted under `owner`.
fn paint_table(owner: &str, table: &TableModel) -> Element {
    super::table::table(
        owner,
        TableView {
            columns: &table.columns,
            rows: &table.rows.iter().collect::<Vec<_>>(),
        },
        None,
    )
}

pub(crate) fn paint_series(series: &[SeriesModel], unit: &str) -> Element {
    let views: Vec<SeriesView<'_>> = series
        .iter()
        .map(|model| SeriesView {
            name: &model.name,
            points: &model.points,
        })
        .collect();
    content_view(
        ContentView::TimeSeries {
            series: &views,
            unit,
        },
        0,
        noop_badge_action(),
    )
}

pub(crate) fn paint_gauges(gauges: &[GaugeModel]) -> Element {
    content_view(ContentView::Gauges(gauges), 0, noop_badge_action())
}

pub(crate) fn paint_flamegraph(spans: &[FlameSpanModel]) -> Element {
    content_view(ContentView::Flamegraph(spans), 0, noop_badge_action())
}

pub(crate) fn paint_boxplot(items: &[BoxItemModel]) -> Element {
    let views: Vec<BoxItemView<'_>> = items
        .iter()
        .filter_map(|item| {
            five_num(&item.samples).map(|summary| BoxItemView {
                label: &item.label,
                summary,
                color: item.color,
            })
        })
        .collect();
    content_view(ContentView::Boxplot(&views), 0, noop_badge_action())
}

pub(crate) fn paint_meter(meter: &MeterModel) -> Element {
    content_view(ContentView::Meter(meter), 0, noop_badge_action())
}

pub(crate) fn paint_status(status: &StatusModel) -> Element {
    content_view(ContentView::Status(status), 0, noop_badge_action())
}

pub(crate) fn paint_spinner(label: &str) -> Element {
    content_view(ContentView::Spinner { label }, 0, noop_badge_action())
}

fn noop_badge_action() -> EventHandler<BadgeAction> {
    EventHandler::new(|_: BadgeAction| {})
}
