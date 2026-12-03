//! Dioxus painters for renderer-neutral widget content views.
//!
//! These modules are web adapters only: semantic widget data stays in
//! `panel-kit-core`, while this crate maps borrowed runtime views to DOM.

pub mod badge;
pub mod build_progress;
pub mod button;
pub mod cascade;
pub mod charts;
pub mod data_table;
pub mod detect;
pub mod dock;
pub mod dropdown;
pub mod forms;
pub mod frontmatter;
pub mod graph;
pub mod hints;
pub mod meter;
pub mod pills;
pub mod panel;
pub mod panel_layout;
pub mod root;
pub mod scroll;
pub mod selection;
pub mod spinner;
pub mod status;
pub mod table;
pub mod trace;

pub use button::Button;
pub use build_progress::PanelHydrating;
pub use forms::{
    CheckRow, ChoiceModel, ControlModel, FieldModel, FieldValue, Form, FormAction, FormInput,
    FormModel, FormState, IntRow, Slider, TextEntry, TextRow,
};
pub use selection::SelectableCard;
pub use cascade::{CascadeAction, CascadeItem, CascadeState, CascadingDropdown};
pub use data_table::{
    csv, tsv, write_csv, write_tsv, Control, DataColumnSpec, DataTable, TableData,
    TableDataBuilder, Value,
};
pub use dropdown::{Dropdown, DropdownAction, DropdownItem, DropdownState};

use dioxus::prelude::*;
use panel_kit_core::badge::BadgeAction;
use panel_kit_core::widgets::ContentView;

/// Paint one borrowed core content view as semantic Dioxus DOM.
pub fn content_view(
    view: ContentView<'_>,
    spinner_tick: u64,
    on_badge_action: EventHandler<BadgeAction>,
) -> Element {
    match view {
        ContentView::Custom { binding } => rsx! {
            div { class: "pk-content pk-content-custom", role: "group", aria_label: "custom content {binding}", "data-binding": "{binding}" }
        },
        ContentView::Text { text, scroll } => scroll::text(text, scroll),
        ContentView::Editor { binding } => rsx! {
            div { class: "pk-content pk-content-editor", role: "group", aria_label: "editor content {binding}", "data-binding": "{binding}" }
        },
        ContentView::External { component, binding, .. } => rsx! {
            div {
                class: "pk-content pk-content-external",
                role: "group",
                aria_label: "external component {component}",
                "data-component": "{component}",
                "data-binding": "{binding}"
            }
        },
        ContentView::Badges(specs) => badge::strip(specs, on_badge_action),
        ContentView::Table { binding, view } => table::table(binding, view, None),
        ContentView::TimeSeries { series, unit } => charts::time_series(series, unit),
        ContentView::Gauges(items) => charts::gauges(items),
        ContentView::Flamegraph(spans) => charts::flamegraph(spans),
        ContentView::Boxplot(items) => charts::boxplot(items),
        ContentView::Histogram { histogram, unit } => charts::histogram(histogram, unit),
        ContentView::Funnel(funnel) => charts::funnel(funnel),
        ContentView::Forest { forest, unit } => charts::forest(forest, unit),
        ContentView::Meter(model) => meter::meter(model),
        ContentView::Status(model) => status::status(model),
        ContentView::Spinner { label } => spinner::spinner(label, spinner_tick),
        ContentView::Form { model, state } => forms::form("pk-form", model, state, None),
    }
}

#[cfg(test)]
mod snapshot_expectations;
#[cfg(test)]
mod snapshot_semantics;
#[cfg(test)]
mod tests;
