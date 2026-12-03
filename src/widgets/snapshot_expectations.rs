//! Expected semantic snapshots for widget SSR tests.

pub(super) const CHARTS: &str = r#"
node div.snapshot class="snapshot"
node div.snapshot > figure.pk-widget pk-chart pk-time-series class="pk-widget pk-chart pk-time-series"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > figcaption
text div.snapshot > figure.pk-widget pk-chart pk-time-series > figcaption => Time series (ms)
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-plot class="pk-chart-plot" role="img" aria-label="time series chart: 1 series, unit ms"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-plot > span.pk-chart-scale pk-chart-scale-max class="pk-chart-scale pk-chart-scale-max"
text div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-plot > span.pk-chart-scale pk-chart-scale-max => 3.50 ms
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-plot > span.pk-chart-scale pk-chart-scale-min class="pk-chart-scale pk-chart-scale-min"
text div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-plot > span.pk-chart-scale pk-chart-scale-min => 1 ms
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-plot > svg.pk-chart-svg class="pk-chart-svg" viewBox="0 0 320 140" preserveAspectRatio="none"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-plot > svg.pk-chart-svg > polyline.pk-chart-line class="pk-chart-line" points="0.00,140.00 160.00,0.00 320.00,84.00" fill="none" stroke="var(--color-text)" stroke-width="1.5" vector-effect="non-scaling-stroke"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-xaxis class="pk-chart-xaxis" aria-hidden="true"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-xaxis > span
text div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-xaxis > span => 0
node div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-xaxis > span
text div.snapshot > figure.pk-widget pk-chart pk-time-series > div.pk-chart-xaxis > span => 2
node div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-legend class="pk-chart-legend" role="list" aria-label="series legend"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-legend > li.pk-chart-legend-item class="pk-chart-legend-item" aria-label="series latency"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-legend > li.pk-chart-legend-item > span.pk-chart-swatch class="pk-chart-swatch" aria-hidden="true" style="background:var(--color-text);"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-legend > li.pk-chart-legend-item > span.pk-chart-legend-name class="pk-chart-legend-name"
text div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-legend > li.pk-chart-legend-item > span.pk-chart-legend-name => latency
node div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-data pk-visually-hidden class="pk-chart-data pk-visually-hidden"
node div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-data pk-visually-hidden > li
text div.snapshot > figure.pk-widget pk-chart pk-time-series > ul.pk-chart-data pk-visually-hidden > li => series latency: 0:1 1:3.5 2:2
node div.snapshot > section.pk-widget pk-gauges class="pk-widget pk-gauges" role="group" aria-label="gauges"
node div.snapshot > section.pk-widget pk-gauges > div.pk-gauge class="pk-gauge" role="progressbar" aria-label="gauge queue 38%" aria-valuemin="0" aria-valuemax="100" aria-valuenow="38"
node div.snapshot > section.pk-widget pk-gauges > div.pk-gauge > span.pk-gauge-label class="pk-gauge-label"
text div.snapshot > section.pk-widget pk-gauges > div.pk-gauge > span.pk-gauge-label => queue
node div.snapshot > section.pk-widget pk-gauges > div.pk-gauge > span.pk-gauge-track class="pk-gauge-track"
node div.snapshot > section.pk-widget pk-gauges > div.pk-gauge > span.pk-gauge-track > span.pk-gauge-fill class="pk-gauge-fill" style="width:38%;"
node div.snapshot > section.pk-widget pk-gauges > div.pk-gauge > span.pk-gauge-value class="pk-gauge-value" style="min-width:3ch;"
text div.snapshot > section.pk-widget pk-gauges > div.pk-gauge > span.pk-gauge-value => 3/8
node div.snapshot > section.pk-widget pk-flamegraph class="pk-widget pk-flamegraph" role="tree" aria-label="flamegraph"
node div.snapshot > section.pk-widget pk-flamegraph > div.pk-flame-frame class="pk-flame-frame" role="treeitem" data-depth="0" aria-label="root depth 0 value 8" style="--widget-c:rgb(10,20,30);--flame-depth:0;--flame-w:100.0%;"
node div.snapshot > section.pk-widget pk-flamegraph > div.pk-flame-frame > span.pk-flame-label class="pk-flame-label"
text div.snapshot > section.pk-widget pk-flamegraph > div.pk-flame-frame > span.pk-flame-label => root
node div.snapshot > section.pk-widget pk-flamegraph > div.pk-flame-frame > span.pk-flame-value class="pk-flame-value"
text div.snapshot > section.pk-widget pk-flamegraph > div.pk-flame-frame > span.pk-flame-value => 8
node div.snapshot > figure.pk-widget pk-chart pk-boxplot class="pk-widget pk-chart pk-boxplot"
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > figcaption
text div.snapshot > figure.pk-widget pk-chart pk-boxplot > figcaption => Distribution
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list class="pk-box-list" role="list" aria-label="boxplot chart: 1 distributions"
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item class="pk-box-item" style="--box-min:0.000%;--box-q1:25.000%;--box-median:50.000%;--box-q3:75.000%;--box-max:100.000%;--box-c:var(--color-text);"
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-label class="pk-box-label"
text div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-label => p95
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-track class="pk-box-track" role="img" aria-label="box plot p95: min 1, q1 2, median 3, q3 4, max 5"
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-track > span.pk-box-whisker class="pk-box-whisker" aria-hidden="true"
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-track > span.pk-box-range class="pk-box-range" aria-hidden="true"
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-track > span.pk-box-median class="pk-box-median" aria-hidden="true"
node div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-summary class="pk-box-summary" aria-hidden="true"
text div.snapshot > figure.pk-widget pk-chart pk-boxplot > ul.pk-box-list > li.pk-box-item > span.pk-box-summary => min 1, q1 2, median 3, q3 4, max 5
"#;

