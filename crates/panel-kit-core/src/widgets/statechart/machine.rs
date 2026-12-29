//! Running a [`Statechart`]: the active configuration, the events it handles
//! and what dispatching one does (exit and entry sets, history).
//!
//! Semantics follow UML/QP hierarchical state machines:
//! - the configuration is a set of active leaves: one, or one per region
//!   inside a [`State::parallel`](super::State::parallel) state;
//! - a signal goes to every region: each takes the transition of its
//!   innermost handling state, and one [`Dispatch`] carries all of them, so a
//!   single step can move several regions;
//! - a transition from a substate preempts a conflicting one from its
//!   superstates (one whose exit would cut across that region);
//! - a choice whose guards can all fail (no `else`) lets the signal fall
//!   through to the superstates, so their handlers stay on offer;
//! - a state guard ([`Tran::when`](super::Tran::when)) is evaluated against
//!   the configuration; a failed one also falls through;
//! - code guards are never evaluated here: each guard outcome is its own
//!   [`Dispatch`], and the caller picks one. A guard named the same in
//!   several regions is one decision: their takes agree on it, and a region
//!   that only moves under other outcomes sits that dispatch out;
//! - external transitions exit every active state below the least common
//!   ancestor of source and target (a self-transition, or one to a
//!   superstate, exits and re-enters the target; one to a substate keeps the
//!   source), then enter down to the target, entering every region of a
//!   parallel state and following initial transitions to leaves;
//! - exiting a state with history records its active substates (shallow) and
//!   leaves (deep); entering via history restores them, else takes the
//!   history's default target.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::{key, summary, Branch, HistoryKind, Statechart, Target};

/// One transition a dispatch takes, in one region.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Take {
    /// State whose transition handles the signal.
    pub state: String,
    /// Key of the transition or final choice segment taken.
    pub key: String,
    /// Guard outcome per choice level, `else` for an else segment.
    pub guards: Vec<String>,
    tran: usize,
    path: Vec<usize>,
}

/// One way the active configuration can handle a signal: a transition per
/// region that handles it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Dispatch {
    /// Signal.
    pub trig: String,
    /// Transitions taken, in region order; never empty.
    pub takes: Vec<Take>,
    /// `TRIG [guard] [guard]`, every take's guards in order.
    pub label: String,
}

/// What one dispatch (or the initial transition) did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Step {
    /// Signal; `init` for the initial transition.
    pub trig: String,
    /// Handling states, one per take; empty for the initial transition.
    pub states: Vec<String>,
    /// Keys of the transitions or segments taken.
    pub keys: Vec<String>,
    /// What was offered (`TRIG [guard]`).
    pub label: String,
    /// States exited, innermost first.
    pub exited: Vec<String>,
    /// States entered, outermost first.
    pub entered: Vec<String>,
    /// Active leaves afterwards.
    pub leaves: Vec<String>,
}

impl Step {
    /// Internal transition: nothing exited or entered.
    pub fn internal(&self) -> bool {
        self.exited.is_empty() && self.entered.is_empty()
    }
}

/// A running statechart: active leaves and recorded history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    leaves: Vec<String>,
    /// State with history -> (direct substates, leaves) active when it exited.
    history: HashMap<String, (Vec<String>, Vec<String>)>,
}

fn paths(branches: &[Branch]) -> Vec<(Vec<usize>, Vec<String>)> {
    let mut out = Vec::new();
    for (i, branch) in branches.iter().enumerate() {
        let guard = branch.guard.as_deref().map_or("else", summary).to_owned();
        if branch.branches.is_empty() {
            out.push((vec![i], vec![guard]));
        } else {
            for (mut path, mut guards) in paths(&branch.branches) {
                path.insert(0, i);
                guards.insert(0, guard.clone());
                out.push((path, guards));
            }
        }
    }
    out
}

/// Every guard can be false: no else, or a nested choice that can fail.
fn can_fall(branches: &[Branch]) -> bool {
    !branches.iter().any(|b| b.guard.is_none())
        || branches
            .iter()
            .any(|b| !b.branches.is_empty() && can_fall(&b.branches))
}

/// States from below `top` (exclusive; `None` is the root) down to `to`.
fn path_down(chart: &Statechart, top: Option<&str>, to: &str) -> Vec<String> {
    let mut down: Vec<String> = Vec::new();
    for s in chart.ancestry(to) {
        if Some(s) == top {
            break;
        }
        down.push(s.to_owned());
    }
    down.reverse();
    down
}

fn parent<'a>(chart: &'a Statechart, name: &str) -> Option<&'a str> {
    chart.state(name).and_then(|s| s.parent.as_deref())
}

