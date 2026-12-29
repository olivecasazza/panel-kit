//! Host-owned workspace plumbing shared by every web consumer.
//!
//! panel-kit exposes the reducer, the frame projection, and the widgets, but a
//! host still has to own a snapshot, a projection scratch buffer, a catalog,
//! and layout persistence. Every app wrote that glue itself until this module
//! existed; the copies drifted. [`PanelWorkspace`] is that glue, once.
//!
//! ```ignore
//! let workspace = use_panel_workspace(
//!     "my-app-layout-v1",
//!     default_layout,
//!     app_catalog,
//!     WorkspaceOptions { default_mode: Mode::Tiling, ..Default::default() },
//! );
//! mount_viewport_observer(&workspace);
//! let snapshot = workspace.snapshot.read();
//! let mut scratch = workspace.scratch.borrow_mut();
//! let frame = project_workspace(&workspace, &snapshot, &mut scratch);
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::events::{KeyboardEvent, PointerEvent as DioxusPointerEvent, WheelEvent};
use dioxus::prelude::*;
use panel_kit_core::frame::{
    project_into, ChromeProjectionInput, Placement, ProjectedFrame, ProjectionBuffer,
    ProjectionInput, TileFillOrder, TileLayoutMetrics,
};
use panel_kit_core::persist::{
    apply_save_decision, persist_snapshot, restore_snapshot, LayoutError, RestoreContext,
    SavePolicy,
};
use panel_kit_core::reducer::{
    reduce, HitTarget, ReduceContext, Refusal, ResizePolicy, Snapshot, Viewport, WorkspaceEvent,
};
use panel_kit_core::widgets::toast::refusal_toast;
use panel_kit_core::{
    ChromeMetrics, Clamp, CommandStep, FocusContext, Mode, PanelCatalog, PanelKind, PanelWin,
    PointerButton, PointerEventKind, SnapPolicy, TileMetrics, Units,
};

use crate::input::{
    clear_selection, keyboard_event, pointer_event, release_pointer, tile_drag_pointer_event,
    use_tile_drag_frames, wheel_event,
};
use crate::store::LocalStorageLayoutStore;
use crate::surface::{observe_viewport, surface_profile, viewport_size};
use crate::widgets::toast::Toasts;

/// Host-chosen workspace policy that is not part of persisted layout state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkspaceOptions {
    /// Mode used when no saved layout exists.
    pub default_mode: Mode,
    /// Order auto-placed tiled panels fill the grid in.
    pub fill_order: TileFillOrder,
    /// Pointer snapping for move and resize gestures.
    pub snap: SnapPolicy,
}

impl Default for WorkspaceOptions {
    fn default() -> Self {
        Self {
            default_mode: Mode::Floating,
            fill_order: TileFillOrder::default(),
            snap: SnapPolicy::default(),
        }
    }
}

impl WorkspaceOptions {
    /// Options for a tiling-by-default workspace.
    pub fn tiling() -> Self {
        Self {
            default_mode: Mode::Tiling,
            ..Self::default()
        }
    }

    /// Options for continuous (unsnapped) floating move and resize.
    pub fn continuous() -> Self {
        Self {
            snap: SnapPolicy {
                resize: false,
                move_: false,
                ..SnapPolicy::default()
            },
            ..Self::default()
        }
    }
}

/// One workspace's snapshot, catalog, projection scratch, and persistence.
///
/// Created by [`use_panel_workspace`]; cheap to, and expected to be, cloned
/// into event handlers and child components.
pub struct PanelWorkspace<K: PanelKind> {
    /// localStorage key this workspace persists under.
    pub storage_key: &'static str,
    /// The current layout snapshot; read to render, write through the reducer.
    pub snapshot: Signal<Snapshot<K>>,
    /// Immutable panel identity and presentation metadata.
    pub catalog: Rc<PanelCatalog<K>>,
    /// Reused projection buffer, borrowed mutably for one render pass.
    pub scratch: Rc<RefCell<ProjectionBuffer<K>>>,
    store: Rc<LocalStorageLayoutStore>,
    save_policy: SavePolicy,
    fill_order: TileFillOrder,
    snap: SnapPolicy,
    defaults: fn() -> Vec<PanelWin<K>>,
    default_mode: Mode,
    /// Host callback for input the reducer refused.
    pub on_refused: Option<EventHandler<Refusal>>,
    /// The host's toast queue. Set, every refusal is also pushed there as an
    /// error toast; with neither this nor `on_refused` set, refusals log to
    /// the console.
    pub toasts: Option<Toasts>,
}

