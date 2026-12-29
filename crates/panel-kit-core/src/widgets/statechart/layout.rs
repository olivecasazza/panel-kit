//! Linear Statechart Notation layout in character cells: x in columns, y in
//! rows. A painter scales cells to pixels (web) or draws them as terminal
//! cells; every decision about what goes where is made here.
//!
//! Rules (Section 2 of the paper):
//! - one row per state, then under it its entry, exit, initial, history and
//!   transitions, then its substates one level deeper;
//! - every state has a rail right of its name; a transition leaves its row,
//!   runs in a vertical lane and ends with an arrowhead on the target's rail;
//! - transitions ending at the same place share one lane (a net); nets pack
//!   first-fit into lanes, shortest span first;
//! - a folded state hides its contents and takes the arrows of every state
//!   inside it.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Serialize;

use super::{key, summary, Branch, HistoryKind, Statechart, Target, Tran};

/// Left margin in cells.
pub const MARGIN: u32 = 1;
/// Indentation per nesting level in cells.
pub const INDENT: u32 = 3;
/// Width of the marker slot (fold triangle, initial dot, H, diamond).
pub const LEAD: u32 = 2;
/// Distance between lanes in cells.
pub const LANE_GAP: u32 = 2;
/// Minimum x of the first lane, so short models still read as a diagram.
pub const MIN_LANE0: u32 = 24;
/// Length of an internal or unresolved transition's stub in cells.
pub const STUB: u32 = 4;

/// Pixel backends' cell width in px (13px monospace advance).
pub const CELL_PX: f32 = 7.8;
/// Pixel backends' row height in px.
pub const ROW_PX: f32 = 22.0;
/// Pixel backends' space above the first and below the last row in px.
pub const PAD_PX: f32 = 10.0;
/// Pixel backends' gap between a label and the line leaving it, in px.
/// A real padding on the label's own scale, not a hairline: arrows must not
/// read as glued to the text they leave.
pub const GAP_PX: f32 = PAD_PX;

/// What a row stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    /// A state: name and rail.
    State,
    /// A state's entry action.
    Entry,
    /// A state's exit action.
    Exit,
    /// An initial transition.
    Initial,
    /// A history pseudostate with its default transition.
    History,
    /// A triggered transition.
    Tran,
    /// A choice segment.
    Branch,
}

impl RowKind {
    /// Snake-case name (`data-kind`).
    pub fn as_str(self) -> &'static str {
        match self {
            RowKind::State => "state",
            RowKind::Entry => "entry",
            RowKind::Exit => "exit",
            RowKind::Initial => "initial",
            RowKind::History => "history",
            RowKind::Tran => "tran",
            RowKind::Branch => "branch",
        }
    }

    /// Initial, history, transition or choice segment.
    pub fn is_transition(self) -> bool {
        matches!(
            self,
            RowKind::Initial | RowKind::History | RowKind::Tran | RowKind::Branch
        )
    }
}

/// How a transition row ends right of its label.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "end", rename_all = "snake_case")]
pub enum End {
    /// Not a transition, or no target to draw.
    None,
    /// Index into [`Layout::links`].
    Link {
        /// Link index.
        link: usize,
    },
    /// Internal transition: a stub ending in a square.
    Internal,
    /// Target names no state: a stub and `? name`.
    Unresolved {
        /// The unknown target.
        target: String,
    },
    /// The row splits into choice segments below it; `hidden` when folded.
    Choice {
        /// Segments are folded away.
        hidden: bool,
    },
}

/// One row of the outline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    /// Stable element key (see [`super::key`]).
    pub key: String,
    /// What the row stands for.
    pub kind: RowKind,
    /// Nesting level; top-level states are 1.
    pub depth: u32,
    /// The state the row belongs to (itself for a state row); `None` for the
    /// top-level initial transition.
    pub owner: Option<String>,
    /// Name, trigger, `[guard]` or `entry`/`exit`; `…` appended when folded.
    pub label: String,
    /// ` / action` text, possibly empty.
    pub action: String,
    /// Action is a brief (`// text`), not code.
    pub brief: bool,
    /// Full guard and action code for a tooltip.
    pub tip: Option<String>,
    /// Has something to fold (a state with contents, a choice).
    pub foldable: bool,
    /// Folded.
    pub folded: bool,
    /// States: orthogonal, its substates are regions active together.
    pub parallel: bool,
    /// States: a region, a direct substate of a parallel state.
    pub region: bool,
    /// `H` or `H*` on a history row.
    pub history: Option<HistoryKind>,
    /// Choice segments: the row of the transition or segment it hangs from.
    pub parent_row: Option<usize>,
    /// States: the superstate's row; `None` for a top-level state.
    pub super_row: Option<usize>,
    /// Row start (marker slot) in cells.
    pub x: u32,
    /// Label start in cells.
    pub text_x: u32,
    /// First cell after label and action.
    pub label_end: u32,
    /// How a transition row ends.
    pub end: End,
}

