//! Forest plot content: point estimates with intervals on one shared axis.
//!
//! Answers "is this difference real?": each row is a mean with an interval,
//! optionally against a reference value (a baseline or zero), and each row
//! says in words whether its interval clears the reference. Core owns the
//! axis, every mark's position as a fraction of the track, and every string;
//! renderers only place marks.

use serde::{Deserialize, Serialize};

use super::histogram::axis_number;

/// Widest the label column may get, as a share of the row.
pub const LABEL_MAX_SHARE: f64 = 0.45;

/// One estimate to plot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Estimate {
    /// Row label.
    pub label: String,
    /// Point estimate.
    pub mean: f64,
    /// Lower interval bound; equal to `mean` when no interval is known.
    pub lo: f64,
    /// Upper interval bound.
    pub hi: f64,
    /// Samples behind the estimate.
    pub n: u32,
}

impl Estimate {
    /// Mean with a normal-approximation interval of `z` standard errors
    /// (`z = 1.96` for ~95%). Non-finite samples are ignored. `None` with no
    /// finite sample; with one, the interval collapses to the point and
    /// `n == 1` lets painters say there is no spread.
    pub fn from_samples(label: impl Into<String>, samples: &[f64], z: f64) -> Option<Self> {
        let finite: Vec<f64> = samples.iter().copied().filter(|x| x.is_finite()).collect();
        let n = finite.len();
        if n == 0 {
            return None;
        }
        let mean = finite.iter().sum::<f64>() / n as f64;
        let half = if n < 2 {
            0.0
        } else {
            let var = finite.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
            z.abs() * (var / n as f64).sqrt()
        };
        Some(Self {
            label: label.into(),
            mean,
            lo: mean - half,
            hi: mean + half,
            n: u32::try_from(n).unwrap_or(u32::MAX),
        })
    }
}

/// Authored or bound forest body.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ForestModel {
    /// Rows, top to bottom.
    pub estimates: Vec<Estimate>,
    /// Value every interval is judged against, if any.
    #[serde(default)]
    pub reference: Option<f64>,
}

/// Where an interval sits relative to the reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// The whole interval is above the reference.
    Above,
    /// The whole interval is below the reference.
    Below,
    /// The interval includes the reference: not distinguishable from it.
    Overlaps,
}

impl Relation {
    /// Stable lowercase name.
    pub fn name(self) -> &'static str {
        match self {
            Relation::Above => "above",
            Relation::Below => "below",
            Relation::Overlaps => "overlaps",
        }
    }
}

/// One painted row: the estimate (bounds ordered) plus track fractions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForestRow {
    /// Estimate with `lo <= mean <= hi`.
    pub estimate: Estimate,
    /// Interval start on the track, in `[0, 1]`.
    pub lo_frac: f64,
    /// Point on the track, in `[0, 1]`.
    pub mean_frac: f64,
    /// Interval end on the track, in `[0, 1]`.
    pub hi_frac: f64,
    /// Relation to the reference, when there is one.
    pub relation: Option<Relation>,
    /// Value text, e.g. `0.490 [0.476, 0.504] n=5`.
    pub value: String,
    /// Plain-language verdict, e.g. `above 0.42`, or `no spread (n=1)`.
    pub verdict: Option<String>,
}

impl ForestRow {
    /// The line under the track: value text, then the verdict when there is
    /// one. Plain ASCII, single-spaced (HTML would collapse runs).
    pub fn detail(&self) -> String {
        match &self.verdict {
            Some(verdict) => format!("{}, {verdict}", self.value),
            None => self.value.clone(),
        }
    }
}

/// Rows on one shared axis: the view every renderer paints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Forest {
    /// Plottable rows in input order.
    pub rows: Vec<ForestRow>,
    /// Axis minimum.
    pub axis_min: f64,
    /// Axis maximum.
    pub axis_max: f64,
    /// Reference position on the track.
    pub reference_frac: Option<f64>,
    /// Estimates left out because a value was non-finite.
    pub dropped: usize,
}

impl ForestModel {
    /// Place every estimate on one axis spanning all intervals and the
    /// reference.
    pub fn view(&self) -> Forest {
        forest(&self.estimates, self.reference)
    }
}

impl Forest {
    /// Characters in the longest label. Every renderer sizes the label column
    /// to it (capped at [`LABEL_MAX_SHARE`] of the row), so labels that
    /// differ only at the end stay distinguishable.
    pub fn label_chars(&self) -> usize {
        self.rows.iter().map(|row| row.estimate.label.chars().count()).max().unwrap_or(0)
    }

