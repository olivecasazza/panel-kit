#[path = "support/web_native_fidelity.rs"]
mod web_native_fidelity;
#[path = "support/web_part_fixtures.rs"]
mod web_part_fixtures;

use dioxus::prelude::*;
use panel_kit_core::frame::{
    DockProjection, Placement, RowHeights, TileGridProjection, MAX_TILE_ROWS,
};
use panel_kit_core::panel::PanelCatalog;
use panel_kit_core::reducer::{HitTarget, PanelPart, WheelDisposition, WorkspaceEvent};
use panel_kit_core::widgets::data_table::ColumnKind;
use panel_kit_core::widgets::table::{
    ColumnWidth, TableCell, TableColumn, TableRow, TableView, TextAlign,
};
use panel_kit_core::{
    FocusContext, Key, KeyChord, PointerButton, PointerEvent, PointerEventKind, Region,
    SurfaceCapabilities, SurfaceClass,
};
use web_part_fixtures::{nodes_meta, noop_workspace_event_handler, projected_panel, ProbePanel};

#[component]
fn StandaloneSurfaceProbe() -> Element {
    let panel = projected_panel(Placement::Floating, false);

    panel_kit::widgets::panel::panel_surface(
        panel,
        Some("panel-nodes"),
        rsx! { article { class: "body-probe", "body only" } },
    )
}

#[test]
fn standalone_surface_has_no_implicit_chrome() {
    let html = dioxus_ssr::render_element(rsx! { StandaloneSurfaceProbe {} });

    assert!(html.contains("class=\"panel panel-nodes\""), "{html}");
    assert!(html.contains("class=\"panel-body\""), "{html}");
    assert!(html.contains("overflow:auto"), "{html}");
    assert!(html.contains("body only"), "{html}");
    assert!(
        !html.contains("panel-head"),
        "surface mounted implicit chrome: {html}"
    );
    assert!(
        !html.contains("lights"),
        "surface mounted implicit traffic lights: {html}"
    );
    assert!(
        !html.contains("dock"),
        "surface mounted implicit dock: {html}"
    );
}

