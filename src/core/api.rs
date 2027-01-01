// SPDX-License-Identifier: GPL-3.0-only
//! Talking to the providers: Claude's Messages API, OpenAI's Responses API, and the Chat
//! Completions API every OpenAI-compatible server speaks (Ollama, OpenRouter, llama.cpp, vLLM…).
//!
//! Each request streams (Server-Sent Events); the stream parsers turn the provider's events into
//! the same few [Ev]s: text, thinking, a web search, sources, a note, and at the end the outcome
//! (usage, why it stopped, and the provider's own content to send back in later turns).
//! The API key is only ever put in the request header; nothing here logs.

use base64::Engine;
use futures_util::StreamExt;
use serde_json::{Value, json};

use crate::chat::{AttachKind, Role, Source, Usage};
use crate::models::{self, Kind};
use crate::sse;

pub const ANTHROPIC_URL: &str = "https://api.anthropic.com";
pub const OPENAI_URL: &str = "https://api.openai.com/v1";
pub const ANTHROPIC_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

#[derive(Clone, Debug)]
pub struct Endpoint {
    pub kind: Kind,
    /// Anthropic: without /v1 (https://api.anthropic.com). OpenAI and compatible: with it
    /// (https://api.openai.com/v1, http://127.0.0.1:11434/v1).
    pub base_url: String,
    pub key: Option<String>,
}

#[derive(Clone, Debug)]
pub struct File {
    pub name: String,
    pub mime: String,
    pub kind: AttachKind,
    pub data: Vec<u8>,
}

/// One message of the history, as sent.
#[derive(Clone, Debug)]
pub struct Turn {
    pub role: Role,
    pub text: String,
    pub files: Vec<File>,
    /// The provider's own content of an earlier answer (sent back as it came).
    pub raw: Option<Value>,
}

