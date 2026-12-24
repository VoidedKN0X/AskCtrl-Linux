// SPDX-License-Identifier: GPL-3.0-only
//! The providers you can talk to: Anthropic (Claude) and OpenAI with your API keys, and the
//! OpenAI-compatible servers you added. Each has an id ("anthropic", "openai", "ep-…").

use askcore::api::Endpoint;
use askcore::models::{self, Kind};

use crate::data::{keys, prefs};

pub const ANTHROPIC: &str = "anthropic";
pub const OPENAI: &str = "openai";

#[derive(Clone, Debug)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub base_url: String,
}

pub fn all() -> Vec<Provider> {
    let p = prefs::load();
    let mut v = vec![
        Provider { id: ANTHROPIC.into(), name: "Anthropic".into(), kind: Kind::Anthropic, base_url: p.anthropic_url.clone() },
        Provider { id: OPENAI.into(), name: "OpenAI".into(), kind: Kind::OpenAI, base_url: p.openai_url.clone() },
    ];
    for e in &p.endpoints {
        v.push(Provider { id: e.id.clone(), name: e.name.clone(), kind: Kind::Compatible, base_url: e.base_url.clone() });
    }
    v
}

pub fn get(id: &str) -> Option<Provider> {
    all().into_iter().find(|p| p.id == id)
}

pub fn name(id: &str) -> String {
    get(id).map(|p| p.name).unwrap_or_else(|| id.to_string())
}

/// Ready to use: Anthropic and OpenAI need a key; your own servers may not.
pub fn ready(id: &str) -> bool {
    match get(id) {
        Some(p) if p.kind == Kind::Compatible => true,
        Some(p) => keys::has_secret(&p.id),
        None => false,
    }
}

/// The endpoint to call, with the key from the keyring (call off the main thread the first time).
/// Err: the keyring didn't answer, so the key isn't known.
pub fn endpoint(id: &str) -> Result<Option<Endpoint>, ()> {
    let Some(p) = get(id) else { return Ok(None) };
    let key = keys::secret(&p.id)?;
    Ok(Some(Endpoint { kind: p.kind, base_url: p.base_url, key }))
}

/// The models to offer for a provider: its fetched list, or the known ones, plus the ones you typed.
pub fn models(id: &str) -> Vec<(String, String)> {
    let p = prefs::load();
    let Some(prov) = get(id) else { return vec![] };
    let mut v: Vec<(String, String)> = match p.model_lists.get(id) {
        Some(l) if !l.is_empty() => l.clone(),
        _ => models::suggestions(prov.kind).into_iter().map(|m| (m.to_string(), models::display_name(m))).collect(),
    };
    if let Some(e) = p.endpoints.iter().find(|e| e.id == id) {
        for m in &e.models {
            if !v.iter().any(|(x, _)| x == m) {
                v.push((m.clone(), m.clone()));
            }
        }
    }
    // OpenAI lists hundreds (embeddings, audio, images): keep the chat ones.
    if prov.kind == Kind::OpenAI {
        v.retain(|(m, _)| {
            let m = m.to_lowercase();
            !(m.contains("embedding") || m.contains("whisper") || m.contains("tts") || m.contains("dall-e") || m.contains("image") || m.contains("moderation") || m.contains("audio") || m.contains("realtime") || m.contains("transcribe") || m.starts_with("babbage") || m.starts_with("davinci"))
        });
    }
    v
}

pub fn kind(id: &str) -> Kind {
    get(id).map(|p| p.kind).unwrap_or(Kind::Compatible)
}

/// A short name for a chat's model ("Opus 5.5", "llama3.2").
pub fn short_model(model: &str) -> String {
    let n = models::display_name(model);
    n.strip_prefix("Claude ").map(str::to_string).unwrap_or(n)
}
