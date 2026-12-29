//! Toast demo — exercises `panel_kit::widgets::Toaster` over a host-owned queue.
//!
//! Run with: `dx serve --example toast --platform web`
//! (dioxus-cli 0.6.x; provided by `nix develop`)
//!
//! What it demonstrates:
//! - the four tones: errors stay until dismissed, the others time out;
//! - an identical push counting up (`×N`) instead of stacking;
//! - a toast with detail and a host action, whose press reaches `on_action`;
//! - COPY (title, message and details to the clipboard) and dismiss on every
//!   toast; hover or focus inside the stack holds the countdown.

use dioxus::prelude::*;
use panel_kit::widgets::toast::{use_toasts, FiredAction, NewToast, Toaster, Tone};
use panel_kit::widgets::Button;
use panel_kit::CSS;

const DEMO_CSS: &str = "
body { overflow: auto !important; }
.demo { padding: 1rem; max-width: 720px; margin: 0 auto; }
.demo h1 { font-size: 1rem; }
.demo p { color: var(--color-text-muted); font-size: .78rem; }
.row { display: flex; align-items: center; gap: .5rem; margin: .8rem 0; flex-wrap: wrap;
  border: 1px solid var(--color-divider); border-radius: 4px; background: var(--color-surface);
  padding: .6rem .8rem; }
.log { font-size: .72rem; color: var(--color-text-muted); }
";

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let toasts = use_toasts();
    let mut log = use_signal(Vec::<String>::new);
    let on_action = EventHandler::new(move |fired: FiredAction| {
        log.write().push(format!(
            "action `{}` on toast {}: {}",
            fired.action, fired.toast.0, fired.text.title
        ));
    });

    rsx! {
        style { {CSS} }
        style { {DEMO_CSS} }
        div { class: "demo",
            h1 { "panel-kit toast demo" }
            p { "Errors stay until dismissed; info, ok and warn time out. Hover the stack to hold the timers." }
            div { class: "row",
                Button {
                    on_press: move |_| {
                        toasts.push(NewToast::new(Tone::Info, "Queue refreshed").body("60 tickets loaded"));
                    },
                    "info"
                }
                Button {
                    on_press: move |_| {
                        toasts.push(NewToast::new(Tone::Ok, "Draft staged").body("ITHELP-53197 approve"));
                    },
                    "ok"
                }
                Button {
                    on_press: move |_| {
                        toasts.push(NewToast::new(Tone::Warn, "Slow response").body("Jira took 8 s to answer"));
                    },
                    "warn"
                }
                Button {
                    title: "push the same error again: it counts up",
                    on_press: move |_| {
                        toasts.push(NewToast::new(Tone::Err, "Jira unreachable").body("GET /rest/api/3/search timed out"));
                    },
                    "err"
                }
                Button {
                    title: "an error with details and a host action",
                    on_press: move |_| {
                        toasts.push(
                            NewToast::new(Tone::Err, "RPC history failed")
                                .body("ITHELP-53197: 500 internal error")
                                .detail("method: history\ninput: {\"key\":\"ITHELP-53197\"}\nat fetchTicketHistory (server.ts:412)")
                                .action("debug", "Debug in new thread"),
                        );
                    },
                    "err + action"
                }
            }
            ul { class: "log",
                for (at, line) in log.read().iter().enumerate() {
                    li { key: "{at}", "{line}" }
                }
            }
            Toaster { toasts, on_action: Some(on_action) }
        }
    }
}
