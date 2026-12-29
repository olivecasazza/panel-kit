//! JSON contract tests for the mount: config, update payloads, and the
//! on_event shapes, exercised natively.

use std::cell::RefCell;
use std::rc::Rc;

use super::{
    build_table_data, keyed_text, session, BbPanel, MountConfig, MountEvent, NotifyData,
    TicketsPayload, UpdateData, SLOT_ACTIVITY_BODY, SLOT_ACTIVITY_TABS, SLOT_CHAT,
    SLOT_DOCK_EXTRAS, SLOT_REVIEW, SLOT_SETTINGS, SLOT_TICKETS_STATUS, SLOT_TICKET_ACTIVITY,
    SLOT_TICKET_DETAILS, SLOT_TICKET_MAIN,
};
use panel_kit_core::persist::{
    persist_snapshot, restore_settings, restore_snapshot, LayoutStore, PersistedSettings,
    RestoreContext,
};
use panel_kit_core::reducer::{RefusalReason, Snapshot, Viewport};
use panel_kit_core::widgets::data_table::{
    BuildOptions, Ordered, SortDir, SortSpec, TableDefaults, TableState,
};
use panel_kit_core::widgets::trace::query::{Effect, GraphAction, GraphState};
use panel_kit_core::{LayoutBuilder, Mode, PanelCatalog, Units};

fn config_json() -> &'static str {
    r#"{
        "storage_key": "jira-triage.layout.v4",
        "default_mode": "tiling",
        "panels": [
            {"id": "tickets", "x": 0, "y": 0, "w": 620, "h": 450, "tile_w": 4, "tile_h": 3},
            {"id": "ticket", "x": 630, "y": 0, "w": 620, "h": 450, "tile_w": 4, "tile_h": 3},
            {"id": "review", "x": 0, "y": 460, "w": 420, "h": 260, "tile_w": 3, "tile_h": 2},
            {"id": "activity", "x": 430, "y": 460, "w": 820, "h": 260, "tile_w": 5, "tile_h": 2},
            {"id": "chat", "x": 0, "y": 730, "w": 760, "h": 300, "tile_w": 5, "tile_h": 3},
            {"id": "settings", "x": 770, "y": 730, "w": 480, "h": 300, "tile_w": 3, "tile_h": 3}
        ]
    }"#
}

#[test]
fn mount_config_validates_known_panels_in_order() {
    let config: MountConfig = serde_json::from_str(config_json()).unwrap();
    assert_eq!(
        config.validate().unwrap(),
        vec![
            BbPanel::Tickets,
            BbPanel::Ticket,
            BbPanel::Review,
            BbPanel::Activity,
            BbPanel::Chat,
            BbPanel::Settings,
        ]
    );
    assert_eq!(config.default_mode, "tiling");
}

#[test]
fn host_slot_ids_and_panel_ids_match_the_plugin_contract() {
    assert_eq!(SLOT_REVIEW, "review");
    assert_eq!(SLOT_CHAT, "chat");
    assert_eq!(SLOT_TICKETS_STATUS, "tickets-status");
    assert_eq!(SLOT_TICKET_MAIN, "ticket-main");
    assert_eq!(SLOT_TICKET_ACTIVITY, "ticket-activity");
    assert_eq!(SLOT_TICKET_DETAILS, "ticket-details");
    assert_eq!(SLOT_ACTIVITY_TABS, "activity-tabs");
    assert_eq!(SLOT_ACTIVITY_BODY, "activity-body");
    assert_eq!(SLOT_SETTINGS, "settings");
    assert_eq!(SLOT_DOCK_EXTRAS, "dock-extras");
    assert_eq!(BbPanel::Tickets.id(), "tickets");
    assert_eq!(BbPanel::Review.id(), SLOT_REVIEW);
    assert_eq!(BbPanel::Ticket.id(), "ticket");
    assert_eq!(BbPanel::Activity.id(), "activity");
    assert_eq!(BbPanel::Chat.id(), SLOT_CHAT);
    assert_eq!(BbPanel::Settings.id(), SLOT_SETTINGS);
}

