//! Bevy UI port of panel-kit's `forest` painter.
//!
//! Mirrors the web `figure.pk-chart.pk-forest`: the `.62rem` caption, then
//! one `.pk-forest-row` per estimate (a label column as wide as the longest
//! label, capped at 45% of the row, beside a `.55rem`
//! track with a 1px baseline; on it a 1px reference line, a 2px interval bar,
//! and a `.5rem` point, each placed at a core-computed fraction), a `.6rem`
//! detail line across the full row under it, and the `.6rem` note. Every string and
//! position comes from core's [`Forest`].

use bevy::prelude::*;
use panel_kit_core::widgets::forest::{Forest, LABEL_MAX_SHARE};

use super::{styled_text, TextStyle};
use crate::theme::BevyTheme;

fn pct(fraction: f64) -> f32 {
    (fraction.clamp(0.0, 1.0) * 100.0) as f32
}

/// Spawn a forest plot.
pub fn spawn(parent: &mut ChildSpawnerCommands, theme: &BevyTheme, forest: &Forest, unit: &str) {
    let m = &theme.metrics;
    let label_style = TextStyle::rem(theme, 0.72).color(theme.text);
    let detail_style = TextStyle::rem(theme, 0.6).color(theme.text_muted);
    // As wide as the longest label, at most LABEL_MAX_SHARE of the row.
    let label_w = forest.label_chars() as f32 * crate::fonts::ch_em() * label_style.size;
    let gap = m.rem(0.5);
    let track_h = m.rem(0.55);
    let point = m.rem(0.5);

    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(m.rem(0.4)),
            ..default()
        })
        .with_children(|figure| {
            // `.pk-chart figcaption`
            styled_text(
                figure,
                forest.caption(unit),
                TextStyle {
                    size: m.rem(0.62),
                    line_height: 1.5,
                    uppercase: true,
                    tracking: m.label_tracking,
                    color: theme.text_muted,
                    ..TextStyle::body(theme)
                },
            );
            // `.pk-forest-rows`
            figure
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(m.rem(0.5)),
                    ..default()
                })
                .with_children(|list| {
                    for row in &forest.rows {
                        list.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(m.rem(0.125)),
                            ..default()
                        })
                        .with_children(|item| {
                            // Label | track
                            item.spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(gap),
                                ..default()
                            })
                            .with_children(|line| {
                                line.spawn(Node {
                                    width: Val::Px(label_w),
                                    max_width: Val::Percent((LABEL_MAX_SHARE * 100.0) as f32),
                                    flex_shrink: 0.0,
                                    min_width: Val::Px(0.0),
                                    height: Val::Px(label_style.line_box()),
                                    overflow: Overflow::clip(),
                                    ..default()
                                })
                                .with_children(|cell| {
                                    cell.spawn((
                                        Text::new(row.estimate.label.clone()),
                                        label_style.font(),
                                        TextColor(label_style.color),
                                        TextLayout::new_with_no_wrap(),
                                        Node {
                                            flex_shrink: 0.0,
                                            height: Val::Px(label_style.line_box()),
                                            ..default()
                                        },
                                    ));
                                });
                                line.spawn(Node {
                                    flex_grow: 1.0,
                                    min_width: Val::Px(0.0),
                                    height: Val::Px(track_h),
                                    border: UiRect::bottom(Val::Px(1.0)),
                                    ..default()
                                })
                                .insert(BorderColor(theme.border))
                                .with_children(|track| {
                                    if let Some(reference) = forest.reference_frac {
                                        track.spawn((
                                            Node {
                                                position_type: PositionType::Absolute,
                                                left: Val::Percent(pct(reference)),
                                                top: Val::Px(0.0),
                                                bottom: Val::Px(0.0),
                                                width: Val::Px(1.0),
                                                ..default()
                                            },
                                            BackgroundColor(theme.text_muted),
                                        ));
                                    }
                                    track.spawn((
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::Percent(pct(row.lo_frac)),
                                            width: Val::Percent(pct(row.hi_frac) - pct(row.lo_frac)),
                                            min_width: Val::Px(1.0),
                                            top: Val::Percent(50.0),
                                            height: Val::Px(2.0),
                                            margin: UiRect::top(Val::Px(-1.0)),
                                            ..default()
                                        },
                                        BackgroundColor(theme.text),
                                    ));
                                    track.spawn((
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::Percent(pct(row.mean_frac)),
                                            top: Val::Percent(50.0),
                                            width: Val::Px(point),
                                            height: Val::Px(point),
                                            margin: UiRect {
                                                left: Val::Px(-point / 2.0),
                                                top: Val::Px(-point / 2.0),
                                                ..default()
                                            },
                                            ..default()
                                        },
                                        BackgroundColor(theme.highlight),
                                    ));
                                });
                            });
                            // `.pk-forest-detail`, the full row width under the track.
                            item.spawn(Node {
                                width: Val::Percent(100.0),
                                overflow: Overflow::clip(),
                                ..default()
                            })
                            .with_children(|detail| {
                                styled_text(detail, row.detail(), detail_style);
                            });
                        });
                    }
                });
            if let Some(note) = forest.note() {
                // `.pk-chart-note`
                styled_text(figure, note, TextStyle::rem(theme, 0.6).color(theme.text_muted));
            }
        });
}
