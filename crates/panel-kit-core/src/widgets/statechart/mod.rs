//! Hierarchical state machines drawn in the Linear Statechart Notation
//! (M. Samek, <https://doi.org/10.5281/zenodo.24519410>): one row per state
//! and per behavior, nesting by indentation, every transition a vertical lane
//! ending on its target state's rail. The drawing is computed from the model,
//! which stores no geometry.
//!
//! - [`Statechart`]: the model; [`qmodel::read`] loads it from QModel XML,
//!   [`tlc::project`] from a TLA+ model's TLC state graph; `open::open`
//!   (feature `spec-json`) reads either, or `Statechart` JSON, from files.
//! - [`layout::layout`]: rows, lanes and nesting guides in character cells;
//!   [`layout::Outline`] picks the folds.
//! - [`machine::Run`]: the active configuration (one leaf per region), the
//!   events it handles, and dispatch with exit/entry sets and history;
//!   [`machine::Player`] records, plays and rewinds a run.
//! - [`lint::lint`]: states with no way out, own or inherited from a
//!   superstate; [`lint::exits`] lists a state's ways out.

pub mod layout;
pub mod lint;
pub mod machine;
#[cfg(feature = "spec-json")]
pub mod open;
pub mod qmodel;
pub mod sample;
pub mod tlc;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// One state machine.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Statechart {
    /// Owning class name.
    pub name: String,
    /// Top-level initial transition.
    #[serde(default)]
    pub initial: Option<Initial>,
    /// Every state, flat; nesting is [`State::parent`]. Order is drawing order.
    #[serde(default)]
    pub states: Vec<State>,
}

/// One state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Unique name.
    pub name: String,
    /// Superstate name; `None` at top level.
    #[serde(default)]
    pub parent: Option<String>,
    /// Orthogonal: every direct substate is a region, all active at once.
    #[serde(default)]
    pub parallel: bool,
    /// Entry action.
    #[serde(default)]
    pub entry: Option<String>,
    /// Exit action.
    #[serde(default)]
    pub exit: Option<String>,
    /// Initial transition into a substate.
    #[serde(default)]
    pub initial: Option<Initial>,
    /// History pseudostate.
    #[serde(default)]
    pub history: Option<History>,
    /// Transitions, in evaluation order.
    #[serde(default)]
    pub trans: Vec<Tran>,
    /// An intended end: the machine may stay here for good, so [`lint`]
    /// reports it as an end rather than a dead end.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub terminal: bool,
}

/// An initial transition.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Initial {
    /// Target state name.
    pub target: String,
    /// Action code.
    #[serde(default)]
    pub action: Option<String>,
}

/// Shallow history restores the last direct substate, deep the last leaf.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryKind {
    /// `H`.
    Shallow,
    /// `H*`.
    Deep,
}

impl HistoryKind {
    /// `H` or `H*`.
    pub fn mark(self) -> &'static str {
        match self {
            HistoryKind::Shallow => "H",
            HistoryKind::Deep => "H*",
        }
    }
}

/// A history pseudostate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    /// Shallow or deep.
    pub kind: HistoryKind,
    /// Default target when nothing is recorded yet.
    #[serde(default)]
    pub target: Option<String>,
}

/// Where a transition or choice segment goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// Target state name.
    pub state: String,
    /// Enter through the target's history pseudostate.
    #[serde(default)]
    pub via_history: bool,
}

/// A triggered transition. Without a target and branches it is internal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tran {
    /// Event signal.
    pub trig: String,
    /// Target; ignored when `branches` is non-empty.
    #[serde(default)]
    pub target: Option<Target>,
    /// Action code.
    #[serde(default)]
    pub action: Option<String>,
    /// Choice segments, in evaluation order.
    #[serde(default)]
    pub branches: Vec<Branch>,
    /// State guard: offered only while, for every inner list, one of its
    /// states is active (`[[a, b], [c]]` reads `(in a or in b) and in c`).
    /// Unlike code guards it is evaluated; a failed one lets the signal fall
    /// through to the superstates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Vec<String>>,
}

/// A choice segment: `[guard]`, or `[else]` when `guard` is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Branch {
    /// Guard code; `None` is the else segment.
    #[serde(default)]
    pub guard: Option<String>,
    /// Target; ignored when `branches` is non-empty.
    #[serde(default)]
    pub target: Option<Target>,
    /// Action code.
    #[serde(default)]
    pub action: Option<String>,
    /// Nested choice segments.
    #[serde(default)]
    pub branches: Vec<Branch>,
}

/// Stable keys of the model's elements, shared by layout rows and dispatch.
pub mod key {
    /// The top-level initial transition.
    pub const TOP_INITIAL: &str = "init";

    /// A state.
    pub fn state(name: &str) -> String {
        format!("s/{name}")
    }
    /// A state's entry action.
    pub fn entry(name: &str) -> String {
        format!("s/{name}/entry")
    }
    /// A state's exit action.
    pub fn exit(name: &str) -> String {
        format!("s/{name}/exit")
    }
    /// A state's initial transition.
    pub fn initial(name: &str) -> String {
        format!("s/{name}/init")
    }
    /// A state's history pseudostate.
    pub fn history(name: &str) -> String {
        format!("s/{name}/hist")
    }
    /// Transition `index` of a state.
    pub fn tran(name: &str, index: usize) -> String {
        format!("s/{name}/t{index}")
    }
    /// Choice segment `index` under the transition or segment `parent`.
    pub fn branch(parent: &str, index: usize) -> String {
        format!("{parent}/b{index}")
    }
}

/// The text after `//` when the first line of `code` is a comment.
pub fn brief(code: &str) -> Option<&str> {
    code.lines()
        .next()
        .and_then(|line| line.trim_start().strip_prefix("//"))
        .map(str::trim)
}

/// First non-blank line of `code`, trimmed.
pub fn first_line(code: &str) -> &str {
    code.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
}

/// A guard or action as one short line: its brief, else its first line.
pub fn summary(code: &str) -> &str {
    brief(code).unwrap_or_else(|| first_line(code))
}

impl Statechart {
    /// Index of every state by name.
    pub fn index(&self) -> HashMap<&str, usize> {
        self.states
            .iter()
            .enumerate()
            .map(|(i, s)| (s.name.as_str(), i))
            .collect()
    }

    /// The state called `name`.
    pub fn state(&self, name: &str) -> Option<&State> {
        self.states.iter().find(|s| s.name == name)
    }

    /// `name` and its superstates, innermost first. Stops at an unknown
    /// parent or a cycle.
    pub fn ancestry(&self, name: &str) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        let mut at = self.state(name);
        while let Some(state) = at {
            if out.contains(&state.name.as_str()) {
                break;
            }
            out.push(&state.name);
            at = state.parent.as_deref().and_then(|p| self.state(p));
        }
        out
    }

    /// Whether `ancestor` is `name` or one of its superstates.
    pub fn contains(&self, ancestor: &str, name: &str) -> bool {
        self.ancestry(name).contains(&ancestor)
    }

    /// Direct substates of `name`, in drawing order.
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a State> + 'a {
        self.states
            .iter()
            .filter(move |s| s.parent.as_deref() == Some(name) && s.name != name)
    }
}
