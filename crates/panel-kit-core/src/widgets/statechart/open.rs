//! Load a statechart from model files: a TLC `-dump dot` graph (with its
//! `.tla` for value names), a QModel file, or `Statechart` JSON, optionally
//! with the script that walks it.

use std::collections::HashMap;

use serde::Deserialize;

use super::lint::{lint, Lint};
use super::{qmodel, tlc, Statechart};

/// Steps a TLC model's cover script runs to at most.
pub const COVER_LIMIT: usize = 600;

/// A statechart read from files.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    /// Model name: the `.tla` stem for TLC dumps, else the chart's name.
    pub name: String,
    /// The chart.
    pub chart: Statechart,
    /// Events that walk the chart, for a player.
    pub script: Vec<String>,
    /// How the TLC projection compares to the dumped graph, then what [`lint`]
    /// found.
    pub note: Option<String>,
    /// States with no way out, and the ends the model declares.
    pub lint: Lint,
    /// Whether the chart reproduces every TLC step exactly.
    pub exact: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Json {
    Scripted {
        chart: Statechart,
        #[serde(default)]
        script: Vec<String>,
    },
    Bare(Statechart),
}

/// File name without directories or extensions.
pub fn stem(file: &str) -> &str {
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    base.split('.').next().unwrap_or(base)
}

/// Read the first model `files` (name, text) holds: a `.dot` TLC dump
/// first, then a `.qmodel`, then `.json`.
pub fn open(files: &[(String, String)]) -> Result<Opened, String> {
    let find = |ext: &str| files.iter().find(|(name, _)| name.ends_with(ext));
    if let Some((name, text)) = find(".dot") {
        let graph = tlc::read_dot(text).map_err(|e| format!("{name}: {e}"))?;
        let names: HashMap<String, String> = find(".tla")
            .map(|(_, t)| tlc::names_from_tla(t))
            .unwrap_or_default();
        let rename = |_: &str, v: &str| names.get(v).cloned().unwrap_or_else(|| v.to_owned());
        let title = find(".tla").map_or(stem(name), |(n, _)| stem(n));
        let p = tlc::project(
            &graph,
            &tlc::Options {
                name: title,
                regions: None,
                rename: &rename,
            },
        );
        let check = p.check(&graph);
        let script = p.cover(&graph, &check, COVER_LIMIT);
        let mut note = format!(
            "{} states, {} steps from TLC; regions: {}.\n{}.\nThe script walks every reproduced step it can reach from the start ({} steps).",
            graph.states.len(),
            graph.edges.len(),
            p.regions.iter().map(|&v| graph.vars[v].as_str()).collect::<Vec<_>>().join(", "),
            check.summary(),
            script.len(),
        );
        for &i in check.missing.iter().take(8) {
            let e = &graph.edges[i];
            note.push_str(&format!(
                "\nmissing: {} from {}",
                e.action,
                p.leaves(&graph, e.from).join(", ")
            ));
        }
        for (s, label, _) in check.extra.iter().take(8) {
            note.push_str(&format!(
                "\nextra: {label} from {}",
                p.leaves(&graph, *s).join(", ")
            ));
        }
        let found = lint(&p.chart);
        note.push_str(&format!("\n{}.", found.summary()));
        return Ok(Opened {
            name: title.to_owned(),
            chart: p.chart,
            script,
            note: Some(note),
            lint: found,
            exact: check.exact(),
        });
    }
    if let Some((name, text)) = find(".qmodel") {
        let chart = qmodel::read(text)
            .map_err(|e| format!("{name}: {e}"))?
            .into_iter()
            .next()
            .ok_or_else(|| format!("{name}: no statechart"))?;
        let found = lint(&chart);
        return Ok(Opened {
            name: chart.name.clone(),
            note: Some(found.summary()),
            lint: found,
            chart,
            script: Vec::new(),
            exact: true,
        });
    }
    if let Some((name, text)) = find(".json") {
        let (chart, script) =
            match serde_json::from_str::<Json>(text).map_err(|e| format!("{name}: {e}"))? {
                Json::Scripted { chart, script } => (chart, script),
                Json::Bare(chart) => (chart, Vec::new()),
            };
        let found = lint(&chart);
        return Ok(Opened {
            name: chart.name.clone(),
            note: Some(found.summary()),
            lint: found,
            chart,
            script,
            exact: true,
        });
    }
    Err("open a TLC .dot dump (with its .tla), a .qmodel or a Statechart .json".to_owned())
}