impl<K: PanelKind> Clone for PanelWorkspace<K> {
    fn clone(&self) -> Self {
        Self {
            storage_key: self.storage_key,
            snapshot: self.snapshot,
            catalog: self.catalog.clone(),
            scratch: self.scratch.clone(),
            store: self.store.clone(),
            save_policy: self.save_policy,
            fill_order: self.fill_order,
            snap: self.snap,
            defaults: self.defaults,
            default_mode: self.default_mode,
            on_refused: self.on_refused,
            toasts: self.toasts,
        }
    }
}

impl<K: PanelKind> PartialEq for PanelWorkspace<K> {
    fn eq(&self, other: &Self) -> bool {
        self.storage_key == other.storage_key
            && self.snapshot == other.snapshot
            && Rc::ptr_eq(&self.catalog, &other.catalog)
            && Rc::ptr_eq(&self.scratch, &other.scratch)
            && Rc::ptr_eq(&self.store, &other.store)
            && self.fill_order == other.fill_order
            && self.snap == other.snap
    }
}

/// Create (or restore) one workspace for the calling component.
///
/// `defaults` produces the shipped layout; `catalog` builds the panel metadata
/// once. Both are function pointers so hook ordering stays stable.
pub fn use_panel_workspace<K: PanelKind>(
    storage_key: &'static str,
    defaults: fn() -> Vec<PanelWin<K>>,
    catalog: fn() -> Rc<PanelCatalog<K>>,
    options: WorkspaceOptions,
) -> PanelWorkspace<K> {
    let initial_viewport = current_viewport();
    let default_snapshot =
        Snapshot::from_defaults(defaults(), options.default_mode, initial_viewport);
    let catalog = use_hook(catalog);
    let store = use_hook(move || Rc::new(LocalStorageLayoutStore::new(storage_key)));
    let snapshot = use_signal({
        let catalog = catalog.clone();
        let store = store.clone();
        let defaults = default_snapshot.clone();
        move || restore_or_default(storage_key, &store, defaults, &catalog)
    });
    let scratch = use_hook({
        let panel_count = catalog.len();
        move || {
            Rc::new(RefCell::new(ProjectionBuffer::with_panel_capacity(
                panel_count,
            )))
        }
    });

    let workspace = PanelWorkspace {
        storage_key,
        snapshot,
        catalog,
        scratch,
        store,
        save_policy: SavePolicy::OnSettle,
        fill_order: options.fill_order,
        snap: options.snap,
        defaults,
        default_mode: options.default_mode,
        on_refused: None,
        toasts: None,
    };
    let animating = snapshot
        .read()
        .tile_drag
        .is_some_and(|tile| tile.animating());
    use_tile_drag_frames(animating, workspace_event_handler(&workspace));
    workspace
}

/// Follow browser viewport changes, scaling floating panels with the window.
pub fn mount_viewport_observer<K: PanelKind>(workspace: &PanelWorkspace<K>) {
    let emit = workspace_event_handler(workspace);
    let _status = observe_viewport(EventHandler::new(move |size: Viewport| {
        emit.call(WorkspaceEvent::ViewportChanged {
            size,
            policy: ResizePolicy::ScaleFloating,
        });
    }));
}

