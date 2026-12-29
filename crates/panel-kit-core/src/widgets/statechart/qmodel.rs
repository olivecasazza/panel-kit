//! Reader of the QModel file format (`qmodel-1`, XML form): every class's
//! `<statechart>` as a [`Statechart`]. Structure outside statecharts
//! (attributes, operations, files, docs) is skipped.
//!
//! Format: Section 3 of the paper and `schema/qmodel-1.xsd` of
//! <https://github.com/QuantumLeaps/ai-statechart>.

use std::fmt;

use super::{Branch, History, HistoryKind, Initial, State, Statechart, Target, Tran};

/// A syntax or structure error at a 1-based source line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// Line of the offending markup.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

/// Elements whose content is user text (one CDATA section).
const BLOCKS: [&str; 7] = ["doc", "entry", "exit", "guard", "action", "code", "text"];

#[derive(Debug, Default)]
struct Node {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
    line: usize,
}

impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn kids<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.tag == tag)
    }

    /// Text of the first `tag` child, without the CDATA framing newlines;
    /// `None` when absent or blank.
    fn block(&self, tag: &str) -> Option<String> {
        self.kids(tag).next().and_then(|b| block_text(&b.text))
    }

    fn need(&self, name: &str) -> Result<String, Error> {
        self.attr(name).map(str::to_owned).ok_or_else(|| Error {
            line: self.line,
            message: format!("<{}> needs a `{name}` attribute", self.tag),
        })
    }
}

fn block_text(raw: &str) -> Option<String> {
    let body = raw.strip_prefix('\n').unwrap_or(raw);
    let lines: Vec<&str> = body.lines().collect();
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |i| i + 1);
    let text = lines[..end].join("\n");
    (!text.trim().is_empty()).then_some(text)
}

fn decode(raw: &str, line: usize) -> Result<String, Error> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let end = tail.find(';').ok_or_else(|| Error {
            line,
            message: "bare `&` (write &amp;)".to_owned(),
        })?;
        let name = &tail[..end];
        let ch = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => name
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32)
                .ok_or_else(|| Error {
                    line,
                    message: format!("unknown entity `&{name};`"),
                })?,
        };
        out.push(ch);
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    line: usize,
}

impl<'a> Parser<'a> {
    fn err(&self, message: impl Into<String>) -> Error {
        Error {
            line: self.line,
            message: message.into(),
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn advance(&mut self, n: usize) -> &'a str {
        let taken = &self.src[self.pos..self.pos + n];
        self.line += taken.bytes().filter(|&b| b == b'\n').count();
        self.pos += n;
        taken
    }

    /// Advance past `close`, returning the text before it.
    fn until(&mut self, close: &str, what: &str) -> Result<&'a str, Error> {
        let at = self
            .rest()
            .find(close)
            .ok_or_else(|| self.err(format!("unterminated {what}")))?;
        let body = self.advance(at);
        self.advance(close.len());
        Ok(body)
    }

