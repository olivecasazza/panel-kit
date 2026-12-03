use panel_kit_core::widgets::histogram::Histogram;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::ResolvedTuiTheme;

use super::gauges;

/// Render a binned histogram: the caption on the first row, one gauge per
/// bin below it, and the note (empty chart, dropped samples) on the last row.
///
/// The bars are the shared [`gauges`] painter and every string comes from
/// core, so the terminal shows the same text as the web and Bevy painters.
pub fn histogram(
    f: &mut Frame,
    area: Rect,
    t: &ResolvedTuiTheme,
    histogram: &Histogram,
    unit: &str,
) {
    let area = area.intersection(f.area());
    if area.width == 0 || area.height == 0 {
        return;
    }
    let muted = Style::default().fg(t.text_muted);
    let line = |f: &mut Frame, y: u16, text: String| {
        f.render_widget(
            Paragraph::new(Span::styled(text, muted)),
            Rect::new(area.x, y, area.width, 1),
        );
    };

    line(f, area.y, histogram.caption(unit));
    let note = histogram.note();
    let note_rows = u16::from(note.is_some() && area.height > 2);
    let bars = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(1 + note_rows),
    );
    if bars.height > 0 {
        gauges(f, bars, t, &histogram.gauges());
    }
    if let Some(note) = note.filter(|_| note_rows == 1) {
        line(f, area.y + area.height - 1, note);
    }
}
