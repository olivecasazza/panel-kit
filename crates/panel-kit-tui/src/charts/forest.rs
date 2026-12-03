use panel_kit_core::widgets::forest::{cell_at, cell_span, Forest};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::ResolvedTuiTheme;

/// Render a forest plot in cells.
///
/// The caption takes the first row; each estimate then takes its label beside
/// a shared-axis track (`-` for the interval, `o` for the point, `|` for the
/// reference), then its value and verdict across the full width, the verdict
/// on a line of its own when both do not fit. The note takes the
/// last row when there is room. Marks are plain ASCII, so the plot reads the
/// same in both terminal charsets; positions and strings come from core.
pub fn forest(f: &mut Frame, area: Rect, t: &ResolvedTuiTheme, forest: &Forest, unit: &str) {
    let area = area.intersection(f.area());
    if area.width == 0 || area.height == 0 {
        return;
    }
    let muted = Style::default().fg(t.text_muted);
    let text = |f: &mut Frame, x: u16, y: u16, w: u16, s: &str, style: Style| {
        if w > 0 {
            f.render_widget(
                Paragraph::new(Span::styled(s.to_owned(), style)),
                Rect::new(x, y, w, 1),
            );
        }
    };
    let bottom = area.y + area.height;
    text(f, area.x, area.y, area.width, &forest.caption(unit), muted);

    let note = forest.note();
    let note_rows = u16::from(note.is_some() && area.height > 2);
    let rows_end = bottom - note_rows;
    let label_w = forest
        .rows
        .iter()
        .map(|row| row.estimate.label.chars().count() as u16)
        .max()
        .unwrap_or(0)
        .min(area.width / 3);
    let track_x = area.x + label_w + u16::from(label_w > 0);
    let track_w = (area.x + area.width).saturating_sub(track_x);

    let mut y = area.y + 1;
    for row in &forest.rows {
        if y >= rows_end {
            break;
        }
        text(f, area.x, y, label_w, &row.estimate.label, Style::default().fg(t.text));
        if track_w > 0 {
            let buf = f.buffer_mut();
            let mut put = |cell: u16, glyph: &str, color: Color| {
                if let Some(slot) = buf.cell_mut((track_x + cell, y)) {
                    slot.set_symbol(glyph).set_fg(color);
                }
            };
            if let Some(reference) = forest.reference_frac {
                put(cell_at(reference, track_w), "|", t.text_muted);
            }
            let (start, end) = cell_span(row.lo_frac, row.hi_frac, track_w);
            for cell in start..end {
                put(cell, "-", t.text);
            }
            put(cell_at(row.mean_frac, track_w), "o", t.highlight);
        }
        let detail = row.detail();
        let lines: Vec<&str> = match &row.verdict {
            Some(verdict) if detail.chars().count() > usize::from(area.width) => {
                vec![row.value.as_str(), verdict.as_str()]
            }
            _ => vec![detail.as_str()],
        };
        for line in lines {
            y += 1;
            if y >= rows_end {
                break;
            }
            text(f, area.x, y, area.width, line, muted);
        }
        y += 1;
    }
    if let Some(note) = note.filter(|_| note_rows == 1) {
        text(f, area.x, bottom - 1, area.width, &note, muted);
    }
}
