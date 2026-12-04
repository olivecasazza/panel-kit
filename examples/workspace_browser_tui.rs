//! Browser canary for the ratatui renderer.
//!
//! Run through the Nix check lane so the authoritative workspace spec is passed
//! as a build-time store path:
//!
//! ```sh
//! nix build .#checks.$(nix eval --raw --impure --expr builtins.currentSystem).workspace-spec-browser-tui-wasm
//! ```
//!
//! This is intentionally comprehensive rather than cute: it exercises the same
//! nine-panel workspace spec as the terminal example through a browser-hosted
//! ratatui loop, including keyboard window management, V2 localStorage
//! persistence, wheel scrolling, badges, spinner, theming, charts, and the
//! ASCII glyph override used by Ratzilla's WebGL font atlas.

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!(
        "workspace_browser_tui is a wasm/Ratzilla example. Run it with trunk or the \
         checks.workspace-spec-browser-tui-wasm flake lane."
    );
}

#[cfg(target_arch = "wasm32")]
#[path = "support/workspace_canary.rs"]
mod workspace_canary;

#[cfg(target_arch = "wasm32")]
mod browser {
    mod body {
        use panel_kit_core::badge::BadgeSpec;
        use panel_kit_core::{Mode, SpecPanelId, SurfaceProfile};
        use panel_kit_core::widgets::graph::{GraphModel, GraphView};
        use panel_kit_tui::charts::{boxplot, flame, forest, funnel, gauges, histogram, time_series};
        use panel_kit_tui::forms::FormHost;
        use panel_kit_tui::graph::graph;
        use panel_kit_tui::scroll::{self, PanelScroll};
        use panel_kit_tui::spinner::spinner;
        use panel_kit_tui::{badge, ResolvedTuiTheme, TerminalCharset};
        use ratatui::layout::Rect;
        use ratatui::style::Style;
        use ratatui::text::{Line, Span};
        use ratatui::widgets::Paragraph;

        use crate::workspace_canary::{
            adapter_estimates, capacity_items, dataset_funnel, node_rows, node_table_state, Metrics,
        };

        /// Borrowed drawing inputs shared by the browser-hosted panel body painters.
        pub(crate) struct BodyDrawContext<'a> {
            pub(crate) theme: ResolvedTuiTheme,
            pub(crate) surface: SurfaceProfile,
            pub(crate) mode: Mode,
            pub(crate) tick: u64,
            pub(crate) paper: bool,
            pub(crate) metrics: &'a Metrics,
            pub(crate) badges: &'a [BadgeSpec],
            pub(crate) badge_zones: &'a mut Vec<(Rect, usize)>,
            pub(crate) actions: &'a [String],
            pub(crate) panels: &'a mut PanelScroll<SpecPanelId>,
            pub(crate) theme_zone: &'a mut Rect,
            /// The Graph panel's model and its solved unit-square positions.
            pub(crate) graph: &'a (GraphModel, Vec<[f32; 2]>),
            pub(crate) charset: TerminalCharset,
            /// The Inputs panel's form, its focus state, and where it painted.
            pub(crate) inputs: &'a mut FormHost,
        }

        /// Draws the body content for a resolved canary panel id.
        pub(crate) fn draw_panel_body(
            frame: &mut ratatui::Frame,
            rect: Rect,
            key: SpecPanelId,
            stable_id: &str,
            context: &mut BodyDrawContext<'_>,
        ) {
            match stable_id {
                "Workspace" => draw_workspace_body(frame, rect, context),
                "Badges" => draw_badges_body(frame, rect, context),
                "Activity" => {
                    time_series(frame, rect, &context.theme, "ms", &context.metrics.series())
                }
                "Capacity" => gauges(frame, rect, &context.theme, &capacity_items()),
                "Flame" => flame(frame, rect, &context.theme, &context.metrics.flame()),
                "Graph" => {
                    let (model, positions) = context.graph;
                    let view = GraphView { nodes: &model.nodes, edges: &model.edges };
                    graph(frame, rect, &context.theme, view, positions, None);
                }
                "Distribution" => boxplot(frame, rect, &context.theme, &context.metrics.boxes()),
                "Frames" => histogram(
                    frame,
                    rect,
                    &context.theme,
                    &context.metrics.frame_histogram().binned(),
                    "ms",
                ),
                "Funnel" => funnel(
                    frame,
                    rect,
                    &context.theme,
                    &panel_kit_core::widgets::funnel::Funnel::new(&dataset_funnel()),
                ),
                "Estimates" => forest(frame, rect, &context.theme, &adapter_estimates().view(), "pass@1"),
                "Nodes" => draw_nodes_body(frame, rect, key, context),
                "Notes" => draw_notes_body(frame, rect, key, context),
                "Theme" => draw_theme_body(frame, rect, context),
                "Inputs" => context.inputs.draw(frame, rect, &context.theme, context.charset),
                _ => {}
            }
        }

