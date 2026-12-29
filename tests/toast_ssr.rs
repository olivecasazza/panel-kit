//! The toaster's real SSR output: live-region semantics (an error is an
//! alert, the rest are status), a copy and a dismiss button on every toast,
//! host action buttons, the repeat count, the folded detail, the copied
//! state, and a stylesheet rule for every class the markup emits.

use dioxus::prelude::*;
use panel_kit::widgets::toast::{
    reduce, use_toasts_with, NewToast, ToastEvent, ToastId, ToastState, Toaster, Tone,
};

const CSS: &str = include_str!("../assets/panel-kit.css");

#[component]
fn Probe(state: ToastState, anchored: bool) -> Element {
    let toasts = use_toasts_with(move || state);
    rsx! { Toaster { toasts, anchored } }
}

fn render_with(state: ToastState, anchored: bool) -> String {
    let mut dom = VirtualDom::new_with_props(Probe, ProbeProps { state, anchored });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn render(state: ToastState) -> String {
    render_with(state, false)
}

fn queue(toasts: impl IntoIterator<Item = NewToast>) -> ToastState {
    let mut state = ToastState::default();
    for toast in toasts {
        reduce(&mut state, ToastEvent::Push(toast));
    }
    state
}

fn count(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

/// The opening tag of the toast carrying `data-tone="{tone}"`.
fn toast_tag<'a>(html: &'a str, tone: &str) -> &'a str {
    let at = html
        .find(&format!(r#"data-tone="{tone}""#))
        .unwrap_or_else(|| panic!("no {tone} toast in {html}"));
    let start = html[..at].rfind('<').expect("a tag opens before its attribute");
    let end = at + html[at..].find('>').expect("the tag closes");
    &html[start..=end]
}

#[test]
fn an_empty_queue_is_just_the_live_region() {
    let html = render(ToastState::default());
    assert!(html.contains(r#"role="region""#), "{html}");
    assert!(html.contains(r#"aria-live="polite""#), "{html}");
    assert!(html.contains(r#"aria-label="Notifications""#), "{html}");
    assert_eq!(count(&html, "data-toast-id"), 0, "{html}");
}

#[test]
fn an_error_is_an_alert_and_the_other_tones_are_status() {
    let html = render(queue([
        NewToast::new(Tone::Err, "failed"),
        NewToast::new(Tone::Info, "fyi"),
        NewToast::new(Tone::Ok, "done"),
        NewToast::new(Tone::Warn, "careful"),
    ]));
    assert!(toast_tag(&html, "err").contains(r#"role="alert""#), "{html}");
    for tone in ["info", "ok", "warn"] {
        assert!(
            toast_tag(&html, tone).contains(r#"role="status""#),
            "{tone}: {html}"
        );
    }
    assert_eq!(count(&html, r#"role="alert""#), 1, "{html}");
}

#[test]
fn every_toast_has_copy_and_dismiss() {
    let html = render(queue([
        NewToast::new(Tone::Info, "fyi"),
        NewToast::new(Tone::Err, "failed").body("why"),
    ]));
    assert_eq!(count(&html, "data-toast-copy"), 2, "{html}");
    assert_eq!(count(&html, "data-toast-dismiss"), 2, "{html}");
    assert_eq!(count(&html, ">Copy</button>"), 2, "{html}");
    assert_eq!(count(&html, r#"aria-label="Dismiss notification""#), 2, "{html}");
}

#[test]
fn host_actions_are_buttons_with_their_labels() {
    let html = render(queue([NewToast::new(Tone::Err, "failed")
        .action("debug", "Debug in new thread")
        .action_keep("retry", "Retry")]));
    assert!(html.contains(r#"data-toast-action="debug""#), "{html}");
    assert!(html.contains(">Debug in new thread</button>"), "{html}");
    assert!(html.contains(r#"data-toast-action="retry""#), "{html}");

    let bare = render(queue([NewToast::new(Tone::Err, "failed")]));
    assert!(!bare.contains("data-toast-action"), "{bare}");
    assert!(!bare.contains("pk-toast-actions"), "{bare}");
}

#[test]
fn a_repeat_shows_its_count_and_a_single_toast_shows_none() {
    let repeated = render(queue((0..3).map(|_| NewToast::new(Tone::Err, "failed").body("same"))));
    assert_eq!(count(&repeated, "data-toast-id"), 1, "{repeated}");
    assert!(repeated.contains("×3"), "{repeated}");
    assert!(repeated.contains(r#"aria-label="repeated 3 times""#), "{repeated}");

    let single = render(queue([NewToast::new(Tone::Err, "failed")]));
    assert!(!single.contains("pk-toast-count"), "{single}");
}

#[test]
fn detail_is_folded_into_a_disclosure_and_absent_without_detail() {
    let html = render(queue([NewToast::new(Tone::Err, "failed")
        .body("why")
        .detail("method: history\ninput: {}")]));
    assert!(html.contains("<details"), "{html}");
    assert!(html.contains("<summary>details</summary>"), "{html}");
    assert!(html.contains("method: history"), "{html}");

    let bare = render(queue([NewToast::new(Tone::Err, "failed").body("why")]));
    assert!(!bare.contains("<details"), "{bare}");
}

#[test]
fn the_copy_button_says_copied_after_a_copy() {
    let mut state = queue([NewToast::new(Tone::Err, "failed")]);
    let before = render(state.clone());
    assert!(before.contains(">Copy</button>"), "{before}");
    assert!(!before.contains("data-copied"), "{before}");

    reduce(&mut state, ToastEvent::Copied(ToastId(1)));
    let after = render(state);
    assert!(after.contains(">Copied</button>"), "{after}");
    assert!(after.contains(r#"data-copied="true""#), "{after}");
}

#[test]
fn every_class_the_markup_emits_has_a_stylesheet_rule() {
    let mut state = queue([
        NewToast::new(Tone::Err, "failed")
            .body("why")
            .detail("detail")
            .action("debug", "Debug"),
        NewToast::new(Tone::Err, "failed")
            .body("why")
            .detail("detail")
            .action("debug", "Debug"),
        NewToast::new(Tone::Info, "fyi"),
        NewToast::new(Tone::Ok, "done"),
        NewToast::new(Tone::Warn, "careful"),
    ]);
    reduce(&mut state, ToastEvent::Copied(ToastId(3)));
    let html = render_with(state, true);

    let mut classes: Vec<&str> = html
        .split("class=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .flat_map(str::split_whitespace)
        .filter(|class| class.starts_with("pk-toast") || *class == "anchored")
        .collect();
    classes.sort_unstable();
    classes.dedup();
    assert!(classes.len() >= 12, "expected the full class set: {classes:?}");
    for class in classes {
        assert!(
            CSS.contains(&format!(".{class}")),
            "no stylesheet rule for .{class}"
        );
    }
}
