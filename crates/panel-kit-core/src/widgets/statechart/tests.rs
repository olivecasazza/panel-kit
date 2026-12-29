use super::layout::{layout, Arrow, End, Folds, Options, Outline, RowKind};
use super::machine::{Dispatch, Player, Run};
use super::{key, qmodel, sample, HistoryKind, Statechart};

fn chart(text: &str) -> Statechart {
    qmodel::read(text).expect("sample parses").remove(0)
}

fn take(run: &mut Run, chart: &Statechart, label: &str) -> super::machine::Step {
    let enabled = run.enabled(chart);
    let pick: &Dispatch = enabled
        .iter()
        .find(|d| d.label == label)
        .unwrap_or_else(|| {
            panic!(
                "{label} not enabled: {:?}",
                enabled.iter().map(|d| &d.label).collect::<Vec<_>>()
            )
        });
    run.dispatch(chart, pick)
}

#[test]
fn reads_toaster_model() {
    let toaster = chart(sample::TOASTER);
    assert_eq!(toaster.name, "ToastOven");
    let names: Vec<&str> = toaster.states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "doorClosed",
            "heating",
            "toasting",
            "baking",
            "off",
            "doorOpen"
        ]
    );
    let closed = toaster.state("doorClosed").unwrap();
    let history = closed.history.as_ref().unwrap();
    assert_eq!(history.kind, HistoryKind::Shallow);
    assert_eq!(history.target.as_deref(), Some("off"));
    assert_eq!(
        closed.entry.as_deref(),
        Some("PRINTF_S(\"%s;\", \"door-Closed\");")
    );
    assert_eq!(closed.exit, None, "a blank block is no action");
    let close = &toaster.state("doorOpen").unwrap().trans[0];
    assert_eq!(close.trig, "CLOSE");
    assert!(close.target.as_ref().unwrap().via_history);
}

#[test]
fn reads_nested_choices() {
    let pelican = chart(sample::PELICAN);
    let timeout = &pelican.state("pedsFlash").unwrap().trans[0];
    assert_eq!(timeout.branches.len(), 2);
    assert_eq!(
        timeout.branches[0].guard.as_deref(),
        Some("me->flashCtr != 0U")
    );
    assert_eq!(timeout.branches[0].branches.len(), 2);
    assert_eq!(timeout.branches[1].guard, None);
    assert_eq!(
        timeout.branches[1].target.as_ref().unwrap().state,
        "carsEnabled"
    );
}

#[test]
fn reader_reports_the_line_of_an_unclosed_element() {
    let err = qmodel::read("<?xml version=\"1.0\"?>\n<model>\n<package name=\"p\">\n</model>")
        .unwrap_err();
    assert_eq!(err.line, 4);
    assert!(
        err.message.contains("</model> does not match <package>"),
        "{err}"
    );
}

#[test]
fn every_sample_plays_its_whole_script() {
    for sample in sample::ALL {
        let name = sample.name;
        let c = (sample.chart)();
        let mut player = Player::new(&c, sample.script.iter().copied());
        for label in sample.script {
            let enabled: Vec<String> = player
                .run()
                .enabled(&c)
                .into_iter()
                .map(|d| d.label)
                .collect();
            assert!(
                player.forward(&c),
                "{name}: `{label}` not handled at {:?}; enabled {enabled:?}",
                player.run().leaves()
            );
        }
        assert_eq!(player.cursor(), sample.script.len(), "{name}");
        assert!(!player.forward(&c), "{name}: script is over");
    }
}

#[test]
fn every_qmodel_sample_parses_one_chart() {
    for text in [sample::TOASTER, sample::PELICAN, sample::QHSMTST] {
        assert_eq!(qmodel::read(text).expect("parses").len(), 1);
    }
}

#[test]
fn player_steps_back_and_forward_over_the_recording() {
    let toaster = chart(sample::TOASTER);
    let mut player = Player::new(&toaster, ["BAKE", "OPEN", "CLOSE"]);
    assert!(!player.back(), "nothing before the initial step");
    assert_eq!(player.upcoming(&toaster).as_deref(), Some("BAKE"));
    while player.forward(&toaster) {}
    assert_eq!(player.run().leaves(), ["toasting"]);
    assert!(player.back());
    assert_eq!(player.run().leaves(), ["doorOpen"]);
    assert_eq!(player.step().label, "OPEN");
    // Forward again replays the recording, not a fresh dispatch.
    assert!(player.forward(&toaster));
    assert_eq!(player.run().leaves(), ["toasting"]);
    assert_eq!(player.steps().len(), 4);
    player.seek(1);
    assert_eq!(player.run().leaves(), ["baking"]);
}

