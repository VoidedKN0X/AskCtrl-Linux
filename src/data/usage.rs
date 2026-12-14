// SPDX-License-Identifier: GPL-3.0-only
//! The usage counter: tokens, web searches and the estimated cost per provider and model, from the
//! usage fields of every answer, by month. Only counts, no text: a plain JSON file in the config folder.

use std::collections::BTreeMap;
use std::path::PathBuf;

use askcore::chat::Usage;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Counter {
    pub usage: Usage,
    pub requests: u64,
}

/// month ("2026-12") → provider → model → counter.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Counters {
    pub months: BTreeMap<String, BTreeMap<String, BTreeMap<String, Counter>>>,
    /// When the counter was last reset (unix seconds), 0 = never.
    pub since: i64,
}

fn path() -> PathBuf {
    crate::data::prefs::dir().join("usage.json")
}

pub fn load() -> Counters {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn this_month() -> String {
    let d = gtk::glib::DateTime::now_local().ok();
    d.map(|d| format!("{:04}-{:02}", d.year(), d.month())).unwrap_or_default()
}

pub fn add(provider: &str, model: &str, u: &Usage) {
    let mut c = load();
    let e = c.months.entry(this_month()).or_default().entry(provider.to_string()).or_default().entry(model.to_string()).or_default();
    e.usage.add(u);
    e.requests += 1;
    if let Ok(j) = serde_json::to_vec_pretty(&c) {
        crate::data::prefs::write_private(&path(), &j);
    }
}

pub fn reset() {
    let c = Counters { since: crate::data::store::now(), ..Default::default() };
    if let Ok(j) = serde_json::to_vec_pretty(&c) {
        crate::data::prefs::write_private(&path(), &j);
    }
}

/// provider → model → counter, for one month or (None) all time.
pub fn totals(c: &Counters, month: Option<&str>) -> BTreeMap<String, BTreeMap<String, Counter>> {
    let mut out: BTreeMap<String, BTreeMap<String, Counter>> = BTreeMap::new();
    for (m, provs) in &c.months {
        if month.is_some_and(|x| x != m) {
            continue;
        }
        for (p, models) in provs {
            for (model, ctr) in models {
                let e = out.entry(p.clone()).or_default().entry(model.clone()).or_default();
                e.usage.add(&ctr.usage);
                e.requests += ctr.requests;
            }
        }
    }
    out
}
