//! Chart, gauge, flamegraph, and boxplot data models.

use serde::{Deserialize, Serialize};

use crate::badge::Rgb;

/// One named time-series of `(x, y)` points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SeriesModel {
    /// Legend label.
    pub name: String,
    /// Owned points in x order.
    pub points: Vec<(f64, f64)>,
}

/// Borrowed time-series view supplied by a runtime provider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeriesView<'a> {
    /// Legend label.
    pub name: &'a str,
    /// Borrowed points in x order.
    pub points: &'a [(f64, f64)],
}

/// One horizontal capacity gauge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GaugeModel {
    /// Left-hand label.
    pub label: String,
    /// Fill fraction; painters clamp before drawing.
    pub ratio: f64,
    /// Usage text rendered with the bar.
    pub text: String,
}

/// One flattened preorder flamegraph span.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FlameSpanModel {
    /// Cell label.
    pub label: String,
    /// Stack depth; zero is the root frame.
    pub depth: u16,
    /// Width weight such as elapsed time.
    pub value: f64,
    /// Optional renderer-neutral cell color.
    pub color: Option<Rgb>,
}

/// Horizontal extent of one laid-out flamegraph span, in the caller's width
/// units (cells, percent, pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlameBand {
    /// Left edge.
    pub x0: f64,
    /// Right edge.
    pub x1: f64,
}

/// Icicle layout for preorder `spans` across `width`: roots share the full
/// width by value, and each span's children share its extent by value, left
/// to right. One band per span, in input order; the row is the span's depth.
pub fn flame_bands(spans: &[FlameSpanModel], width: f64) -> Vec<FlameBand> {
    struct Open {
        depth: u16,
        x1: f64,
        width: f64,
        cursor: f64,
        children_total: f64,
    }

    let mut children_totals = vec![0.0f64; spans.len()];
    let mut stack: Vec<usize> = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        while stack
            .last()
            .is_some_and(|&parent| spans[parent].depth >= span.depth)
        {
            stack.pop();
        }
        if let Some(&parent) = stack.last() {
            children_totals[parent] += flame_weight(span.value);
        }
        stack.push(index);
    }
    let root_total = spans
        .iter()
        .filter(|span| span.depth == 0)
        .map(|span| flame_weight(span.value))
        .sum::<f64>()
        .max(f64::MIN_POSITIVE);

    let mut open: Vec<Open> = Vec::new();
    let mut root_cursor = 0.0;
    spans
        .iter()
        .zip(children_totals)
        .map(|(span, children_total)| {
            while open.last().is_some_and(|parent| parent.depth >= span.depth) {
                open.pop();
            }
            let (cursor, right, total, extent) = match open.last() {
                Some(parent) => (
                    parent.cursor,
                    parent.x1,
                    parent.children_total,
                    parent.width,
                ),
                None => (root_cursor, width, root_total, width),
            };
            let share = if total > 0.0 {
                flame_weight(span.value) / total
            } else {
                0.0
            };
            let x0 = cursor;
            let x1 = (x0 + share * extent).min(right);
            match open.last_mut() {
                Some(parent) => parent.cursor = x1,
                None => root_cursor = x1,
            }
            open.push(Open {
                depth: span.depth,
                x1,
                width: x1 - x0,
                cursor: x0,
                children_total,
            });
            FlameBand { x0, x1 }
        })
        .collect()
}

/// A span's layout weight: negative and non-finite values weigh nothing.
fn flame_weight(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// One box-and-whisker distribution with raw samples.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BoxItemModel {
    /// Box label.
    pub label: String,
    /// Raw samples; summaries are computed when data changes.
    pub samples: Vec<f64>,
    /// Optional renderer-neutral box color.
    pub color: Option<Rgb>,
}

/// Borrowed boxplot summary view for hot paint paths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxItemView<'a> {
    /// Box label.
    pub label: &'a str,
    /// Precomputed five-number summary.
    pub summary: FiveNum,
    /// Optional renderer-neutral box color.
    pub color: Option<Rgb>,
}

/// Five-number summary of a sample set: min, Q1, median, Q3, max.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FiveNum {
    /// Minimum sample.
    pub min: f64,
    /// First quartile.
    pub q1: f64,
    /// Median.
    pub median: f64,
    /// Third quartile.
    pub q3: f64,
    /// Maximum sample.
    pub max: f64,
}

/// Compute a five-number summary using linear-interpolated percentiles.
pub fn five_num(samples: &[f64]) -> Option<FiveNum> {
    if samples.is_empty() {
        return None;
    }

    let mut values = samples.to_vec();
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    Some(FiveNum {
        min: values[0],
        q1: percentile(&values, 0.25),
        median: percentile(&values, 0.5),
        q3: percentile(&values, 0.75),
        max: values[values.len() - 1],
    })
}

