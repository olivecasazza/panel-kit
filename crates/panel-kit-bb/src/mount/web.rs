//! wasm32-only launch of the mount: real `panel-kit` Dioxus components run
//! in a `VirtualDom` inside a host element.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use dioxus::web::Config as WebConfig;
use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use futures::StreamExt;
use js_sys::Array;
use wasm_bindgen::prelude::*;
use web_sys::{Element as DomElement, ResizeObserver, ResizeObserverEntry};

use panel_kit::store::LocalStorageLayoutStore;
use panel_kit::widgets::data_table::DataTable;
use panel_kit::widgets::dock::dock;
use panel_kit::widgets::root::{root_class, tile_grid_style};
use panel_kit::widgets::toast::{use_toasts_with, FiredAction, ToastState, Toaster, Toasts};
use panel_kit::widgets::trace::{Trace, TraceRail};
use panel_kit::workspace::{
    handle_key, handle_pointer_cancel, handle_pointer_move, handle_pointer_up, handle_wheel,
    panel_element, project_workspace, reduce_workspace_event, use_panel_workspace,
    workspace_area_class, workspace_event_handler, PanelWorkspace, WorkspaceOptions,
};
use panel_kit_core::persist::{
    restore_settings, settings_key, LayoutError, LayoutStore, PersistedSettings, Settings,
};
use panel_kit_core::reducer::{Refusal, ResizePolicy, Viewport, WorkspaceEvent};
use panel_kit_core::widgets::data_table::TableEvent;
use panel_kit_core::widgets::trace::facts::Expansion;
use panel_kit_core::widgets::trace::query::{GraphAction, GraphState};
use panel_kit_core::widgets::trace::rails::{vertical_with, RailOptions};
use panel_kit_core::widgets::trace::{Event, ItemRef, SessionTree};
use panel_kit_core::{LayoutBuilder, Mode, PanelCatalog, PanelWin, Units};

use super::{
    build_table_data, keyed_text, session, BbPanel, MountConfig, MountEvent, NotifyData, PanelSpec,
    Sink, TicketsPayload, UpdateData, SLOT_ACTIVITY_BODY, SLOT_ACTIVITY_TABS, SLOT_CHAT,
    SLOT_DOCK_EXTRAS, SLOT_REVIEW, SLOT_SETTINGS, SLOT_TICKETS_STATUS, SLOT_TICKET_ACTIVITY,
    SLOT_TICKET_DETAILS, SLOT_TICKET_MAIN,
};

/// The validated config the shell hooks read.
struct Resolved {
    default_mode: Mode,
    panels: Vec<(BbPanel, PanelSpec)>,
    toasts: ToastState,
}

thread_local! {
    static RESOLVED: RefCell<Option<Rc<Resolved>>> = const { RefCell::new(None) };
    /// The live mount's settings record; the trace and outline hooks and the
    /// `settings_get` / `settings_set` exports reach it here. A later `mount`
    /// replaces it with a fresh load of the stored record.
    static SESSION: RefCell<Option<PersistedSettings>> = const { RefCell::new(None) };
}

fn with_session<T>(f: impl FnOnce(&mut PersistedSettings) -> T) -> Option<T> {
    SESSION.with(|slot| slot.borrow_mut().as_mut().map(f))
}

fn log_settings_error(action: &str, error: &LayoutError) {
    web_sys::console::error_1(&JsValue::from_str(&format!(
        "panel-kit-bb: settings {action} failed: {error}"
    )));
}

/// Run a session write. A failing store is logged, never raised: the settings
/// only cache the user's choices.
fn write_session(f: impl FnOnce(&mut PersistedSettings) -> Result<(), LayoutError>) {
    if let Some(Err(error)) = with_session(f) {
        log_settings_error("save", &error);
    }
}

fn record_graph(state: &GraphState) {
    write_session(|settings| session::record_graph(settings, state));
}

