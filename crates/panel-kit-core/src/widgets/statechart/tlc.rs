//! TLA+ models as statecharts, from TLC's reachable state graph
//! (`tlc -dump dot,actionlabels states.dot`):
//! - [`read_dot`]: the dump as a [`Graph`] of variable assignments and
//!   action-labelled edges;
//! - [`project`]: one parallel region per variable, its values as states, an
//!   action's effect on a variable as a transition guarded by the values the
//!   other regions held where TLC took it ([`Tran::when`]); an action with
//!   several successors from one state becomes a choice whose outcomes are
//!   named the same in every region it moves;
//! - [`Projection::check`]: every graph state replayed on the chart, edge by
//!   edge, so a reader knows whether the chart says exactly what TLC found;
//! - [`Projection::cover`]: a script walking every reproduced edge.

use std::collections::{HashMap, HashSet, VecDeque};

use super::machine::Run;
use super::qmodel::Error;
use super::{Branch, Initial, State, Statechart, Target, Tran};

/// A reachable state graph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graph {
    /// Variable names, in the order the dump first lists them.
    pub vars: Vec<String>,
    /// Each state's value per variable, strings unquoted; file order.
    pub states: Vec<Vec<String>>,
    /// Initial states.
    pub init: Vec<usize>,
    /// Steps, in file order.
    pub edges: Vec<Edge>,
}

/// One step of the graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// Source state.
    pub from: usize,
    /// Target state.
    pub to: usize,
    /// Action name; `next` when the dump has no action labels.
    pub action: String,
}

impl Graph {
    /// Distinct values of variable `var`, in order of first appearance.
    pub fn values(&self, var: usize) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for state in &self.states {
            if !out.contains(&state[var].as_str()) {
                out.push(&state[var]);
            }
        }
        out
    }

    /// Variables that take more than one value, most values first: the
    /// region order [`project`] uses by default.
    pub fn regions_by_size(&self) -> Vec<usize> {
        let mut vars: Vec<usize> = (0..self.vars.len())
            .filter(|&v| self.values(v).len() > 1)
            .collect();
        vars.sort_by_key(|&v| std::cmp::Reverse(self.values(v).len()));
        vars
    }
}

/// The value of attribute `key` in a DOT attribute list, unescaped.
fn attr(attrs: &str, key: &str) -> Option<String> {
    let start = attrs.find(&format!("{key}=\""))? + key.len() + 2;
    let mut out = String::new();
    let mut chars = attrs[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// `/\ x = 1` lines of a node label as `(x, 1)`; strings lose their quotes.
fn assignments(label: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in label.lines() {
        let line = line.trim();
        let body = line.strip_prefix("/\\").map(str::trim_start);
        match body
            .or((out.is_empty()).then_some(line))
            .and_then(|b| b.split_once(" = "))
        {
            Some((var, value)) => out.push((var.trim().to_owned(), value.trim().to_owned())),
            None => {
                if let Some(last) = out.last_mut() {
                    last.1.push(' ');
                    last.1.push_str(line);
                }
            }
        }
    }
    for (_, value) in &mut out {
        if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            *value = inner.to_owned();
        }
    }
    out
}

/// Read TLC's `-dump dot` output (with or without `actionlabels`).
pub fn read_dot(text: &str) -> Result<Graph, Error> {
    let mut graph = Graph::default();
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut edges: Vec<(&str, &str, String, usize)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let Some((head, attrs)) = line.trim().split_once(" [") else {
            continue;
        };
        if let Some((from, to)) = head.split_once(" -> ") {
            let action = attr(attrs, "label").unwrap_or_else(|| "next".to_owned());
            edges.push((from.trim(), to.trim(), action, n + 1));
            continue;
        }
        let id = head.trim();
        if id.parse::<i64>().is_err() {
            continue;
        }
        let Some(label) = attr(attrs, "label") else {
            continue;
        };
        let pairs = assignments(&label);
        if graph.vars.is_empty() {
            graph.vars = pairs.iter().map(|(v, _)| v.clone()).collect();
        }
        let mut values = vec![String::new(); graph.vars.len()];
        for (var, value) in pairs {
            let at = graph
                .vars
                .iter()
                .position(|v| *v == var)
                .ok_or_else(|| Error {
                    line: n + 1,
                    message: format!("state assigns `{var}`, which the first state does not"),
                })?;
            values[at] = value;
        }
        if attrs.contains("filled") {
            graph.init.push(graph.states.len());
        }
        ids.insert(id, graph.states.len());
        graph.states.push(values);
    }
    for (from, to, action, line) in edges {
        let find = |id: &str| {
            ids.get(id).copied().ok_or_else(|| Error {
                line,
                message: format!("edge names unknown state {id}"),
            })
        };
        graph.edges.push(Edge {
            from: find(from)?,
            to: find(to)?,
            action,
        });
    }
    if graph.states.is_empty() {
        return Err(Error {
            line: 1,
            message: "no states in the dump".to_owned(),
        });
    }
    if graph.init.is_empty() {
        graph.init.push(0);
    }
    Ok(graph)
}

