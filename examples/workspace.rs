//! Spec-driven workspace canary — executable documentation for composable web parts.
//!
//! The workspace is authored in Nix and embedded as a build-time store path:
//! `include_str!(env!("PANEL_KIT_WORKSPACE_SPEC"))`. The example decodes,
//! validates, resolves, restores, reduces, projects, and paints without using
//! the controller API. It is intentionally broad: the Nix specs compiled by the
//! `checks.workspace-spec-web-wasm` lane exercise full chrome, standalone
//! one-panel surface mode, and every web widget painter.

use dioxus::events::PointerEvent as DioxusPointerEvent;
use dioxus::prelude::*;
use panel_kit::CSS;

use panel_kit::widgets::graph::{graph_svg, CSS as GRAPH_CSS};
use panel_kit::{canary as web_canary, spec_workspace};
use panel_kit_core::widgets::graph::{GraphLayout, GraphModel, GraphView};
use panel_kit_core::widgets::ContentSpec;
use panel_kit_graph_layout::solve_2d;

#[path = "support/canary_content.rs"]
#[allow(dead_code)]
mod canary_content;

const SPEC_JSON: &str = include_str!(env!("PANEL_KIT_WORKSPACE_SPEC"));

const DEMO_CSS: &str = "
.topbar button { background: var(--color-background); color: var(--color-text); border: 1px solid var(--color-border);
  border-radius: 3px; padding: .15rem .5rem; font-size: .72rem; cursor: pointer; }
.topbar button:hover { border-color: var(--color-text); }
.topbar .coverage { color: var(--color-text-muted); font-size: .68rem; }
.pk-custom-card { display: grid; gap: .35rem; align-content: start; height: 100%; }
.pk-custom-card h2 { margin: 0; font-size: .85rem; letter-spacing: .08em; text-transform: uppercase; }
.pk-custom-card p { margin: 0; color: var(--color-text-muted); }
.pk-editor { width: 100%; min-height: 10rem; height: 75%; background: var(--color-background); color: var(--color-text);
  border: 1px solid var(--color-border); border-radius: 3px; font-family: var(--mono);
  font-size: .78rem; padding: .4rem; resize: none; }
.spec-list { margin: .25rem 0; padding-left: 1.1rem; }
.spec-list li { color: var(--color-text-muted); }
.too-small { display: grid; place-items: center; height: 100%; color: var(--color-warning); }
";

fn main() {
    dioxus::launch(App);
}

/// The canary graph and its positions under the spec's layout, solved once.
fn canary_graph(layout: GraphLayout) -> (GraphModel, Vec<[f32; 2]>) {
    let model = canary_content::canary_graph();
    let positions = solve_2d(&model, &layout);
    (model, positions)
}

/// The host seam: the canary's own graph through the SVG painter, every other
/// binding through the library's fixed canary content.
fn bind(graph: &(GraphModel, Vec<[f32; 2]>), id: &str, content: &ContentSpec) -> Element {
    if id != "canary.graph" {
        return web_canary::canary_content(id, content);
    }
    let (model, positions) = graph;
    graph_svg(
        GraphView {
            nodes: &model.nodes,
            edges: &model.edges,
        },
        positions,
        None,
        EventHandler::new(|_: String| {}),
    )
}