/// The trace view the last session left, or the default.
fn restored_graph() -> GraphState {
    with_session(|settings| session::restore_graph(settings)).unwrap_or_default()
}

/// The JSON of one persisted setting: the host's own names and the mount's
/// (`pk.trace`). `undefined` when it is unset or the mount has not started.
#[wasm_bindgen]
pub fn settings_get(name: &str) -> Option<String> {
    with_session(|settings| settings.get_json(name)).flatten()
}

/// Persist one host setting: `json` is any JSON value, kept under `name` in
/// the settings record beside the layout. Names under `pk.` belong to the
/// mount and are refused; so is any call before `mount` has run.
#[wasm_bindgen]
pub fn settings_set(name: &str, json: &str) -> Result<(), JsError> {
    with_session(|settings| session::host_set(settings, name, json))
        .ok_or_else(|| JsError::new("settings are available once the mount has started"))?
        .map_err(|error| JsError::new(&error))
}

/// The layout persistence key, interned once per page: the shell hook takes a
/// `'static` key and one mount owns the page root.
static STORAGE_KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn set_storage_key(key: String) {
    let _ = STORAGE_KEY.set(key);
}

fn storage_key() -> &'static str {
    STORAGE_KEY
        .get()
        .expect("mount() interns the key before launching")
}

fn with_resolved<T>(f: impl FnOnce(&Resolved) -> T) -> T {
    let resolved = RESOLVED.with(|slot| slot.borrow().clone());
    f(resolved
        .as_ref()
        .expect("mount() resolves the config before the VirtualDom is built"))
}

/// The default layout from the mount config, as the shell hook needs it.
fn default_layout() -> Vec<PanelWin<BbPanel>> {
    with_resolved(|resolved| {
        let mut builder = LayoutBuilder::new();
        resolved
            .panels
            .iter()
            .map(|(panel, spec)| {
                builder
                    .at(*panel, spec.x, spec.y, spec.w, spec.h)
                    .with_tile(spec.tile_w, spec.tile_h)
            })
            .collect()
    })
}

/// The panel catalog derived from the default layout.
fn catalog() -> Rc<PanelCatalog<BbPanel>> {
    Rc::new(
        PanelCatalog::from_panel_kind_layout(&default_layout())
            .expect("mount panel ids serialize as stable string IDs"),
    )
}

/// Shell options: the configured mode with the web defaults for fill and
/// snapping.
fn options() -> WorkspaceOptions {
    WorkspaceOptions {
        default_mode: with_resolved(|resolved| resolved.default_mode),
        ..WorkspaceOptions::tiling()
    }
}

enum MountMsg {
    Update(UpdateData),
    Notify(NotifyData),
    Viewport { width: f64, height: f64 },
    Unmount,
}

/// The host handle: feed `update` with JSON, `unmount` to take the tree down.
#[wasm_bindgen]
pub struct Handle {
    tx: UnboundedSender<MountMsg>,
    observer: ResizeObserver,
    _entries: Closure<dyn FnMut(Array, ResizeObserver)>,
    root: DomElement,
}

#[wasm_bindgen]
impl Handle {
    /// Push new data (ticket rows, trace events, chart model and run state,
    /// selected ticket) without remounting. Absent fields keep their value.
    #[wasm_bindgen]
    pub fn update(&self, data_json: &str) -> Result<(), JsError> {
        let update: UpdateData =
            serde_json::from_str(data_json).map_err(|error| JsError::new(&error.to_string()))?;
        if let Some(tickets) = &update.tickets {
            tickets.validate().map_err(|error| JsError::new(&error))?;
        }
        self.tx
            .unbounded_send(MountMsg::Update(update))
            .map_err(|_| JsError::new("mount is unmounted"))
    }