/// Display names a spec gives its string constants: every top-level
/// `Name == "value"` definition maps `value` to `Name`.
pub fn names_from_tla(tla: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in tla.lines() {
        let Some((name, rest)) = line.split_once(" == ") else {
            continue;
        };
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let rest = rest.trim_start();
        let Some(inner) = rest.strip_prefix('"') else {
            continue;
        };
        let Some(end) = inner.find('"') else { continue };
        let after = inner[end + 1..].trim_start();
        if after.is_empty() || after.starts_with("\\*") {
            out.insert(inner[..end].to_owned(), name.to_owned());
        }
    }
    out
}

/// A chart projected from a graph, with the mapping back to graph states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Projection {
    /// The chart: one parallel state, one region per variable.
    pub chart: Statechart,
    /// Graph variable of each region, in region order.
    pub regions: Vec<usize>,
    /// Per region: value -> state name.
    names: Vec<HashMap<String, String>>,
}

/// How [`project`] names and orders the chart.
pub struct Options<'a> {
    /// Chart and parallel state name.
    pub name: &'a str,
    /// Variables to draw as regions, in order; `None` for
    /// [`Graph::regions_by_size`].
    pub regions: Option<Vec<usize>>,
    /// Display name of a value of a variable.
    pub rename: &'a dyn Fn(&str, &str) -> String,
}

/// Source state indices of the edges grouped under one transition.
type Sources = Vec<usize>;

