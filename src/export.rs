//! Static export: one titled panel painted to a self-contained SVG, for a
//! Markdown `<img>`, or a standalone HTML document. The panel body is any
//! web painter rendered headlessly; the output inlines the theme and only the
//! stylesheet rules its markup can match, and runs no script.
//!
//! The SVG wraps the HTML in a `foreignObject`, so it is sized up front:
//! [`Export::panel`] takes the body size in CSS px and adds the chrome from
//! core's [`PanelPaint`]. Animations are off; an export is one frame.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::rc::Rc;

use dioxus::prelude::*;
use panel_kit_core::theme::{PanelPaint, ThemeTokens};
use panel_kit_core::widgets::statechart::layout::{layout, Marks, Options, Outline};
use panel_kit_core::widgets::statechart::Statechart;
use panel_kit_core::widgets::ContentSpec;

use crate::theme::css_root_block;
use crate::widgets::{inline_content, StatechartView};

const THEME_BEGIN: &str = "/* BEGIN GENERATED THEME TOKENS */";
const THEME_END: &str = "/* END GENERATED THEME TOKENS */";

/// Frame rules the workspace normally supplies: type, colour and no motion.
const EXPORT_CSS: &str = ".pk-export { font-family:var(--mono); font-size:var(--body-size);
  line-height:var(--body-line-height); color:var(--color-text); -webkit-font-smoothing:antialiased; }
.pk-export .panel-body { overflow:hidden; }
.pk-export *, .pk-export *::before, .pk-export *::after { animation:none !important; transition:none !important; }
.pk-export-page { margin:0; padding:16px; background:var(--color-background); }";

/// Output document type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// SVG with the panel in a `foreignObject`; renders as an image.
    Svg,
    /// Standalone HTML document.
    Html,
}

/// One export's frame: the panel title, the theme and the format.
#[derive(Clone, Copy, Debug)]
pub struct Export<'a> {
    /// Panel title in the header band.
    pub title: &'a str,
    /// Theme the `:root` custom properties come from.
    pub theme: &'a ThemeTokens,
    /// Output document type.
    pub format: Format,
}

impl Export<'_> {
    /// Paint `body` in a panel whose body content box is `body_w` x `body_h`
    /// CSS px.
    pub fn panel(&self, body_w: f64, body_h: f64, body: impl Fn() -> Element + 'static) -> String {
        let (w, h) = PanelPaint::css_px(self.theme).frame_size(body_w, body_h);
        let (w, h) = (w.ceil(), h.ceil());
        let body = render(Rc::new(body));
        let xmlns = match self.format {
            Format::Svg => " xmlns=\"http://www.w3.org/1999/xhtml\"",
            Format::Html => "",
        };
        let title = markup::escape(self.title, true);
        let panel = format!(
            "<div{xmlns} class=\"pk-export panel\" style=\"width:{w}px;height:{h}px\">\
             <header class=\"panel-head\"><span class=\"panel-title\">{title}</span></header>\
             <div class=\"panel-body\">{body}</div></div>"
        );
        let css = stylesheet(self.theme, &classes(&panel));
        match self.format {
            Format::Svg => format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\
                 <title>{title}</title><style><![CDATA[{css}]]></style>\
                 <foreignObject width=\"{w}\" height=\"{h}\">{panel}</foreignObject></svg>\n"
            ),
            Format::Html => format!(
                "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>{title}</title>\
                 <style>{css}</style></head><body class=\"pk-export-page\">{panel}</body></html>\n"
            ),
        }
    }

    /// Paint spec-authored `content` for panel `id`; fails with the binding
    /// id when the content waits on a host.
    pub fn content(
        &self,
        body_w: f64,
        body_h: f64,
        id: &str,
        content: &ContentSpec,
    ) -> Result<String, String> {
        if let Some(binding) = content.binding() {
            return Err(format!(
                "{} content is bound to `{binding}`; inline its value to export it",
                content.kind()
            ));
        }
        let (id, content) = (id.to_owned(), content.clone());
        Ok(self.panel(body_w, body_h, move || {
            inline_content(&id, &content).unwrap_or_else(|| rsx! {})
        }))
    }

    /// Paint `chart` laid out with `outline`, sized to fit it.
    pub fn statechart(&self, chart: &Statechart, outline: &Outline) -> String {
        let laid = layout(chart, &outline.folds(chart, &[]), Options::default());
        let (w, h) = laid.size_px();
        let label = chart.name.clone();
        self.panel(w.into(), h.into(), move || {
            rsx! { StatechartView { layout: laid.clone(), marks: Marks::default(), label: label.clone() } }
        })
    }
}

