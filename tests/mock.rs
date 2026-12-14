// SPDX-License-Identifier: GPL-3.0-only
//! The whole request/stream path against the local mock server (scripts/mock-server.py), for all
//! three APIs: answers, thinking, web search with pause_turn, errors, attachments, model lists.

use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

use askcore::api::{self, Endpoint, Ev, File, Params, Turn};
use askcore::chat::{AttachKind, Role};
use askcore::models::Kind;

struct Mock(Child, String);

impl Drop for Mock {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = std::fs::remove_file(&self.1);
    }
}

fn mock(port: u16) -> Mock {
    let log = std::env::temp_dir().join(format!("askctrl-mock-{port}.jsonl"));
    let _ = std::fs::remove_file(&log);
    let child = Command::new("python3")
        .args(["-I", concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/mock-server.py"), "--port", &port.to_string(), "--delay", "0", "--log", log.to_str().unwrap()])
        .spawn()
        .expect("python3");
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Mock(child, log.to_string_lossy().into())
}

fn run(ep: &Endpoint, p: &Params, turns: &[Turn]) -> Vec<Ev> {
    let out = Arc::new(Mutex::new(vec![]));
    let o2 = out.clone();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(api::stream(ep, p, turns, &move |e| o2.lock().unwrap().push(e)));
    let v = out.lock().unwrap().clone();
    v
}

fn text(ev: &[Ev]) -> String {
    ev.iter().filter_map(|e| if let Ev::Text(t) = e { Some(t.clone()) } else { None }).collect()
}

fn user(t: &str) -> Turn {
    Turn { role: Role::User, text: t.into(), files: vec![], raw: None }
}

fn done(ev: &[Ev]) -> api::Outcome {
    match ev.last() {
        Some(Ev::Done(o)) => o.clone(),
        other => panic!("no Done: {other:?}"),
    }
}

#[test]
fn all_providers_against_the_mock() {
    let port = 18771;
    let m = mock(port);
    let claude = Endpoint { kind: Kind::Anthropic, base_url: format!("http://127.0.0.1:{port}"), key: Some("sk-test".into()) };
    let p = Params { model: "claude-opus-5-5".into(), max_tokens: 4000, show_thinking: true, caching: true, fallbacks: true, effort: "high".into(), ..Default::default() };

    // A plain answer with thinking and an image.
    let mut t = user("Hello there");
    t.files.push(File { name: "a.png".into(), mime: "image/png".into(), kind: AttachKind::Image, data: vec![0x89, 0x50] });
    let ev = run(&claude, &p, &[t]);
    assert!(text(&ev).contains("You said: “Hello there”. I got 1 attachment."), "{ev:?}");
    assert!(ev.iter().any(|e| matches!(e, Ev::Thinking(_))));
    let o = done(&ev);
    assert_eq!(o.stop, "end_turn");
    assert_eq!(o.usage.input, 30);
    assert_eq!(o.usage.cache_write, 40);
    let raw = o.raw.unwrap();
    assert_eq!(raw[0]["signature"], "mocksig");

    // Web search: pause_turn, continued by itself, then the answer with a citation.
    let p2 = Params { web_search: true, ..p.clone() };
    let ev = run(&claude, &p2, &[user("search for it")]);
    assert!(ev.contains(&Ev::Searching("askctrl mock".into())));
    assert!(ev.iter().any(|e| matches!(e, Ev::Sources(s) if s[0].url == "https://example.com/")));
    let o = done(&ev);
    assert_eq!(o.usage.searches, 1);
    assert!(o.raw.unwrap().as_array().unwrap().iter().any(|b| b["type"] == "web_search_tool_result"));

    // Errors: HTTP and mid-stream.
    let ev = run(&claude, &p, &[user("fail 401")]);
    assert!(matches!(ev.last(), Some(Ev::Error(e)) if e.status == 401 && e.kind == "authentication_error"));
    let ev = run(&claude, &p, &[user("overload please")]);
    assert!(matches!(ev.last(), Some(Ev::Error(e)) if e.kind == "overloaded_error"));

    // OpenAI Responses.
    let openai = Endpoint { kind: Kind::OpenAI, base_url: format!("http://127.0.0.1:{port}/v1"), key: Some("sk-test".into()) };
    let p = Params { model: "gpt-6.2-sol".into(), max_tokens: 4000, show_thinking: true, web_search: true, ..Default::default() };
    let mut t = user("search the web");
    t.files.push(File { name: "d.pdf".into(), mime: "application/pdf".into(), kind: AttachKind::Pdf, data: b"%PDF-1.4".to_vec() });
    let ev = run(&openai, &p, &[t]);
    assert!(text(&ev).contains("I got 1 attachment"));
    assert!(ev.contains(&Ev::Thinking("**Planning** ".into())));
    assert!(ev.contains(&Ev::Searching("askctrl mock".into())));
    let o = done(&ev);
    assert_eq!((o.usage.input, o.usage.cache_read, o.usage.searches), (40, 10, 1));
    // An unverified organisation gets no reasoning summary: asked again without one.
    let ev = run(&openai, &p, &[user("unverified")]);
    assert!(text(&ev).contains("unverified"), "{ev:?}");
    assert!(!ev.iter().any(|e| matches!(e, Ev::Thinking(_))));
    let ev = run(&openai, &p, &[user("fail 429")]);
    assert!(matches!(ev.last(), Some(Ev::Error(e)) if e.status == 429));

    // An OpenAI-compatible server (no key).
    let local = Endpoint { kind: Kind::Compatible, base_url: format!("http://127.0.0.1:{port}/v1/"), key: None };
    let p = Params { model: "llama3.2".into(), max_tokens: 500, temperature: Some(0.7), ..Default::default() };
    let ev = run(&local, &p, &[user("hi"), Turn { role: Role::Assistant, text: "hello".into(), files: vec![], raw: None }, user("again")]);
    assert!(text(&ev).contains("You said: “again”"));
    assert_eq!(done(&ev).usage.input, 40);
    let ev = run(&local, &p, &[user("overload")]);
    assert!(matches!(ev.last(), Some(Ev::Error(_))));

    // Model lists.
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let list = rt.block_on(api::list_models(&claude)).unwrap();
    assert_eq!(list[0], ("claude-opus-5-5".to_string(), "Claude Opus 5.5".to_string()));
    let list = rt.block_on(api::list_models(&local)).unwrap();
    assert!(list.iter().any(|(id, _)| id == "llama3.2"));

    // What was sent: headers and bodies.
    let log = std::fs::read_to_string(&m.1).unwrap();
    let first: serde_json::Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
    assert_eq!(first["key"], "present");
    assert_eq!(first["anthropic-version"], "2026-10-21");
    assert_eq!(first["anthropic-beta"], "server-side-fallback-2026-07-01");
    assert_eq!(first["body"]["messages"][0]["content"][0]["type"], "image");
    assert_eq!(first["body"]["output_config"]["effort"], "high");
    // The pause_turn continuation sent the paused content back as an assistant turn.
    let cont: serde_json::Value = serde_json::from_str(log.lines().nth(2).unwrap()).unwrap();
    assert_eq!(cont["body"]["messages"][1]["role"], "assistant");
    assert!(!log.contains("sk-test"), "the key must never be written anywhere");
    drop(m);
}
