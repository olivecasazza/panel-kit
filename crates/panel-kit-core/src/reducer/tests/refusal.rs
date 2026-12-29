//! Refusal rules: input targeting controls the surface class does not offer,
//! unknown panels, and focus-requiring commands with nothing focused are
//! reported instead of silently no-oping. Valid inputs that change nothing —
//! including a no-op drag — stay clean.

use super::fixtures::{default_snapshot, panels, web_context, web_viewport, TestPanel};
use crate::reducer::{
    reduce, HitTarget, PanelCommand, PanelPart, ReduceContext, Reduction, RefusalReason, Snapshot,
    WorkspaceEvent,
};
use crate::{
    Clamp, CommandStep, Mode, PanelKey, PointerButton, PointerEvent, PointerEventKind, SnapPolicy,
    SurfaceCapabilities, SurfaceProfile, TileMetrics, WinState, WEB_COMPACT_MAX, WEB_TABLET_MAX,
};

fn compact_context() -> ReduceContext<'static> {
    ReduceContext {
        surface: SurfaceProfile::from_logical_width(
            500.0,
            WEB_COMPACT_MAX,
            WEB_TABLET_MAX,
            SurfaceCapabilities {
                coarse_pointer: true,
                hover: false,
                keyboard: true,
            },
        ),
        clamp: &Clamp::WEB,
        command_step: CommandStep::WEB,
        tile: &TileMetrics::WEB,
        snap: SnapPolicy::default(),
    }
}

fn compact_snapshot() -> Snapshot<TestPanel> {
    Snapshot::from_defaults(panels(), Mode::Tiling, web_viewport())
}

fn reason<K: PanelKey>(reduction: &Reduction<K>) -> Option<RefusalReason> {
    reduction.refused.as_ref().map(|refusal| refusal.reason)
}

fn command(
    target: Option<TestPanel>,
    command: PanelCommand,
) -> WorkspaceEvent<TestPanel> {
    WorkspaceEvent::Command { target, command }
}

fn pointer(
    target: HitTarget<TestPanel>,
    kind: PointerEventKind,
    x: f64,
    y: f64,
) -> WorkspaceEvent<TestPanel> {
    WorkspaceEvent::Pointer {
        target,
        event: PointerEvent { kind, x, y },
    }
}

fn panel(key: TestPanel, part: PanelPart) -> HitTarget<TestPanel> {
    HitTarget::Panel { key, part }
}

#[test]
fn compact_surface_refuses_toggle_mode() {
    let mut snapshot = compact_snapshot();
    let reduction = reduce(
        &mut snapshot,
        command(None, PanelCommand::ToggleMode),
        compact_context(),
    );
    assert!(!reduction.changed);
    assert_eq!(reason(&reduction), Some(RefusalReason::ControlAbsent));
    assert_eq!(snapshot.preferred_mode, Mode::Tiling);
}

#[test]
fn compact_surface_refuses_minimize() {
    let mut snapshot = compact_snapshot();
    snapshot.focused = Some(TestPanel::First);
    let reduction = reduce(
        &mut snapshot,
        command(None, PanelCommand::Minimize),
        compact_context(),
    );
    assert!(!reduction.changed);
    assert_eq!(reason(&reduction), Some(RefusalReason::ControlAbsent));
    assert_eq!(snapshot.panels[0].state, WinState::Floating);
}

#[test]
fn compact_surface_refuses_resize_grip_press() {
    let mut snapshot = compact_snapshot();
    let reduction = reduce(
        &mut snapshot,
        pointer(
            panel(TestPanel::First, PanelPart::ResizeGrip),
            PointerEventKind::Down(PointerButton::Primary),
            10.0,
            10.0,
        ),
        compact_context(),
    );
    assert!(!reduction.changed);
    assert_eq!(reason(&reduction), Some(RefusalReason::ControlAbsent));
    assert_eq!(snapshot.focused, None);
    assert_eq!(snapshot.drag, None);
}

#[test]
fn compact_surface_refuses_header_drag() {
    let mut snapshot = compact_snapshot();
    let down = reduce(
        &mut snapshot,
        pointer(
            panel(TestPanel::First, PanelPart::Header),
            PointerEventKind::Down(PointerButton::Primary),
            30.0,
            35.0,
        ),
        compact_context(),
    );
    assert!(!down.changed);
    assert_eq!(reason(&down), Some(RefusalReason::ControlAbsent));
    assert_eq!(snapshot.focused, None);
    assert_eq!(snapshot.drag, None);
    assert_eq!(snapshot.tile_drag, None);

    // The follow-up release is a clean no-op, not a second refusal.
    let up = reduce(
        &mut snapshot,
        pointer(
            panel(TestPanel::First, PanelPart::Header),
            PointerEventKind::Up(PointerButton::Primary),
            30.0,
            35.0,
        ),
        compact_context(),
    );
    assert!(!up.changed);
    assert_eq!(reason(&up), None);
}