        fn draw_workspace_body(
            frame: &mut ratatui::Frame,
            rect: Rect,
            context: &BodyDrawContext<'_>,
        ) {
            let mode = match context.mode {
                Mode::Floating => "floating",
                Mode::Tiling => "tiling",
            };
            frame.render_widget(
                Paragraph::new(vec![
                    Line::from(vec![Span::styled(
                        "panel-kit-tui backend canary",
                        Style::default().fg(context.theme.text),
                    )]),
                    Line::from(""),
                    Line::from("The same ratatui workspace renders in terminal and browser."),
                    Line::from(format!(
                        "Surface: {:?} · effective mode: {mode}",
                        context.surface.class
                    )),
                    Line::from("Persistence: schema V2 · Units::Cells · browser localStorage."),
                    Line::from(""),
                    Line::from("Mouse: drag headers/grip, click lights; wheel scrolls the panel"),
                    Line::from("under the pointer first, then the workspace at its content edge."),
                    Line::from(
                        "Keys: arrows move, Shift resizes, Alt fine-moves; m/f/t, Tab, Enter.",
                    ),
                    Line::from("Palette: p · restore: 1-9 · PgUp/PgDn scroll the focused panel."),
                ])
                .style(Style::default().fg(context.theme.text_muted)),
                rect,
            );
        }

        fn draw_badges_body(
            frame: &mut ratatui::Frame,
            rect: Rect,
            context: &mut BodyDrawContext<'_>,
        ) {
            for (row, (i, badge_spec)) in context.badges.iter().enumerate().enumerate() {
                if row as u16 >= rect.height.saturating_sub(4) {
                    break;
                }
                let width = badge::width(badge_spec).min(rect.width);
                let badge_rect = Rect::new(rect.x, rect.y + row as u16, width, 1);
                context.badge_zones.push((badge_rect, i));
                frame.render_widget(
                    Paragraph::new(Line::from(badge::spans(badge_spec, &context.theme))),
                    badge_rect,
                );
            }

            let log_y = rect.y + rect.height.saturating_sub(3);
            let recent: Vec<Line<'_>> = context
                .actions
                .iter()
                .rev()
                .take(3)
                .map(|action| {
                    Line::from(Span::styled(
                        action.as_str(),
                        Style::default().fg(context.theme.info),
                    ))
                })
                .collect();
            if log_y > rect.y {
                frame.render_widget(
                    Paragraph::new(recent),
                    Rect::new(rect.x, log_y, rect.width, 3.min(rect.height)),
                );
            }
        }

        fn draw_nodes_body(
            frame: &mut ratatui::Frame,
            rect: Rect,
            key: SpecPanelId,
            context: &mut BodyDrawContext<'_>,
        ) {
            let table_model = node_rows();
            panel_kit_tui::table::table(
                frame,
                rect,
                &context.theme,
                &key,
                context.panels,
                panel_kit_core::widgets::table::TableView {
                    columns: &table_model.columns,
                    rows: &table_model.rows.iter().collect::<Vec<_>>(),
                },
                &node_table_state(),
            );
        }

