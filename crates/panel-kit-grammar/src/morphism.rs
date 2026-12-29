//! The physics base topos, geometric morphisms between topoi, and the physics
//! engine tuning a regime pulls back from the base.
//!
//! A [`GeometricMorphism`] is a map of sort sets φ (presheaves on a discrete
//! category are sort-indexed families). Its categorical operations
//! (`inverse_image`, `direct_image`, `unit`, `counit`, the three subobject
//! maps) act on the **object** sort map; `morphism_sorts` is the parallel map
//! for generating morphisms. [`Physics`] holds the inverse image `p_R*` of the
//! [`BaseTopos`] engine stalks, keyed by regime sort.

use std::collections::{BTreeMap, BTreeSet};

use panel_kit_core::widgets::TextModel;
use serde::{Deserialize, Serialize};

use crate::error::MorphismError;
use crate::sheaf::Section;
use crate::topos::Topos;

/// The regime-neutral physics base topos: engine particle/bond sorts and the
/// only authored physics parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseTopos {
    /// Spec version.
    pub spec_version: u32,
    /// Stable base topos id (e.g. `topos-physics`).
    pub id: String,
    /// Display regime.
    pub regime: String,
    /// Engine stalks: the authored physics parameters.
    pub stalks: BaseStalks,
}

/// Engine stalks keyed by engine sort.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseStalks {
    /// Per engine object (particle) sort.
    pub objects: BTreeMap<String, EngineObjectStalk>,
    /// Per engine morphism (bond) sort.
    pub morphisms: BTreeMap<String, EngineMorphismStalk>,
}

/// Physics parameters for one engine object (particle) sort.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineObjectStalk {
    /// Display label.
    pub label: String,
    /// Repulsion weight.
    pub repulsion: f64,
    /// Particle mass.
    pub mass: f64,
}

/// Physics parameters for one engine morphism (bond) sort.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineMorphismStalk {
    /// Display label.
    pub label: String,
    /// Spring stiffness.
    pub weight: f64,
    /// Spring rest length.
    pub rest_length: f64,
}

impl BaseTopos {
    /// Decode a base topos from JSON, rejecting unknown keys.
    pub fn from_json_str(text: &str) -> Result<Self, MorphismError> {
        serde_json::from_str(text).map_err(|error| MorphismError::Json(error.to_string()))
    }
}

/// A geometric morphism between topoi over the same site, induced by a map of
/// sort sets φ. `f* ⊣ f_*`; on subobjects `∃_f ⊣ f* ⊣ ∀_f`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeometricMorphism {
    /// Stable morphism id.
    pub id: String,
    /// Domain topos id (E).
    pub domain: String,
    /// Codomain topos id (F).
    pub codomain: String,
    /// φ on object sorts: sorts(E) → sorts(F).
    pub object_sorts: BTreeMap<String, String>,
    /// φ on morphism sorts: sorts(E) → sorts(F).
    pub morphism_sorts: BTreeMap<String, String>,
    /// The data the morphism transports: the codomain field read from the
    /// domain field it names. A field the map does not name is the trivial
    /// identity, so [`attribute`](Self::attribute) is total.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
}

/// Which topos the active subobject `u` lives in when rendering a morphism
/// [`section`](GeometricMorphism::section).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorphismSide {
    /// The morphism's domain `E`; `∃f`/`∀f` push `u` into `F`.
    Domain,
    /// The morphism's codomain `F`; `f*` pulls `u` back into `E`.
    Codomain,
}

impl GeometricMorphism {
    /// Decode a geometric morphism from JSON, rejecting unknown keys.
    pub fn from_json_str(text: &str) -> Result<Self, MorphismError> {
        serde_json::from_str(text).map_err(|error| MorphismError::Json(error.to_string()))
    }

    /// The morphism as the indented JSON document it was authored as, for a
    /// host that shows the morphism itself rather than a reading of it.
    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The domain field the codomain reads `field` from; `field` itself when
    /// the attribute map is silent about it.
    pub fn attribute<'a>(&'a self, field: &'a str) -> &'a str {
        self.attributes.get(field).map_or(field, String::as_str)
    }