#[test]
fn compact_surface_body_click_still_focuses() {
    let mut snapshot = compact_snapshot();
    let down = reduce(
        &mut snapshot,
        pointer(
            panel(TestPanel::Second, PanelPart::Surface),
            PointerEventKind::Down(PointerButton::Primary),
            100.0,
            100.0,
        ),
        compact_context(),
    );
    assert!(down.changed);
    assert_eq!(reason(&down), None);
    assert_eq!(snapshot.focused, Some(TestPanel::Second));
}

#[test]
fn compact_maximized_panel_still_restores() {
    let mut snapshot = compact_snapshot();
    snapshot.panels[0].state = WinState::Maximized;
    snapshot.focused = Some(TestPanel::First);
    let reduction = reduce(
        &mut snapshot,
        command(None, PanelCommand::Maximize),
        compact_context(),
    );
    assert!(reduction.changed);
    assert_eq!(reason(&reduction), None);
    assert_eq!(snapshot.panels[0].state, WinState::Floating);
}

#[test]
fn compact_maximized_panel_refuses_entering_maximize() {
    let mut snapshot = compact_snapshot();
    snapshot.focused = Some(TestPanel::First);
    let reduction = reduce(
        &mut snapshot,
        command(None, PanelCommand::Maximize),
        compact_context(),
    );
    assert!(!reduction.changed);
    assert_eq!(reason(&reduction), Some(RefusalReason::ControlAbsent));
}

#[test]
fn unknown_panel_command_refuses() {
    let mut snapshot = default_snapshot();
    let reduction = reduce(
        &mut snapshot,
        command(Some(TestPanel::Gone), PanelCommand::Minimize),
        web_context(),
    );
    assert!(!reduction.changed);
    assert_eq!(reason(&reduction), Some(RefusalReason::UnknownPanel));
}

#[test]
fn command_with_nothing_focused_refuses() {
    let mut snapshot = default_snapshot();
    assert_eq!(snapshot.focused, None);
    let reduction = reduce(
        &mut snapshot,
        command(None, PanelCommand::Minimize),
        web_context(),
    );
    assert!(!reduction.changed);
    assert_eq!(reason(&reduction), Some(RefusalReason::NothingFocused));

    let move_refusal = reduce(
        &mut snapshot,
        command(None, PanelCommand::Move { dx: 16.0, dy: 0.0 }),
        web_context(),
    );
    assert_eq!(reason(&move_refusal), Some(RefusalReason::NothingFocused));
}

#[test]
fn focused_command_still_applies_on_regular_surface() {
    let mut snapshot = default_snapshot();
    snapshot.focused = Some(TestPanel::First);
    let reduction = reduce(
        &mut snapshot,
        command(None, PanelCommand::Minimize),
        web_context(),
    );
    assert!(reduction.changed);
    assert_eq!(reason(&reduction), None);
    assert_eq!(snapshot.panels[0].state, WinState::Minimized);
}

#[test]
fn no_op_drag_is_not_a_refusal() {
    let mut snapshot = default_snapshot();
    let down = reduce(
        &mut snapshot,
        pointer(
            panel(TestPanel::Second, PanelPart::Header),
            PointerEventKind::Down(PointerButton::Primary),
            80.0,
            90.0,
        ),
        web_context(),
    );
    assert!(down.changed);
    assert_eq!(reason(&down), None);

    // The first motion settles the panel onto its snapped cell; repeating
    // the same coordinates changes nothing, and a valid input that changes
    // nothing is not a refusal.
    let settle = reduce(
        &mut snapshot,
        pointer(
            HitTarget::Workspace,
            PointerEventKind::Drag(PointerButton::Primary),
            80.0,
            90.0,
        ),
        web_context(),
    );
    assert_eq!(reason(&settle), None);

    let hold = reduce(
        &mut snapshot,
        pointer(
            HitTarget::Workspace,
            PointerEventKind::Drag(PointerButton::Primary),
            80.0,
            90.0,
        ),
        web_context(),
    );
    assert!(!hold.changed);
    assert_eq!(reason(&hold), None);

    let up = reduce(
        &mut snapshot,
        pointer(
            HitTarget::Workspace,
            PointerEventKind::Up(PointerButton::Primary),
            80.0,
            90.0,
        ),
        web_context(),
    );
    assert_eq!(reason(&up), None);
}
