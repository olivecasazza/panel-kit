//! Renderer-neutral toast model: a bounded queue of transient messages and a
//! pure reducer over it.
//!
//! Time arrives as host ticks (`ToastEvent::Tick`), never as clock reads, so
//! the same model drives the web toaster and any other renderer. Errors are
//! sticky; the other tones time out after a fixed number of ticks.

use serde::{Deserialize, Serialize};

use crate::reducer::{Refusal, RefusalReason};

/// Ticks an info toast stays up (the web toaster sends one tick per second).
pub const TICKS_INFO: u32 = 6;
/// Ticks an ok toast stays up.
pub const TICKS_OK: u32 = 4;
/// Ticks a warn toast stays up.
pub const TICKS_WARN: u32 = 10;
/// Ticks the "copied" confirmation shows after [`ToastEvent::Copied`].
pub const COPIED_TICKS: u32 = 2;
/// Toasts kept at once by [`ToastState::default`].
pub const DEFAULT_CAP: usize = 5;

/// Identifies one toast for as long as it is in the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ToastId(pub u64);

/// How urgent a toast is; picks its styling and its default dismissal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Neutral information.
    Info,
    /// A completed action.
    Ok,
    /// Something that needs attention but did not fail.
    Warn,
    /// A failure.
    Err,
}

impl Tone {
    /// The tone's lowercase name, as used in class names and JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Err => "err",
        }
    }

    /// Errors stay until dismissed; the other tones time out.
    pub fn default_dismiss(self) -> Dismiss {
        match self {
            Self::Err => Dismiss::Sticky,
            Self::Info => Dismiss::After(TICKS_INFO),
            Self::Ok => Dismiss::After(TICKS_OK),
            Self::Warn => Dismiss::After(TICKS_WARN),
        }
    }
}

/// When a toast leaves the queue without being dismissed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dismiss {
    /// Never; only an explicit dismiss removes it.
    Sticky,
    /// After this many host ticks (at least one).
    After(u32),
}

impl Dismiss {
    fn armed(self) -> Option<u32> {
        match self {
            Self::Sticky => None,
            Self::After(ticks) => Some(ticks.max(1)),
        }
    }
}

/// A host-supplied button on a toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction {
    /// Identifier the host receives when the button is pressed.
    pub id: String,
    /// Button text.
    pub label: String,
    /// Whether pressing it also closes the toast.
    pub closes: bool,
}

/// A toast to enqueue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewToast {
    /// Urgency.
    pub tone: Tone,
    /// One-line summary.
    pub title: String,
    /// Explanation; may be empty.
    pub body: String,
    /// Technical detail (method, input, stack); folded away in the view.
    pub detail: Option<String>,
    /// Host buttons, in order.
    pub actions: Vec<ToastAction>,
    /// Overrides the tone's default dismissal.
    pub dismiss: Option<Dismiss>,
}

impl NewToast {
    /// A toast with a title and nothing else.
    pub fn new(tone: Tone, title: impl Into<String>) -> Self {
        Self {
            tone,
            title: title.into(),
            body: String::new(),
            detail: None,
            actions: Vec::new(),
            dismiss: None,
        }
    }

    /// Set the explanation.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }

    /// Set the technical detail.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Add a host button that closes the toast when pressed.
    pub fn action(mut self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.actions.push(ToastAction {
            id: id.into(),
            label: label.into(),
            closes: true,
        });
        self
    }

    /// Add a host button that leaves the toast open when pressed.
    pub fn action_keep(mut self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.actions.push(ToastAction {
            id: id.into(),
            label: label.into(),
            closes: false,
        });
        self
    }

    /// Override the tone's default dismissal.
    pub fn dismiss(mut self, dismiss: Dismiss) -> Self {
        self.dismiss = Some(dismiss);
        self
    }
}

/// The text of a toast, as the host receives it with an action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToastText {
    /// One-line summary.
    pub title: String,
    /// Explanation; may be empty.
    pub body: String,
    /// Technical detail, when the toast has any.
    pub detail: Option<String>,
}

