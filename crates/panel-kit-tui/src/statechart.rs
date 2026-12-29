//! Terminal painter for core's statechart [`Layout`] (Linear Statechart
//! Notation). Core lays the chart out in cells already, so this maps each
//! layout cell to a buffer cell: rails, nesting guides, choice spines and
//! lanes as box-drawing lines whose joints merge where they meet, then
//! markers and labels on top.
//!
//! Colours follow the web painter (`pk-sc-*` in `assets/panel-kit.css`):
//! active states in success, the step's transitions in tertiary, the focus in
//! primary, and every unmarked row dimmed while something is focused.

use panel_kit_core::widgets::statechart::layout::{
    Arrow, End, Layout, Mark, Marks, Row, RowKind, INDENT, STUB,
};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::{ResolvedTuiTheme, TerminalCharset};

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// Glyphs of one charset.
struct Glyphs {
    rail: char,
    double_rail: char,
    dashed: char,
    down: char,
    up: char,
    initial: char,
    diamond: char,
    internal: char,
    open: char,
    closed: char,
    ellipsis: char,
}

impl Glyphs {
    fn of(charset: TerminalCharset) -> Self {
        match charset {
            TerminalCharset::Unicode => Glyphs {
                rail: '─',
                double_rail: '═',
                dashed: '┆',
                down: '▼',
                up: '▲',
                initial: '●',
                diamond: '◇',
                internal: '■',
                open: '▾',
                closed: '▸',
                ellipsis: '…',
            },
            TerminalCharset::Ascii => Glyphs {
                rail: '-',
                double_rail: '=',
                dashed: ':',
                down: 'v',
                up: '^',
                initial: 'o',
                diamond: '<',
                internal: '#',
                open: 'v',
                closed: '>',
                ellipsis: '~',
            },
        }
    }

    /// The line glyph joining the directions in `bits`.
    fn line(&self, charset: TerminalCharset, bits: u8) -> char {
        if charset == TerminalCharset::Ascii {
            return match bits {
                b if b & (UP | DOWN) != 0 && b & (LEFT | RIGHT) != 0 => '+',
                b if b & (UP | DOWN) != 0 => '|',
                _ => '-',
            };
        }
        match bits {
            b if b == UP | DOWN | LEFT | RIGHT => '┼',
            b if b == UP | DOWN | RIGHT => '├',
            b if b == UP | DOWN | LEFT => '┤',
            b if b == LEFT | RIGHT | DOWN => '┬',
            b if b == LEFT | RIGHT | UP => '┴',
            b if b == DOWN | RIGHT => '┌',
            b if b == DOWN | LEFT => '┐',
            b if b == UP | RIGHT => '└',
            b if b == UP | LEFT => '┘',
            b if b & (UP | DOWN) != 0 => '│',
            _ => '─',
        }
    }
}

/// Line cells of one layer: joint directions and style per layout cell.
struct Lines {
    width: usize,
    bits: Vec<u8>,
    style: Vec<Style>,
    dashed: Vec<bool>,
}

impl Lines {
    fn new(width: usize, height: usize) -> Self {
        Lines {
            width,
            bits: vec![0; width * height],
            style: vec![Style::default(); width * height],
            dashed: vec![false; width * height],
        }
    }

    fn at(&self, x: u32, y: usize) -> Option<usize> {
        let x = x as usize;
        (x < self.width && y * self.width + x < self.bits.len()).then_some(y * self.width + x)
    }

    fn mark(&mut self, x: u32, y: usize, bits: u8, style: Style) {
        if let Some(i) = self.at(x, y) {
            self.bits[i] |= bits;
            self.style[i] = style;
        }
    }

    /// Horizontal run over columns `x0..=x1` of row `y`.
    fn horizontal(&mut self, x0: u32, x1: u32, y: usize, style: Style) {
        for x in x0..=x1 {
            self.mark(x, y, LEFT | RIGHT, style);
        }
    }

    /// Vertical run over rows `y0..=y1` of column `x`, open at both ends.
    fn vertical(&mut self, x: u32, y0: usize, y1: usize, style: Style, dashed: bool) {
        for y in y0..=y1 {
            self.mark(x, y, UP | DOWN, style);
            if let Some(i) = self.at(x, y) {
                self.dashed[i] = dashed;
            }
        }
    }
}

fn color(mark: Mark, t: &ResolvedTuiTheme, idle: Color) -> Color {
    if mark.hot {
        t.primary
    } else if mark.fired {
        t.tertiary
    } else if mark.active {
        t.success
    } else if mark.lit {
        t.primary
    } else {
        idle
    }
}

