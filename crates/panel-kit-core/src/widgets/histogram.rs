//! Histogram content: raw samples authored, equal-width bins computed.
//!
//! Like a boxplot, the spec carries raw samples and painters draw a summary.
//! [`HistogramModel`] is the authored body; [`Histogram`] is the binned view
//! every renderer paints, computed once when the data changes.
//!
//! Every renderer paints a histogram as a caption over a gauge stack (one
//! gauge per bin: range label, bar scaled to the fullest bin, count), so the
//! text it shows comes from here and the bars from the existing gauge painters.

use serde::{Deserialize, Serialize};

use super::charts::GaugeModel;

/// Bins used when a model does not say.
pub const DEFAULT_BINS: u16 = 10;

/// Authored or bound histogram body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "spec-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct HistogramModel {
    /// Raw samples; non-finite values are counted as dropped, not binned.
    pub samples: Vec<f64>,
    /// Number of equal-width bins; 0 is treated as 1.
    #[serde(default = "default_bins")]
    pub bins: u16,
}

fn default_bins() -> u16 {
    DEFAULT_BINS
}

impl HistogramModel {
    /// Bin the samples.
    pub fn binned(&self) -> Histogram {
        histogram(&self.samples, usize::from(self.bins))
    }
}

/// One bin. Bins are half-open `[lo, hi)` except the last, which also holds
/// `hi`, so the maximum sample is always counted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistogramBin {
    /// Lower edge.
    pub lo: f64,
    /// Upper edge.
    pub hi: f64,
    /// Samples in the bin.
    pub count: usize,
}

/// Binned distribution, the view painters draw.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Histogram {
    /// Bins in ascending order; empty when no finite sample exists.
    pub bins: Vec<HistogramBin>,
    /// Finite samples counted into `bins`.
    pub counted: usize,
    /// Non-finite samples left out.
    pub dropped: usize,
}

impl Histogram {
    /// Largest bin count, the bar scale; 0 when empty.
    pub fn max_count(&self) -> usize {
        self.bins.iter().map(|b| b.count).max().unwrap_or(0)
    }

    /// `count` as a fraction of the largest bin, for bar lengths.
    pub fn fraction(&self, count: usize) -> f64 {
        match self.max_count() {
            0 => 0.0,
            max => count as f64 / max as f64,
        }
    }

    /// Width of one bin; 0 for a single zero-width bin or an empty histogram.
    pub fn bin_width(&self) -> f64 {
        self.bins.first().map_or(0.0, |b| b.hi - b.lo)
    }

    /// A bar's label: its bin's range and the unit, at the precision the
    /// bin width needs ("0-66 min"). " to " separates the edges when the
    /// lower one is negative, where a hyphen would read as a minus sign.
    pub fn bin_label(&self, index: usize, unit: &str) -> String {
        let Some(bin) = self.bins.get(index) else {
            return String::new();
        };
        let step = self.bin_width();
        let (lo, hi) = (axis_number(bin.lo, step), axis_number(bin.hi, step));
        let range = if bin.lo < 0.0 { format!("{lo} to {hi}") } else { format!("{lo}-{hi}") };
        if unit.is_empty() {
            range
        } else {
            format!("{range} {unit}")
        }
    }

    /// One gauge per bin: range and unit, bar relative to the fullest bin,
    /// and the count as text.
    pub fn gauges(&self, unit: &str) -> Vec<GaugeModel> {
        (0..self.bins.len())
            .map(|i| GaugeModel {
                label: self.bin_label(i, unit),
                ratio: self.fraction(self.bins[i].count),
                text: self.bins[i].count.to_string(),
            })
            .collect()
    }

    /// Caption: unit, samples binned, and bin width. Plain ASCII, because
    /// terminal canaries also run in an ASCII charset.
    pub fn caption(&self, unit: &str) -> String {
        let width = self.bin_width();
        if width > 0.0 {
            format!(
                "Histogram ({unit}), n={}, bin {}",
                self.counted,
                axis_number(width, width)
            )
        } else {
            format!("Histogram ({unit}), n={}", self.counted)
        }
    }

    /// The line painted under the bars, if any: why the chart is empty, or
    /// how many samples could not be binned.
    pub fn note(&self) -> Option<String> {
        match (self.counted, self.dropped) {
            (0, _) => Some("no finite samples".to_owned()),
            (_, 0) => None,
            (_, 1) => Some("1 non-finite sample left out".to_owned()),
            (_, dropped) => Some(format!("{dropped} non-finite samples left out")),
        }
    }
}