    /// Caption: unit and axis range (plus the reference). Plain ASCII.
    pub fn caption(&self, unit: &str) -> String {
        if self.rows.is_empty() && self.reference_frac.is_none() {
            return format!("Estimates ({unit})");
        }
        let step = self.step();
        format!(
            "Estimates ({unit}), axis {} to {}",
            axis_number(self.axis_min, step),
            axis_number(self.axis_max, step)
        )
    }

    /// The line under the rows, if any: an empty plot, or dropped estimates.
    pub fn note(&self) -> Option<String> {
        match (self.rows.len(), self.dropped) {
            (0, 0) => Some("no estimates".to_owned()),
            (_, 0) => None,
            (_, 1) => Some("1 non-finite estimate left out".to_owned()),
            (_, dropped) => Some(format!("{dropped} non-finite estimates left out")),
        }
    }

    /// Number precision for this axis: a hundredth of its span.
    fn step(&self) -> f64 {
        (self.axis_max - self.axis_min) / 100.0
    }
}

/// Track cells `[start, end)` an interval covers on a `width`-cell track,
/// for cell-based renderers; at least one cell, so a zero-width interval
/// still shows.
pub fn cell_span(lo_frac: f64, hi_frac: f64, width: u16) -> (u16, u16) {
    if width == 0 {
        return (0, 0);
    }
    let last = f64::from(width - 1);
    let start = (lo_frac.clamp(0.0, 1.0) * last).round() as u16;
    let end = (hi_frac.clamp(0.0, 1.0) * last).round() as u16 + 1;
    (start.min(width - 1), end.clamp(start + 1, width))
}

/// The track cell a point at `frac` falls in.
pub fn cell_at(frac: f64, width: u16) -> u16 {
    cell_span(frac, frac, width).0
}