#[derive(Clone, Debug, Default)]
pub struct Params {
    pub model: String,
    pub system: String,
    pub max_tokens: u32,
    /// None: the model's own default (Claude's current models take none at all).
    pub temperature: Option<f64>,
    /// "" (the model's default), "none", "low", "medium", "high", "xhigh", "max".
    pub effort: String,
    /// Ask for a readable summary of the model's thinking.
    pub show_thinking: bool,
    /// Older Claude models (before 4.6): a thinking budget in tokens (0 = no thinking).
    pub thinking_budget: u32,
    pub web_search: bool,
    /// Claude: cache the conversation so far (cheaper long chats).
    pub caching: bool,
    /// Claude: retry a declined request on another model by itself.
    pub fallbacks: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Text(String),
    Thinking(String),
    /// A web search started (the query, once known).
    Searching(String),
    Sources(Vec<Source>),
    /// The API's note, e.g. "claude-opus-4-8 continued after claude-fable-5-2 declined".
    Notice(String),
    Done(Outcome),
    Error(ApiError),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Outcome {
    pub usage: Usage,
    /// "end_turn", "max_tokens", "refusal", "pause_turn".
    pub stop: String,
    pub raw: Option<Value>,
    /// The model that actually answered (a fallback may differ).
    pub model: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ApiError {
    /// HTTP status, 0 when the server couldn't be reached.
    pub status: u16,
    /// The provider's error type ("overloaded_error", "invalid_request_error") or "network".
    pub kind: String,
    pub message: String,
}

impl ApiError {
    fn new(status: u16, kind: &str, message: impl Into<String>) -> Self {
        Self { status, kind: kind.into(), message: message.into() }
    }
}

fn b64(d: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(d)
}

fn data_url(f: &File) -> String {
    format!("data:{};base64,{}", f.mime, b64(&f.data))
}

fn text_file(f: &File) -> String {
    format!("<file name=\"{}\">\n{}\n</file>", f.name.replace('"', "'"), String::from_utf8_lossy(&f.data))
}

// ---------------------------------------------------------------- request bodies

/// Claude's content blocks of an earlier answer, made safe to send back: a stopped or failed
/// answer keeps only its text; before a fallback block, thinking and tool calls go (the API's rule).
pub fn clean_raw(raw: &Value) -> Vec<Value> {
    let blocks: Vec<Value> = raw.as_array().cloned().unwrap_or_default();
    let last_fallback = blocks.iter().rposition(|b| b["type"] == "fallback");
    blocks
        .into_iter()
        .enumerate()
        .filter(|(i, b)| {
            let t = b["type"].as_str().unwrap_or("");
            match last_fallback {
                Some(f) if *i < f => !matches!(t, "thinking" | "redacted_thinking" | "tool_use" | "server_tool_use"),
                _ => true,
            }
        })
        .map(|(_, b)| b)
        .collect()
}

fn push_merged(out: &mut Vec<Value>, role: &str, content: Vec<Value>) {
    if content.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last["role"] == role {
            if let Some(arr) = last["content"].as_array_mut() {
                arr.extend(content);
                return;
            }
        }
    }
    out.push(json!({"role": role, "content": content}));
}

pub fn anthropic_body(p: &Params, turns: &[Turn]) -> Value {
    let mut messages: Vec<Value> = vec![];
    for t in turns {
        match t.role {
            Role::User => {
                let mut c: Vec<Value> = vec![];
                for f in &t.files {
                    c.push(match f.kind {
                        AttachKind::Image => json!({"type": "image", "source": {"type": "base64", "media_type": f.mime, "data": b64(&f.data)}}),
                        AttachKind::Pdf => json!({"type": "document", "title": f.name, "source": {"type": "base64", "media_type": "application/pdf", "data": b64(&f.data)}}),
                        AttachKind::Text => json!({"type": "text", "text": text_file(f)}),
                    });
                }
                if !t.text.trim().is_empty() {
                    c.push(json!({"type": "text", "text": t.text}));
                }
                push_merged(&mut messages, "user", c);
            }
            Role::Assistant => {
                let c = match &t.raw {
                    Some(raw) => clean_raw(raw),
                    None if !t.text.trim().is_empty() => vec![json!({"type": "text", "text": t.text})],
                    None => vec![],
                };
                // The conversation must start with you.
                if messages.is_empty() {
                    continue;
                }
                push_merged(&mut messages, "assistant", c);
            }
        }
    }
    let mut body = json!({
        "model": p.model,
        "max_tokens": p.max_tokens.max(1),
        "stream": true,
        "messages": messages,
    });
    if !p.system.trim().is_empty() {
        body["system"] = json!([{"type": "text", "text": p.system}]);
    }
    if models::claude_adaptive(&p.model) {
        body["thinking"] = if p.show_thinking { json!({"type": "adaptive", "display": "summarized"}) } else { json!({"type": "adaptive"}) };
        if !p.effort.is_empty() && models::claude_efforts(&p.model).contains(&p.effort.as_str()) {
            body["output_config"] = json!({"effort": p.effort});
        }
    } else {
        if p.thinking_budget >= 1024 && p.thinking_budget < p.max_tokens {
            body["thinking"] = json!({"type": "enabled", "budget_tokens": p.thinking_budget});
        }
    }
    // No temperature: API version 2026-10-21 refuses sampling settings on every Claude model.
    if p.web_search {
        body["tools"] = json!([{"type": if models::claude_adaptive(&p.model) { "web_search_20260318" } else { "web_search_20250305" }, "name": "web_search", "max_uses": 5}]);
    }
    if p.caching {
        body["cache_control"] = json!({"type": "ephemeral"});
    }
    if p.fallbacks && models::claude_fallbacks(&p.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

/// OpenAI's reasoning models take `reasoning`; the older chat models refuse it.
fn openai_reasoning(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.starts_with("gpt-5") || m.starts_with("gpt-6") || m.starts_with("gpt-7") || (m.starts_with('o') && m.chars().nth(1).is_some_and(|c| c.is_ascii_digit()))
}

pub fn responses_body(p: &Params, turns: &[Turn]) -> Value {
    let mut input: Vec<Value> = vec![];
    for t in turns {
        match t.role {
            Role::User => {
                let mut c: Vec<Value> = vec![];
                for f in &t.files {
                    c.push(match f.kind {
                        AttachKind::Image => json!({"type": "input_image", "image_url": data_url(f)}),
                        AttachKind::Pdf => json!({"type": "input_file", "filename": f.name, "file_data": data_url(f)}),
                        AttachKind::Text => json!({"type": "input_text", "text": text_file(f)}),
                    });
                }
                if !t.text.trim().is_empty() {
                    c.push(json!({"type": "input_text", "text": t.text}));
                }
                if !c.is_empty() {
                    input.push(json!({"role": "user", "content": c}));
                }
            }
            Role::Assistant => {
                if !t.text.trim().is_empty() && !input.is_empty() {
                    input.push(json!({"role": "assistant", "content": [{"type": "output_text", "text": t.text}]}));
                }
            }
        }
    }
    let mut body = json!({"model": p.model, "input": input, "stream": true, "store": false, "max_output_tokens": p.max_tokens.max(16)});
    if !p.system.trim().is_empty() {
        body["instructions"] = json!(p.system);
    }
    if openai_reasoning(&p.model) {
        let mut r = json!({});
        if !p.effort.is_empty() {
            r["effort"] = json!(p.effort);
        }
        if p.show_thinking {
            r["summary"] = json!("auto");
        }
        if r.as_object().is_some_and(|o| !o.is_empty()) {
            body["reasoning"] = r;
        }
    }
    if let Some(t) = p.temperature {
        body["temperature"] = json!(t);
    }
    if p.web_search {
        body["tools"] = json!([{"type": "web_search"}]);
    }
    body
}

pub fn chat_body(p: &Params, turns: &[Turn]) -> Value {
    let mut messages: Vec<Value> = vec![];
    if !p.system.trim().is_empty() {
        messages.push(json!({"role": "system", "content": p.system}));
    }
    for t in turns {
        match t.role {
            Role::User => {
                if t.files.is_empty() {
                    if !t.text.trim().is_empty() {
                        messages.push(json!({"role": "user", "content": t.text}));
                    }
                    continue;
                }
                let mut c: Vec<Value> = vec![];
                for f in &t.files {
                    c.push(match f.kind {
                        AttachKind::Image => json!({"type": "image_url", "image_url": {"url": data_url(f)}}),
                        AttachKind::Pdf => json!({"type": "file", "file": {"filename": f.name, "file_data": data_url(f)}}),
                        AttachKind::Text => json!({"type": "text", "text": text_file(f)}),
                    });
                }
                if !t.text.trim().is_empty() {
                    c.push(json!({"type": "text", "text": t.text}));
                }
                messages.push(json!({"role": "user", "content": c}));
            }
            Role::Assistant => {
                if !t.text.trim().is_empty() {
                    messages.push(json!({"role": "assistant", "content": t.text}));
                }
            }
        }
    }
    let mut body = json!({"model": p.model, "messages": messages, "stream": true, "stream_options": {"include_usage": true}, "max_tokens": p.max_tokens.max(16)});
    if let Some(t) = p.temperature {
        body["temperature"] = json!(t);
    }
    if !p.effort.is_empty() {
        body["reasoning_effort"] = json!(p.effort);
    }
    body
}

// ---------------------------------------------------------------- stream parsers

fn u(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

/// Claude's Messages stream: message_start, content_block_start/delta/stop, message_delta,
/// message_stop, ping, error.
#[derive(Default)]
pub struct AnthropicStream {
    blocks: Vec<Value>,
    json_parts: Vec<String>,
    usage: Usage,
    stop: String,
    model: String,
}

impl AnthropicStream {
    pub fn new() -> Self {
        Self::default()
    }

    fn usage_from(&mut self, v: &Value) {
        if v.is_null() {
            return;
        }
        for (key, field) in [("input_tokens", 0), ("output_tokens", 1), ("cache_read_input_tokens", 2), ("cache_creation_input_tokens", 3)] {
            if let Some(n) = v[key].as_u64() {
                let slot = match field {
                    0 => &mut self.usage.input,
                    1 => &mut self.usage.output,
                    2 => &mut self.usage.cache_read,
                    _ => &mut self.usage.cache_write,
                };
                // message_delta's usage is cumulative: take the larger.
                *slot = (*slot).max(n);
            }
        }
        if let Some(n) = v["server_tool_use"]["web_search_requests"].as_u64() {
            self.usage.searches = self.usage.searches.max(n);
        }
    }

    pub fn event(&mut self, e: &sse::Event) -> Vec<Ev> {
        let Ok(v) = serde_json::from_str::<Value>(&e.data) else { return vec![] };
        let kind = v["type"].as_str().unwrap_or(&e.event).to_string();
        let mut out = vec![];
        match kind.as_str() {
            "message_start" => {
                self.model = v["message"]["model"].as_str().unwrap_or("").to_string();
                self.usage_from(&v["message"]["usage"]);
            }
            "content_block_start" => {
                let b = v["content_block"].clone();
                match b["type"].as_str().unwrap_or("") {
                    "text" => {
                        if let Some(t) = b["text"].as_str().filter(|t| !t.is_empty()) {
                            out.push(Ev::Text(t.into()));
                        }
                    }
                    "thinking" => {
                        if let Some(t) = b["thinking"].as_str().filter(|t| !t.is_empty()) {
                            out.push(Ev::Thinking(t.into()));
                        }
                    }
                    "server_tool_use" => out.push(Ev::Searching(String::new())),
                    "web_search_tool_result" => {
                        let list: Vec<Source> = b["content"]
                            .as_array()
                            .map(|a| a.iter().filter(|r| r["type"] == "web_search_result").map(|r| Source { title: r["title"].as_str().unwrap_or("").into(), url: r["url"].as_str().unwrap_or("").into() }).collect())
                            .unwrap_or_default();
                        if !list.is_empty() {
                            out.push(Ev::Sources(list));
                        }
                    }
                    "fallback" => {
                        let from = b["from"]["model"].as_str().unwrap_or("");
                        let to = b["to"]["model"].as_str().unwrap_or("");
                        out.push(Ev::Notice(format!("fallback:{from}:{to}")));
                    }
                    _ => {}
                }
                self.blocks.push(b);
                self.json_parts.push(String::new());
            }
            "content_block_delta" => {
                let i = v["index"].as_u64().map(|i| i as usize).unwrap_or(self.blocks.len().saturating_sub(1));
                let d = &v["delta"];
                let Some(b) = self.blocks.get_mut(i) else { return out };
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        let t = d["text"].as_str().unwrap_or("");
                        let cur = b["text"].as_str().unwrap_or("").to_string();
                        b["text"] = json!(cur + t);
                        out.push(Ev::Text(t.into()));
                    }
                    "thinking_delta" => {
                        let t = d["thinking"].as_str().unwrap_or("");
                        let cur = b["thinking"].as_str().unwrap_or("").to_string();
                        b["thinking"] = json!(cur + t);
                        out.push(Ev::Thinking(t.into()));
                    }
                    "signature_delta" => {
                        let cur = b["signature"].as_str().unwrap_or("").to_string();
                        b["signature"] = json!(cur + d["signature"].as_str().unwrap_or(""));
                    }
                    "input_json_delta" => {
                        if let Some(p) = self.json_parts.get_mut(i) {
                            p.push_str(d["partial_json"].as_str().unwrap_or(""));
                        }
                    }
                    "citations_delta" => {
                        let c = d["citation"].clone();
                        if let Some(url) = c["url"].as_str() {
                            out.push(Ev::Sources(vec![Source { title: c["title"].as_str().unwrap_or("").into(), url: url.into() }]));
                        }
                        if !b["citations"].is_array() {
                            b["citations"] = json!([]);
                        }
                        if let Some(a) = b["citations"].as_array_mut() {
                            a.push(c);
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let i = v["index"].as_u64().map(|i| i as usize).unwrap_or(self.blocks.len().saturating_sub(1));
                if let (Some(b), Some(p)) = (self.blocks.get_mut(i), self.json_parts.get(i)) {
                    if !p.is_empty() {
                        if let Ok(input) = serde_json::from_str::<Value>(p) {
                            if b["type"] == "server_tool_use" {
                                if let Some(q) = input["query"].as_str() {
                                    out.push(Ev::Searching(q.into()));
                                }
                            }
                            b["input"] = input;
                        }
                    }
                }
            }
            "message_delta" => {
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    self.stop = s.into();
                }
                self.usage_from(&v["usage"]);
            }
            "error" => {
                let err = &v["error"];
                out.push(Ev::Error(ApiError::new(0, err["type"].as_str().unwrap_or("error"), err["message"].as_str().unwrap_or("error"))));
            }
            _ => {}
        }
        out
    }

    pub fn finish(self) -> Outcome {
        let mut blocks = self.blocks;
        // Blocks still open (cut off) and server tool calls without their result can't be sent back.
        for b in blocks.iter_mut() {
            if b["type"] == "server_tool_use" && !b["input"].is_object() {
                b["input"] = json!({});
            }
        }
        Outcome { usage: self.usage, stop: if self.stop.is_empty() { "end_turn".into() } else { self.stop }, raw: Some(Value::Array(blocks)), model: self.model }
    }
}

/// OpenAI's Responses stream (typed events: response.output_text.delta, …, response.completed).
#[derive(Default)]
pub struct ResponsesStream {
    usage: Usage,
    stop: String,
    model: String,
    had_summary_part: bool,
}

impl ResponsesStream {
    pub fn new() -> Self {
        Self::default()
    }

    fn take_usage(&mut self, r: &Value) {
        let us = &r["usage"];
        if us.is_object() {
            let cached = u(&us["input_tokens_details"]["cached_tokens"]);
            self.usage.input = u(&us["input_tokens"]).saturating_sub(cached);
            self.usage.cache_read = cached;
            self.usage.output = u(&us["output_tokens"]);
            self.usage.reasoning = u(&us["output_tokens_details"]["reasoning_tokens"]);
        }
        if let Some(m) = r["model"].as_str() {
            self.model = m.into();
        }
    }

    pub fn event(&mut self, e: &sse::Event) -> Vec<Ev> {
        let Ok(v) = serde_json::from_str::<Value>(&e.data) else { return vec![] };
        let kind = v["type"].as_str().unwrap_or(&e.event).to_string();
        let mut out = vec![];
        match kind.as_str() {
            "response.created" => {
                if let Some(m) = v["response"]["model"].as_str() {
                    self.model = m.into();
                }
            }
            "response.output_text.delta" => out.push(Ev::Text(v["delta"].as_str().unwrap_or("").into())),
            "response.reasoning_summary_part.added" => {
                if self.had_summary_part {
                    out.push(Ev::Thinking("\n\n".into()));
                }
                self.had_summary_part = true;
            }
            "response.reasoning_summary_text.delta" => out.push(Ev::Thinking(v["delta"].as_str().unwrap_or("").into())),
            "response.web_search_call.in_progress" | "response.web_search_call.searching" => out.push(Ev::Searching(String::new())),
            "response.output_item.done" => {
                let it = &v["item"];
                if it["type"] == "web_search_call" {
                    self.usage.searches += 1;
                    if let Some(q) = it["action"]["query"].as_str() {
                        out.push(Ev::Searching(q.into()));
                    }
                }
            }
            "response.output_text.annotation.added" => {
                let a = &v["annotation"];
                if let Some(url) = a["url"].as_str() {
                    out.push(Ev::Sources(vec![Source { title: a["title"].as_str().unwrap_or("").into(), url: url.into() }]));
                }
            }
            "response.completed" => {
                self.take_usage(&v["response"]);
                self.stop = "end_turn".into();
            }
            "response.incomplete" => {
                self.take_usage(&v["response"]);
                let reason = v["response"]["incomplete_details"]["reason"].as_str().unwrap_or("");
                self.stop = if reason == "content_filter" { "refusal".into() } else { "max_tokens".into() };
            }
            "response.failed" => {
                let err = &v["response"]["error"];
                out.push(Ev::Error(ApiError::new(0, err["code"].as_str().unwrap_or("error"), err["message"].as_str().unwrap_or("The response failed"))));
            }
            "error" => out.push(Ev::Error(ApiError::new(0, v["code"].as_str().unwrap_or("error"), v["message"].as_str().unwrap_or("error")))),
            _ => {}
        }
        out
    }

    pub fn finish(self) -> Outcome {
        Outcome { usage: self.usage, stop: if self.stop.is_empty() { "end_turn".into() } else { self.stop }, raw: None, model: self.model }
    }
}

/// Chat Completions chunks: `data: {choices:[{delta:{content}}]}` … `data: [DONE]`.
#[derive(Default)]
pub struct ChatStream {
    usage: Usage,
    stop: String,
    model: String,
}

impl ChatStream {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn event(&mut self, e: &sse::Event) -> Vec<Ev> {
        if e.data.trim() == "[DONE]" {
            return vec![];
        }
        let Ok(v) = serde_json::from_str::<Value>(&e.data) else { return vec![] };
        let mut out = vec![];
        if v["error"].is_object() {
            let err = &v["error"];
            out.push(Ev::Error(ApiError::new(u(&err["code"]) as u16, err["type"].as_str().unwrap_or("error"), err["message"].as_str().unwrap_or("error"))));
            return out;
        }
        if let Some(m) = v["model"].as_str() {
            self.model = m.into();
        }
        if let Some(c) = v["choices"].get(0) {
            let d = &c["delta"];
            for key in ["reasoning_content", "reasoning"] {
                if let Some(t) = d[key].as_str().filter(|t| !t.is_empty()) {
                    out.push(Ev::Thinking(t.into()));
                    break;
                }
            }
            if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
                out.push(Ev::Text(t.into()));
            }
            if let Some(f) = c["finish_reason"].as_str() {
                self.stop = match f {
                    "length" => "max_tokens",
                    "content_filter" => "refusal",
                    _ => "end_turn",
                }
                .into();
            }
        }
        let us = &v["usage"];
        if us.is_object() {
            let cached = u(&us["prompt_tokens_details"]["cached_tokens"]);
            self.usage.input = u(&us["prompt_tokens"]).saturating_sub(cached);
            self.usage.cache_read = cached;
            self.usage.output = u(&us["completion_tokens"]);
            self.usage.reasoning = u(&us["completion_tokens_details"]["reasoning_tokens"]);
        }
        out
    }

    pub fn finish(self) -> Outcome {
        Outcome { usage: self.usage, stop: if self.stop.is_empty() { "end_turn".into() } else { self.stop }, raw: None, model: self.model }
    }
}

enum Parser {
    A(AnthropicStream),
    R(ResponsesStream),
    C(ChatStream),
}

impl Parser {
    fn event(&mut self, e: &sse::Event) -> Vec<Ev> {
        match self {
            Parser::A(p) => p.event(e),
            Parser::R(p) => p.event(e),
            Parser::C(p) => p.event(e),
        }
    }
    fn finish(self) -> Outcome {
        match self {
            Parser::A(p) => p.finish(),
            Parser::R(p) => p.finish(),
            Parser::C(p) => p.finish(),
        }
    }
}

// ---------------------------------------------------------------- HTTP

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        // (No Referer: after a redirect it would give the full address here to the other server.)
        .referer(false)
        .user_agent(concat!("AskCtrl/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            // A redirect is only followed on the same server (scheme, host and port): an answer that
            // points elsewhere never takes the sign-in along (keys sent as headers are not removed by
            // the HTTP library the way a password is).
            let same = a.previous().last().is_some_and(|p| p.origin() == a.url().origin());
            if same && a.previous().len() <= 5 { a.follow() } else { a.stop() }
        }))
        .read_timeout(std::time::Duration::from_secs(300))
        .build()
        .unwrap_or_default()
}

fn trim_base(s: &str) -> String {
    s.trim().trim_end_matches('/').to_string()
}

fn request(ep: &Endpoint, path: &str, body: Option<&Value>, beta: Option<&str>) -> reqwest::RequestBuilder {
    let c = client();
    let base = trim_base(&ep.base_url);
    let url = match ep.kind {
        Kind::Anthropic => format!("{base}/v1/{path}"),
        _ => format!("{base}/{path}"),
    };
    let mut r = match body {
        Some(b) => c.post(url).json(b),
        None => c.get(url),
    };
    match ep.kind {
        Kind::Anthropic => {
            r = r.header("anthropic-version", ANTHROPIC_VERSION);
            if let Some(k) = ep.key.as_deref().filter(|k| !k.is_empty()) {
                r = r.header("x-api-key", k);
            }
            if let Some(b) = beta {
                r = r.header("anthropic-beta", b);
            }
        }
        _ => {
            if let Some(k) = ep.key.as_deref().filter(|k| !k.is_empty()) {
                r = r.bearer_auth(k);
            }
        }
    }
    r
}

/// The error in a failed answer's body ({"error":{"type","message"}} in both APIs).
pub fn parse_error(status: u16, body: &str) -> ApiError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let err = if v["error"].is_object() { &v["error"] } else { &v };
    let kind = err["type"].as_str().or(err["code"].as_str()).unwrap_or("http_error");
    let msg = err["message"].as_str().map(str::to_string).unwrap_or_else(|| body.chars().take(300).collect());
    ApiError::new(status, kind, msg)
}