/// Whether every disjunction of a state guard has an active state.
fn holds(when: &[Vec<String>], active: &HashSet<&str>) -> bool {
    when.iter()
        .all(|any| any.iter().any(|s| active.contains(s.as_str())))
}

/// The handlers one active leaf offers for each signal, innermost first.
fn offers<'a>(chart: &'a Statechart, leaf: &str, active: &HashSet<&str>) -> Vec<(&'a str, Take)> {
    let mut out = Vec::new();
    let mut closed: HashSet<&str> = HashSet::new();
    for name in chart.ancestry(leaf) {
        let Some(state) = chart.state(name) else {
            continue;
        };
        for (i, tran) in state.trans.iter().enumerate() {
            if closed.contains(tran.trig.as_str()) || !holds(&tran.when, active) {
                continue;
            }
            let tkey = key::tran(name, i);
            if tran.branches.is_empty() {
                out.push((
                    tran.trig.as_str(),
                    Take {
                        state: state.name.clone(),
                        key: tkey,
                        guards: Vec::new(),
                        tran: i,
                        path: Vec::new(),
                    },
                ));
                closed.insert(&tran.trig);
                continue;
            }
            for (path, guards) in paths(&tran.branches) {
                let key = path.iter().fold(tkey.clone(), |k, &j| key::branch(&k, j));
                out.push((
                    tran.trig.as_str(),
                    Take {
                        state: state.name.clone(),
                        key,
                        guards,
                        tran: i,
                        path,
                    },
                ));
            }
            if !can_fall(&tran.branches) {
                closed.insert(&tran.trig);
            }
        }
    }
    out
}

/// `a] [b`: a take's guards as one decision label; empty when unguarded.
fn decision(take: &Take) -> String {
    take.guards.join("] [")
}

impl Run {
    /// Take the top-level initial transition and enter down to leaves.
    pub fn start(chart: &Statechart) -> (Run, Step) {
        let mut run = Run::default();
        let mut entered = Vec::new();
        if let Some(initial) = &chart.initial {
            let path = path_down(chart, None, &initial.target);
            if let Some(top) = path.first().cloned() {
                let mut required: HashSet<String> = path.into_iter().collect();
                run.enter(chart, &top, &mut required, &mut entered);
            }
        }
        let step = Step {
            trig: "init".to_owned(),
            states: Vec::new(),
            keys: vec![key::TOP_INITIAL.to_owned()],
            label: "initial".to_owned(),
            exited: Vec::new(),
            entered,
            leaves: run.leaves.clone(),
        };
        (run, step)
    }

    /// A run sitting in `leaves`, with no history recorded: the
    /// configuration a model checker's state maps to.
    pub fn at(chart: &Statechart, leaves: impl IntoIterator<Item = impl Into<String>>) -> Run {
        let order = chart.index();
        let mut leaves: Vec<String> = leaves.into_iter().map(Into::into).collect();
        leaves.sort_by_key(|l| order.get(l.as_str()).copied().unwrap_or(usize::MAX));
        Run {
            leaves,
            history: HashMap::new(),
        }
    }

    /// The active leaves, in drawing order.
    pub fn leaves(&self) -> &[String] {
        &self.leaves
    }