#[component]
fn App() -> Element {
    let workspace = spec_workspace::use_spec_workspace(SPEC_JSON);
    spec_workspace::mount_viewport_observer(&workspace);
    let emit = spec_workspace::workspace_event_handler(&workspace);
    let header_clicks = use_signal(|| 0_u32);
    let snap_policy = (workspace.snap)();
    let mut move_snap = workspace.snap;
    let mut resize_snap = workspace.snap;

    let snapshot = workspace.snapshot.read();
    let mut scratch = workspace.scratch.borrow_mut();
    let frame = spec_workspace::project_workspace(&workspace, &snapshot, &mut scratch);
    let root_class = panel_kit::widgets::root::root_class(&frame);
    let workspace_class = spec_workspace::workspace_area_class(&frame);
    let workspace_style = frame
        .tile_grid
        .map(panel_kit::widgets::root::tile_grid_style)
        .unwrap_or_default();
    let mode = web_canary::mode_label(frame.mode);
    let surface = web_canary::surface_label(frame.surface.class);
    let kinds = web_canary::content_kinds(&workspace.resolved);
    let graph = use_hook(|| {
        canary_graph(
            workspace
                .resolved
                .panels
                .iter()
                .find_map(|panel| match &panel.content {
                    ContentSpec::External { layout, .. } => Some(layout.clone()),
                    _ => None,
                })
                .unwrap_or_default(),
        )
    });

    let pointer_move_workspace = workspace.clone();
    let pointer_up_workspace = workspace.clone();
    let pointer_cancel_workspace = workspace.clone();
    let key_workspace = workspace.clone();
    let wheel_workspace = workspace.clone();
    let header_reset_workspace = workspace.clone();
    let dock_reset_workspace = workspace.clone();

    rsx! {
        style { {CSS} }
        style { {DEMO_CSS} }
        style { {GRAPH_CSS} }
        div {
            class: "{root_class}",
            tabindex: "0",
            onpointermove: move |event: DioxusPointerEvent| {
                spec_workspace::handle_pointer_move(&pointer_move_workspace, &event)
            },
            onpointerup: move |event: DioxusPointerEvent| {
                spec_workspace::handle_pointer_up(&pointer_up_workspace, &event)
            },
            onpointercancel: move |event: DioxusPointerEvent| {
                spec_workspace::handle_pointer_cancel(&pointer_cancel_workspace, &event)
            },
            onkeydown: move |event| spec_workspace::handle_key(&key_workspace, &event),
            header { class: "topbar",
                h1 { "panel-kit WorkspaceSpec web canary" }
                span { class: "hint",
                    "spec: {workspace.resolved.id} · mode: {mode} · surface: {surface} · panels: {workspace.resolved.panels.len()}"
                }
                span { class: "coverage", "content: {kinds}" }
                button {
                    onclick: move |_| spec_workspace::reset_workspace(&header_reset_workspace),
                    "reset authored layout"
                }
            }
            div {
                class: "{workspace_class}",
                style: "{workspace_style}",
                onwheel: move |event| spec_workspace::handle_wheel(&wheel_workspace, &event),
                {web_canary::workspace_contents(&frame, &workspace.resolved, emit, header_clicks, &|id: &str, content: &ContentSpec| bind(&graph, id, content))}
            }
            if workspace.resolved.chrome.dock {
                {panel_kit::widgets::dock::dock(
                    frame.dock,
                    &workspace.resolved.catalog,
                    emit,
                    Some(rsx! {
                        div {
                            class: "snap-toggle",
                            role: "group",
                            aria_label: "Pointer snap policy",
                            button {
                                r#type: "button",
                                class: if snap_policy.move_ { "on" } else { "off" },
                                aria_pressed: snap_policy.move_,
                                title: "Toggle move snapping",
                                onclick: move |_| {
                                    move_snap.with_mut(|policy| policy.move_ = !policy.move_);
                                },
                                span { class: "snap-toggle-glyph", aria_hidden: "true",
                                    if snap_policy.move_ { "●" } else { "○" }
                                }
                                " move"
                            }
                            button {
                                r#type: "button",
                                class: if snap_policy.resize { "on" } else { "off" },
                                aria_pressed: snap_policy.resize,
                                title: "Toggle resize snapping",
                                onclick: move |_| {
                                    resize_snap.with_mut(|policy| policy.resize = !policy.resize);
                                },
                                span { class: "snap-toggle-glyph", aria_hidden: "true",
                                    if snap_policy.resize { "●" } else { "○" }
                                }
                                " resize"
                            }
                            button {
                                r#type: "button",
                                class: "reset",
                                title: "Clear saved layout and restore authored geometry",
                                onclick: move |_| {
                                    spec_workspace::reset_workspace(&dock_reset_workspace);
                                },
                                "reset layout"
                            }
                        }
                    }),
                )}
            }
        }
    }
}