#[test]
fn mount_config_rejects_unknown_panel_and_mode() {
    let mut config: MountConfig = serde_json::from_str(config_json()).unwrap();
    config.panels.push(super::PanelSpec {
        id: "bogus".to_string(),
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
        tile_w: 1,
        tile_h: 1,
    });
    assert!(config.validate().unwrap_err().contains("bogus"));

    let mut config: MountConfig = serde_json::from_str(config_json()).unwrap();
    config.default_mode = "grid".to_string();
    assert!(config.validate().unwrap_err().contains("grid"));
}

#[test]
fn update_payload_parses_tickets_events_and_ticket_events() {
    let json = r#"{
        "tickets": {
            "columns": [
                {"id": "key", "title": "Key"},
                {"id": "updated", "title": "Updated", "kind": "number"}
            ],
            "rows": [
                {"id": "SDGR-1", "values": ["SDGR-1", 1733100000], "tags": ["blocked"]},
                {"id": "SDGR-2", "values": ["SDGR-2", null]}
            ]
        },
        "events": [
            {"id": "created-0", "at": 1733000000000000, "kind": "item_created",
             "agent": "alice", "item_id": "SDGR-1", "detail": {"title": "Fix flake"}},
            {"id": "status-1", "at": 1733000600000000, "kind": "item_status",
             "agent": "bob", "item_id": "SDGR-1", "detail": {"status": "In Progress"}},
            {"id": "note-2", "at": 1733001200000000, "kind": "note",
             "agent": "alice", "item_id": "SDGR-2", "summary": "looks good", "detail": {}}
        ],
        "ticket_events": [
            {"id": "created-0", "at": 1733000000000000, "kind": "item_created",
             "agent": "alice", "item_id": "SDGR-1", "detail": {"title": "Fix flake"}}
        ],
        "now": 1733100000,
        "selected": "SDGR-1"
    }"#;
    let update: UpdateData = serde_json::from_str(json).unwrap();

    let tickets = update.tickets.as_ref().unwrap();
    assert_eq!(tickets.columns.len(), 2);
    assert_eq!(tickets.rows.len(), 2);
    assert_eq!(update.events.as_ref().unwrap().len(), 3);
    assert_eq!(update.ticket_events.as_ref().unwrap().len(), 1);
    assert_eq!(update.now, Some(1733100000));
    assert_eq!(update.selected, Some(Some("SDGR-1".to_string())));
}

#[test]
fn absent_keeps_and_null_clears_selection() {
    let keep: UpdateData = serde_json::from_str(r#"{"now": 1}"#).unwrap();
    assert_eq!(keep.selected, None);
    assert_eq!(keep.ticket_events, None);

    let clear: UpdateData = serde_json::from_str(r#"{"selected": null}"#).unwrap();
    assert_eq!(clear.selected, Some(None));
}

#[test]
fn build_table_data_holds_every_declared_row() {
    let update: UpdateData = serde_json::from_str(
        r#"{"tickets": {"columns": [{"id": "key", "title": "Key"}],
            "rows": [{"id": "A-1", "values": ["A-1"]}, {"id": "A-2", "values": ["A-2"]}]}}"#,
    )
    .unwrap();
    let data = build_table_data(update.tickets.as_ref().unwrap());
    assert_eq!(data.len(), 2);
    assert_eq!(data.row_of("A-2"), Some(1));
}

