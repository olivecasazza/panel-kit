//! Bevy UI ports of panel-kit's `histogram` and `funnel` painters.
//!
//! Both mirror the web `figure.pk-chart`: a `.4rem`-gapped column holding the
//! `.62rem` tracked-caps caption, one gauge per bin or stage (the shared
//! [`gauges`](super::gauges) port), and the `.6rem` muted note. Every string
//! comes from core, so the text matches the other renderers.

use bevy::prelude::*;
use panel_kit_core::widgets::charts::GaugeModel;
use panel_kit_core::widgets::funnel::Funnel;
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
    captioned_gauges(
        parent,
        theme,
        histogram.caption(unit),
        &histogram.gauges(unit),
        histogram.note(),
    );
}

/// Spawn a funnel: caption, stage gauges, and the note when the funnel is
/// empty or a stage grew.
pub fn spawn_funnel(parent: &mut ChildSpawnerCommands, theme: &BevyTheme, funnel: &Funnel) {
    captioned_gauges(
        parent,
        theme,
        funnel.caption(),
        &funnel.gauges(),
        funnel.note(),
    );
}

fn captioned_gauges(
    parent: &mut ChildSpawnerCommands,
    theme: &BevyTheme,
    caption: String,
    rows: &[GaugeModel],
    note: Option<String>,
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
                caption,
                TextStyle {
                    size: m.rem(0.62),
                    line_height: 1.5,
                    uppercase: true,
                    tracking: m.label_tracking,
                    color: theme.text_muted,
                    ..TextStyle::body(theme)
                },
            );
            if !rows.is_empty() {
                super::gauges::spawn(figure, theme, rows);
            }
            if let Some(note) = note {
                // `.pk-chart-note`
                styled_text(
                    figure,
                    note,
                    TextStyle::rem(theme, 0.6).color(theme.text_muted),
                );
            }
        });
}
