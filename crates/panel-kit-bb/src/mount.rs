//! The wasm-bindgen mount: panel-kit's real Dioxus components, launched by a
//! bb host into a DOM element.
//!
//! `mount(root, config_json, on_event)` starts a `VirtualDom` rendering the
//! web workspace shell (`panel_kit::workspace` + panel/dock widgets) with the
//! panels the config names. `Handle::update(data_json)` pushes new data
//! without a remount; every host-visible interaction comes back through
//! `on_event` as JSON. Refusals reported by the core reducer surface as
//! `{"type":"refused", …}` events and as error toasts; `Handle::notify`
//! shows a host toast and a pressed toast button comes back as
//! `{"type":"toast_action", …}`. Layout persistence is the shell's own
//! `localStorage` mechanism; session settings (the trace view and the host's
//! own names) persist beside it in `{storage_key}:settings` through the same
//! port, see [`session`] and the `settings_get` / `settings_set` exports.
//!
//! The JSON contract types and the panel-resolution helpers compile (and are
//! unit-tested) natively; the Dioxus launch lives in the wasm32-only [`web`]
//! module.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[cfg(target_arch = "wasm32")]
use std::rc::Rc;

use panel_kit_core::reducer::RefusalReason;
use panel_kit_core::widgets::data_table::{ColumnKind, DataColumnSpec, TableData, Value};
use panel_kit_core::widgets::toast::{Dismiss, NewToast, ToastAction, ToastState, ToastText, Tone};
use panel_kit_core::widgets::trace::Event;

/// Panel ids the mount recognizes, one per host-named panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BbPanel {
    /// The queue table.
    Tickets,
    /// Host-review panel: React portal target.
    Review,
    /// The Jira ticket view: Atlassian two-column layout with embedded TraceRail history.
    Ticket,
    /// The swimlane trace of global ticket activity, with the host's tab strip
    /// and body overlay slots.
    Activity,
    /// The host's chat: React portal target.
    Chat,
    /// The host's settings panel (ticket views and plugin configuration).
    Settings,
}

/// Host slot ids the mount renders, as `data-pk-slot`; the plugin portals its
/// own UI into each. Pinned as constants because the host's TypeScript selects
/// on these exact strings.
pub const SLOT_REVIEW: &str = "review";
/// The chat panel's body, filled like the review panel's.
pub const SLOT_CHAT: &str = "chat";
/// A strip at the top of the tickets panel's body, above the table; empty
/// until the host fills it, for load state and errors.
pub const SLOT_TICKETS_STATUS: &str = "tickets-status";
/// The ticket view's main column header, description, attachments, links and activity tabs.
pub const SLOT_TICKET_MAIN: &str = "ticket-main";
/// The ticket view's activity body (comments/all/history); empty reveals the panel-kit TraceRail.
pub const SLOT_TICKET_ACTIVITY: &str = "ticket-activity";
/// The ticket view's right-hand details sidebar.
pub const SLOT_TICKET_DETAILS: &str = "ticket-details";
/// The activity panel's tab strip, in its header.
pub const SLOT_ACTIVITY_TABS: &str = "activity-tabs";
/// The activity panel's body overlay, above the swimlane and scrolling on its
/// own; the plugin shows and hides it per tab.
pub const SLOT_ACTIVITY_BODY: &str = "activity-body";
/// The settings panel's body.
pub const SLOT_SETTINGS: &str = "settings";
/// Extras beside the dock.
pub const SLOT_DOCK_EXTRAS: &str = "dock-extras";

impl BbPanel {
    /// The id string used in config JSON and persisted layouts.
    pub fn id(self) -> &'static str {
        match self {
            Self::Tickets => "tickets",
            Self::Review => SLOT_REVIEW,
            Self::Ticket => "ticket",
            Self::Activity => "activity",
            Self::Chat => SLOT_CHAT,
            Self::Settings => SLOT_SETTINGS,
        }
    }
}

impl panel_kit_core::PanelKind for BbPanel {
    fn title(self) -> &'static str {
        match self {
            Self::Tickets => "Tickets",
            Self::Review => "Review",
            Self::Ticket => "Ticket",
            Self::Activity => "Activity",
            Self::Chat => "Chat",
            Self::Settings => "Settings",
        }
    }
}

/// One panel in the mount config.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelSpec {
    /// Panel id: `tickets`, `review`, `ticket`, `activity`, `chat`, `settings`.
    pub id: String,
    /// Floating-mode origin, CSS px.
    #[serde(default)]
    pub x: f64,
    /// Floating-mode origin, CSS px.
    #[serde(default)]
    pub y: f64,
    /// Floating-mode width, CSS px.
    #[serde(default = "default_w")]
    pub w: f64,
    /// Floating-mode height, CSS px.
    #[serde(default = "default_h")]
    pub h: f64,
    /// Tiling column span.
    #[serde(default = "default_span")]
    pub tile_w: u8,
    /// Tiling row span.
    #[serde(default = "default_span")]
    pub tile_h: u8,
}