#[test]
fn mount_events_serialize_to_the_host_contract() {
    let json = serde_json::to_string(&MountEvent::SelectTicket {
        key: "SDGR-9".to_string(),
    })
    .unwrap();
    assert_eq!(json, r#"{"type":"select_ticket","key":"SDGR-9"}"#);

    let json = serde_json::to_string(&MountEvent::TableSort {
        column: "updated".to_string(),
        append: false,
    })
    .unwrap();
    assert_eq!(
        json,
        r#"{"type":"table_sort","column":"updated","append":false}"#
    );

    let json = serde_json::to_string(&MountEvent::Refused {
        reason: RefusalReason::ControlAbsent,
        message: "this surface does not offer window-management commands".to_string(),
    })
    .unwrap();
    assert!(json.starts_with(r#"{"type":"refused","reason":"control_absent""#));
}

#[test]
fn trace_events_carry_the_kinds_the_server_emits() {
    // The server maps Jira fields onto these kinds; the mount must parse them.
    for kind in [
        "item_created",
        "item_status",
        "note",
        "item_claimed",
        "item_released",
    ] {
        let json = format!(
            r#"{{"id":"e","at":1,"kind":"{kind}","agent":"a","item_id":"K-1","detail":{{}}}}"#
        );
        serde_json::from_str::<panel_kit_core::widgets::trace::Event>(&json).unwrap();
    }
}

#[test]
fn notify_defaults_to_a_sticky_error_with_nothing_else() {
    use panel_kit_core::widgets::toast::{Dismiss, Tone};

    let data: NotifyData = serde_json::from_str(r#"{"title": "RPC history failed"}"#).unwrap();
    assert_eq!(data.tone, Tone::Err);
    assert_eq!(data.body, "");
    assert_eq!(data.detail, None);
    assert!(data.actions.is_empty());
    data.validate().unwrap();

    let toast = data.into_toast();
    assert_eq!(toast.tone, Tone::Err);
    assert_eq!(toast.title, "RPC history failed");
    assert_eq!(toast.dismiss, None::<Dismiss>);
    assert!(toast.actions.is_empty());
}

#[test]
fn notify_carries_tone_detail_actions_and_dismissal_into_the_toast() {
    use panel_kit_core::widgets::toast::{Dismiss, ToastAction, Tone};

    let data: NotifyData = serde_json::from_str(
        r#"{
            "tone": "ok",
            "title": "Debug thread started",
            "body": "thr_123",
            "detail": "environment: host",
            "actions": [
                {"id": "open", "label": "Open thread"},
                {"id": "copy-id", "label": "Copy id", "keep": true}
            ],
            "dismiss": {"after": 15}
        }"#,
    )
    .unwrap();
    data.validate().unwrap();
    let toast = data.into_toast();
    assert_eq!(toast.tone, Tone::Ok);
    assert_eq!(toast.body, "thr_123");
    assert_eq!(toast.detail.as_deref(), Some("environment: host"));
    assert_eq!(
        toast.actions,
        vec![
            ToastAction {
                id: "open".into(),
                label: "Open thread".into(),
                closes: true
            },
            ToastAction {
                id: "copy-id".into(),
                label: "Copy id".into(),
                closes: false
            },
        ]
    );
    assert_eq!(toast.dismiss, Some(Dismiss::After(15)));

    let sticky: NotifyData =
        serde_json::from_str(r#"{"tone": "info", "title": "x", "dismiss": "sticky"}"#).unwrap();
    assert_eq!(sticky.into_toast().dismiss, Some(Dismiss::Sticky));
}

#[test]
fn notify_rejects_unknown_fields_tones_empty_titles_and_nameless_actions() {
    assert!(serde_json::from_str::<NotifyData>(r#"{"title": "x", "kind": "err"}"#).is_err());
    assert!(serde_json::from_str::<NotifyData>(r#"{"title": "x", "tone": "fatal"}"#).is_err());

    let blank: NotifyData = serde_json::from_str(r#"{"title": "  "}"#).unwrap();
    assert_eq!(blank.validate().unwrap_err(), "notify needs a title");

    let nameless: NotifyData =
        serde_json::from_str(r#"{"title": "x", "actions": [{"id": "", "label": "Go"}]}"#).unwrap();
    assert!(nameless
        .validate()
        .unwrap_err()
        .contains("needs an id and a label"));
}

#[test]
fn error_actions_decorate_every_error_toast_the_mount_state_receives() {
    use panel_kit_core::widgets::toast::{reduce, NewToast, ToastEvent, Tone};

    let mut config: MountConfig = serde_json::from_str(config_json()).unwrap();
    config.error_actions = vec![super::HostAction {
        id: "debug".into(),
        label: "Debug in new thread".into(),
        keep: false,
    }];
    config.validate().unwrap();

    let mut state = config.toast_state();
    reduce(
        &mut state,
        ToastEvent::Push(NewToast::new(Tone::Err, "boom")),
    );
    reduce(
        &mut state,
        ToastEvent::Push(NewToast::new(Tone::Info, "fyi")),
    );
    let ids: Vec<(Tone, Vec<&str>)> = state
        .toasts()
        .iter()
        .map(|toast| {
            (
                toast.tone,
                toast.actions.iter().map(|a| a.id.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(ids, vec![(Tone::Err, vec!["debug"]), (Tone::Info, vec![])]);
}

#[test]
fn mount_config_rejects_a_nameless_error_action() {
    let mut config: MountConfig = serde_json::from_str(config_json()).unwrap();
    config.error_actions = vec![super::HostAction {
        id: String::new(),
        label: "Debug".into(),
        keep: false,
    }];
    assert!(config.validate().unwrap_err().contains("error_actions"));
}

#[test]
fn toast_actions_serialize_to_the_host_contract() {
    use panel_kit_core::widgets::toast::ToastText;

    let json = serde_json::to_value(MountEvent::ToastAction {
        toast_id: 3,
        action: "debug".to_string(),
        toast: ToastText {
            title: "RPC history failed".to_string(),
            body: "ITHELP-1: 500".to_string(),
            detail: Some("method: history".to_string()),
        },
    })
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "type": "toast_action",
            "toast_id": 3,
            "action": "debug",
            "toast": {
                "title": "RPC history failed",
                "body": "ITHELP-1: 500",
                "detail": "method: history"
            }
        })
    );

    let bare = serde_json::to_value(MountEvent::ToastAction {
        toast_id: 4,
        action: "debug".to_string(),
        toast: ToastText {
            title: "t".to_string(),
            body: String::new(),
            detail: None,
        },
    })
    .unwrap();
    assert_eq!(bare["toast"]["detail"], serde_json::Value::Null);
}

// -- chat panel ---------------------------------------------------------------------

/// The layout and catalog the shell derives from the config, limited to `ids`.
fn layout_of(config: &MountConfig, ids: &[&str]) -> (Snapshot<BbPanel>, PanelCatalog<BbPanel>) {
    let mut builder = LayoutBuilder::new();
    let panels: Vec<_> = config
        .panels
        .iter()
        .filter(|spec| ids.contains(&spec.id.as_str()))
        .map(|spec| {
            let kind =
                serde_json::from_value::<BbPanel>(serde_json::Value::String(spec.id.clone()))
                    .unwrap();
            builder
                .at(kind, spec.x, spec.y, spec.w, spec.h)
                .with_tile(spec.tile_w, spec.tile_h)
        })
        .collect();
    let catalog = PanelCatalog::from_panel_kind_layout(&panels).unwrap();
    let snapshot = Snapshot::from_defaults(
        panels,
        Mode::Tiling,
        Viewport {
            width: 1120.0,
            height: 800.0,
            units: Units::CssPx,
        },
    );
    (snapshot, catalog)
}

const ALL_PANELS: [&str; 6] = [
    "tickets", "ticket", "review", "activity", "chat", "settings",
];

#[derive(Default)]
struct MemoryStore {
    value: RefCell<Option<String>>,
    saves: std::cell::Cell<usize>,
}

impl MemoryStore {
    fn seeded(json: &str) -> Self {
        Self {
            value: RefCell::new(Some(json.to_owned())),
            ..Self::default()
        }
    }

    fn json(&self) -> Option<String> {
        self.value.borrow().clone()
    }

    fn saves(&self) -> usize {
        self.saves.get()
    }
}

impl LayoutStore for MemoryStore {
    fn load(&self) -> Result<Option<String>, String> {
        Ok(self.json())
    }

    fn save(&self, json: &str) -> Result<(), String> {
        self.saves.set(self.saves.get() + 1);
        *self.value.borrow_mut() = Some(json.to_owned());
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        *self.value.borrow_mut() = None;
        Ok(())
    }
}

#[test]
fn the_chat_panel_has_a_catalog_entry_titled_chat() {
    let config: MountConfig = serde_json::from_str(config_json()).unwrap();
    let (_, catalog) = layout_of(&config, &ALL_PANELS);

    let chat = catalog.get(BbPanel::Chat).expect("chat is in the catalog");
    assert_eq!(&*chat.stable_id, "chat");
    assert_eq!(&*chat.title, "Chat");
}

#[test]
fn a_layout_saved_before_settings_existed_restores_with_settings_appended() {
    let config: MountConfig = serde_json::from_str(config_json()).unwrap();
    let context = RestoreContext {
        units: Units::CssPx,
        viewport: (1120.0, 800.0),
    };
    let kinds = |snapshot: &Snapshot<BbPanel>| -> Vec<BbPanel> {
        snapshot.panels.iter().map(|panel| panel.kind).collect()
    };

    let (old, old_catalog) = layout_of(&config, &ALL_PANELS[..5]);
    let store = MemoryStore::default();
    persist_snapshot(&store, &old, &old_catalog).unwrap();
    let (defaults, catalog) = layout_of(&config, &ALL_PANELS);
    let restored = restore_snapshot(&store, defaults, &catalog, context).unwrap();
    assert_eq!(
        kinds(&restored),
        [
            BbPanel::Tickets,
            BbPanel::Ticket,
            BbPanel::Review,
            BbPanel::Activity,
            BbPanel::Chat,
            BbPanel::Settings,
        ]
    );

    // A rollback to a build without settings drops the saved settings tile instead of failing.
    let (current, current_catalog) = layout_of(&config, &ALL_PANELS);
    let store = MemoryStore::default();
    persist_snapshot(&store, &current, &current_catalog).unwrap();
    let (defaults, catalog) = layout_of(&config, &ALL_PANELS[..5]);
    let restored = restore_snapshot(&store, defaults, &catalog, context).unwrap();
    assert!(!kinds(&restored).contains(&BbPanel::Settings));
    assert_eq!(restored.panels.len(), 5);
}

// -- keyed cells ----------------------------------------------------------------------

fn keyed_payload() -> TicketsPayload {
    serde_json::from_str(
        r#"{
            "columns": [
                {"id": "key", "title": "Key"},
                {"id": "updated", "title": "Updated", "kind": "number"}
            ],
            "rows": [
                {"id": "A-1", "values": ["A-1", {"display": "30d", "sort": 1000}]},
                {"id": "A-2", "values": ["A-2", {"display": "4h", "sort": 2000}]},
                {"id": "A-3", "values": ["A-3", null]}
            ]
        }"#,
    )
    .unwrap()
}

#[test]
fn keyed_cells_sort_by_their_key_not_their_text() {
    let payload = keyed_payload();
    payload.validate().unwrap();
    let data = build_table_data(&payload);
    let ids_by = |dir: SortDir| -> Vec<String> {
        let state = TableState::new(
            &payload.columns,
            TableDefaults {
                sort: vec![SortSpec::new("updated", dir)],
                ..TableDefaults::default()
            },
        );
        Ordered::build(&payload.columns, &data, &state, BuildOptions::default())
            .rows
            .into_iter()
            .map(|row| data.id(row).to_string())
            .collect()
    };

    // As text, "4h" sorts before "30d"; by key, "30d" (1000) comes first.
    // A cell with no value sorts last either way.
    assert_eq!(ids_by(SortDir::Asc), ["A-1", "A-2", "A-3"]);
    assert_eq!(ids_by(SortDir::Desc), ["A-2", "A-1", "A-3"]);
}

#[test]
fn keyed_cells_draw_their_display_and_ordinary_cells_draw_themselves() {
    let shown = keyed_text(&keyed_payload());

    assert_eq!(shown.get(&(0, 1)).map(String::as_str), Some("30d"));
    assert_eq!(shown.get(&(1, 1)).map(String::as_str), Some("4h"));
    assert_eq!(shown.len(), 2);
}

#[test]
fn a_keyed_cell_outside_a_number_column_is_refused_by_row_and_column() {
    let mut payload = keyed_payload();
    payload.columns[1].kind = panel_kit_core::widgets::data_table::ColumnKind::Text;

    let error = payload.validate().unwrap_err();
    assert!(
        error.contains("`A-1`") && error.contains("`updated`"),
        "{error}"
    );
}

#[test]
fn keyed_cells_reject_unknown_fields_and_a_missing_key() {
    for cell in [
        r#"{"display": "3d"}"#,
        r#"{"sort": 3}"#,
        r#"{"display": "3d", "sort": 3, "extra": true}"#,
        r#"{"display": 3, "sort": 3}"#,
    ] {
        let json = format!(r#"{{"id": "A-1", "values": [{cell}]}}"#);
        assert!(
            serde_json::from_str::<super::RowPayload>(&json).is_err(),
            "{cell}"
        );
    }
}

// -- session settings -----------------------------------------------------------------

fn session_over(store: &Rc<MemoryStore>) -> PersistedSettings {
    let settings = restore_settings(store.as_ref()).unwrap();
    PersistedSettings::new(store.clone(), session::SAVE_POLICY, settings)
}

fn worked_graph() -> GraphState {
    let mut state = GraphState::default();
    state.reduce(GraphAction::Query("agent:bob range:7d".into()));
    state.reduce(GraphAction::SetMode("lanes".into()));
    state.reduce(GraphAction::FollowItem(Some("SDGR-1".into())));
    state
}

#[test]
fn the_trace_view_comes_back_after_a_reload() {
    let store = Rc::new(MemoryStore::default());
    let graph = worked_graph();
    session::record_graph(&mut session_over(&store), &graph).unwrap();

    let restored = session::restore_graph(&session_over(&store));
    assert_eq!(restored.persisted(), graph.persisted());
    assert_eq!(restored.window, "7d");
    assert!(store.json().unwrap().starts_with(r#"{"pk.trace":{"#));
}

#[test]
fn restoring_the_view_and_applying_what_the_host_sends_next_writes_nothing() {
    let store = Rc::new(MemoryStore::default());
    session::record_graph(&mut session_over(&store), &worked_graph()).unwrap();
    let saved = store.saves();

    let mut live = session_over(&store);
    let mut graph = session::restore_graph(&live);
    // The first update after a reload re-asserts the selection the view follows.
    assert_eq!(
        graph.reduce(GraphAction::FollowItem(Some("SDGR-1".into()))),
        Effect::None
    );
    session::record_graph(&mut live, &graph).unwrap();

    assert_eq!(store.saves(), saved);
}

#[test]
fn unreadable_session_records_fall_back_to_the_default_view() {
    let records = [
        "{",
        "[]",
        r#"{"pk.trace": "x"}"#,
        r#"{"pk.trace": [1, 2]}"#,
        r#"{"pk.trace": {"window": "fortnight", "mode": 5, "tones": ["mauve"]}}"#,
    ];
    for raw in records {
        let live = session_over(&Rc::new(MemoryStore::seeded(raw)));
        assert_eq!(
            session::restore_graph(&live),
            GraphState::default(),
            "{raw}"
        );
    }
}

#[test]
fn the_host_keeps_its_own_names_beside_the_mounts_and_cannot_write_the_mounts() {
    let store = Rc::new(MemoryStore::seeded(r#"{"pk.trace":{"mode":"lanes"}}"#));
    let mut live = session_over(&store);

    session::host_set(&mut live, "activeViewId", r#""mine""#).unwrap();
    let reserved = session::host_set(&mut live, "pk.trace", "{}").unwrap_err();
    assert!(reserved.contains("pk.trace"), "{reserved}");
    let invalid = session::host_set(&mut live, "tab", "{oops").unwrap_err();
    assert!(invalid.starts_with("setting `tab`:"), "{invalid}");

    assert_eq!(
        store.json().as_deref(),
        Some(r#"{"pk.trace":{"mode":"lanes"},"activeViewId":"mine"}"#)
    );
    assert_eq!(
        live.get_json(session::SETTING_TRACE).as_deref(),
        Some(r#"{"mode":"lanes"}"#)
    );
}
