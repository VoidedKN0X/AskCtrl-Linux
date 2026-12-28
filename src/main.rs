// SPDX-License-Identifier: GPL-3.0-only
//! AskCtrl for Linux phones: a native AI chat client for Claude (Anthropic), OpenAI and any
//! OpenAI-compatible server (Ollama, OpenRouter, llama.cpp…), on GTK4/libadwaita.
//!
//!   askctrl                 open the app
//!   askctrl --new           a new chat
//!   askctrl --projects      the Projects tab
//!   askctrl --usage         the Usage tab
//!   askctrl FILE…           a new chat with these files attached (images, PDFs, text)

/// A test or debug hook from the environment (`<APP>_TAB`, …): only in builds with the
/// `testhooks` feature; release builds don't read (or contain) them.
#[macro_export]
macro_rules! hook {
    ($name:literal) => {{
        #[cfg(feature = "testhooks")]
        let v = std::env::var($name);
        #[cfg(not(feature = "testhooks"))]
        let v: Result<String, std::env::VarError> = Err(std::env::VarError::NotPresent);
        v
    }};
}

mod data;
mod haptic;
mod i18n;
mod intact;
mod picsize;
mod rt;
mod saved;
mod theme;
mod ui;

use adw::prelude::*;
use gtk::gio;

/// ASKCTRL_TEST=1: a test instance with its own app id (com.vknxworks.AskCtrl.Test), keyring items
/// and folders (askctrl-test), so it never touches the AskCtrl you use.
pub fn is_test() -> bool {
    if !cfg!(feature = "testhooks") {
        return false;
    }
    crate::hook!("ASKCTRL_TEST").is_ok_and(|v| v == "1")
}

pub fn app_id() -> &'static str {
    if is_test() { "com.vknxworks.AskCtrl.Test" } else { "com.vknxworks.AskCtrl" }
}

/// The folder name under ~/.config and ~/.local/share.
pub fn folder() -> &'static str {
    if is_test() { "askctrl-test" } else { "askctrl" }
}

const RES: &str = "/com/vknxworks/AskCtrl";

fn main() -> gtk::glib::ExitCode {
    // The main thread owns the main context from here on: a thread that is ready before run() starts would take it otherwise, and the app wouldn't open.
    let context = gtk::glib::MainContext::default();
    let _main = context.acquire();
    data::guard::harden_process();
    let _ = rt::rt();
    // How the lock's file is, before anything is written.
    data::lock::init();
    // "Forgot PIN?": what it started is finished before anything shows.
    data::reset::finish();
    // The app lock's state in the keyring and in the app's files are brought in line, off the start
    // path (it asks the keyring). A lock that was taken off by deleting a file comes back on.
    std::thread::spawn(|| {
        let turned_on = data::lock::reconcile();
        gtk::glib::MainContext::default().invoke(move || ui::lock::settled(turned_on));
    });
    gio::resources_register_include!("askctrl.gresource").expect("bundled resources");
    let app = adw::Application::builder().application_id(app_id()).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    app.connect_startup(|app| {
        // The phone locks its screen or goes to sleep: AskCtrl locks with it.
        data::guard::on_screen_lock(|| {
            if data::lock::enabled() && data::lock::is_open() {
                ui::lock::lock_now();
            }
        });
        if let Some(d) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&d).add_resource_path(&format!("{RES}/icons"));
        }
        if let Some(k) = crate::hook!("ASKCTRL_TEST_KEY").ok().filter(|_| is_test()) {
            data::keys::preset_for_test(data::providers::ANTHROPIC, &k);
            data::keys::preset_for_test(data::providers::OPENAI, &k);
        }
        let p = data::prefs::load();
        theme::init(RES, &p.theme, p.wallpaper_colour, p.reduce_transparency);
        #[cfg(feature = "testhooks")]
        ui::soak::font("ASKCTRL_TEST_FONT");
        let quit = gio::SimpleAction::new("quit", None);
        let a = app.clone();
        quit.connect_activate(move |_, _| a.quit());
        app.add_action(&quit);
        ui::away::init(app);
        app.set_accels_for_action("app.quit", &["<Control>q"]);
        let new = gio::SimpleAction::new("new-chat", None);
        let a = app.clone();
        new.connect_activate(move |_, _| {
            activate(&a);
            ui::home::request_launch("new");
        });
        app.add_action(&new);
        app.set_accels_for_action("app.new-chat", &["<Control>n"]);
    });
    app.connect_command_line(|app, cl| {
        let args: Vec<String> = cl.arguments().iter().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
        let mut files = vec![];
        for a in &args {
            match a.as_str() {
                "--new" => ui::home::request_launch("new"),
                "--projects" => ui::home::request_launch("projects"),
                "--usage" => ui::home::request_launch("usage"),
                "--chats" => ui::home::request_launch("chats"),
                "--help" | "-h" => {
                    println!("{}", "Usage: askctrl [--new | --chats | --projects | --usage] [FILE…]\n\n  --new        start a new chat\n  --projects   open the Projects tab\n  --usage      open the Usage tab\n  FILE…        start a new chat with these files attached");
                    return 0.into();
                }
                s if s.starts_with("--") => {}
                _ => {
                    if let Some(p) = cl.create_file_for_arg(a).path() {
                        files.push(p.to_string_lossy().to_string());
                    }
                }
            }
        }
        if !files.is_empty() {
            ui::home::request_launch(&format!("attach:{}", files.join("\n")));
        }
        activate(app);
        0.into()
    });
    app.connect_activate(activate);
    app.run()
}

fn activate(app: &adw::Application) {
    if let Some(w) = ui::window::Window::current() {
        w.present();
        return;
    }
    let win = ui::window::Window::new(app);
    win.start();
    win.present();
}