/// One toast in the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    /// Queue identity.
    pub id: ToastId,
    /// Urgency.
    pub tone: Tone,
    /// One-line summary.
    pub title: String,
    /// Explanation; may be empty.
    pub body: String,
    /// Technical detail, when the toast has any.
    pub detail: Option<String>,
    /// Host buttons, in order.
    pub actions: Vec<ToastAction>,
    /// How many identical pushes this toast stands for.
    pub count: u32,
    /// The dismissal policy in force.
    pub dismiss: Dismiss,
    left: Option<u32>,
    copied_left: u32,
}

impl Toast {
    /// Ticks until the toast expires; `None` for a sticky one.
    pub fn ticks_left(&self) -> Option<u32> {
        self.left
    }

    /// Whether the "copied" confirmation is showing.
    pub fn copied(&self) -> bool {
        self.copied_left > 0
    }

    /// What the copy button puts on the clipboard: title, body, detail.
    pub fn copy_text(&self) -> String {
        let mut text = self.title.clone();
        if !self.body.is_empty() {
            text.push('\n');
            text.push_str(&self.body);
        }
        if let Some(detail) = self.detail.as_deref().filter(|detail| !detail.is_empty()) {
            text.push_str("\n\n");
            text.push_str(detail);
        }
        text
    }

    /// The toast's text fields.
    pub fn text(&self) -> ToastText {
        ToastText {
            title: self.title.clone(),
            body: self.body.clone(),
            detail: self.detail.clone(),
        }
    }

    fn same_message(&self, new: &NewToast, dismiss: Dismiss) -> bool {
        self.tone == new.tone
            && self.title == new.title
            && self.body == new.body
            && self.detail == new.detail
            && self.actions == new.actions
            && self.dismiss == dismiss
    }
}

/// The queue of live toasts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastState {
    toasts: Vec<Toast>,
    next_id: u64,
    cap: usize,
    error_actions: Vec<ToastAction>,
    held: bool,
}

impl Default for ToastState {
    fn default() -> Self {
        Self::new(DEFAULT_CAP)
    }
}

impl ToastState {
    /// An empty queue holding at most `cap` toasts (at least one).
    pub fn new(cap: usize) -> Self {
        Self {
            toasts: Vec::new(),
            next_id: 1,
            cap,
            error_actions: Vec::new(),
            held: false,
        }
    }

    /// Host buttons the queue appends to every error toast pushed into it,
    /// whoever raised it; an action id the toast already has is not added.
    pub fn with_error_actions(mut self, actions: Vec<ToastAction>) -> Self {
        self.error_actions = actions;
        self
    }

    /// Whether timeouts are on hold (see [`ToastEvent::Hold`]).
    pub fn held(&self) -> bool {
        self.held
    }

    /// The toasts, oldest first.
    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    /// One toast by id.
    pub fn get(&self, id: ToastId) -> Option<&Toast> {
        self.toasts.iter().find(|toast| toast.id == id)
    }

    /// Whether no toast is showing.
    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    /// Whether any toast is counting down, so the host should keep ticking.
    pub fn ticking(&self) -> bool {
        self.toasts
            .iter()
            .any(|toast| toast.left.is_some() || toast.copied_left > 0)
    }
}

/// An input to [`reduce`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastEvent {
    /// Enqueue a toast; an identical live one counts up instead.
    Push(NewToast),
    /// Remove one toast.
    Dismiss(ToastId),
    /// Time passed: this many host ticks.
    Tick(u32),
    /// Hold or release the timeouts, for example while the pointer or focus
    /// is on a toast. The "copied" confirmation keeps counting down.
    Hold(bool),
    /// A host button was pressed.
    Action {
        /// The toast the button sits on.
        toast: ToastId,
        /// The button's [`ToastAction::id`].
        action: String,
    },
    /// The toast's text was put on the clipboard.
    Copied(ToastId),
}

/// A host button press the reducer accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiredAction {
    /// The toast the button sat on.
    pub toast: ToastId,
    /// The button's [`ToastAction::id`].
    pub action: String,
    /// The toast's text at the moment of the press.
    pub text: ToastText,
}