#[test]
fn a_hand_dispatch_branches_off_the_recording_and_the_script() {
    let toaster = chart(sample::TOASTER);
    let mut player = Player::new(&toaster, ["BAKE", "OPEN", "CLOSE"]);
    while player.forward(&toaster) {}
    player.seek(1);
    let off = player
        .run()
        .enabled(&toaster)
        .into_iter()
        .find(|d| d.label == "OFF")
        .unwrap();
    player.dispatch(&toaster, &off);
    assert_eq!(player.steps().len(), 3, "OPEN and CLOSE dropped");
    assert_eq!(
        player.length(),
        3,
        "the script beyond the branch is dropped too"
    );
    assert_eq!(player.upcoming(&toaster), None);

    // Taking the scripted signal by hand keeps the script.
    let mut player = Player::new(&toaster, ["BAKE", "OPEN", "CLOSE"]);
    let bake = player
        .run()
        .enabled(&toaster)
        .into_iter()
        .find(|d| d.label == "BAKE")
        .unwrap();
    player.dispatch(&toaster, &bake);
    assert_eq!(player.upcoming(&toaster).as_deref(), Some("OPEN"));
}

#[test]
fn playing_ticks_to_the_end_then_restarts_from_the_top() {
    let toaster = chart(sample::TOASTER);
    let mut player = Player::new(&toaster, ["BAKE", "OPEN"]);
    player.toggle_play(&toaster);
    assert!(player.playing());
    player.tick(&toaster);
    assert!(player.playing());
    player.tick(&toaster);
    assert_eq!(player.cursor(), 2);
    assert!(!player.playing(), "stops on the last step");
    player.toggle_play(&toaster);
    assert!(player.playing());
    assert_eq!(player.cursor(), 0, "replays from the initial step");
    player.toggle_play(&toaster);
    assert!(!player.playing());
}

#[test]
fn toaster_shallow_history_restores_the_direct_substate() {
    let toaster = chart(sample::TOASTER);
    let (mut run, init) = Run::start(&toaster);
    assert_eq!(init.entered, ["doorClosed", "off"]);
    assert_eq!(run.leaves(), ["off"]);

    let bake = take(&mut run, &toaster, "BAKE");
    assert_eq!(bake.exited, ["off"]);
    assert_eq!(bake.entered, ["heating", "baking"]);

    let open = take(&mut run, &toaster, "OPEN");
    assert_eq!(open.exited, ["baking", "heating", "doorClosed"]);
    assert_eq!(open.entered, ["doorOpen"]);

    // Shallow: heating is restored, then its initial transition picks
    // toasting; deep history would have restored baking.
    let close = take(&mut run, &toaster, "CLOSE");
    assert_eq!(close.entered, ["doorClosed", "heating", "toasting"]);
    assert_eq!(run.leaves(), ["toasting"]);
    assert_eq!(run.active(&toaster), ["toasting", "heating", "doorClosed"]);
}

#[test]
fn history_without_a_record_takes_its_default_target() {
    let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<model format="qmodel-1">
<package name="P">
<class name="C">
<statechart>
    <initial target="b"/>
<state name="a">
    <initial target="a1"/>
    <history type="shallow" target="a2"/>
    <tran trig="Y" target="b"/>
</state>
<state name="a1" super="a"/>
<state name="a2" super="a">
    <tran trig="Z" target="a1"/>
</state>
<state name="b">
    <tran trig="X" target="a" via="history"/>
</state>
</statechart>
</class>
</package>
</model>"#;
    let c = chart(text);
    let (mut run, _) = Run::start(&c);
    assert_eq!(run.leaves(), ["b"]);
    // Nothing recorded: the history's default target wins over a's initial.
    let first = take(&mut run, &c, "X");
    assert_eq!(first.entered, ["a", "a2"]);
    take(&mut run, &c, "Z");
    take(&mut run, &c, "Y");
    // Recorded a1 on exit: history restores it.
    let second = take(&mut run, &c, "X");
    assert_eq!(second.entered, ["a", "a1"]);
}

#[test]
fn pelican_deep_history_restores_the_leaf() {
    let pelican = chart(sample::PELICAN);
    let (mut run, _) = Run::start(&pelican);
    assert_eq!(run.leaves(), ["carsGreenNoPed"]);
    take(&mut run, &pelican, "TIMEOUT");
    take(&mut run, &pelican, "PEDS_WAITING");
    take(&mut run, &pelican, "TIMEOUT");
    assert_eq!(run.leaves(), ["pedsWalk"]);
    let off = take(&mut run, &pelican, "OFF");
    assert_eq!(off.exited, ["pedsWalk", "pedsEnabled", "operational"]);
    let on = take(&mut run, &pelican, "ON");
    assert_eq!(on.entered, ["operational", "pedsEnabled", "pedsWalk"]);
}

