//! Statechart host: QModel state machines in the Linear Statechart Notation,
//! in a spec-driven panel-kit workspace, with a run you can play, step and
//! rewind.
//!
//! Run with: `dx serve --example statechart --platform web`, with
//! `PANEL_KIT_STATECHART_SPEC` in the environment (`nix develop` provides it;
//! the workspace is `nix/specs/statechart.nix`).
//!
//! Panels (all host bindings):
//! - **Statechart**: the chart computed from the model (no stored geometry).
//!   Hover focuses a row, click selects it, the triangles fold. Active states
//!   carry a green rail; the transition of the current step is yellow. The
//!   outline follows the run by default (`auto`: states open as the run
//!   enters them and compact when it leaves), or folds one depth, or opens
//!   everything; a hand fold switches to manual.
//! - **Run**: the active path, the transport over the sample's script (start,
//!   back, play/pause, step, speed) with a scrubber over the recording, and
//!   every signal the current configuration handles. A hand dispatch branches
//!   off the recording.
//! - **Trace**: every recorded step; click one to jump to it.
//! - **Inspect**: the selected row's code, else what the loaded model says
//!   about itself.
//!
//! `open…` loads a model: a TLC state graph (`tlc -dump dot,actionlabels`,
//! optionally with its `.tla` for value names) projected to one region per
//! variable and checked against every TLC step, a QModel file, or
//! `Statechart` JSON (bare or `{ "chart": …, "script": […] }`).
//!
//! Keys: space play/pause, `[` back, `]` step, `0` start, `m` next model,
//! `r` reset the workspace layout.

use std::rc::Rc;

use dioxus::events::{Key, KeyboardEvent, PointerEvent as DioxusPointerEvent};
use dioxus::prelude::*;
use panel_kit::widgets::{Button, Slider, StatechartView};
use panel_kit::{canary as web_canary, spec_workspace, CSS};
use panel_kit_core::widgets::statechart::layout::{
    layout, Layout, Marks, Options, Outline, Row, RowKind,
};
use panel_kit_core::widgets::statechart::machine::{Dispatch, Player, Step};
use panel_kit_core::widgets::statechart::{key, lint, open as statechart_open, sample, Statechart};
use panel_kit_core::widgets::ContentSpec;

const SPEC_JSON: &str = include_str!(env!("PANEL_KIT_STATECHART_SPEC"));

/// Milliseconds between steps while playing, slowest first.
const SPEEDS: [(u32, &str); 3] = [(1800, "0.5×"), (900, "1×"), (450, "2×")];

const HOST_CSS: &str = "
.topbar .models { display:flex; gap:4px; align-items:center; }
.topbar .open { position:relative; }
.topbar .open input { position:absolute; inset:0; width:100%; height:100%; opacity:0; cursor:pointer; }
.topbar .open:focus-within { outline:1px solid var(--color-focus-ring); outline-offset:1px; }
.topbar .status { font-size:.72rem; color:var(--color-text-muted); }
.topbar .status.bad { color:var(--color-warning); }
.sc-body { height:100%; display:flex; flex-direction:column; gap:6px; min-height:0; }
.sc-bar { display:flex; flex-wrap:wrap; gap:4px; align-items:center; flex:none; }
.sc-bar .sep { width:8px; }
.sc-bar .pos { margin-left:auto; color:var(--color-text-muted); font-size:.72rem; }
.sc-bar .lbl { color:var(--color-text-muted); font-size:.72rem; margin-right:2px; }
.sc-path { font-size:.78rem; display:grid; gap:1px; }
.sc-path .sep { color:var(--color-text-muted); padding:0 .4ch; }
.sc-path .leaf { color:var(--color-success); font-weight:700; }
.sc-canvas { flex:1; min-height:0; overflow:auto; }
.sc-next { color:var(--color-text-muted); font-size:.72rem; }
.sc-next b { color:var(--color-tertiary); font-weight:400; }
.sc-dispatch { display:flex; flex-wrap:wrap; gap:4px; }
.sc-muted { color:var(--color-text-muted); }
.sc-trace { margin:0; padding:0; list-style:none; overflow:auto; height:100%; }
.sc-trace li button { all:unset; box-sizing:border-box; display:grid; grid-template-columns:2.5ch 1fr;
  column-gap:1ch; width:100%; padding:2px 4px; cursor:pointer; }
