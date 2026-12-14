// SPDX-License-Identifier: GPL-3.0-only
//! The app's settings: a JSON file in ~/.config/askctrl. Nothing secret: API keys are in the
//! keyring (keys.rs), chats and projects sealed in store.rs.

use std::cell::RefCell;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// An OpenAI-compatible server you added (Ollama, OpenRouter, llama.cpp, vLLM, LM Studio…).
/// Its API key, if it needs one, is in the keyring under its id.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct CustomEndpoint {
    /// "ep-…", also the keyring item's name.
    pub id: String,
    pub name: String,
    /// With /v1 ("http://127.0.0.1:11434/v1").
    pub base_url: String,
    /// Models you typed in (the server's own list is fetched too).
    pub models: Vec<String>,
}

/// Your own price for a model, US dollars per million tokens.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Price {
    pub model: String,
    pub input: f64,
    pub output: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// "system", "light", "dark" or "black".
    pub theme: String,
    /// "Colour from wallpaper" (on by default): the tones come from the phone's accent colour
    /// instead of AskCtrl's warm stone.
    pub wallpaper_colour: bool,
    /// Solid panels instead of glass.
    pub reduce_transparency: bool,
    /// App lock: "IMMEDIATELY", "MINUTE_1", "MINUTES_5", "MINUTES_15", "HOUR_1" or "RESTART".
    pub lock_timeout: String,
    /// New chats: "anthropic", "openai" or a custom endpoint's id, and the model.
    pub default_provider: String,
    pub default_model: String,
    /// The answer's length limit, in tokens.
    pub max_tokens: u32,
    /// None: the model's own. Only OpenAI and compatible servers take it.
    pub temperature: Option<f64>,
    /// Thinking effort: "" (the model's default), "none", "low", "medium", "high", "xhigh", "max".
    pub effort: String,
    /// Show the model's thinking (a summary, folded).
    pub show_thinking: bool,
    /// Older Claude models (before 4.6): thinking budget in tokens, 0 = off.
    pub thinking_budget: u32,
    /// New chats search the web.
    pub web_search: bool,
    /// Claude: prompt caching (long chats cost less).
    pub caching: bool,
    /// Claude: a declined request is retried on another model.
    pub fallbacks: bool,
    /// Custom instructions for every chat ("About you").
    pub about_you: String,
    /// Enter sends (Shift+Enter for a new line); off: the send button only.
    pub enter_sends: bool,
    /// Where the Claude and OpenAI APIs are (proxies, gateways).
    pub anthropic_url: String,
    pub openai_url: String,
    pub endpoints: Vec<CustomEndpoint>,
    pub prices: Vec<Price>,
    /// The last model list fetched per provider: (id, name).
    pub model_lists: std::collections::BTreeMap<String, Vec<(String, String)>>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            wallpaper_colour: true,
            reduce_transparency: false,
            lock_timeout: "IMMEDIATELY".into(),
            default_provider: "anthropic".into(),
            default_model: askcore::models::ANTHROPIC_DEFAULT.into(),
            max_tokens: 16000,
            temperature: None,
            effort: String::new(),
            show_thinking: true,
            thinking_budget: 0,
            web_search: false,
            caching: true,
            fallbacks: true,
            about_you: String::new(),
            enter_sends: false,
            anthropic_url: askcore::api::ANTHROPIC_URL.into(),
            openai_url: askcore::api::OPENAI_URL.into(),
            endpoints: vec![],
            prices: vec![],
            model_lists: Default::default(),
        }
    }
}

impl Prefs {
    pub fn lock_timeout_secs(&self) -> Option<i64> {
        match self.lock_timeout.as_str() {
            "MINUTE_1" => Some(60),
            "MINUTES_5" => Some(300),
            "MINUTES_15" => Some(900),
            "HOUR_1" => Some(3600),
            "RESTART" => None,
            _ => Some(0),
        }
    }
    pub fn price(&self, model: &str) -> Option<(f64, f64)> {
        self.prices.iter().find(|p| p.model == model).map(|p| (p.input, p.output))
    }
}

pub fn dir() -> PathBuf {
    gtk::glib::user_config_dir().join(crate::folder())
}

fn path() -> PathBuf {
    dir().join("settings.json")
}

thread_local! {
    static CACHE: RefCell<Option<Prefs>> = const { RefCell::new(None) };
    static WATCHERS: RefCell<Vec<(gtk::glib::WeakRef<gtk::Widget>, std::rc::Rc<dyn Fn(&Prefs)>)>> = const { RefCell::new(Vec::new()) };
}

/// Reads the settings file (any thread).
pub fn read_file() -> Prefs {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn load() -> Prefs {
    if let Some(p) = CACHE.try_with(|c| c.borrow().clone()).ok().flatten() {
        return p;
    }
    let p = read_file();
    let _ = CACHE.try_with(|c| c.replace(Some(p.clone())));
    p
}

/// Writes a file atomically, readable only by you.
pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> bool {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("tmp");
    let ok = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|_| f.sync_all())).is_ok();
    ok && std::fs::rename(&tmp, path).is_ok()
}

pub fn save(p: &Prefs) {
    if let Ok(j) = serde_json::to_vec_pretty(p) {
        write_private(&path(), &j);
    }
    let _ = CACHE.try_with(|c| c.replace(Some(p.clone())));
    let list: Vec<_> = WATCHERS.with(|w| {
        let mut w = w.borrow_mut();
        w.retain(|(r, _)| r.upgrade().is_some());
        w.iter().map(|(_, f)| f.clone()).collect()
    });
    for f in list {
        f(p);
    }
}

/// Changes the settings with `f` and saves them.
pub fn update(f: impl FnOnce(&mut Prefs)) -> Prefs {
    let mut p = load();
    f(&mut p);
    save(&p);
    p
}

