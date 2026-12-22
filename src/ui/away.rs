// SPDX-License-Identifier: GPL-3.0-only
//! Closing the window while an answer is being written: AskCtrl stays running without a window until
//! the answer is saved, says so with a notification (no text of it: it can show on the lock screen),
//! and ends. Without an answer on its way, closing ends AskCtrl as it always did.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::data::lock;
use crate::i18n::t;
use crate::ui::window::Window;

const NOTICE: &str = "answer";
/// How long it waits after the last answer for a tap on the notification, which only a running app
/// gets on Phosh.
const LINGER_S: u32 = 600;

thread_local! {
    static HOLD: RefCell<Option<gio::ApplicationHoldGuard>> = const { RefCell::new(None) };
    /// Which wait is the current one (coming back, or another answer, makes an older one void).
    static WAIT: Cell<u32> = const { Cell::new(0) };
}

fn away() -> bool {
    HOLD.with(|h| h.borrow().is_some())
}

/// Adds the notification's action.
pub fn init(app: &adw::Application) {
    let open = gio::SimpleAction::new("open-chat", Some(glib::VariantTy::STRING));
    open.connect_activate(|_, v| {
        let Some(w) = Window::current() else { return };
        w.present();
        // (Behind the app lock it opens once unlocked.)
        if let Some(id) = v.and_then(|v| v.str()) {
            crate::ui::home::request_launch(&format!("chat/{id}"));
        }
    });
    app.add_action(&open);
}

/// The window is being closed.
pub fn on_close(win: &adw::ApplicationWindow) -> glib::Propagation {
    let app = win.application();
    let (true, Some(app)) = (crate::ui::chat::any_generating(), app) else { return glib::Propagation::Proceed };
    // Closing always meant the PIN next time; it still does.
    if lock::enabled() && lock::is_open() {
        crate::ui::lock::lock_now();
    }
    HOLD.with(|h| h.replace(Some(app.hold())));
    win.set_visible(false);
    glib::Propagation::Stop
}

/// The window is shown again: everything as before it was closed.
pub fn on_back() {
    WAIT.with(|w| w.set(w.get().wrapping_add(1)));
    let was = HOLD.with(|h| h.borrow_mut().take()).is_some();
    if was {
        if let Some(app) = gio::Application::default() {
            app.withdraw_notification(NOTICE);
        }
    }
}

/// An answer in `conv` ended (`ok`: it is complete) and is saved.
pub fn answered(conv: &str, ok: bool) {
    if !away() {
        return;
    }
    let Some(app) = gio::Application::default() else { return };
    let n = gio::Notification::new(if ok { t("Your answer is ready") } else { t("The answer didn't come through") });
    n.set_body(Some(t("Open AskCtrl to read it.")));
    n.set_icon(&gio::ThemedIcon::new("com.vknxworks.AskCtrl"));
    n.set_default_action_and_target_value("app.open-chat", Some(&conv.to_variant()));
    app.send_notification(Some(NOTICE), &n);
    if crate::ui::chat::any_generating() {
        return;
    }
    let mine = WAIT.with(|w| {
        w.set(w.get().wrapping_add(1));
        w.get()
    });
    let secs = crate::hook!("ASKCTRL_TEST_LINGER").ok().and_then(|v| v.parse().ok()).unwrap_or(LINGER_S);
    glib::timeout_add_seconds_local_once(secs, move || {
        if away() && WAIT.with(|w| w.get()) == mine {
            app.quit();
        }
    });
}
