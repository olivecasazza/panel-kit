//! Grammar packages: the declarative, JSON-authored import description shared
//! by every engine, plus the compiled handle that parses input into a [`Site`].
//!
//! A package is engine-tagged (`pest`, `json`, or `okf`). The envelope
//! (metadata, limits) is identical across engines; the `parser` body is
//! engine-specific. Limits are clamped to [`HARD_LIMITS`] at compile time and
//! enforced while mapping — records are rejected, never truncated. A pest
//! package that declares `line_records` also lets
//! [`CompiledGrammar::parse_append`] parse only an appended suffix.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::GrammarError;
use crate::site::Site;
use crate::{emitter, json_engine, okf, pest_engine};

/// Supported package format version.
pub const FORMAT_VERSION: u32 = 1;

/// Ceiling applied to every declared limit. A package may request less; a
/// larger request is clamped down to these values.
pub const HARD_LIMITS: Limits = Limits {
    grammar_bytes: 64 * 1024,
    input_bytes: 256 * 1024 * 1024,
    nodes: 1_000_000,
    edges: 500_000,
};

/// A complete, JSON-authored grammar package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrammarPackage {
    /// Package format version; must equal [`FORMAT_VERSION`].
    pub format_version: u32,
    /// Identity and release metadata.
    pub metadata: Metadata,
    /// Declared storage limits.
    pub limits: Limits,
    /// Engine-specific parser configuration.
    pub parser: ParserSpec,
    /// The export side: serializes objects so they parse back unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emitter: Option<EmitterSpec>,
}

/// Engine-tagged emitter configuration; the engine must match the parser's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "engine", rename_all = "snake_case")]
pub enum EmitterSpec {
    /// Pest line templates.
    Pest(PestEmitter),
    /// Records at the parser's object pointer, through its member map.
    Json(JsonEmitter),
}

/// JSON emitter: no settings; the parser's pointer and member map invert.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonEmitter {}

/// Pest emitter: one line per object from a template with `{id}`, `{title}`,
/// `{kind}`, `{tags}` and `{fields}` holes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PestEmitter {
    /// Object line template.
    pub object: String,
    /// Joins tags in `{tags}`.
    #[serde(default = "default_tags_separator")]
    pub tags_separator: String,
    /// Joins `key<assign>value` pairs in `{fields}`, in key order.
    #[serde(default = "default_fields_separator")]
    pub fields_separator: String,
    /// Between a field's key and value.
    #[serde(default = "default_field_assign")]
    pub field_assign: String,
}

fn default_tags_separator() -> String {
    ",".to_owned()
}

fn default_fields_separator() -> String {
    ";".to_owned()
}

fn default_field_assign() -> String {
    "=".to_owned()
}

/// Identity and release metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    /// Stable package id, also the compiled grammar id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Package version string.
    pub version: String,
    /// One-line description.
    pub description: String,
}

/// Storage limits declared by a package. Clamped to [`HARD_LIMITS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Maximum inline grammar byte length (pest engine).
    pub grammar_bytes: usize,
    /// Maximum input byte length.
    pub input_bytes: usize,
    /// Maximum node records.
    pub nodes: usize,
    /// Maximum edge records.
    pub edges: usize,
}

impl Limits {
    /// Reject zero limits and clamp each to [`HARD_LIMITS`].
    fn effective(self) -> Result<Limits, GrammarError> {
        for (name, value) in [
            ("grammar_bytes", self.grammar_bytes),
            ("input_bytes", self.input_bytes),
            ("nodes", self.nodes),
            ("edges", self.edges),
        ] {
            if value == 0 {
                return Err(GrammarError::ZeroLimit { name });
            }
        }
        Ok(Limits {
            grammar_bytes: self.grammar_bytes.min(HARD_LIMITS.grammar_bytes),
            input_bytes: self.input_bytes.min(HARD_LIMITS.input_bytes),
            nodes: self.nodes.min(HARD_LIMITS.nodes),
            edges: self.edges.min(HARD_LIMITS.edges),
        })
    }
}

/// Engine-tagged parser configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "engine", rename_all = "snake_case")]
pub enum ParserSpec {
    /// Runtime pest grammar with a semantic capture map.
    Pest(PestSpec),
    /// Declarative JSON pointer + field map.
    Json(JsonSpec),
    /// OKF bundles (YAML frontmatter + CommonMark) with data-declared rules.
    Okf(OkfSpec),
}