    /// Active states: every leaf and its superstates, each once, innermost
    /// first per leaf.
    pub fn active(&self, chart: &Statechart) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for leaf in &self.leaves {
            for s in chart.ancestry(leaf) {
                if !out.iter().any(|o| o == s) {
                    out.push(s.to_owned());
                }
            }
        }
        out
    }

    /// Enter `s`, then its regions (parallel) or the substate on a required
    /// path, else the initial transition's target, down to leaves.
    fn enter(
        &mut self,
        chart: &Statechart,
        s: &str,
        required: &mut HashSet<String>,
        entered: &mut Vec<String>,
    ) {
        if entered.iter().any(|e| e == s) {
            return;
        }
        entered.push(s.to_owned());
        let kids: Vec<&str> = chart.children(s).map(|c| c.name.as_str()).collect();
        if kids.is_empty() {
            self.leaves.push(s.to_owned());
            return;
        }
        if chart.state(s).is_some_and(|st| st.parallel) {
            for kid in kids {
                self.enter(chart, kid, required, entered);
            }
            return;
        }
        let next = kids
            .iter()
            .copied()
            .find(|k| required.contains(*k))
            .or_else(|| {
                let initial = chart.state(s)?.initial.as_ref()?;
                if initial.target == s || !chart.contains(s, &initial.target) {
                    return None;
                }
                let path = path_down(chart, Some(s), &initial.target);
                let first = path.first()?.clone();
                required.extend(path);
                kids.iter().copied().find(|k| *k == first)
            });
        match next {
            Some(kid) => self.enter(chart, kid, required, entered),
            None => self.leaves.push(s.to_owned()),
        }
    }

    /// Every way the active configuration handles a signal, signals in the
    /// order the active states offer them.
    pub fn enabled(&self, chart: &Statechart) -> Vec<Dispatch> {
        let active_names = self.active(chart);
        let active: HashSet<&str> = active_names.iter().map(String::as_str).collect();
        let per_leaf: Vec<Vec<(&str, Take)>> = self
            .leaves
            .iter()
            .map(|l| offers(chart, l, &active))
            .collect();
        let mut trigs: Vec<&str> = Vec::new();
        for (trig, _) in per_leaf.iter().flatten() {
            if !trigs.contains(trig) {
                trigs.push(trig);
            }
        }
        let mut out = Vec::new();
        for trig in trigs {
            // One group per distinct set of options a region offers.
            let mut groups: Vec<Vec<&Take>> = Vec::new();
            for offer in &per_leaf {
                let group: Vec<&Take> = offer
                    .iter()
                    .filter(|(t, _)| *t == trig)
                    .map(|(_, take)| take)
                    .collect();
                if !group.is_empty() && !groups.contains(&group) {
                    groups.push(group);
                }
            }
            // A handler that is a superstate of another region's handler
            // would exit that region: the inner one preempts it.
            let pruned: Vec<Vec<&Take>> = groups
                .iter()
                .enumerate()
                .map(|(gi, group)| {
                    group
                        .iter()
                        .copied()
                        .filter(|take| {
                            !groups.iter().enumerate().any(|(gj, other)| {
                                gj != gi
                                    && other.iter().any(|o| {
                                        o.state != take.state
                                            && chart.contains(&take.state, &o.state)
                                    })
                            })
                        })
                        .collect()
                })
                .filter(|group: &Vec<&Take>| !group.is_empty())
                .collect();
            // A region whose every option is a guarded outcome may sit out.
            let vocab: Vec<HashSet<String>> = pruned
                .iter()
                .map(|group| {
                    group
                        .iter()
                        .map(|t| decision(t))
                        .filter(|d| !d.is_empty())
                        .collect()
                })
                .collect();
            let mut combos: Vec<Vec<(usize, &Take)>> = vec![Vec::new()];
            for (gi, group) in pruned.iter().enumerate() {
                let optional = group.iter().all(|t| !t.guards.is_empty());
                combos = combos
                    .into_iter()
                    .flat_map(|combo| {
                        let skip = optional.then(|| combo.clone());
                        group
                            .iter()
                            .map(move |take| {
                                let mut next = combo.clone();
                                if !next.iter().any(|(_, t)| t.key == take.key) {
                                    next.push((gi, *take));
                                }
                                next
                            })
                            .chain(skip)
                    })
                    .collect();
            }
            let mut seen: Vec<Vec<String>> = Vec::new();
            for combo in combos {
                let chosen: HashSet<String> = combo
                    .iter()
                    .map(|(_, t)| decision(t))
                    .filter(|d| !d.is_empty())
                    .collect();
                // A decision named in several regions is made once.
                let agrees = combo.iter().all(|(gi, t)| {
                    let own = decision(t);
                    own.is_empty() || chosen.iter().all(|d| *d == own || !vocab[*gi].contains(d))
                });
                let sat_out_rightly = (0..pruned.len())
                    .filter(|gi| !combo.iter().any(|(g, _)| g == gi))
                    .all(|gi| chosen.is_disjoint(&vocab[gi]));
                if !agrees || !sat_out_rightly {
                    continue;
                }
                let takes: Vec<Take> = combo
                    .iter()
                    .filter(|(_, take)| {
                        !combo.iter().any(|(_, o)| {
                            o.state != take.state && chart.contains(&take.state, &o.state)
                        })
                    })
                    .map(|(_, take)| (*take).clone())
                    .collect();
                let keys: Vec<String> = takes.iter().map(|t| t.key.clone()).collect();
                if takes.is_empty() || seen.contains(&keys) {
                    continue;
                }
                seen.push(keys);
                let mut label = trig.to_owned();
                let mut said: Vec<&Vec<String>> = Vec::new();
                for take in takes.iter().filter(|t| !t.guards.is_empty()) {
                    if !said.contains(&&take.guards) {
                        said.push(&take.guards);
                        for guard in &take.guards {
                            label.push_str(&format!(" [{guard}]"));
                        }
                    }
                }
                out.push(Dispatch {
                    trig: trig.to_owned(),
                    takes,
                    label,
                });
            }
        }
        out
    }

    /// Take `dispatch` (from [`Run::enabled`] on this run).
    pub fn dispatch(&mut self, chart: &Statechart, dispatch: &Dispatch) -> Step {
        let (mut exited, mut entered) = (Vec::new(), Vec::new());
        for take in &dispatch.takes {
            let tran = chart
                .state(&take.state)
                .and_then(|s| s.trans.get(take.tran));
            let mut target = tran.and_then(|t| t.target.as_ref());
            let mut branches = tran.map_or(&[][..], |t| &t.branches);
            for &j in &take.path {
                let Some(branch) = branches.get(j) else { break };
                target = branch.target.as_ref();
                branches = &branch.branches;
            }
            if let Some(target) = target {
                self.transition(chart, &take.state, target, &mut exited, &mut entered);
            }
        }
        let order = chart.index();
        self.leaves
            .sort_by_key(|l| order.get(l.as_str()).copied().unwrap_or(usize::MAX));
        Step {
            trig: dispatch.trig.clone(),
            states: dispatch.takes.iter().map(|t| t.state.clone()).collect(),
            keys: dispatch.takes.iter().map(|t| t.key.clone()).collect(),
            label: dispatch.label.clone(),
            exited,
            entered,
            leaves: self.leaves.clone(),
        }
    }

    fn transition(
        &mut self,
        chart: &Statechart,
        source: &str,
        target: &Target,
        exited: &mut Vec<String>,
        entered: &mut Vec<String>,
    ) {
        let to = target.state.as_str();
        if chart.state(to).is_none() {
            return;
        }
        let lca: Option<&str> = if source == to {
            parent(chart, source)
        } else if chart.contains(to, source) {
            parent(chart, to)
        } else if chart.contains(source, to) {
            Some(source)
        } else {
            let up = chart.ancestry(to);
            chart.ancestry(source).into_iter().find(|s| up.contains(s))
        };

        // Exit every active state below the LCA, innermost first.
        let mut out: Vec<(usize, String)> = Vec::new();
        for leaf in &self.leaves {
            for (depth, s) in chart.ancestry(leaf).into_iter().rev().enumerate() {
                if lca.is_some_and(|l| s == l || !chart.contains(l, s)) {
                    continue;
                }
                if !out.iter().any(|(_, o)| o == s) {
                    out.push((depth, s.to_owned()));
                }
            }
        }
        out.sort_by_key(|(depth, _)| std::cmp::Reverse(*depth));
        let gone: Vec<String> = out.into_iter().map(|(_, s)| s).collect();
        for s in &gone {
            if chart.state(s).is_some_and(|st| st.history.is_some()) {
                let kids: Vec<String> = gone
                    .iter()
                    .filter(|k| parent(chart, k) == Some(s.as_str()))
                    .cloned()
                    .collect();
                let leaves: Vec<String> = self
                    .leaves
                    .iter()
                    .filter(|l| chart.contains(s, l))
                    .cloned()
                    .collect();
                self.history.insert(s.clone(), (kids, leaves));
            }
        }
        self.leaves.retain(|l| !gone.contains(l));
        exited.extend(gone);

        // Enter down to the target, through its history when asked.
        let mut required: HashSet<String> = path_down(chart, lca, to).into_iter().collect();
        if let Some(history) = chart
            .state(to)
            .and_then(|s| s.history.as_ref())
            .filter(|_| target.via_history)
        {
            match (self.history.get(to), history.kind) {
                (Some((kids, _)), HistoryKind::Shallow) => required.extend(kids.iter().cloned()),
                (Some((_, leaves)), HistoryKind::Deep) => {
                    for leaf in leaves {
                        required.extend(path_down(chart, Some(to), leaf));
                    }
                }
                (None, _) => {
                    if let Some(default) =
                        history.target.as_deref().filter(|t| chart.contains(to, t))
                    {
                        required.extend(path_down(chart, Some(to), default));
                    }
                }
            }
        }
        match lca {
            Some(domain) if chart.state(domain).is_some_and(|s| s.parallel) => {
                let kids: Vec<String> = chart.children(domain).map(|c| c.name.clone()).collect();
                for kid in kids {
                    if !self.leaves.iter().any(|l| chart.contains(&kid, l)) {
                        self.enter(chart, &kid, &mut required, entered);
                    }
                }
            }
            _ => {
                if let Some(top) = path_down(chart, lca, to).first() {
                    self.enter(chart, top, &mut required, entered);
                }
            }
        }
    }
}