#[test]
fn every_guard_outcome_is_its_own_dispatch() {
    let pelican = chart(sample::PELICAN);
    let (mut run, _) = Run::start(&pelican);
    for trig in ["TIMEOUT", "PEDS_WAITING", "TIMEOUT", "TIMEOUT"] {
        take(&mut run, &pelican, trig);
    }
    assert_eq!(run.leaves(), ["pedsFlash"]);
    let timeouts: Vec<String> = run
        .enabled(&pelican)
        .into_iter()
        .filter(|d| d.trig == "TIMEOUT")
        .map(|d| d.takes[0].key.clone())
        .collect();
    let t = key::tran("pedsFlash", 0);
    assert_eq!(
        timeouts,
        [
            key::branch(&key::branch(&t, 0), 0),
            key::branch(&key::branch(&t, 0), 1),
            key::branch(&t, 1),
        ]
    );
    let blink = take(
        &mut run,
        &pelican,
        "TIMEOUT [me->flashCtr != 0U] [Pelican_isFlashOn(me)]",
    );
    assert!(blink.internal());
    let done = take(&mut run, &pelican, "TIMEOUT [else]");
    assert_eq!(done.exited, ["pedsFlash", "pedsEnabled"]);
    assert_eq!(done.entered, ["carsEnabled", "carsGreen", "carsGreenNoPed"]);
}

#[test]
fn a_choice_without_else_falls_through_to_the_superstate() {
    let qhsm = chart(sample::QHSMTST);
    let (mut run, _) = Run::start(&qhsm);
    assert_eq!(run.leaves(), ["s211"]);
    take(&mut run, &qhsm, "C");
    assert_eq!(run.leaves(), ["s11"]);
    let d: Vec<(String, String)> = run
        .enabled(&qhsm)
        .into_iter()
        .filter(|d| d.trig == "D")
        .map(|d| (d.takes[0].state.clone(), d.label))
        .collect();
    assert_eq!(
        d,
        [
            ("s11".to_owned(), "D [me->foo]".to_owned()),
            ("s1".to_owned(), "D [!me->foo]".to_owned()),
        ]
    );
    // s211's unconditional D shadows nothing above it: only one D offered.
    let (fresh, _) = Run::start(&qhsm);
    let ds = fresh
        .enabled(&qhsm)
        .into_iter()
        .filter(|d| d.trig == "D")
        .count();
    assert_eq!(ds, 1);
}

#[test]
fn transitions_to_a_superstate_exit_and_reenter_it() {
    let qhsm = chart(sample::QHSMTST);
    let (mut run, _) = Run::start(&qhsm);
    // s211 -D-> s21: exits s211 and s21, re-enters s21, drills to s211.
    let step = take(&mut run, &qhsm, "D");
    assert_eq!(step.exited, ["s211", "s21"]);
    assert_eq!(step.entered, ["s21", "s211"]);
}

#[test]
fn transitions_to_the_same_target_share_one_lane() {
    let toaster = chart(sample::TOASTER);
    let lay = layout(&toaster, &Folds::new(), Options::default());
    let toasting = lay.find(&key::state("toasting")).unwrap();
    let into: Vec<_> = lay.links.iter().filter(|l| l.target == toasting).collect();
    assert_eq!(into.len(), 2, "heating's initial and doorClosed's TOAST");
    assert_eq!(into[0].lane, into[1].lane);
    assert_eq!(into[0].x, into[1].x);
    let history = lay
        .links
        .iter()
        .find(|l| l.arrow == Arrow::History(Some(HistoryKind::Shallow)))
        .expect("CLOSE ends on doorClosed's H");
    assert_eq!(history.target, lay.find(&key::state("doorClosed")).unwrap());
}

#[test]
fn lanes_never_carry_overlapping_nets() {
    for sample in sample::ALL {
        let (name, c) = (sample.name, (sample.chart)());
        let lay = layout(&c, &Folds::new(), Options::default());
        for a in &lay.links {
            for b in &lay.links {
                let same_net = a.target == b.target && a.arrow == b.arrow;
                if a.lane != b.lane || same_net {
                    continue;
                }
                let (alo, ahi) = (a.row.min(a.target), a.row.max(a.target));
                let (blo, bhi) = (b.row.min(b.target), b.row.max(b.target));
                assert!(ahi < blo || bhi < alo, "{name}: lane {} overlaps", a.lane);
            }
        }
        for link in &lay.links {
            assert!(link.x >= lay.lane0 && link.x < lay.width, "{name}");
            assert!(
                lay.rows[link.row].label_end < lay.lane0,
                "{name}: label crosses lanes"
            );
        }
    }
}

