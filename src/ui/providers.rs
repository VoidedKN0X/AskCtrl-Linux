// SPDX-License-Identifier: GPL-3.0-only
//! Providers: your Anthropic and OpenAI API keys (kept in the keyring, never shown again in full),
//! and the OpenAI-compatible servers you add (Ollama, OpenRouter, llama.cpp, vLLM, LM Studio…).

use adw::prelude::*;
use askcore::api;
use askcore::models::Kind;

use crate::data::prefs::{self, CustomEndpoint};
use crate::data::{keys, providers};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

const ANTHROPIC_KEYS: &str = "https://console.anthropic.com/settings/keys";
const OPENAI_KEYS: &str = "https://platform.openai.com/api-keys";

fn status(id: &str, kind: Kind) -> String {
    match (kind, keys::has_secret(id)) {
        (Kind::Compatible, true) => t("With an API key").into(),
        (Kind::Compatible, false) => t("No API key").into(),
        (_, true) => t("Key saved").into(),
        (_, false) => t("No key yet").into(),
    }
}

pub fn open(win: &Window) {
    let body = widgets::column();
    let (page, _) = widgets::page(t("Providers"), &widgets::scroll(&body));
    let fill = {
        let (w, body) = (win.clone(), body.clone());
        move || {
            widgets::clear(&body);
            let intro = widgets::text(t("AskCtrl uses the providers' APIs with your own keys. API use is billed by the provider per token, separately from a Claude Pro/Max or ChatGPT Plus subscription."), &["dim-label"]);
            intro.set_margin_start(20);
            intro.set_margin_end(20);
            intro.set_margin_bottom(6);
            body.append(&intro);
            let g = Group::new(Some(t("API keys"))).with_footer(t("Keys are kept in the phone's keyring (gnome-keyring), never in a file, and only sent to their own provider."));
            for (id, name, icon) in [(providers::ANTHROPIC, "Anthropic (Claude)", "askctrl-sparkle-symbolic"), (providers::OPENAI, "OpenAI", "askctrl-sparkle-symbolic")] {
                let w2 = w.clone();
                g.add(&widgets::nav_row(name, Some(&status(id, Kind::Anthropic)), Some(icon), move || open_provider(&w2, id)));
            }
            body.append(&g.root);
            let g = Group::new(Some(t("Your servers"))).with_footer(t("Any server that speaks OpenAI's Chat Completions API: Ollama (http://127.0.0.1:11434/v1), llama.cpp, vLLM, LM Studio, or a service such as OpenRouter."));
            for e in prefs::load().endpoints {
                let (w2, id) = (w.clone(), e.id.clone());
                g.add(&widgets::nav_row(&e.name, Some(&format!("{} · {}", e.base_url, status(&e.id, Kind::Compatible))), Some("network-server-symbolic"), move || open_provider(&w2, &id)));
            }
            let w2 = w.clone();
            g.add(&widgets::button_row(t("Add a server"), None, Some("list-add-symbolic"), move || add_server(&w2)));
            body.append(&g.root);
            let g = Group::new(None);
            let w2 = w.clone();
            g.add(&widgets::button_row(t("Get the model lists from the providers"), None, Some("view-refresh-symbolic"), move || refresh_lists(&w2)));
            body.append(&g.root);
        }
    };
    fill();
    page.connect_showing(move |_| fill());
    win.push(&page);
}

fn add_server(win: &Window) {
    let w = win.clone();
    widgets::prompt(win, t("Add a server"), Some(t("Its address, with /v1 at the end")), "http://127.0.0.1:11434/v1", "https://…/v1", t("Add"), gtk::InputPurpose::Url, move |url| {
        let url = url.trim().trim_end_matches('/').to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            w.toast(t("The address must start with http:// or https://"));
            return;
        }
        let host = url.split("://").nth(1).unwrap_or(&url).split('/').next().unwrap_or("").to_string();
        let name = if host.contains("11434") { "Ollama".to_string() } else if host.contains("openrouter") { "OpenRouter".to_string() } else { host };
        let id = format!("ep-{}", askcore::chat::new_id());
        prefs::update(|p| p.endpoints.push(CustomEndpoint { id: id.clone(), name, base_url: url.clone(), models: vec![] }));
        open_provider(&w, &id);
    });
}