.sc-trace li button:hover, .sc-trace li button:focus-visible { background:var(--color-surface); }
.sc-trace li.now button { box-shadow:inset 2px 0 0 var(--color-tertiary); }
.sc-trace li.future { opacity:.4; }
.sc-trace .n { color:var(--color-text-muted); text-align:right; }
.sc-trace .leaf { color:var(--color-success); }
.sc-trace .moves { grid-column:2; color:var(--color-text-muted); font-size:11px; }
.sc-inspect pre { margin:.25rem 0 0; white-space:pre-wrap; font:12px/1.4 var(--mono); }
.sc-inspect .note { white-space:pre-wrap; color:var(--color-text-muted); font-size:.72rem; }
";

fn main() {
    dioxus::launch(App);
}

/// A model on offer: its chart, the script its demo plays, and what loading
/// it found out.
#[derive(Clone, PartialEq)]
struct Model {
    name: String,
    chart: Rc<Statechart>,
    script: Vec<String>,
    note: Option<String>,
    exact: bool,
}

fn samples() -> Vec<Model> {
    sample::ALL
        .iter()
        .map(|s| {
            let chart = (s.chart)();
            Model {
                name: s.name.to_owned(),
                note: Some(lint::lint(&chart).summary()),
                chart: Rc::new(chart),
                script: s.script.iter().map(|l| (*l).to_owned()).collect(),
                exact: true,
            }
        })
        .collect()
}

/// A model from opened files: a TLC dump (with its `.tla` for value
/// names), a QModel file, or `Statechart` JSON.
fn open(files: &[(String, String)]) -> Result<Model, String> {
    let opened = statechart_open::open(files)?;
    Ok(Model {
        name: opened.name,
        chart: Rc::new(opened.chart),
        script: opened.script,
        note: opened.note,
        exact: opened.exact,
    })
}

fn player_for(model: &Model) -> Player {
    Player::new(&model.chart, model.script.iter().cloned())
}

fn moves(step: &Step) -> String {
    if step.internal() {
        return "internal".to_owned();
    }
    let mut out = Vec::new();
    if !step.exited.is_empty() {
        out.push(format!("exit {}", step.exited.join(" ")));
    }
    if !step.entered.is_empty() {
        out.push(format!("enter {}", step.entered.join(" ")));
    }
    out.join(" · ")
}

