//! The settings record: one JSON object of named values, persisted through
//! the same [`LayoutStore`] port and [`SavePolicy`] as the layout.
//!
//! Hosts keep session state that is not layout here: a selected tab, a scope
//! toggle, a trace window. Reads are lenient. A record that is missing,
//! corrupt or not an object is an empty document, a value that is not the
//! requested shape reads as absent, and names this build does not know ride
//! through every save untouched.

use std::rc::Rc;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::{LayoutError, LayoutStore, SaveDecision, SavePolicy};
use crate::reducer::ChangePhase;

/// The storage key for the settings record under a base persistence key.
///
/// `{base}:settings` sits beside the layout record at `{base}` and never
/// collides with the per-spec layout keys of
/// [`layout_key_for_spec`](super::layout_key_for_spec) (`{base}/{spec_id}`).
pub fn settings_key(base: &str) -> String {
    format!("{base}:settings")
}

/// The settings document: name to JSON value, in first-written order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    values: Map<String, Value>,
}

impl Settings {
    /// Decode a stored record. Anything but a JSON object is an empty
    /// document: the record only caches the user's choices, so starting over
    /// beats refusing to start.
    pub fn decode(json: &str) -> Self {
        match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(values)) => Self { values },
            _ => Self::default(),
        }
    }

    /// The record as JSON text.
    pub fn encode(&self) -> Result<String, LayoutError> {
        serde_json::to_string(&self.values).map_err(|error| LayoutError::Encode(error.to_string()))
    }

    /// The value stored under `name`.
    pub fn get_value(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    /// The value under `name` as a `T`; absent when the name is unset or its
    /// value has another shape.
    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.values
            .get(name)
            .and_then(|value| T::deserialize(value).ok())
    }

    /// Set `name`, reporting whether the document changed.
    pub fn set(&mut self, name: &str, value: Value) -> bool {
        if self.values.get(name) == Some(&value) {
            return false;
        }
        self.values.insert(name.to_owned(), value);
        true
    }

    /// Set `name` from JSON text, reporting whether the document changed.
    /// Text that is not JSON is an error and leaves the document as it was.
    pub fn set_json(&mut self, name: &str, json: &str) -> Result<bool, LayoutError> {
        let value = serde_json::from_str(json)
            .map_err(|error| LayoutError::Decode(format!("setting `{name}`: {error}")))?;
        Ok(self.set(name, value))
    }
}

/// Load the settings record. A missing, corrupt or non-object record is an
/// empty document; only a failing store is an error.
pub fn restore_settings(store: &dyn LayoutStore) -> Result<Settings, LayoutError> {
    let json = store.load().map_err(LayoutError::Store)?;
    Ok(json.as_deref().map(Settings::decode).unwrap_or_default())
}

/// A settings document bound to its record and [`SavePolicy`].
///
/// Each write names the [`ChangePhase`] it belongs to and the policy decides
/// whether the record is written now, exactly as it does for layout
/// reductions. A change the policy declines stays pending and rides along with
/// the next write the policy accepts, or [`flush`](Self::flush).
pub struct PersistedSettings {
    store: Rc<dyn LayoutStore>,
    policy: SavePolicy,
    settings: Settings,
    pending: bool,
}

impl PersistedSettings {
    /// Bind `settings` (usually from [`restore_settings`]) to `store`.
    pub fn new(store: Rc<dyn LayoutStore>, policy: SavePolicy, settings: Settings) -> Self {
        Self {
            store,
            policy,
            settings,
            pending: false,
        }
    }

    /// Whether a change is waiting for the policy or [`flush`](Self::flush).
    pub fn has_pending(&self) -> bool {
        self.pending
    }

    /// The value under `name` as a `T`.
    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.settings.get(name)
    }

    /// The value under `name` as JSON text.
    pub fn get_json(&self, name: &str) -> Option<String> {
        self.settings.get_value(name).map(Value::to_string)
    }

    /// Set `name`; reports whether the document changed. A store failure is
    /// returned, and the change stays pending.
    pub fn set(
        &mut self,
        name: &str,
        value: Value,
        phase: ChangePhase,
    ) -> Result<bool, LayoutError> {
        let changed = self.settings.set(name, value);
        self.after_change(changed, phase)?;
        Ok(changed)
    }

    /// Set `name` from JSON text; see [`Settings::set_json`].
    pub fn set_json(
        &mut self,
        name: &str,
        json: &str,
        phase: ChangePhase,
    ) -> Result<bool, LayoutError> {
        let changed = self.settings.set_json(name, json)?;
        self.after_change(changed, phase)?;
        Ok(changed)
    }

    /// Write the record now if anything is pending, whatever the policy.
    pub fn flush(&mut self) -> Result<(), LayoutError> {
        if self.pending {
            self.write()?;
        }
        Ok(())
    }

    fn after_change(&mut self, changed: bool, phase: ChangePhase) -> Result<(), LayoutError> {
        self.pending |= changed;
        match self.policy.decide_change(changed, Some(phase)) {
            SaveDecision::Save => self.write(),
            SaveDecision::NoSave | SaveDecision::Clear => Ok(()),
        }
    }

    fn write(&mut self) -> Result<(), LayoutError> {
        self.store
            .save(&self.settings.encode()?)
            .map_err(LayoutError::Store)?;
        self.pending = false;
        Ok(())
    }
}
