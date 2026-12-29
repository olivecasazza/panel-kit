//! Example statecharts, each with a script of signals to play through it.
//!
//! The QModel files are from <https://github.com/QuantumLeaps/ai-statechart>
//! (MIT, Copyright (c) 2026 Quantum Leaps, LLC; `models/LICENSE`). The ticket
//! is built here: a help-desk request in four parallel regions.

use super::{qmodel, History, HistoryKind, Initial, State, Statechart, Target, Tran};

/// Toaster oven: shallow history, the paper's running example.
pub const TOASTER: &str = include_str!("models/toaster.qmodel");
/// PELICAN crossing: deep history and a nested choice.
pub const PELICAN: &str = include_str!("models/pelican.qmodel");
/// QHsmTst: every kind of transition, four levels of nesting.
pub const QHSMTST: &str = include_str!("models/qhsmtst.qmodel");

/// One example model and the signals its demo plays, by dispatch label.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Short name.
    pub name: &'static str,
    /// Builds the model.
    pub chart: fn() -> Statechart,
    /// [`super::machine::Dispatch::label`]s, in order.
    pub script: &'static [&'static str],
}

fn first(text: &str) -> Statechart {
    qmodel::read(text).expect("bundled sample parses").remove(0)
}

/// Every sample.
pub const ALL: [Sample; 4] = [
    Sample {
        name: "toaster",
        chart: || first(TOASTER),
        // BAKE then OPEN/CLOSE: shallow history restores heating, whose
        // initial transition picks toasting, not baking.
        script: &[
            "BAKE", "OPEN", "CLOSE", "BAKE", "OFF", "OPEN", "CLOSE", "TOAST",
        ],
    },
    Sample {
        name: "pelican",
        chart: || first(PELICAN),
        // One crossing cycle with two flashes, then OFF/ON: deep history
        // returns to the leaf that was active.
        script: &[
            "TIMEOUT",
            "PEDS_WAITING",
            "TIMEOUT",
            "TIMEOUT",
            "TIMEOUT [me->flashCtr != 0U] [Pelican_isFlashOn(me)]",
            "TIMEOUT [me->flashCtr != 0U] [else]",
            "TIMEOUT [else]",
            "TIMEOUT",
            "OFF",
            "TIMEOUT",
            "ON",
        ],
    },
    Sample {
        name: "qhsmtst",
        chart: || first(QHSMTST),
        // Every transition topology: to a sibling, self, super, sub, via a
        // choice on either side of a fall-through.
        script: &[
            "G",
            "I",
            "A",
            "B",
            "D [!me->foo]",
            "D [me->foo]",
            "E",
            "F",
            "H",
            "C",
            "B",
            "A",
            "D",
            "E",
            "H",
        ],
    },
    Sample {
        name: "ticket",
        chart: ticket,
        // Create and Resolve move several regions in one step; Archive is
        // held while an approval is pending; Restore returns every region
        // through deep history.
        script: &[
            "Create",
            "StartWork",
            "AskApprovals",
            "Archive",
            "ApproverDecides",
            "Resolve",
            "Archive",
            "Restore",
            "SendForReview",
        ],
    },
];

fn state(name: &str, parent: Option<&str>, initial: Option<&str>, trans: Vec<Tran>) -> State {
    State {
        name: name.to_owned(),
        parent: parent.map(str::to_owned),
        initial: initial.map(|target| Initial {
            target: target.to_owned(),
            action: None,
        }),
        trans,
        ..State::default()
    }
}

fn tran(trig: &str, target: &str) -> Tran {
    Tran {
        trig: trig.to_owned(),
        target: Some(Target {
            state: target.to_owned(),
            via_history: false,
        }),
        ..Tran::default()
    }
}

/// A help-desk request as four parallel regions: whether it exists, its
/// status, its approval record and its resolution. One signal moves every
/// region that handles it.
pub fn ticket() -> Statechart {
    let mut ticket = state("Ticket", None, None, vec![tran("Archive", "archived")]);
    ticket.parallel = true;
    ticket.history = Some(History {
        kind: HistoryKind::Deep,
        target: None,
    });
    let restore = Tran {
        trig: "Restore".to_owned(),
        target: Some(Target {
            state: "Ticket".to_owned(),
            via_history: true,
        }),
        ..Tran::default()
    };
    let held = Tran {
        trig: "Archive".to_owned(),
        action: Some("// held: a decision is pending".to_owned()),
        ..Tran::default()
    };
    Statechart {
        name: "Ticket".to_owned(),
        initial: Some(Initial {
            target: "Ticket".to_owned(),
            action: None,
        }),
        states: vec![
            ticket,
            state("Request", Some("Ticket"), Some("noRequest"), vec![]),
            state(
                "noRequest",
                Some("Request"),
                None,
                vec![tran("Create", "open")],
            ),
            state(
                "open",
                Some("Request"),
                None,
                vec![tran("Resolve", "closed"), tran("Withdraw", "closed")],
            ),
            state(
                "closed",
                Some("Request"),
                None,
                vec![tran("SendForReview", "open")],
            ),
            state("Status", Some("Ticket"), Some("notRaised"), vec![]),
            state(
                "notRaised",
                Some("Status"),
                None,
                vec![tran("Create", "waiting")],
            ),
            state(
                "raised",
                Some("Status"),
                Some("waiting"),
                vec![
                    tran("Resolve", "resolved"),
                    tran("Withdraw", "canceled"),
                    tran("AddToBacklog", "parked"),
                ],
            ),
            state(
                "waiting",
                Some("raised"),
                None,
                vec![tran("StartWork", "working")],
            ),
            state(
                "working",
                Some("raised"),
                None,
                vec![tran("WaitForCustomer", "waiting")],
            ),
            state(
                "parked",
                Some("raised"),
                None,
                vec![tran("StartWork", "working")],
            ),
            state(
                "resolved",
                Some("Status"),
                None,
                vec![tran("SendForReview", "working")],
            ),
            state(
                "canceled",
                Some("Status"),
                None,
                vec![tran("SendForReview", "working")],
            ),
            state("Approval", Some("Ticket"), Some("notRequested"), vec![]),
            state(
                "notRequested",
                Some("Approval"),
                None,
                vec![tran("AskApprovals", "pending")],
            ),
            state(
                "pending",
                Some("Approval"),
                None,
                vec![tran("ApproverDecides", "decided"), held],
            ),
            state("decided", Some("Approval"), None, vec![]),
            state("Resolution", Some("Ticket"), Some("unset"), vec![]),
            state(
                "unset",
                Some("Resolution"),
                None,
                vec![tran("Resolve", "set"), tran("Withdraw", "set")],
            ),
            state("set", Some("Resolution"), None, vec![]),
            state("archived", None, None, vec![restore]),
        ],
    }
}