        /// Notes content long enough to overflow the panel body at the canary's
        /// default size, so panel-body scrolling is demonstrable.
        fn draw_notes_body(
            frame: &mut ratatui::Frame,
            rect: Rect,
            key: SpecPanelId,
            context: &mut BodyDrawContext<'_>,
        ) {
            let mut lines = vec![
                Line::from(Span::styled(
                    "docs-as-code canary",
                    Style::default().fg(context.theme.text),
                )),
                Line::from(""),
            ];
            for text in [
                "This example renders the ratatui workspace through a host-owned browser loop.",
                "It exercises workspace panels, traffic lights, drag math, restore hooks,",
                "badges, action routing, charts, gauges, spinner frames, theming, and scrollbars.",
                "The Nix WorkspaceSpec owns panel identity, geometry, chrome, theme,",
                "persistence, and glyph selection.",
                "When the browser example builds under Trunk, the public TUI parts stay web-capable.",
                "Keeping terminal and browser examples broad catches drift between core,",
                "Dioxus, and TUI renderers.",
                "The example is not a screenshot fixture: it is executable documentation.",
                "",
                "panel scrolling",
                "Wheel and PgUp/PgDn scroll the panel under the pointer first.",
                "Content consumes the gesture until its edge, then the gesture bubbles",
                "to the workspace, matching the web shell's overflow chaining.",
                "Shift+wheel scrolls sideways; the Nodes table scrolls row-wise",
                "under a sticky header.",
                "",
                "keys",
                "p · palette          m · minimize     f · float      t · tile",
                "Tab · cycle focus    1-9 · restore    arrows · move",
                "Shift+arrows · resize",
                "PgUp/PgDn · page scroll the focused panel, then the workspace",
                "",
                "why this text is long",
                "Canary bodies are small, so short text would hide the scrollbar and",
                "make panel scrolling indistinguishable from workspace scrolling.",
                "Overflowing text and node rows keep both paths observable.",
                "",
                "Scroll this panel with the wheel to confirm the offsets move.",
            ] {
                lines.push(Line::from(text));
            }
            lines.push(Line::from(""));
            lines.push(spinner(context.tick, "TUI canary running", &context.theme));
            scroll::lines(frame, rect, &context.theme, &key, context.panels, lines);
        }

