// SPDX-License-Identifier: GPL-3.0-only
//! The Chats tab: search, pinned chats first, then by day (Today, Yesterday, This week, Older).
//! A chat's ⋮ menu renames, pins, moves it to a project, exports or deletes it.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use askcore::chat::Conversation;
#[cfg(feature = "testhooks")]
use askcore::chat::{Node, Role, Usage};

use crate::data::{providers, store};
use crate::i18n::t;
use crate::ui::widgets;
use crate::ui::window::Window;

thread_local! {
    static SEARCH: RefCell<Option<gtk::SearchEntry>> = const { RefCell::new(None) };
}

pub fn set_search(text: &str) {
    SEARCH.with(|s| {
        if let Some(e) = s.borrow().as_ref() {
            e.set_text(text);
        }
    });
}

fn day_start(now: i64) -> i64 {
    let d = gtk::glib::DateTime::now_local().ok();
    match d {
        Some(d) => now - (d.hour() as i64 * 3600 + d.minute() as i64 * 60 + d.second() as i64),
        None => now - now % 86400,
    }
}

pub fn when(ts: i64) -> String {
    let Ok(d) = gtk::glib::DateTime::from_unix_local(ts) else { return String::new() };
    let today = day_start(store::now());
    if ts >= today {
        d.format("%H:%M").map(|s| s.to_string()).unwrap_or_default()
    } else if ts >= today - 6 * 86400 {
        crate::i18n::format_date(&d, "%a")
    } else {
        crate::i18n::format_date(&d, "%e %b").trim().to_string()
    }
}

fn section(ts: i64) -> &'static str {
    let today = day_start(store::now());
    if ts >= today {
        t("Today")
    } else if ts >= today - 86400 {
        t("Yesterday")
    } else if ts >= today - 7 * 86400 {
        t("Previous 7 days")
    } else if ts >= today - 30 * 86400 {
        t("Previous 30 days")
    } else {
        t("Older")
    }
}

/// The ⋮ menu of a chat in a list.
pub fn chat_menu(win: &Window, c: &Conversation) -> gtk::MenuButton {
    let id = c.id.clone();
    let mut items: Vec<(String, bool, Rc<dyn Fn()>)> = vec![];
    let (w, i) = (win.clone(), id.clone());
    items.push((t("Rename").into(), false, Rc::new(move || {
        let cur = store::chat(&i).map(|c| if c.title.is_empty() { c.guess_title() } else { c.title }).unwrap_or_default();
        let i2 = i.clone();
        widgets::prompt(&w, t("Rename chat"), None, &cur, t("Title"), t("Rename"), gtk::InputPurpose::FreeForm, move |s| {
            let s = s.trim().to_string();
            if !s.is_empty() {
                store::update(&i2, |c| {
                    c.title = s;
                    c.titled = true;
                });
            }
        });
    })));
    let (w, i, pinned) = (win.clone(), id.clone(), c.pinned);
    items.push((if pinned { t("Unpin") } else { t("Pin") }.into(), false, Rc::new(move || {
        if store::update(&i, |c| c.pinned = !pinned) {
            w.toast(if pinned { t("Unpinned") } else { t("Pinned") });
        }
    })));
    let (w, i, cur) = (win.clone(), id.clone(), c.project.clone());
    items.push((t("Move to project…").into(), false, Rc::new(move || {
        let i2 = i.clone();
        crate::ui::chat::choose_project(&w, &cur, move |p| {
            store::update(&i2, |c| c.project = p);
        });
    })));
    let (w, i) = (win.clone(), id.clone());
    items.push((t("Export as Markdown…").into(), false, Rc::new(move || {
        if let Some(c) = store::chat(&i) {
            crate::ui::chat::export_markdown(&w, &c);
        }
    })));
    let (w, i) = (win.clone(), id.clone());
    items.push((t("Delete").into(), true, Rc::new(move || {
        let (i2, w2) = (i.clone(), w.clone());
        widgets::confirm(&w, t("Delete this chat?"), Some(t("It's removed from this phone with its attachments. This can't be undone.")), t("Delete"), true, move || {
            crate::ui::chat::stop(&i2);
            w2.toast(if store::delete(&i2) { t("Deleted") } else { t("Not everything could be deleted. Try again.") });
        });
    })));
    widgets::menu_button(items)
}