/// Project `graph` onto a parallel statechart.
pub fn project(graph: &Graph, opts: &Options<'_>) -> Projection {
    let regions = opts
        .regions
        .clone()
        .unwrap_or_else(|| graph.regions_by_size());
    let values: Vec<Vec<&str>> = regions.iter().map(|&v| graph.values(v)).collect();

    // Display names, qualified by variable where two regions share one.
    let shown: Vec<Vec<String>> = regions
        .iter()
        .zip(&values)
        .map(|(&v, vals)| {
            vals.iter()
                .map(|val| (opts.rename)(&graph.vars[v], val))
                .collect()
        })
        .collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for name in shown.iter().flatten() {
        *seen.entry(name.as_str()).or_default() += 1;
    }
    let taken: HashSet<&str> = regions
        .iter()
        .map(|&v| graph.vars[v].as_str())
        .chain([opts.name])
        .collect();
    let names: Vec<HashMap<String, String>> = regions
        .iter()
        .enumerate()
        .map(|(r, &v)| {
            values[r]
                .iter()
                .zip(&shown[r])
                .map(|(val, show)| {
                    let clash = seen[show.as_str()] > 1 || taken.contains(show.as_str());
                    let name = if clash {
                        format!("{}.{show}", graph.vars[v])
                    } else {
                        show.clone()
                    };
                    ((*val).to_owned(), name)
                })
                .collect()
        })
        .collect();
    let state_of = |r: usize, s: usize| names[r][&graph.states[s][regions[r]]].clone();

    // Outcome names for actions with several successors from one state.
    let mut successors: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
    for e in &graph.edges {
        let list = successors.entry((e.from, e.action.as_str())).or_default();
        if !list.contains(&e.to) {
            list.push(e.to);
        }
    }
    let outcome = |e: &Edge| -> Option<String> {
        let sibs = &successors[&(e.from, e.action.as_str())];
        if sibs.len() < 2 {
            return None;
        }
        let differ: Vec<String> = (0..regions.len())
            .filter(|&r| {
                sibs.iter()
                    .any(|&t| graph.states[t][regions[r]] != graph.states[e.to][regions[r]])
            })
            .map(|r| state_of(r, e.to))
            .collect();
        Some(format!("→ {}", differ.join(", ")))
    };

    // (region, from value, action) -> [(outcome, to value, sources)].
    type Entry = (Option<String>, String, Sources);
    let mut table: Vec<((usize, String, String), Vec<Entry>)> = Vec::new();
    for e in &graph.edges {
        let (from, to) = (&graph.states[e.from], &graph.states[e.to]);
        let moved: Vec<usize> = (0..regions.len())
            .filter(|&r| from[regions[r]] != to[regions[r]])
            .collect();
        let rs = if moved.is_empty() { vec![0] } else { moved };
        let label = outcome(e);
        for r in rs {
            let key = (r, from[regions[r]].clone(), e.action.clone());
            let at = table
                .iter()
                .position(|(k, _)| *k == key)
                .unwrap_or_else(|| {
                    table.push((key, Vec::new()));
                    table.len() - 1
                });
            let entries = &mut table[at].1;
            let to_val = to[regions[r]].clone();
            match entries
                .iter_mut()
                .find(|(o, t, _)| *o == label && *t == to_val)
            {
                Some(entry) => entry.2.push(e.from),
                None => entries.push((label.clone(), to_val, vec![e.from])),
            }
        }
    }

    // The values other regions held at `sources`, where narrower than what
    // they hold anywhere region `r` has value `from`.
    let hull = |r: usize, from: &str, sources: &[usize]| -> Vec<Vec<String>> {
        let mut when = Vec::new();
        for q in (0..regions.len()).filter(|&q| q != r) {
            let held = |states: &mut dyn Iterator<Item = usize>| -> Vec<&str> {
                let mut out: Vec<&str> = Vec::new();
                for s in states {
                    let v = graph.states[s][regions[q]].as_str();
                    if !out.contains(&v) {
                        out.push(v);
                    }
                }
                out
            };
            let at = held(&mut sources.iter().copied());
            let all =
                held(&mut (0..graph.states.len()).filter(|&s| graph.states[s][regions[r]] == from));
            if at.len() < all.len() {
                let mut any: Vec<&str> = at;
                any.sort_by_key(|v| values[q].iter().position(|x| x == v));
                when.push(any.iter().map(|v| names[q][*v].clone()).collect());
            }
        }
        when
    };
    let target = |r: usize, from: &str, to: &str| {
        (from != to).then(|| Target {
            state: names[r][to].clone(),
            via_history: false,
        })
    };

    let mut states = vec![State {
        name: opts.name.to_owned(),
        parallel: true,
        ..State::default()
    }];
    let init = graph.init[0];
    let mut has_step = vec![false; graph.states.len()];
    for e in &graph.edges {
        has_step[e.from] = true;
    }
    for (r, &v) in regions.iter().enumerate() {
        states.push(State {
            name: graph.vars[v].clone(),
            parent: Some(opts.name.to_owned()),
            initial: Some(Initial {
                target: state_of(r, init),
                action: None,
            }),
            ..State::default()
        });
        for val in &values[r] {
            let mut trans = Vec::new();
            for ((_, _, action), entries) in table
                .iter()
                .filter(|((tr, tv, _), _)| *tr == r && tv == val)
            {
                for (_, to, sources) in entries.iter().filter(|(o, _, _)| o.is_none()) {
                    trans.push(Tran {
                        trig: action.clone(),
                        target: target(r, val, to),
                        when: hull(r, val, sources),
                        ..Tran::default()
                    });
                }
                let chosen: Vec<&Entry> = entries.iter().filter(|(o, _, _)| o.is_some()).collect();
                if !chosen.is_empty() {
                    let all: Vec<usize> = chosen
                        .iter()
                        .flat_map(|(_, _, s)| s.iter().copied())
                        .collect();
                    trans.push(Tran {
                        trig: action.clone(),
                        branches: chosen
                            .iter()
                            .map(|(o, to, _)| Branch {
                                guard: o.clone(),
                                target: target(r, val, to),
                                ..Branch::default()
                            })
                            .collect(),
                        when: hull(r, val, &all),
                        ..Tran::default()
                    });
                }
            }
            // An end the model declares: TLC never moves this region off
            // `val`, and every graph state holding it has a step (a stutter
            // at least), so none of them is a deadlock.
            let holds = |s: usize| graph.states[s][v] == **val;
            let leaves = graph.edges.iter().any(|e| holds(e.from) && !holds(e.to));
            let deadlock = (0..graph.states.len()).any(|s| holds(s) && !has_step[s]);
            states.push(State {
                name: names[r][*val].clone(),
                parent: Some(graph.vars[v].clone()),
                trans,
                terminal: !leaves && !deadlock,
                ..State::default()
            });
        }
    }
    Projection {
        chart: Statechart {
            name: opts.name.to_owned(),
            initial: Some(Initial {
                target: opts.name.to_owned(),
                action: None,
            }),
            states,
        },
        regions,
        names,
    }
}

/// How a chart reproduces a graph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Graph edges reproduced, with the dispatch label that does it.
    pub matched: Vec<(usize, String)>,
    /// Graph edges no dispatch reproduces.
    pub missing: Vec<usize>,
    /// Dispatches with no graph edge: (source state, label, what they
    /// reach, `None` when outside the graph).
    pub extra: Vec<(usize, String, Option<usize>)>,
}

impl Check {
    /// The chart allows exactly the graph's steps.
    pub fn exact(&self) -> bool {
        self.missing.is_empty() && self.extra.is_empty()
    }

    /// `148 of 148 TLC steps reproduced, 0 extra`.
    pub fn summary(&self) -> String {
        let total = self.matched.len() + self.missing.len();
        format!(
            "{} of {total} TLC steps reproduced, {} extra",
            self.matched.len(),
            self.extra.len()
        )
    }
}