#[test]
fn folding_a_state_hides_its_contents_and_takes_their_arrows() {
    let toaster = chart(sample::TOASTER);
    let all = layout(&toaster, &Folds::new(), Options::default());
    let mut folds = Folds::new();
    folds.toggle(&key::state("heating"));
    let lay = layout(&toaster, &folds, Options::default());
    assert!(lay.find(&key::state("toasting")).is_none());
    assert!(lay.rows.len() < all.rows.len());
    let heating = lay.find(&key::state("heating")).unwrap();
    assert!(lay.rows[heating].folded);
    assert_eq!(lay.rows[heating].label, "heating …");
    // TOAST and BAKE now both end on heating: one net, one lane.
    let into: Vec<_> = lay.links.iter().filter(|l| l.target == heating).collect();
    assert_eq!(into.len(), 2);
    assert_eq!(into[0].lane, into[1].lane);
}

/// Names of the state rows drawn, folded ones suffixed with `…`.
fn drawn(c: &Statechart, folds: &Folds) -> Vec<String> {
    layout(c, folds, Options::default())
        .rows
        .iter()
        .filter(|r| r.kind == RowKind::State)
        .map(|r| r.label.clone())
        .collect()
}

#[test]
fn auto_outline_opens_the_run_path_and_compacts_what_it_leaves() {
    let toaster = chart(sample::TOASTER);
    let mut player = Player::new(&toaster, ["BAKE", "OPEN"]);
    let at = |p: &Player| drawn(&toaster, &Outline::Auto.folds(&toaster, &p.path_states()));
    assert_eq!(
        at(&player),
        ["doorClosed", "heating …", "off", "doorOpen …"]
    );
    player.forward(&toaster);
    assert_eq!(
        at(&player),
        [
            "doorClosed",
            "heating",
            "toasting …",
            "baking",
            "off …",
            "doorOpen …"
        ],
        "entering baking opens heating; off compacts"
    );
    player.forward(&toaster);
    assert_eq!(
        at(&player),
        ["doorClosed", "heating …", "off …", "doorOpen"],
        "OPEN's source stays open so its lane stays drawn"
    );
    player.back();
    assert_eq!(at(&player)[1], "heating", "stepping back reopens it");
}

#[test]
fn level_outline_folds_one_depth_and_a_hand_fold_turns_manual() {
    let toaster = chart(sample::TOASTER);
    assert_eq!(
        drawn(&toaster, &Outline::Level(1).folds(&toaster, &[])),
        ["doorClosed …", "doorOpen …"]
    );
    assert_eq!(
        drawn(&toaster, &Outline::Level(2).folds(&toaster, &[])),
        ["doorClosed", "heating …", "off …", "doorOpen"]
    );
    let mut outline = Outline::Auto;
    outline.toggle(&toaster, &["off"], &key::state("heating"));
    let Outline::Manual(folds) = &outline else {
        panic!("a hand fold leaves auto")
    };
    assert_eq!(
        drawn(&toaster, folds),
        [
            "doorClosed",
            "heating",
            "toasting …",
            "baking …",
            "off",
            "doorOpen …"
        ]
    );
}

#[test]
fn rows_follow_the_outline_order() {
    let toaster = chart(sample::TOASTER);
    let lay = layout(&toaster, &Folds::new(), Options::default());
    let kinds: Vec<(&str, u32)> = lay
        .rows
        .iter()
        .take(9)
        .map(|r| (r.kind.as_str(), r.depth))
        .collect();
    assert_eq!(
        kinds,
        [
            ("initial", 1),
            ("state", 1),
            ("entry", 2),
            ("initial", 2),
            ("history", 2),
            ("tran", 2),
            ("tran", 2),
            ("tran", 2),
            ("tran", 2),
        ]
    );
    let heating = &lay.rows[lay.find(&key::state("heating")).unwrap()];
    assert_eq!(heating.depth, 2);
    assert_eq!(heating.super_row, lay.find(&key::state("doorClosed")));
}

#[test]
fn choice_rows_hang_from_their_transition() {
    let pelican = chart(sample::PELICAN);
    let lay = layout(&pelican, &Folds::new(), Options::default());
    let t = key::tran("pedsFlash", 0);
    let tran = lay.find(&t).unwrap();
    assert_eq!(lay.rows[tran].end, End::Choice { hidden: false });
    let nested = lay.find(&key::branch(&key::branch(&t, 0), 1)).unwrap();
    assert_eq!(lay.rows[nested].kind, RowKind::Branch);
    assert_eq!(lay.rows[nested].label, "[else]");
    assert_eq!(
        lay.path(nested),
        [nested, lay.find(&key::branch(&t, 0)).unwrap(), tran]
    );
    assert_eq!(lay.rows[nested].end, End::Internal);
}

