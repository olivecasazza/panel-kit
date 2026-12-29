use std::collections::HashSet;

use panel_kit_core::theme::{PanelPaint, ThemeTokens};
use panel_kit_core::widgets::statechart::layout::{layout, Options, Outline};
use panel_kit_core::widgets::statechart::sample;
use panel_kit_core::widgets::ContentSpec;

use dioxus::prelude::*;

use super::{markup, prune, Export, Format};

/// Every content kind, as the spec reference authors it.
const REFERENCE: &str =
    include_str!("../../tools/spec-parity/fixtures/workspace-spec-reference.json");

fn reference_contents() -> Vec<ContentSpec> {
    let spec: serde_json::Value = serde_json::from_str(REFERENCE).unwrap();
    spec["panels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|panel| serde_json::from_value(panel["content"].clone()).unwrap())
        .collect()
}

fn export(format: Format, theme: &ThemeTokens) -> Export<'_> {
    Export {
        title: "a < b & c",
        theme,
        format,
    }
}

/// `svg` parsed as XML; on failure, the error and the text around it.
fn parse<'a>(what: &str, svg: &'a str) -> roxmltree::Document<'a> {
    roxmltree::Document::parse(svg).unwrap_or_else(|error| {
        let pos = error.pos();
        let line = svg.lines().nth(pos.row as usize - 1).unwrap_or_default();
        let col = line
            .char_indices()
            .nth(pos.col as usize - 1)
            .map_or(0, |(i, _)| i);
        let from = line.floor_char_boundary(col.saturating_sub(160));
        let to = line.ceil_char_boundary((col + 80).min(line.len()));
        panic!("{what} export is not XML: {error}\n…{}…", &line[from..to])
    })
}

/// An SVG an `<img>` cannot parse renders as a broken image.
#[test]
fn every_inline_content_kind_exports_well_formed_svg() {
    let theme = ThemeTokens::dark();
    let mut exported = HashSet::new();
    for content in reference_contents() {
        if content.binding().is_some() {
            continue;
        }
        let svg = export(Format::Svg, &theme)
            .content(320.0, 200.0, "ref", &content)
            .unwrap();
        parse(content.kind(), &svg);
        exported.insert(content.kind());
    }
    for kind in [
        "text",
        "badges",
        "table",
        "time_series",
        "gauges",
        "flamegraph",
        "boxplot",
        "meter",
        "status",
        "spinner",
        "form",
    ] {
        assert!(exported.contains(kind), "reference has no inline {kind}");
    }
}

#[test]
fn bound_content_is_refused_with_its_binding() {
    let theme = ThemeTokens::dark();
    let bound: Vec<_> = reference_contents()
        .into_iter()
        .filter(|c| c.binding().is_some())
        .collect();
    assert!(!bound.is_empty());
    for content in bound {
        let error = export(Format::Svg, &theme)
            .content(320.0, 200.0, "ref", &content)
            .unwrap_err();
        assert!(error.contains(content.binding().unwrap()), "{error}");
    }
}

#[test]
fn statechart_svg_is_sized_to_its_layout_and_styled() {
    let theme = ThemeTokens::dark();
    for sample in sample::ALL {
        let chart = (sample.chart)();
        let svg = export(Format::Svg, &theme).statechart(&chart, &Outline::All);
        let doc = parse(sample.name, &svg);
        let (w, h) = layout(&chart, &Outline::All.folds(&chart, &[]), Options::default()).size_px();
        let (fw, fh) = PanelPaint::css_px(&theme).frame_size(w.into(), h.into());
        let root = doc.root_element();
        assert_eq!(
            root.attribute("width"),
            Some(fw.ceil().to_string().as_str()),
            "{}",
            sample.name
        );
        assert_eq!(
            root.attribute("height"),
            Some(fh.ceil().to_string().as_str()),
            "{}",
            sample.name
        );
        assert!(
            svg.contains(".pk-sc-s"),
            "{}: statechart rules pruned away",
            sample.name
        );
        assert!(
            !svg.contains(".pk-chart-svg"),
            "{}: unused chart rules kept",
            sample.name
        );
    }
}

#[test]
fn html_export_carries_the_chosen_theme() {
    let paper = ThemeTokens::paper();
    let html = export(Format::Html, &paper).statechart(&(sample::ALL[0].chart)(), &Outline::All);
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains(&crate::theme::css_root_block(&paper)));
    assert!(!html.contains(&crate::theme::css_root_block(&ThemeTokens::dark())));
}

#[test]
fn prune_keeps_only_rules_the_markup_can_match() {
    let css = ".a { x:1 }\n.b { y:1 }\n.a .c { z:1 }\n:root { --v:1 }\n.a:not(.gone), .b { q:1 }\n\
               @keyframes spin { from { r:0 } to { r:1 } }\n\
               @media (prefers-reduced-motion: reduce) { .a { m:1 } .b { n:1 } }\n\
               @media print { .b { p:1 } }\n@import url(x.css);\n.a > .a.d { w:1 }";
    let used = HashSet::from(["a"]);
    let out = prune(css, &used);
    for kept in [
        ".a {x:1}",
        ":root {--v:1}",
        ".a:not(.gone), .b {q:1}",
        "@media (prefers-reduced-motion: reduce) {\n.a {m:1}\n}",
    ] {
        assert!(out.contains(kept), "missing `{kept}` in\n{out}");
    }
    for dropped in ["y:1", "z:1", "keyframes", "n:1", "print", "import", "w:1"] {
        assert!(!out.contains(dropped), "kept `{dropped}` in\n{out}");
    }
}

/// Attribute text is escaped (a quote in a label must not end it), booleans
/// appear only when set, listeners never, and SVG declares its namespace.
#[test]
fn markup_is_quoted_escaped_and_namespaced() {
    fn app() -> Element {
        let tip = "say \"hi\" & <go>";
        let n = 2;
        rsx! {
            div { title: "{tip}", hidden: false, onclick: |_| {}, width: "10px",
                input { checked: true, disabled: false, value: "{n}" }
                svg { rect { "data-n": n } }
                "{tip}"
            }
        }
    }
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    assert_eq!(
        markup::render(&dom),
        "<div title=\"say &quot;hi&quot; &amp; &lt;go&gt;\" style=\"width:10px;\">\
         <input checked=\"checked\" value=\"2\"/>\
         <svg xmlns=\"http://www.w3.org/2000/svg\"><rect data-n=\"2\"/></svg>\
         say \"hi\" &amp; &lt;go&gt;</div>"
    );
}