/// What one [`reduce`] call did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToastReduction {
    /// Whether anything the view shows changed.
    pub changed: bool,
    /// The toast a push showed or counted up.
    pub shown: Option<ToastId>,
    /// Toasts that left the queue, by dismissal, expiry, cap or action.
    pub removed: Vec<ToastId>,
    /// The host action to run, if the event pressed one.
    pub fired: Option<FiredAction>,
}

/// Apply one event to the queue.
pub fn reduce(state: &mut ToastState, event: ToastEvent) -> ToastReduction {
    match event {
        ToastEvent::Push(new) => push(state, new),
        ToastEvent::Dismiss(id) => dismiss(state, id),
        ToastEvent::Tick(ticks) => tick(state, ticks),
        ToastEvent::Hold(held) => {
            state.held = held;
            ToastReduction::default()
        }
        ToastEvent::Action { toast, action } => act(state, toast, &action),
        ToastEvent::Copied(id) => copied(state, id),
    }
}

fn push(state: &mut ToastState, mut new: NewToast) -> ToastReduction {
    if new.tone == Tone::Err {
        for action in &state.error_actions {
            if !new.actions.iter().any(|own| own.id == action.id) {
                new.actions.push(action.clone());
            }
        }
    }
    let dismiss = new.dismiss.unwrap_or_else(|| new.tone.default_dismiss());
    if let Some(existing) = state
        .toasts
        .iter_mut()
        .find(|toast| toast.same_message(&new, dismiss))
    {
        existing.count = existing.count.saturating_add(1);
        existing.left = dismiss.armed();
        return ToastReduction {
            changed: true,
            shown: Some(existing.id),
            ..ToastReduction::default()
        };
    }

    if state.toasts.is_empty() {
        // Whatever was held is gone; a new toast starts released.
        state.held = false;
    }
    let id = ToastId(state.next_id);
    state.next_id += 1;
    state.toasts.push(Toast {
        id,
        tone: new.tone,
        title: new.title,
        body: new.body,
        detail: new.detail,
        actions: new.actions,
        count: 1,
        dismiss,
        left: dismiss.armed(),
        copied_left: 0,
    });

    let cap = state.cap.max(1);
    let mut removed = Vec::new();
    while state.toasts.len() > cap {
        let newest = state.toasts.len() - 1;
        let at = state.toasts[..newest]
            .iter()
            .position(|toast| toast.dismiss != Dismiss::Sticky)
            .unwrap_or(0);
        removed.push(state.toasts.remove(at).id);
    }
    ToastReduction {
        changed: true,
        shown: Some(id),
        removed,
        fired: None,
    }
}

fn dismiss(state: &mut ToastState, id: ToastId) -> ToastReduction {
    match state.toasts.iter().position(|toast| toast.id == id) {
        Some(at) => {
            state.toasts.remove(at);
            ToastReduction {
                changed: true,
                removed: vec![id],
                ..ToastReduction::default()
            }
        }
        None => ToastReduction::default(),
    }
}

fn tick(state: &mut ToastState, ticks: u32) -> ToastReduction {
    let mut out = ToastReduction::default();
    if ticks == 0 {
        return out;
    }
    let held = state.held;
    state.toasts.retain_mut(|toast| {
        if let Some(left) = toast.left.filter(|_| !held) {
            if ticks >= left {
                out.removed.push(toast.id);
                return false;
            }
            toast.left = Some(left - ticks);
        }
        if toast.copied_left > 0 {
            toast.copied_left = toast.copied_left.saturating_sub(ticks);
            out.changed |= toast.copied_left == 0;
        }
        true
    });
    out.changed |= !out.removed.is_empty();
    out
}

