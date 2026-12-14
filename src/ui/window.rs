// SPDX-License-Identifier: GPL-3.0-only
//! The one window: the tabs with pushed screens on top, toasts, and the app lock watching when you
//! leave and come back.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::data::lock;

#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    win: adw::ApplicationWindow,
    nav: adw::NavigationView,
    toasts: adw::ToastOverlay,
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
            .height_request(294)
            .content(&toasts)
            .build();
        // With the background check on, closing the window keeps AskCtrl running without it.
        win.connect_close_request(|w| {
            crate::ui::lock::on_background();
            if crate::notify::keeps_running() {
                w.set_visible(false);
                gtk::glib::Propagation::Stop
            } else {
                gtk::glib::Propagation::Proceed
            }
        });
        win.connect_is_active_notify(|w| {
            if w.is_active() {
                crate::ui::lock::on_foreground();
            } else {
                crate::ui::lock::on_background();
            }
        });
        let this = Self(Rc::new(Inner { win, nav, toasts, tabs: RefCell::new(None), root: RefCell::new(String::new()) }));
        CURRENT.with(|c| c.replace(Some(this.clone())));
        this
    }

    pub fn current() -> Option<Window> {
        CURRENT.with(|c| c.borrow().clone())
    }
    pub fn present(&self) {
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
    pub fn toast(&self, t: &str) {
        let toast = adw::Toast::new(&gtk::glib::markup_escape_text(t));
        toast.set_timeout(4);
        self.0.toasts.add_toast(toast);
    }
    pub fn set_tabs(&self, s: Option<adw::ViewStack>) {
        self.0.tabs.replace(s);
    }
    pub fn is_home(&self) -> bool {
        *self.0.root.borrow() == "home"
    }
    /// Shows a main tab ("today", "hourly", "daily", "places"), closing pushed screens.
    pub fn select_tab(&self, name: &str) {
        if !self.is_home() {
            return;
        }
        self.pop_to_root();
        if let Some(s) = self.0.tabs.borrow().as_ref() {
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
        // For tests on a device: ASKCTRL_IMPORT=export.json applies a backup (as Restore does, without asking).
        if let Some(text) = std::env::var("ASKCTRL_IMPORT").ok().and_then(|f| std::fs::read_to_string(f).ok()) {
            if let Ok(e) = crate::data::backup::parse(&text) {
                crate::data::places::update(|d| crate::data::backup::apply_places(d, &e));
                let p = crate::data::prefs::update(|p| crate::data::backup::apply_settings(p, &e.settings));
                crate::theme::apply(&p.theme);
                crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
            }
        }
        self.show_root();
        if lock::enabled() && !lock::is_open() {
            crate::ui::lock::lock_screen(self);
        }
    }
}
