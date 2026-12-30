// SPDX-License-Identifier: GPL-3.0-only
// The shared blurbar.rs is identical in every Ctrl app; not every app uses all of it.
pub mod calm;
pub mod inview;
pub mod room;
pub mod fit;
mod title_slot;
pub mod unreadable;
#[allow(dead_code)]
pub mod blurbar;
pub mod away;
pub mod release;
#[cfg(feature = "testhooks")]
pub mod soak;
#[cfg(feature = "testhooks")]
pub mod frametest;
pub mod chat;
pub mod chats;
pub mod home;
pub mod cover;
pub mod links;
pub mod lock;
pub mod menus;
pub mod mdview;
pub mod projects;
pub mod providers;
pub mod settings;
pub mod usage;
pub mod hint;
pub mod widgets;
pub mod window;
pub mod you;

use window::Window;

/// Opens what a launch request or ASKCTRL_PAGE points at: a tab ("chats", "projects", "usage"),
/// "new" (a new chat), "chat/<id>", "project/<id>", "attach:<paths>" (a new chat with these files),
/// "models" (the model picker of a new chat), "you", "settings", "providers", "provider/<id>",
/// "about-you", "app-lock", "theme/<system|light|dark|black>", "search/<text>" (the chat list filtered), "send/<text>" (a new chat that
/// sends this at once), "regen", "edit/<text>", "prev", "stop", "menu" (the chat's More menu), "model/<provider>/<model>", "web/on",
/// "say/<text>", "attach/<path>" (on the chat on screen), "demo"
/// (synthetic chats and a project, test instances only).
pub fn open_target(win: &Window, target: &str) {
    // (Locked meanwhile: after the unlock.)
    if lock::shut() {
        return home::request_launch(target);
    }
    if let Some(paths) = target.strip_prefix("attach:") {
        let files: Vec<std::path::PathBuf> = paths.lines().map(std::path::PathBuf::from).collect();
        chat::new_chat_with_files(win, files);
        return;
    }
    let (head, rest) = target.split_once('/').unwrap_or((target, ""));
    match head {
        "chats" | "projects" | "usage" => win.select_tab(head),
        "new" => chat::new_chat(win, None),
        "chat" => chat::open(win, rest),
        "project" => projects::open(win, rest),
        "models" => chat::open_model_picker_for_current(win),
        "search" => {
            win.select_tab("chats");
            chats::set_search(rest);
        }
        // For tests only: what sends, writes or changes something is never open to other programs.
        #[cfg(feature = "testhooks")]
        "send" => chat::new_chat_and_send(win, rest),
        #[cfg(feature = "testhooks")]
        "regen" | "prev" | "stop" | "menu" | "photo" | "attachmenu" => chat::test_action(head),
        #[cfg(feature = "testhooks")]
        "edit" | "model" | "web" | "say" | "attach" => chat::test_action(&format!("{head}:{rest}")),
        "you" => you::open(win),
        "settings" => settings::open(win),
        "providers" => providers::open(win),
        "provider" => providers::open_provider(win, rest),
        "about-you" => settings::open_about_you(win),
        "app-lock" => lock::pin_request(win, lock::Request::Enable, || {}),
        // As the window manager closes it.
        #[cfg(feature = "testhooks")]
        "close" => gtk::prelude::GtkWindowExt::close(win.widget()),
        #[cfg(feature = "testhooks")]
        "demo" => chats::demo(win),
        #[cfg(feature = "testhooks")]
        "theme" => {
            let p = crate::data::prefs::update(|p| p.theme = rest.to_string());
            crate::theme::apply(&p.theme);
        }
        _ => {}
    }
}