    fn name(&mut self) -> Result<&'a str, Error> {
        let len = self
            .rest()
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')))
            .unwrap_or(self.rest().len());
        if len == 0 {
            return Err(self.err("malformed tag"));
        }
        Ok(self.advance(len))
    }

    fn skip_ws(&mut self) {
        let len = self.rest().len() - self.rest().trim_start().len();
        self.advance(len);
    }

    fn document(mut self) -> Result<Node, Error> {
        let mut stack: Vec<Node> = vec![Node::default()];
        while !self.rest().is_empty() {
            let rest = self.rest();
            let text_len = rest.find('<').unwrap_or(rest.len());
            if text_len > 0 {
                let line = self.line;
                let text = self.advance(text_len);
                let top = stack.last_mut().expect("root stays on the stack");
                if BLOCKS.contains(&top.tag.as_str()) {
                    top.text.push_str(&decode(text, line)?);
                } else if !text.trim().is_empty() {
                    return Err(Error {
                        line,
                        message: format!("text outside a block element: `{}`", text.trim()),
                    });
                }
                continue;
            }
            if rest.starts_with("<![CDATA[") {
                self.advance(9);
                let body = self.until("]]>", "CDATA section")?;
                stack
                    .last_mut()
                    .expect("root stays on the stack")
                    .text
                    .push_str(body);
            } else if rest.starts_with("<!--") {
                self.until("-->", "comment")?;
            } else if rest.starts_with("<?") {
                self.until("?>", "processing instruction")?;
            } else if rest.starts_with("</") {
                self.advance(2);
                let name = self.name()?;
                self.skip_ws();
                if !self.rest().starts_with('>') {
                    return Err(self.err("malformed end tag"));
                }
                self.advance(1);
                let node = stack.pop().filter(|_| !stack.is_empty());
                match node {
                    Some(node) if node.tag == name => stack
                        .last_mut()
                        .expect("root stays on the stack")
                        .children
                        .push(node),
                    Some(node) => {
                        return Err(self.err(format!("</{name}> does not match <{}>", node.tag)))
                    }
                    None => return Err(self.err(format!("</{name}> without a start tag"))),
                }
            } else {
                let line = self.line;
                self.advance(1);
                let tag = self.name()?.to_owned();
                let mut node = Node {
                    tag,
                    line,
                    ..Node::default()
                };
                let closed = loop {
                    self.skip_ws();
                    if self.rest().starts_with("/>") {
                        self.advance(2);
                        break true;
                    }
                    if self.rest().starts_with('>') {
                        self.advance(1);
                        break false;
                    }
                    let key = self.name()?.to_owned();
                    self.skip_ws();
                    if !self.rest().starts_with('=') {
                        return Err(self.err(format!("attribute `{key}` needs a value")));
                    }
                    self.advance(1);
                    self.skip_ws();
                    let quote = match self.rest().chars().next() {
                        Some(q @ ('"' | '\'')) => q,
                        _ => return Err(self.err(format!("attribute `{key}` must be quoted"))),
                    };
                    self.advance(1);
                    let line = self.line;
                    let raw = self.until(&quote.to_string(), "attribute value")?;
                    node.attrs.push((key, decode(raw, line)?));
                };
                if closed {
                    stack
                        .last_mut()
                        .expect("root stays on the stack")
                        .children
                        .push(node);
                } else {
                    stack.push(node);
                }
            }
        }
        if stack.len() > 1 {
            let open = stack.pop().expect("checked length");
            return Err(Error {
                line: open.line,
                message: format!("<{}> is never closed", open.tag),
            });
        }
        Ok(stack.pop().expect("root stays on the stack"))
    }
}

fn target(node: &Node) -> Option<Target> {
    node.attr("target").map(|state| Target {
        state: state.to_owned(),
        via_history: node.attr("via") == Some("history"),
    })
}

fn branches(node: &Node) -> Vec<Branch> {
    node.children
        .iter()
        .filter(|c| c.tag == "choice" || c.tag == "else")
        .map(|c| Branch {
            guard: if c.tag == "choice" {
                Some(c.block("guard").unwrap_or_default())
            } else {
                None
            },
            target: target(c),
            action: c.block("action"),
            branches: branches(c),
        })
        .collect()
}

fn initial(node: &Node) -> Result<Option<Initial>, Error> {
    node.kids("initial")
        .next()
        .map(|i| {
            Ok(Initial {
                target: i.need("target")?,
                action: i.block("action"),
            })
        })
        .transpose()
}

fn state(node: &Node) -> Result<State, Error> {
    let history = node.kids("history").next().map(|h| History {
        kind: if h.attr("type") == Some("deep") {
            HistoryKind::Deep
        } else {
            HistoryKind::Shallow
        },
        target: h.attr("target").map(str::to_owned),
    });
    let trans = node
        .kids("tran")
        .map(|t| {
            Ok(Tran {
                trig: t.need("trig")?,
                target: target(t),
                action: t.block("action"),
                branches: branches(t),
                when: Vec::new(),
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(State {
        name: node.need("name")?,
        parent: node.attr("super").map(str::to_owned),
        parallel: false,
        entry: node.block("entry"),
        exit: node.block("exit"),
        initial: initial(node)?,
        history,
        trans,
        terminal: false,
    })
}

fn collect(node: &Node, out: &mut Vec<Statechart>) -> Result<(), Error> {
    for child in &node.children {
        match child.tag.as_str() {
            "package" => collect(child, out)?,
            "class" => {
                if let Some(sc) = child.kids("statechart").next() {
                    out.push(Statechart {
                        name: child.need("name")?,
                        initial: initial(sc)?,
                        states: sc.kids("state").map(state).collect::<Result<_, _>>()?,
                    });
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Every statechart in a QModel document, in file order.
pub fn read(text: &str) -> Result<Vec<Statechart>, Error> {
    let src = text.strip_prefix('\u{feff}').unwrap_or(text);
    let root = Parser {
        src,
        pos: 0,
        line: 1,
    }
    .document()?;
    let model = root.kids("model").next().ok_or_else(|| Error {
        line: 1,
        message: "no <model> element".to_owned(),
    })?;
    let mut out = Vec::new();
    collect(model, &mut out)?;
    Ok(out)
}