    /// Show a toast: `{"title", "body"?, "detail"?, "tone"?, "actions"?,
    /// "dismiss"?}`. Errors are the default tone and stay until dismissed.
    #[wasm_bindgen]
    pub fn notify(&self, toast_json: &str) -> Result<(), JsError> {
        let toast: NotifyData =
            serde_json::from_str(toast_json).map_err(|error| JsError::new(&error.to_string()))?;
        toast.validate().map_err(|error| JsError::new(&error))?;
        self.tx
            .unbounded_send(MountMsg::Notify(toast))
            .map_err(|_| JsError::new("mount is unmounted"))
    }

    /// Stop the mount: disconnect observers and clear the root element.
    #[wasm_bindgen]
    pub fn unmount(self) {
        self.observer.disconnect();
        let _ = self.tx.unbounded_send(MountMsg::Unmount);
        while let Some(child) = self.root.first_child() {
            let _ = self.root.remove_child(&child);
        }
    }
}

/// Launch panel-kit's real components into `root`.
///
/// `config_json` names the panels and the layout persistence key (see
/// [`MountConfig`]); every interaction the host must act on is handed to
/// `on_event` as one JSON argument (see [`MountEvent`]). The workspace
/// viewport follows `root`'s own box, not the window, so an embedded mount
/// classifies its surface by the space it actually has.
#[wasm_bindgen]
pub fn mount(
    root: DomElement,
    config_json: &str,
    on_event: js_sys::Function,
) -> Result<Handle, JsError> {
    let config: MountConfig =
        serde_json::from_str(config_json).map_err(|error| JsError::new(&error.to_string()))?;
    let ids = config.validate().map_err(|error| JsError::new(&error))?;
    set_storage_key(config.storage_key.clone());

    let store: Rc<dyn LayoutStore> = Rc::new(LocalStorageLayoutStore::new(settings_key(
        &config.storage_key,
    )));
    let settings = restore_settings(store.as_ref()).unwrap_or_else(|error| {
        log_settings_error("restore", &error);
        Settings::default()
    });
    SESSION.with(|slot| {
        *slot.borrow_mut() = Some(PersistedSettings::new(
            store,
            session::SAVE_POLICY,
            settings,
        ));
    });

    let resolved = Rc::new(Resolved {
        default_mode: if config.default_mode == "floating" {
            Mode::Floating
        } else {
            Mode::Tiling
        },
        panels: ids.iter().copied().zip(config.panels.clone()).collect(),
        toasts: config.toast_state(),
    });
    RESOLVED.with(|slot| *slot.borrow_mut() = Some(Rc::clone(&resolved)));

    let (tx, rx) = unbounded::<MountMsg>();
    let tx_ro = tx.clone();
    let entries = Closure::<dyn FnMut(Array, ResizeObserver)>::wrap(Box::new(
        move |batch: Array, _observer: ResizeObserver| {
            if let Ok(first) = batch.get(0).dyn_into::<ResizeObserverEntry>() {
                let rect = first.content_rect();
                if rect.width() > 0.0 && rect.height() > 0.0 {
                    let _ = tx_ro.unbounded_send(MountMsg::Viewport {
                        width: rect.width(),
                        height: rect.height(),
                    });
                }
            }
        },
    ));
    let observer = ResizeObserver::new(entries.as_ref().unchecked_ref::<js_sys::Function>())
        .map_err(|error| JsError::new(&format!("ResizeObserver unavailable: {error:?}")))?;
    observer.observe(&root);

    let mut vdom = VirtualDom::new(App);
    vdom.insert_any_root_context(Box::new(Sink::new(on_event)));
    vdom.insert_any_root_context(Box::new(Rc::new(RefCell::new(Some(rx)))));
    dioxus::web::launch::launch_virtual_dom(vdom, WebConfig::new().rootelement(root.clone()));

    let (width, height) = (root.client_width() as f64, root.client_height() as f64);
    if width > 0.0 && height > 0.0 {
        let _ = tx.unbounded_send(MountMsg::Viewport { width, height });
    }
    Ok(Handle {
        tx,
        observer,
        _entries: entries,
        root,
    })
}