fn act(state: &mut ToastState, toast: ToastId, action: &str) -> ToastReduction {
    let Some(at) = state.toasts.iter().position(|t| t.id == toast) else {
        return ToastReduction::default();
    };
    let Some(button) = state.toasts[at].actions.iter().find(|a| a.id == action) else {
        return ToastReduction::default();
    };
    let closes = button.closes;
    let mut out = ToastReduction {
        fired: Some(FiredAction {
            toast,
            action: button.id.clone(),
            text: state.toasts[at].text(),
        }),
        ..ToastReduction::default()
    };
    if closes {
        state.toasts.remove(at);
        out.changed = true;
        out.removed.push(toast);
    }
    out
}

fn copied(state: &mut ToastState, id: ToastId) -> ToastReduction {
    match state.toasts.iter_mut().find(|toast| toast.id == id) {
        Some(toast) => {
            toast.copied_left = COPIED_TICKS;
            ToastReduction {
                changed: true,
                ..ToastReduction::default()
            }
        }
        None => ToastReduction::default(),
    }
}

/// The error toast for input the workspace reducer refused.
pub fn refusal_toast(refusal: &Refusal) -> NewToast {
    let (code, title) = match refusal.reason {
        RefusalReason::ControlAbsent => ("control_absent", "Window control unavailable"),
        RefusalReason::UnknownPanel => ("unknown_panel", "Unknown panel"),
        RefusalReason::NothingFocused => ("nothing_focused", "No panel focused"),
    };
    NewToast::new(Tone::Err, title)
        .body(refusal.message.clone())
        .detail(format!("reason: {code}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reducer::{Refusal, RefusalReason};

    fn info(title: &str) -> NewToast {
        NewToast::new(Tone::Info, title)
    }

    fn err(title: &str) -> NewToast {
        NewToast::new(Tone::Err, title)
    }

    fn push(state: &mut ToastState, toast: NewToast) -> ToastId {
        reduce(state, ToastEvent::Push(toast))
            .shown
            .expect("a push shows a toast")
    }

    fn tick(state: &mut ToastState, n: u32) -> ToastReduction {
        reduce(state, ToastEvent::Tick(n))
    }

    #[test]
    fn push_assigns_increasing_ids_in_arrival_order() {
        let mut state = ToastState::default();
        let a = push(&mut state, info("a"));
        let b = push(&mut state, info("b"));
        assert!(a < b);
        let titles: Vec<&str> = state.toasts().iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["a", "b"]);
    }

    #[test]
    fn errors_default_to_sticky_and_other_tones_to_timed() {
        assert_eq!(Tone::Err.default_dismiss(), Dismiss::Sticky);
        assert_eq!(Tone::Info.default_dismiss(), Dismiss::After(TICKS_INFO));
        assert_eq!(Tone::Ok.default_dismiss(), Dismiss::After(TICKS_OK));
        assert_eq!(Tone::Warn.default_dismiss(), Dismiss::After(TICKS_WARN));
    }

    #[test]
    fn an_error_outlives_any_number_of_ticks() {
        let mut state = ToastState::default();
        let id = push(&mut state, err("boom"));
        assert!(!state.ticking());
        let out = tick(&mut state, u32::MAX);
        assert!(!out.changed);
        assert!(state.get(id).is_some());
    }

    #[test]
    fn a_timed_toast_expires_on_exactly_its_last_tick() {
        let mut state = ToastState::default();
        let id = push(&mut state, NewToast::new(Tone::Ok, "saved"));
        assert!(state.ticking());
        for _ in 1..TICKS_OK {
            let out = tick(&mut state, 1);
            assert!(!out.changed, "counting down shows nothing new");
        }
        assert!(state.get(id).is_some());
        let out = tick(&mut state, 1);
        assert!(out.changed);
        assert_eq!(out.removed, vec![id]);
        assert!(state.is_empty());
    }

    #[test]
    fn one_large_tick_expires_without_underflow() {
        let mut state = ToastState::default();
        push(&mut state, info("hello"));
        let out = tick(&mut state, u32::MAX);
        assert!(out.changed);
        assert!(state.is_empty());
    }

    #[test]
    fn tick_zero_changes_nothing() {
        let mut state = ToastState::default();
        let id = push(&mut state, NewToast::new(Tone::Ok, "saved"));
        let out = tick(&mut state, 0);
        assert!(!out.changed);
        assert_eq!(state.get(id).unwrap().ticks_left(), Some(TICKS_OK));
    }

    #[test]
    fn an_explicit_policy_overrides_the_tone() {
        let mut state = ToastState::default();
        let timed_error = push(&mut state, err("brief").dismiss(Dismiss::After(3)));
        let sticky_info = push(&mut state, info("pinned").dismiss(Dismiss::Sticky));
        tick(&mut state, 3);
        assert!(state.get(timed_error).is_none());
        assert!(state.get(sticky_info).is_some());
    }

    #[test]
    fn after_zero_ticks_still_lasts_one_tick() {
        let mut state = ToastState::default();
        let id = push(&mut state, info("blink").dismiss(Dismiss::After(0)));
        assert_eq!(state.get(id).unwrap().ticks_left(), Some(1));
    }

    #[test]
    fn an_identical_push_raises_the_count_instead_of_stacking() {
        let mut state = ToastState::default();
        let first = push(&mut state, err("RPC failed").body("history ITHELP-1"));
        let again = push(&mut state, err("RPC failed").body("history ITHELP-1"));
        let third = push(&mut state, err("RPC failed").body("history ITHELP-1"));
        assert_eq!(first, again);
        assert_eq!(first, third);
        assert_eq!(state.toasts().len(), 1);
        assert_eq!(state.get(first).unwrap().count, 3);
    }

    #[test]
    fn a_repeat_rearms_the_timeout() {
        let mut state = ToastState::default();
        let id = push(&mut state, info("hello"));
        tick(&mut state, TICKS_INFO - 1);
        assert_eq!(state.get(id).unwrap().ticks_left(), Some(1));
        push(&mut state, info("hello"));
        assert_eq!(state.get(id).unwrap().ticks_left(), Some(TICKS_INFO));
    }

    #[test]
    fn messages_that_differ_in_any_field_stay_separate() {
        let mut state = ToastState::new(10);
        push(&mut state, err("x").body("a"));
        push(&mut state, err("x").body("b"));
        push(&mut state, err("x").body("a").detail("d"));
        push(&mut state, err("x").body("a").action("debug", "Debug"));
        push(&mut state, NewToast::new(Tone::Warn, "x").body("a"));
        assert_eq!(state.toasts().len(), 5);
        assert!(state.toasts().iter().all(|t| t.count == 1));
    }

    #[test]
    fn dismiss_removes_the_toast_and_an_unknown_id_changes_nothing() {
        let mut state = ToastState::default();
        let id = push(&mut state, err("boom"));
        let out = reduce(&mut state, ToastEvent::Dismiss(ToastId(999)));
        assert!(!out.changed);
        assert_eq!(state.toasts().len(), 1);
        let out = reduce(&mut state, ToastEvent::Dismiss(id));
        assert!(out.changed);
        assert_eq!(out.removed, vec![id]);
        assert!(state.is_empty());
    }

    #[test]
    fn the_cap_drops_the_oldest_timed_toast_before_a_sticky_one() {
        let mut state = ToastState::new(2);
        let sticky = push(&mut state, err("keep me"));
        let timed = push(&mut state, info("old"));
        let out = reduce(&mut state, ToastEvent::Push(info("new")));
        assert_eq!(out.removed, vec![timed]);
        let ids: Vec<ToastId> = state.toasts().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![sticky, out.shown.unwrap()]);
    }

    #[test]
    fn with_only_sticky_toasts_the_cap_drops_the_oldest() {
        let mut state = ToastState::new(2);
        let oldest = push(&mut state, err("one"));
        let middle = push(&mut state, err("two"));
        let out = reduce(&mut state, ToastEvent::Push(err("three")));
        assert_eq!(out.removed, vec![oldest]);
        assert_eq!(state.toasts()[0].id, middle);
    }

    #[test]
    fn the_cap_never_drops_the_toast_being_pushed() {
        let mut state = ToastState::new(0);
        push(&mut state, err("one"));
        let latest = push(&mut state, err("two"));
        assert_eq!(state.toasts().len(), 1);
        assert_eq!(state.toasts()[0].id, latest);
    }

    #[test]
    fn an_action_reports_the_toast_text_and_closes_the_toast() {
        let mut state = ToastState::default();
        let id = push(
            &mut state,
            err("RPC failed")
                .body("history ITHELP-1")
                .detail("stack")
                .action("debug", "Debug in new thread"),
        );
        let out = reduce(
            &mut state,
            ToastEvent::Action {
                toast: id,
                action: "debug".into(),
            },
        );
        let fired = out.fired.expect("the action fires");
        assert_eq!(fired.toast, id);
        assert_eq!(fired.action, "debug");
        assert_eq!(
            fired.text,
            ToastText {
                title: "RPC failed".into(),
                body: "history ITHELP-1".into(),
                detail: Some("stack".into()),
            }
        );
        assert!(out.changed);
        assert_eq!(out.removed, vec![id]);
        assert!(state.is_empty());
    }

    #[test]
    fn a_keep_action_fires_and_leaves_the_toast_open() {
        let mut state = ToastState::default();
        let id = push(&mut state, err("boom").action_keep("retry", "Retry"));
        let out = reduce(
            &mut state,
            ToastEvent::Action {
                toast: id,
                action: "retry".into(),
            },
        );
        assert!(out.fired.is_some());
        assert!(!out.changed);
        assert!(state.get(id).is_some());
    }

    #[test]
    fn an_unknown_toast_or_action_fires_nothing() {
        let mut state = ToastState::default();
        let id = push(&mut state, err("boom").action("debug", "Debug"));
        for (toast, action) in [(ToastId(999), "debug"), (id, "nope")] {
            let out = reduce(
                &mut state,
                ToastEvent::Action {
                    toast,
                    action: action.into(),
                },
            );
            assert!(out.fired.is_none());
            assert!(!out.changed);
        }
        assert!(state.get(id).is_some());
    }

    #[test]
    fn copied_shows_for_two_ticks_even_on_a_sticky_toast() {
        let mut state = ToastState::default();
        let id = push(&mut state, err("boom"));
        assert!(!state.ticking());
        let out = reduce(&mut state, ToastEvent::Copied(id));
        assert!(out.changed);
        assert!(state.get(id).unwrap().copied());
        assert!(state.ticking());
        assert!(!tick(&mut state, 1).changed);
        assert!(state.get(id).unwrap().copied());
        assert!(tick(&mut state, 1).changed, "the confirmation clearing shows");
        assert!(!state.get(id).unwrap().copied());
        assert!(!state.ticking());
    }

    #[test]
    fn copied_for_an_unknown_toast_changes_nothing() {
        let mut state = ToastState::default();
        let out = reduce(&mut state, ToastEvent::Copied(ToastId(7)));
        assert!(!out.changed);
    }

    #[test]
    fn copy_text_is_title_then_body_then_detail() {
        let mut state = ToastState::default();
        let full = push(
            &mut state,
            err("RPC failed")
                .body("history: 500")
                .detail("method: history\ninput: {}"),
        );
        let bare = push(&mut state, info("Saved"));
        assert_eq!(
            state.get(full).unwrap().copy_text(),
            "RPC failed\nhistory: 500\n\nmethod: history\ninput: {}"
        );
        assert_eq!(state.get(bare).unwrap().copy_text(), "Saved");
    }

    #[test]
    fn a_refusal_becomes_a_sticky_error_naming_its_reason() {
        let toast = refusal_toast(&Refusal {
            reason: RefusalReason::ControlAbsent,
            message: "this surface does not offer that window-management control".into(),
        });
        assert_eq!(toast.tone, Tone::Err);
        assert_eq!(toast.title, "Window control unavailable");
        assert_eq!(
            toast.body,
            "this surface does not offer that window-management control"
        );
        assert_eq!(toast.detail.as_deref(), Some("reason: control_absent"));
        let mut state = ToastState::default();
        let id = push(&mut state, toast);
        assert_eq!(state.get(id).unwrap().dismiss, Dismiss::Sticky);
    }

    #[test]
    fn every_refusal_reason_has_its_own_title_and_code() {
        let reasons = [
            (RefusalReason::ControlAbsent, "control_absent"),
            (RefusalReason::UnknownPanel, "unknown_panel"),
            (RefusalReason::NothingFocused, "nothing_focused"),
        ];
        let mut titles = Vec::new();
        for (reason, code) in reasons {
            let toast = refusal_toast(&Refusal {
                reason,
                message: "m".into(),
            });
            assert_eq!(toast.detail, Some(format!("reason: {code}")));
            titles.push(toast.title);
        }
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), 3);
    }

    #[test]
    fn a_held_queue_keeps_its_timeouts_but_still_clears_the_copied_label() {
        let mut state = ToastState::default();
        let id = push(&mut state, NewToast::new(Tone::Ok, "saved"));
        let hold = reduce(&mut state, ToastEvent::Hold(true));
        assert!(!hold.changed, "holding shows nothing new");
        assert!(state.held());

        assert!(!tick(&mut state, TICKS_OK * 3).changed);
        assert_eq!(state.get(id).unwrap().ticks_left(), Some(TICKS_OK));

        reduce(&mut state, ToastEvent::Copied(id));
        assert!(!tick(&mut state, 1).changed);
        assert!(tick(&mut state, 1).changed, "the confirmation clears while held");
        assert!(!state.get(id).unwrap().copied());
        assert_eq!(state.get(id).unwrap().ticks_left(), Some(TICKS_OK));

        reduce(&mut state, ToastEvent::Hold(false));
        let out = tick(&mut state, TICKS_OK);
        assert_eq!(out.removed, vec![id], "released, the timeout runs");
    }

    #[test]
    fn a_hold_does_not_outlive_the_queue_it_was_set_on() {
        let mut state = ToastState::default();
        let id = push(&mut state, NewToast::new(Tone::Ok, "saved"));
        reduce(&mut state, ToastEvent::Hold(true));
        reduce(&mut state, ToastEvent::Dismiss(id));
        let next = push(&mut state, NewToast::new(Tone::Ok, "again"));
        assert!(!state.held(), "a toast pushed into an empty queue starts released");
        assert!(tick(&mut state, TICKS_OK).removed.contains(&next));
    }

    fn debug_action() -> ToastAction {
        ToastAction {
            id: "debug".into(),
            label: "Debug in new thread".into(),
            closes: true,
        }
    }

    #[test]
    fn error_actions_are_appended_to_error_toasts_only() {
        let mut state = ToastState::default().with_error_actions(vec![debug_action()]);
        let failed = push(&mut state, err("boom"));
        let fyi = push(&mut state, info("fyi"));
        assert_eq!(state.get(failed).unwrap().actions, vec![debug_action()]);
        assert!(state.get(fyi).unwrap().actions.is_empty());
    }

    #[test]
    fn an_error_that_already_names_the_action_keeps_its_own() {
        let mut state = ToastState::default().with_error_actions(vec![debug_action()]);
        let id = push(&mut state, err("boom").action("debug", "Custom label"));
        let actions = &state.get(id).unwrap().actions;
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].label, "Custom label");
    }

    #[test]
    fn repeated_errors_still_merge_with_error_actions() {
        let mut state = ToastState::default().with_error_actions(vec![debug_action()]);
        let first = push(&mut state, err("boom").body("same"));
        let again = push(&mut state, err("boom").body("same"));
        assert_eq!(first, again);
        assert_eq!(state.toasts().len(), 1);
        assert_eq!(state.get(first).unwrap().count, 2);
        assert_eq!(state.get(first).unwrap().actions.len(), 1);
    }

    #[test]
    fn a_refusal_toast_carries_the_queue_error_actions() {
        let mut state = ToastState::default().with_error_actions(vec![debug_action()]);
        let id = push(
            &mut state,
            refusal_toast(&Refusal {
                reason: RefusalReason::NothingFocused,
                message: "nothing is focused".into(),
            }),
        );
        assert_eq!(state.get(id).unwrap().actions, vec![debug_action()]);
    }
}
