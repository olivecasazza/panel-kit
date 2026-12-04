//! Funnel content: stage-by-stage attrition (generated → verified → kept).
//!
//! Every renderer paints a funnel as a caption over a gauge stack (one gauge
//! per stage: label, bar as a share of the first stage, count and the share
//! kept from the stage before), so the text comes from here and the bars from
//! the existing gauge painters.

use serde::{Deserialize, Serialize};

use super::charts::GaugeModel;

/// One stage as the host reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FunnelStage {
    /// Stage label.
    pub label: String,
    /// Items that reached this stage.
    pub count: u64,
}

impl FunnelStage {
    /// Stage constructor.
    pub fn new(label: impl Into<String>, count: u64) -> Self {
        Self {
            label: label.into(),
            count,
        }
    }
}

/// One stage with its derived ratios.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunnelRow {
    /// Stage label.
    pub label: String,
    /// Items at this stage.
    pub count: u64,
    /// `count / first count`; `None` when the first stage is empty.
    pub of_first: Option<f64>,
    /// `count / previous count`; `None` for the first stage or after an
    /// empty one.
    pub of_prev: Option<f64>,
    /// `count - previous count`; negative is attrition. `None` for the first.
    pub delta: Option<i128>,
}

impl FunnelRow {
    /// Whether this stage holds more items than the one before it, which a
    /// filtering funnel should never do; painters say so instead of drawing a
    /// bar wider than its parent.
    pub fn grew(&self) -> bool {
        self.delta.is_some_and(|d| d > 0)
    }

    /// Bar length in `[0, 1]`.
    pub fn bar(&self) -> f64 {
        self.of_first.unwrap_or(0.0).clamp(0.0, 1.0)
    }

    /// Gauge value text: the count, then its share of the previous stage
    /// ("of prev", not "kept": a stage may itself be named "kept").
    /// Plain ASCII, because terminal canaries also run in an ASCII charset.
    pub fn value_text(&self) -> String {
        match (self.delta, self.of_prev) {
            (Some(d), _) if d > 0 => format!("{} (grew +{d})", self.count),
            (Some(_), Some(share)) => format!("{} ({:.1}% of prev)", self.count, share * 100.0),
            _ => self.count.to_string(),
        }
    }
}

/// Derive ratios for every stage, in order.
pub fn funnel_rows(stages: &[FunnelStage]) -> Vec<FunnelRow> {
    let first = stages.first().map(|s| s.count);
    let mut prev: Option<u64> = None;
    stages
        .iter()
        .map(|stage| {
            let ratio = |base: u64| (base > 0).then(|| stage.count as f64 / base as f64);
            let row = FunnelRow {
                label: stage.label.clone(),
                count: stage.count,
                of_first: first.and_then(ratio),
                of_prev: prev.and_then(ratio),
                delta: prev.map(|p| i128::from(stage.count) - i128::from(p)),
            };
            prev = Some(stage.count);
            row
        })
        .collect()
}

/// A funnel's paint: caption, one gauge per stage, and an optional note.
#[derive(Clone, Debug, PartialEq)]
pub struct Funnel {
    /// Rows in stage order.
    pub rows: Vec<FunnelRow>,
}

impl Funnel {
    /// Derive the funnel for `stages`.
    pub fn new(stages: &[FunnelStage]) -> Self {
        Self {
            rows: funnel_rows(stages),
        }
    }

    /// One gauge per stage.
    pub fn gauges(&self) -> Vec<GaugeModel> {
        self.rows
            .iter()
            .map(|row| GaugeModel {
                label: row.label.clone(),
                ratio: row.bar(),
                text: row.value_text(),
            })
            .collect()
    }

    /// Caption: first and last counts and the last stage's share of the first.
    pub fn caption(&self) -> String {
        match (self.rows.first(), self.rows.last()) {
            (Some(first), Some(last)) if self.rows.len() > 1 => match last.of_first {
                Some(kept) => format!(
                    "Funnel {} -> {} ({:.1}% overall)",
                    first.count,
                    last.count,
                    kept * 100.0
                ),
                None => format!("Funnel {} -> {}", first.count, last.count),
            },
            (Some(only), _) => format!("Funnel {}", only.count),
            _ => "Funnel".to_owned(),
        }
    }

