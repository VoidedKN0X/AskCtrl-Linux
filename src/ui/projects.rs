// SPDX-License-Identifier: GPL-3.0-only
//! Projects: chats grouped with their own custom instructions (a system prompt) and, if you like,
//! their own model. The tab lists them; a project's page edits it and lists its chats.

use std::rc::Rc;

use adw::prelude::*;

use crate::data::{providers, store};
use crate::data::store::Project;
use crate::i18n::{p, t};
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

pub fn tab(win: &Window) -> gtk::Widget {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let add = widgets::square_button("list-add-symbolic", t("New project"), {
        let w = win.clone();
        move |_| new_project(&w)
    });
    outer.append(&crate::ui::home::top_row(win, &[add.upcast()]));
    outer.append(&widgets::tab_title(t("Projects")));
    let body = widgets::column();
    body.set_margin_bottom(widgets::BOTTOM_CLEARANCE);
    outer.append(&widgets::scroll(&body));
    let fill = {
        let (w, body) = (win.clone(), body.clone());
        move || {
            widgets::clear(&body);
            let list = store::projects();
            let intro = widgets::text(t("A project keeps related chats together, with instructions every chat in it follows (who you are, the tone, what to focus on) and its own model if you like."), &["dim-label"]);
            intro.set_margin_start(20);
            intro.set_margin_end(20);
            intro.set_margin_bottom(8);
            body.append(&intro);
            if list.is_empty() && !store::projects_known() {
                let b = gtk::Button::builder().label(t("Try again")).halign(gtk::Align::Center).css_classes(["pill", "suggested-action"]).build();
                b.connect_clicked(|_| crate::data::keys::try_now());
                body.append(&widgets::empty("dialog-password-symbolic", t("Your projects can't be read now"), Some(t("This phone's keyring isn't answering, and it keeps the key to them. Nothing is lost: they come back by themselves when the keyring answers."))));
                body.append(&b);
                return;
            }
            if list.is_empty() {
                let w2 = w.clone();
                body.append(&widgets::empty_with_button("folder-symbolic", t("No projects yet"), None, t("New project"), move || new_project(&w2)));
                return;
            }
            let chats = store::chats();
            let g = Group::new(None);
            for pr in list {
                let n = chats.iter().filter(|c| c.project == pr.id).count() as i64;
                let mut sub = p("{n} chat", "{n} chats", n, &[]);
                if !pr.model.is_empty() {
                    sub = format!("{sub} · {}", providers::short_model(&pr.model));
                }
                let line = pr.instructions.lines().next().unwrap_or("");
                let mut first_line = line.chars().take(80).collect::<String>().trim_end().to_string();
                if line.chars().count() > 80 {
                    first_line.push('…');
                }
                if !first_line.is_empty() {
                    sub = format!("{sub}\n{first_line}");
                }
                let (w2, id) = (w.clone(), pr.id.clone());
                g.add(&widgets::nav_row(&pr.name, Some(&sub), Some("folder-symbolic"), move || open(&w2, &id)));
            }
            body.append(&g.root);
        }
    };
    let fill: Rc<dyn Fn()> = Rc::new(fill);
    fill();
    store::watch(&body, move |_| widgets::after_menu(&fill));
    outer.upcast()
}

fn new_project(win: &Window) {
    let w = win.clone();
    widgets::prompt(win, t("New project"), None, "", t("Name"), t("Create"), gtk::InputPurpose::FreeForm, move |name| {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let pr = Project { id: askcore::chat::new_id(), name, created: store::now(), ..Default::default() };
        if !store::projects_known() {
            w.toast(t("The keyring is locked, so projects can't be saved."));
        } else if store::save_project(&pr) {
            open(&w, &pr.id);
        }
    });
}