impl Row {
    /// Cells of `label` + `action`.
    pub fn text_cells(&self) -> u32 {
        cells(&self.label) + cells(&self.action)
    }
}

/// What an arrow ends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrow {
    /// The target state's rail.
    Rail,
    /// The target's history marker; `None` when the target has no history.
    History(Option<HistoryKind>),
}

/// One transition drawn as a lane.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    /// Source row.
    pub row: usize,
    /// Target state row (the topmost folded state around the target).
    pub target: usize,
    /// Lane index, 0 leftmost.
    pub lane: u32,
    /// Lane x in cells.
    pub x: u32,
    /// What the arrow ends on.
    pub arrow: Arrow,
    /// Joins a shared lane in its middle: draw a junction dot.
    pub junction: bool,
}

/// The laid-out statechart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Layout {
    /// Rows top to bottom.
    pub rows: Vec<Row>,
    /// Transitions with a lane, painted after the rows.
    pub links: Vec<Link>,
    /// Number of lanes.
    pub lanes: u32,
    /// x of lane 0 in cells.
    pub lane0: u32,
    /// Total width in cells; rails end one cell before it.
    pub width: u32,
}

/// Folded states and choices, by key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folds(BTreeSet<String>);

impl Folds {
    /// Nothing folded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether `key` is folded.
    pub fn contains(&self, key: &str) -> bool {
        self.0.contains(key)
    }

    /// Fold or unfold `key`.
    pub fn toggle(&mut self, key: &str) {
        if !self.0.remove(key) {
            self.0.insert(key.to_owned());
        }
    }

    /// Unfold everything.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Fold every state at `depth` (top level is 1) that has contents, unfold
    /// everything else: the outline level `depth` of the paper's demo.
    pub fn level(chart: &Statechart, depth: u32) -> Self {
        Self(
            chart
                .states
                .iter()
                .filter(|s| {
                    has_contents(chart, &s.name) && chart.ancestry(&s.name).len() as u32 == depth
                })
                .map(|s| key::state(&s.name))
                .collect(),
        )
    }

    /// Fold every state that has contents except the states in `keep` and
    /// their superstates: the run's path stays open, the rest compacts.
    pub fn follow(chart: &Statechart, keep: &[&str]) -> Self {
        let open: BTreeSet<&str> = keep.iter().flat_map(|s| chart.ancestry(s)).collect();
        Self(
            chart
                .states
                .iter()
                .filter(|s| !open.contains(s.name.as_str()) && has_contents(chart, &s.name))
                .map(|s| key::state(&s.name))
                .collect(),
        )
    }
}

/// Whether the state `name` draws anything under its row: substates, entry,
/// exit, initial, history or transitions.
pub fn has_contents(chart: &Statechart, name: &str) -> bool {
    chart.state(name).is_some_and(|s| {
        s.entry.is_some()
            || s.exit.is_some()
            || s.initial.is_some()
            || s.history.is_some()
            || !s.trans.is_empty()
            || chart.children(name).next().is_some()
    })
}

/// How the outline chooses its folds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Outline {
    /// Follow the run ([`Folds::follow`]): states open as the run enters
    /// them and compact again when it leaves.
    #[default]
    Auto,
    /// Every state at this depth folded ([`Folds::level`]).
    Level(u32),
    /// Everything open.
    All,
    /// Folds chosen by hand.
    Manual(Folds),
}

impl Outline {
    /// The folds to lay out with; `keep` are the states the run is in or
    /// just left (used by [`Outline::Auto`]).
    pub fn folds(&self, chart: &Statechart, keep: &[&str]) -> Folds {
        match self {
            Outline::Auto => Folds::follow(chart, keep),
            Outline::Level(depth) => Folds::level(chart, *depth),
            Outline::All => Folds::new(),
            Outline::Manual(folds) => folds.clone(),
        }
    }

