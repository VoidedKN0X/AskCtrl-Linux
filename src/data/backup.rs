// SPDX-License-Identifier: GPL-3.0-only
//! Backup and restore of the settings as JSON: defaults, your servers (without their keys), prices,
//! custom instructions and projects. Never an API key, the app lock or a chat.

use serde::{Deserialize, Serialize};

use crate::data::prefs::{CustomEndpoint, Prefs, Price};
use crate::data::store::Project;

const APP: &str = "AskCtrl";
const FORMAT: i64 = 1;
pub const MAX_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct ExportedSettings {
    pub theme: Option<String>,
    pub wallpaper_colour: Option<bool>,
    pub reduce_transparency: Option<bool>,
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub effort: Option<String>,
    pub show_thinking: Option<bool>,
    pub thinking_budget: Option<u32>,
    pub web_search: Option<bool>,
    pub caching: Option<bool>,
    pub fallbacks: Option<bool>,
    pub about_you: Option<String>,
    pub enter_sends: Option<bool>,
    pub anthropic_url: Option<String>,
    pub openai_url: Option<String>,
    pub endpoints: Option<Vec<CustomEndpoint>>,
    pub prices: Option<Vec<Price>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct SettingsExport {
    pub app: String,
    pub format: i64,
    pub created: Option<String>,
    pub app_version: Option<String>,
    pub settings: ExportedSettings,
    pub projects: Vec<Project>,
}

impl Default for SettingsExport {
    fn default() -> Self {
        Self { app: APP.into(), format: FORMAT, created: None, app_version: None, settings: ExportedSettings::default(), projects: vec![] }
    }
}

pub fn export(p: &Prefs, projects: &[Project], created: String) -> String {
    let e = SettingsExport {
        created: Some(created),
        app_version: Some(env!("CARGO_PKG_VERSION").into()),
        settings: ExportedSettings {
            theme: Some(p.theme.clone()),
            wallpaper_colour: Some(p.wallpaper_colour),
            reduce_transparency: Some(p.reduce_transparency),
            default_provider: Some(p.default_provider.clone()),
            default_model: Some(p.default_model.clone()),
            max_tokens: Some(p.max_tokens),
            temperature: p.temperature,
            effort: Some(p.effort.clone()),
            show_thinking: Some(p.show_thinking),
            thinking_budget: Some(p.thinking_budget),
            web_search: Some(p.web_search),
            caching: Some(p.caching),
            fallbacks: Some(p.fallbacks),
            about_you: Some(p.about_you.clone()),
            enter_sends: Some(p.enter_sends),
            anthropic_url: Some(p.anthropic_url.clone()),
            openai_url: Some(p.openai_url.clone()),
            endpoints: Some(p.endpoints.clone()),
            prices: Some(p.prices.clone()),
        },
        projects: projects.to_vec(),
        ..Default::default()
    };
    serde_json::to_string_pretty(&e).unwrap_or_default()
}

#[derive(Debug, PartialEq)]
pub enum ImportError {
    NotValid,
    TooNew,
}

fn url_ok(u: &str) -> bool {
    (u.starts_with("https://") || u.starts_with("http://")) && u.len() < 500 && !u.chars().any(char::is_whitespace)
}

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Reads and checks an export. Nothing changes here.
pub fn parse(text: &str) -> Result<SettingsExport, ImportError> {
    let e: SettingsExport = serde_json::from_str(text).map_err(|_| ImportError::NotValid)?;
    if e.app != APP {
        return Err(ImportError::NotValid);
    }
    if e.format > FORMAT {
        return Err(ImportError::TooNew);
    }
    let eps_ok = e.settings.endpoints.as_ref().is_none_or(|l| l.len() <= 50 && l.iter().all(|x| id_ok(&x.id) && url_ok(&x.base_url) && x.name.chars().count() <= 100));
    let projects_ok = e.projects.len() <= 500 && e.projects.iter().all(|p| id_ok(&p.id) && p.name.chars().count() <= 200);
    if !eps_ok || !projects_ok {
        return Err(ImportError::NotValid);
    }
    Ok(e)
}

fn one_of(v: &Option<String>, allowed: &[&str]) -> Option<String> {
    v.as_ref().filter(|x| allowed.contains(&x.as_str())).cloned()
}

/// The settings with the export's; anything missing or not valid keeps its value.
pub fn apply_settings(p: &mut Prefs, s: &ExportedSettings) {
    if let Some(v) = one_of(&s.theme, &["system", "light", "dark", "black"]) {
        p.theme = v;
    }
    if let Some(v) = one_of(&s.effort, &["", "none", "low", "medium", "high", "xhigh", "max"]) {
        p.effort = v;
    }
    if let Some(v) = s.default_provider.as_ref().filter(|v| id_ok(v)) {
        p.default_provider = v.clone();
    }
    if let Some(v) = s.default_model.as_ref().filter(|v| !v.is_empty() && v.len() < 200) {
        p.default_model = v.clone();
    }
    if let Some(v) = s.max_tokens.filter(|v| (16..=128_000).contains(v)) {
        p.max_tokens = v;
    }
    if s.temperature.is_none_or(|t| (0.0..=2.0).contains(&t)) {
        p.temperature = s.temperature;
    }
    if let Some(v) = s.thinking_budget.filter(|v| *v <= 64_000) {
        p.thinking_budget = v;
    }
    if let Some(v) = s.about_you.as_ref().filter(|v| v.len() < 20_000) {
        p.about_you = v.clone();
    }
    for (src, dst) in [(&s.anthropic_url, &mut p.anthropic_url), (&s.openai_url, &mut p.openai_url)] {
        if let Some(v) = src.as_ref().filter(|v| url_ok(v)) {
            *dst = v.clone();
        }
    }
    if let Some(v) = &s.endpoints {
        p.endpoints = v.clone();
    }
    if let Some(v) = &s.prices {
        p.prices = v.iter().filter(|x| x.input >= 0.0 && x.output >= 0.0 && !x.model.is_empty()).cloned().collect();
    }
    for (src, dst) in [
        (s.wallpaper_colour, &mut p.wallpaper_colour),
        (s.reduce_transparency, &mut p.reduce_transparency),
        (s.show_thinking, &mut p.show_thinking),
        (s.web_search, &mut p.web_search),
        (s.caching, &mut p.caching),
        (s.fallbacks, &mut p.fallbacks),
        (s.enter_sends, &mut p.enter_sends),
    ] {
        if let Some(v) = src {
            *dst = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut p = Prefs::default();
        p.default_model = "claude-sonnet-5-5".into();
        p.endpoints.push(CustomEndpoint { id: "ep-abc".into(), name: "Ollama".into(), base_url: "http://127.0.0.1:11434/v1".into(), models: vec!["llama3.2".into()] });
        let projects = vec![Project { id: "pr1".into(), name: "Work".into(), instructions: "Be formal".into(), ..Default::default() }];
        let text = export(&p, &projects, "2026-12-14T12:00:00+01:00".into());
        assert!(!text.to_lowercase().contains("sk-"));
        let e = parse(&text).unwrap();
        let mut q = Prefs::default();
        apply_settings(&mut q, &e.settings);
        assert_eq!(q.default_model, "claude-sonnet-5-5");
        assert_eq!(q.endpoints.len(), 1);
        assert_eq!(e.projects[0].instructions, "Be formal");
        assert_eq!(parse("{\"app\":\"AskCtrl\",\"format\":2}").err(), Some(ImportError::TooNew));
        assert_eq!(parse("{\"app\":\"Other\"}").err(), Some(ImportError::NotValid));
    }
}