#[test]
fn focus_on_a_segment_lights_its_path_and_its_states() {
    let pelican = chart(sample::PELICAN);
    let lay = layout(&pelican, &Folds::new(), Options::default());
    let t = key::tran("pedsFlash", 0);
    let leaf = key::branch(&t, 1);
    let marks = lay.marks(&pelican, Some(&leaf), &[], &[]);
    assert!(marks.focused);
    let hot: Vec<&str> = lay
        .rows
        .iter()
        .zip(&marks.rows)
        .filter(|(_, m)| m.hot)
        .map(|(r, _)| r.key.as_str())
        .collect();
    assert_eq!(hot, [t.as_str(), leaf.as_str()]);
    let lit: Vec<&str> = lay
        .rows
        .iter()
        .zip(&marks.rows)
        .filter(|(r, m)| m.lit && r.kind == RowKind::State)
        .map(|(r, _)| r.owner.as_deref().unwrap())
        .collect();
    assert_eq!(lit, ["operational", "pedsEnabled", "pedsFlash"]);
}

#[test]
fn run_marks_active_states_and_the_fired_path() {
    let pelican = chart(sample::PELICAN);
    let lay = layout(&pelican, &Folds::new(), Options::default());
    let (run, _) = Run::start(&pelican);
    let fired = key::branch(&key::branch(&key::tran("pedsFlash", 0), 0), 0);
    let marks = lay.marks(&pelican, None, &run.active(&pelican), &[fired]);
    assert!(!marks.focused);
    let active: Vec<&str> = lay
        .rows
        .iter()
        .zip(&marks.rows)
        .filter(|(_, m)| m.active)
        .map(|(r, _)| r.owner.as_deref().unwrap())
        .collect();
    assert_eq!(
        active,
        ["operational", "carsEnabled", "carsGreen", "carsGreenNoPed"]
    );
    assert_eq!(marks.rows.iter().filter(|m| m.fired).count(), 3);
}

#[test]
fn entering_a_parallel_state_enters_every_region() {
    let t = sample::ticket();
    let (run, init) = Run::start(&t);
    assert_eq!(
        run.leaves(),
        ["noRequest", "notRaised", "notRequested", "unset"]
    );
    assert_eq!(
        init.entered,
        [
            "Ticket",
            "Request",
            "noRequest",
            "Status",
            "notRaised",
            "Approval",
            "notRequested",
            "Resolution",
            "unset"
        ]
    );
}

#[test]
fn one_signal_moves_every_region_that_handles_it() {
    let t = sample::ticket();
    let (mut run, _) = Run::start(&t);
    let creates: Vec<_> = run
        .enabled(&t)
        .into_iter()
        .filter(|d| d.trig == "Create")
        .collect();
    assert_eq!(creates.len(), 1, "one dispatch, not one per region");
    let states: Vec<&str> = creates[0].takes.iter().map(|t| t.state.as_str()).collect();
    assert_eq!(states, ["noRequest", "notRaised"]);

    let create = take(&mut run, &t, "Create");
    assert_eq!(create.exited, ["noRequest", "notRaised"]);
    assert_eq!(create.entered, ["open", "raised", "waiting"]);
    assert_eq!(
        run.leaves(),
        ["open", "waiting", "notRequested", "unset"],
        "untouched regions stay"
    );

    take(&mut run, &t, "StartWork");
    let resolve = take(&mut run, &t, "Resolve");
    assert_eq!(
        resolve.states,
        ["open", "raised", "unset"],
        "raised handles it for working"
    );
    assert_eq!(run.leaves(), ["closed", "resolved", "notRequested", "set"]);
}

#[test]
fn a_region_handler_preempts_its_parallel_superstate() {
    let t = sample::ticket();
    let (mut run, _) = Run::start(&t);
    take(&mut run, &t, "AskApprovals");
    let archive: Vec<_> = run
        .enabled(&t)
        .into_iter()
        .filter(|d| d.trig == "Archive")
        .collect();
    assert_eq!(archive.len(), 1);
    assert_eq!(archive[0].takes.len(), 1);
    assert_eq!(
        archive[0].takes[0].state, "pending",
        "Ticket's Archive would exit the pending region"
    );
    assert!(take(&mut run, &t, "Archive").internal());

    take(&mut run, &t, "ApproverDecides");
    let archive = take(&mut run, &t, "Archive");
    assert_eq!(archive.states, ["Ticket"]);
    assert_eq!(run.leaves(), ["archived"]);
    assert_eq!(
        archive.exited.last().map(String::as_str),
        Some("Ticket"),
        "regions exit before their parent"
    );
    assert_eq!(archive.exited.len(), 9);
}