pub(super) const SCROLL_SPINNER: &str = r#"
node div.snapshot class="snapshot"
node div.snapshot > div.pk-widget pk-scroll pk-scroll-clip class="pk-widget pk-scroll pk-scroll-clip" role="region" aria-label="scrollable text" data-scroll-policy="clip" style="overflow:hidden;white-space:pre;"
node div.snapshot > div.pk-widget pk-scroll pk-scroll-clip > pre.pk-scroll-text class="pk-scroll-text"
text div.snapshot > div.pk-widget pk-scroll pk-scroll-clip > pre.pk-scroll-text => one two
node div.snapshot > div.pk-widget pk-scroll pk-scroll-wrap class="pk-widget pk-scroll pk-scroll-wrap" role="region" aria-label="scrollable text" data-scroll-policy="wrap" style="overflow-y:auto;overflow-x:hidden;white-space:pre-wrap;overflow-wrap:anywhere;"
node div.snapshot > div.pk-widget pk-scroll pk-scroll-wrap > pre.pk-scroll-text class="pk-scroll-text"
text div.snapshot > div.pk-widget pk-scroll pk-scroll-wrap > pre.pk-scroll-text => alpha beta
node div.snapshot > div.pk-widget pk-scroll pk-scroll-auto class="pk-widget pk-scroll pk-scroll-auto" role="region" aria-label="scrollable text" data-scroll-policy="auto" style="overflow-y:auto;overflow-x:hidden;white-space:pre-wrap;overflow-wrap:anywhere;"
node div.snapshot > div.pk-widget pk-scroll pk-scroll-auto > pre.pk-scroll-text class="pk-scroll-text"
text div.snapshot > div.pk-widget pk-scroll pk-scroll-auto > pre.pk-scroll-text => auto wrapped
node div.snapshot > span.pk-widget spinner class="pk-widget spinner" role="status" aria-live="polite" aria-label="indexing"
node div.snapshot > span.pk-widget spinner > span.spin-ring class="spin-ring" aria-hidden="true"
text div.snapshot > span.pk-widget spinner > span.spin-ring => ⠋
node div.snapshot > span.pk-widget spinner > span.spin-label class="spin-label"
text div.snapshot > span.pk-widget spinner > span.spin-label => indexing
node div.snapshot > span.pk-widget spinner class="pk-widget spinner" role="status" aria-live="polite" aria-label="syncing"
node div.snapshot > span.pk-widget spinner > span.spin-ring class="spin-ring" aria-hidden="true"
text div.snapshot > span.pk-widget spinner > span.spin-ring => ⠋
node div.snapshot > span.pk-widget spinner > span.spin-label class="spin-label"
text div.snapshot > span.pk-widget spinner > span.spin-label => syncing
"#;

pub(super) const BADGE_STRIP: &str = r#"
node div.pk-widget pk-badge-strip class="pk-widget pk-badge-strip" role="list" aria-label="badges"
node div.pk-widget pk-badge-strip > span.pk-badge-item class="pk-badge-item" role="listitem"
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active class="badge badge-tag active" style="" role="group" title="alpha"
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active > button.badge-main class="badge-main" type="button" aria-label="badge:tag=alpha"
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active > button.badge-main > span.badge-label class="badge-label"
text div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active > button.badge-main > span.badge-label => alpha
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active > button.badge-btn badge-plus class="badge-btn badge-plus" type="button" aria-label="Add filter: tag=alpha"
text div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active > button.badge-btn badge-plus => +
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active > button.badge-btn badge-x class="badge-btn badge-x" type="button" aria-label="Toggle filter: tag=alpha"
text div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-tag active > button.badge-btn badge-x => ×
node div.pk-widget pk-badge-strip > span.pk-badge-item class="pk-badge-item" role="listitem"
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-wikilink class="badge badge-wikilink" style="" role="group" title="Panel Kit"
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-wikilink > button.badge-main class="badge-main" type="button" aria-label="badge:link=Panel Kit"
node div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-wikilink > button.badge-main > span.badge-label class="badge-label"
text div.pk-widget pk-badge-strip > span.pk-badge-item > span.badge badge-wikilink > button.badge-main > span.badge-label => ⟶ Panel Kit
"#;