fn default_w() -> f64 {
    420.0
}

fn default_h() -> f64 {
    420.0
}

fn default_span() -> u8 {
    1
}

/// The mount config: which panels exist, their default geometry, and where
/// the shell persists layouts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountConfig {
    /// `localStorage` key for layout persistence; the shell owns the writes.
    /// The settings record sits beside it at `{storage_key}:settings`, and the
    /// table's own state at `{storage_key}:table`.
    pub storage_key: String,
    /// Panels in default layout order.
    pub panels: Vec<PanelSpec>,
    /// `"tiling"` or `"floating"`.
    #[serde(default = "default_mode")]
    pub default_mode: String,
    /// Buttons added to every error toast, whether the mount raises it
    /// (refusals) or the host sends it.
    #[serde(default)]
    pub error_actions: Vec<HostAction>,
}

fn default_mode() -> String {
    "tiling".to_string()
}

/// A host button on a toast, in the JSON the host sends.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostAction {
    /// Handed back in the `toast_action` event.
    pub id: String,
    /// Button text.
    pub label: String,
    /// Leave the toast open when pressed; it closes by default.
    #[serde(default)]
    pub keep: bool,
}

impl HostAction {
    fn into_toast_action(self) -> ToastAction {
        ToastAction {
            id: self.id,
            label: self.label,
            closes: !self.keep,
        }
    }
}

fn validate_actions(actions: &[HostAction], owner: &str) -> Result<(), String> {
    match actions
        .iter()
        .find(|action| action.id.is_empty() || action.label.is_empty())
    {
        Some(action) => Err(format!(
            "{owner}: action `{}` needs an id and a label",
            action.id
        )),
        None => Ok(()),
    }
}

impl MountConfig {
    /// The toast queue the mount starts with: empty, and decorating every
    /// error toast with `error_actions`.
    pub fn toast_state(&self) -> ToastState {
        ToastState::default().with_error_actions(
            self.error_actions
                .iter()
                .cloned()
                .map(HostAction::into_toast_action)
                .collect(),
        )
    }

    /// Validates ids and mode; errors name the offending value.
    pub fn validate(&self) -> Result<Vec<BbPanel>, String> {
        if self.panels.is_empty() {
            return Err("mount config lists no panels".to_string());
        }
        if !matches!(self.default_mode.as_str(), "tiling" | "floating") {
            return Err(format!("unknown default mode `{}`", self.default_mode));
        }
        validate_actions(&self.error_actions, "error_actions")?;
        self.panels
            .iter()
            .map(|spec| {
                serde_json::from_value::<BbPanel>(serde_json::Value::String(spec.id.clone()))
                    .map_err(|_| format!("unknown panel id `{}`", spec.id))
            })
            .collect()
    }
}

/// One cell of a ticket row.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Cell {
    /// Text.
    Text(String),
    /// Number.
    Number(f64),
    /// A number that shows as text: the column sorts and range-filters by
    /// `sort` and draws `display` (`{"display": "3d", "sort": 1733100000}`).
    /// Only a `number` column may hold keyed cells.
    Keyed {
        /// What the cell draws.
        display: String,
        /// What the column sorts and filters by.
        sort: f64,
    },
    /// No value.
    Missing,
}

/// One ticket row: stable id plus one value per declared column.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowPayload {
    /// Row id — the ticket key.
    pub id: String,
    /// Values in column order.
    pub values: Vec<Cell>,
    /// Tag-ribbon badges.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// The tickets payload: columns as the real `DataTable` declares them, plus
/// rows.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TicketsPayload {
    /// Column declarations.
    pub columns: Vec<DataColumnSpec>,
    /// Rows in feed order; the table applies its own sort.
    pub rows: Vec<RowPayload>,
}

impl TicketsPayload {
    /// Rejects keyed cells outside a `number` column, which would sort their
    /// keys as text.
    pub fn validate(&self) -> Result<(), String> {
        for row in &self.rows {
            for (cell, column) in row.values.iter().zip(&self.columns) {
                if matches!(cell, Cell::Keyed { .. }) && column.kind != ColumnKind::Number {
                    return Err(format!(
                        "tickets row `{}`: column `{}` holds keyed cells, so it must be kind `number`",
                        row.id, column.id
                    ));
                }
            }
        }
        Ok(())
    }
}

/// One `Handle::update` payload. Absent fields keep their previous value.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateData {
    /// The tickets table contents.
    #[serde(default)]
    pub tickets: Option<TicketsPayload>,
    /// Trace events for the global Activity panel.
    #[serde(default)]
    pub events: Option<Vec<Event>>,
    /// Trace events for the selected ticket's Ticket View history rail.
    #[serde(default)]
    pub ticket_events: Option<Vec<Event>>,
    /// Epoch seconds for the trace's relative times.
    #[serde(default)]
    pub now: Option<i64>,
    /// The selected ticket key (table selection and trace highlight);
    /// `null` clears the selection.
    #[serde(default, deserialize_with = "present_or_null")]
    pub selected: Option<Option<String>>,
}