    /// Fold or unfold `key` by hand: the current folds become manual.
    pub fn toggle(&mut self, chart: &Statechart, keep: &[&str], key: &str) {
        let mut folds = self.folds(chart, keep);
        folds.toggle(key);
        *self = Outline::Manual(folds);
    }
}

/// Presentation options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Show the first line of action code when an action has no brief.
    pub actions: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { actions: true }
    }
}

/// Width of `text` in cells: one per char.
pub fn cells(text: &str) -> u32 {
    text.chars().count() as u32
}

fn action_text(code: Option<&str>, opts: Options) -> (String, bool) {
    match code {
        Some(code) => match super::brief(code) {
            Some(brief) => (format!(" / {brief}"), true),
            None if opts.actions => (format!(" / {}", super::first_line(code)), false),
            None => (String::new(), false),
        },
        None => (String::new(), false),
    }
}

fn tip(guard: Option<&str>, action: Option<&str>) -> Option<String> {
    let mut out = String::new();
    if let Some(guard) = guard {
        out.push_str(&format!("[{guard}]"));
    }
    if let Some(action) = action {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str("/ ");
        out.push_str(action);
    }
    (!out.is_empty()).then_some(out)
}

/// What a transition row points at, before resolution.
enum Goes<'a> {
    Nowhere,
    Internal,
    To(&'a Target),
    Default(&'a str),
    Choice,
}

struct Builder<'a> {
    chart: &'a Statechart,
    folds: &'a Folds,
    opts: Options,
    rows: Vec<Row>,
    goes: Vec<Goes<'a>>,
    kids: HashMap<Option<&'a str>, Vec<usize>>,
    emitted: HashSet<&'a str>,
}

impl<'a> Builder<'a> {
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        key: String,
        kind: RowKind,
        depth: u32,
        owner: Option<&str>,
        label: String,
        code: Option<&str>,
        guard: Option<&str>,
        goes: Goes<'a>,
    ) -> usize {
        let (action, brief) = action_text(code, self.opts);
        self.rows.push(Row {
            key,
            kind,
            depth,
            owner: owner.map(str::to_owned),
            label,
            action,
            brief,
            tip: tip(guard, code),
            foldable: false,
            folded: false,
            parallel: false,
            region: false,
            history: None,
            parent_row: None,
            super_row: None,
            x: 0,
            text_x: 0,
            label_end: 0,
            end: End::None,
        });
        self.goes.push(goes);
        self.rows.len() - 1
    }

    fn choice(
        &mut self,
        row: usize,
        key: &str,
        owner: &'a str,
        depth: u32,
        branches: &'a [Branch],
    ) {
        if branches.is_empty() {
            return;
        }
        let folded = self.folds.contains(key);
        self.rows[row].foldable = true;
        self.rows[row].folded = folded;
        if folded {
            return;
        }
        for (i, branch) in branches.iter().enumerate() {
            let bkey = key::branch(key, i);
            let label = match branch.guard.as_deref() {
                Some(guard) => format!("[{}]", summary(guard)),
                None => "[else]".to_owned(),
            };
            let goes = goes(&branch.branches, branch.target.as_ref());
            let at = self.push(
                bkey.clone(),
                RowKind::Branch,
                depth,
                Some(owner),
                label,
                branch.action.as_deref(),
                branch.guard.as_deref(),
                goes,
            );
            self.rows[at].parent_row = Some(row);
            self.choice(at, &bkey, owner, depth + 1, &branch.branches);
        }
    }

    fn tran(&mut self, owner: &'a str, index: usize, depth: u32, tran: &'a Tran) {
        let tkey = key::tran(owner, index);
        let label = match when_text(&tran.when, 2) {
            Some(when) => format!("{} [in {when}]", tran.trig),
            None => tran.trig.clone(),
        };
        let at = self.push(
            tkey.clone(),
            RowKind::Tran,
            depth,
            Some(owner),
            label,
            tran.action.as_deref(),
            None,
            goes(&tran.branches, tran.target.as_ref()),
        );
        if let Some(full) = when_text(&tran.when, usize::MAX) {
            let tip = self.rows[at].tip.take();
            self.rows[at].tip = Some(match tip {
                Some(rest) => format!("[in {full}]\n{rest}"),
                None => format!("[in {full}]"),
            });
        }
        self.choice(at, &tkey, owner, depth + 1, &tran.branches);
    }
}

