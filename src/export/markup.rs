//! A rendered `VirtualDom` as markup that parses both as HTML and as XML,
//! which an SVG `foreignObject` requires: every attribute quoted and
//! escaped, boolean attributes only when set, an `xmlns` wherever the element
//! namespace changes, and only void and SVG elements self-closed. Listeners
//! and hydration markers are left out.

use std::fmt::Write as _;

use dioxus::dioxus_core::{
    Attribute, AttributeValue, DynamicNode, ScopeId, TemplateAttribute, TemplateNode, VNode,
    VirtualDom,
};

const XHTML: &str = "http://www.w3.org/1999/xhtml";
const SVG: &str = "http://www.w3.org/2000/svg";

/// HTML attributes whose presence alone means true.
const BOOL_ATTRS: &[&str] = &[
    "allowfullscreen",
    "async",
    "autofocus",
    "autoplay",
    "checked",
    "controls",
    "default",
    "defer",
    "disabled",
    "formnovalidate",
    "hidden",
    "inert",
    "ismap",
    "itemscope",
    "loop",
    "multiple",
    "muted",
    "nomodule",
    "novalidate",
    "open",
    "playsinline",
    "readonly",
    "required",
    "reversed",
    "selected",
];

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// The root scope of a rebuilt `dom`, its outermost elements in the XHTML
/// namespace.
pub(super) fn render(dom: &VirtualDom) -> String {
    let mut out = String::new();
    let root = dom
        .get_scope(ScopeId::ROOT)
        .expect("rebuilt dom has a root scope");
    vnode(&mut out, dom, root.root_node(), XHTML);
    out
}

fn vnode(out: &mut String, dom: &VirtualDom, node: &VNode, ns: &str) {
    for root in node.template.roots {
        template(out, dom, node, root, ns);
    }
}

fn template(out: &mut String, dom: &VirtualDom, node: &VNode, part: &TemplateNode, ns: &str) {
    match part {
        TemplateNode::Element {
            tag,
            namespace,
            attrs,
            children,
        } => {
            let own = namespace.unwrap_or(XHTML);
            out.push('<');
            out.push_str(tag);
            if own != ns {
                let _ = write!(out, " xmlns=\"{own}\"");
            }
            let mut style = String::new();
            let mut inner = None;
            let mut attr = |name: &str, namespace: Option<&str>, value: &AttributeValue| {
                let text = match value {
                    AttributeValue::Text(text) => text.clone(),
                    AttributeValue::Float(f) => f.to_string(),
                    AttributeValue::Int(i) => i.to_string(),
                    AttributeValue::Bool(b) => b.to_string(),
                    AttributeValue::Listener(_) | AttributeValue::Any(_) | AttributeValue::None => {
                        return
                    }
                };
                if name == "dangerous_inner_html" {
                    inner = Some(text);
                } else if namespace == Some("style") {
                    let _ = write!(style, "{name}:{text};");
                } else if BOOL_ATTRS.contains(&name) {
                    if !matches!(text.as_str(), "" | "0" | "false") {
                        let _ = write!(out, " {name}=\"{name}\"");
                    }
                } else {
                    let _ = write!(out, " {name}=\"{}\"", escape(&text, true));
                }
            };
            for template_attr in *attrs {
                match template_attr {
                    TemplateAttribute::Static {
                        name,
                        value,
                        namespace,
                    } => {
                        attr(name, *namespace, &AttributeValue::Text((*value).to_owned()));
                    }
                    TemplateAttribute::Dynamic { id } => {
                        for Attribute {
                            name,
                            value,
                            namespace,
                            ..
                        } in node.dynamic_attrs[*id].iter()
                        {
                            attr(name, *namespace, value);
                        }
                    }
                }
            }
            if !style.is_empty() {
                let _ = write!(out, " style=\"{}\"", escape(&style, true));
            }
            if children.is_empty() && inner.is_none() && (own == SVG || VOID.contains(tag)) {
                out.push_str("/>");
                return;
            }
            out.push('>');
            match inner {
                Some(html) => out.push_str(&html),
                None => {
                    for child in *children {
                        template(out, dom, node, child, own);
                    }
                }
            }
            let _ = write!(out, "</{tag}>");
        }
        TemplateNode::Text { text } => out.push_str(&escape(text, false)),
        TemplateNode::Dynamic { id } => match &node.dynamic_nodes[*id] {
            DynamicNode::Component(component) => {
                if let Some(scope) = component.mounted_scope(*id, node, dom) {
                    vnode(out, dom, scope.root_node(), ns);
                }
            }
            DynamicNode::Text(text) => out.push_str(&escape(&text.value, false)),
            DynamicNode::Fragment(nodes) => {
                for child in nodes {
                    vnode(out, dom, child, ns);
                }
            }
            DynamicNode::Placeholder(_) => {}
        },
    }
}

/// `text` with `&`, `<` and `>` escaped, and `"` too inside an attribute.
pub(super) fn escape(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}