    /// Validate φ is total on sorts(E), lands in sorts(F), and agrees with the
    /// codomain's sorting on every kind E sorts **natively**
    /// (`φ ∘ sorting_E == sorting_F`). A kind E sorts by transport is one F
    /// sorts on its own, so it does not constrain φ: the composite sorting
    /// reads a kind natively where the regime has it and pushes it along the
    /// morphism from the regime that does.
    pub fn validate(&self, e: &Topos, f: &Topos) -> Result<(), MorphismError> {
        validate_sort_map(
            "object",
            &self.object_sorts,
            &e.object_sort_set(),
            &f.object_sort_set(),
            &e.object_sorting,
            &e.native_object_kinds(),
            &f.object_sorting,
        )?;
        validate_sort_map(
            "morphism",
            &self.morphism_sorts,
            &e.morphism_sort_set(),
            &f.morphism_sort_set(),
            &e.morphism_sorting,
            &e.native_morphism_kinds(),
            &f.morphism_sorting,
        )?;
        Ok(())
    }
}

impl GeometricMorphism {
    /// `(f* G)(s) = G(φ s)` over object sorts.
    pub fn inverse_image<T: Clone>(&self, g: &BTreeMap<String, T>) -> BTreeMap<String, T> {
        let mut out = BTreeMap::new();
        for (s, t) in &self.object_sorts {
            if let Some(value) = g.get(t) {
                out.insert(s.clone(), value.clone());
            }
        }
        out
    }

    /// `(f_* H)(t) = ∏_{φ s = t} H(s)`, components in sort order.
    pub fn direct_image<T: Clone>(&self, h: &BTreeMap<String, T>) -> BTreeMap<String, Vec<T>> {
        let mut out: BTreeMap<String, Vec<T>> = BTreeMap::new();
        for (s, t) in &self.object_sorts {
            if let Some(value) = h.get(s) {
                out.entry(t.clone()).or_default().push(value.clone());
            }
        }
        out
    }

    /// Unit `η: G → f_* f* G`.
    pub fn unit<T: Clone>(&self, g: &BTreeMap<String, T>) -> BTreeMap<String, Vec<T>> {
        self.direct_image(&self.inverse_image(g))
    }

    /// Counit `ε: f* f_* H → H`: pick each object sort's fiber component.
    pub fn counit<T: Clone>(&self, fh: &BTreeMap<String, Vec<T>>) -> BTreeMap<String, T> {
        let mut out = BTreeMap::new();
        for (s, fiber) in fh {
            if let Some(t) = self.object_sorts.get(s) {
                let index = self.fiber_index(s, t);
                if let Some(value) = fiber.get(index) {
                    out.insert(s.clone(), value.clone());
                }
            }
        }
        out
    }

    /// `f*(V)`: preimage of a subobject (set of codomain sorts).
    pub fn pullback_subobject(&self, v: &BTreeSet<String>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (s, t) in &self.object_sorts {
            if v.contains(t.as_str()) {
                out.insert(s.clone());
            }
        }
        out
    }

    /// `∃_f(U)`: image of a subobject (set of domain sorts).
    pub fn image(&self, u: &BTreeSet<String>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (s, t) in &self.object_sorts {
            if u.contains(s.as_str()) {
                out.insert(t.clone());
            }
        }
        out
    }

    /// `∀_f(U) = { t | φ⁻¹(t) ⊆ U }` over sorts with nonempty fiber.
    pub fn universal_image(&self, u: &BTreeSet<String>) -> BTreeSet<String> {
        let mut fibers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (s, t) in &self.object_sorts {
            fibers.entry(t.as_str()).or_default().push(s.as_str());
        }
        let mut out = BTreeSet::new();
        for (t, fiber) in fibers {
            if fiber.iter().all(|s| u.contains(*s)) {
                out.insert(t.to_owned());
            }
        }
        out
    }