    /// The line under the bars, if any: an empty funnel, or the first stage
    /// that holds more items than its parent.
    pub fn note(&self) -> Option<String> {
        if self.rows.is_empty() {
            return Some("no stages".to_owned());
        }
        self.rows
            .iter()
            .find(|row| row.grew())
            .map(|row| format!("{} has more items than the stage before it", row.label))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn stages(counts: &[u64]) -> Vec<FunnelStage> {
        counts
            .iter()
            .enumerate()
            .map(|(i, &c)| FunnelStage::new(format!("s{i}"), c))
            .collect()
    }

    type Ratios = (Option<f64>, Option<f64>, Option<i128>);

    #[rstest]
    #[case::no_stages(vec![], vec![])]
    #[case::one_stage(vec![10], vec![(Some(1.0), None, None)])]
    #[case::monotone_attrition(
        vec![100, 50, 25],
        vec![(Some(1.0), None, None), (Some(0.5), Some(0.5), Some(-50)), (Some(0.25), Some(0.5), Some(-25))]
    )]
    #[case::an_empty_first_stage(vec![0, 0], vec![(None, None, None), (None, None, Some(0))])]
    #[case::a_stage_drops_to_zero_then_recovers(
        vec![10, 0, 4],
        vec![(Some(1.0), None, None), (Some(0.0), Some(0.0), Some(-10)), (Some(0.4), None, Some(4))]
    )]
    #[case::growth_is_reported(vec![10, 12], vec![(Some(1.0), None, None), (Some(1.2), Some(1.2), Some(2))])]
    #[case::u64_extremes_do_not_overflow(
        vec![u64::MAX, 0],
        vec![(Some(1.0), None, None), (Some(0.0), Some(0.0), Some(-i128::from(u64::MAX)))]
    )]
    fn rows_carry_shares_of_the_first_and_previous_stage(
        #[case] counts: Vec<u64>,
        #[case] expected: Vec<Ratios>,
    ) {
        let observed: Vec<Ratios> = funnel_rows(&stages(&counts))
            .iter()
            .map(|r| (r.of_first, r.of_prev, r.delta))
            .collect();
        assert_eq!(observed, expected);
    }

    #[rstest]
    #[case::the_first_is_full(vec![8, 4], 0, 1.0, "8")]
    #[case::half_kept(vec![8, 4], 1, 0.5, "4 (50.0% of prev)")]
    #[case::growth_clamps_the_bar_and_says_so(vec![8, 16], 1, 1.0, "16 (grew +8)")]
    #[case::after_an_empty_start(vec![0, 3], 1, 0.0, "3 (grew +3)")]
    #[case::equal_is_not_growth(vec![5, 5], 1, 1.0, "5 (100.0% of prev)")]
    #[case::after_an_empty_stage(vec![5, 0, 2], 2, 0.4, "2 (grew +2)")]
    fn each_gauge_has_a_bar_and_a_kept_share(
        #[case] counts: Vec<u64>,
        #[case] index: usize,
        #[case] bar: f64,
        #[case] text: &str,
    ) {
        let gauge = &Funnel::new(&stages(&counts)).gauges()[index];
        assert_eq!((gauge.ratio, gauge.text.as_str()), (bar, text));
        assert!(gauge.text.is_ascii());
    }

    #[rstest]
    #[case::empty(vec![], "Funnel")]
    #[case::one_stage(vec![7], "Funnel 7")]
    #[case::end_to_end(vec![1000, 800, 600], "Funnel 1000 -> 600 (60.0% overall)")]
    #[case::empty_start(vec![0, 3], "Funnel 0 -> 3")]
    fn the_caption_summarises_end_to_end(#[case] counts: Vec<u64>, #[case] caption: &str) {
        assert_eq!(Funnel::new(&stages(&counts)).caption(), caption);
    }

    #[rstest]
    #[case::nothing_to_say(vec![10, 5], None)]
    #[case::empty(vec![], Some("no stages"))]
    #[case::names_the_first_stage_that_grew(vec![10, 12, 20], Some("s1 has more items than the stage before it"))]
    fn the_note_flags_empty_or_growing_funnels(
        #[case] counts: Vec<u64>,
        #[case] note: Option<&str>,
    ) {
        assert_eq!(Funnel::new(&stages(&counts)).note().as_deref(), note);
    }

    #[rstest]
    #[case::valid(r#"{"label":"kept","count":3}"#, true)]
    #[case::negative_count_rejected(r#"{"label":"kept","count":-1}"#, false)]
    #[case::unknown_field_rejected(r#"{"label":"kept","count":3,"pct":1}"#, false)]
    fn stages_decode_strictly(#[case] json: &str, #[case] ok: bool) {
        assert_eq!(serde_json::from_str::<FunnelStage>(json).is_ok(), ok);
    }
}