pub(super) const FORM: &str = r#"
node div.pk-widget pk-form class="pk-widget pk-form" role="group"
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="text" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-host-label" for="probe-host"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => host
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > input.pk-input class="pk-input" id="probe-host" type="text" inputmode="text" value="pdx-01" placeholder="hostname"
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="text" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-token-label" for="probe-token"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => token
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > input.pk-input class="pk-input" id="probe-token" type="password" inputmode="text" value="hunter2"
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="text" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-filter-label" for="probe-filter"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => filter
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > input.pk-input class="pk-input" id="probe-filter" type="search" inputmode="search" value="" placeholder="label or tag"
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="text" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-since-label" for="probe-since"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => since
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > input.pk-input class="pk-input" id="probe-since" type="text" inputmode="numeric" maxlength="10" value="2026-11-01" placeholder="yyyy-mm-dd"
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="text_area" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-notes-label" for="probe-notes"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => notes
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > textarea.pk-input class="pk-input" id="probe-notes" rows="2" value="drain before
the upgrade" placeholder="why"
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="number" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-replicas-label" for="probe-replicas"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => replicas
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-number class="pk-number"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-number > input.pk-input class="pk-input" id="probe-replicas" type="number" min="1" max="8" step="1" value="3" aria-describedby="probe-replicas-note"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-number > button.pk-step class="pk-step" type="button" tabindex="-1" aria-label="decrease replicas"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-number > button.pk-step => −
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-number > button.pk-step class="pk-step" type="button" tabindex="-1" aria-label="increase replicas"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-number > button.pk-step => +
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-field-note class="pk-field-note" id="probe-replicas-note"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-field-note => pods
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="slider" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-threshold-label" for="probe-threshold"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => threshold
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-slider class="pk-slider"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-slider > input.pk-range class="pk-range" id="probe-threshold" type="range" min="0" max="100" step="5" value="60" style="--pk-fill:60%" aria-describedby="probe-threshold-note"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-slider > output.pk-slider-value class="pk-slider-value" for="probe-threshold"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-slider > output.pk-slider-value => 60
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-field-note class="pk-field-note" id="probe-threshold-note"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-field-note => %
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="checkbox" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-drain-label" for="probe-drain"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => drain
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > input.pk-check class="pk-check" id="probe-drain" type="checkbox"
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="switch" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-alerts-label" for="probe-alerts"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => alerts
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > button.pk-switch class="pk-switch" id="probe-alerts" type="button" role="switch" aria-checked="false"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-switch-state class="pk-switch-state" aria-hidden="true"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-switch-state => off
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="radio" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > span.pk-field-key class="pk-field-key" id="probe-tier-label"
text div.pk-widget pk-form > div.pk-field > span.pk-field-key => tier
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group class="pk-radio-group" id="probe-tier" role="radiogroup" aria-labelledby="probe-tier-label"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice class="pk-choice"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > input.pk-radio class="pk-radio" type="radio" name="probe-tier" value="hot"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > span
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > span => hot
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice class="pk-choice"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > input.pk-radio class="pk-radio" type="radio" name="probe-tier" value="warm"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > span
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > span => warm
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice class="pk-choice"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > input.pk-radio class="pk-radio" type="radio" name="probe-tier" value="cold"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > span
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-radio-group > label.pk-choice > span => cold
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="select" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-region-label" for="probe-region"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => region
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap class="pk-select-wrap"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > button.pk-select class="pk-select" id="probe-region" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="true" aria-controls="probe-region-list" aria-activedescendant="probe-region-opt-1" data-empty="true"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > button.pk-select => choose region
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup class="pk-dropdown-popup" id="probe-region-list" role="listbox" aria-labelledby="probe-region-label"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list class="pk-dropdown-list"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item class="pk-dropdown-item" id="probe-region-opt-0" role="option" aria-selected="false"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item => Portland
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item highlighted class="pk-dropdown-item highlighted" id="probe-region-opt-1" role="option" aria-selected="false"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item highlighted => Ashburn
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item class="pk-dropdown-item" id="probe-region-opt-2" role="option" aria-selected="false"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item => Frankfurt
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item class="pk-dropdown-item" id="probe-region-opt-3" role="option" aria-selected="false"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > div.pk-select-wrap > div.pk-dropdown-popup > div.pk-dropdown-list > div.pk-dropdown-item => Tokyo
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="text" data-disabled="true"
node div.pk-widget pk-form > div.pk-field > label.pk-field-key class="pk-field-key" id="probe-owner-label" for="probe-owner"
text div.pk-widget pk-form > div.pk-field > label.pk-field-key => owner
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > input.pk-input class="pk-input" id="probe-owner" type="text" inputmode="text" value="platform"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-field-note class="pk-field-note" id="probe-owner-note"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > span.pk-field-note => locked
node div.pk-widget pk-form > div.pk-field class="pk-field" data-control="button" data-disabled="false"
node div.pk-widget pk-form > div.pk-field > span.pk-field-key class="pk-field-key" id="probe-apply-label"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control class="pk-field-control"
node div.pk-widget pk-form > div.pk-field > div.pk-field-control > button.pk-btn class="pk-btn" id="probe-apply" type="button"
text div.pk-widget pk-form > div.pk-field > div.pk-field-control > button.pk-btn => apply
"#;