    /// A text [`Section`] rendering this morphism against the active subobject
    /// `u`, taken in `side`'s topos: a per-sort row table plus the adjoint-triple
    /// summary. `e`/`f` supply the sort labels; `u` holds sorts of `side`'s topos.
    pub fn section(
        &self,
        e: &Topos,
        f: &Topos,
        u: &BTreeSet<String>,
        side: MorphismSide,
    ) -> Section {
        let mut lines = vec![format!("f: {} → {}", self.domain, self.codomain)];
        match side {
            MorphismSide::Domain => {
                let exists = self.image(u);
                let universal = self.universal_image(u);
                let back = self.pullback_subobject(&exists);
                lines.push("sort | f(sort) | U | f*∃f".to_owned());
                for s in e.object_sort_set() {
                    let image = self.object_sorts.get(&s).cloned().unwrap_or_default();
                    lines.push(format!(
                        "{} | {} | {} | {}",
                        label(e, &s),
                        label(f, &image),
                        mark(u.contains(&s)),
                        mark(back.contains(&s)),
                    ));
                }
                lines.push(String::new());
                lines.push(format!("U = {}", names(u)));
                lines.push(format!("∃f(U) = {}", names(&exists)));
                lines.push(format!("∀f(U) = {}", names(&universal)));
                lines.push(format!("f*∃f(U) = {}", names(&back)));
                if u.is_subset(&back) && back.len() > u.len() {
                    lines.push(format!(
                        "f*∃f(U) ⊋ U: f merges {} (information lost)",
                        self.merges(&exists)
                    ));
                }
            }
            MorphismSide::Codomain => {
                let back = self.pullback_subobject(u);
                let closure = self.universal_image(&back);
                lines.push("sort | f⁻¹(sort) | U | ∀f∘f*".to_owned());
                for t in f.object_sort_set() {
                    lines.push(format!(
                        "{} | {} | {} | {}",
                        label(f, &t),
                        self.fiber_labels(e, &t),
                        mark(u.contains(&t)),
                        mark(closure.contains(&t)),
                    ));
                }
                lines.push(String::new());
                lines.push(format!("U = {}", names(u)));
                lines.push(format!("f*(U) = {}", names(&back)));
                lines.push(format!("∀f∘f*(U) = {}", names(&closure)));
            }
        }
        Section::Text(TextModel {
            text: lines.join("\n"),
        })
    }

    /// The preimage of codomain sort `t` under φ, as domain-sort labels joined
    /// by `, `, or `∅` when the fiber is empty.
    fn fiber_labels(&self, e: &Topos, t: &str) -> String {
        let fiber: Vec<String> = self
            .object_sorts
            .iter()
            .filter(|(_, image)| image.as_str() == t)
            .map(|(sort, _)| label(e, sort))
            .collect();
        if fiber.is_empty() {
            "∅".to_owned()
        } else {
            fiber.join(", ")
        }
    }

    /// The non-trivial fibers of `exists` (more than one preimage) as `a, b → t`
    /// joined by `; `: the merges that make `f*∃f` grow a subobject.
    fn merges(&self, exists: &BTreeSet<String>) -> String {
        let mut parts = Vec::new();
        for t in exists {
            let fiber: Vec<&str> = self
                .object_sorts
                .iter()
                .filter(|(_, image)| image.as_str() == t.as_str())
                .map(|(sort, _)| sort.as_str())
                .collect();
            if fiber.len() > 1 {
                parts.push(format!("{} → {}", fiber.join(", "), t));
            }
        }
        parts.join("; ")
    }

    /// Compose `self: E → F` with `other: F → G` into `E → G`, the attribute
    /// maps composed in the same order as the sorts.
    pub fn compose(&self, other: &GeometricMorphism) -> Result<GeometricMorphism, MorphismError> {
        if self.codomain != other.domain {
            return Err(MorphismError::ComposeMismatch {
                codomain: self.codomain.clone(),
                domain: other.domain.clone(),
            });
        }
        let attributes = self
            .attributes
            .keys()
            .map(|field| {
                (
                    field.clone(),
                    other.attribute(self.attribute(field)).to_owned(),
                )
            })
            .collect();
        Ok(GeometricMorphism {
            id: format!("{}∘{}", other.id, self.id),
            domain: self.domain.clone(),
            codomain: other.codomain.clone(),
            object_sorts: compose_map("object", &self.object_sorts, &other.object_sorts)?,
            morphism_sorts: compose_map("morphism", &self.morphism_sorts, &other.morphism_sorts)?,
            attributes,
        })
    }