/// Project the current snapshot into caller-owned scratch for one render pass.
pub fn project_workspace<'frame, K: PanelKind>(
    workspace: &PanelWorkspace<K>,
    snapshot: &Snapshot<K>,
    scratch: &'frame mut ProjectionBuffer<K>,
) -> ProjectedFrame<'frame, K> {
    let surface = surface_profile(snapshot.viewport.width);
    let chrome = ChromeProjectionInput::full(ChromeMetrics::WEB);
    let tile = TileLayoutMetrics::from_tile_metrics(TileMetrics::WEB, surface)
        .with_fill_order(workspace.fill_order);

    project_into(
        ProjectionInput {
            snapshot,
            surface,
            chrome: &chrome,
            clamp: &Clamp::WEB,
            tile: &tile,
        },
        scratch,
    )
}

/// CSS class for the workspace area, reflecting mode and maximized panels.
pub fn workspace_area_class<K: PanelKind>(frame: &ProjectedFrame<'_, K>) -> &'static str {
    if frame
        .panels
        .iter()
        .any(|panel| matches!(panel.placement, Placement::Maximized))
    {
        "ws maxed"
    } else if frame.mode == Mode::Tiling {
        "ws tiling"
    } else {
        "ws floating"
    }
}

/// Paint one projected panel: shell, chrome with traffic lights, body, grip.
///
/// Hosts keep their own loop over `frame.panels` (they differ in keep-alive
/// slots, per-view chrome, and wheel routing) but not this composition.
pub fn panel_element<K: PanelKind>(
    panel: panel_kit_core::frame::PanelProjection<K>,
    meta: &panel_kit_core::PanelMeta<K>,
    emit: EventHandler<WorkspaceEvent<K>>,
    body: Element,
    header_actions: Option<Element>,
) -> Element {
    let class = format!("panel-{}", meta.slug);
    let chrome = crate::widgets::panel::panel_chrome_with_events(
        panel,
        meta,
        emit,
        Some(crate::widgets::panel::traffic_lights(panel, emit)),
        header_actions,
    );

    crate::widgets::panel::panel_shell_with_events(
        panel,
        Some(&class),
        rsx! {
            {chrome}
            {crate::widgets::panel::panel_body(body)}
            {crate::widgets::panel::resize_grip(panel, emit)}
        },
        emit,
    )
}

/// Mutate the snapshot through a persistence-aware write.
pub fn mutate_snapshot<K: PanelKind>(
    workspace: &PanelWorkspace<K>,
    mutate: impl FnOnce(&mut Snapshot<K>),
) {
    let mut snapshot_signal = workspace.snapshot;
    let mut snapshot = snapshot_signal.write();
    mutate(&mut snapshot);
    if let Err(error) = persist_snapshot(&*workspace.store, &snapshot, &workspace.catalog) {
        log_layout_error("save layout", workspace.storage_key, &error);
    }
}

/// Restore the shipped default layout, discarding the saved one.
pub fn reset_workspace<K: PanelKind>(workspace: &PanelWorkspace<K>) {
    let viewport = workspace.snapshot.peek().viewport;
    let fresh = Snapshot::from_defaults((workspace.defaults)(), workspace.default_mode, viewport);
    let mut snapshot_signal = workspace.snapshot;
    snapshot_signal.set(fresh);
    let snapshot = snapshot_signal.write();
    if let Err(error) = persist_snapshot(&*workspace.store, &snapshot, &workspace.catalog) {
        log_layout_error("save layout", workspace.storage_key, &error);
    }
}

/// Event handler that reduces into one workspace and applies the save policy.
pub fn workspace_event_handler<K: PanelKind>(
    workspace: &PanelWorkspace<K>,
) -> EventHandler<WorkspaceEvent<K>> {
    let workspace = workspace.clone();
    EventHandler::new(move |event| {
        reduce_workspace_event(&workspace, event);
    })
}

/// Reduce root keyboard events after app handlers decline first refusal.
///
/// Presses that originate inside a text-editing control never reach the
/// shell: the workspace has no claim on keys typed into a field, and a
/// refusal toast would fire on every Enter pressed in one.
pub fn handle_key<K: PanelKind>(workspace: &PanelWorkspace<K>, event: &KeyboardEvent) {
    if crate::input::key_originates_in_editor(event) || crate::input::is_editing() {
        return;
    }
    let focus = if crate::input::is_editing() {
        FocusContext::TextInput
    } else if let Some(key) = workspace.snapshot.read().focused {
        FocusContext::Panel(key)
    } else {
        FocusContext::Workspace
    };

    let Some(workspace_event) = keyboard_event(event, focus) else {
        return;
    };
    if reduce_workspace_event(workspace, workspace_event) {
        event.prevent_default();
    }
}

/// Reduce in-flight workspace pointer motion. A held or lifted tile drag
/// resolves its swap target against the painted frame.
pub fn handle_pointer_move<K: PanelKind>(
    workspace: &PanelWorkspace<K>,
    event: &DioxusPointerEvent,
) {
    let workspace_event = {
        let snapshot = workspace.snapshot.read();
        if snapshot.tile_drag.is_some_and(|tile| tile.tracks_pointer()) {
            let mut scratch = workspace.scratch.borrow_mut();
            let frame = project_workspace(workspace, &snapshot, &mut scratch);
            tile_drag_pointer_event(&frame, event)
        } else if snapshot.drag.is_some() {
            pointer_event(
                HitTarget::Workspace,
                event,
                PointerEventKind::Drag(PointerButton::Primary),
            )
        } else {
            pointer_event(HitTarget::Workspace, event, PointerEventKind::Moved)
        }
    };
    reduce_workspace_event(workspace, workspace_event);
}

/// Settle root pointer gestures and persist the settled layout.
pub fn handle_pointer_up<K: PanelKind>(workspace: &PanelWorkspace<K>, event: &DioxusPointerEvent) {
    settle_pointer(
        workspace,
        event,
        PointerEventKind::Up(PointerButton::Primary),
    );
}

/// Abandon a pointer gesture the browser cancelled: a lifted tile flies home.
pub fn handle_pointer_cancel<K: PanelKind>(
    workspace: &PanelWorkspace<K>,
    event: &DioxusPointerEvent,
) {
    settle_pointer(workspace, event, PointerEventKind::Cancel);
}

fn settle_pointer<K: PanelKind>(
    workspace: &PanelWorkspace<K>,
    event: &DioxusPointerEvent,
    kind: PointerEventKind,
) {
    release_pointer(event);
    let changed =
        reduce_workspace_event(workspace, pointer_event(HitTarget::Workspace, event, kind));
    if changed {
        clear_selection();
    }
}

/// Reduce wheel input after native panel-body scroll gets first refusal.
pub fn handle_wheel<K: PanelKind>(workspace: &PanelWorkspace<K>, event: &WheelEvent) {
    if reduce_workspace_event(workspace, wheel_event(event)) {
        event.prevent_default();
    }
}

/// Apply one reducer event and the workspace's persistence policy.
pub fn reduce_workspace_event<K: PanelKind>(
    workspace: &PanelWorkspace<K>,
    event: WorkspaceEvent<K>,
) -> bool {
    let (changed, refusal) = {
        let mut snapshot_signal = workspace.snapshot;
        let mut snapshot = snapshot_signal.write();
        let context = ReduceContext {
            surface: surface_profile(snapshot.viewport.width),
            clamp: &Clamp::WEB,
            command_step: CommandStep::WEB,
            tile: &TileMetrics::WEB,
            snap: workspace.snap,
        };
        let reduction = reduce(&mut snapshot, event, context);
        let changed = reduction.changed;
        let decision = workspace.save_policy.decide(&reduction);

        if let Err(error) =
            apply_save_decision(decision, &*workspace.store, &snapshot, &workspace.catalog)
        {
            log_layout_error("save layout", workspace.storage_key, &error);
        }

        (changed, reduction.refused)
    };

    // Borrow is dropped above: the viewport observer handles this resize
    // by reducing into the same workspace, and a held write guard panics
    // it (AlreadyBorrowed).
    if changed {
        if let Some(window) = web_sys::window() {
            let _ = window.dispatch_event(&web_sys::Event::new("resize").unwrap());
        }
    }

    if let Some(refusal) = refusal {
        surface_refusal(refusal, workspace.toasts, workspace.on_refused);
    }

    changed
}

/// Send a refusal where the host asked for it: its toast queue and/or its
/// callback, else the console.
fn surface_refusal(
    refusal: Refusal,
    toasts: Option<Toasts>,
    on_refused: Option<EventHandler<Refusal>>,
) {
    if toasts.is_none() && on_refused.is_none() {
        log_refusal(&refusal);
        return;
    }
    if let Some(toasts) = toasts {
        toasts.push(refusal_toast(&refusal));
    }
    if let Some(handler) = on_refused {
        handler.call(refusal);
    }
}

fn log_refusal(refusal: &Refusal) {
    let message = format!("panel-kit refused input: {}", refusal.message);

    #[cfg(target_arch = "wasm32")]
    web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&message));

    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
}

