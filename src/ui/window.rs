// SPDX-License-Identifier: GPL-3.0-only
//! The one window: the tabs with pushed screens on top, toasts, and the app lock watching when you
//! leave and come back.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::data::lock;

#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    win: adw::ApplicationWindow,
    nav: adw::NavigationView,
    toasts: adw::ToastOverlay,
    /// The last message shown.
    said: RefCell<Option<(String, adw::Toast)>>,
    tabs: RefCell<Option<adw::ViewStack>>,
    /// What's at the bottom of the navigation stack: "home" or "locked".
    root: RefCell<String>,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
}

impl Window {
    pub fn new(app: &adw::Application) -> Self {
        let nav = adw::NavigationView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&nav));
        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title("AskCtrl")
            .default_width(400)
            .default_height(800)
            .width_request(360)
            .height_request(120)
            .build();
        crate::ui::cover::install(&win, &toasts);
        crate::ui::calm::dialogs(&win);
        crate::ui::inview::pages(&win);
        crate::ui::widgets::watch_press(&win);
        win.connect_close_request(|w| {
            crate::ui::lock::on_background();
            crate::ui::chat::save_drafts();
            crate::ui::away::on_close(w)
        });
        win.connect_is_active_notify(|w| {
            if w.is_active() {
                crate::data::keys::try_now();
                crate::ui::lock::on_foreground();
            } else {
                crate::ui::lock::on_background();
            }
        });
        // A chat page that's closed is let go.
        nav.connect_popped(|_, page| crate::ui::chat::forget(page));
        // ASKCTRL_WIDTHS=<s> (test builds): every <s> seconds, prints what asks for more width than
        // the window has (the chain down to it).
        if crate::is_test() {
            if let Some(secs) = crate::hook!("ASKCTRL_WIDTHS").ok().and_then(|v| v.parse::<u32>().ok()) {
                let ww = win.downgrade();
                gtk::glib::timeout_add_seconds_local(secs, move || {
                    let Some(win) = ww.upgrade() else { return gtk::glib::ControlFlow::Break };
                    fn mins(w: &gtk::Widget, width: i32, depth: usize) {
                        let mut c = w.first_child();
                        while let Some(ch) = c {
                            if ch.is_visible() {
                                let (m, _, _, _) = ch.measure(gtk::Orientation::Horizontal, -1);
                                if m > width {
                                    eprintln!("WIDTHS: asks {m}: {depth} {} {:?}", ch.type_().name(), ch.css_classes());
                                }
                                mins(&ch, width, depth + 1);
                            }
                            c = ch.next_sibling();
                        }
                    }
                    mins(win.upcast_ref(), win.width().min(372), 0);
                    eprintln!("WIDTHS: window {} px", win.width());
                    gtk::glib::ControlFlow::Continue
                });
            }
        }
        crate::ui::release::watch(&win, &nav);
        let this = Self(Rc::new(Inner { win, nav, toasts, said: RefCell::default(), tabs: RefCell::new(None), root: RefCell::new(String::new()) }));
        CURRENT.with(|c| c.replace(Some(this.clone())));
        this
    }

    pub fn current() -> Option<Window> {
        CURRENT.with(|c| c.borrow().clone())
    }
    pub fn present(&self) {
        crate::ui::away::on_back();
        // Locked before it's on the screen again, not once it is.
        crate::ui::lock::before_showing();
        self.0.win.present();
    }
    pub fn widget(&self) -> &adw::ApplicationWindow {
        &self.0.win
    }
    pub fn nav(&self) -> &adw::NavigationView {
        &self.0.nav
    }
    pub fn push(&self, p: &adw::NavigationPage) {
        self.0.nav.push(p);
    }
    pub fn pop(&self) {
        self.0.nav.pop();
    }
    /// Closes every pushed screen.
    pub fn pop_to_root(&self) {
        let stack = self.0.nav.navigation_stack();
        if let Some(first) = stack.item(0).and_downcast::<adw::NavigationPage>() {
            self.0.nav.pop_to_page(&first);
        }
    }
    /// Messages sit above the floating tab bar while the tabs show, not on it.
    fn lift_toasts(&self) {
        let home = self.0.nav.visible_page().and_then(|p| p.tag()).is_some_and(|t| t == "home");
        // On Chats the "New chat" button floats above the bar: the message goes above that too.
        let fab = home && self.0.tabs.borrow().as_ref().and_then(|s| s.visible_child_name()).is_some_and(|n| n == "chats");
        // In a chat it goes above the field where you write, not on it and its Send button.
        let chat = self.0.nav.visible_page().is_some_and(|p| p.widget_name() == "chat");
        for (class, on) in [("above-bar", (home && !fab) || chat), ("above-fab", fab)] {
            if on {
                self.0.toasts.add_css_class(class);
            } else {
                self.0.toasts.remove_css_class(class);
            }
        }
    }
    pub fn toast(&self, t: &str) {
        self.toast_while(t);
    }
    /// The same for something that takes a while: dismiss it when it is done, or what came of it waits behind it.
    pub fn toast_while(&self, t: &str) -> adw::Toast {
        // A long text wraps (a toast wider than the phone would stick out of the window).
        let toast = adw::Toast::new("");
        // Fewer characters a line when the text is large, or the message is measured wider than the screen,
        // too low for its lines, and the first and last line are cut off.
        let chars = (30.0 * 98304.0 / gtk::Settings::default().map_or(98304, |s| s.gtk_xft_dpi()).max(98304) as f64) as i32;
        let label = gtk::Label::builder().label(t).wrap(t.chars().count() > chars as usize).wrap_mode(gtk::pango::WrapMode::WordChar).max_width_chars(chars).justify(gtk::Justification::Center).build();
        toast.set_custom_title(Some(&label));
        toast.set_timeout(4);
        self.lift_toasts();
        // The same message again: once, or they wait for each other for as long as there are.
        if let Some((_, old)) = self.0.said.replace(Some((t.to_string(), toast.clone()))).filter(|(s, _)| s == t) {
            old.dismiss();
        }
        self.0.toasts.add_toast(toast.clone());
        toast
    }
    pub fn set_tabs(&self, s: Option<adw::ViewStack>) {
        self.0.tabs.replace(s);
    }
    pub fn is_home(&self) -> bool {
        *self.0.root.borrow() == "home"
    }
    /// Shows a main tab ("chats", "projects", "usage"), closing pushed screens.
    pub fn select_tab(&self, name: &str) {
        if !self.is_home() {
            return;
        }
        self.pop_to_root();
        // Not borrowed while switching: the tab's notify handlers run at once.
        let tabs = self.0.tabs.borrow().clone();
        if let Some(s) = tabs {
            s.set_visible_child_name(name);
        }
    }

    /// The right screen at the bottom of the stack: the tabs, or nothing behind the lock screen.
    pub fn show_root(&self) {
        let locked = lock::enabled() && !lock::is_open();
        let want = if locked && *self.0.root.borrow() != "home" { "locked" } else { "home" };
        if *self.0.root.borrow() == want {
            return;
        }
        self.0.root.replace(want.into());
        self.0.tabs.replace(None);
        let page = match want {
            // Nothing is built or loaded behind the lock screen until it's unlocked.
            "locked" => adw::NavigationPage::builder().title("AskCtrl").tag("locked").child(&gtk::Box::new(gtk::Orientation::Vertical, 0)).build(),
            _ => crate::ui::home::page(self),
        };
        self.0.nav.replace(&[page]);
        if want == "home" {
            crate::ui::home::after_start(self);
        }
    }

    /// Builds the first screen (and the lock screen over it when the app lock is on).
    pub fn start(&self) {
        crate::data::store::ask();
        // For tests on a device: ASKCTRL_IMPORT=export.json applies a backup (as Restore does, without asking).
        if let Some(text) = crate::hook!("ASKCTRL_IMPORT").ok().and_then(|f| std::fs::read_to_string(f).ok()) {
            if let Ok(e) = crate::data::backup::parse(&text) {
                let p = crate::data::prefs::update(|p| crate::data::backup::apply_settings(p, &e.settings));
                if !e.projects.is_empty() {
                    let _ = crate::data::store::replace_projects(e.projects.clone());
                }
                crate::theme::apply(&p.theme);
                crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
            }
        }
        self.show_root();
        if lock::enabled() && !lock::is_open() {
            crate::ui::lock::lock_screen(self);
        }
        // (The chats may be read only later, when the keyring answers.)
        let w = self.0.win.downgrade();
        crate::data::store::watch(&self.0.win, move |what| {
            if let Some(win) = w.upgrade().filter(|_| what == "all") {
                tell_unreadable(&win);
            }
        });
        tell_unreadable(self.widget());
        let me = self.clone();
        crate::saved::on_failure(move || {
            let now = me.widget().is_visible() && !(crate::data::lock::enabled() && !crate::data::lock::is_open());
            if now {
                me.toast(crate::i18n::t("This couldn't be saved. Is this phone's storage full?"));
            }
            now
        });
        crate::saved::later();
        // Long runs and large text (ASKCTRL_TEST_SOAK, ASKCTRL_TEST_FONT / CTRL_FONT_SCALE).
        #[cfg(feature = "testhooks")]
        {
            let mut steps: Vec<crate::ui::soak::Step> = vec![];
            for t in ["chats", "projects", "usage", "new", "models", "you", "settings", "providers", "provider/anthropic", "about-you", "search/a", "send/Hello there", "send/markdown", "app-lock"] {
                let w = self.clone();
                steps.push((t, Rc::new(move || crate::ui::open_target(&w, t))));
            }
            // The chats made so far, one after another.
            let w = self.clone();
            let n = std::cell::Cell::new(0usize);
            steps.push(("chat", Rc::new(move || {
                let ids: Vec<String> = crate::data::store::chats().iter().map(|c| c.id.clone()).collect();
                if !ids.is_empty() {
                    crate::ui::open_target(&w, &format!("chat/{}", ids[n.get() % ids.len()]));
                    n.set(n.get() + 1);
                }
            })));
            crate::ui::soak::start(&self.0.win, "ASKCTRL_TEST_SOAK", "ASKCTRL_TEST_FONT", steps);
        }
    }
}

/// Says once what of the app's own files couldn't be read.
pub fn tell_unreadable(win: &impl IsA<gtk::Widget>) {
    // Behind the app lock the note stays where it is: unlocking calls this again.
    if win.as_ref().downcast_ref::<adw::ApplicationWindow>().is_some_and(crate::ui::cover::shown) {
        return;
    }
    if crate::data::store::available() {
        match crate::data::store::take_unopened() {
            0 => {}
            n => {
                let d = adw::AlertDialog::new(Some(t("Some chats can't be opened")), Some(&f("Chats that are damaged, or that the key is gone of: {n}. They were not deleted, but AskCtrl can't show them.", &[("n", &n)])));
                d.add_response("ok", t("OK"));
                d.present(Some(win));
            }
        }
    }
    crate::ui::unreadable::tell(win, &[
        (crate::data::store::projects_file(), t("Projects: some may be missing. Your chats are still there.")),
        (crate::data::prefs::path(), t("Settings: some are back to what they were at the start. Check them.")),
        (crate::data::usage::path(), t("Usage counts: some may be missing.")),
        (crate::data::lock::lost_file(), t("App lock: what it saved was damaged, so the lock is off now. Set a PIN again.")),
    ]);
}