/// One chat in a list: title, the last message, model and time.
pub fn chat_row(win: &Window, c: &Conversation, show_project: bool) -> gtk::Widget {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    row.add_css_class("chat-row");
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 3);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if c.pinned {
        top.append(&gtk::Image::builder().icon_name("view-pin-symbolic").pixel_size(14).css_classes(["accent-icon"]).build());
    }
    if crate::ui::chat::generating(&c.id).is_some() {
        let s = adw::Spinner::new();
        s.set_size_request(14, 14);
        top.append(&s);
    }
    let title = c.shown_title();
    top.append(&gtk::Label::builder().label(if title.is_empty() { t("New chat").to_string() } else { title }).xalign(0.0).hexpand(true).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(if widgets::large_text() { 3 } else { 2 }).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["chat-title"]).build());
    top.append(&gtk::Label::builder().label(when(c.updated)).css_classes(["caption", "dim-label", "numeric"]).build());
    inner.append(&top);
    let snippet = c.snippet();
    if !snippet.is_empty() {
        inner.append(&gtk::Label::builder().label(&snippet).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).lines(2).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["chat-snippet"]).build());
    }
    let mut meta = providers::short_model(&c.model);
    if show_project {
        if let Some(p) = store::project(&c.project) {
            meta = format!("{meta} · {}", p.name);
        }
    }
    inner.append(&gtk::Label::builder().label(meta).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["caption", "accent-text"]).build());
    let id = c.id.clone();
    let w = win.clone();
    let btn = widgets::row_button(&inner, move || crate::ui::chat::open(&w, &id));
    row.append(&btn);
    let m = chat_menu(win, c);
    m.set_valign(gtk::Align::Center);
    row.append(&m);
    row.upcast()
}

pub fn tab(win: &Window) -> gtk::Widget {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&crate::ui::home::top_row(win, &[]));
    outer.append(&widgets::tab_title(win, t("Chats")));
    let search = gtk::SearchEntry::builder().placeholder_text(t("Search chats")).margin_start(20).margin_end(20).margin_bottom(8).build();
    crate::ui::hint::fits(&search);
    SEARCH.with(|s| s.replace(Some(search.clone())));
    outer.append(&search);
    let body = widgets::column();
    body.set_margin_bottom(widgets::BOTTOM_CLEARANCE + 60);
    outer.append(&widgets::scroll(&body));
    let fill = {
        let (w, body, search) = (win.clone(), body.clone(), search.clone());
        move || {
            widgets::clear(&body);
            if !store::available() {
                let b = gtk::Button::builder().label(t("Try again")).halign(gtk::Align::Center).css_classes(["pill", "suggested-action"]).build();
                b.connect_clicked(|_| crate::data::keys::try_now());
                body.append(&widgets::empty("dialog-password-symbolic", t("Your chats can't be opened now"), Some(t("This phone's keyring isn't answering, and it keeps the key to your chats. Nothing is lost: they come back by themselves when the keyring answers."))));
                body.append(&b);
                return;
            }
            let q = search.text().to_string();
            let list: Vec<Conversation> = store::chats().into_iter().filter(|c| q.trim().is_empty() || c.matches(q.trim())).collect();
            if list.is_empty() {
                if q.trim().is_empty() {
                    let ready = providers::all().iter().any(|p| providers::ready(&p.id) && p.kind != askcore::models::Kind::Compatible) || !crate::data::prefs::load().endpoints.is_empty();
                    if ready {
                        body.append(&widgets::empty("askctrl-chat-symbolic", t("No chats yet"), Some(t("Start one with New chat. Your chats stay on this phone, encrypted."))));
                    } else {
                        let w2 = w.clone();
                        body.append(&widgets::empty_with_button("dialog-password-symbolic", t("Add an API key to start"), Some(t("AskCtrl talks to Claude (Anthropic) and OpenAI with your own API keys, billed by them per use (separate from a Claude or ChatGPT subscription), or to your own OpenAI-compatible server such as Ollama.")), t("Add a provider"), move || crate::ui::providers::open(&w2)));
                    }
                } else {
                    body.append(&widgets::empty("edit-find-symbolic", t("No chats found"), None));
                }
                return;
            }
            let mut last = String::new();
            let mut group: Option<gtk::Box> = None;
            for c in &list {
                let sec = if c.pinned { t("Pinned").to_string() } else { section(c.updated).to_string() };
                if sec != last || group.is_none() {
                    last = sec.clone();
                    body.append(&{
                        let l = widgets::label(&sec);
                        l.add_css_class("group-title");
                        l
                    });
                    let g = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    g.add_css_class("ctrl-card");
                    g.add_css_class("group-body");
                    g.add_css_class("chat-list");
                    body.append(&g);
                    group = Some(g);
                }
                if let Some(g) = &group {
                    if g.first_child().is_some() {
                        g.append(&gtk::Box::builder().css_classes(["divider", "inset"]).build());
                    }
                    g.append(&chat_row(&w, c, true));
                }
            }
            if !q.trim().is_empty() {
                body.prepend(&gtk::Label::builder().label(crate::i18n::p("{n} chat", "{n} chats", list.len() as i64, &[])).xalign(0.0).css_classes(["caption", "dim-label"]).margin_start(24).margin_top(4).build());
            }
        }
    };
    let fill: Rc<dyn Fn()> = Rc::new(fill);
    fill();
    {
        let fill = fill.clone();
        search.connect_search_changed(move |_| fill());
    }
    {
        // "Add an API key to start" goes once there is one.
        let fill = fill.clone();
        body.connect_map(move |_| {
            if store::chats().is_empty() {
                fill();
            }
        });
    }
    {
        let fill = fill.clone();
        let pending = Rc::new(std::cell::Cell::new(false));
        store::watch(&body, move |_| {
            if pending.replace(true) {
                return;
            }
            let (fill, pending) = (fill.clone(), pending.clone());
            gtk::glib::idle_add_local_once(move || {
                pending.set(false);
                widgets::after_menu(&fill);
            });
        });
    }
    {
        // "Today" turns into "Yesterday".
        let fill = fill.clone();
        widgets::every(&body, 600, move || widgets::after_menu(&fill));
    }
    outer.upcast()
}

