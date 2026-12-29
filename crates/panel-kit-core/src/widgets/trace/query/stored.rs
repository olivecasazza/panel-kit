//! The durable part of a [`GraphState`], and the lenient reading of it.
//!
//! A host keeps the user's view across a reload: the query (window, filters,
//! tree), the body, the legend selection, the register, the row cap and the
//! followed item. Lane menus and strip expansions describe the events that
//! are loaded, so they start fresh.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{Filters, Followed, GraphState, Mode, Tone, Window};
use crate::widgets::data_table::Field;

/// Payload version of [`PersistedGraph`].
pub const GRAPH_STATE_VERSION: u32 = 1;

/// The durable part of a [`GraphState`], JSON-shaped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PersistedGraph {
    /// Payload version.
    pub v: u32,
    /// `range:` label.
    pub window: String,
    /// Active filters.
    pub filters: Filters,
    /// The selected-item prop last applied; keeps a hand-edited query from
    /// being overwritten when the host re-asserts the same selection.
    pub followed: Followed,
    /// Current body.
    pub mode: Mode,
    /// Draw forks as child lanes.
    pub tree: bool,
    /// Selected legend tones.
    pub tones: BTreeSet<Tone>,
    /// Compact register.
    pub compact: bool,
    /// Graph: the row cap lifted.
    pub show_all: bool,
}

/// What [`GraphState::restore`] reads: the [`PersistedGraph`] shape with every
/// field lenient. Unknown fields are ignored.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StoredGraph {
    /// `range:` label.
    pub window: Field<String>,
    /// Active filters.
    pub filters: Field<Filters>,
    /// The selected-item prop last applied.
    pub followed: Field<Followed>,
    /// Current body.
    pub mode: Field<Mode>,
    /// Draw forks as child lanes.
    pub tree: Field<bool>,
    /// Selected legend tones.
    pub tones: Field<BTreeSet<Tone>>,
    /// Compact register.
    pub compact: Field<bool>,
    /// Graph: the row cap lifted.
    pub show_all: Field<bool>,
}

impl GraphState {
    /// The durable part of the state, as a host stores it.
    pub fn persisted(&self) -> PersistedGraph {
        PersistedGraph {
            v: GRAPH_STATE_VERSION,
            window: self.window.clone(),
            filters: self.filters.clone(),
            followed: self.followed.clone(),
            mode: self.mode,
            tree: self.tree,
            tones: self.tones.clone(),
            compact: self.compact,
            show_all: self.show_all,
        }
    }

    /// Apply a stored payload. Untrusted: each field is checked on its own,
    /// and a field that does not fit keeps its current value. A window is
    /// kept only when it is a valid `range:` token, and blank filter values
    /// read as unset.
    pub fn restore(&mut self, stored: &StoredGraph) {
        if let Some(window) = stored.window.value().filter(|w| Window::is_valid(w)) {
            self.window = window.clone();
        }
        if let Some(filters) = stored.filters.value() {
            let filled = |value: &Option<String>| {
                value.clone().filter(|v| !v.trim().is_empty())
            };
            self.filters = Filters {
                agent: filled(&filters.agent),
                item: filled(&filters.item),
                kind: filled(&filters.kind),
            };
        }
        if let Some(followed) = stored.followed.value() {
            self.followed = followed.clone();
        }
        if let Some(mode) = stored.mode.value() {
            self.mode = *mode;
        }
        if let Some(tree) = stored.tree.value() {
            self.tree = *tree;
        }
        if let Some(tones) = stored.tones.value() {
            self.tones = tones.clone();
        }
        if let Some(compact) = stored.compact.value() {
            self.compact = *compact;
        }
        if let Some(show_all) = stored.show_all.value() {
            self.show_all = *show_all;
        }
    }
}