/// Fetches every ready provider's model list (GET /models) and keeps it for the pickers.
pub fn refresh_lists(win: &Window) {
    let w = win.clone();
    w.toast(t("Getting the model lists…"));
    rt::spawn_local(async move {
        let mut ok = 0;
        let mut failed: Vec<String> = vec![];
        for p in providers::all() {
            if !providers::ready(&p.id) {
                continue;
            }
            let id = p.id.clone();
            let r = rt::run(async move {
                let Some(ep) = tokio::task::spawn_blocking(move || providers::endpoint(&id)).await.unwrap_or(Ok(None)).ok().flatten() else { return Err(String::new()) };
                api::list_models(&ep).await.map_err(|e| e.message)
            })
            .await;
            match r {
                Ok(list) if !list.is_empty() => {
                    ok += 1;
                    prefs::update(|x| {
                        x.model_lists.insert(p.id.clone(), list);
                    });
                }
                _ => failed.push(p.name.clone()),
            }
        }
        if failed.is_empty() {
            w.toast(&crate::i18n::p("Updated {n} model list", "Updated {n} model lists", ok, &[]));
        } else {
            w.toast(&f("Couldn't get the models of {names}", &[("names", &failed.join(", "))]));
        }
    });
}

pub fn open_provider(win: &Window, id: &str) {
    let Some(prov) = providers::get(id) else { return };
    let body = widgets::column();
    let (page, _) = widgets::page(&prov.name, &widgets::scroll(&body));
    let builtin = prov.kind != Kind::Compatible;

    // The key.
    let g = Group::new(Some(t("API key")));
    let entry = adw::PasswordEntryRow::builder().title(if keys::has_secret(id) { t("Replace the saved key") } else { t("Paste your API key") }).show_apply_button(true).build();
    entry.add_prefix(&widgets::row_tile("dialog-password-symbolic"));
    g.add(&entry);
    let state = widgets::row(&status(id, prov.kind), None, Some("object-select-symbolic"));
    g.add(&state);
    match prov.kind {
        Kind::Anthropic => g.set_footer(Some(t("Create a key at console.anthropic.com > API keys (it starts with sk-ant-). You pay Anthropic per use; add credit or a card there first."))),
        Kind::OpenAI => g.set_footer(Some(t("Create a key at platform.openai.com > API keys (it starts with sk-). You pay OpenAI per use; add credit there first."))),
        Kind::Compatible => g.set_footer(Some(t("Only if the server asks for one (OpenRouter does, a local Ollama doesn't)."))),
    }
    let remove_row: std::rc::Rc<std::cell::RefCell<Option<adw::ActionRow>>> = Default::default();
    {
        let (w, id, state, entry2, remove_row) = (win.clone(), id.to_string(), state.clone(), entry.clone(), remove_row.clone());
        entry.connect_apply(move |e| {
            let key = e.text().trim().to_string();
            // The field is emptied after saving but keeps its tick: tapping that must not take the
            // saved key away.
            if key.is_empty() {
                return;
            }
            e.set_text("");
            let (w, id, state, entry2, remove_row) = (w.clone(), id.clone(), state.clone(), entry2.clone(), remove_row.clone());
            rt::spawn_local(async move {
                let id2 = id.clone();
                let ok = rt::run(async move { tokio::task::spawn_blocking(move || keys::set_secret(&id2, &key)).await.unwrap_or(false) }).await;
                if ok {
                    w.toast(t("Saved in the keyring"));
                    state.set_title(&status(&id, providers::kind(&id)));
                    entry2.set_title(t("Replace the saved key"));
                    if let Some(r) = remove_row.borrow().as_ref() {
                        r.set_visible(true);
                    }
                } else {
                    w.toast(t("Couldn't save the key: the keyring isn't available"));
                }
            });
        });
    }
    if builtin {
        let (w, url) = (win.clone(), if prov.kind == Kind::Anthropic { ANTHROPIC_KEYS } else { OPENAI_KEYS });
        g.add(&widgets::nav_row(t("Get a key"), Some(url.trim_start_matches("https://")), Some("web-browser-symbolic"), move || widgets::open_url(&w, url)));
    }
    let (w, id2) = (win.clone(), id.to_string());
    g.add(&widgets::button_row(t("Test the connection"), Some(t("Asks for the model list, which costs nothing")), Some("network-transmit-receive-symbolic"), move || {
        let (w, id) = (w.clone(), id2.clone());
        w.toast(t("Testing…"));
        rt::spawn_local(async move {
            let id3 = id.clone();
            let r = rt::run(async move {
                let Some(ep) = tokio::task::spawn_blocking(move || providers::endpoint(&id3)).await.unwrap_or(Ok(None)).ok().flatten() else { return Err(None) };
                api::list_models(&ep).await.map_err(Some)
            })
            .await;
            match r {
                Ok(list) => {
                    let n = list.len() as i64;
                    prefs::update(|x| {
                        x.model_lists.insert(id.clone(), list);
                    });
                    w.toast(&crate::i18n::p("It works: {n} model", "It works: {n} models", n, &[]));
                }
                Err(Some(e)) => w.toast(&crate::ui::chat::error_text(&e, "")),
                Err(None) => w.toast(t("Something went wrong.")),
            }
        });
    }));
    let (w, id3) = (win.clone(), id.to_string());
    let after = (state.clone(), entry.clone(), remove_row.clone());
    let row = widgets::button_row(t("Remove the key"), None, Some("user-trash-symbolic"), move || {
        let after = after.clone();
        let (w2, id4) = (w.clone(), id3.clone());
        widgets::confirm(&w, t("Remove this API key?"), Some(t("It's deleted from the keyring. Your chats stay.")), t("Remove"), true, move || {
            let (state, entry, remove_row) = after.clone();
            let id5 = id4.clone();
            let (w3, id6) = (w2.clone(), id4.clone());
            rt::spawn_local(async move {
                let _ = rt::run(async move { tokio::task::spawn_blocking(move || keys::set_secret(&id5, "")).await }).await;
                state.set_title(&status(&id6, providers::kind(&id6)));
                if !keys::has_secret(&id6) {
                    entry.set_title(t("Paste your API key"));
                    if let Some(r) = remove_row.borrow().as_ref() {
                        r.set_visible(false);
                    }
                }
                w3.toast(if keys::has_secret(&id6) { t("Not everything could be deleted. Try again.") } else { t("Removed") });
            });
        });
    });
    // Only when there is a key to remove.
    row.set_visible(keys::has_secret(id));
    g.add(&row);
    remove_row.replace(Some(row));
    body.append(&g.root);

    // Where it is.
    let g = Group::new(Some(t("Server")));
    let url_row = adw::EntryRow::builder().title(t("Address")).text(&prov.base_url).show_apply_button(true).input_purpose(gtk::InputPurpose::Url).build();
    url_row.add_prefix(&widgets::row_tile("network-server-symbolic"));
    {
        let (w, id) = (win.clone(), id.to_string());
        url_row.connect_apply(move |e| {
            let u = e.text().trim().trim_end_matches('/').to_string();
            if !(u.starts_with("http://") || u.starts_with("https://")) {
                w.toast(t("The address must start with http:// or https://"));
                return;
            }
            let saved = prefs::change(|p| match id.as_str() {
                providers::ANTHROPIC => p.anthropic_url = u.clone(),
                providers::OPENAI => p.openai_url = u.clone(),
                _ => {
                    if let Some(x) = p.endpoints.iter_mut().find(|x| x.id == id) {
                        x.base_url = u.clone();
                    }
                }
            });
            if saved.1 {
                w.toast(t("Saved"));
            }
        });
    }
    g.add(&url_row);
    if builtin {
        g.set_footer(Some(t("Leave as it is unless you use a gateway or proxy that speaks the same API.")));
        let (w, id) = (win.clone(), id.to_string());
        let ur = url_row.clone();
        g.add(&widgets::button_row(t("Use the official address"), None, Some("edit-undo-symbolic"), move || {
            let u = if id == providers::ANTHROPIC { api::ANTHROPIC_URL } else { api::OPENAI_URL };
            let saved = prefs::change(|p| if id == providers::ANTHROPIC { p.anthropic_url = u.into() } else { p.openai_url = u.into() });
            ur.set_text(u);
            if saved.1 {
                w.toast(t("Saved"));
            }
        }));
    } else {
        let name_row = adw::EntryRow::builder().title(t("Name")).text(&prov.name).show_apply_button(true).build();
        name_row.add_prefix(&widgets::row_tile("document-edit-symbolic"));
        let (w, id_n, page2) = (win.clone(), id.to_string(), page.clone());
        name_row.connect_apply(move |e| {
            let n = e.text().trim().to_string();
            if n.is_empty() {
                return;
            }
            let saved = prefs::change(|p| {
                if let Some(x) = p.endpoints.iter_mut().find(|x| x.id == id_n) {
                    x.name = n.clone();
                }
            });
            page2.set_title(&n);
            if saved.1 {
                w.toast(t("Saved"));
            }
        });
        g.add(&name_row);
        let models_row = adw::EntryRow::builder().title(t("Models (comma-separated, optional)")).text(prefs::load().endpoints.iter().find(|e| e.id == id).map(|e| e.models.join(", ")).unwrap_or_default()).show_apply_button(true).build();
        models_row.add_prefix(&widgets::row_tile("askctrl-sparkle-symbolic"));
        let (w, id2) = (win.clone(), id.to_string());
        models_row.connect_apply(move |e| {
            let list: Vec<String> = e.text().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let saved = prefs::change(|p| {
                if let Some(x) = p.endpoints.iter_mut().find(|x| x.id == id2) {
                    x.models = list.clone();
                }
            });
            if saved.1 {
                w.toast(t("Saved"));
            }
        });
        g.add(&models_row);
        g.set_footer(Some(t("The server's own model list is fetched too (Test the connection).")));
    }
    body.append(&g.root);

    if !builtin {
        let (w, id) = (win.clone(), id.to_string());
        let del = widgets::secondary(t("Remove this server"), Some("user-trash-symbolic"), move |_| {
            let (w2, id2) = (w.clone(), id.clone());
            widgets::confirm(&w, t("Remove this server?"), Some(t("Its key is deleted from the keyring. Chats with its models stay, but can't continue until you pick another model.")), t("Remove"), true, move || {
                let before = prefs::load();
                let saved = prefs::change(|p| {
                    p.endpoints.retain(|e| e.id != id2);
                    p.model_lists.remove(&id2);
                });
                // Still in the saved list, so it stays here too, with its key.
                if !saved.1 {
                    prefs::save(&before);
                    return;
                }
                let id3 = id2.clone();
                rt::spawn_local(async move {
                    let _ = rt::run(async move { tokio::task::spawn_blocking(move || keys::set_secret(&id3, "")).await }).await;
                });
                w2.pop();
                w2.toast(t("Removed"));
            });
        });
        del.add_css_class("destructive-text");
        del.set_margin_start(20);
        del.set_margin_end(20);
        del.set_margin_top(14);
        body.append(&del);
    }
    win.push(&page);
}