/// Distinguishes an absent field (keep the previous value) from an explicit
/// `null` (clear it).
fn present_or_null<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// How a notify payload overrides its tone's default dismissal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyDismiss {
    /// Stay until dismissed.
    Sticky,
    /// Time out after this many seconds.
    After(u32),
}

/// One `Handle::notify` payload: a toast the host wants shown. Errors are the
/// default tone, and stay until dismissed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotifyData {
    /// `info`, `ok`, `warn` or `err`.
    #[serde(default = "default_notify_tone")]
    pub tone: Tone,
    /// One-line summary.
    pub title: String,
    /// Explanation.
    #[serde(default)]
    pub body: String,
    /// Technical detail, folded away in the toast.
    #[serde(default)]
    pub detail: Option<String>,
    /// Host buttons, in order.
    #[serde(default)]
    pub actions: Vec<HostAction>,
    /// Overrides the tone's default dismissal.
    #[serde(default)]
    pub dismiss: Option<NotifyDismiss>,
}

fn default_notify_tone() -> Tone {
    Tone::Err
}

impl NotifyData {
    /// Rejects a payload that would show an empty toast or a nameless button.
    pub fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() {
            return Err("notify needs a title".to_string());
        }
        validate_actions(&self.actions, "notify")
    }

    /// The toast this payload describes.
    pub fn into_toast(self) -> NewToast {
        let mut toast = NewToast::new(self.tone, self.title).body(self.body);
        if let Some(detail) = self.detail {
            toast = toast.detail(detail);
        }
        for action in self.actions {
            let action = action.into_toast_action();
            toast = if action.closes {
                toast.action(action.id, action.label)
            } else {
                toast.action_keep(action.id, action.label)
            };
        }
        match self.dismiss {
            Some(NotifyDismiss::Sticky) => toast.dismiss(Dismiss::Sticky),
            Some(NotifyDismiss::After(ticks)) => toast.dismiss(Dismiss::After(ticks)),
            None => toast,
        }
    }
}

/// An event the host must act on, as the `on_event` JSON contract.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MountEvent {
    /// A ticket row or trace item was activated.
    SelectTicket {
        /// Ticket key.
        key: String,
    },
    /// A tickets header sort happened; the host may re-order its feed.
    TableSort {
        /// Column id.
        column: String,
        /// Shift-refined rather than replaced.
        append: bool,
    },
    /// The reducer refused input the current surface does not offer.
    Refused {
        /// Machine-readable reason.
        reason: RefusalReason,
        /// Human-readable message.
        message: String,
    },
    /// A host button on a toast was pressed.
    ToastAction {
        /// The toast's id in the mount's queue.
        toast_id: u64,
        /// The button's id from the notify payload or `error_actions`.
        action: String,
        /// The toast's text when the button was pressed.
        toast: ToastText,
    },
}

/// Build the real `TableData` for a tickets payload.
pub fn build_table_data(payload: &TicketsPayload) -> TableData {
    let mut builder = TableData::builder(&payload.columns);
    for row in &payload.rows {
        builder
            .row(
                &row.id,
                row.values.iter().map(|cell| match cell {
                    Cell::Text(text) => Value::Text(text.as_str()),
                    Cell::Number(number) => Value::Number(*number),
                    Cell::Keyed { sort, .. } => Value::Number(*sort),
                    Cell::Missing => Value::Missing,
                }),
            )
            .tags(&row.tags);
    }
    builder.build()
}

/// The text each keyed cell draws, by `(row, column)` index into the table
/// [`build_table_data`] makes: the table itself holds only their sort keys.
pub fn keyed_text(payload: &TicketsPayload) -> HashMap<(usize, usize), String> {
    let mut shown = HashMap::new();
    for (row, payload_row) in payload.rows.iter().enumerate() {
        for (column, cell) in payload_row.values.iter().enumerate() {
            if let Cell::Keyed { display, .. } = cell {
                shown.insert((row, column), display.clone());
            }
        }
    }
    shown
}

/// The host callback every event goes through.
#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
pub(crate) struct Sink {
    func: Rc<js_sys::Function>,
}

#[cfg(target_arch = "wasm32")]
impl Sink {
    pub(crate) fn new(func: js_sys::Function) -> Self {
        Self {
            func: Rc::new(func),
        }
    }

    /// Serialize one event and hand it to the host callback.
    pub(crate) fn emit(&self, event: &MountEvent) {
        match serde_json::to_string(event) {
            Ok(json) => {
                let _ = self.func.call1(&JsValue::NULL, &JsValue::from_str(&json));
            }
            Err(error) => self.error(&format!("mount event rejected: {error}")),
        }
    }

    pub(crate) fn error(&self, message: &str) {
        web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!(
            "panel-kit-bb: {message}"
        )));
    }
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::JsValue;

pub mod session;

#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
pub mod web;