#[test]
fn deep_history_restores_a_leaf_in_every_region() {
    let t = sample::ticket();
    let (mut run, _) = Run::start(&t);
    for label in [
        "Create",
        "StartWork",
        "AskApprovals",
        "ApproverDecides",
        "Archive",
    ] {
        take(&mut run, &t, label);
    }
    let restore = take(&mut run, &t, "Restore");
    assert_eq!(run.leaves(), ["open", "working", "decided", "unset"]);
    assert_eq!(restore.entered[0], "Ticket");
    assert!(restore.entered.contains(&"raised".to_owned()));
}

#[test]
fn layout_flags_regions_and_auto_keeps_every_active_region_open() {
    let t = sample::ticket();
    let mut player = Player::new(&t, ["Create"]);
    player.forward(&t);
    let folds = Outline::Auto.folds(&t, &player.path_states());
    let lay = layout(&t, &folds, Options::default());
    let row = |name: &str| &lay.rows[lay.find(&key::state(name)).unwrap()];
    assert!(row("Ticket").parallel);
    for region in ["Request", "Status", "Approval", "Resolution"] {
        assert!(row(region).region && !row(region).folded, "{region}");
    }
    assert!(!row("raised").region);
    let marks = lay.marks(&t, None, &player.run().active(&t), &player.step().keys);
    assert_eq!(
        marks.rows.iter().filter(|m| m.fired).count(),
        2,
        "both Create rows fire"
    );
    let active = lay
        .rows
        .iter()
        .zip(&marks.rows)
        .filter(|(_, m)| m.active)
        .count();
    assert_eq!(
        active,
        1 + 4 + 4 + 1,
        "Ticket, four regions, four leaves, raised"
    );
}

mod tlc_projection {
    use super::super::lint::lint;
    use super::super::machine::{Player, Run};
    use super::super::tlc::{names_from_tla, project, read_dot, Options};
    use super::super::Statechart;

    const DOT: &str = include_str!("models/gate.dot");
    const TLA: &str = include_str!("models/gate.tla");

    fn gate() -> (super::super::tlc::Graph, super::super::tlc::Projection) {
        let graph = read_dot(DOT).expect("dump parses");
        let names = names_from_tla(TLA);
        let rename = |_: &str, v: &str| names.get(v).cloned().unwrap_or_else(|| v.to_owned());
        let projection = project(
            &graph,
            &Options {
                name: "Gate",
                regions: None,
                rename: &rename,
            },
        );
        (graph, projection)
    }