/// Synthetic chats and a project for screenshots (test instances only).
#[cfg(feature = "testhooks")]
pub fn demo(win: &Window) {
    if !crate::is_test() {
        return;
    }
    let now = store::now();
    let pr = store::Project { id: "demo-project".into(), name: "Garden plans".into(), instructions: "You help plan a small vegetable garden in a temperate climate. Keep answers short and practical.".into(), created: now, ..Default::default() };
    store::save_project(&pr);
    let mk = |id: &str, title: &str, q: &str, a: &str, model: &str, provider: &str, project: &str, ago: i64, pinned: bool| {
        let mut c = Conversation { id: id.into(), title: title.into(), created: now - ago, updated: now - ago, provider: provider.into(), model: model.into(), project: project.into(), pinned, ..Default::default() };
        let u = c.push(Node { role: Role::User, text: q.into(), created: now - ago, ..Default::default() }, None);
        c.push(Node { role: Role::Assistant, text: a.into(), provider: provider.into(), model: model.into(), stop: "end_turn".into(), usage: Some(Usage { input: 1200, output: 340, cost: 0.0116, ..Default::default() }), created: now - ago, ..Default::default() }, Some(u));
        store::save(&c);
    };
    mk("demo-1", "Sourdough starter schedule", "How often should I feed a sourdough starter kept in the fridge?", "Once a week is enough for a starter kept in the fridge:\n\n1. Take it out and discard all but **50 g**.\n2. Feed it 50 g flour and 50 g water.\n3. Leave it at room temperature for 2–3 hours, then put it back.\n\nBefore baking, give it **two feeds** at room temperature so it's lively again.", "claude-opus-5-5", "anthropic", "", 3600, true);
    mk("demo-2", "Rust lifetimes explained", "Explain lifetimes in Rust with a short example.", "A lifetime tells the compiler how long a reference is valid.\n\n```rust\nfn longest<'a>(a: &'a str, b: &'a str) -> &'a str {\n    if a.len() > b.len() { a } else { b }\n}\n```\n\nThe result lives as long as the **shorter** of the two inputs.", "claude-sonnet-5-5", "anthropic", "", 7200, false);
    mk("demo-3", "Tomatoes and basil", "When can I plant tomatoes outside?", "After the last frost, when nights stay above **10 °C** — in most of Western Europe that's mid-May.", "gpt-6.2-sol", "openai", "demo-project", 90000, false);
    mk("demo-4", "Compound interest", "What is the formula for compound interest?", "$$A = P\\left(1 + \\frac{r}{n}\\right)^{nt}$$\n\n| Symbol | Meaning |\n|---|---|\n| P | principal |\n| r | yearly rate |\n| n | times per year |\n| t | years |", "claude-haiku-5-5", "anthropic", "", 400000, false);
    mk("demo-5", "Train or plane", "Compare the train and the plane from Brussels to Berlin.", "| | Train | Plane |\n|---|---|---|\n| Door to door | about 8 hours with one change in Cologne or Frankfurt | about 4 hours including the trip to the airport and security |\n| Price | €40–120 | €60–200 |\n| CO₂ | low | high |", "claude-sonnet-5-5", "anthropic", "", 500000, false);
    win.toast("Demo chats added");
}
