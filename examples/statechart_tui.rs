//! Native terminal host for the statechart samples: the chart in the Linear
//! Statechart Notation over core's layout, with the same run controls as the
//! web host (`examples/statechart.rs`).
//!
//! Run with: `cargo run --features spec-plan --example statechart_tui`.
//! `--check-offscreen` plays every sample's script to the end, drawing each
//! step offscreen, and fails when a step is refused or an active leaf is not
//! on screen.
//!
//! Keys: space play/pause, `[` back, `]` step, `0` start, `m` next sample,
//! `a` auto outline, `1`-`9` fold that depth, `A` all open, arrows and
//! PageUp/PageDown scroll, `q` quit.

use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use panel_kit_core::widgets::statechart::layout::{layout, Layout, Marks, Options, Outline};
use panel_kit_core::widgets::statechart::machine::Player;
use panel_kit_core::widgets::statechart::{lint, sample, Statechart};
use panel_kit_tui::statechart::statechart;
use panel_kit_tui::{ResolvedTuiTheme, TerminalCharset};
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::{Frame, Terminal};

/// Time between steps while playing.
const TICK: Duration = Duration::from_millis(900);
/// Rows above the chart: title and run line, then one per active region.
const HEAD_ROWS: u16 = 2;

struct Host {
    model: usize,
    chart: Statechart,
    player: Player,
    outline: Outline,
    scroll: u16,
    follow: bool,
    theme: ResolvedTuiTheme,
}

impl Host {
    fn new(model: usize) -> Self {
        let chart = (sample::ALL[model].chart)();
        let player = Player::new(&chart, sample::ALL[model].script.iter().copied());
        Host {
            model,
            chart,
            player,
            outline: Outline::Auto,
            scroll: 0,
            follow: true,
            theme: ResolvedTuiTheme::default(),
        }
    }

    fn view(&self) -> (Layout, Marks) {
        let folds = self.outline.folds(&self.chart, &self.player.path_states());
        let lay = layout(&self.chart, &folds, Options::default());
        let active = self.player.run().active(&self.chart);
        let marks = lay.marks(&self.chart, None, &active, &self.player.step().keys);
        (lay, marks)
    }

    /// Active paths, one per region: `Ticket › Status › raised › working`.
    fn paths(&self) -> Vec<String> {
        self.player
            .run()
            .leaves()
            .iter()
            .map(|leaf| {
                let mut path = self.chart.ancestry(leaf);
                path.reverse();
                path.join(" › ")
            })
            .collect()
    }

    fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let (lay, marks) = self.view();
        let t = self.theme;
        let paths = self.paths();
        let head = HEAD_ROWS + paths.len() as u16;
        let chart_area = Rect::new(
            area.x,
            area.y + head,
            area.width,
            area.height.saturating_sub(head + 1),
        );
        if self.follow {
            if let Some(row) = self.player.step().keys.first().and_then(|k| lay.find(k)) {
                let row = row as u16;
                if row < self.scroll || row >= self.scroll + chart_area.height {
                    self.scroll = row.saturating_sub(chart_area.height / 2);
                }
            }
        }
        self.scroll = self.scroll.min((lay.rows.len() as u16).saturating_sub(1));

