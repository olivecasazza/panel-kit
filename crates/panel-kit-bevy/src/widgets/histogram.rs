//! Bevy UI port of panel-kit's `histogram` painter.
//!
//! Mirrors the web `figure.pk-chart.pk-histogram`: a `.4rem`-gapped column
//! holding the `.62rem` tracked-caps caption, one gauge per bin (the shared
//! [`gauges`](super::gauges) port), and the `.6rem` muted note. Every string
//! comes from core's [`Histogram`], so the text matches the other renderers.

use bevy::prelude::*;
use panel_kit_core::widgets::histogram::Histogram;

use super::{styled_text, TextStyle};
use crate::theme::BevyTheme;

/// Spawn a captioned histogram: caption, bin gauges, and the note when
/// samples are missing.
pub fn spawn(
    parent: &mut ChildSpawnerCommands,
    theme: &BevyTheme,
    histogram: &Histogram,
    unit: &str,
) {
    let m = &theme.metrics;
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(m.rem(0.4)),
            ..default()
        })
        .with_children(|figure| {
            // `.pk-chart figcaption`, as the boxplot port paints it.
            styled_text(
                figure,
                histogram.caption(unit),
                TextStyle {
                    size: m.rem(0.62),
                    line_height: 1.5,
                    uppercase: true,
                    tracking: m.label_tracking,
                    color: theme.text_muted,
                    ..TextStyle::body(theme)
                },
            );
            let rows = histogram.gauges();
            if !rows.is_empty() {
                super::gauges::spawn(figure, theme, &rows);
            }
            if let Some(note) = histogram.note() {
                // `.pk-chart-note`
                styled_text(
                    figure,
                    note,
                    TextStyle::rem(theme, 0.6).color(theme.text_muted),
                );
            }
        });
}