impl Projection {
    /// The chart's leaves for graph state `state`.
    pub fn leaves(&self, graph: &Graph, state: usize) -> Vec<String> {
        (0..self.regions.len())
            .map(|r| self.names[r][&graph.states[state][self.regions[r]]].clone())
            .collect()
    }

    /// Replay every graph state: what the chart offers there against the
    /// graph's edges out of it.
    pub fn check(&self, graph: &Graph) -> Check {
        let chart = &self.chart;
        let mut by_leaves: HashMap<Vec<String>, usize> = HashMap::new();
        for s in 0..graph.states.len() {
            let mut leaves = self.leaves(graph, s);
            leaves.sort();
            by_leaves.entry(leaves).or_insert(s);
        }
        let mut out = Check::default();
        let mut done: HashSet<usize> = HashSet::new();
        for s in 0..graph.states.len() {
            let run = Run::at(chart, self.leaves(graph, s));
            for d in run.enabled(chart) {
                let mut next = run.clone();
                next.dispatch(chart, &d);
                let mut leaves = next.leaves().to_vec();
                leaves.sort();
                let reached = by_leaves.get(&leaves).copied();
                let edge = graph.edges.iter().enumerate().position(|(i, e)| {
                    !done.contains(&i) && e.from == s && Some(e.to) == reached && e.action == d.trig
                });
                match edge {
                    Some(i) => {
                        done.insert(i);
                        out.matched.push((i, d.label));
                    }
                    None => {
                        let repeat = graph
                            .edges
                            .iter()
                            .any(|e| e.from == s && Some(e.to) == reached && e.action == d.trig);
                        if !repeat {
                            out.extra.push((s, d.label, reached));
                        }
                    }
                }
            }
        }
        out.missing = (0..graph.edges.len())
            .filter(|i| !done.contains(i))
            .collect();
        out.matched.sort_by_key(|(i, _)| *i);
        out
    }

    /// Dispatch labels walking the reproduced edges from the initial state
    /// until no unwalked one is reachable, at most `limit` steps. The nearest
    /// state with an unwalked edge goes next; of its unwalked edges, the one
    /// that keeps the most others reachable, so a dead end comes last.
    pub fn cover(&self, graph: &Graph, check: &Check, limit: usize) -> Vec<String> {
        let label: HashMap<usize, &str> = check
            .matched
            .iter()
            .map(|(i, l)| (*i, l.as_str()))
            .collect();
        let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
        for &i in label.keys() {
            out.entry(graph.edges[i].from).or_default().push(i);
        }
        for edges in out.values_mut() {
            edges.sort_unstable();
        }
        let none: Vec<usize> = Vec::new();
        let outgoing = |s: usize| out.get(&s).unwrap_or(&none);
        // Unwalked edges reachable from `s`.
        let reach = |s: usize, walked: &HashSet<usize>| -> usize {
            let mut seen = HashSet::from([s]);
            let mut queue = VecDeque::from([s]);
            let mut count = 0;
            while let Some(at) = queue.pop_front() {
                for &i in outgoing(at) {
                    count += usize::from(!walked.contains(&i));
                    if seen.insert(graph.edges[i].to) {
                        queue.push_back(graph.edges[i].to);
                    }
                }
            }
            count
        };
        let mut walked: HashSet<usize> = HashSet::new();
        let mut script = Vec::new();
        let mut at = graph.init[0];
        while script.len() < limit {
            // Breadth-first to the nearest state with an unwalked edge.
            let mut prev: HashMap<usize, usize> = HashMap::new();
            let mut queue = VecDeque::from([at]);
            let mut seen = HashSet::from([at]);
            let mut found = None;
            while let Some(s) = queue.pop_front() {
                if outgoing(s).iter().any(|i| !walked.contains(i)) {
                    found = Some(s);
                    break;
                }
                for &i in outgoing(s) {
                    if seen.insert(graph.edges[i].to) {
                        prev.insert(graph.edges[i].to, i);
                        queue.push_back(graph.edges[i].to);
                    }
                }
            }
            let Some(target) = found else { break };
            let mut path = Vec::new();
            let mut s = target;
            while s != at {
                let i = prev[&s];
                path.push(i);
                s = graph.edges[i].from;
            }
            path.reverse();
            let next = outgoing(target)
                .iter()
                .copied()
                .filter(|i| !walked.contains(i))
                .max_by_key(|&i| {
                    let mut after = walked.clone();
                    after.insert(i);
                    (reach(graph.edges[i].to, &after), std::cmp::Reverse(i))
                })
                .expect("found a state with an unwalked edge");
            path.push(next);
            for i in path {
                if script.len() == limit {
                    break;
                }
                walked.insert(i);
                script.push(label[&i].to_owned());
                at = graph.edges[i].to;
            }
        }
        script
    }
}