    /// Whether `p_target ∘ self == p_source` on every mapped sort.
    pub fn commutes_over(
        &self,
        p_source: &GeometricMorphism,
        p_target: &GeometricMorphism,
    ) -> bool {
        self.validate_over(p_source, p_target).is_ok()
    }

    /// Validating form of [`commutes_over`](Self::commutes_over).
    pub fn validate_over(
        &self,
        p_source: &GeometricMorphism,
        p_target: &GeometricMorphism,
    ) -> Result<(), MorphismError> {
        commute_over_map(
            "object",
            &self.object_sorts,
            &p_source.object_sorts,
            &p_target.object_sorts,
        )?;
        commute_over_map(
            "morphism",
            &self.morphism_sorts,
            &p_source.morphism_sorts,
            &p_target.morphism_sorts,
        )?;
        Ok(())
    }

    /// Rank of `s` within the sorted fiber `φ⁻¹(t)`.
    fn fiber_index(&self, s: &str, t: &str) -> usize {
        self.object_sorts
            .iter()
            .filter(|(key, value)| value.as_str() == t && key.as_str() < s)
            .count()
    }
}

/// Display label of object `sort` in `topos`, falling back to the raw sort.
fn label(topos: &Topos, sort: &str) -> String {
    topos
        .stalks
        .objects
        .get(sort)
        .map(|stalk| stalk.label.clone())
        .unwrap_or_else(|| sort.to_owned())
}

/// `∈` when `present`, else `·`.
fn mark(present: bool) -> &'static str {
    if present {
        "∈"
    } else {
        "·"
    }
}

/// A sorted sort set as `{a, b}`, or `∅` when empty.
fn names(set: &BTreeSet<String>) -> String {
    if set.is_empty() {
        "∅".to_owned()
    } else {
        format!("{{{}}}", set.iter().cloned().collect::<Vec<_>>().join(", "))
    }
}

fn validate_sort_map(
    part: &'static str,
    phi: &BTreeMap<String, String>,
    e_sorts: &BTreeSet<String>,
    f_sorts: &BTreeSet<String>,
    sorting_e: &BTreeMap<String, String>,
    native: &BTreeSet<String>,
    sorting_f: &BTreeMap<String, String>,
) -> Result<(), MorphismError> {
    for s in e_sorts {
        let image = phi.get(s).ok_or_else(|| MorphismError::NotTotal {
            part,
            sort: s.clone(),
        })?;
        if !f_sorts.contains(image) {
            return Err(MorphismError::OutsideCodomain {
                part,
                sort: s.clone(),
                image: image.clone(),
            });
        }
    }
    for (kind, e_sort) in sorting_e.iter().filter(|(kind, _)| native.contains(*kind)) {
        let via = phi.get(e_sort).ok_or_else(|| MorphismError::NotTotal {
            part,
            sort: e_sort.clone(),
        })?;
        match sorting_f.get(kind) {
            Some(f_sort) if f_sort == via => {}
            _ => {
                return Err(MorphismError::NotCommuting {
                    part,
                    at: kind.clone(),
                })
            }
        }
    }
    Ok(())
}