/// Pest engine configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PestSpec {
    /// Rule invoked for the complete input.
    pub root_rule: String,
    /// Inline `.pest` grammar source.
    pub grammar: String,
    /// Semantic capture-rule bindings.
    pub captures: CaptureRules,
    /// Declares the input a sequence of line records: whole lines, the newline after the last
    /// optional. Input ending at a line boundary can then be followed by more records and parsed
    /// apart from them. A grammar with a header, footer, continuation lines, lookahead past a
    /// record or the pest stack must not declare it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub line_records: bool,
}

/// Capture-rule bindings mapping pest rule names to canonical site roles.
/// Mirrors jump-cannon's `crates/importer/src/pest.rs` capture contract.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureRules {
    /// Rule matching a whole node record.
    pub node: String,
    /// Rule capturing a node's id.
    pub id: String,
    /// Rule capturing a node's title.
    pub title: String,
    /// Rule capturing a node's kind.
    pub kind: String,
    /// Rule capturing one tag.
    pub tag: String,
    /// Rule matching one property.
    pub property: String,
    /// Rule capturing a property key.
    pub key: String,
    /// Rule capturing a property value.
    pub value: String,
    /// Rule matching a whole edge record.
    pub edge: String,
    /// Rule capturing an edge source.
    pub source: String,
    /// Rule capturing an edge target.
    pub target: String,
    /// Optional rule capturing an edge kind; unbound leaves edges untyped.
    #[serde(default)]
    pub edge_kind: Option<String>,
}

impl CaptureRules {
    /// The eleven required roles as `(role, rule)` pairs.
    pub(crate) fn required(&self) -> [(&'static str, &str); 11] {
        [
            ("node", &self.node),
            ("id", &self.id),
            ("title", &self.title),
            ("kind", &self.kind),
            ("tag", &self.tag),
            ("property", &self.property),
            ("key", &self.key),
            ("value", &self.value),
            ("edge", &self.edge),
            ("source", &self.source),
            ("target", &self.target),
        ]
    }
}

/// JSON engine configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonSpec {
    /// JSON pointer to the nodes array.
    pub nodes: String,
    /// JSON pointer to the morphisms array; absent means a records-only site.
    #[serde(default)]
    pub edges: Option<String>,
    /// Object member mapping.
    pub node: JsonNodeMap,
    /// Morphism member mapping; required only when `edges` is present.
    #[serde(default)]
    pub edge: Option<JsonEdgeMap>,
}

/// Member names mapping a JSON node object onto a [`Object`](crate::site::Object).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonNodeMap {
    /// Member holding the id.
    pub id: String,
    /// Member holding the title.
    pub title: String,
    /// Member holding the kind.
    pub kind: String,
    /// Member holding the tags array; `None` leaves tags empty.
    #[serde(default)]
    pub tags: Option<String>,
    /// Members projected into node fields, in output-independent order.
    pub fields: Vec<String>,
}

/// Member names mapping a JSON edge object onto an [`Morphism`](crate::site::Morphism).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonEdgeMap {
    /// Member holding the source id.
    pub source: String,
    /// Member holding the target id.
    pub target: String,
    /// Member holding the edge kind; `None` leaves edges untyped.
    #[serde(default)]
    pub kind: Option<String>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// OKF engine configuration. OKF's rules are data, not grammar text: this
/// table is what the engine reads, bounded like an inline pest grammar by
/// [`Limits::grammar_bytes`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OkfSpec {
    /// Frontmatter `type` → site kind; an unmapped type takes `default_kind`.
    pub kinds: BTreeMap<String, String>,
    /// Site kind for a `type` the map does not name.
    pub default_kind: String,
    /// Frontmatter pointer → morphism kind. `sources[*].resource` walks each
    /// element of a sequence; `executor.resource` walks a mapping; a bare
    /// segment reads a scalar.
    pub link_rules: BTreeMap<String, String>,
    /// Morphism kind for CommonMark links in the body.
    pub body_links: String,
    /// Frontmatter keys projected into `Object.fields`; `trust` is always
    /// derived and cannot be projected.
    pub fields: Vec<String>,
    /// Site kind for a bundle object.
    pub bundle_kind: String,
    /// Morphism kind from a bundle to each of its concepts.
    pub contains_kind: String,
}