/// Build the shared-axis view of `items` against `reference`.
pub fn forest(items: &[Estimate], reference: Option<f64>) -> Forest {
    let reference = reference.filter(|r| r.is_finite());
    let mut dropped = 0;
    let estimates: Vec<Estimate> = items
        .iter()
        .filter(|e| {
            let ok = e.mean.is_finite() && e.lo.is_finite() && e.hi.is_finite();
            dropped += usize::from(!ok);
            ok
        })
        .map(|e| Estimate {
            lo: e.lo.min(e.hi).min(e.mean),
            hi: e.lo.max(e.hi).max(e.mean),
            ..e.clone()
        })
        .collect();

    let mut min = estimates
        .iter()
        .map(|e| e.lo)
        .chain(reference)
        .fold(f64::INFINITY, f64::min);
    let mut max = estimates
        .iter()
        .map(|e| e.hi)
        .chain(reference)
        .fold(f64::NEG_INFINITY, f64::max);
    if !min.is_finite() || !max.is_finite() {
        return Forest {
            dropped,
            ..Forest::default()
        };
    }
    if max - min == 0.0 {
        let pad = if min == 0.0 { 1.0 } else { min.abs() * 0.1 };
        min -= pad;
        max += pad;
    }
    let span = max - min;
    let frac = |x: f64| {
        if span.is_finite() {
            ((x - min) / span).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    let step = span / 100.0;

    let rows = estimates
        .into_iter()
        .map(|e| {
            let relation = reference.map(|r| {
                if e.lo > r {
                    Relation::Above
                } else if e.hi < r {
                    Relation::Below
                } else {
                    Relation::Overlaps
                }
            });
            let value = format!(
                "{} [{}, {}] n={}",
                axis_number(e.mean, step),
                axis_number(e.lo, step),
                axis_number(e.hi, step),
                e.n
            );
            let verdict = if e.n < 2 {
                Some(format!("no spread (n={})", e.n))
            } else {
                relation.zip(reference).map(|(relation, r)| {
                    format!("{} {}", relation.name(), axis_number(r, step))
                })
            };
            ForestRow {
                lo_frac: frac(e.lo),
                mean_frac: frac(e.mean),
                hi_frac: frac(e.hi),
                relation,
                value,
                verdict,
                estimate: e,
            }
        })
        .collect();
    Forest {
        rows,
        axis_min: min,
        axis_max: max,
        reference_frac: reference.map(frac),
        dropped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn est(label: &str, mean: f64, lo: f64, hi: f64) -> Estimate {
        Estimate {
            label: label.into(),
            mean,
            lo,
            hi,
            n: 5,
        }
    }

    #[rstest]
    #[case::no_samples(vec![], 1.96, None)]
    #[case::only_nan(vec![f64::NAN], 1.96, None)]
    #[case::one_sample_has_no_spread(vec![4.0], 1.96, Some((4.0, 4.0, 4.0, 1)))]
    #[case::constant_samples(vec![2.0, 2.0, 2.0], 1.96, Some((2.0, 2.0, 2.0, 3)))]
    #[case::two_samples_at_z_1(vec![0.0, 2.0], 1.0, Some((1.0, 0.0, 2.0, 2)))]
    #[case::negative_z_is_a_magnitude(vec![0.0, 2.0, f64::INFINITY], -1.0, Some((1.0, 0.0, 2.0, 2)))]
    fn samples_become_a_mean_and_interval(
        #[case] samples: Vec<f64>,
        #[case] z: f64,
        #[case] expected: Option<(f64, f64, f64, u32)>,
    ) {
        let got = Estimate::from_samples("x", &samples, z).map(|e| (e.mean, e.lo, e.hi, e.n));
        assert_eq!(got, expected);
    }

    #[rstest]
    #[case::clearly_above(est("a", 5.0, 4.0, 6.0), Some(Relation::Above), Some("above 0.000"))]
    #[case::clearly_below(est("b", -5.0, -6.0, -4.0), Some(Relation::Below), Some("below 0.000"))]
    #[case::straddles(est("c", 0.5, -1.0, 2.0), Some(Relation::Overlaps), Some("overlaps 0.000"))]
    #[case::touching_the_reference_overlaps(est("d", 1.0, 0.0, 2.0), Some(Relation::Overlaps), Some("overlaps 0.000"))]
    #[case::swapped_bounds_are_ordered(est("e", 5.0, 6.0, 4.0), Some(Relation::Above), Some("above 0.000"))]
    #[case::a_mean_outside_its_interval_widens_it(est("f", -1.0, 1.0, 2.0), Some(Relation::Overlaps), Some("overlaps 0.000"))]
    #[case::a_single_sample_says_so(Estimate { n: 1, ..est("g", 3.0, 3.0, 3.0) }, Some(Relation::Above), Some("no spread (n=1)"))]
    fn each_row_says_where_it_sits_against_the_reference(
        #[case] estimate: Estimate,
        #[case] relation: Option<Relation>,
        #[case] verdict: Option<&str>,
    ) {
        let view = forest(std::slice::from_ref(&estimate), Some(0.0));
        let row = &view.rows[0];
        assert_eq!(row.relation, relation);
        assert_eq!(row.verdict.as_deref(), verdict);
        assert!(row.lo_frac <= row.mean_frac && row.mean_frac <= row.hi_frac);
        assert!(row.estimate.lo <= row.estimate.mean && row.estimate.mean <= row.estimate.hi);
    }

    type AxisCase = (Vec<Estimate>, Option<f64>, (f64, f64), Option<f64>, usize, usize);

    #[rstest]
    #[case::nothing_to_plot((vec![], None, (0.0, 0.0), None, 0, 0))]
    #[case::a_reference_alone((vec![], Some(10.0), (9.0, 11.0), Some(0.5), 0, 0))]
    #[case::spans_every_interval((vec![est("a", 1.0, 0.0, 2.0), est("b", 5.0, 4.0, 8.0)], None, (0.0, 8.0), None, 0, 2))]
    #[case::the_reference_extends_the_axis((vec![est("a", 1.0, 0.0, 2.0)], Some(-2.0), (-2.0, 2.0), Some(0.0), 0, 1))]
    #[case::zero_width_at_zero_is_padded((vec![est("a", 0.0, 0.0, 0.0)], None, (-1.0, 1.0), None, 0, 1))]
    #[case::non_finite_estimates_are_dropped((vec![est("a", f64::NAN, 0.0, 1.0), est("b", 1.0, 0.0, 2.0)], None, (0.0, 2.0), None, 1, 1))]
    #[case::a_nan_reference_is_ignored((vec![est("a", 1.0, 0.0, 2.0)], Some(f64::NAN), (0.0, 2.0), None, 0, 1))]
    fn one_axis_spans_every_interval_and_the_reference(#[case] case: AxisCase) {
        let (items, reference, axis, reference_frac, dropped, rows) = case;
        let view = forest(&items, reference);
        assert_eq!((view.axis_min, view.axis_max), axis);
        assert_eq!(view.reference_frac, reference_frac);
        assert_eq!((view.dropped, view.rows.len()), (dropped, rows));
    }

    #[test]
    fn an_overflowing_span_still_yields_bounded_fractions() {
        let view = forest(&[est("a", 0.0, -f64::MAX, f64::MAX)], None);
        let row = &view.rows[0];
        for f in [row.lo_frac, row.mean_frac, row.hi_frac] {
            assert!((0.0..=1.0).contains(&f), "{f}");
        }
    }

    #[rstest]
    #[case::full_track(0.0, 1.0, 10, (0, 10))]
    #[case::left_half(0.0, 0.5, 11, (0, 6))]
    #[case::a_point_covers_one_cell(0.5, 0.5, 11, (5, 6))]
    #[case::the_last_cell(1.0, 1.0, 10, (9, 10))]
    #[case::out_of_range_is_clamped(-1.0, 2.0, 4, (0, 4))]
    #[case::one_cell_track(0.3, 0.7, 1, (0, 1))]
    #[case::no_track(0.0, 1.0, 0, (0, 0))]
    fn cell_spans_cover_at_least_one_cell_inside_the_track(
        #[case] lo: f64,
        #[case] hi: f64,
        #[case] width: u16,
        #[case] span: (u16, u16),
    ) {
        assert_eq!(cell_span(lo, hi, width), span);
    }

    #[rstest]
    #[case::values_and_count(vec![est("a", 0.49, 0.476, 0.504)], Some(0.42), "0.490 [0.476, 0.504] n=5")]
    #[case::coarse_axis_drops_decimals(vec![est("a", 4500.0, 3000.0, 6000.0)], None, "4500 [3000, 6000] n=5")]
    fn value_text_carries_the_axis_precision(
        #[case] items: Vec<Estimate>,
        #[case] reference: Option<f64>,
        #[case] value: &str,
    ) {
        assert_eq!(forest(&items, reference).rows[0].value, value);
    }

    #[rstest]
    #[case::empty(vec![], None, "Estimates (ms)", Some("no estimates"))]
    #[case::axis_range(vec![est("a", 1.0, 0.0, 2.0)], None, "Estimates (ms), axis 0.000 to 2.000", None)]
    #[case::dropped_noted(vec![est("a", f64::NAN, 0.0, 1.0), est("b", 1.0, 0.0, 2.0)], None, "Estimates (ms), axis 0.000 to 2.000", Some("1 non-finite estimate left out"))]
    fn caption_and_note_are_ascii(
        #[case] items: Vec<Estimate>,
        #[case] reference: Option<f64>,
        #[case] caption: &str,
        #[case] note: Option<&str>,
    ) {
        let view = forest(&items, reference);
        assert_eq!(view.caption("ms"), caption);
        assert_eq!(view.note().as_deref(), note);
        assert!(view.caption("ms").is_ascii());
    }

    #[rstest]
    #[case::empty(&[], 0)]
    #[case::longest_wins(&["a", "spot-determinism-long", "b"], 21)]
    #[case::counts_chars_not_bytes(&["\u{e9}t\u{e9}"], 3)]
    fn the_label_column_fits_the_longest_label(#[case] labels: &[&str], #[case] chars: usize) {
        let estimates: Vec<Estimate> = labels.iter().map(|l| est(l, 1.0, 0.0, 2.0)).collect();
        assert_eq!(forest(&estimates, None).label_chars(), chars);
    }

    #[rstest]
    #[case::verdict_follows_the_value(Some(0.0), "5.000 [4.000, 6.000] n=5, above 0.000")]
    #[case::no_reference_no_verdict(None, "5.000 [4.000, 6.000] n=5")]
    fn the_detail_line_joins_value_and_verdict(#[case] reference: Option<f64>, #[case] detail: &str) {
        let row = &forest(&[est("a", 5.0, 4.0, 6.0)], reference).rows[0];
        assert_eq!(row.detail(), detail);
        assert!(row.detail().is_ascii());
    }

    #[rstest]
    #[case::estimates_and_reference(r#"{"estimates":[{"label":"a","mean":1.0,"lo":0.5,"hi":1.5,"n":4}],"reference":1.2}"#, true)]
    #[case::reference_optional(r#"{"estimates":[]}"#, true)]
    #[case::unknown_field_rejected(r#"{"estimates":[],"ci":0.95}"#, false)]
    #[case::estimate_fields_required(r#"{"estimates":[{"label":"a","mean":1.0}]}"#, false)]
    fn the_authored_model_decodes_strictly(#[case] json: &str, #[case] ok: bool) {
        assert_eq!(serde_json::from_str::<ForestModel>(json).is_ok(), ok);
    }
}