#[derive(Props, Clone)]
struct RootProps {
    body: Rc<dyn Fn() -> Element>,
}

impl PartialEq for RootProps {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.body, &other.body)
    }
}

#[allow(non_snake_case)]
fn Root(props: RootProps) -> Element {
    (props.body)()
}

fn render(body: Rc<dyn Fn() -> Element>) -> String {
    let mut dom = VirtualDom::new_with_props(Root, RootProps { body });
    dom.rebuild_in_place();
    markup::render(&dom)
}

/// Every class name used in `markup`'s `class="…"` attributes.
fn classes(markup: &str) -> HashSet<&str> {
    markup
        .split("class=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .flat_map(str::split_whitespace)
        .collect()
}

/// `panel-kit.css` with `theme`'s tokens, pruned to rules `used` can match,
/// then the export frame rules.
fn stylesheet(theme: &ThemeTokens, used: &HashSet<&str>) -> String {
    let css = crate::CSS;
    let (head, tail) = match (css.find(THEME_BEGIN), css.find(THEME_END)) {
        (Some(begin), Some(end)) => (&css[..begin], &css[end + THEME_END.len()..]),
        _ => ("", css),
    };
    let mut out = css_root_block(theme);
    out.push_str(&prune(&strip_comments(head), used));
    out.push_str(&prune(&strip_comments(tail), used));
    out.push_str(EXPORT_CSS);
    out
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start + 2..]
            .find("*/")
            .map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    out.push_str(rest);
    out
}

/// The rules of comment-free `css` whose selectors can match markup using
/// only `used` classes. Conditional groups (`@media`, `@supports`,
/// `@container`) keep their matching rules; other at-rules
/// (`@keyframes`, `@font-face`, `@import`) are dropped.
fn prune(css: &str, used: &HashSet<&str>) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(open) = rest.find(['{', ';']) {
        let prelude = rest[..open].trim();
        if rest.as_bytes()[open] == b';' {
            rest = &rest[open + 1..];
            continue;
        }
        let close = block_end(rest, open);
        let block = &rest[open + 1..close];
        rest = &rest[(close + 1).min(rest.len())..];
        if let Some(at) = prelude.strip_prefix('@') {
            if ["media", "supports", "container"]
                .iter()
                .any(|kw| at.starts_with(kw))
            {
                let inner = prune(block, used);
                if !inner.is_empty() {
                    let _ = writeln!(out, "{prelude} {{\n{inner}}}");
                }
            }
            continue;
        }
        if split_top(prelude, ',').any(|selector| matches(selector, used)) {
            let _ = writeln!(out, "{prelude} {{{}}}", block.trim());
        }
    }
    out
}

/// Index of the `}` closing the block opened at `open`, or the end.
fn block_end(css: &str, open: usize) -> usize {
    let mut depth = 0usize;
    for (i, b) in css.bytes().enumerate().skip(open) {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    css.len()
}

/// `text` split at `sep` outside parentheses and brackets.
fn split_top(text: &str, sep: char) -> impl Iterator<Item = &str> {
    let mut depth = 0i32;
    let mut start = 0;
    let mut parts = Vec::new();
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if c == sep && depth == 0 => {
                parts.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts.into_iter()
}

/// Whether every class `selector` requires outside `:not(…)`-style
/// arguments and attribute brackets is in `used`.
fn matches(selector: &str, used: &HashSet<&str>) -> bool {
    let bytes = selector.as_bytes();
    let mut depth = 0i32;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'.' if depth == 0 => {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'-' | b'_'))
                {
                    end += 1;
                }
                if !used.contains(&selector[start..end]) {
                    return false;
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    true
}

mod markup;

#[cfg(test)]
mod tests;