pub fn open(win: &Window, id: &str) {
    let Some(pr) = store::project(id) else { return };
    let body = widgets::column();
    let (page, header) = widgets::page(&pr.name, &widgets::scroll(&body));
    let new = widgets::cta(t("New chat in this project"), Some("list-add-symbolic"), {
        let (w, id) = (win.clone(), id.to_string());
        move |_| crate::ui::chat::new_chat(&w, Some(&id))
    });
    new.set_margin_start(20);
    new.set_margin_end(20);
    new.set_margin_top(6);
    body.append(&new);

    // Instructions.
    let g = Group::new(Some(t("Instructions"))).with_footer(t("Sent to the model at the start of every chat in this project, before your own \"About you\". Changes apply to new answers."));
    let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).top_margin(12).bottom_margin(12).left_margin(14).right_margin(14).css_classes(["instructions"]).build();
    tv.buffer().set_text(&pr.instructions);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).min_content_height(140).max_content_height(320).propagate_natural_height(true).child(&tv).build();
    g.add(&sc);
    body.append(&g.root);
    {
        // Saved as you type (a moment after you stop).
        let id = id.to_string();
        let pending = Rc::new(std::cell::Cell::new(0u32));
        tv.buffer().connect_changed(move |b| {
            let n = pending.get().wrapping_add(1);
            pending.set(n);
            let (b, id, pending) = (b.clone(), id.clone(), pending.clone());
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
                if pending.get() != n {
                    return;
                }
                if let Some(mut pr) = store::project(&id) {
                    pr.instructions = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
                    store::save_project(&pr);
                }
            });
        });
    }

    // Model.
    let g = Group::new(Some(t("Model")));
    let model_sub = if pr.model.is_empty() { t("Your default model").to_string() } else { format!("{} · {}", askcore::models::display_name(&pr.model), providers::name(&pr.provider)) };
    let row = widgets::nav_row(t("Model for new chats"), Some(&model_sub), Some("askctrl-sparkle-symbolic"), || {});
    {
        let (w, id, row2) = (win.clone(), id.to_string(), row.clone());
        row.connect_activated(move |_| {
            let pr = store::project(&id).unwrap_or_default();
            let (prov, model) = if pr.model.is_empty() {
                let p = crate::data::prefs::load();
                (p.default_provider, p.default_model)
            } else {
                (pr.provider, pr.model)
            };
            let (id, row2) = (id.clone(), row2.clone());
            crate::ui::chat::model_picker(&w, &prov, &model, move |p, m| {
                if let Some(mut pr) = store::project(&id) {
                    pr.provider = p.clone();
                    pr.model = m.clone();
                    store::save_project(&pr);
                    row2.set_subtitle(&gtk::glib::markup_escape_text(&format!("{} · {}", askcore::models::display_name(&m), providers::name(&p))));
                }
            });
        });
    }
    g.add(&row);
    let (w, id2) = (win.clone(), id.to_string());
    g.add(&widgets::button_row(t("Use your default model"), None, Some("edit-undo-symbolic"), move || {
        if let Some(mut pr) = store::project(&id2) {
            pr.provider.clear();
            pr.model.clear();
            if store::save_project(&pr) {
                w.toast(t("Saved"));
            }
        }
    }));
    body.append(&g.root);

    // Chats.
    let chats_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&chats_box);
    let fill = {
        let (w, id, chats_box) = (win.clone(), id.to_string(), chats_box.clone());
        move || {
            widgets::clear(&chats_box);
            let list: Vec<_> = store::chats().into_iter().filter(|c| c.project == id).collect();
            let l = widgets::label(&p("{n} chat", "{n} chats", list.len() as i64, &[]));
            l.add_css_class("group-title");
            chats_box.append(&l);
            if list.is_empty() {
                return;
            }
            let g = gtk::Box::new(gtk::Orientation::Vertical, 0);
            g.add_css_class("ctrl-card");
            g.add_css_class("group-body");
            g.add_css_class("chat-list");
            for (i, c) in list.iter().enumerate() {
                if i > 0 {
                    g.append(&gtk::Box::builder().css_classes(["divider", "inset"]).build());
                }
                g.append(&crate::ui::chats::chat_row(&w, c, false));
            }
            chats_box.append(&g);
        }
    };
    let fill: Rc<dyn Fn()> = Rc::new(fill);
    fill();
    store::watch(&chats_box, move |_| widgets::after_menu(&fill));

    // Rename and delete.
    let items: Vec<(String, bool, Rc<dyn Fn()>)> = vec![
        (t("Rename").into(), false, {
            let (w, id, page) = (win.clone(), id.to_string(), page.clone());
            Rc::new(move || {
                let cur = store::project(&id).map(|p| p.name).unwrap_or_default();
                let (id, page) = (id.clone(), page.clone());
                widgets::prompt(&w, t("Rename project"), None, &cur, t("Name"), t("Rename"), gtk::InputPurpose::FreeForm, move |s| {
                    let s = s.trim().to_string();
                    if let Some(mut pr) = store::project(&id).filter(|_| !s.is_empty()) {
                        pr.name = s.clone();
                        store::save_project(&pr);
                        page.set_title(&s);
                    }
                });
            })
        }),
        (t("Delete project").into(), true, {
            let (w, id) = (win.clone(), id.to_string());
            Rc::new(move || {
                let (w2, id2) = (w.clone(), id.clone());
                widgets::confirm(&w, t("Delete this project?"), Some(t("Its instructions are deleted. Its chats stay, outside any project.")), t("Delete"), true, move || {
                    if store::delete_project(&id2) {
                        w2.pop();
                        w2.toast(t("Deleted"));
                    }
                });
            })
        }),
    ];
    header.pack_end(&widgets::menu_button(items));
    win.push(&page);
}