fn current_viewport() -> Viewport {
    let (width, height) = viewport_size();
    Viewport {
        width,
        height,
        units: Units::CssPx,
    }
}

fn restore_or_default<K: PanelKind>(
    storage_key: &str,
    store: &LocalStorageLayoutStore,
    defaults: Snapshot<K>,
    catalog: &PanelCatalog<K>,
) -> Snapshot<K> {
    let context = RestoreContext {
        units: Units::CssPx,
        viewport: (defaults.viewport.width, defaults.viewport.height),
    };

    match restore_snapshot(store, defaults.clone(), catalog, context) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            log_layout_error("restore layout", storage_key, &error);
            defaults
        }
    }
}

fn log_layout_error(action: &str, storage_key: &str, error: &LayoutError) {
    let message = format!("panel-kit {action} failed for storage key `{storage_key}`: {error}");

    #[cfg(target_arch = "wasm32")]
    web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&message));

    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use panel_kit_core::reducer::RefusalReason;

    use super::*;
    use crate::widgets::toast::{use_toasts, Toaster};

    #[derive(Clone, Copy, PartialEq)]
    enum Route {
        ToastsOnly,
        HandlerOnly,
        Both,
    }

    #[component]
    fn Probe(route: Route, calls: Rc<Cell<u32>>) -> Element {
        let toasts = use_toasts();
        use_hook(|| {
            let counted = calls.clone();
            let handler = EventHandler::new(move |_: Refusal| counted.set(counted.get() + 1));
            let refusal = Refusal {
                reason: RefusalReason::ControlAbsent,
                message: "no window drag on a compact surface".to_string(),
            };
            match route {
                Route::ToastsOnly => surface_refusal(refusal, Some(toasts), None),
                Route::HandlerOnly => surface_refusal(refusal, None, Some(handler)),
                Route::Both => surface_refusal(refusal, Some(toasts), Some(handler)),
            }
        });
        rsx! { Toaster { toasts } }
    }

    /// The rendered toaster and how often the host callback ran.
    fn run(route: Route) -> (String, u32) {
        let calls = Rc::new(Cell::new(0));
        let mut dom = VirtualDom::new_with_props(
            Probe,
            ProbeProps {
                route,
                calls: calls.clone(),
            },
        );
        dom.rebuild_in_place();
        (dioxus_ssr::render(&dom), calls.get())
    }

    #[test]
    fn a_refusal_with_a_toast_queue_becomes_an_error_toast() {
        let (html, calls) = run(Route::ToastsOnly);
        assert!(html.contains(r#"role="alert""#), "{html}");
        assert!(html.contains("Window control unavailable"), "{html}");
        assert!(html.contains("no window drag on a compact surface"), "{html}");
        assert!(html.contains("reason: control_absent"), "{html}");
        assert_eq!(calls, 0);
    }

    #[test]
    fn a_refusal_with_only_a_callback_reaches_the_callback_alone() {
        let (html, calls) = run(Route::HandlerOnly);
        assert!(!html.contains("data-toast-id"), "{html}");
        assert_eq!(calls, 1);
    }

    #[test]
    fn a_refusal_with_both_reaches_both() {
        let (html, calls) = run(Route::Both);
        assert!(html.contains("Window control unavailable"), "{html}");
        assert_eq!(calls, 1);
    }
}