/// `a, b`: the states whose transitions a dispatch takes.
fn handlers(d: &Dispatch) -> String {
    d.takes
        .iter()
        .map(|t| t.state.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn step_class(i: usize, now: usize) -> &'static str {
    match i.cmp(&now) {
        std::cmp::Ordering::Equal => "now",
        std::cmp::Ordering::Greater => "future",
        std::cmp::Ordering::Less => "",
    }
}

/// Host state the panel bodies read and write.
#[derive(Clone, Copy)]
struct Host {
    models: Signal<Vec<Model>>,
    model: Signal<usize>,
    outline: Signal<Outline>,
    actions: Signal<bool>,
    hover: Signal<Option<String>>,
    selected: Signal<Option<String>>,
    player: Signal<Player>,
    speed: Signal<usize>,
}

impl Host {
    fn load(mut self, model: usize) {
        let player = player_for(&self.models.peek()[model]);
        self.model.set(model);
        self.outline.set(Outline::Auto);
        self.hover.set(None);
        self.selected.set(None);
        self.player.set(player);
    }

    /// The chart on show, without subscribing.
    fn chart(&self) -> Rc<Statechart> {
        self.models.peek()[*self.model.peek()].chart.clone()
    }
}

/// Deepest nesting level of `chart`; top-level states are 1.
fn depth(chart: &Statechart) -> u32 {
    chart
        .states
        .iter()
        .map(|s| chart.ancestry(&s.name).len() as u32)
        .max()
        .unwrap_or(1)
}

fn chart_panel(host: Host, chart: Rc<Statechart>, lay: &Layout, marks: &Marks) -> Element {
    let Host {
        mut outline,
        mut actions,
        mut hover,
        mut selected,
        player,
        ..
    } = host;
    let mode = outline();
    let levels = 1..depth(&chart);
    let toggle_chart = chart.clone();
    rsx! {
        div { class: "sc-body",
            div { class: "sc-bar",
                div { class: "sc-bar", role: "group", aria_label: "outline",
                    span { class: "lbl", "outline" }
                    Button {
                        compact: true,
                        pressed: mode == Outline::Auto,
                        title: "follow the run: open the states it enters, compact the rest",
                        on_press: move |_| outline.set(Outline::Auto),
                        "auto"
                    }
                    for d in levels {
                        Button {
                            compact: true,
                            pressed: mode == Outline::Level(d),
                            title: "fold every state at depth {d}",
                            on_press: move |_| outline.set(Outline::Level(d)),
                            "{d}"
                        }
                    }
                    Button {
                        compact: true,
                        pressed: mode == Outline::All,
                        on_press: move |_| outline.set(Outline::All),
                        "all"
                    }
                    if matches!(mode, Outline::Manual(_)) {
                        span { class: "lbl", "· manual" }
                    }
                }
                span { class: "sep" }
                Button { compact: true, pressed: actions(), on_press: move |_| actions.toggle(), "actions" }
                span { class: "pos", "{chart.name} · {lay.rows.len()} rows · {lay.lanes} lanes" }
            }
            div { class: "sc-canvas",
                StatechartView {
                    layout: lay.clone(),
                    marks: marks.clone(),
                    label: format!("{} statechart", chart.name),
                    selected: selected(),
                    on_toggle: move |key: String| {
                        let keep: Vec<String> = player.read().path_states().into_iter().map(str::to_owned).collect();
                        let keep: Vec<&str> = keep.iter().map(String::as_str).collect();
                        outline.write().toggle(&toggle_chart, &keep, &key);
                    },
                    on_hover: move |key| hover.set(key),
                    on_select: move |key: String| {
                        let again = selected.read().as_deref() == Some(key.as_str());
                        selected.set(if again { None } else { Some(key) });
                    },
                }
            }
        }
    }
}

fn run_panel(host: Host, chart: Rc<Statechart>) -> Element {
    let Host {
        mut hover,
        mut player,
        mut speed,
        ..
    } = host;
    let p = player.read();
    let cursor = p.cursor();
    let recorded = p.steps().len();
    let length = p.length();
    let playing = p.playing();
    let upcoming = p.upcoming(&chart);
    let enabled = p.run().enabled(&chart);
    // One path per active leaf: a parallel state shows each region's.
    let paths: Vec<Vec<String>> = p
        .run()
        .leaves()
        .iter()
        .map(|leaf| {
            chart
                .ancestry(leaf)
                .into_iter()
                .rev()
                .map(str::to_owned)
                .collect()
        })
        .collect();
    drop(p);
    let (c1, c2, c3) = (chart.clone(), chart.clone(), chart.clone());
    let speed_at = speed();
    rsx! {
        div { class: "sc-body",
            div { class: "sc-path", aria_label: "active states",
                for path in paths.iter() {
                    div {
                        for (i, s) in path.iter().enumerate() {
                            if i > 0 { span { class: "sep", "›" } }
                            span { class: if i + 1 == path.len() { "leaf" } else { "" }, "{s}" }
                        }
                    }
                }
            }
            div { class: "sc-bar", role: "group", aria_label: "transport",
                Button {
                    compact: true,
                    disabled: cursor == 0,
                    title: "start (0)",
                    on_press: move |_| player.write().rewind(),
                    "⇤ start"
                }
                Button {
                    compact: true,
                    disabled: cursor == 0,
                    title: "back ([)",
                    on_press: move |_| { player.write().back(); },
                    "◂ back"
                }
                Button {
                    compact: true,
                    pressed: playing,
                    title: "play or pause (space)",
                    on_press: move |_| player.write().toggle_play(&c1),
                    if playing { "pause" } else { "play" }
                }
                Button {
                    compact: true,
                    disabled: upcoming.is_none(),
                    title: "step (])",
                    on_press: move |_| { player.write().forward(&c2); },
                    "step ▸"
                }
                Button {
                    compact: true,
                    title: "playback speed",
                    on_press: move |_| speed.set((speed_at + 1) % SPEEDS.len()),
                    "{SPEEDS[speed_at].1}"
                }
                span { class: "pos", "step {cursor} / {length - 1}" }
            }
            Slider {
                label: "step",
                min: 0.0,
                max: (recorded - 1) as f64,
                value: cursor as f64,
                title: "scrub the recorded steps",
                on: move |v: f64| player.write().seek(v.round() as usize),
            }
            div { class: "sc-next",
                "next: "
                match upcoming {
                    Some(label) => rsx! { b { "{label}" } },
                    None => rsx! { "end of script" },
                }
            }
            div { class: "sc-dispatch",
                if enabled.is_empty() {
                    span { class: "sc-muted", "no signal handled" }
                }
                for d in enabled.into_iter() {
                    button {
                        r#type: "button",
                        class: "pk-btn compact",
                        title: "dispatch, handled by {handlers(&d)}",
                        onmouseenter: {
                            let key = d.takes[0].key.clone();
                            move |_| hover.set(Some(key.clone()))
                        },
                        onmouseleave: move |_| hover.set(None),
                        onclick: {
                            let chart = c3.clone();
                            let d = d.clone();
                            move |_| player.write().dispatch(&chart, &d)
                        },
                        "{d.label}"
                    }
                }
            }
        }
    }
}

fn trace_panel(host: Host) -> Element {
    let Host {
        mut hover,
        mut player,
        ..
    } = host;
    let p = player.read();
    let now = p.cursor();
    let steps: Vec<Step> = p.steps().cloned().collect();
    drop(p);
    rsx! {
        ol { class: "sc-trace",
            for (i, s) in steps.into_iter().enumerate() {
                li { key: "{i}", class: step_class(i, now),
                    button {
                        title: "jump to this step",
                        onclick: move |_| player.write().seek(i),
                        onmouseenter: {
                            let key = s.keys.first().cloned().unwrap_or_default();
                            move |_| hover.set(Some(key.clone()))
                        },
                        onmouseleave: move |_| hover.set(None),
                        span { class: "n", "{i}" }
                        span {
                            "{s.label} → "
                            span { class: "leaf", "{s.leaves.join(\", \")}" }
                        }
                        span { class: "moves", "{moves(&s)}" }
                    }
                }
            }
        }
    }
}

/// A state row's ways out, own and inherited, for the Inspect panel.
fn ways_out(chart: &Statechart, row_key: &str) -> String {
    let Some(name) = chart
        .states
        .iter()
        .map(|s| s.name.as_str())
        .find(|n| key::state(n) == row_key)
    else {
        return String::new();
    };
    let out = lint::exits(chart, name);
    if out.is_empty() {
        let terminal = chart.state(name).is_some_and(|s| s.terminal);
        return if terminal {
            "no way out: ends here by design".to_owned()
        } else {
            "no way out: dead end".to_owned()
        };
    }
    let lines: Vec<String> = out
        .iter()
        .map(|e| {
            let via = if e.on == name {
                String::new()
            } else {
                format!("  (on {})", e.on)
            };
            format!("{} → {}{via}", e.trig, e.to.join(" | "))
        })
        .collect();
    format!("ways out:\n{}", lines.join("\n"))
}

fn inspect_panel(row: Option<&Row>, ways_out: Option<&str>, note: Option<&str>) -> Element {
    rsx! {
        div { class: "sc-inspect",
            match row {
                Some(row) => rsx! {
                    div { "{row.kind.as_str()} " span { class: "sc-muted", "{row.key}" } }
                    pre { "{row.label}{row.action}" }
                    if let Some(tip) = row.tip.as_ref() {
                        pre { class: "sc-muted", "{tip}" }
                    }
                    if let Some(out) = ways_out {
                        pre { "{out}" }
                    }
                },
                None => rsx! {
                    if let Some(note) = note {
                        div { class: "note", "{note}" }
                    } else {
                        span { class: "sc-muted", "click a row in the chart" }
                    }
                },
            }
        }
    }
}

#[component]
fn App() -> Element {
    let workspace = spec_workspace::use_spec_workspace(SPEC_JSON);
    spec_workspace::mount_viewport_observer(&workspace);
    let emit = spec_workspace::workspace_event_handler(&workspace);
    let header_clicks = use_signal(|| 0_u32);

    let models = use_signal(samples);
    let first = models.peek()[0].clone();
    let host = Host {
        models,
        model: use_signal(|| 0usize),
        outline: use_signal(|| Outline::Auto),
        actions: use_signal(|| true),
        hover: use_signal(|| None::<String>),
        selected: use_signal(|| None::<String>),
        player: use_signal(move || player_for(&first)),
        speed: use_signal(|| 1usize),
    };
    let mut status = use_signal(|| None::<(bool, String)>);

    // Keep the current step in view, in the chart and in the trace, as the run moves.
    use_effect(move || {
        let key = host
            .player
            .read()
            .step()
            .keys
            .first()
            .cloned()
            .unwrap_or_default();
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let view = web_sys::ScrollIntoViewOptions::new();
        view.set_block(web_sys::ScrollLogicalPosition::Nearest);
        for selector in [
            format!("rect[data-key=\"{key}\"]"),
            ".sc-trace li.now".to_owned(),
        ] {
            if let Ok(Some(el)) = doc.query_selector(&selector) {
                el.scroll_into_view_with_scroll_into_view_options(&view);
            }
        }
    });

    // The playback clock: one step per tick while playing.
    use_future(move || async move {
        let mut player = host.player;
        loop {
            gloo_timers::future::TimeoutFuture::new(SPEEDS[*host.speed.peek()].0).await;
            if player.peek().playing() {
                let chart = host.chart();
                player.write().tick(&chart);
            }
        }
    });

    let model = (host.model)();
    let shown = models.read()[model].clone();
    let chart = shown.chart.clone();
    let player = host.player.read();
    let folds = host.outline.read().folds(&chart, &player.path_states());
    let active = player.run().active(&chart);
    let fired = player.step().keys.clone();
    drop(player);
    let lay = layout(
        &chart,
        &folds,
        Options {
            actions: (host.actions)(),
        },
    );
    let focus = (host.hover)().or((host.selected)());
    let marks = lay.marks(&chart, focus.as_deref(), &active, &fired);
    let inspected = (host.selected)().and_then(|key| lay.find(&key));

    let key_workspace = workspace.clone();
    let on_key = move |event: KeyboardEvent| {
        let mut player = host.player;
        let chart = host.chart();
        let chart = &*chart;
        let handled = !panel_kit::input::is_editing()
            && match event.key() {
                Key::Character(c) => match c.as_str() {
                    " " => {
                        player.write().toggle_play(chart);
                        true
                    }
                    "[" => {
                        player.write().back();
                        true
                    }
                    "]" => {
                        player.write().forward(chart);
                        true
                    }
                    "0" => {
                        player.write().rewind();
                        true
                    }
                    "m" => {
                        let next = (*host.model.peek() + 1) % host.models.peek().len();
                        host.load(next);
                        true
                    }
                    "r" => {
                        spec_workspace::reset_workspace(&key_workspace);
                        true
                    }
                    _ => false,
                },
                _ => false,
            };
        if handled {
            event.prevent_default();
        } else {
            spec_workspace::handle_key(&key_workspace, &event);
        }
    };

    let bind_chart = chart.clone();
    let binding = |id: &str, _content: &ContentSpec| -> Element {
        match id {
            "statechart.chart" => chart_panel(host, bind_chart.clone(), &lay, &marks),
            "statechart.run" => run_panel(host, bind_chart.clone()),
            "statechart.trace" => trace_panel(host),
            "statechart.inspect" => {
                let row = inspected.map(|i| &lay.rows[i]);
                let out = row
                    .filter(|r| r.kind == RowKind::State)
                    .map(|r| ways_out(&bind_chart, &r.key));
                inspect_panel(row, out.as_deref(), shown.note.as_deref())
            }
            other => rsx! { span { class: "sc-muted", "unbound: {other}" } },
        }
    };

    let snapshot = workspace.snapshot.read();
    let mut scratch = workspace.scratch.borrow_mut();
    let frame = spec_workspace::project_workspace(&workspace, &snapshot, &mut scratch);
    let root_class = panel_kit::widgets::root::root_class(&frame);
    let workspace_class = spec_workspace::workspace_area_class(&frame);
    let workspace_style = frame
        .tile_grid
        .map(panel_kit::widgets::root::tile_grid_style)
        .unwrap_or_default();
    let pointer_move_workspace = workspace.clone();
    let pointer_up_workspace = workspace.clone();
    let pointer_cancel_workspace = workspace.clone();
    let wheel_workspace = workspace.clone();
    let names: Vec<String> = models.read().iter().map(|m| m.name.clone()).collect();
    let on_open = move |event: FormEvent| {
        let Some(engine) = event.files() else { return };
        spawn(async move {
            let mut files = Vec::new();
            for name in engine.files() {
                if let Some(text) = engine.read_file_to_string(&name).await {
                    files.push((name, text));
                }
            }
            match open(&files) {
                Ok(model) => {
                    let said = match model.note.as_deref().and_then(|n| n.lines().nth(1)) {
                        Some(check) => format!("{}: {check}", model.name),
                        None => format!("{} loaded", model.name),
                    };
                    status.set(Some((model.exact, said)));
                    let mut models = host.models;
                    models.write().push(model);
                    let last = models.peek().len() - 1;
                    host.load(last);
                }
                Err(error) => status.set(Some((false, error))),
            }
        });
    };

    rsx! {
        style { {CSS} }
        style { {HOST_CSS} }
        div {
            class: "{root_class}",
            tabindex: "0",
            onpointermove: move |event: DioxusPointerEvent| spec_workspace::handle_pointer_move(&pointer_move_workspace, &event),
            onpointerup: move |event: DioxusPointerEvent| spec_workspace::handle_pointer_up(&pointer_up_workspace, &event),
            onpointercancel: move |event: DioxusPointerEvent| spec_workspace::handle_pointer_cancel(&pointer_cancel_workspace, &event),
            onkeydown: on_key,
            header { class: "topbar",
                h1 { "statechart" }
                div { class: "models", role: "group", aria_label: "model",
                    for (i, name) in names.into_iter().enumerate() {
                        Button {
                            compact: true,
                            pressed: model == i,
                            on_press: move |_| host.load(i),
                            "{name}"
                        }
                    }
                    label { class: "pk-btn compact open", title: "load a TLC .dot dump (select its .tla too for names), a .qmodel or a Statechart .json",
                        "open…"
                        input { r#type: "file", multiple: true, accept: ".dot,.tla,.qmodel,.json", onchange: on_open }
                    }
                }
                if let Some((good, text)) = status() {
                    span { class: if good { "status" } else { "status bad" }, role: "status", "{text}" }
                }
                span { class: "hint", "space play · [ back · ] step · 0 start · m model · r layout" }
            }
            div {
                class: "{workspace_class}",
                style: "{workspace_style}",
                onwheel: move |event| spec_workspace::handle_wheel(&wheel_workspace, &event),
                {web_canary::workspace_contents(&frame, &workspace.resolved, emit, header_clicks, &binding)}
            }
            if workspace.resolved.chrome.dock {
                {panel_kit::widgets::dock::dock(frame.dock, &workspace.resolved.catalog, emit, None)}
            }
        }
    }
}