/// `x` with as many decimals as a step of `step` needs to stay distinct from
/// its neighbours (0 to 3), or in exponent form for very large or very small
/// magnitudes.
pub fn axis_number(x: f64, step: f64) -> String {
    let magnitude = x.abs().max(step.abs());
    if magnitude >= 1e5 || (magnitude != 0.0 && magnitude < 1e-3) {
        return format!("{x:.2e}");
    }
    let decimals = match step.abs() {
        s if s >= 10.0 => 0,
        s if s >= 1.0 => 1,
        s if s >= 0.1 => 2,
        _ => 3,
    };
    format!("{x:.decimals$}")
}

/// Bin `samples` into `bins` equal-width bins over their finite range.
///
/// When every finite sample is equal there is no range to divide, so the
/// result is one zero-width bin; the same holds when the range overflows.
pub fn histogram(samples: &[f64], bins: usize) -> Histogram {
    let bins = bins.max(1);
    let (mut min, mut max, mut counted) = (f64::INFINITY, f64::NEG_INFINITY, 0usize);
    for &x in samples.iter().filter(|x| x.is_finite()) {
        min = min.min(x);
        max = max.max(x);
        counted += 1;
    }
    let dropped = samples.len() - counted;
    if counted == 0 {
        return Histogram {
            bins: Vec::new(),
            counted,
            dropped,
        };
    }
    let span = max - min;
    if span == 0.0 || !span.is_finite() {
        return Histogram {
            bins: vec![HistogramBin {
                lo: min,
                hi: max,
                count: counted,
            }],
            counted,
            dropped,
        };
    }
    let width = span / bins as f64;
    let mut out: Vec<HistogramBin> = (0..bins)
        .map(|i| HistogramBin {
            lo: min + width * i as f64,
            hi: if i + 1 == bins {
                max
            } else {
                min + width * (i + 1) as f64
            },
            count: 0,
        })
        .collect();
    for &x in samples.iter().filter(|x| x.is_finite()) {
        let i = (((x - min) / width) as usize).min(bins - 1);
        out[i].count += 1;
    }
    Histogram {
        bins: out,
        counted,
        dropped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::empty(vec![], 4, vec![], 0)]
    #[case::only_non_finite(vec![f64::NAN, f64::INFINITY], 4, vec![], 2)]
    #[case::single_sample(vec![3.0], 4, vec![1], 0)]
    #[case::all_equal(vec![2.0, 2.0, 2.0], 5, vec![3], 0)]
    #[case::zero_bins_means_one(vec![0.0, 1.0, 2.0], 0, vec![3], 0)]
    #[case::the_maximum_lands_in_the_last_bin(vec![0.0, 1.0, 2.0, 3.0, 4.0], 4, vec![1, 1, 1, 2], 0)]
    #[case::an_edge_value_goes_up(vec![0.0, 0.5, 1.0], 2, vec![1, 2], 0)]
    #[case::negatives(vec![-4.0, -2.0, 0.0, 2.0], 2, vec![2, 2], 0)]
    #[case::finite_and_non_finite_mixed(vec![0.0, f64::NAN, 10.0, f64::NEG_INFINITY], 2, vec![1, 1], 2)]
    #[case::more_bins_than_samples(vec![0.0, 9.0], 3, vec![1, 0, 1], 0)]
    #[case::a_tiny_span(vec![1.0, 1.0 + 1e-12], 2, vec![1, 1], 0)]
    #[case::an_overflowing_span_is_one_bin(vec![-f64::MAX, f64::MAX], 4, vec![2], 0)]
    fn every_sample_is_binned_or_dropped(
        #[case] samples: Vec<f64>,
        #[case] bins: usize,
        #[case] counts: Vec<usize>,
        #[case] dropped: usize,
    ) {
        let h = histogram(&samples, bins);
        let observed: Vec<usize> = h.bins.iter().map(|b| b.count).collect();
        assert_eq!(observed, counts);
        assert_eq!(h.dropped, dropped);
        assert_eq!(h.counted + h.dropped, samples.len());
        assert_eq!(observed.iter().sum::<usize>(), h.counted);
    }

    #[rstest]
    #[case::unit_range(vec![0.0, 1.0], 10)]
    #[case::an_awkward_width(vec![0.1, 0.7, 0.3], 7)]
    #[case::a_huge_range(vec![-1e300, 1e300], 4)]
    fn bins_are_contiguous_and_end_at_the_extremes(#[case] samples: Vec<f64>, #[case] bins: usize) {
        let h = histogram(&samples, bins);
        let lo = samples.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert_eq!(h.bins.first().unwrap().lo, lo);
        assert_eq!(h.bins.last().unwrap().hi, hi);
        for pair in h.bins.windows(2) {
            assert_eq!(pair[0].hi, pair[1].lo);
        }
    }

    #[rstest]
    #[case::an_empty_bin(0, 0.0)]
    #[case::a_third(1, 1.0 / 3.0)]
    #[case::the_largest(3, 1.0)]
    fn fractions_scale_to_the_largest_bin(#[case] count: usize, #[case] fraction: f64) {
        assert_eq!(
            histogram(&[0.0, 0.0, 0.0, 1.0], 2).fraction(count),
            fraction
        );
    }

    #[test]
    fn an_empty_histogram_has_no_bar_scale() {
        assert_eq!(Histogram::default().fraction(5), 0.0);
    }

    #[rstest]
    #[case::first_bin(&[0.0, 1.0, 2.0], 0, "ms", "0.0-1.0 ms")]
    #[case::last_bin(&[0.0, 1.0, 2.0], 1, "ms", "1.0-2.0 ms")]
    #[case::no_unit_no_trailing_space(&[0.0, 1.0, 2.0], 0, "", "0.0-1.0")]
    #[case::negative_edge_reads_as_a_range(&[-4.0, 0.0], 0, "C", "-4.0 to -2.0 C")]
    #[case::out_of_range_is_blank(&[0.0, 1.0, 2.0], 2, "ms", "")]
    fn bars_are_labelled_by_their_range_and_unit(
        #[case] samples: &[f64],
        #[case] index: usize,
        #[case] unit: &str,
        #[case] label: &str,
    ) {
        let label_text = histogram(samples, 2).bin_label(index, unit);
        assert_eq!(label_text, label);
        assert!(label_text.is_ascii());
    }

    #[rstest]
    #[case::coarse_step_drops_decimals(17.0, 10.0, "17")]
    #[case::unit_step_keeps_one(15.37, 1.62, "15.4")]
    #[case::tenth_step_keeps_two(0.25, 0.25, "0.25")]
    #[case::fine_step_keeps_three(0.0123, 0.005, "0.012")]
    #[case::negative(-4.0, 1.5, "-4.0")]
    #[case::zero_step(0.0, 0.0, "0.000")]
    #[case::tiny_magnitudes_use_exponents(0.0001, 0.00005, "1.00e-4")]
    #[case::huge_magnitudes_use_exponents(250_000.0, 1000.0, "2.50e5")]
    fn axis_numbers_carry_the_precision_the_step_needs(
        #[case] x: f64,
        #[case] step: f64,
        #[case] text: &str,
    ) {
        assert_eq!(axis_number(x, step), text);
    }

    #[rstest]
    #[case::bins_default(r#"{"samples":[1.0]}"#, Some(DEFAULT_BINS))]
    #[case::bins_given(r#"{"samples":[],"bins":3}"#, Some(3))]
    #[case::unknown_field_rejected(r#"{"samples":[],"colour":1}"#, None)]
    #[case::samples_required(r#"{"bins":3}"#, None)]
    fn the_authored_model_decodes_strictly(#[case] json: &str, #[case] bins: Option<u16>) {
        let decoded: Result<HistogramModel, _> = serde_json::from_str(json);
        assert_eq!(decoded.ok().map(|m| m.bins), bins);
    }

    #[test]
    fn gauges_carry_each_bins_range_share_and_count() {
        let gauges = histogram(&[0.0, 0.0, 0.0, 2.0], 2).gauges("ms");
        let rows: Vec<(&str, f64, &str)> = gauges
            .iter()
            .map(|g| (g.label.as_str(), g.ratio, g.text.as_str()))
            .collect();
        assert_eq!(rows, [("0.0-1.0 ms", 1.0, "3"), ("1.0-2.0 ms", 1.0 / 3.0, "1")]);
    }

    #[rstest]
    #[case::nothing_to_say(vec![1.0, 2.0], None)]
    #[case::empty(vec![], Some("no finite samples"))]
    #[case::only_non_finite(vec![f64::NAN], Some("no finite samples"))]
    #[case::one_left_out(vec![1.0, f64::NAN], Some("1 non-finite sample left out"))]
    #[case::several_left_out(vec![1.0, f64::NAN, f64::INFINITY], Some("2 non-finite samples left out"))]
    fn the_note_explains_missing_bars(#[case] samples: Vec<f64>, #[case] note: Option<&str>) {
        assert_eq!(histogram(&samples, 4).note().as_deref(), note);
    }

    #[rstest]
    #[case::names_unit_count_and_width(vec![1.0, 2.0, f64::NAN], "ms", "Histogram (ms), n=2, bin 0.33")]
    #[case::one_value_has_no_width(vec![5.0, 5.0], "s", "Histogram (s), n=2")]
    #[case::empty_unit_and_data(vec![], "", "Histogram (), n=0")]
    fn the_caption_is_ascii_and_counts_binned_samples(
        #[case] samples: Vec<f64>,
        #[case] unit: &str,
        #[case] caption: &str,
    ) {
        let text = histogram(&samples, 3).caption(unit);
        assert_eq!(text, caption);
        assert!(text.is_ascii());
    }
}
