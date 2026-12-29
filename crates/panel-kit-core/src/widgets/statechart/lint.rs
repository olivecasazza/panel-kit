//! Shape checks on a [`Statechart`], whichever reader built it.
//!
//! A state's ways out are the transitions on it or on any superstate whose
//! target, through any choice segment, lies outside the state's subtree: in
//! a hierarchical machine a leaf handles every signal its superstates do.
//! A leaf with no way out is a dead end unless it is [`State::terminal`].
//! State guards ([`Tran::when`]) and code guards are not evaluated, so a way
//! out that can never fire still counts.

use super::{Branch, Statechart, Target, Tran};

/// A transition that takes a state out of its own subtree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exit<'a> {
    /// State the transition is declared on: the state or a superstate.
    pub on: &'a str,
    /// Its trigger.
    pub trig: &'a str,
    /// Its targets outside the subtree, in segment order.
    pub to: Vec<&'a str>,
}

/// What [`lint`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lint {
    /// Leaves with no way out that are not terminal: the machine is stuck there.
    pub dead_ends: Vec<String>,
    /// Terminal leaves a step reaches and no step leaves: where the model
    /// says it stops.
    pub ends: Vec<String>,
}

impl Lint {
    /// No dead ends.
    pub fn clean(&self) -> bool {
        self.dead_ends.is_empty()
    }

    /// `dead ends: b, c` or `every state has a way out`, then the ends.
    pub fn summary(&self) -> String {
        let mut out = if self.dead_ends.is_empty() {
            "every state has a way out".to_owned()
        } else {
            format!("dead ends (no way out): {}", self.dead_ends.join(", "))
        };
        if !self.ends.is_empty() {
            out.push_str(&format!("; ends here by design: {}", self.ends.join(", ")));
        }
        out
    }
}

/// The ways out of `state`, own transitions first, then each superstate's.
pub fn exits<'a>(chart: &'a Statechart, state: &str) -> Vec<Exit<'a>> {
    let mut out = Vec::new();
    for on in chart.ancestry(state) {
        let Some(owner) = chart.state(on) else {
            continue;
        };
        for tran in &owner.trans {
            let to: Vec<&str> = targets(tran)
                .filter(|t| !chart.contains(state, t))
                .collect();
            if !to.is_empty() {
                out.push(Exit {
                    on: &owner.name,
                    trig: &tran.trig,
                    to,
                });
            }
        }
    }
    out
}

/// Dead ends and ends among the leaves of `chart`. A terminal leaf no
/// transition targets (a value fixed at the start) is neither.
pub fn lint(chart: &Statechart) -> Lint {
    let reached: Vec<&str> = chart
        .states
        .iter()
        .flat_map(|s| s.trans.iter().flat_map(targets))
        .collect();
    let mut found = Lint::default();
    for leaf in chart
        .states
        .iter()
        .filter(|s| chart.children(&s.name).next().is_none())
    {
        if !exits(chart, &leaf.name).is_empty() {
            continue;
        }
        if !leaf.terminal {
            found.dead_ends.push(leaf.name.clone());
        } else if reached.contains(&leaf.name.as_str()) {
            found.ends.push(leaf.name.clone());
        }
    }
    found
}

/// Every target `tran` can reach, through nested choice segments.
fn targets(tran: &Tran) -> Box<dyn Iterator<Item = &str> + '_> {
    if tran.branches.is_empty() {
        Box::new(tran.target.iter().map(|t: &Target| t.state.as_str()))
    } else {
        Box::new(tran.branches.iter().flat_map(branch_targets))
    }
}

fn branch_targets(branch: &Branch) -> Box<dyn Iterator<Item = &str> + '_> {
    if branch.branches.is_empty() {
        Box::new(branch.target.iter().map(|t: &Target| t.state.as_str()))
    } else {
        Box::new(branch.branches.iter().flat_map(branch_targets))
    }
}