impl GrammarPackage {
    /// Decode a package from JSON, rejecting unknown keys.
    pub fn from_json_str(text: &str) -> Result<Self, GrammarError> {
        serde_json::from_str(text).map_err(|error| GrammarError::Json(error.to_string()))
    }

    /// Validate the envelope and build a parser ready to map input.
    pub fn compile(&self) -> Result<CompiledGrammar, GrammarError> {
        if self.format_version != FORMAT_VERSION {
            return Err(GrammarError::UnsupportedVersion {
                found: self.format_version,
                supported: FORMAT_VERSION,
            });
        }
        let limits = self.limits.effective()?;
        let engine = match &self.parser {
            ParserSpec::Pest(spec) => {
                CompiledEngine::Pest(pest_engine::compile(spec, limits.grammar_bytes)?)
            }
            ParserSpec::Json(spec) => CompiledEngine::Json(json_engine::compile(spec)),
            ParserSpec::Okf(spec) => CompiledEngine::Okf(okf::compile(spec, limits.grammar_bytes)?),
        };
        let emitter = match (&self.parser, &self.emitter, &engine) {
            (_, None, _) => None,
            (ParserSpec::Json(spec), Some(EmitterSpec::Json(_)), _) => {
                Some(CompiledEmitter::Json(spec.clone()))
            }
            (ParserSpec::Pest(_), Some(EmitterSpec::Pest(spec)), CompiledEngine::Pest(parser)) => {
                let template = emitter::compile_template(spec)?;
                template.check_round_trip(parser, &limits)?;
                Some(CompiledEmitter::Pest(template))
            }
            (parser, Some(spec), _) => {
                return Err(GrammarError::EmitterEngine {
                    parser: match parser {
                        ParserSpec::Pest(_) => "pest",
                        ParserSpec::Json(_) => "json",
                        ParserSpec::Okf(_) => "okf",
                    },
                    emitter: match spec {
                        EmitterSpec::Pest(_) => "pest",
                        EmitterSpec::Json(_) => "json",
                    },
                })
            }
        };
        if let CompiledEngine::Pest(parser) = &engine {
            if parser.line_records() {
                let template = match &emitter {
                    Some(CompiledEmitter::Pest(template)) => Some(template),
                    _ => None,
                };
                parser.check_line_records(template, &limits)?;
            }
        }
        Ok(CompiledGrammar {
            id: self.metadata.id.clone(),
            limits,
            engine,
            emitter,
        })
    }

    /// The engine's own source document: the inline `.pest` grammar verbatim
    /// for the pest engine, and the indented parser spec for the engines whose
    /// rules are data (`json`, `okf`) rather than grammar text. A host that
    /// shows the grammar shows this.
    pub fn source_document(&self) -> String {
        match &self.parser {
            ParserSpec::Pest(spec) => spec.grammar.clone(),
            ParserSpec::Json(_) | ParserSpec::Okf(_) => {
                serde_json::to_string_pretty(&self.parser).unwrap_or_default()
            }
        }
    }

    /// Monaco language id the source document is written in: the `pest`
    /// tokenizer for a pest grammar, Monaco's own `json` for the data-driven
    /// engines.
    pub fn source_language(&self) -> &'static str {
        match &self.parser {
            ParserSpec::Pest(_) => "pest",
            ParserSpec::Json(_) | ParserSpec::Okf(_) => "json",
        }
    }
}

/// A compiled grammar bound to its effective limits, ready to parse input.
pub struct CompiledGrammar {
    id: String,
    limits: Limits,
    engine: CompiledEngine,
    emitter: Option<CompiledEmitter>,
}

enum CompiledEngine {
    Pest(pest_engine::CompiledPest),
    Json(json_engine::CompiledJson),
    Okf(okf::CompiledOkf),
}

enum CompiledEmitter {
    Pest(emitter::CompiledTemplate),
    Json(JsonSpec),
}