#[component]
fn ChromeProbe() -> Element {
    let panel = projected_panel(Placement::Floating, true);
    let meta = nodes_meta();

    rsx! {
        div { class: "chrome-probe",
            {panel_kit::widgets::panel::panel_shell(panel, Some("panel-nodes"), rsx! {
                {panel_kit::widgets::panel::panel_chrome_with_events(
                    panel,
                    &meta,
                    noop_workspace_event_handler(),
                    Some(panel_kit::widgets::panel::traffic_lights(panel, noop_workspace_event_handler())),
                    Some(rsx! { button { r#type: "button", class: "app-action", "refresh" } }),
                )}
                {panel_kit::widgets::panel::panel_body(rsx! { div { "scrollable" } })}
                {panel_kit::widgets::panel::resize_grip(panel, noop_workspace_event_handler())}
            })}
        }
    }
}

#[test]
fn web_panel_preserves_focus_aria_and_overflow() {
    let html = dioxus_ssr::render_element(rsx! { ChromeProbe {} });

    web_native_fidelity::assert_controller_era_panel_semantics(&html);
}

#[component]
fn SiblingChromeProbe() -> Element {
    let panel = projected_panel(Placement::Floating, true);
    let meta = nodes_meta();

    rsx! {
        div { class: "chrome-probe",
            {panel_kit::widgets::panel::panel_surface(panel, Some("panel-nodes"), rsx! { div { "scrollable" } })}
            {panel_kit::widgets::panel::panel_chrome(
                panel,
                &meta,
                Some(rsx! { button { r#type: "button", class: "app-action", "refresh" } }),
            )}
            {panel_kit::widgets::panel::traffic_lights(panel, noop_workspace_event_handler())}
            {panel_kit::widgets::panel::resize_grip(panel, noop_workspace_event_handler())}
        }
    }
}

#[test]
fn sibling_panel_parts_do_not_match_controller_era_hierarchy() {
    let html = dioxus_ssr::render_element(rsx! { SiblingChromeProbe {} });
    let fidelity_result = std::panic::catch_unwind(|| {
        web_native_fidelity::assert_controller_era_panel_semantics(&html);
    });

    assert!(
        fidelity_result.is_err(),
        "sibling-only composition must not satisfy panel hierarchy fidelity: {html}"
    );
}

#[test]
fn web_and_tui_use_same_tile_grid_projection() {
    let grid = TileGridProjection {
        columns: 3,
        rows: 2,
        track_w: 120.0,
        row_heights: RowHeights({
            // Row tracks are emitted one per row, so a row may differ from
            // its neighbours. Row 1 is deliberately short: `repeat(N, h)`
            // could not express this.
            let mut heights = [90.0; MAX_TILE_ROWS];
            heights[1] = 30.0;
            heights
        }),
        gap: 8.0,
        padding: 12.0,
    };
    let style = panel_kit::widgets::root::tile_grid_style(grid);

    assert_eq!(
        style,
        "grid-template-columns:repeat(3, 120px);grid-template-rows:90px 30px;gap:8px;padding:12px;"
    );

    let tiled = projected_panel(
        Placement::Tiled {
            column: 1,
            row: 2,
            column_span: 2,
            row_span: 3,
        },
        false,
    );
    assert_eq!(
        panel_kit::widgets::panel::panel_style(tiled),
        "grid-column:2 / span 2;grid-row:3 / span 3;"
    );
}

#[test]
fn tile_drag_tiles_keep_their_grid_slot_and_move_by_transform() {
    use panel_kit_core::tile_drag::TileRole;
    let slot = Placement::Tiled {
        column: 0,
        row: 0,
        column_span: 1,
        row_span: 1,
    };

    let mut lifted = projected_panel(slot, false);
    lifted.tile_role = TileRole::Lifted;
    lifted.lift = 1.0;
    lifted.region.x += 37.0;
    lifted.region.y += 21.0;
    let style = panel_kit::widgets::panel::panel_style(lifted);
    assert!(
        style.starts_with("grid-column:1 / span 1;grid-row:1 / span 1;"),
        "{style}"
    );
    assert!(
        style.contains("transform:translate(37px, 21px) scale(1.03);"),
        "{style}"
    );
    assert!(style.contains("opacity:0.88;"), "{style}");
    assert!(panel_kit::widgets::panel_layout::panel_class(lifted, None).contains("tile-lifted"));

    let mut displaced = projected_panel(slot, false);
    displaced.region = Region::new(400.0, 24.0, 640.0, 180.0);
    let style = panel_kit::widgets::panel::panel_style(displaced);
    assert!(style.contains("width:640px;height:180px;"), "{style}");
    assert!(
        style.contains("transform:translate(384px, 0px) scale(1);"),
        "{style}"
    );
}

#[component]
fn DockOnlyProbe() -> Element {
    let catalog = PanelCatalog::try_new(vec![nodes_meta()]).expect("valid catalog");
    let items = [DockProjection {
        source_index: 0,
        key: ProbePanel::Nodes,
        region: Region {
            x: 0.0,
            y: 0.0,
            w: 120.0,
            h: 30.0,
        },
    }];

    panel_kit::widgets::dock::dock(
        &items,
        &catalog,
        noop_workspace_event_handler(),
        Some(rsx! { button { class: "snap-extra", "snap policy" } }),
    )
}

#[test]
fn dock_renders_as_replace_only_part() {
    let html = dioxus_ssr::render_element(rsx! { DockOnlyProbe {} });

    assert!(html.contains("class=\"dock\""), "{html}");
    assert!(html.contains("aria-label=\"Restore Nodes\""), "{html}");
    assert!(html.contains("Nodes"), "{html}");
    assert!(html.contains("class=\"dock-extras\""), "{html}");
    assert!(html.contains("class=\"snap-extra\""), "{html}");
    assert!(
        !html.contains("panel-body"),
        "dock mounted a panel surface: {html}"
    );
    assert!(
        !html.contains("panel-head"),
        "dock mounted panel chrome: {html}"
    );
}

#[component]
fn InteractiveTableProbe() -> Element {
    let columns = [TableColumn {
        key: "policy".into(),
        title: "Policy".into(),
        width: ColumnWidth::Flex { weight: 1 },
        align: TextAlign::Left,
        kind: ColumnKind::Text,
    }];
    let rows = [TableRow {
        id: "r1".into(),
        tags: Vec::new(),
        cells: vec![TableCell::Text(
            "a long policy value preserved in the tooltip".into(),
        )],
    }];

    rsx! {
        {{
            let shown: Vec<&TableRow> = rows.iter().collect();
            panel_kit::widgets::table::table("filled", TableView { columns: &columns, rows: &shown }, None)
        }}
        {{
            panel_kit::widgets::table::table("empty", TableView { columns: &columns, rows: &[] }, None)
        }}
    }
}

#[test]
fn table_paints_through_the_one_component_with_its_toolbar_and_empty_state() {
    let html = dioxus_ssr::render_element(rsx! { InteractiveTableProbe {} });

    // A model table is painted by the data-table component: same toolbar, same
    // grid, so a spec-authored table cannot drift from a host-built one.
    assert!(html.contains("class=\"pk-widget pk-dt\""), "{html}");
    assert!(html.contains("pk-dt-bar"), "{html}");
    assert!(html.contains("aria-label=\"filter rows\""), "{html}");
    assert!(html.contains("role=\"grid\""), "{html}");
    assert!(
        html.contains("title=\"a long policy value preserved in the tooltip\""),
        "{html}"
    );
    // The empty state names the caller's message when the model has no rows.
    assert!(html.contains("class=\"pk-dt-empty\""), "{html}");
    assert!(html.contains("no rows"), "{html}");
}

/// Two panels over the same columns are two tables: their ids must differ, or
/// the browser finds one grid for both and a row id repeats on the page.
#[test]
fn tables_over_the_same_columns_get_the_ids_they_are_named_by() {
    let html = dioxus_ssr::render_element(rsx! { InteractiveTableProbe {} });
    for name in ["filled", "empty"] {
        assert_eq!(
            html.matches(&format!("id=\"pk-table-{name}\"")).count(),
            1,
            "{name}: {html}"
        );
    }
    assert!(html.contains("id=\"pk-table-filled-r1\""), "{html}");
}

/// A column's declared alignment is painted whatever its kind: numbers are
/// right-aligned when the spec says so, not otherwise.
#[test]
fn a_columns_declared_alignment_is_painted_whatever_its_kind() {
    let paint = |kind, align| {
        let columns = [TableColumn {
            key: "count".into(),
            title: "Count".into(),
            width: ColumnWidth::Flex { weight: 1 },
            align,
            kind,
        }];
        let rows = [TableRow {
            id: "r1".into(),
            tags: Vec::new(),
            cells: vec![TableCell::Text("1.5".into())],
        }];
        let shown: Vec<&TableRow> = rows.iter().collect();
        dioxus_ssr::render_element(rsx! {
            {panel_kit::widgets::table::table("kinds", TableView { columns: &columns, rows: &shown }, None)}
        })
    };
    let declared_left = paint(ColumnKind::Number, TextAlign::Left);
    assert!(
        declared_left.contains("pk-dt-align-left") && !declared_left.contains("pk-dt-align-right")
    );
    let declared_right = paint(ColumnKind::Number, TextAlign::Right);
    assert!(
        declared_right.contains("pk-dt-align-right")
            && !declared_right.contains("pk-dt-align-left")
    );
}

/// Two panels over the same columns, painted through `content_view`.
#[component]
fn OwnedTablesProbe() -> Element {
    let columns = [TableColumn {
        key: "policy".into(),
        title: "Policy".into(),
        width: ColumnWidth::Flex { weight: 1 },
        align: TextAlign::Left,
        kind: ColumnKind::Text,
    }];
    let rows = [TableRow {
        id: "r1".into(),
        tags: Vec::new(),
        cells: vec![TableCell::Text("p".into())],
    }];
    let shown: Vec<&TableRow> = rows.iter().collect();
    let noop = EventHandler::new(|_: panel_kit_core::badge::BadgeAction| {});
    let table = |binding| panel_kit_core::widgets::ContentView::Table {
        binding,
        view: TableView {
            columns: &columns,
            rows: &shown,
        },
    };
    rsx! {
        {panel_kit::widgets::content_view(table("panel-a"), 0, noop)}
        {panel_kit::widgets::content_view(table("panel-b"), 0, noop)}
    }
}

#[test]
fn content_view_names_each_table_by_the_panel_that_owns_it() {
    let html = dioxus_ssr::render_element(rsx! { OwnedTablesProbe {} });
    for owner in ["panel-a", "panel-b"] {
        assert_eq!(
            html.matches(&format!("id=\"pk-table-{owner}\"")).count(),
            1,
            "{owner}: {html}"
        );
        assert!(
            html.contains(&format!("id=\"pk-table-{owner}-r1\"")),
            "{owner}: {html}"
        );
    }
}

#[test]
fn input_adapter_translates_events_and_preserves_wheel_precedence() {
    let key = panel_kit::input::key_event_from_parts(
        KeyChord {
            key: Key::Char('m'),
            shift: false,
            alt: false,
            ctrl: false,
            meta: true,
        },
        FocusContext::Panel(ProbePanel::Nodes),
    );
    assert_eq!(
        key,
        WorkspaceEvent::Key {
            chord: KeyChord {
                key: Key::Char('m'),
                shift: false,
                alt: false,
                ctrl: false,
                meta: true
            },
            focus: FocusContext::Panel(ProbePanel::Nodes)
        }
    );

    let pointer = panel_kit::input::pointer_event_from_parts(
        HitTarget::Panel {
            key: ProbePanel::Nodes,
            part: PanelPart::Header,
        },
        PointerEvent {
            kind: PointerEventKind::Down(PointerButton::Primary),
            x: 7.0,
            y: 9.0,
        },
    );
    assert_eq!(
        pointer,
        WorkspaceEvent::Pointer {
            target: HitTarget::Panel {
                key: ProbePanel::Nodes,
                part: PanelPart::Header
            },
            event: PointerEvent {
                kind: PointerEventKind::Down(PointerButton::Primary),
                x: 7.0,
                y: 9.0
            }
        }
    );

    assert_eq!(
        panel_kit::input::wheel_event_from_parts::<ProbePanel>(12.0, true),
        WorkspaceEvent::Wheel {
            delta_y: 12.0,
            disposition: WheelDisposition::ContentConsumed
        }
    );
    assert_eq!(
        panel_kit::input::wheel_event_from_parts::<ProbePanel>(12.0, false),
        WorkspaceEvent::Wheel {
            delta_y: 12.0,
            disposition: WheelDisposition::BubbleToWorkspace
        }
    );
}

#[test]
fn surface_adapter_classifies_browser_viewports() {
    let profile = panel_kit::surface::surface_profile(900.0);
    assert_eq!(profile.class, SurfaceClass::Tablet);
    assert_eq!(
        profile.caps,
        SurfaceCapabilities {
            coarse_pointer: false,
            hover: true,
            keyboard: true
        }
    );

    assert_eq!(
        panel_kit::surface::viewport_from_size(640.0, 480.0)
            .unwrap()
            .width,
        640.0
    );
    assert!(panel_kit::surface::viewport_from_size(f64::NAN, 480.0).is_none());
}

#[test]
fn surface_registration_status_reports_failures() {
    let status = panel_kit::surface::ViewportObserverStatus {
        resize_observer: panel_kit::surface::ViewportObserverState::Registered,
        window_resize_listener: panel_kit::surface::ViewportObserverState::Failed("denied".into()),
    };

    assert!(!status.is_fully_registered());
}

#[component]
fn ButtonProbe() -> Element {
    use panel_kit::widgets::Button;
    rsx! {
        Button { on_press: |_| {}, "plain" }
        Button { pressed: true, title: "latched", "data-probe": "on", on_press: |_| {}, "on" }
        Button { pressed: false, compact: true, disabled: true, on_press: |_| {}, "off" }
    }
}