fn net_error(e: &reqwest::Error) -> ApiError {
    // Never the URL's query or headers: just what went wrong.
    let what = if e.is_timeout() {
        "timeout"
    } else if e.is_connect() {
        "connect"
    } else {
        "network"
    };
    let mut text = e.to_string();
    if let Some(u) = e.url() {
        text = text.replace(&format!(" ({})", u.as_str()), "").replace(u.as_str(), "");
    }
    let mut src = std::error::Error::source(e);
    while let Some(s) = src {
        text = format!("{text}: {s}");
        src = s.source();
    }
    ApiError::new(0, what, text)
}

/// Streams one answer for `turns`; every event goes to `send`. Claude's `pause_turn` (a long web
/// search) is continued by itself, up to 4 times. Ends with exactly one Done or Error.
pub async fn stream(ep: &Endpoint, p: &Params, turns: &[Turn], send: &(dyn Fn(Ev) + Send + Sync)) {
    let mut turns = turns.to_vec();
    let mut p = p.clone();
    let p = &mut p;
    let mut retried_summary = false;
    let mut total = Outcome::default();
    let mut raw_all: Vec<Value> = vec![];
    for round in 0..5 {
        let (path, body, beta) = match ep.kind {
            Kind::Anthropic => {
                let b = anthropic_body(p, &turns);
                let beta = b.get("fallbacks").map(|_| FALLBACK_BETA);
                ("messages", b, beta)
            }
            Kind::OpenAI => ("responses", responses_body(p, &turns), None),
            Kind::Compatible => ("chat/completions", chat_body(p, &turns), None),
        };
        let resp = match request(ep, path, Some(&body), beta).send().await {
            Ok(r) => r,
            Err(e) => return send(Ev::Error(net_error(&e))),
        };
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let text = resp.text().await.unwrap_or_default();
            let err = parse_error(status, &text);
            // OpenAI only gives reasoning summaries to verified organisations: ask again without one.
            if ep.kind == Kind::OpenAI && status == 400 && p.show_thinking && !retried_summary && (err.message.contains("summary") || err.message.contains("verif")) {
                retried_summary = true;
                p.show_thinking = false;
                continue;
            }
            return send(Ev::Error(err));
        }
        let mut parser = match ep.kind {
            Kind::Anthropic => Parser::A(AnthropicStream::new()),
            Kind::OpenAI => Parser::R(ResponsesStream::new()),
            Kind::Compatible => Parser::C(ChatStream::new()),
        };
        let mut sse = sse::Parser::new();
        let mut bytes = resp.bytes_stream();
        let mut failed = false;
        // An answer that isn't a stream of events (an HTML page, a JSON object, nothing) is an error,
        // not an empty answer.
        let mut events = 0usize;
        while let Some(chunk) = bytes.next().await {
            let chunk = match chunk {
                Ok(c) => c,
                Err(e) => {
                    send(Ev::Error(net_error(&e)));
                    return;
                }
            };
            for e in sse.feed(&chunk) {
                events += 1;
                for ev in parser.event(&e) {
                    if matches!(ev, Ev::Error(_)) {
                        failed = true;
                    }
                    send(ev);
                }
            }
            if failed {
                return;
            }
        }
        for e in sse.finish() {
            events += 1;
            for ev in parser.event(&e) {
                if matches!(ev, Ev::Error(_)) {
                    failed = true;
                }
                send(ev);
            }
        }
        if failed {
            return;
        }
        if events == 0 {
            return send(Ev::Error(ApiError::new(status, "bad_response", "")));
        }
        let out = parser.finish();
        total.usage.add(&out.usage);
        total.model = out.model.clone();
        total.stop = out.stop.clone();
        if let Some(Value::Array(blocks)) = &out.raw {
            raw_all.extend(blocks.iter().cloned());
        }
        if out.stop == "pause_turn" && ep.kind == Kind::Anthropic && round < 4 {
            turns.push(Turn { role: Role::Assistant, text: String::new(), files: vec![], raw: out.raw.clone() });
            continue;
        }
        break;
    }
    if ep.kind == Kind::Anthropic {
        total.raw = Some(Value::Array(raw_all));
    }
    send(Ev::Done(total));
}

