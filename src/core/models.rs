// SPDX-License-Identifier: GPL-3.0-only
//! The models AskCtrl knows by name, their list prices (for the cost counter) and what they
//! accept. The model pickers also list what the provider's own /v1/models returns, and you can
//! type any model id; unknown models are priced at 0 unless you set a price in Settings.

use crate::chat::Usage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Anthropic,
    OpenAI,
    /// Any server speaking OpenAI's Chat Completions (Ollama, OpenRouter, llama.cpp, vLLM, LM Studio…).
    Compatible,
}

pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    /// US dollars per million tokens: input, output, cache read, cache write (5 minutes).
    pub price: (f64, f64, f64, f64),
}

pub const ANTHROPIC_DEFAULT: &str = "claude-opus-5-5";
pub const OPENAI_DEFAULT: &str = "gpt-6.2-sol";

pub const KNOWN: &[Known] = &[
    Known { id: "claude-opus-5-5", name: "Claude Opus 5.5", kind: Kind::Anthropic, price: (4.0, 20.0, 0.20, 5.0) },
    Known { id: "claude-sonnet-5-5", name: "Claude Sonnet 5.5", kind: Kind::Anthropic, price: (2.0, 10.0, 0.10, 2.5) },
    Known { id: "claude-haiku-5-5", name: "Claude Haiku 5.5", kind: Kind::Anthropic, price: (0.10, 0.50, 0.01, 0.125) },
    Known { id: "claude-fable-5-2", name: "Claude Fable 5.2", kind: Kind::Anthropic, price: (8.0, 40.0, 0.20, 10.0) },
    Known { id: "claude-fable-5-1", name: "Claude Fable 5.1", kind: Kind::Anthropic, price: (10.0, 50.0, 0.25, 12.5) },
    Known { id: "claude-opus-5", name: "Claude Opus 5", kind: Kind::Anthropic, price: (5.0, 25.0, 0.50, 6.25) },
    Known { id: "claude-sonnet-5", name: "Claude Sonnet 5", kind: Kind::Anthropic, price: (2.0, 10.0, 0.20, 2.5) },
    Known { id: "claude-opus-4-8", name: "Claude Opus 4.8", kind: Kind::Anthropic, price: (5.0, 25.0, 0.50, 6.25) },
    Known { id: "claude-sonnet-4-6", name: "Claude Sonnet 4.6", kind: Kind::Anthropic, price: (3.0, 15.0, 0.30, 3.75) },
    Known { id: "claude-haiku-4-5", name: "Claude Haiku 4.5", kind: Kind::Anthropic, price: (1.0, 5.0, 0.10, 1.25) },
    Known { id: "gpt-6.3-astra", name: "GPT-6.3 Astra", kind: Kind::OpenAI, price: (8.0, 40.0, 8.0, 8.0) },
    Known { id: "gpt-6.2-sol", name: "GPT-6.2 Sol", kind: Kind::OpenAI, price: (2.0, 10.0, 2.0, 2.0) },
    Known { id: "gpt-6.1-terra", name: "GPT-6.1 Terra", kind: Kind::OpenAI, price: (1.0, 5.0, 1.0, 1.0) },
    Known { id: "gpt-6-luna", name: "GPT-6 Luna", kind: Kind::OpenAI, price: (0.10, 0.50, 0.10, 0.10) },
];

/// Claude's web search: US$10 per 1000 searches.
pub const ANTHROPIC_SEARCH_PRICE: f64 = 0.01;

pub fn known(id: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.id == id)
}

/// A friendly name: the known one, or the id.
pub fn display_name(id: &str) -> String {
    known(id).map(|k| k.name.to_string()).unwrap_or_else(|| id.to_string())
}

pub fn suggestions(kind: Kind) -> Vec<&'static str> {
    KNOWN.iter().filter(|k| k.kind == kind).map(|k| k.id).collect()
}