fn marked(mark: Mark) -> bool {
    mark.hot || mark.lit || mark.active || mark.fired
}

/// Paint `layout` with `marks` into `area`, its first row at layout row
/// `scroll`. Anything outside `area` is clipped.
pub fn statechart(
    buf: &mut Buffer,
    area: Rect,
    t: &ResolvedTuiTheme,
    charset: TerminalCharset,
    layout: &Layout,
    marks: &Marks,
    scroll: u16,
) {
    let g = Glyphs::of(charset);
    let rows = &layout.rows;
    let width = layout.width as usize + 2;
    let mark = |i: usize| marks.rows.get(i).copied().unwrap_or_default();
    let dim = |i: usize, style: Style| {
        if marks.focused && !marked(mark(i)) {
            style.add_modifier(Modifier::DIM)
        } else {
            style
        }
    };
    let rail_end = layout.width.saturating_sub(2);

    // Guides and spines under everything, lanes over them.
    let mut base = Lines::new(width, rows.len());
    let mut lanes = Lines::new(width, rows.len());
    for (i, row) in rows.iter().enumerate() {
        if row.kind == RowKind::State && row.x >= INDENT {
            let x = row.x - INDENT;
            let y0 = row.super_row.map_or(0, |p| p + 1);
            let style = dim(i, Style::default().fg(t.divider));
            if y0 < i {
                base.vertical(x, y0, i - 1, style, row.region);
            }
            base.mark(x, i, UP | RIGHT, style);
            base.horizontal(x + 1, row.x - 1, i, style);
        }
        if let (RowKind::Branch, Some(p)) = (row.kind, row.parent_row) {
            let x = rows[p].x;
            let style = dim(i, Style::default().fg(color(mark(i), t, t.text_muted)));
            if p + 1 < i {
                base.vertical(x, p + 1, i - 1, style, false);
            }
            base.mark(x, i, UP | RIGHT, style);
            if row.x > x + 1 {
                base.horizontal(x + 1, row.x - 1, i, style);
            }
        }
    }
    for link in &layout.links {
        let row = &rows[link.row];
        let style = dim(
            link.row,
            Style::default().fg(color(mark(link.row), t, t.text_muted)),
        );
        let y = link.row;
        let down = link.target > y;
        lanes.horizontal(row.label_end + 1, link.x.saturating_sub(1), y, style);
        lanes.mark(link.x, y, LEFT | if down { DOWN } else { UP }, style);
        // Between the source row and the arrowhead, which sits on the target
        // rail, or one row short of it above a history marker.
        let gap = 1 + usize::from(matches!(link.arrow, Arrow::History(_)));
        let (lo, hi) = if down {
            (y + 1, link.target.saturating_sub(gap))
        } else {
            (link.target + gap, y.saturating_sub(1))
        };
        if lo <= hi {
            lanes.vertical(link.x, lo, hi, style, false);
        }
    }

    let put = |buf: &mut Buffer, x: u32, y: usize, ch: char, style: Style| {
        let Some(row) = y.checked_sub(scroll as usize) else {
            return;
        };
        if row >= area.height as usize || x >= area.width as u32 {
            return;
        }
        let pos = (area.x + x as u16, area.y + row as u16);
        buf[pos].set_char(ch).set_style(style);
    };
    let text = |buf: &mut Buffer, x: u32, y: usize, s: &str, style: Style| {
        for (k, ch) in s.chars().enumerate() {
            put(buf, x + k as u32, y, ch, style);
        }
    };

    // Rails.
    for (i, row) in rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == RowKind::State)
    {
        let style = dim(i, Style::default().fg(color(mark(i), t, t.border)));
        let ch = if row.parallel { g.double_rail } else { g.rail };
        for x in row.label_end + 1..=rail_end {
            put(buf, x, i, ch, style);
        }
    }
    // Guides, spines, then lanes, each merged at its joints.
    for layer in [&base, &lanes] {
        for (k, &bits) in layer.bits.iter().enumerate() {
            if bits == 0 {
                continue;
            }
            let (x, y) = ((k % layer.width) as u32, k / layer.width);
            let ch = if layer.dashed[k] && bits == UP | DOWN {
                g.dashed
            } else {
                g.line(charset, bits)
            };
            put(buf, x, y, ch, layer.style[k]);
        }
    }
    // Arrowheads and history markers.
    for link in &layout.links {
        let style = dim(
            link.row,
            Style::default().fg(color(mark(link.row), t, t.text_muted)),
        );
        let down = link.target > link.row;
        let head = if down { g.down } else { g.up };
        match link.arrow {
            Arrow::Rail => put(buf, link.x, link.target, head, style),
            Arrow::History(kind) => {
                let near = if down {
                    link.target - 1
                } else {
                    link.target + 1
                };
                put(buf, link.x, near, head, style);
                text(
                    buf,
                    link.x,
                    link.target,
                    kind.map_or("?", |k| k.mark()),
                    style,
                );
            }
        }
    }
    // Markers, labels and stubs.
    for (i, row) in rows.iter().enumerate() {
        paint_row(buf, i, row, mark(i), t, &g, &dim, &put, &text);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_row(
    buf: &mut Buffer,
    i: usize,
    row: &Row,
    m: Mark,
    t: &ResolvedTuiTheme,
    g: &Glyphs,
    dim: &dyn Fn(usize, Style) -> Style,
    put: &dyn Fn(&mut Buffer, u32, usize, char, Style),
    text: &dyn Fn(&mut Buffer, u32, usize, &str, Style),
) {
    let line_style = dim(i, Style::default().fg(color(m, t, t.text_muted)));
    if row.foldable {
        put(
            buf,
            row.x,
            i,
            if row.folded { g.closed } else { g.open },
            dim(i, Style::default().fg(t.text_muted)),
        );
    }
    match row.kind {
        RowKind::Initial => put(buf, row.x, i, g.initial, line_style),
        RowKind::History => text(
            buf,
            row.x,
            i,
            row.history.map_or("H", |k| k.mark()),
            line_style,
        ),
        RowKind::Branch => put(buf, row.x, i, g.diamond, line_style),
        _ => {}
    }
    let label_style = match row.kind {
        RowKind::State => {
            let base = Style::default()
                .fg(color(m, t, t.text))
                .add_modifier(Modifier::BOLD);
            if row.region {
                base.remove_modifier(Modifier::BOLD)
                    .add_modifier(Modifier::ITALIC)
            } else {
                base
            }
        }
        RowKind::Entry | RowKind::Exit => Style::default().fg(t.text_muted),
        _ => Style::default().fg(color(m, t, t.info)),
    };
    text(buf, row.text_x, i, &row.label, dim(i, label_style));
    let mut action_style = Style::default().fg(t.text_muted);
    if row.brief {
        action_style = action_style.add_modifier(Modifier::ITALIC);
    }
    let after_label = row.text_x + row.label.chars().count() as u32;
    text(buf, after_label, i, &row.action, dim(i, action_style));
    let stub = row.label_end + 1;
    match &row.end {
        End::Internal => {
            for x in stub..stub + STUB {
                put(buf, x, i, g.rail, line_style);
            }
            put(buf, stub + STUB, i, g.internal, line_style);
        }
        End::Unresolved { target } => {
            for x in stub..stub + STUB {
                put(buf, x, i, g.rail, line_style);
            }
            text(
                buf,
                stub + STUB + 1,
                i,
                &format!("? {target}"),
                Style::default().fg(t.error),
            );
        }
        End::Choice { hidden: true } => put(buf, stub, i, g.ellipsis, line_style),
        _ => {}
    }
}

/// The layout row under terminal cell `at`, if any.
pub fn row_at(area: Rect, layout: &Layout, scroll: u16, at: (u16, u16)) -> Option<usize> {
    let (x, y) = at;
    if x < area.x || x >= area.right() || y < area.y || y >= area.bottom() {
        return None;
    }
    let row = (y - area.y + scroll) as usize;
    (row < layout.rows.len()).then_some(row)
}

#[cfg(test)]
mod tests {
    use panel_kit_core::widgets::statechart::layout::{layout, Folds, Options};
    use panel_kit_core::widgets::statechart::{key, sample};

    use super::*;

    fn render(name: &str, charset: TerminalCharset, height: u16, scroll: u16) -> (Buffer, Layout) {
        let chart = (sample::ALL.iter().find(|s| s.name == name).unwrap().chart)();
        let lay = layout(&chart, &Folds::new(), Options::default());
        let marks = lay.marks(&chart, None, &[], &[]);
        let area = Rect::new(0, 0, lay.width as u16 + 2, height);
        let mut buf = Buffer::empty(area);
        statechart(
            &mut buf,
            area,
            &ResolvedTuiTheme::default(),
            charset,
            &lay,
            &marks,
            scroll,
        );
        (buf, lay)
    }

    fn cell(buf: &Buffer, x: u32, y: usize) -> &str {
        buf[(x as u16, y as u16)].symbol()
    }

    fn line(buf: &Buffer, y: usize) -> String {
        (0..buf.area.width)
            .map(|x| buf[(x, y as u16)].symbol())
            .collect()
    }

    #[test]
    fn a_state_row_carries_its_name_and_rail() {
        let (buf, lay) = render("toaster", TerminalCharset::Unicode, 40, 0);
        let i = lay.find(&key::state("doorClosed")).unwrap();
        let row = &lay.rows[i];
        assert!(line(&buf, i).contains("doorClosed"));
        assert_eq!(cell(&buf, row.label_end + 1, i), "─");
        assert_eq!(cell(&buf, row.x, i), "▾", "the fold marker");
    }

    #[test]
    fn every_lane_ends_in_an_arrowhead_on_its_target() {
        let (buf, lay) = render("toaster", TerminalCharset::Unicode, 40, 0);
        for link in lay.links.iter().filter(|l| l.arrow == Arrow::Rail) {
            let want = if link.target > link.row { "▼" } else { "▲" };
            assert_eq!(
                cell(&buf, link.x, link.target),
                want,
                "link from row {}",
                link.row
            );
        }
        let history = lay
            .links
            .iter()
            .find(|l| matches!(l.arrow, Arrow::History(_)))
            .unwrap();
        assert_eq!(cell(&buf, history.x, history.target), "H");
    }

    #[test]
    fn a_shared_lane_joins_mid_way_with_a_tee() {
        let (buf, lay) = render("toaster", TerminalCharset::Unicode, 40, 0);
        let joins = lay.links.iter().filter(|l| l.junction).count();
        assert!(joins > 0);
        for link in lay.links.iter().filter(|l| l.junction) {
            assert_eq!(cell(&buf, link.x, link.row), "┤", "row {}", link.row);
        }
    }

    #[test]
    fn a_parallel_state_has_a_double_rail_and_dashed_region_guides() {
        let (buf, lay) = render("ticket", TerminalCharset::Unicode, 60, 0);
        let ticket = &lay.rows[lay.find(&key::state("Ticket")).unwrap()];
        assert_eq!(
            cell(
                &buf,
                ticket.label_end + 1,
                lay.find(&key::state("Ticket")).unwrap()
            ),
            "═"
        );
        let status = lay.find(&key::state("Status")).unwrap();
        let guide = lay.rows[status].x - INDENT;
        assert_eq!(
            cell(&buf, guide, status - 1),
            "┆",
            "a region's guide is dashed above it"
        );
    }

    #[test]
    fn ascii_charset_draws_only_ascii() {
        let (buf, _) = render("pelican", TerminalCharset::Ascii, 60, 0);
        assert!(buf.content.iter().all(|c| c.symbol().is_ascii()));
    }

    #[test]
    fn scrolling_moves_rows_up_and_clips() {
        let (buf, lay) = render("pelican", TerminalCharset::Unicode, 5, 3);
        let row = &lay.rows[3];
        assert!(
            line(&buf, 0).contains(row.label.as_str()),
            "row 3 is drawn first"
        );
        assert_eq!(row_at(buf.area, &lay, 3, (0, 0)), Some(3));
        assert_eq!(row_at(buf.area, &lay, 3, (0, 9)), None);
    }

    #[test]
    fn focus_dims_unmarked_rows() {
        let chart = sample::ticket();
        let lay = layout(&chart, &Folds::new(), Options::default());
        let focus = key::state("Status");
        let marks = lay.marks(&chart, Some(&focus), &[], &[]);
        let area = Rect::new(0, 0, lay.width as u16 + 2, lay.rows.len() as u16);
        let mut buf = Buffer::empty(area);
        statechart(
            &mut buf,
            area,
            &ResolvedTuiTheme::default(),
            TerminalCharset::Unicode,
            &lay,
            &marks,
            0,
        );
        let status = lay.find(&focus).unwrap();
        let request = lay.find(&key::state("Request")).unwrap();
        let x = lay.rows[status].text_x as u16;
        assert!(!buf[(x, status as u16)].modifier.contains(Modifier::DIM));
        assert!(buf[(x, request as u16)].modifier.contains(Modifier::DIM));
    }
}
