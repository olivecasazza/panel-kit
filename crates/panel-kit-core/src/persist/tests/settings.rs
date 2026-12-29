use std::cell::Cell;
use std::rc::Rc;

use serde_json::json;

use super::common::MemoryStore;
use crate::persist::{
    layout_key_for_spec, restore_settings, settings_key, LayoutError, LayoutStore,
    PersistedSettings, SavePolicy, Settings,
};
use crate::reducer::ChangePhase;

fn bound(store: &Rc<MemoryStore>, policy: SavePolicy) -> PersistedSettings {
    let settings = restore_settings(store.as_ref()).unwrap();
    PersistedSettings::new(store.clone(), policy, settings)
}

#[test]
fn settings_round_trip_through_the_store() {
    let store = Rc::new(MemoryStore::empty());
    let mut live = bound(&store, SavePolicy::OnSettle);
    live.set("scope", json!("mine"), ChangePhase::Settled)
        .unwrap();
    live.set("tab", json!({"id": "history", "n": 3}), ChangePhase::Settled)
        .unwrap();
    assert_eq!(store.save_calls().len(), 2);

    let reloaded = bound(&store, SavePolicy::OnSettle);
    assert_eq!(reloaded.get::<String>("scope").as_deref(), Some("mine"));
    assert_eq!(
        reloaded.get_json("tab").as_deref(),
        Some(r#"{"id":"history","n":3}"#)
    );
    assert_eq!(reloaded.get_json("missing"), None);
}

#[test]
fn corrupt_and_foreign_records_read_as_empty_and_the_next_save_replaces_them() {
    let records = [
        ("empty", ""),
        ("truncated", r#"{"a":"#),
        ("text", "not json"),
        ("array", "[1,2]"),
        ("number", "3"),
        ("null", "null"),
        ("string", r#""x""#),
    ];
    for (name, raw) in records {
        let store = Rc::new(MemoryStore::seeded(raw));
        let mut live = bound(&store, SavePolicy::OnSettle);
        assert_eq!(live.get_json("a"), None, "{name}");

        live.set("a", json!(1), ChangePhase::Settled).unwrap();
        assert_eq!(store.saved_json().as_deref(), Some(r#"{"a":1}"#), "{name}");
    }
}

#[test]
fn names_this_build_does_not_know_survive_a_save_in_order() {
    let store = Rc::new(MemoryStore::seeded(
        r#"{"scope":"mine","future.flag":{"a":[1,2]}}"#,
    ));
    let mut live = bound(&store, SavePolicy::OnSettle);
    live.set("scope", json!("all"), ChangePhase::Settled)
        .unwrap();

    assert_eq!(
        store.saved_json().as_deref(),
        Some(r#"{"scope":"all","future.flag":{"a":[1,2]}}"#)
    );
}

#[test]
fn a_value_of_another_shape_reads_as_absent() {
    let store = Rc::new(MemoryStore::seeded(r#"{"n":"text","list":[1,"x"]}"#));
    let live = bound(&store, SavePolicy::OnSettle);

    assert_eq!(live.get::<u32>("n"), None);
    assert_eq!(live.get::<String>("n").as_deref(), Some("text"));
    assert_eq!(live.get::<Vec<u32>>("list"), None);
}

#[test]
fn text_that_is_not_json_is_refused_and_the_document_is_untouched() {
    let store = Rc::new(MemoryStore::empty());
    let mut live = bound(&store, SavePolicy::OnSettle);

    let error = live
        .set_json("a", "{oops", ChangePhase::Settled)
        .unwrap_err();
    assert!(matches!(&error, LayoutError::Decode(message) if message.contains("`a`")));
    assert_eq!(live.get_json("a"), None);
    assert!(store.save_calls().is_empty());
    assert!(!live.has_pending());

    assert!(live.set_json("a", "[1]", ChangePhase::Settled).unwrap());
    assert_eq!(live.get_json("a").as_deref(), Some("[1]"));
}

#[test]
fn an_unchanged_value_writes_nothing() {
    let store = Rc::new(MemoryStore::empty());
    let mut live = bound(&store, SavePolicy::OnSettle);

    assert!(live.set("a", json!(1), ChangePhase::Settled).unwrap());
    assert!(!live.set("a", json!(1), ChangePhase::Settled).unwrap());
    assert_eq!(store.save_calls().len(), 1);
}

#[test]
fn the_save_policy_decides_when_a_setting_is_written() {
    use ChangePhase::{Continuous, Settled, Transient};
    use SavePolicy::{Manual, OnChange, OnSettle};

    let cases = [
        (Manual, Continuous, 0),
        (Manual, Settled, 0),
        (Manual, Transient, 0),
        (OnSettle, Continuous, 0),
        (OnSettle, Settled, 1),
        (OnSettle, Transient, 0),
        (OnChange, Continuous, 1),
        (OnChange, Settled, 1),
        (OnChange, Transient, 0),
    ];
    for (policy, phase, saves) in cases {
        let store = Rc::new(MemoryStore::empty());
        let mut live = bound(&store, policy);
        live.set("a", json!(1), phase).unwrap();

        assert_eq!(store.save_calls().len(), saves, "{policy:?} {phase:?}");
        assert_eq!(live.has_pending(), saves == 0, "{policy:?} {phase:?}");
    }
}

#[test]
fn a_declined_change_rides_with_the_next_write_and_flush_writes_the_rest() {
    let store = Rc::new(MemoryStore::empty());
    let mut live = bound(&store, SavePolicy::OnSettle);
    live.set("a", json!(1), ChangePhase::Continuous).unwrap();
    assert!(store.save_calls().is_empty());

    live.set("b", json!(2), ChangePhase::Settled).unwrap();
    assert_eq!(store.save_calls(), vec![r#"{"a":1,"b":2}"#.to_owned()]);
    assert!(!live.has_pending());

    let manual_store = Rc::new(MemoryStore::empty());
    let mut manual = bound(&manual_store, SavePolicy::Manual);
    manual.set("a", json!(1), ChangePhase::Settled).unwrap();
    assert!(manual_store.save_calls().is_empty());
    manual.flush().unwrap();
    manual.flush().unwrap();
    assert_eq!(manual_store.save_calls().len(), 1);
}

struct FlakyStore {
    inner: MemoryStore,
    failing: Cell<bool>,
}

impl LayoutStore for FlakyStore {
    fn load(&self) -> Result<Option<String>, String> {
        if self.failing.get() {
            return Err("unavailable".to_owned());
        }
        self.inner.load()
    }

    fn save(&self, json: &str) -> Result<(), String> {
        if self.failing.get() {
            return Err("quota".to_owned());
        }
        self.inner.save(json)
    }

    fn clear(&self) -> Result<(), String> {
        self.inner.clear()
    }
}

#[test]
fn a_failing_store_reports_the_error_and_keeps_the_change_for_a_retry() {
    let store = Rc::new(FlakyStore {
        inner: MemoryStore::empty(),
        failing: Cell::new(true),
    });
    assert_eq!(
        restore_settings(store.as_ref()),
        Err(LayoutError::Store("unavailable".to_owned()))
    );

    let mut live = PersistedSettings::new(store.clone(), SavePolicy::OnSettle, Settings::default());
    let error = live.set("a", json!(1), ChangePhase::Settled).unwrap_err();
    assert_eq!(error, LayoutError::Store("quota".to_owned()));
    assert!(live.has_pending());
    assert_eq!(live.get_json("a").as_deref(), Some("1"));

    store.failing.set(false);
    live.flush().unwrap();
    assert_eq!(store.inner.saved_json().as_deref(), Some(r#"{"a":1}"#));
    assert!(!live.has_pending());
}

#[test]
fn the_settings_key_sits_beside_the_layout_record() {
    assert_eq!(
        settings_key("jira-triage.panel-kit.layout.v3"),
        "jira-triage.panel-kit.layout.v3:settings"
    );
    assert_ne!(settings_key("app"), layout_key_for_spec("app", "default"));
}