        let p = &self.player;
        let next = p
            .upcoming(&self.chart)
            .unwrap_or_else(|| "end of script".to_owned());
        let outline = match &self.outline {
            Outline::Auto => "auto".to_owned(),
            Outline::Level(d) => format!("level {d}"),
            Outline::All => "all".to_owned(),
            Outline::Manual(_) => "manual".to_owned(),
        };
        let muted = Style::default().fg(t.text_muted);
        let found = lint::lint(&self.chart);
        let mut lines = vec![
            Line::from(vec![
                Span::styled(
                    "statechart ",
                    Style::default().fg(t.text).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{} ", sample::ALL[self.model].name),
                    Style::default().fg(t.primary),
                ),
                Span::styled(format!("· outline {outline} · "), muted),
                Span::styled(
                    found.summary(),
                    Style::default().fg(if found.clean() { t.success } else { t.error }),
                ),
            ]),
            Line::from(vec![
                Span::styled(
                    if p.playing() { "▶ " } else { "❚❚ " },
                    Style::default().fg(t.tertiary),
                ),
                Span::styled(
                    format!("step {} / {} · ", p.cursor(), p.length() - 1),
                    muted,
                ),
                Span::styled(p.step().label.clone(), Style::default().fg(t.tertiary)),
                Span::styled(" · next: ", muted),
                Span::styled(next, Style::default().fg(t.info)),
            ]),
        ];
        lines.extend(
            paths
                .into_iter()
                .map(|path| Line::styled(path, Style::default().fg(t.success))),
        );
        f.render_widget(
            Paragraph::new(lines),
            Rect::new(area.x, area.y, area.width, head.min(area.height)),
        );
        statechart(
            f.buffer_mut(),
            chart_area,
            &t,
            TerminalCharset::Unicode,
            &lay,
            &marks,
            self.scroll,
        );
        if area.height > 0 {
            let hint = "space play · [ back · ] step · 0 start · m sample · a auto · 1-9 level · A all · ↑↓ scroll · q quit";
            f.render_widget(
                Paragraph::new(Line::styled(hint, muted)),
                Rect::new(area.x, area.bottom() - 1, area.width, 1),
            );
        }
    }

    /// Handle one key; `true` quits.
    fn key(&mut self, code: KeyCode, page: u16) -> bool {
        let chart = &self.chart;
        match code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Char(' ') => self.player.toggle_play(chart),
            KeyCode::Char('[') => {
                self.player.back();
            }
            KeyCode::Char(']') => {
                self.player.forward(chart);
            }
            KeyCode::Char('0') => self.player.rewind(),
            KeyCode::Char('m') => *self = Host::new((self.model + 1) % sample::ALL.len()),
            KeyCode::Char('a') => self.outline = Outline::Auto,
            KeyCode::Char('A') => self.outline = Outline::All,
            KeyCode::Char(c @ '1'..='9') => self.outline = Outline::Level(c as u32 - '0' as u32),
            KeyCode::Up => self.scroll_by(-1),
            KeyCode::Down => self.scroll_by(1),
            KeyCode::PageUp => self.scroll_by(-(page as i32)),
            KeyCode::PageDown => self.scroll_by(page as i32),
            _ => return false,
        }
        if !matches!(
            code,
            KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown
        ) {
            self.follow = true;
        }
        false
    }

    fn scroll_by(&mut self, rows: i32) {
        self.follow = false;
        self.scroll = (i32::from(self.scroll) + rows).max(0) as u16;
    }
}

fn main() -> std::io::Result<()> {
    if std::env::args().any(|arg| arg == "--check-offscreen") {
        return check_offscreen().map_err(std::io::Error::other);
    }
    let mut host = Host::new(0);
    let mut terminal = ratatui::init();
    let mut last = Instant::now();
    let result = (|| -> std::io::Result<()> {
        loop {
            terminal.draw(|f| host.draw(f))?;
            let wait = TICK.saturating_sub(last.elapsed());
            if event::poll(wait)? {
                if let Event::Key(key) = event::read()? {
                    let page = terminal.size()?.height.saturating_sub(4);
                    if key.kind == KeyEventKind::Press && host.key(key.code, page) {
                        return Ok(());
                    }
                }
            }
            if last.elapsed() >= TICK {
                last = Instant::now();
                host.player.tick(&host.chart);
            }
        }
    })();
    ratatui::restore();
    result
}

/// Play every sample's script offscreen; every step must be taken and leave
/// each active leaf's name on screen, and no sample may have a dead end.
fn check_offscreen() -> Result<(), String> {
    let mut failures = Vec::new();
    for (model, s) in sample::ALL.iter().enumerate() {
        let mut host = Host::new(model);
        let found = lint::lint(&host.chart);
        if !found.clean() {
            failures.push(format!("{}: {}", s.name, found.summary()));
        }
        let rows = layout(
            &host.chart,
            &Outline::All.folds(&host.chart, &[]),
            Options::default(),
        )
        .rows
        .len();
        let mut terminal =
            Terminal::new(TestBackend::new(160, rows as u16 + 12)).map_err(|e| e.to_string())?;
        for step in 0..=s.script.len() {
            if step > 0 && !host.player.forward(&host.chart) {
                failures.push(format!(
                    "{}: step {step} `{}` refused",
                    s.name,
                    s.script[step - 1]
                ));
                break;
            }
            terminal.draw(|f| host.draw(f)).map_err(|e| e.to_string())?;
            // The chart's rows only: the header lists the active paths too.
            let buf = terminal.backend().buffer();
            let head = HEAD_ROWS + host.player.run().leaves().len() as u16;
            let chart: String = (head..buf.area.height.saturating_sub(1))
                .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
                .map(|pos| buf[pos].symbol())
                .collect();
            for leaf in host.player.run().leaves() {
                if !chart.contains(leaf.as_str()) {
                    failures.push(format!(
                        "{}: step {step}: active `{leaf}` not in the chart",
                        s.name
                    ));
                }
            }
        }
    }
    if failures.is_empty() {
        println!(
            "statechart_tui: {} samples played offscreen",
            sample::ALL.len()
        );
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}