/// One item's vertical history rail (session-tree / timeline rail): rows open
/// their facts, a click selects.
#[component]
fn HistoryRail(events: Rc<Vec<Event>>, item: String, dom_id: String) -> Element {
    let mut open = use_signal(Expansion::new);
    let mut picked = use_signal(|| None::<String>);
    let reference = ItemRef {
        id: item.clone(),
        status: None,
    };
    let options = RailOptions {
        title: format!("{item} timeline"),
        dom_id,
        selected: picked.read().clone(),
        on_select: true,
        ..RailOptions::default()
    };
    let view = vertical_with(
        &events,
        &reference,
        &SessionTree::default(),
        &open.read(),
        options.wrap,
    )
    .view(&options);
    rsx! {
        TraceRail {
            view,
            expanded: open.read().clone(),
            on_toggle: move |id: String| {
                open.write().toggle(&id);
                picked.set(Some(id));
            },
            on_open_all: move |ids: Vec<String>| open.write().open_all(ids.iter().map(String::as_str)),
            on_close_all: move |_| open.write().close_all(),
        }
    }
}

/// The mount root: the real workspace shell with real widget bodies.
#[component]
fn App() -> Element {
    let sink = use_context::<Sink>();
    let rx_slot = use_context::<Rc<RefCell<Option<UnboundedReceiver<MountMsg>>>>>();

    let toasts = use_toasts_with(|| with_resolved(|resolved| resolved.toasts.clone()));
    let data = use_signal(UpdateData::default);
    let mut graph = use_signal(restored_graph);

    let mut workspace = use_panel_workspace(storage_key(), default_layout, catalog, options());
    let refused_sink = sink.clone();
    workspace.on_refused = Some(EventHandler::new(move |refusal: Refusal| {
        refused_sink.emit(&MountEvent::Refused {
            reason: refusal.reason,
            message: refusal.message,
        });
    }));
    workspace.toasts = Some(toasts);
    let toast_sink = sink.clone();
    let on_toast_action = EventHandler::new(move |fired: FiredAction| {
        toast_sink.emit(&MountEvent::ToastAction {
            toast_id: fired.toast.0,
            action: fired.action,
            toast: fired.text,
        });
    });
    let emit = workspace_event_handler(&workspace);

    let pump_ws = workspace.clone();
    use_future(move || pump(Rc::clone(&rx_slot), data, graph, pump_ws.clone(), toasts));

    let events = use_memo(move || Rc::new(data.read().events.clone().unwrap_or_default()));
    let ticket_events = use_memo(move || {
        let current = data.read();
        Rc::new(
            current
                .ticket_events
                .clone()
                .or_else(|| current.events.clone())
                .unwrap_or_default(),
        )
    });
    let table = use_memo(move || match data.read().tickets.clone() {
        Some(payload) => (payload.columns.clone(), build_table_data(&payload)),
        None => (Vec::new(), build_table_data(&TicketsPayload::default())),
    });
    let shown = use_memo(move || {
        Rc::new(
            data.read()
                .tickets
                .as_ref()
                .map(keyed_text)
                .unwrap_or_default(),
        )
    });
    let selected = use_memo(move || data.read().selected.clone().flatten());
    let now = use_memo(move || {
        data.read()
            .now
            .unwrap_or_else(|| (js_sys::Date::now() as i64) / 1000)
    });

    let row_pick = {
        let sink = sink.clone();
        use_callback(move |key: String| sink.emit(&MountEvent::SelectTicket { key }))
    };
    let trace_pick = {
        let sink = sink.clone();
        use_callback(move |item: String| sink.emit(&MountEvent::SelectTicket { key: item }))
    };
    let sort_watch = {
        let sink = sink.clone();
        use_callback(move |event: TableEvent| {
            if let TableEvent::Sort { column, append } = event {
                sink.emit(&MountEvent::TableSort { column, append });
            }
        })
    };
    let graph_apply = use_callback(move |action: GraphAction| {
        let _ = graph.write().reduce(action);
        record_graph(&graph.peek());
    });
    // Keyed cells draw their display text; the table holds only their sort
    // keys. The handle is stable, the closure is replaced every render.
    let cell = {
        let shown = shown.read().clone();
        let rows = table.read().1.clone();
        use_callback(move |(row, column): (usize, usize)| -> Element {
            match shown.get(&(row, column)) {
                Some(display) => rsx! { span { title: "{display}", "{display}" } },
                None => rsx! { {rows.text(row, column).into_owned()} },
            }
        })
    };
    let snapshot = workspace.snapshot.read();
    let mut scratch = workspace.scratch.borrow_mut();
    let frame = project_workspace(&workspace, &snapshot, &mut scratch);
    let root_style = root_class(&frame);
    let area_style = workspace_area_class(&frame);
    let grid_style = frame.tile_grid.map(tile_grid_style).unwrap_or_default();
    let dock_items = frame.dock;
    drop(snapshot);

    let key_workspace = workspace.clone();
    let move_workspace = workspace.clone();
    let up_workspace = workspace.clone();
    let cancel_workspace = workspace.clone();
    let wheel_workspace = workspace.clone();
    let catalog = workspace.catalog.clone();
    let table_state = table.read().clone();
    let events_state = events.read().clone();
    let ticket_events_state = ticket_events.read().clone();
    let selected_state = selected.read().clone();
    let now_state = *now.read();
    let graph_state = graph.read().clone();
    let table_key = format!("{}:table", storage_key());

    let body = |key: BbPanel| -> Element {
        let (columns, rows) = table_state.clone();
        match key {
            BbPanel::Tickets => rsx! {
                div { class: "jt-tickets",
                    div { class: "pk-slot-bar", "data-pk-slot": SLOT_TICKETS_STATUS }
                    // The table restores its saved sort, order, hidden columns
                    // and widths against the columns it is declared with, so
                    // it mounts only once the first payload names them.
                    if columns.is_empty() {
                        p { class: "empty", "no tickets loaded" }
                    } else {
                        DataTable {
                            id: "jt-tickets".to_string(),
                            columns,
                            data: rows,
                            cell: Some(cell),
                            storage_key: Some(table_key.clone()),
                            label: Some("Tickets".to_string()),
                            selected: selected_state.clone().map(|key| vec![key]),
                            on_row: Some(row_pick),
                            on_event: Some(sort_watch),
                        }
                    }
                }
            },
            BbPanel::Activity => {
                let rail = selected_state.clone().map(|item| {
                    rsx! {
                        HistoryRail {
                            events: ticket_events_state.clone(),
                            item,
                            dom_id: "jt-history-rail".to_string(),
                        }
                    }
                });
                rsx! {
                    div { class: "jt-timeline-body pk-slot-host",
                        div { class: "graph",
                            Trace {
                                id: "jt-history".to_string(),
                                state: graph_state.clone(),
                                events: events_state.clone(),
                                now: now_state,
                                selected: selected_state.clone(),
                                on_action: graph_apply,
                                on_select: trace_pick,
                            }
                        }
                        if let Some(rail) = rail {
                            div { class: "rails", div { {rail} } }
                        }
                        // The host's activity bodies overlay the swimlane and
                        // scroll on their own; the plugin shows them per tab.
                        div {
                            class: "pk-slot-overlay",
                            "data-pk-slot": SLOT_ACTIVITY_BODY,
                        }
                    }
                }
            }
            BbPanel::Ticket => {
                let rail = selected_state.clone().map(|item| {
                    rsx! {
                        HistoryRail {
                            events: ticket_events_state.clone(),
                            item,
                            dom_id: "jt-ticket-rail".to_string(),
                        }
                    }
                });
                rsx! {
                    div { class: "jt-ticket-shell",
                        div { class: "jt-ticket-main",
                            div { class: "jt-ticket-top", "data-pk-slot": SLOT_TICKET_MAIN }
                            div { class: "jt-ticket-history",
                                if let Some(rail) = rail {
                                    div { class: "jt-ticket-rail-wrap", {rail} }
                                }
                                div {
                                    class: "jt-ticket-activity-slot",
                                    "data-pk-slot": SLOT_TICKET_ACTIVITY,
                                }
                            }
                        }
                        aside { class: "jt-ticket-aside", "data-pk-slot": SLOT_TICKET_DETAILS }
                    }
                }
            }
            BbPanel::Review => rsx! {
                div { class: "pk-slot", "data-pk-slot": SLOT_REVIEW, }
            },
            BbPanel::Chat => rsx! {
                div { class: "pk-slot", "data-pk-slot": SLOT_CHAT, }
            },
            BbPanel::Settings => rsx! {
                div { class: "pk-slot", "data-pk-slot": SLOT_SETTINGS, }
            },
        }
    };

    // The activity panel's tab strip is a header host slot.
    let header_actions = |key: BbPanel| -> Option<Element> {
        (key == BbPanel::Activity).then(|| rsx! { span { "data-pk-slot": SLOT_ACTIVITY_TABS } })
    };

    rsx! {
        div {
            class: "{root_style}",
            tabindex: "0",
            // The anchored toaster positions against this element.
            style: "position: relative;",
            onpointermove: move |event| handle_pointer_move(&move_workspace, &event),
            onpointerup: move |event| handle_pointer_up(&up_workspace, &event),
            onpointercancel: move |event| handle_pointer_cancel(&cancel_workspace, &event),
            onkeydown: move |event| handle_key(&key_workspace, &event),
            div {
                class: "{area_style}",
                style: "{grid_style}",
                onwheel: move |event| handle_wheel(&wheel_workspace, &event),
                for panel in frame.panels.iter().copied() {
                    if let Some(meta) = catalog.get(panel.key) {
                        {panel_element(panel, meta, emit, body(panel.key), header_actions(panel.key))}
                    }
                }
            }
            {dock(
                dock_items,
                &catalog,
                emit,
                Some(rsx! { span { "data-pk-slot": SLOT_DOCK_EXTRAS } }),
            )}
            Toaster { toasts, anchored: true, on_action: Some(on_toast_action) }
        }
    }
}

