//! Session state the mount keeps beside the layout, in the settings record
//! (`{storage_key}:settings`): the trace view.
//!
//! Plain functions over a [`PersistedSettings`], so the rules run natively and
//! under test; the wasm-only [`web`](super::web) module owns the live document
//! and the browser store behind it. The host reads and writes its own names
//! through the same record (`settings_get` / `settings_set`).

use panel_kit_core::persist::{LayoutError, PersistedSettings, SavePolicy};
use panel_kit_core::reducer::ChangePhase;
use panel_kit_core::widgets::trace::query::{GraphState, StoredGraph};

/// The trace view: the persisted part of its `GraphState`.
pub const SETTING_TRACE: &str = "pk.trace";
/// Names under this prefix are the mount's own: a host reads them but never
/// writes them.
pub const RESERVED_PREFIX: &str = "pk.";

/// When settings reach the store: the workspace layout's own policy.
pub const SAVE_POLICY: SavePolicy = SavePolicy::OnSettle;

/// The trace view the last session left; the default when there is none or
/// the record does not read.
pub fn restore_graph(settings: &PersistedSettings) -> GraphState {
    let mut state = GraphState::default();
    if let Some(stored) = settings.get::<StoredGraph>(SETTING_TRACE) {
        state.restore(&stored);
    }
    state
}

/// Remember the trace view. Writes only when its persisted part changed.
pub fn record_graph(
    settings: &mut PersistedSettings,
    state: &GraphState,
) -> Result<(), LayoutError> {
    let value = serde_json::to_value(state.persisted())
        .map_err(|error| LayoutError::Encode(error.to_string()))?;
    settings.set(SETTING_TRACE, value, ChangePhase::Settled)?;
    Ok(())
}

/// A host write: any JSON value under a name outside [`RESERVED_PREFIX`].
pub fn host_set(settings: &mut PersistedSettings, name: &str, json: &str) -> Result<(), String> {
    if name.starts_with(RESERVED_PREFIX) {
        return Err(format!(
            "setting `{name}` belongs to the mount; names under `{RESERVED_PREFIX}` are read-only"
        ));
    }
    settings
        .set_json(name, json, ChangePhase::Settled)
        .map(drop)
        .map_err(|error| match error {
            // Names the setting and the JSON error; the layout wording of
            // `LayoutError::Decode` would mislead the host.
            LayoutError::Decode(message) => message,
            other => other.to_string(),
        })
}