    fn tran<'a>(c: &'a Statechart, state: &str, trig: &str) -> &'a super::super::Tran {
        c.state(state)
            .unwrap()
            .trans
            .iter()
            .find(|t| t.trig == trig)
            .unwrap()
    }

    #[test]
    fn reads_states_edges_and_the_initial_state() {
        let graph = read_dot(DOT).unwrap();
        assert_eq!(graph.vars, ["status", "approval"]);
        assert_eq!(graph.states.len(), 5);
        assert_eq!(graph.edges.len(), 7);
        assert_eq!(graph.states[graph.init[0]], ["none", "none"]);
        assert_eq!(graph.values(0), ["none", "o1", "g1", "done"]);
        assert_eq!(
            graph.edges.iter().filter(|e| e.from == e.to).count(),
            2,
            "Touch self-loops"
        );
    }

    #[test]
    fn names_come_from_string_constant_definitions() {
        let names = names_from_tla(TLA);
        assert_eq!(names["o1"], "Open");
        assert_eq!(names["g1"], "Gated");
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn projects_one_region_per_variable_with_state_guards_and_shared_outcomes() {
        let (_, p) = gate();
        let c = &p.chart;
        assert!(c.state("Gate").unwrap().parallel);
        let regions: Vec<&str> = c.children("Gate").map(|s| s.name.as_str()).collect();
        assert_eq!(regions, ["status", "approval"], "most values first");
        let values: Vec<&str> = c.children("status").map(|s| s.name.as_str()).collect();
        assert_eq!(
            values,
            ["status.none", "Open", "Gated", "done"],
            "a value two variables share is qualified"
        );

        assert_eq!(
            tran(c, "Gated", "Release").when,
            [["ok"]],
            "Release needs the approval"
        );
        assert!(
            tran(c, "pending", "Decide").when.is_empty(),
            "pending only ever sits beside Gated"
        );

        let create = tran(c, "status.none", "Create");
        let outcomes: Vec<&str> = create
            .branches
            .iter()
            .map(|b| b.guard.as_deref().unwrap())
            .collect();
        assert_eq!(outcomes, ["→ Open, approval.none", "→ Gated, pending"]);
        let gated = tran(c, "approval.none", "Create");
        assert_eq!(
            gated.branches.len(),
            1,
            "approval moves only under the gated outcome"
        );
        assert_eq!(gated.branches[0].guard.as_deref(), Some("→ Gated, pending"));
    }

    #[test]
    fn the_projection_reproduces_every_tlc_step_and_nothing_else() {
        let (graph, p) = gate();
        let check = p.check(&graph);
        assert!(check.exact(), "{check:?}");
        assert_eq!(check.summary(), "7 of 7 TLC steps reproduced, 0 extra");
    }

    #[test]
    fn a_shared_outcome_moves_both_regions_or_neither() {
        let (_, p) = gate();
        let c = &p.chart;
        let (run, _) = Run::start(c);
        let labels: Vec<String> = run.enabled(c).into_iter().map(|d| d.label).collect();
        assert_eq!(
            labels,
            [
                "Create [→ Open, approval.none]",
                "Create [→ Gated, pending]"
            ]
        );
        let mut gated = run.clone();
        let d = run.enabled(c).into_iter().nth(1).unwrap();
        assert_eq!(d.takes.len(), 2);
        gated.dispatch(c, &d);
        assert_eq!(gated.leaves(), ["Gated", "pending"]);
    }

    #[test]
    fn a_failed_state_guard_withholds_the_transition() {
        let (_, p) = gate();
        let c = &p.chart;
        let waiting = Run::at(c, ["Gated", "pending"]);
        let offered: Vec<String> = waiting.enabled(c).into_iter().map(|d| d.label).collect();
        assert_eq!(offered, ["Decide"]);
        let decided = Run::at(c, ["Gated", "ok"]);
        let offered: Vec<String> = decided.enabled(c).into_iter().map(|d| d.label).collect();
        assert_eq!(offered, ["Release"]);
    }

    #[test]
    fn the_cover_script_saves_the_dead_end_for_last_and_plays() {
        let (graph, p) = gate();
        let check = p.check(&graph);
        let script = p.cover(&graph, &check, 100);
        // `done` is a sink: one run reaches 6 of the 7 steps, Create's other
        // outcome being the one left.
        assert_eq!(
            script,
            [
                "Create [→ Gated, pending]",
                "Decide",
                "Release",
                "Touch",
                "Close",
                "Touch"
            ]
        );
        let mut player = Player::new(&p.chart, script.iter().cloned());
        while player.forward(&p.chart) {}
        assert_eq!(
            player.cursor(),
            script.len(),
            "every scripted label is offered when it comes up"
        );
        assert_eq!(p.cover(&graph, &check, 2).len(), 2);
    }

    #[test]
    fn a_region_tlc_only_stutters_in_is_an_end_not_a_dead_end() {
        let (_, p) = gate();
        let found = lint(&p.chart);
        assert!(found.dead_ends.is_empty(), "{found:?}");
        assert_eq!(found.ends, ["done"]);
    }

    #[test]
    fn a_tlc_deadlock_is_a_dead_end() {
        // Without its Touch stutter, `done` has no step at all.
        let dot: String = DOT
            .lines()
            .filter(|l| !l.contains("-8085391085174266444 -> -8085391085174266444"))
            .collect::<Vec<_>>()
            .join("\n");
        let graph = read_dot(&dot).unwrap();
        let names = names_from_tla(TLA);
        let rename = |_: &str, v: &str| names.get(v).cloned().unwrap_or_else(|| v.to_owned());
        let p = project(
            &graph,
            &Options {
                name: "Gate",
                regions: None,
                rename: &rename,
            },
        );
        let found = lint(&p.chart);
        assert_eq!(found.dead_ends, ["done"]);
        assert!(found.ends.is_empty(), "{found:?}");
    }
}

mod lint_checks {
    use super::super::lint::{exits, lint, Exit};
    use super::super::{sample, Branch, State, Statechart, Target, Tran};
    use super::chart;

    fn to(state: &str) -> Option<Target> {
        Some(Target {
            state: state.to_owned(),
            via_history: false,
        })
    }

    fn state(name: &str, parent: Option<&str>, trans: Vec<Tran>) -> State {
        State {
            name: name.to_owned(),
            parent: parent.map(str::to_owned),
            trans,
            ..State::default()
        }
    }

    fn tran(trig: &str, target: Option<&str>) -> Tran {
        Tran {
            trig: trig.to_owned(),
            target: target.and_then(to),
            ..Tran::default()
        }
    }

    fn machine(states: Vec<State>) -> Statechart {
        Statechart {
            name: "m".to_owned(),
            states,
            ..Statechart::default()
        }
    }

    #[test]
    fn a_leaf_leaves_through_its_superstates_transitions() {
        let t = chart(sample::TOASTER);
        let out = exits(&t, "toasting");
        let open = Exit {
            on: "doorClosed",
            trig: "OPEN",
            to: vec!["doorOpen"],
        };
        assert!(out.contains(&open), "{out:?}");
        assert!(
            out.iter().any(|e| e.trig == "BAKE"),
            "BAKE leaves toasting for baking"
        );
        assert!(
            !out.iter().any(|e| e.trig == "TOAST"),
            "TOAST lands inside toasting"
        );
        assert!(lint(&t).dead_ends.is_empty(), "{:?}", lint(&t));
    }