async fn pump(
    rx_slot: Rc<RefCell<Option<UnboundedReceiver<MountMsg>>>>,
    mut data: Signal<UpdateData>,
    mut graph: Signal<GraphState>,
    workspace: PanelWorkspace<BbPanel>,
    toasts: Toasts,
) {
    let Some(mut rx) = rx_slot.borrow_mut().take() else {
        return;
    };
    while let Some(msg) = rx.next().await {
        match msg {
            MountMsg::Update(update) => apply_update(update, &mut data, &mut graph),
            MountMsg::Notify(toast) => {
                toasts.push(toast.into_toast());
            }
            MountMsg::Viewport { width, height } => {
                reduce_workspace_event(
                    &workspace,
                    WorkspaceEvent::ViewportChanged {
                        size: Viewport {
                            width,
                            height,
                            units: Units::CssPx,
                        },
                        policy: ResizePolicy::ScaleFloating,
                    },
                );
            }
            MountMsg::Unmount => break,
        }
    }
}

fn apply_update(update: UpdateData, data: &mut Signal<UpdateData>, graph: &mut Signal<GraphState>) {
    let mut current = data.write();
    let mut graph_moved = false;
    if update.tickets.is_some() {
        current.tickets = update.tickets;
    }
    if update.now.is_some() {
        current.now = update.now;
    }
    if let Some(events) = update.events {
        let now = current
            .now
            .unwrap_or_else(|| (js_sys::Date::now() as i64) / 1000);
        graph.write().fit_window(&events, now);
        graph_moved = true;
        current.events = Some(events);
    }
    if update.ticket_events.is_some() {
        current.ticket_events = update.ticket_events;
    }
    if let Some(selected) = update.selected {
        current.selected = selected.into();
    }
    if graph_moved {
        record_graph(&graph.peek());
    }
}
