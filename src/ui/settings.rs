// SPDX-License-Identifier: GPL-3.0-only
//! Settings: providers and keys, new chats, how answers are asked for (length, temperature,
//! thinking, caching), custom instructions, prices, typing, chats on this phone, backup and
//! restore, appearance, and privacy and security (the app lock).

use adw::prelude::*;

use crate::data::prefs::{self, Price};
use crate::data::{backup, fprint, lock, providers, store};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::lock::Request;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

pub fn open(win: &Window) {
    let body = widgets::column();
    let (page, _) = widgets::page(t("Settings"), &widgets::scroll(&body));
    fill(win, &body);
    let (w, b) = (win.clone(), body.clone());
    // Coming back from the PIN screens and the providers: show the current state.
    page.connect_showing(move |_| fill(&w, &b));
    win.push(&page);
}

fn refill(win: &Window, body: &gtk::Box) {
    let (w, b) = (win.clone(), body.clone());
    gtk::glib::idle_add_local_once(move || fill(&w, &b));
}

fn fill(win: &Window, body: &gtk::Box) {
    widgets::clear(body);
    let p = prefs::load();

    let g = Group::new(Some(t("Providers")));
    let ready: Vec<String> = providers::all().iter().filter(|x| providers::ready(&x.id)).map(|x| x.name.clone()).collect();
    let w = win.clone();
    g.add(&widgets::nav_row(t("Providers and API keys"), Some(&if ready.is_empty() { t("None set up yet").to_string() } else { ready.join(", ") }), Some("dialog-password-symbolic"), move || crate::ui::providers::open(&w)));
    body.append(&g.root);

    // New chats.
    let g = Group::new(Some(t("New chats")));
    let w = win.clone();
    let (b, w2) = (body.clone(), win.clone());
    g.add(&widgets::nav_row(t("Default model"), Some(&format!("{} · {}", askcore::models::display_name(&p.default_model), providers::name(&p.default_provider))), Some("askctrl-sparkle-symbolic"), move || {
        let (b, w2) = (b.clone(), w2.clone());
        let p = prefs::load();
        crate::ui::chat::model_picker(&w, &p.default_provider, &p.default_model, move |prov, model| {
            prefs::update(|p| {
                p.default_provider = prov.clone();
                p.default_model = model.clone();
            });
            refill(&w2, &b);
        });
    }));
    g.add(&widgets::switch_row(t("Search the web"), Some(t("New chats start with web search on (Claude and OpenAI; you can turn it off per chat)")), Some("askctrl-globe-symbolic"), p.web_search, |v| {
        prefs::update(|p| p.web_search = v);
    }));
    body.append(&g.root);

    // Answers.
    let g = Group::new(Some(t("Answers"))).with_footer(t("Claude's current models take no temperature; it's sent to OpenAI and your own servers only. Thinking effort trades depth for time and cost; \"Model default\" lets the model decide."));
    let lengths: Vec<(u32, String)> = [1024u32, 2048, 4096, 8000, 16000, 32000, 64000, 128000].iter().map(|n| (*n, f("{n} tokens", &[("n", &askcore::models::tokens(*n as u64))]))).collect();
    g.add(&widgets::choice_row(win, t("Maximum length"), Some("format-justify-left-symbolic"), lengths, p.max_tokens, |v| {
        prefs::update(|p| p.max_tokens = v);
    }));
    let temps: Vec<(i32, String)> = vec![(-1, t("Model default").to_string()), (0, "0".into()), (3, "0.3".into()), (7, "0.7".into()), (10, "1.0".into()), (13, "1.3".into())];
    let cur = p.temperature.map(|x| (x * 10.0).round() as i32).unwrap_or(-1);
    g.add(&widgets::choice_row(win, t("Temperature"), Some("weather-clear-symbolic"), temps, cur, |v| {
        prefs::update(|p| p.temperature = if v < 0 { None } else { Some(v as f64 / 10.0) });
    }));
    let efforts = vec![
        (String::new(), t("Model default").to_string()),
        ("low".into(), t("Low (quick, cheapest)").into()),
        ("medium".into(), t("Medium").into()),
        ("high".into(), t("High").into()),
        ("xhigh".into(), t("Extra high").into()),
        ("max".into(), t("Maximum (slowest, most thorough)").into()),
    ];
    g.add(&widgets::choice_row(win, t("Thinking effort"), Some("askctrl-sparkle-symbolic"), efforts, p.effort.clone(), |v| {
        prefs::update(|p| p.effort = v.clone());
    }));
    g.add(&widgets::switch_row(t("Show thinking"), Some(t("A summary of the model's reasoning, folded above the answer")), Some("view-reveal-symbolic"), p.show_thinking, |v| {
        prefs::update(|p| p.show_thinking = v);
    }));
    let budgets: Vec<(u32, String)> = vec![(0, t("Off").to_string()), (2048, "2k".into()), (4096, "4k".into()), (8192, "8k".into()), (16000, "16k".into()), (32000, "32k".into())];
    g.add(&widgets::choice_row(win, t("Thinking budget for older Claude models"), Some("preferences-system-time-symbolic"), budgets, p.thinking_budget, |v| {
        prefs::update(|p| p.thinking_budget = v);
    }));
    g.add(&widgets::switch_row(t("Prompt caching"), Some(t("Claude: the conversation so far is cached for 5 minutes, so long chats cost much less")), Some("document-save-symbolic"), p.caching, |v| {
        prefs::update(|p| p.caching = v);
    }));
    g.add(&widgets::switch_row(t("Retry declined requests"), Some(t("Claude: when a model declines, another one answers instead (the answer says so)")), Some("view-refresh-symbolic"), p.fallbacks, |v| {
        prefs::update(|p| p.fallbacks = v);
    }));
    body.append(&g.root);

    // Custom instructions.
    let g = Group::new(Some(t("Custom instructions")));
    let w = win.clone();
    let sub = if p.about_you.trim().is_empty() { t("Not set").to_string() } else { {
        let line = p.about_you.lines().next().unwrap_or("");
        line.chars().take(60).collect::<String>().trim_end().to_string() + if line.chars().count() > 60 { "…" } else { "" }
    } };
    g.add(&widgets::nav_row(t("About you"), Some(&sub), Some("askctrl-person-symbolic"), move || open_about_you(&w)));
    body.append(&g.root);

    // Typing.
    let g = Group::new(Some(t("Typing")));
    g.add(&widgets::switch_row(t("Enter sends"), Some(t("Shift+Enter for a new line. Off: Enter makes a new line and Ctrl+Enter sends")), Some("input-keyboard-symbolic"), p.enter_sends, |v| {
        prefs::update(|p| p.enter_sends = v);
    }));
    body.append(&g.root);

    // Prices.
    let g = Group::new(Some(t("Prices"))).with_footer(t("For the usage counter. Claude's and OpenAI's current models are known; set a price for any other model (US$ per million tokens), e.g. for OpenRouter."));
    for pr in &p.prices {
        let r = widgets::row(&pr.model, Some(&format!("{} / {}", askcore::models::price(pr.input), askcore::models::price(pr.output))), Some("askctrl-chart-symbolic"));
        let (w, m, b) = (win.clone(), pr.model.clone(), body.clone());
        let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(t("Remove")).css_classes(["flat"]).valign(gtk::Align::Center).build();
        del.connect_clicked(move |_| {
            prefs::update(|p| p.prices.retain(|x| x.model != m));
            refill(&w, &b);
        });
        r.add_suffix(&del);
        g.add(&r);
    }
    let (w, b) = (win.clone(), body.clone());
    g.add(&widgets::button_row(t("Set a price"), None, Some("list-add-symbolic"), move || add_price(&w, &b)));
    body.append(&g.root);

    // Chats on this phone.
    let n = store::chats().len() as i64;
    let size = store::disk_usage();
    let g = Group::new(Some(t("Chats on this phone"))).with_footer(t("Chats, projects and attachments are encrypted (AES-256-GCM) with a key kept in the keyring, and never leave the phone except to the provider you send them to."));
    // (Not "0 chats" while they can't be opened.)
    let title = if store::available() { crate::i18n::p("{n} chat", "{n} chats", n, &[]) } else { t("Your chats can't be opened now").to_string() };
    g.add(&widgets::row(&title, Some(&f("{size} on disk, encrypted", &[("size", &format!("{:.1} MB", size as f64 / 1048576.0))])), Some("drive-harddisk-symbolic")));
    let (w, b) = (win.clone(), body.clone());
    g.add(&widgets::button_row(t("Delete all chats"), Some(t("And their attachments. Projects stay.")), Some("user-trash-symbolic"), move || {
        let (w2, b2) = (w.clone(), b.clone());
        widgets::confirm(&w, t("Delete all chats?"), Some(t("Every chat and attachment is removed from this phone. This can't be undone.")), t("Delete all"), true, move || {
            crate::ui::chat::stop_all();
            w2.toast(if store::delete_chats() { t("Deleted") } else { t("Not everything could be deleted. Try again.") });
            refill(&w2, &b2);
        });
    }));
    body.append(&g.root);

    body.append(&backup_group(win).root);

    let g = Group::new(Some(t("Appearance")));
    let themes = vec![("system".to_string(), t("Follow system").to_string()), ("dark".into(), t("Dark").into()), ("light".into(), t("Light").into()), ("black".into(), t("Pure black").into())];
    g.add(&widgets::choice_row(win, t("Theme"), Some("preferences-desktop-appearance-symbolic"), themes, p.theme.clone(), |v| {
        prefs::update(|p| p.theme = v.clone());
        crate::theme::apply(&v);
    }));
    g.add(&widgets::switch_row(t("Colour from wallpaper"), Some(t("Use your wallpaper's colour as the accent instead of this app's own")), Some("preferences-color-symbolic"), p.wallpaper_colour, |on| {
        let p = prefs::update(|p| p.wallpaper_colour = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    g.add(&widgets::switch_row(t("Reduce transparency"), Some(t("Solid panels instead of glass, nothing blurred")), Some("view-reveal-symbolic"), p.reduce_transparency, |on| {
        let p = prefs::update(|p| p.reduce_transparency = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    body.append(&g.root);

    let lock_on = lock::enabled();
    let g = Group::new(Some(t("Privacy and security")));
    if lock_on {
        g.set_footer(Some(t("While AskCtrl is locked, nothing is shown; answers being written keep coming in the background.")));
    }
    let w = win.clone();
    g.add(&widgets::switch_row(t("App lock"), Some(t("Ask for an app PIN (and optionally your fingerprint) when opening AskCtrl")), Some("system-lock-screen-symbolic"), lock_on, move |on| {
        let w2 = w.clone();
        crate::ui::lock::pin_request(&w, if on { Request::Enable } else { Request::Disable }, move || w2.toast(t("Saved")));
    }));
    if lock_on {
        let w = win.clone();
        g.add(&widgets::nav_row(t("Change app PIN"), Some(&f("At least {a0} digits, separate from your phone's PIN", &[("a0", &lock::PIN_MIN)])), Some("dialog-password-symbolic"), move || {
            let w2 = w.clone();
            crate::ui::lock::pin_request(&w, Request::Change, move || w2.toast(t("Saved")));
        }));
        let fp = adw::SwitchRow::builder().title(t("Unlock with fingerprint")).subtitle(t("Only strong biometrics such as your fingerprint, checked by fprintd. The PIN is still needed after a restart and every 72 hours.")).active(lock::biometric_enabled()).build();
        fp.add_prefix(&widgets::row_tile("auth-fingerprint-symbolic"));
        let (w, b) = (win.clone(), body.clone());
        let fp2 = fp.clone();
        fp.connect_active_notify(move |r| {
            widgets::haptic(if r.is_active() { crate::haptic::ON } else { crate::haptic::OFF });
            if r.is_active() == lock::biometric_enabled() {
                return;
            }
            if !r.is_active() {
                lock::disable_biometric();
                return;
            }
            let (w, b, fp2) = (w.clone(), b.clone(), fp2.clone());
            rt::spawn_local(async move {
                if !fprint::available().await {
                    w.toast(t("Set up a fingerprint on this phone first"));
                    fp2.set_active(false);
                    return;
                }
                // The PIN first. (Left without it: this page is built again, with the row off.)
                let (w2, at) = (w.clone(), lock::locks());
                crate::ui::lock::pin_request(&w, Request::Fingerprint, move || {
                    if lock::locks() != at {
                        return;
                    }
                    let (w, b, front) = (w2.clone(), b.clone(), w2.widget().clone());
                    w.toast(t("Confirm your fingerprint"));
                    let stays = crate::ui::lock::page_stays(&w);
                    rt::spawn_local(async move {
                        let matched = fprint::ask(None, || lock::locks() == at && front.is_active() && stays()).await == fprint::Answer::Match;
                        // (No answer about the fingers: nothing to compare with at the next lock.)
                        let fingers = if matched { fprint::fingers().await.filter(|f| !f.is_empty()) } else { None };
                        let ok = lock::locks() == at && fingers.is_some_and(|f| lock::enable_biometric(&f));
                        if lock::locks() != at {
                            return;
                        }
                        w.toast(if ok { t("Saved") } else { t("Couldn't set up fingerprint unlock") });
                        refill(&w, &b);
                    });
                });
            });
        });
        g.add(&fp);
        let opts = vec![
            ("IMMEDIATELY".to_string(), t("As soon as you leave the app").to_string()),
            ("MINUTE_1".into(), t("After 1 minute away").into()),
            ("MINUTES_5".into(), t("After 5 minutes away").into()),
            ("MINUTES_15".into(), t("After 15 minutes away").into()),
            ("HOUR_1".into(), t("After 1 hour away").into()),
            ("RESTART".into(), t("Only when the app restarts").into()),
        ];
        g.add(&widgets::choice_row(win, t("Lock again"), Some("preferences-system-time-symbolic"), opts, p.lock_timeout.clone(), |v| {
            prefs::update(|p| p.lock_timeout = v.clone());
        }));
    }
    body.append(&g.root);
}

fn today_stamp() -> (String, String) {
    let d = gtk::glib::DateTime::now_local().ok();
    let date = d.as_ref().and_then(|d| d.format("%Y-%m-%d").ok()).map(|s| s.to_string()).unwrap_or_default();
    let full = d.as_ref().and_then(|d| d.format_iso8601().ok()).map(|s| s.to_string()).unwrap_or_default();
    (date, full)
}

/// Backup and restore of settings and projects: a JSON file you pick. Never a key, chat or the PIN;
/// a restore shows what it will replace and asks first.
fn backup_group(win: &Window) -> Group {
    let g = Group::new(Some(t("Backup and restore"))).with_footer(t("A file with your settings, servers, prices, custom instructions and projects. Never an API key, a chat or your app lock."));
    let w = win.clone();
    g.add(&widgets::button_row(t("Back up to a file"), Some(t("Settings and projects")), Some("document-save-symbolic"), move || {
        if !store::projects_known() {
            projects_silent(&w, t("No backup was made"));
            return;
        }
        let (date, created) = today_stamp();
        let fd = gtk::FileDialog::builder().initial_name(format!("askctrl-backup-{date}.json")).build();
        crate::ui::lock::expect_return();
        let w2 = w.clone();
        fd.save(Some(w.widget()), gtk::gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let Some(path) = file.path() else { return };
            if !store::projects_known() {
                projects_silent(&w2, t("No backup was made"));
                return;
            }
            let text = backup::export(&prefs::load(), &store::projects(), created.clone());
            w2.toast(if crate::data::save_as::write(&path, text.as_bytes()).is_ok() { t("Saved") } else { t("Couldn't write the file") });
        });
    }));
    let w = win.clone();
    g.add(&widgets::button_row(t("Restore from a file"), Some(t("Replaces your settings and projects, after you confirm")), Some("document-open-symbolic"), move || {
        let fd = gtk::FileDialog::builder().build();
        crate::ui::lock::expect_return();
        let w2 = w.clone();
        fd.open(Some(w.widget()), gtk::gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let Some(path) = file.path() else { return };
            let text = match std::fs::metadata(&path) {
                Ok(m) if m.len() as usize <= backup::MAX_BYTES => std::fs::read_to_string(&path).ok(),
                _ => None,
            };
            let parsed = match text {
                Some(t) => backup::parse(&t),
                None => Err(backup::ImportError::NotValid),
            };
            match parsed {
                Err(backup::ImportError::TooNew) => w2.toast(t("This file was made by a newer AskCtrl. Update the app first.")),
                Err(_) => w2.toast(t("That isn't an AskCtrl backup")),
                Ok(e) => confirm_restore(&w2, e),
            }
        });
    }));
    g
}

/// A backup without the projects, or one restored over projects that can't be read, would lose them.
fn projects_silent(win: &Window, title: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(t("Your projects can't be read right now: this phone's keyring isn't answering, or their file can't be opened. Nothing was changed. Try again in a moment; if this keeps happening, restart the phone.")));
    d.add_response("ok", t("OK"));
    d.present(Some(win.widget()));
}

fn confirm_restore(win: &Window, e: backup::SettingsExport) {
    if !store::projects_known() {
        projects_silent(win, t("Nothing was restored"));
        return;
    }
    let body = f(
        "Made on {date}.\n\nProjects: {new} (replaces your {old})\n\nYour settings, servers and prices are replaced too. API keys, chats and the app lock stay as they are.",
        &[("date", &e.created.as_deref().map(|c| c.chars().take(10).collect::<String>()).unwrap_or_else(|| "?".into())), ("new", &e.projects.len()), ("old", &store::projects().len())],
    );
    let w = win.clone();
    widgets::confirm(win, t("Restore this backup?"), Some(&body), t("Restore"), false, move || {
        if !store::projects_known() {
            projects_silent(&w, t("Nothing was restored"));
            return;
        }
        // (Not saved: said by saved.rs.)
        if !store::replace_projects(e.projects.clone()) {
            return;
        }
        let (p, ok) = prefs::change(|p| backup::apply_settings(p, &e.settings));
        crate::theme::apply(&p.theme);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
        if ok {
            w.toast(t("Restored"));
        }
    });
}

/// "About you": custom instructions for every chat.
pub fn open_about_you(win: &Window) {
    let body = widgets::column();
    let (page, _) = widgets::page(t("About you"), &widgets::scroll(&body));
    let intro = widgets::text(t("What should the model know about you, and how should it answer? This is sent at the start of every chat (after a project's own instructions)."), &["dim-label"]);
    intro.set_margin_start(20);
    intro.set_margin_end(20);
    intro.set_margin_bottom(8);
    body.append(&intro);
    let g = Group::new(None).with_footer(t("For example: \"I'm a nurse in Ghent. Answer in Dutch, briefly, and use metric units.\""));
    let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).top_margin(12).bottom_margin(12).left_margin(14).right_margin(14).css_classes(["instructions"]).build();
    tv.buffer().set_text(&prefs::load().about_you);
    g.add(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).min_content_height(200).max_content_height(420).propagate_natural_height(true).child(&tv).build());
    body.append(&g.root);
    let pending = std::rc::Rc::new(std::cell::Cell::new(0u32));
    tv.buffer().connect_changed(move |b| {
        let n = pending.get().wrapping_add(1);
        pending.set(n);
        let (b, pending) = (b.clone(), pending.clone());
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
            if pending.get() == n {
                let text = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
                prefs::update(|p| p.about_you = text);
            }
        });
    });
    win.push(&page);
}

fn add_price(win: &Window, body: &gtk::Box) {
    let (w, b) = (win.clone(), body.clone());
    widgets::prompt(win, t("Set a price"), Some(t("Model id, then input and output price in US$ per million tokens, e.g. \"llama-3.3-70b 0.6 0.8\"")), "", "model 1.0 2.0", t("Save"), gtk::InputPurpose::FreeForm, move |s| {
        let parts: Vec<&str> = s.split_whitespace().collect();
        let parsed = match parts.as_slice() {
            [m, i, o] => i.replace(',', ".").parse::<f64>().ok().zip(o.replace(',', ".").parse::<f64>().ok()).map(|(i, o)| (m.to_string(), i, o)),
            _ => None,
        };
        match parsed {
            Some((model, input, output)) if input >= 0.0 && output >= 0.0 => {
                prefs::update(|p| {
                    p.prices.retain(|x| x.model != model);
                    p.prices.push(Price { model: model.clone(), input, output });
                });
                refill(&w, &b);
            }
            _ => w.toast(t("Write the model id and two prices")),
        }
    });
}