/// A state guard as text, `a|b+3, c`: each disjunction's first `show`
/// states and how many more; `None` for no guard.
pub fn when_text(when: &[Vec<String>], show: usize) -> Option<String> {
    if when.is_empty() {
        return None;
    }
    let parts: Vec<String> = when
        .iter()
        .map(|any| {
            let mut text = any.iter().take(show).cloned().collect::<Vec<_>>().join("|");
            if any.len() > show {
                text.push_str(&format!("+{}", any.len() - show));
            }
            text
        })
        .collect();
    Some(parts.join(", "))
}

impl<'a> Builder<'a> {
    fn state(&mut self, index: usize, depth: u32, super_row: Option<usize>) {
        let chart = self.chart;
        let state = &chart.states[index];
        if !self.emitted.insert(&state.name) {
            return;
        }
        let name = state.name.as_str();
        let skey = key::state(name);
        let row = self.push(
            skey.clone(),
            RowKind::State,
            depth,
            Some(name),
            name.to_owned(),
            None,
            None,
            Goes::Nowhere,
        );
        self.rows[row].super_row = super_row;
        self.rows[row].parallel = state.parallel;
        self.rows[row].region = state
            .parent
            .as_deref()
            .and_then(|p| chart.state(p))
            .is_some_and(|p| p.parallel);
        let kids = self.kids.get(&Some(name)).cloned().unwrap_or_default();
        let has_contents = !kids.is_empty()
            || state.entry.is_some()
            || state.exit.is_some()
            || state.initial.is_some()
            || state.history.is_some()
            || !state.trans.is_empty();
        let folded = has_contents && self.folds.contains(&skey);
        self.rows[row].foldable = has_contents;
        self.rows[row].folded = folded;
        if folded {
            self.rows[row].label.push_str(" …");
            return;
        }
        let inner = depth + 1;
        for (kind, code, k) in [
            (RowKind::Entry, &state.entry, key::entry(name)),
            (RowKind::Exit, &state.exit, key::exit(name)),
        ] {
            if let Some(code) = code {
                let label = kind.as_str().to_owned();
                let at = self.push(k, kind, inner, Some(name), label, None, None, Goes::Nowhere);
                // An entry/exit row shows its whole action: brief, else code.
                let (action, brief) = action_text(Some(code), Options { actions: true });
                self.rows[at].action = action;
                self.rows[at].brief = brief;
                self.rows[at].tip = Some(code.clone());
            }
        }
        if let Some(initial) = &state.initial {
            self.push(
                key::initial(name),
                RowKind::Initial,
                inner,
                Some(name),
                String::new(),
                initial.action.as_deref(),
                None,
                Goes::Default(&initial.target),
            );
        }
        if let Some(history) = &state.history {
            let goes = history
                .target
                .as_deref()
                .map_or(Goes::Internal, Goes::Default);
            let at = self.push(
                key::history(name),
                RowKind::History,
                inner,
                Some(name),
                String::new(),
                None,
                None,
                goes,
            );
            self.rows[at].history = Some(history.kind);
        }
        for (i, tran) in state.trans.iter().enumerate() {
            self.tran(name, i, inner, tran);
        }
        for kid in kids {
            self.state(kid, inner, Some(row));
        }
    }
}

fn goes<'a>(branches: &'a [Branch], target: Option<&'a Target>) -> Goes<'a> {
    if !branches.is_empty() {
        Goes::Choice
    } else {
        target.map_or(Goes::Internal, Goes::To)
    }
}