    #[test]
    fn a_leaf_with_no_way_out_is_a_dead_end() {
        let m = machine(vec![
            state("a", None, vec![tran("GO", Some("b"))]),
            // A self-transition and an internal one both stay in `b`.
            state(
                "b",
                None,
                vec![tran("AGAIN", Some("b")), tran("TICK", None)],
            ),
        ]);
        assert!(exits(&m, "b").is_empty());
        let found = lint(&m);
        assert_eq!(found.dead_ends, ["b"]);
        assert!(found.ends.is_empty());
    }

    #[test]
    fn a_choice_segment_target_is_a_way_out() {
        let mut check = tran("CHECK", None);
        check.branches = vec![
            Branch {
                guard: Some("ok".to_owned()),
                target: to("a"),
                ..Branch::default()
            },
            Branch {
                guard: None,
                ..Branch::default()
            },
        ];
        let m = machine(vec![
            state("a", None, vec![tran("GO", Some("b"))]),
            state("b", None, vec![check]),
        ]);
        assert_eq!(
            exits(&m, "b"),
            [Exit {
                on: "b",
                trig: "CHECK",
                to: vec!["a"]
            }]
        );
        assert!(lint(&m).dead_ends.is_empty());
    }

    #[test]
    fn a_terminal_leaf_is_an_end_not_a_dead_end() {
        let mut done = state("done", None, Vec::new());
        done.terminal = true;
        let m = machine(vec![
            state("a", None, vec![tran("FINISH", Some("done"))]),
            done,
        ]);
        let found = lint(&m);
        assert!(found.dead_ends.is_empty());
        assert_eq!(found.ends, ["done"]);
    }

    #[test]
    fn a_terminal_leaf_no_step_reaches_is_not_an_end() {
        // A value chosen once at the start and never changed (a TLC constant).
        let mut fixed = state("fixed", None, Vec::new());
        fixed.terminal = true;
        let m = machine(vec![
            state("a", None, vec![tran("GO", Some("b"))]),
            state("b", None, vec![tran("BACK", Some("a"))]),
            fixed,
        ]);
        let found = lint(&m);
        assert_eq!(found, super::super::lint::Lint::default());
    }

    #[test]
    fn every_sample_has_a_way_out_of_every_state() {
        for s in sample::ALL {
            let found = lint(&(s.chart)());
            assert!(found.dead_ends.is_empty(), "{}: {found:?}", s.name);
        }
    }
}

#[cfg(feature = "spec-json")]
mod open_lint {
    use super::super::open::open;
    use super::super::sample;

    const DOT: &str = include_str!("models/gate.dot");
    const TLA: &str = include_str!("models/gate.tla");

    fn gate(dot: &str) -> Vec<(String, String)> {
        vec![
            ("Gate.dot".to_owned(), dot.to_owned()),
            ("Gate.tla".to_owned(), TLA.to_owned()),
        ]
    }

    #[test]
    fn a_tlc_dump_reports_its_ends_in_the_note() {
        let opened = open(&gate(DOT)).unwrap();
        assert!(opened.lint.clean());
        let note = opened.note.unwrap();
        assert!(
            note.ends_with("every state has a way out; ends here by design: done."),
            "{note}"
        );
    }

    #[test]
    fn a_deadlocked_dump_reports_a_dead_end() {
        let dot: String = DOT
            .lines()
            .filter(|l| !l.contains("-8085391085174266444 -> -8085391085174266444"))
            .collect::<Vec<_>>()
            .join("\n");
        let opened = open(&gate(&dot)).unwrap();
        assert_eq!(opened.lint.dead_ends, ["done"]);
        assert!(opened
            .note
            .unwrap()
            .contains("dead ends (no way out): done"));
    }

    #[test]
    fn a_qmodel_and_a_json_chart_are_linted_too() {
        let toaster = open(&[("toaster.qmodel".to_owned(), sample::TOASTER.to_owned())]).unwrap();
        assert!(toaster.lint.clean());
        assert_eq!(toaster.note.as_deref(), Some("every state has a way out"));

        let stuck = r#"{"name":"m","states":[{"name":"a","trans":[{"trig":"GO","target":{"state":"b"}}]},{"name":"b"}]}"#;
        let json = open(&[("m.json".to_owned(), stuck.to_owned())]).unwrap();
        assert_eq!(json.lint.dead_ends, ["b"]);
        assert_eq!(json.note.as_deref(), Some("dead ends (no way out): b"));
    }
}
