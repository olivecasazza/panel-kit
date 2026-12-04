use panel_kit_core::widgets::charts::GaugeModel;
use panel_kit_core::widgets::funnel::Funnel;
use panel_kit_core::widgets::histogram::Histogram;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::ResolvedTuiTheme;

use super::gauges;

/// Render a binned histogram: caption, one gauge per bin, and a note when
/// samples are missing.
pub fn histogram(
    f: &mut Frame,
    area: Rect,
    t: &ResolvedTuiTheme,
    histogram: &Histogram,
    unit: &str,
) {
    captioned_gauges(
        f,
        area,
        t,
        &histogram.caption(unit),
        &histogram.gauges(unit),
        histogram.note(),
    );
}

/// Render a funnel: caption, one gauge per stage, and a note when the funnel
/// is empty or a stage grew.
pub fn funnel(f: &mut Frame, area: Rect, t: &ResolvedTuiTheme, funnel: &Funnel) {
    captioned_gauges(
        f,
        area,
        t,
        &funnel.caption(),
        &funnel.gauges(),
        funnel.note(),
    );
}

/// The shape histogram and funnel share: the caption on the first row, the
/// shared [`gauges`] painter below it, and the note on the last row when
/// there is room. Every string comes from core, so the terminal shows the
/// same text as the web and Bevy painters.
fn captioned_gauges(
    f: &mut Frame,
    area: Rect,
    t: &ResolvedTuiTheme,
    caption: &str,
    rows: &[GaugeModel],
    note: Option<String>,
) {
    let area = area.intersection(f.area());
    if area.width == 0 || area.height == 0 {
        return;
    }
    let muted = Style::default().fg(t.text_muted);
    let line = |f: &mut Frame, y: u16, text: &str| {
        f.render_widget(
            Paragraph::new(Span::styled(text.to_owned(), muted)),
            Rect::new(area.x, y, area.width, 1),
        );
    };

    line(f, area.y, caption);
    let note_rows = u16::from(note.is_some() && area.height > 2);
    let bars = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(1 + note_rows),
    );
    if bars.height > 0 {
        gauges(f, bars, t, rows);
    }
    if let Some(note) = note.filter(|_| note_rows == 1) {
        line(f, area.y + area.height - 1, &note);
    }
}