/// Lay out `chart` with `folds` applied.
pub fn layout(chart: &Statechart, folds: &Folds, opts: Options) -> Layout {
    let index = chart.index();
    let mut kids: HashMap<Option<&str>, Vec<usize>> = HashMap::new();
    for (i, state) in chart.states.iter().enumerate() {
        let parent = state
            .parent
            .as_deref()
            .filter(|p| index.contains_key(p) && *p != state.name);
        kids.entry(parent).or_default().push(i);
    }
    let mut b = Builder {
        chart,
        folds,
        opts,
        rows: Vec::new(),
        goes: Vec::new(),
        kids,
        emitted: HashSet::new(),
    };
    if let Some(initial) = &chart.initial {
        b.push(
            key::TOP_INITIAL.to_owned(),
            RowKind::Initial,
            1,
            None,
            String::new(),
            initial.action.as_deref(),
            None,
            Goes::Default(&initial.target),
        );
    }
    for top in b.kids.get(&None).cloned().unwrap_or_default() {
        b.state(top, 1, None);
    }
    // States on a parent cycle never reach the top: draw them at top level.
    for (i, state) in chart.states.iter().enumerate() {
        let root = chart.ancestry(&state.name).last().copied();
        let on_cycle = root
            .and_then(|r| chart.state(r))
            .and_then(|r| r.parent.as_deref().filter(|p| *p != r.name))
            .is_some_and(|p| index.contains_key(p));
        if on_cycle {
            b.state(i, 1, None);
        }
    }
    let Builder { mut rows, goes, .. } = b;

    for row in rows.iter_mut() {
        row.x = MARGIN + row.depth * INDENT;
        let lead = match row.kind {
            RowKind::Entry | RowKind::Exit => 0,
            RowKind::Tran if !row.foldable => 0,
            _ => LEAD,
        };
        row.text_x = row.x + lead;
        row.label_end = row.text_x + row.text_cells();
    }

    // The state drawn for `name`: its topmost folded superstate, or itself.
    let state_rows: HashMap<&str, usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == RowKind::State)
        .filter_map(|(i, r)| r.owner.as_deref().map(|o| (o, i)))
        .collect();
    let visible = |name: &str| -> Option<usize> {
        let mut drawn = None;
        for s in chart.ancestry(name).into_iter().rev() {
            if let Some(&row) = state_rows.get(s) {
                drawn = Some(row);
                if folds.contains(&key::state(s)) && rows[row].folded {
                    break;
                }
            }
        }
        drawn
    };

    let mut links: Vec<Link> = Vec::new();
    let mut ends: Vec<End> = Vec::with_capacity(rows.len());
    for (i, goes) in goes.iter().enumerate() {
        let (state, arrow) = match goes {
            Goes::Nowhere => {
                ends.push(End::None);
                continue;
            }
            Goes::Internal => {
                ends.push(End::Internal);
                continue;
            }
            Goes::Choice => {
                ends.push(End::Choice {
                    hidden: rows[i].folded,
                });
                continue;
            }
            Goes::Default(name) => (*name, Arrow::Rail),
            Goes::To(t) if t.via_history => (
                t.state.as_str(),
                Arrow::History(
                    chart
                        .state(&t.state)
                        .and_then(|s| s.history.as_ref())
                        .map(|h| h.kind),
                ),
            ),
            Goes::To(t) => (t.state.as_str(), Arrow::Rail),
        };
        match visible(state) {
            Some(target) => {
                ends.push(End::Link { link: links.len() });
                links.push(Link {
                    row: i,
                    target,
                    lane: 0,
                    x: 0,
                    arrow,
                    junction: false,
                });
            }
            None => ends.push(End::Unresolved {
                target: state.to_owned(),
            }),
        }
    }
    for (row, end) in rows.iter_mut().zip(ends) {
        row.end = end;
    }

    // Nets: links ending at the same place share a lane.
    let mut nets: Vec<(usize, bool, usize, usize, Vec<usize>)> = Vec::new();
    for (li, link) in links.iter().enumerate() {
        let via = matches!(link.arrow, Arrow::History(_));
        let lo = link.row.min(link.target);
        let hi = link.row.max(link.target);
        match nets.iter_mut().find(|n| n.0 == link.target && n.1 == via) {
            Some(net) => {
                net.2 = net.2.min(lo);
                net.3 = net.3.max(hi);
                net.4.push(li);
            }
            None => nets.push((link.target, via, lo, hi, vec![li])),
        }
    }
    nets.sort_by_key(|n| (n.3 - n.2, n.2));
    let mut lanes: Vec<Vec<(usize, usize)>> = Vec::new();
    for (_, _, lo, hi, members) in &nets {
        let free = lanes
            .iter()
            .position(|lane| lane.iter().all(|&(l, h)| *hi < l || *lo > h));
        let lane = free.unwrap_or_else(|| {
            lanes.push(Vec::new());
            lanes.len() - 1
        });
        lanes[lane].push((*lo, *hi));
        for &li in members {
            let link = &mut links[li];
            link.lane = lane as u32;
            link.junction = members.len() > 1 && link.row > *lo && link.row < *hi;
        }
    }

    let stub_end = |row: &Row| match &row.end {
        End::Internal => row.label_end + 1 + STUB + 1,
        End::Unresolved { target } => row.label_end + 1 + STUB + 3 + cells(target),
        _ => row.label_end,
    };
    let text_max = rows.iter().map(stub_end).max().unwrap_or(0);
    let lane0 = (text_max + 3).max(MIN_LANE0);
    for link in links.iter_mut() {
        link.x = lane0 + link.lane * LANE_GAP;
    }
    let lane_count = lanes.len() as u32;
    let width = (lane0 + lane_count.max(1) * LANE_GAP + 2).max(text_max + 3);
    Layout {
        rows,
        links,
        lanes: lane_count,
        lane0,
        width,
    }
}