        fn draw_theme_body(
            frame: &mut ratatui::Frame,
            rect: Rect,
            context: &mut BodyDrawContext<'_>,
        ) {
            *context.theme_zone = rect;
            let sw = |color, name: &'static str| {
                Line::from(vec![
                    Span::styled("## ", Style::default().fg(color)),
                    Span::styled(name, Style::default().fg(context.theme.text_muted)),
                ])
            };
            frame.render_widget(
                Paragraph::new(vec![
                    Line::from(Span::styled(
                        if context.paper {
                            "preset: paper (click or press p)"
                        } else {
                            "preset: dark (click or press p)"
                        },
                        Style::default().fg(context.theme.text),
                    )),
                    sw(context.theme.primary, "primary · mode light"),
                    sw(context.theme.tertiary, "tertiary · minimize"),
                    sw(context.theme.secondary, "secondary · maximize"),
                    spinner(context.tick / 2, "spinner", &context.theme),
                ]),
                rect,
            );
        }
    }

    mod storage {
        use panel_kit_core::persist::LayoutStore;
        use ratzilla::web_sys::js_sys::{Function, Reflect};
        use ratzilla::web_sys::wasm_bindgen::{JsCast, JsValue};

        /// Browser `localStorage` adapter for the workspace layout store contract.
        pub(crate) struct BrowserLocalStorage {
            key: String,
        }

        impl BrowserLocalStorage {
            /// Creates a store bound to one logical browser persistence key.
            pub(crate) fn new(key: impl Into<String>) -> Self {
                Self { key: key.into() }
            }

            fn storage() -> Result<JsValue, String> {
                let window = ratzilla::web_sys::window().ok_or("window unavailable")?;
                Reflect::get(window.as_ref(), &JsValue::from_str("localStorage"))
                    .map_err(|error| format!("{error:?}"))
            }

            fn method(storage: &JsValue, name: &str) -> Result<Function, String> {
                Reflect::get(storage, &JsValue::from_str(name))
                    .map_err(|error| format!("{error:?}"))?
                    .dyn_into::<Function>()
                    .map_err(|_| format!("localStorage.{name} is not callable"))
            }
        }

        impl LayoutStore for BrowserLocalStorage {
            fn load(&self) -> Result<Option<String>, String> {
                let storage = Self::storage()?;
                let value = Self::method(&storage, "getItem")?
                    .call1(&storage, &JsValue::from_str(&self.key))
                    .map_err(|error| format!("{error:?}"))?;
                Ok(value.as_string())
            }

            fn save(&self, json: &str) -> Result<(), String> {
                let storage = Self::storage()?;
                Self::method(&storage, "setItem")?
                    .call2(
                        &storage,
                        &JsValue::from_str(&self.key),
                        &JsValue::from_str(json),
                    )
                    .map_err(|error| format!("{error:?}"))?;
                Ok(())
            }

            fn clear(&self) -> Result<(), String> {
                let storage = Self::storage()?;
                Self::method(&storage, "removeItem")?
                    .call1(&storage, &JsValue::from_str(&self.key))
                    .map_err(|error| format!("{error:?}"))?;
                Ok(())
            }
        }
    }

    use std::{cell::RefCell, rc::Rc};

    use panel_kit_core::badge::BadgeSpec;
    use panel_kit_core::frame::{
        project_into, ChromeProjectionInput, FrameStatus, ProjectionBuffer, ProjectionInput,
        TileLayoutMetrics,
    };
    use panel_kit_core::persist::{
        apply_save_decision, restore_snapshot, LayoutError, RestoreContext, SavePolicy,
    };
    use panel_kit_core::reducer::{
        reduce, HitTarget, PanelPart, Snapshot, Viewport, WheelDisposition, WorkspaceEvent,
    };
    use panel_kit_core::widgets::forms::FormAction;
    use panel_kit_tui::forms::FormHost;
    use panel_kit_core::theme::ThemeTokens;
    use panel_kit_core::{
        BackendKind, ChromeSpec, FocusContext, InputSpec, LayoutSpec, PanelCatalog,
        PersistenceSpec, PointerButton, PointerEvent, PointerEventKind, SpecPanelId,
        SurfaceProfile, SurfaceSpec, Units, WorkspaceSpec,
    };
    use panel_kit_tui::input::{
        ratzilla_key_chord, route_wheel, route_wheel_to, workspace_event_from_key,
        workspace_event_from_pointer, RatzillaPointerTranslator, WheelDelta,
    };
    use panel_kit_tui::scroll::PanelScroll;
    use panel_kit_tui::widgets::dock::{draw_dock, DockRenderContext};
    use panel_kit_tui::widgets::panel::{
        draw_panel_chrome, draw_panel_surface, draw_resize_grip, draw_traffic_lights,
    };
    use panel_kit_tui::widgets::root::{draw_root, draw_workspace_scrollbar};
    use panel_kit_tui::widgets::TuiHitBuffer;
    use panel_kit_tui::{rect_from_region, TerminalCharset, ResolvedTuiTheme};
    use panel_kit_tui::wheel::{self, WheelCell};
    use ratatui::layout::{Position, Rect};
    use ratatui::style::{Color, Style};
    use ratatui::widgets::Paragraph;
    use ratzilla::event::{
        KeyCode, KeyEvent, MouseButton as WebMouseButton, MouseEvent as WebMouseEvent,
        MouseEventKind as WebMouseEventKind,
    };
    use ratzilla::web_sys::wasm_bindgen::JsValue;
    use ratzilla::{
        backend::webgl2::{FontAtlasConfig, WebGl2BackendOptions},
        CursorShape, WebGl2Backend, WebRenderer,
    };

    use self::body::{draw_panel_body, BodyDrawContext};
    use self::storage::BrowserLocalStorage;
    use crate::workspace_canary::{canary_graph, canary_inputs, demo_badges, Metrics};
    use panel_kit_core::widgets::graph::{GraphLayout, GraphModel};
    use panel_kit_core::widgets::ContentSpec;
    use panel_kit_graph_layout::solve_2d;

    const WORKSPACE_SPEC_JSON: &str = include_str!(env!("PANEL_KIT_WORKSPACE_SPEC"));
    /// Panels restored by the digit keys: `1`–`9`, then `0`.
    const RESTORE_IDS: [&str; 10] = [
        "Workspace",
        "Badges",
        "Activity",
        "Capacity",
        "Notes",
        "Theme",
        "Nodes",
        "Flame",
        "Distribution",
        "Inputs",
    ];

    struct App {
        catalog: PanelCatalog<SpecPanelId>,
        snapshot: Snapshot<SpecPanelId>,
        layout: LayoutSpec,
        surface_spec: SurfaceSpec,
        chrome: ChromeSpec,
        input: InputSpec,
        persistence: PersistenceSpec,
        store: Option<BrowserLocalStorage>,
        save_policy: SavePolicy,
        projection: ProjectionBuffer<SpecPanelId>,
        hits: TuiHitBuffer<SpecPanelId>,
        pointer: RatzillaPointerTranslator,
        theme: ResolvedTuiTheme,
        charset: TerminalCharset,
        badges: Vec<BadgeSpec>,
        badge_zones: Vec<(Rect, usize)>,
        theme_zone: Rect,
        actions: Vec<String>,
        inputs: FormHost,
        panels: PanelScroll<SpecPanelId>,
        grid: (f64, f64),
        paper: bool,
        tick: u64,
        metrics: Metrics,
        graph: (GraphModel, Vec<[f32; 2]>),
        layout_ready: bool,
        hover: Option<Position>,
        /// Clock reading at the previous animated frame, in milliseconds.
        last_frame_ms: Option<f64>,
    }

    impl App {
        fn new() -> Result<Self, Box<dyn std::error::Error>> {
            let resolved = WorkspaceSpec::from_json_str(WORKSPACE_SPEC_JSON)?.resolve(
                &crate::workspace_canary::provider_manifest(BackendKind::BrowserTui),
            )?;
            let panel_count = resolved.catalog.len();
            let charset = tui_charset(resolved.glyphs);
            let save_policy = resolved.persistence.save_policy;
            let store = resolved
                .persistence
                .enabled
                .then(|| BrowserLocalStorage::new(resolved.persistence.key.clone()));
            let theme = ResolvedTuiTheme::from(&resolved.theme);
            let graph_layout = resolved
                .panels
                .iter()
                .find_map(|panel| match &panel.content {
                    ContentSpec::External { layout, .. } => Some(layout.clone()),
                    _ => None,
                })
                .unwrap_or_else(GraphLayout::default);
            let graph_model = canary_graph();
            let graph_positions = solve_2d(&graph_model, &graph_layout);

            Ok(Self {
                catalog: resolved.catalog,
                snapshot: resolved.initial,
                layout: resolved.layout,
                surface_spec: resolved.surface,
                chrome: resolved.chrome,
                input: resolved.input,
                persistence: resolved.persistence,
                store,
                save_policy,
                projection: ProjectionBuffer::with_panel_capacity(panel_count),
                hits: TuiHitBuffer::with_capacity(panel_count, panel_count),
                pointer: RatzillaPointerTranslator::new(),
                theme,
                charset,
                badges: demo_badges(),
                badge_zones: Vec::new(),
                theme_zone: Rect::default(),
                actions: Vec::new(),
                inputs: FormHost::new(canary_inputs()),
                panels: PanelScroll::with_capacity(panel_count),
                grid: (1.0, 1.0),
                paper: false,
                tick: 0,
                metrics: Metrics::new(),
                graph: (graph_model, graph_positions),
                layout_ready: false,
                hover: None,
                last_frame_ms: None,
            })
        }

        fn handle_key(&mut self, event: KeyEvent) {
            let code = event.code.clone();
            // A focused form takes every bare key before any shortcut below.
            let chord = ratzilla_key_chord(event);
            if let Some(actions) = chord.and_then(|chord| self.inputs.key(chord)) {
                self.log_form_actions(actions);
                return;
            }
            match code {
                KeyCode::Char('i') if self.inputs_panel_focused() => {
                    let actions = self.inputs.enter();
                    self.log_form_actions(actions);
                }
                KeyCode::Char('p') => self.toggle_theme(),
                KeyCode::Char(ch) if ch.is_ascii_digit() => {
                    self.restore_panel_by_number(ch);
                }
                KeyCode::PageUp => self.page_scroll(-4.0),
                KeyCode::PageDown => self.page_scroll(4.0),
                _ => {
                    if let Some(chord) = chord {
                        self.reduce_workspace_event(workspace_event_from_key(
                            chord,
                            FocusContext::Workspace,
                        ));
                    }
                }
            }
        }

        /// The Inputs panel's key, when the spec declares one.
        fn inputs_panel(&self) -> Option<SpecPanelId> {
            self.catalog.get_by_stable_id("Inputs").map(|meta| meta.key)
        }

        fn inputs_panel_focused(&self) -> bool {
            self.inputs_panel().is_some() && self.snapshot.focused == self.inputs_panel()
        }

        /// Whether the topmost thing at `at` is the Inputs panel's painted form.
        fn form_at(&self, at: Position) -> bool {
            let top = self.hits.hit_test((f64::from(at.x), f64::from(at.y)));
            let on_panel = matches!(
                top,
                Some(HitTarget::Panel { key, part: PanelPart::Surface })
                    if Some(key) == self.inputs_panel()
            );
            on_panel && self.inputs.contains(at.x, at.y)
        }

        fn log_form_actions(&mut self, actions: Vec<FormAction>) {
            self.actions
                .extend(actions.iter().map(|action| format!("{action:?}")));
        }

        fn handle_mouse(&mut self, event: WebMouseEvent) {
            let at = Position::new(event.col, event.row);
            self.hover = Some(at);
            if self.host_consumes_primary_down(&event, at) {
                return;
            }

            let Some(pointer) = self.pointer.pointer_event(event) else {
                return;
            };
            if let Some(event) = workspace_event_from_pointer(&self.hits, pointer) {
                self.reduce_workspace_event(event);
            }
        }

        /// Route one browser wheel gesture and report whether anything moved,
        /// which is what decides whether the page must not scroll.
        fn handle_wheel(&mut self, cell: WheelCell) -> bool {
            let before = self.snapshot.workspace_scroll;
            let event = route_wheel(
                &self.hits,
                &mut self.panels,
                (cell.col, cell.row),
                cell.delta(),
            );
            let consumed = matches!(
                event,
                WorkspaceEvent::Wheel {
                    disposition: WheelDisposition::ContentConsumed,
                    ..
                }
            );
            self.reduce_workspace_event(event);
            consumed || self.snapshot.workspace_scroll != before
        }

        /// Scroll the focused panel body by a page, falling back to the workspace.
        fn page_scroll(&mut self, rows: f64) {
            let event = match self.snapshot.focused {
                Some(key) => {
                    route_wheel_to(&mut self.panels, &key, WheelDelta::new(0.0, rows))
                }
                None => WorkspaceEvent::Wheel {
                    delta_y: rows,
                    disposition: WheelDisposition::BubbleToWorkspace,
                },
            };
            self.reduce_workspace_event(event);
        }

        /// Advance tile-drag animation by wall time between animated frames.
        fn tick_tile_drag(&mut self) {
            if !self.snapshot.tile_drag.is_some_and(|tile| tile.animating()) {
                self.last_frame_ms = None;
                return;
            }
            const FIRST_FRAME_MS: f64 = 1000.0 / 60.0;
            let now = ratzilla::web_sys::js_sys::Date::now();
            let dt_ms = self
                .last_frame_ms
                .replace(now)
                .map_or(FIRST_FRAME_MS, |previous| now - previous);
            self.reduce_workspace_event(WorkspaceEvent::Tick { dt_ms });
        }

        fn draw(&mut self, frame: &mut ratatui::Frame) {
            self.tick += 1;
            if self.tick % 6 == 0 {
                self.metrics.tick();
            }
            self.tick_tile_drag();
            self.badge_zones.clear();
            self.inputs.clear();
            self.hits.clear();
            self.grid = (f64::from(frame.area().width), f64::from(frame.area().height));
            self.sync_viewport(frame.area());
            expect_persistence(self.restore_pending_layout());

            let surface = self.surface_profile();
            let chrome = self.chrome_projection();
            let tile = self.tile_metrics(surface);
            self.projection.reserve_panels(self.snapshot.panels.len());
            self.hits
                .reserve(self.snapshot.panels.len(), self.snapshot.panels.len());
            let projected = project_into(
                ProjectionInput {
                    snapshot: &self.snapshot,
                    surface,
                    chrome: &chrome,
                    clamp: &self.layout.clamp,
                    tile: &tile,
                },
                &mut self.projection,
            );

            draw_root(frame, frame.area(), &self.theme, self.charset);
            if projected.status == FrameStatus::TooSmall {
                frame.render_widget(
                    Paragraph::new("resize").style(Style::default().fg(self.theme.text_muted)),
                    frame.area(),
                );
                return;
            }

            let mut body = BodyDrawContext {
                theme: self.theme,
                surface: projected.surface,
                mode: projected.mode,
                tick: self.tick,
                paper: self.paper,
                metrics: &self.metrics,
                badges: &self.badges,
                badge_zones: &mut self.badge_zones,
                actions: &self.actions,
                panels: &mut self.panels,
                theme_zone: &mut self.theme_zone,
                graph: &self.graph,
                charset: self.charset,
                inputs: &mut self.inputs,
            };

            for panel in projected.panels.iter().copied() {
                let Some(meta) = self.catalog.get(panel.key) else {
                    continue;
                };
                draw_panel_surface(frame, panel, &self.theme, self.charset, &mut self.hits);
                let body_rect = draw_panel_chrome(
                    frame,
                    panel,
                    meta,
                    &self.theme,
                    self.charset,
                    &mut self.hits,
                );
                draw_traffic_lights(
                    frame,
                    panel,
                    projected.mode,
                    self.hover,
                    &self.theme,
                    self.charset,
                    &mut self.hits,
                );
                draw_resize_grip(frame, panel, self.hover, &self.theme, &mut self.hits);
                let body_rect = body_rect.intersection(frame.area());
                if body_rect.width > 0 && body_rect.height > 0 {
                    draw_panel_body(
                        frame,
                        body_rect,
                        panel.key,
                        meta.stable_id.as_ref(),
                        &mut body,
                    );
                }
            }

            draw_dock(
                frame,
                rect_from_region(projected.chrome.dock),
                projected.dock,
                DockRenderContext {
                    catalog: &self.catalog,
                    label: &self.chrome.dock_label,
                    theme: &self.theme,
                    charset: self.charset,
                },
                &mut self.hits,
            );
            draw_workspace_scrollbar(frame, &projected, &self.theme);
            self.snapshot.workspace_scroll = projected.workspace_scroll;
        }

        fn host_consumes_primary_down(&mut self, event: &WebMouseEvent, at: Position) -> bool {
            if !matches!(
                event.kind,
                WebMouseEventKind::ButtonDown(WebMouseButton::Left)
            ) {
                return false;
            }
            let actions = if self.form_at(at) {
                self.inputs.press(at.x, at.y)
            } else {
                self.inputs.press_outside()
            };
            self.log_form_actions(actions);
            if let Some((_, i)) = self.badge_zones.iter().find(|(r, _)| r.contains(at)) {
                let action = self.badges[*i].primary_action();
                self.actions.push(format!("{action:?}"));
                return true;
            }
            if self.theme_zone.contains(at) {
                self.toggle_theme();
                return true;
            }
            false
        }

        fn restore_panel_by_number(&mut self, ch: char) {
            // `1`–`9` index the first nine entries; `0` is the tenth.
            let Some(index) = ch.to_digit(10).map(|digit| (digit + 9) % 10) else {
                return;
            };
            let Some(stable_id) = RESTORE_IDS.get(index as usize) else {
                return;
            };
            let Some(key) = self
                .catalog
                .get_by_stable_id(stable_id)
                .map(|meta| meta.key)
            else {
                return;
            };
            self.reduce_workspace_event(WorkspaceEvent::Pointer {
                target: HitTarget::Dock { key },
                event: PointerEvent {
                    kind: PointerEventKind::Down(PointerButton::Primary),
                    x: 0.0,
                    y: 0.0,
                },
            });
        }

        fn reduce_workspace_event(&mut self, event: WorkspaceEvent<SpecPanelId>) {
            let surface = self.surface_profile();
            let clamp = self.layout.clamp;
            let tile = self.layout.tile.resize;
            let context = panel_kit_core::reducer::ReduceContext {
                surface,
                clamp: &clamp,
                command_step: self.input.steps,
                tile: &tile,
                snap: panel_kit_core::SnapPolicy::CELLS,
            };
            let reduction = reduce(&mut self.snapshot, event, context);
            if !self.layout_ready {
                return;
            }
            let Some(store) = self.store.as_ref() else {
                return;
            };
            let decision = self.save_policy.decide(&reduction);
            expect_persistence(apply_save_decision(
                decision,
                store,
                &self.snapshot,
                &self.catalog,
            ));
        }

        fn restore_pending_layout(&mut self) -> Result<(), LayoutError> {
            if self.layout_ready {
                return Ok(());
            }
            self.layout_ready = true;
            if !self.persistence.restore {
                return Ok(());
            }
            let Some(store) = self.store.as_ref() else {
                return Ok(());
            };
            self.snapshot = restore_snapshot(
                store,
                self.snapshot.clone(),
                &self.catalog,
                RestoreContext {
                    units: Units::Cells,
                    viewport: (self.snapshot.viewport.width, self.snapshot.viewport.height),
                },
            )?;
            Ok(())
        }

        fn sync_viewport(&mut self, area: Rect) {
            self.reduce_workspace_event(WorkspaceEvent::ViewportChanged {
                size: Viewport {
                    width: area.width as f64,
                    height: area.height as f64,
                    units: Units::Cells,
                },
                policy: self.surface_spec.resize_policy,
            });
        }

        fn toggle_theme(&mut self) {
            self.paper = !self.paper;
            self.theme = if self.paper {
                ResolvedTuiTheme::from(&ThemeTokens::paper())
            } else {
                ResolvedTuiTheme::from(&ThemeTokens::dark())
            };
        }

        fn surface_profile(&self) -> SurfaceProfile {
            SurfaceProfile::from_logical_width(
                self.snapshot.viewport.width,
                self.surface_spec.compact_max,
                self.surface_spec.tablet_max,
                self.surface_spec.fallback_capabilities,
            )
        }

        fn tile_metrics(&self, surface: SurfaceProfile) -> TileLayoutMetrics {
            TileLayoutMetrics {
                resize: self.layout.tile.resize,
                columns: surface.tile_columns(),
                row_min: self.layout.tile.row_min,
                gap: self.layout.tile.gap,
                padding: self.layout.tile.padding,
                fill_viewport: self.layout.tile.fill_viewport,
                fill_order: panel_kit_core::frame::TileFillOrder::RowMajor,
            }
        }

        fn chrome_projection(&self) -> ChromeProjectionInput {
            ChromeProjectionInput {
                metrics: self.chrome.metrics,
                hit_target_min: self.chrome.hit_target_min,
                panel_header_h: self.chrome.panel_header_h,
                panel_frame: self.chrome.panel_frame,
                title_in_border: self.chrome.title_in_border,
                mode_control: self.chrome.mode_control,
                minimize_control: self.chrome.minimize_control,
                maximize_control: self.chrome.maximize_control,
                resize_grip: self.chrome.resize_grip,
                dock: self.chrome.dock,
            }
        }
    }

    fn tui_charset(charset: panel_kit_core::spec::Charset) -> TerminalCharset {
        match charset {
            panel_kit_core::spec::Charset::Unicode => TerminalCharset::Unicode,
            panel_kit_core::spec::Charset::Ascii => TerminalCharset::Ascii,
        }
    }

    fn install_wheel_routing(app: Rc<RefCell<App>>) -> Result<(), JsValue> {
        let grid_app = app.clone();
        wheel::install_cell_wheel(
            "panel-kit-tui",
            move || {
                grid_app
                    .try_borrow()
                    .map(|app| app.grid)
                    .unwrap_or((1.0, 1.0))
            },
            move |cell| match app.try_borrow_mut() {
                Ok(mut app) => app.handle_wheel(cell),
                Err(_) => false,
            },
        )
    }

    pub fn main() -> Result<(), Box<dyn std::error::Error>> {
        std::panic::set_hook(Box::new(console_error_panic_hook::hook));
        let backend = WebGl2Backend::new_with_options(
            WebGl2BackendOptions::new()
                .grid_id("panel-kit-tui")
                .cursor_shape(CursorShape::None)
                .canvas_padding_color(Color::Black)
                .font_atlas_config(FontAtlasConfig::dynamic(
                    &["Fira Code", "JetBrains Mono", "monospace"],
                    16.0,
                )),
        )?;
        let mut terminal = ratatui::Terminal::new(backend)?;
        let app = Rc::new(RefCell::new(App::new()?));

        install_wheel_routing(app.clone())
            .map_err(|error| std::io::Error::other(format!("{error:?}")))?;
        terminal.on_key_event({
            let app = app.clone();
            move |key| {
                if let Ok(mut app) = app.try_borrow_mut() {
                    app.handle_key(key);
                }
            }
        })?;

        terminal.on_mouse_event({
            let app = app.clone();
            move |event| {
                if let Ok(mut app) = app.try_borrow_mut() {
                    app.handle_mouse(event);
                }
            }
        })?;

        terminal.draw_web(move |frame| {
            if let Ok(mut app) = app.try_borrow_mut() {
                app.draw(frame);
            }
        });
        Ok(())
    }

    fn expect_persistence<T>(result: Result<T, LayoutError>) -> T {
        result.expect("layout persistence should succeed in the browser TUI canary")
    }
}

#[cfg(target_arch = "wasm32")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Err(e) = browser::main() {
        ratzilla::web_sys::console::error_1(&format!("browser_tui error: {e:?}").into());
        return Err(e);
    }
    Ok(())
}
