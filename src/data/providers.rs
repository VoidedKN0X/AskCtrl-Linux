// SPDX-License-Identifier: GPL-3.0-only
//! The providers you can talk to: Anthropic (Claude) and OpenAI with your API keys, and the
//! OpenAI-compatible servers you added. Each has an id ("anthropic", "openai", "ep-…").

use askcore::api::{ApiError, Endpoint};
use askcore::models::{self, Kind};

use crate::data::{guard, keys, prefs};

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
/// Every request gets its address here, so one that was saved earlier or came with a backup is
/// checked too. Err: "plain_http" (the address may not be used, and the key wasn't even read) or
/// "keyring" (it didn't answer, so the key isn't known).
pub fn endpoint(id: &str) -> Result<Option<Endpoint>, ApiError> {
    let Some(p) = get(id) else { return Ok(None) };
    let err = |kind: &str| ApiError { status: 0, kind: kind.into(), message: String::new() };
    if !address_ok(&p.base_url) {
        return Err(err("plain_http"));
    }
    let key = keys::secret(&p.id).map_err(|_| err("keyring"))?;
    Ok(Some(Endpoint { kind: p.kind, base_url: p.base_url, key }))
}

/// Whether the key and the chats may be sent to `url`: https anywhere, http only on this phone and
/// the home network. Checked as the HTTP library reads the address: "http://example%2eorg" and
/// "http://134744072" have no dot, but lead to the internet.
pub fn address_ok(url: &str) -> bool {
    match reqwest::Url::parse(url.trim()) {
        Ok(u) => guard::plain_http_ok(u.as_str()),
        // No address at all: nothing can be sent to it, and the request says so.
        Err(_) => !url.trim().to_lowercase().starts_with("http:"),
    }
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

#[cfg(test)]
mod tests {
    use super::address_ok;

    #[test]
    fn plain_http_only_at_home() {
        for ok in ["https://api.example.org/v1", "http://127.0.0.1:11434/v1", "http://localhost:8080/v1", "http://192.168.0.10:8080/v1", "http://nas.lan/v1", "http://nas/v1", "http://[::1]:8080/v1", " http://10.0.0.2/v1 "] {
            assert!(address_ok(ok), "{ok}");
        }
        for no in ["http://example.org/v1", "HTTP://example.org/v1", "http:example.org", "http://192.0.2.1/v1", "http://example%2eorg/v1", "http://example\u{3002}org/v1", "http://134744072/v1", "http://0x08080808/v1", "http://example.org\\@nas/v1", "http://nas@example.org/v1", "http://"] {
            assert!(!address_ok(no), "{no}");
        }
    }
}