/// Claude models that take adaptive thinking with an effort level (4.6 and later); older ones take
/// a thinking budget in tokens.
pub fn claude_adaptive(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    if m.contains("fable") || m.contains("mythos") {
        return true;
    }
    for fam in ["opus-", "sonnet-", "haiku-"] {
        if let Some(i) = m.find(fam) {
            let ver: Vec<u32> = m[i + fam.len()..].split('-').take(2).map_while(|p| p.parse().ok()).collect();
            return match ver.as_slice() {
                [major, ..] if *major >= 5 && *major < 100 => true,
                [4, minor] => *minor >= 6 && *minor < 100,
                _ => false,
            };
        }
    }
    false
}

/// Claude models that can retry a declined request on another model by themselves (server-side fallbacks).
pub fn claude_fallbacks(model: &str) -> bool {
    matches!(model, "claude-fable-5-2" | "claude-fable-5-1" | "claude-opus-5-5" | "claude-opus-5" | "claude-sonnet-5-5")
}

/// Effort levels a Claude model accepts ("xhigh" arrived with Opus 4.7).
pub fn claude_efforts(model: &str) -> Vec<&'static str> {
    if model.contains("4-6") { vec!["low", "medium", "high", "max"] } else { vec!["low", "medium", "high", "xhigh", "max"] }
}

/// The cost of `u` for `model` in US dollars. `custom` is your own price (input, output per million).
pub fn cost(model: &str, kind: Kind, u: &Usage, custom: Option<(f64, f64)>) -> f64 {
    let (i, o, r, w) = match (custom, known(model)) {
        (Some((ci, co)), Some(k)) => (ci, co, k.price.2 * ci / k.price.0.max(1e-9), k.price.3 * ci / k.price.0.max(1e-9)),
        (Some((ci, co)), None) => (ci, co, ci, ci),
        (None, Some(k)) => k.price,
        (None, None) => (0.0, 0.0, 0.0, 0.0),
    };
    let tokens = (u.input as f64 * i + u.output as f64 * o + u.cache_read as f64 * r + u.cache_write as f64 * w) / 1_000_000.0;
    let search = if kind == Kind::Anthropic { u.searches as f64 * ANTHROPIC_SEARCH_PRICE } else { 0.0 };
    tokens + search
}

/// "$0.0123" with sensible precision.
pub fn money(usd: f64) -> String {
    if usd == 0.0 {
        "$0".into()
    } else if usd < 0.01 {
        format!("${usd:.4}")
    } else if usd < 10.0 {
        format!("${usd:.3}")
    } else {
        format!("${usd:.2}")
    }
}

/// A list price: "$4", "$0.10", "$2.50".
pub fn price(usd: f64) -> String {
    if usd.fract() == 0.0 { format!("${usd:.0}") } else { format!("${usd:.2}") }
}

/// "12.3k" tokens.
pub fn tokens(n: u64) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..1_000_000 => format!("{:.1}k", n as f64 / 1000.0),
        _ => format!("{:.2}M", n as f64 / 1_000_000.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive() {
        assert!(claude_adaptive("claude-opus-5-5"));
        assert!(claude_adaptive("claude-sonnet-4-6"));
        assert!(claude_adaptive("claude-fable-5-2"));
        assert!(!claude_adaptive("claude-haiku-4-5"));
        assert!(!claude_adaptive("claude-3-7-sonnet-20250219"));
        assert!(!claude_adaptive("claude-sonnet-4-5-20250929"));
    }

    #[test]
    fn costs() {
        let u = Usage { input: 1_000_000, output: 100_000, cache_read: 1_000_000, searches: 2, ..Default::default() };
        let c = cost("claude-opus-5-5", Kind::Anthropic, &u, None);
        assert!((c - (4.0 + 2.0 + 0.2 + 0.02)).abs() < 1e-9);
        assert_eq!(cost("llama3", Kind::Compatible, &u, None), 0.0);
        assert!((cost("llama3", Kind::Compatible, &u, Some((1.0, 2.0))) - (1.0 + 0.2 + 1.0)).abs() < 1e-9);
        assert_eq!(money(0.00123), "$0.0012");
        assert_eq!(tokens(12345), "12.3k");
    }
}