/// The provider's models (GET /models), newest first as the provider lists them.
pub async fn list_models(ep: &Endpoint) -> Result<Vec<(String, String)>, ApiError> {
    let path = match ep.kind {
        Kind::Anthropic => "models?limit=100",
        _ => "models",
    };
    let resp = request(ep, path, None, None).send().await.map_err(|e| net_error(&e))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| net_error(&e))?;
    if !(200..300).contains(&status) {
        return Err(parse_error(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|_| ApiError::new(status, "invalid_response", "Not a model list"))?;
    let list = v["data"].as_array().or(v["models"].as_array()).cloned().unwrap_or_default();
    Ok(list
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str().or(m["name"].as_str())?.to_string();
            let name = m["display_name"].as_str().map(str::to_string).unwrap_or_else(|| models::display_name(&id));
            Some((id, name))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server that answers 200 with something that isn't a stream: an error, not an empty answer.
    #[test]
    fn not_a_stream_is_an_error() {
        use std::io::{Read, Write};
        for body in ["<html><body>Bad gateway</body></html>", "{\"data\": [1, 2", ""] {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = l.local_addr().unwrap().port();
            let b = body.to_string();
            std::thread::spawn(move || {
                if let Ok((mut c, _)) = l.accept() {
                    let mut buf = [0u8; 65536];
                    let _ = c.read(&mut buf);
                    let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b.len(), b);
                }
            });
            let ep = Endpoint { kind: Kind::Anthropic, base_url: format!("http://127.0.0.1:{port}"), key: Some("k".into()) };
            let p = Params { model: "m".into(), max_tokens: 10, ..Default::default() };
            let turns = vec![Turn { role: Role::User, text: "hi".into(), files: vec![], raw: None }];
            let got = std::sync::Mutex::new(vec![]);
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(stream(&ep, &p, &turns, &|e| got.lock().unwrap().push(e)));
            let got = got.into_inner().unwrap();
            assert!(matches!(got.last(), Some(Ev::Error(e)) if e.kind == "bad_response"), "{body:?}: {got:?}");
        }
    }

    /// The key goes to the server of the address only: an answer that points to another one is an
    /// error, one that points to another page of the same server is followed.
    #[test]
    fn a_redirect_never_takes_the_key_elsewhere() {
        use std::io::{Read, Write};
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        other.set_nonblocking(true).unwrap();
        let elsewhere = format!("http://127.0.0.1:{}/v1/models", other.local_addr().unwrap().port());
        for (to, fine) in [(elsewhere.as_str(), false), ("http://example.invalid/v1/models", false), ("/moved", true)] {
            for kind in [Kind::Anthropic, Kind::OpenAI, Kind::Compatible] {
                let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                let port = l.local_addr().unwrap().port();
                let to = to.to_string();
                std::thread::spawn(move || {
                    for c in l.incoming() {
                        let Ok(mut c) = c else { return };
                        let mut buf = [0u8; 65536];
                        let n = c.read(&mut buf).unwrap_or(0);
                        let moved = String::from_utf8_lossy(&buf[..n]).starts_with("GET /moved");
                        let body = r#"{"data":[{"id":"m"}]}"#;
                        let _ = if moved { write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()) } else { write!(c, "HTTP/1.1 307 Temporary Redirect\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n") };
                    }
                });
                let ep = Endpoint { kind, base_url: format!("http://127.0.0.1:{port}"), key: Some("k".into()) };
                let r = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(list_models(&ep));
                if fine {
                    assert_eq!(r.unwrap().len(), 1);
                } else {
                    assert_eq!(r.unwrap_err().status, 307);
                }
            }
        }
        assert!(other.accept().is_err(), "nobody came to the other server");
    }

    fn feed_all<P>(text: &str, mut f: impl FnMut(&sse::Event) -> Vec<Ev>, _p: &P) -> Vec<Ev> {
        let mut sp = sse::Parser::new();
        let mut out = vec![];
        for e in sp.feed(text.as_bytes()).into_iter().chain(sp.finish()) {
            out.extend(f(&e));
        }
        out
    }

    fn text_of(ev: &[Ev]) -> String {
        ev.iter().filter_map(|e| if let Ev::Text(t) = e { Some(t.as_str()) } else { None }).collect()
    }

    pub const CLAUDE: &str = include_str!("../../tests/fixtures/anthropic.sse");
    pub const RESPONSES: &str = include_str!("../../tests/fixtures/responses.sse");
    pub const CHAT: &str = include_str!("../../tests/fixtures/chat.sse");

    #[test]
    fn claude_stream() {
        let mut p = AnthropicStream::new();
        let ev = feed_all(CLAUDE, |e| p.event(e), &());
        assert_eq!(text_of(&ev), "Hello **world**.\n\nSee the source.");
        assert!(ev.contains(&Ev::Thinking("Let me think".into())));
        assert!(ev.contains(&Ev::Searching("rust gtk".into())));
        assert!(ev.iter().any(|e| matches!(e, Ev::Sources(s) if s[0].url == "https://example.org/a")));
        let o = p.finish();
        assert_eq!(o.stop, "end_turn");
        assert_eq!(o.usage.input, 25);
        assert_eq!(o.usage.cache_read, 100);
        assert_eq!(o.usage.output, 42);
        assert_eq!(o.usage.searches, 1);
        let raw = o.raw.unwrap();
        assert_eq!(raw[0]["type"], "thinking");
        assert_eq!(raw[0]["thinking"], "Let me think");
        assert_eq!(raw[0]["signature"], "sig123");
        assert_eq!(raw[1]["input"]["query"], "rust gtk");
        assert_eq!(raw[3]["text"], "Hello **world**.\n\nSee the source.");
        assert_eq!(raw[3]["citations"][0]["url"], "https://example.org/a");
    }

    #[test]
    fn responses_stream() {
        let mut p = ResponsesStream::new();
        let ev = feed_all(RESPONSES, |e| p.event(e), &());
        assert_eq!(text_of(&ev), "Bonjour le monde");
        assert!(ev.contains(&Ev::Thinking("Thinking about it".into())));
        let o = p.finish();
        assert_eq!(o.usage.input, 10);
        assert_eq!(o.usage.cache_read, 2);
        assert_eq!(o.usage.output, 7);
        assert_eq!(o.usage.reasoning, 3);
        assert_eq!(o.stop, "end_turn");
    }

    #[test]
    fn chat_stream() {
        let mut p = ChatStream::new();
        let ev = feed_all(CHAT, |e| p.event(e), &());
        assert_eq!(text_of(&ev), "Hi there!");
        assert!(ev.contains(&Ev::Thinking("hmm".into())));
        let o = p.finish();
        assert_eq!(o.usage.input, 9);
        assert_eq!(o.usage.output, 4);
        assert_eq!(o.stop, "max_tokens");
    }

    #[test]
    fn claude_errors() {
        let mut p = AnthropicStream::new();
        let ev = p.event(&sse::Event { event: "error".into(), data: r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#.into() });
        assert_eq!(ev, vec![Ev::Error(ApiError::new(0, "overloaded_error", "Overloaded"))]);
        let e = parse_error(401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#);
        assert_eq!((e.status, e.kind.as_str()), (401, "authentication_error"));
    }

    fn turns() -> Vec<Turn> {
        vec![
            Turn { role: Role::User, text: "What's in it?".into(), files: vec![File { name: "a.png".into(), mime: "image/png".into(), kind: AttachKind::Image, data: vec![1, 2, 3] }, File { name: "d.pdf".into(), mime: "application/pdf".into(), kind: AttachKind::Pdf, data: vec![4] }], raw: None },
            Turn { role: Role::Assistant, text: "A cat".into(), files: vec![], raw: Some(json!([{"type": "thinking", "thinking": "x", "signature": "s"}, {"type": "text", "text": "A cat"}])) },
            Turn { role: Role::User, text: "Thanks".into(), files: vec![], raw: None },
        ]
    }

    #[test]
    fn claude_body() {
        let p = Params { model: "claude-opus-5-5".into(), system: "Be brief".into(), max_tokens: 64000, effort: "high".into(), show_thinking: true, web_search: true, caching: true, fallbacks: true, temperature: Some(0.5), ..Default::default() };
        let b = anthropic_body(&p, &turns());
        assert_eq!(b["thinking"], json!({"type": "adaptive", "display": "summarized"}));
        assert_eq!(b["output_config"]["effort"], "high");
        assert!(b.get("temperature").is_none());
        assert_eq!(b["system"][0]["text"], "Be brief");
        assert_eq!(b["messages"][0]["content"][0]["type"], "image");
        assert_eq!(b["messages"][0]["content"][0]["source"]["data"], "AQID");
        assert_eq!(b["messages"][0]["content"][1]["type"], "document");
        assert_eq!(b["messages"][0]["content"][2]["text"], "What's in it?");
        assert_eq!(b["messages"][1]["content"][0]["signature"], "s");
        assert_eq!(b["tools"][0]["type"], "web_search_20260318");
        assert_eq!(b["cache_control"]["type"], "ephemeral");
        assert_eq!(b["fallbacks"], "default");
        // Older models: a budget instead.
        let p = Params { model: "claude-haiku-4-5".into(), max_tokens: 8000, thinking_budget: 2048, ..Default::default() };
        let b = anthropic_body(&p, &turns());
        assert_eq!(b["thinking"]["budget_tokens"], 2048);
        assert!(b.get("fallbacks").is_none());
    }

    #[test]
    fn fallback_cleanup() {
        let raw = json!([{"type": "thinking", "thinking": "a"}, {"type": "text", "text": "par"}, {"type": "fallback"}, {"type": "thinking", "thinking": "b"}, {"type": "text", "text": "tial"}]);
        let c = clean_raw(&raw);
        assert_eq!(c.iter().map(|b| b["type"].as_str().unwrap()).collect::<Vec<_>>(), ["text", "fallback", "thinking", "text"]);
    }

    #[test]
    fn openai_bodies() {
        let p = Params { model: "gpt-6.2-sol".into(), system: "Sys".into(), max_tokens: 1000, effort: "low".into(), show_thinking: true, web_search: true, ..Default::default() };
        let b = responses_body(&p, &turns());
        assert_eq!(b["instructions"], "Sys");
        assert_eq!(b["input"][0]["content"][0]["type"], "input_image");
        assert!(b["input"][0]["content"][0]["image_url"].as_str().unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(b["input"][0]["content"][1]["type"], "input_file");
        assert_eq!(b["input"][1]["content"][0]["type"], "output_text");
        assert_eq!(b["reasoning"], json!({"effort": "low", "summary": "auto"}));
        assert_eq!(b["store"], false);
        let p = Params { model: "llama3.2".into(), max_tokens: 500, temperature: Some(0.2), ..Default::default() };
        let b = chat_body(&p, &turns());
        assert_eq!(b["messages"][0]["content"][0]["type"], "image_url");
        assert_eq!(b["messages"][1], json!({"role": "assistant", "content": "A cat"}));
        assert_eq!(b["messages"][2], json!({"role": "user", "content": "Thanks"}));
        assert_eq!(b["temperature"], 0.2);
        assert!(b.get("reasoning_effort").is_none());
    }
}