fn compose_map(
    part: &'static str,
    first: &BTreeMap<String, String>,
    second: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, MorphismError> {
    let mut out = BTreeMap::new();
    for (s, mid) in first {
        let t = second
            .get(mid)
            .ok_or_else(|| MorphismError::ComposeUndefined {
                part,
                sort: mid.clone(),
            })?;
        out.insert(s.clone(), t.clone());
    }
    Ok(out)
}

fn commute_over_map(
    part: &'static str,
    f: &BTreeMap<String, String>,
    p_source: &BTreeMap<String, String>,
    p_target: &BTreeMap<String, String>,
) -> Result<(), MorphismError> {
    for (s, image) in f {
        match (p_source.get(s), p_target.get(image)) {
            (Some(direct), Some(via)) if direct == via => {}
            _ => {
                return Err(MorphismError::NotCommuting {
                    part,
                    at: s.clone(),
                })
            }
        }
    }
    Ok(())
}

/// A regime's engine tuning: the inverse image `p_R*` of the base stalks, keyed
/// by regime sort. Two regimes related by a base-commuting morphism induce the
/// same [`PhysicsSection`](crate::topos::PhysicsSection).
#[derive(Clone, Debug, PartialEq)]
pub struct Physics {
    objects: BTreeMap<String, ObjectTuning>,
    morphisms: BTreeMap<String, MorphismTuning>,
}

/// Engine tuning for one regime object sort.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectTuning {
    /// Engine particle sort this regime sort maps to.
    pub engine_type: String,
    /// Repulsion from the base.
    pub repulsion: f64,
    /// Mass from the base.
    pub mass: f64,
}

/// Engine tuning for one regime morphism sort.
#[derive(Clone, Debug, PartialEq)]
pub struct MorphismTuning {
    /// Engine bond sort this regime sort maps to.
    pub engine_type: String,
    /// Spring stiffness from the base.
    pub weight: f64,
    /// Rest length from the base.
    pub rest_length: f64,
}

impl Physics {
    /// Build a regime's tuning as `p_R*` of the base stalks. Validates that the
    /// physics morphism goes `regime → base` and is total over the regime's
    /// declared sorts, each landing on a base engine sort.
    pub fn new(
        base: &BaseTopos,
        p: &GeometricMorphism,
        regime: &Topos,
    ) -> Result<Self, MorphismError> {
        if p.domain != regime.id {
            return Err(MorphismError::DomainMismatch {
                expected: regime.id.clone(),
                found: p.domain.clone(),
            });
        }
        if p.codomain != base.id {
            return Err(MorphismError::CodomainMismatch {
                expected: base.id.clone(),
                found: p.codomain.clone(),
            });
        }

        let mut objects = BTreeMap::new();
        for sort in regime.stalks.objects.keys() {
            let engine = p
                .object_sorts
                .get(sort)
                .ok_or_else(|| MorphismError::NotTotal {
                    part: "object",
                    sort: sort.clone(),
                })?;
            let base_stalk =
                base.stalks
                    .objects
                    .get(engine)
                    .ok_or_else(|| MorphismError::UnknownBaseSort {
                        part: "object",
                        sort: engine.clone(),
                    })?;
            objects.insert(
                sort.clone(),
                ObjectTuning {
                    engine_type: engine.clone(),
                    repulsion: base_stalk.repulsion,
                    mass: base_stalk.mass,
                },
            );
        }

        let mut morphisms = BTreeMap::new();
        for sort in regime.stalks.morphisms.keys() {
            let engine = p
                .morphism_sorts
                .get(sort)
                .ok_or_else(|| MorphismError::NotTotal {
                    part: "morphism",
                    sort: sort.clone(),
                })?;
            let base_stalk = base.stalks.morphisms.get(engine).ok_or_else(|| {
                MorphismError::UnknownBaseSort {
                    part: "morphism",
                    sort: engine.clone(),
                }
            })?;
            morphisms.insert(
                sort.clone(),
                MorphismTuning {
                    engine_type: engine.clone(),
                    weight: base_stalk.weight,
                    rest_length: base_stalk.rest_length,
                },
            );
        }

        Ok(Physics { objects, morphisms })
    }

    /// Tuning for a regime object sort.
    pub fn object(&self, sort: &str) -> Option<&ObjectTuning> {
        self.objects.get(sort)
    }

    /// Tuning for a regime morphism sort.
    pub fn morphism(&self, sort: &str) -> Option<&MorphismTuning> {
        self.morphisms.get(sort)
    }

    /// Empty tuning, for sheaves that resolve no physics expressions.
    #[cfg(test)]
    pub(crate) fn empty() -> Self {
        Physics {
            objects: BTreeMap::new(),
            morphisms: BTreeMap::new(),
        }
    }
}