/// A recorded run with a cursor and an optional script: step forward and back
/// through it, play it, or branch off it by dispatching by hand.
///
/// Step `i` (`i >= 1`) took the configuration of step `i - 1` to its own;
/// step 0 is the initial transition. Stepping forward past the last recorded
/// step takes the script's next signal, `script[cursor]`, matched by
/// [`Dispatch::label`]. A hand dispatch drops the recorded future, and the
/// script beyond the cursor unless it took the scripted label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    steps: Vec<(Run, Step)>,
    cursor: usize,
    script: Vec<String>,
    playing: bool,
}

impl Player {
    /// Start `chart` with `script` queued.
    pub fn new(chart: &Statechart, script: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            steps: vec![Run::start(chart)],
            cursor: 0,
            script: script.into_iter().map(Into::into).collect(),
            playing: false,
        }
    }

    /// The run at the cursor.
    pub fn run(&self) -> &Run {
        &self.steps[self.cursor].0
    }

    /// The step that produced the run at the cursor.
    pub fn step(&self) -> &Step {
        &self.steps[self.cursor].1
    }

    /// The states the outline keeps open at the cursor: the active leaves and
    /// the states whose transitions produced them (see `Outline::Auto`).
    pub fn path_states(&self) -> Vec<&str> {
        let step = self.step();
        self.run()
            .leaves()
            .iter()
            .chain(&step.states)
            .map(String::as_str)
            .collect()
    }

    /// Every recorded step, the future past the cursor included.
    pub fn steps(&self) -> impl ExactSizeIterator<Item = &Step> {
        self.steps.iter().map(|(_, step)| step)
    }

    /// Index of the current step.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Steps the full script plays out to: recorded or scripted, whichever
    /// reaches further.
    pub fn length(&self) -> usize {
        self.steps.len().max(self.script.len() + 1)
    }

    /// Playing: the host calls [`Player::tick`] on its clock.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// What stepping forward takes: the recorded next step's label, else the
    /// scripted signal when the current configuration handles it.
    pub fn upcoming(&self, chart: &Statechart) -> Option<String> {
        if let Some((_, step)) = self.steps.get(self.cursor + 1) {
            return Some(step.label.clone());
        }
        self.scripted(chart).map(|d| d.label)
    }

    fn scripted(&self, chart: &Statechart) -> Option<Dispatch> {
        let label = self.script.get(self.cursor)?;
        self.run()
            .enabled(chart)
            .into_iter()
            .find(|d| &d.label == label)
    }

    /// One step forward; `false` at the end of the recording and script.
    pub fn forward(&mut self, chart: &Statechart) -> bool {
        if self.cursor + 1 < self.steps.len() {
            self.cursor += 1;
            return true;
        }
        match self.scripted(chart) {
            Some(dispatch) => {
                self.push(chart, &dispatch);
                true
            }
            None => false,
        }
    }

    /// One step back; `false` at the initial step.
    pub fn back(&mut self) -> bool {
        let moved = self.cursor > 0;
        self.cursor = self.cursor.saturating_sub(1);
        moved
    }

    /// Move the cursor to recorded step `index`, clamped to the recording.
    pub fn seek(&mut self, index: usize) {
        self.cursor = index.min(self.steps.len() - 1);
    }

    /// Back to the initial step and stop; the recording is kept.
    pub fn rewind(&mut self) {
        self.cursor = 0;
        self.playing = false;
    }

    /// Take `dispatch` from the current configuration.
    pub fn dispatch(&mut self, chart: &Statechart, dispatch: &Dispatch) {
        if self.script.get(self.cursor) != Some(&dispatch.label) {
            self.script.truncate(self.cursor);
        }
        self.playing = false;
        self.push(chart, dispatch);
    }

    fn push(&mut self, chart: &Statechart, dispatch: &Dispatch) {
        self.steps.truncate(self.cursor + 1);
        let mut run = self.run().clone();
        let step = run.dispatch(chart, dispatch);
        self.steps.push((run, step));
        self.cursor += 1;
    }

    /// Start playing, from the beginning when already at the end; stop when
    /// playing.
    pub fn toggle_play(&mut self, chart: &Statechart) {
        if self.playing {
            self.playing = false;
            return;
        }
        if self.upcoming(chart).is_none() {
            self.cursor = 0;
        }
        self.playing = self.upcoming(chart).is_some();
    }

    /// One clock tick while playing: step forward, stop at the end.
    pub fn tick(&mut self, chart: &Statechart) {
        if self.playing && (!self.forward(chart) || self.upcoming(chart).is_none()) {
            self.playing = false;
        }
    }
}