/// Compute the linear-interpolated percentile for a sorted, non-empty slice.
fn percentile(values: &[f64], p: f64) -> f64 {
    if values.len() == 1 {
        return values[0];
    }

    let rank = p * (values.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    let frac = rank - lo as f64;

    values[lo] + (values[hi] - values[lo]) * frac
}

/// Shared span across a set of values: `lo..hi` widened by one unit when flat.
///
/// This is the web/bevy chart rule: a single `lo..hi` pair covering all data,
/// with `hi = lo + 1` when the span is flat (`(hi - lo).abs() < f64::EPSILON`).
/// Returns `None` when `lo > hi`, so an empty or inverted set produces no span.
///
/// # Invariants
/// - `lo <= hi` whenever the function returns `Some`.
/// - `hi - lo >= 1.0` when the data is flat.
pub fn data_bounds_span(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let mut lo = f64::MAX;
    let mut hi = f64::MIN;
    for v in values {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if lo > hi {
        return None;
    }
    if (hi - lo).abs() < f64::EPSILON {
        hi = lo + 1.0;
    }
    Some((lo, hi))
}

/// Five track fractions (0..1) for a `FiveNum` over a shared `lo..hi` span.
///
/// Each fraction is `(value - lo) / (hi - lo)` clamped to `0.0..1.0`, so
/// values outside the span clamp to the track bounds. The fractions are
/// renderer-neutral: web maps them to `Val::Percent`, TUI maps them to rows.
///
/// # Invariants
/// - All five fractions are in `0.0..=1.0`.
/// - `min <= q1 <= median <= q3 <= max` in fraction order when the summary
///   values are in the same order as the raw samples.
pub fn box_track_fractions(summary: &FiveNum, lo: f64, hi: f64) -> (f64, f64, f64, f64, f64) {
    let span = hi - lo;
    let frac = |v: f64| ((v - lo) / span).clamp(0.0, 1.0);
    (
        frac(summary.min),
        frac(summary.q1),
        frac(summary.median),
        frac(summary.q3),
        frac(summary.max),
    )
}

/// TUI time-series policy: a zero-based y axis with 15% headroom.
///
/// The x span is widened by one unit when the data range is less than 1.0.
/// The y top is `max(y_max * 1.15, 1.0)`, giving the axis 15% headroom above
/// the highest data point. This is a DIFFERENT policy from web/bevy; the
/// policies stay explicit and named.
///
/// # Invariants
/// - `x_min <= x_max` whenever the function returns.
/// - `y_top >= 1.0`.
/// - `y_top >= y_max * 1.15`.
pub fn zero_based_span(mut x_min: f64, mut x_max: f64, y_max: f64) -> (f64, f64, f64) {
    if x_min > x_max {
        (x_min, x_max) = (0.0, 1.0);
    }
    if x_max - x_min < 1.0 {
        x_max = x_min + 1.0;
    }
    let y_top = (y_max * 1.15).max(1.0);
    (x_min, x_max, y_top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_num_matches_tui_fixed_vector_parity() {
        assert_eq!(
            five_num(&[7.0, 1.0, 3.0, 9.0, 5.0]),
            Some(FiveNum {
                min: 1.0,
                q1: 3.0,
                median: 5.0,
                q3: 7.0,
                max: 9.0
            })
        );
        assert_eq!(
            five_num(&[10.0, 30.0, 20.0, 40.0]),
            Some(FiveNum {
                min: 10.0,
                q1: 17.5,
                median: 25.0,
                q3: 32.5,
                max: 40.0
            })
        );
        assert_eq!(five_num(&[]), None);
    }

    #[test]
    fn chart_models_keep_renderer_neutral_data() {
        let series = SeriesModel {
            name: "latency".into(),
            points: vec![(0.0, 10.0), (1.0, 12.5)],
        };
        let gauge = GaugeModel {
            label: "queue".into(),
            ratio: 0.75,
            text: "75%".into(),
        };
        let flame = FlameSpanModel {
            label: "root".into(),
            depth: 0,
            value: 12.0,
            color: None,
        };
        let box_item = BoxItemModel {
            label: "p95".into(),
            samples: vec![1.0, 2.0],
            color: Some((1, 2, 3)),
        };

        assert_eq!(series.points.len(), 2);
        assert_eq!(gauge.ratio, 0.75);
        assert_eq!(flame.depth, 0);
        assert_eq!(box_item.color, Some((1, 2, 3)));
    }

    /// A span whose value is negative or non-finite weighs nothing: its band
    /// is zero-width and it consumes no extent.
    #[test]
    fn flame_bands_weight_nothing_on_negative_and_nonfinite() {
        let spans = [
            FlameSpanModel {
                label: "root".into(),
                depth: 0,
                value: 100.0,
                color: None,
            },
            FlameSpanModel {
                label: "negative".into(),
                depth: 1,
                value: -5.0,
                color: None,
            },
            FlameSpanModel {
                label: "nonfinite".into(),
                depth: 1,
                value: f64::NAN,
                color: None,
            },
            FlameSpanModel {
                label: "real".into(),
                depth: 1,
                value: 1.0,
                color: None,
            },
        ];

        let bands = flame_bands(&spans, 100.0);
        assert_eq!(bands[0], FlameBand { x0: 0.0, x1: 100.0 });
        assert_eq!(bands[1], FlameBand { x0: 0.0, x1: 0.0 });
        assert_eq!(bands[2], FlameBand { x0: 0.0, x1: 0.0 });
        assert_eq!(bands[3], FlameBand { x0: 0.0, x1: 100.0 });
    }

    /// `data_bounds_span` widens a flat span by one unit.
    #[test]
    fn data_bounds_span_widens_flat_data() {
        let span = data_bounds_span([5.0f64].iter().copied());
        assert_eq!(span, Some((5.0, 6.0)));
    }

    /// `data_bounds_span` returns `None` when the set is empty.
    #[test]
    fn data_bounds_span_returns_none_on_empty() {
        let span = data_bounds_span(std::iter::empty::<f64>());
        assert_eq!(span, None);
    }

    /// `data_bounds_span` normal span for non-flat data.
    #[test]
    fn data_bounds_span_normal_span() {
        let span = data_bounds_span([1.0f64, 3.0, 7.0].iter().copied());
        assert_eq!(span, Some((1.0, 7.0)));
    }

    /// `box_track_fractions` clamps out-of-range values to the track.
    #[test]
    fn box_track_fractions_clamps_out_of_range() {
        let summary = FiveNum {
            min: 0.0,
            q1: -5.0,
            median: 5.0,
            q3: 15.0,
            max: 10.0,
        };
        let (min, q1, median, q3, max) = box_track_fractions(&summary, 0.0, 10.0);
        // q1 = -5 → clamped to 0.0
        assert_eq!(q1, 0.0);
        // q3 = 15 → clamped to 1.0
        assert_eq!(q3, 1.0);
        // min = 0 → 0.0
        assert_eq!(min, 0.0);
        // median = 5 → 0.5
        assert_eq!(median, 0.5);
        // max = 10 → 1.0
        assert_eq!(max, 1.0);
    }

    /// `box_track_fractions` for a shared span across rows.
    #[test]
    fn box_track_fractions_shared_scale() {
        let summary_a = FiveNum {
            min: 0.0,
            q1: 2.5,
            median: 5.0,
            q3: 7.5,
            max: 10.0,
        };
        let summary_b = FiveNum {
            min: 5.0,
            q1: 7.5,
            median: 10.0,
            q3: 12.5,
            max: 15.0,
        };
        let (a_min, a_q1, a_median, _, _) = box_track_fractions(&summary_a, 0.0, 15.0);
        let (b_min, b_q1, b_median, _, _) = box_track_fractions(&summary_b, 0.0, 15.0);
        // a: min=0 → 0.0, q1=2.5 → 2.5/15 ≈ 0.1667, median=5 → 5/15 ≈ 0.3333
        assert_eq!(a_min, 0.0);
        assert_eq!(a_q1, 2.5 / 15.0);
        assert_eq!(a_median, 5.0 / 15.0);
        // b: min=5 → 5/15 ≈ 0.3333, q1=7.5 → 7.5/15 = 0.5, median=10 → 10/15 ≈ 0.6667
        assert_eq!(b_min, 5.0 / 15.0);
        assert_eq!(b_q1, 7.5 / 15.0);
        assert_eq!(b_median, 10.0 / 15.0);
    }

    /// `zero_based_span` gives 15% headroom above the highest y.
    #[test]
    fn zero_based_span_headroom() {
        let (x_min, x_max, y_top) = zero_based_span(0.0, 2.0, 3.0);
        assert_eq!(x_min, 0.0);
        assert_eq!(x_max, 2.0);
        // y_top = 3.0 * 1.15 = 3.45
        assert!((y_top - 3.45).abs() < 1e-9, "expected 3.45, got {y_top}");
    }

    /// `zero_based_span` floors y_top at 1.0 when y_max is low.
    #[test]
    fn zero_based_span_floors_y_top() {
        let (_, _, y_top) = zero_based_span(0.0, 1.0, 0.5);
        // 0.5 * 1.15 = 0.575, but max(0.575, 1.0) = 1.0
        assert_eq!(y_top, 1.0);
    }

    /// `zero_based_span` widens x when the data range is less than 1.0.
    #[test]
    fn zero_based_span_widens_short_x() {
        let (x_min, x_max, _) = zero_based_span(0.0, 0.5, 1.0);
        // x_max - x_min = 0.5 < 1.0 → x_max = 0.0 + 1.0 = 1.0
        assert_eq!(x_min, 0.0);
        assert_eq!(x_max, 1.0);
    }
}