/// Highlight state of one row for painting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Mark {
    /// In the focused path (transition rows) or the focused state's own
    /// transitions.
    pub hot: bool,
    /// The focused element's state or one of its superstates (state, entry
    /// and exit rows).
    pub lit: bool,
    /// Part of the run's active configuration (state rows).
    pub active: bool,
    /// On the path of the last transition the run took.
    pub fired: bool,
}

/// Per-row highlight, and whether a focus dims everything unmarked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Marks {
    /// One per row.
    pub rows: Vec<Mark>,
    /// A row is focused: unmarked rows dim.
    pub focused: bool,
}

impl Layout {
    /// Pixel size of the painted chart: every cell column plus an 8px
    /// margin for the arrowheads, every row plus [`PAD_PX`] above and below.
    pub fn size_px(&self) -> (f32, f32) {
        (
            self.width as f32 * CELL_PX + 8.0,
            PAD_PX * 2.0 + self.rows.len() as f32 * ROW_PX,
        )
    }

    /// Row index of `key`.
    pub fn find(&self, key: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.key == key)
    }

    /// `row` and the transition or segments it hangs from, bottom up.
    pub fn path(&self, row: usize) -> Vec<usize> {
        let mut out = vec![row];
        let mut at = self.rows[row].parent_row;
        while let Some(parent) = at {
            out.push(parent);
            at = self.rows[parent].parent_row;
        }
        out
    }

    /// Highlights for `focus` (hovered or selected key), the run's `active`
    /// states and the keys of the transitions or segments `fired` last (one
    /// per region that moved).
    ///
    /// Focus on a transition row lights its path, its choice segments and
    /// its state with every superstate; focus on a state (or its entry/exit)
    /// lights the state with its superstates and its own transitions.
    pub fn marks(
        &self,
        chart: &Statechart,
        focus: Option<&str>,
        active: &[String],
        fired: &[String],
    ) -> Marks {
        let mut rows = vec![Mark::default(); self.rows.len()];
        let focused = focus.and_then(|key| self.find(key));
        if let Some(at) = focused {
            let row = &self.rows[at];
            if row.kind.is_transition() {
                for p in self.path(at) {
                    rows[p].hot = true;
                }
                for (i, other) in self.rows.iter().enumerate() {
                    if other.kind == RowKind::Branch && self.path(i).contains(&at) {
                        rows[i].hot = true;
                    }
                }
            } else {
                for (i, other) in self.rows.iter().enumerate() {
                    if other.kind.is_transition() && other.owner == row.owner {
                        rows[i].hot = true;
                    }
                }
            }
            if let Some(owner) = row.owner.as_deref() {
                let supers = chart.ancestry(owner);
                for (i, other) in self.rows.iter().enumerate() {
                    if matches!(other.kind, RowKind::State | RowKind::Entry | RowKind::Exit)
                        && other.owner.as_deref().is_some_and(|o| supers.contains(&o))
                    {
                        rows[i].lit = true;
                    }
                }
            }
        }
        for (i, row) in self.rows.iter().enumerate() {
            if row.kind == RowKind::State && row.owner.as_ref().is_some_and(|o| active.contains(o))
            {
                rows[i].active = true;
            }
        }
        for at in fired.iter().filter_map(|key| self.find(key)) {
            for p in self.path(at) {
                rows[p].fired = true;
            }
        }
        Marks {
            rows,
            focused: focused.is_some(),
        }
    }
}