impl CompiledGrammar {
    /// The compiled package id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Serialize the `support` objects of `site` so that parsing the bytes with
    /// this grammar yields exactly those objects, in site order. Output that
    /// would not (a value the wire format cannot carry) is an error, not bytes.
    pub fn emit(
        &self,
        site: &Site,
        support: &std::collections::BTreeSet<String>,
    ) -> Result<Vec<u8>, GrammarError> {
        let emitter = self.emitter.as_ref().ok_or(GrammarError::NoEmitter)?;
        let objects = emitter::support_objects(site, support)?;
        let bytes = match emitter {
            CompiledEmitter::Pest(template) => template.emit(&objects),
            CompiledEmitter::Json(spec) => emitter::emit_json(spec, &objects)?,
        };
        let text = std::str::from_utf8(&bytes)
            .map_err(|e| GrammarError::EmitterLosesData(e.to_string()))?;
        let reparsed = self.parse(text).map_err(|e| {
            GrammarError::EmitterLosesData(format!("emitted output does not parse: {e}"))
        })?;
        if !reparsed.objects.iter().eq(objects.iter().copied()) {
            return Err(GrammarError::EmitterLosesData(
                "emitted output parses to different objects".to_owned(),
            ));
        }
        Ok(bytes)
    }

    /// Parse one UTF-8 input into a [`Site`], enforcing limits.
    pub fn parse(&self, input: &str) -> Result<Site, GrammarError> {
        self.parse_reported(input).map(|report| report.site)
    }

    /// Parse one UTF-8 input, also reporting what the engine could not
    /// resolve. Malformed records stay fatal; a reference that names no
    /// concept is counted here rather than failing the parse.
    pub fn parse_reported(&self, input: &str) -> Result<ParseReport, GrammarError> {
        if input.len() > self.limits.input_bytes {
            return Err(GrammarError::InputTooLarge {
                actual: input.len(),
                max: self.limits.input_bytes,
            });
        }
        Ok(match &self.engine {
            CompiledEngine::Pest(engine) => ParseReport {
                site: engine.parse(input, &self.limits)?,
                unresolved_links: 0,
            },
            CompiledEngine::Json(engine) => ParseReport {
                site: engine.parse(input, &self.limits)?,
                unresolved_links: 0,
            },
            CompiledEngine::Okf(engine) => {
                let okf::OkfParse {
                    site,
                    unresolved_links,
                } = engine.parse(input, &self.limits)?;
                ParseReport {
                    site,
                    unresolved_links,
                }
            }
        })
    }

    /// Extend `site`, the parse of `prefix`, by the lines of `suffix`: the parse of `prefix` and
    /// `suffix` on a new line (`prefix` as is when empty or newline-terminated). An empty suffix
    /// appends nothing. `Ok` and `Err` are exactly those of [`parse`](Self::parse) on that text;
    /// only a `line_records` grammar parses just the suffix. On error `site` is unchanged.
    pub fn parse_append(
        &self,
        site: &mut Site,
        prefix: &str,
        suffix: &str,
    ) -> Result<(), GrammarError> {
        if suffix.is_empty() {
            return Ok(());
        }
        let separator = if prefix.is_empty() || prefix.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let actual = prefix.len() + separator.len() + suffix.len();
        if actual > self.limits.input_bytes {
            return Err(GrammarError::InputTooLarge {
                actual,
                max: self.limits.input_bytes,
            });
        }
        if let Some(added) = self.extension(site, suffix) {
            site.objects.extend(added.nodes);
            site.morphisms.extend(added.edges);
            return Ok(());
        }
        *site = self.parse(&[prefix, separator, suffix].concat())?;
        Ok(())
    }

    /// Whether [`parse_append`](Self::parse_append) parses only the suffix: the package
    /// declares `line_records`. Otherwise it parses the whole text.
    pub fn appends_incrementally(&self) -> bool {
        matches!(&self.engine, CompiledEngine::Pest(engine) if engine.line_records())
    }

    /// The records `suffix` adds to `site`, or `None` when they cannot be parsed apart from it.
    pub(crate) fn extension(&self, site: &Site, suffix: &str) -> Option<pest_engine::Mapped> {
        match &self.engine {
            CompiledEngine::Pest(engine) => engine.extension(site, suffix, &self.limits),
            CompiledEngine::Json(_) | CompiledEngine::Okf(_) => None,
        }
    }
}

/// A parse together with the references the engine resolved to nothing.
/// Engines whose grammar declares no internal references report zero.
pub struct ParseReport {
    /// The mapped site.
    pub site: Site,
    /// References whose target names a concept the site does not carry.
    pub unresolved_links: usize,
}
