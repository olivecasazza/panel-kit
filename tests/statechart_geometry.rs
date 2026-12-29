//! `StatechartView`'s produced geometry against real SSR output: the SVG
//! scales to its panel width (no fixed width/height attrs, viewBox carries
//! the intrinsic size, the stylesheet does the scaling), and the arrow band
//! leaves the labels a real padding.

use dioxus::prelude::*;
use panel_kit::widgets::StatechartView;
use panel_kit_core::widgets::statechart::layout::{
    layout, End, Folds, Layout, Options, CELL_PX, GAP_PX,
};
use panel_kit_core::widgets::statechart::sample;

const CSS: &str = include_str!("../assets/panel-kit.css");

#[component]
fn Probe(layout: Layout) -> Element {
    let marks = layout.marks(&sample::ticket(), None, &[], &[]);
    rsx! { StatechartView { layout, marks } }
}

fn render() -> String {
    let laid = layout(&sample::ticket(), &Folds::new(), Options::default());
    let mut dom = VirtualDom::new_with_props(Probe, ProbeProps { layout: laid });
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

fn svg_tag(html: &str) -> String {
    let start = html.find("<svg").expect("the chart renders an svg");
    let end = html[start..]
        .find('>')
        .map(|offset| start + offset)
        .expect("the svg tag closes");
    html[start..=end].to_owned()
}

#[test]
fn the_svg_scales_to_its_panel_instead_of_pinning_its_intrinsic_size() {
    // Fixed width/height attrs stranded dead space in a wide panel and
    // clipped the bottom rows in a short one; the viewBox keeps the
    // intrinsic ratio and the stylesheet scales the element.
    let tag = svg_tag(&render());
    assert!(
        tag.contains("viewBox=\"0 0"),
        "the viewBox must carry the intrinsic size: {tag}"
    );
    assert!(!tag.contains("width="), "no fixed width attr: {tag}");
    assert!(!tag.contains("height="), "no fixed height attr: {tag}");

    assert!(
        CSS.contains(".pk-sc-svg { display:block; width:100%; height:auto"),
        "the chart must scale to its body's width and keep its aspect ratio"
    );
}

#[test]
fn lines_leave_their_labels_a_real_padding() {
    // `GAP_PX` is the gap between a row's label end and the line leaving it.
    // At a hairline the arrow band reads as glued to the text.
    assert!(
        GAP_PX >= 10.0,
        "the label-to-band gap must be a real padding, got {GAP_PX}px"
    );

    let laid = layout(&sample::ticket(), &Folds::new(), Options::default());
    let stubbed = laid
        .rows
        .iter()
        .find(|row| matches!(row.end, End::Internal | End::Unresolved { .. }))
        .expect("the sample ticket has an internal or unresolved transition");
    let expected = stubbed.label_end as f32 * CELL_PX + GAP_PX;

    let html = render();
    let needle = format!("x1=\"{expected}\"");
    assert!(
        html.contains(&needle),
        "a stub leaving `{} …` must start {GAP_PX}px after its label \
         ({expected}px); rendered svg has no {needle:?}",
        stubbed.key
    );
}
