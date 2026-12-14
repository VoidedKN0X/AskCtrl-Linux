// SPDX-License-Identifier: GPL-3.0-only
//! Today, Hourly, Daily and Places on the floating tab bar; the profile button at the top right opens
//! You. The weather tabs share a header: the place (tap to switch), when it was updated, refresh.

use std::cell::RefCell;

use adw::prelude::*;

use crate::data::places;
use crate::i18n::{f, t};
use crate::ui::widgets;
use crate::ui::window::Window;
use crate::weather;

thread_local! {
    /// A launch request (notification, app menu) waiting for the tabs to be shown.
    static PENDING: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The profile button, top right on every tab.
fn avatar(win: &Window) -> gtk::Widget {
    let b = gtk::Button::builder().icon_name("sky-person-symbolic").tooltip_text(t("You")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    let w = win.clone();
    b.connect_clicked(move |_| crate::ui::you::open(&w));
    b.upcast()
}

/// The top row of a tab: "AskCtrl" wordmark, optional buttons, the profile button.
pub fn top_row(win: &Window, trailing: &[gtk::Widget]) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_margin_start(20);
    row.set_margin_end(20);
    row.set_margin_top(12);
    row.set_size_request(-1, 44);
    let mark = gtk::Label::builder().label("AskCtrl").css_classes(["ctrl-wordmark"]).xalign(0.0).hexpand(true).build();
    row.append(&mark);
    for w in trailing {
        row.append(w);
    }
    row.append(&avatar(win));
    row
}

/// Refreshes the place on screen (and says so when it fails and you asked).
pub fn refresh_selected(win: &Window, force: bool) {
    let Some(p) = places::selected() else { return };
    let w = win.clone();
    let id = p.id.clone();
    weather::refresh(&id, force, move |ok| {
        if !ok && force {
            if let Some(e) = weather::state(&p.id).error {
                w.toast(&e);
            }
        }
    });
}

/// The header of the weather tabs: wordmark, refresh and profile; the place's name (tap to switch)
/// with when it was updated, or why it couldn't be.
pub fn weather_header(win: &Window) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let refresh = widgets::square_button("view-refresh-symbolic", t("Refresh"), {
        let w = win.clone();
        move |_| refresh_selected(&w, true)
    });
    let spinner = adw::Spinner::builder().width_request(20).height_request(20).valign(gtk::Align::Center).visible(false).build();
    b.append(&top_row(win, &[spinner.clone().upcast(), refresh.clone().upcast()]));
    let title_btn = gtk::Button::builder().css_classes(["flat", "place-switch"]).halign(gtk::Align::Start).build();
    let tb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let title = gtk::Label::builder().xalign(0.0).css_classes(["tab-title-inline"]).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let here_icon = gtk::Image::builder().icon_name("sky-near-me-symbolic").css_classes(["accent-icon"]).visible(false).build();
    tb.append(&here_icon);
    tb.append(&title);
    tb.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
    title_btn.set_child(Some(&tb));
    title_btn.set_margin_start(12);
    title_btn.set_margin_end(20);
    {
        let w = win.clone();
        title_btn.connect_clicked(move |_| pick_place(&w));
    }
    b.append(&title_btn);
    let sub = gtk::Label::builder().xalign(0.0).css_classes(["updated"]).ellipsize(gtk::pango::EllipsizeMode::End).margin_start(20).margin_end(20).margin_bottom(8).build();
    b.append(&sub);
    let update = {
        let (title, sub, spinner, refresh, here_icon, title_btn) = (title.clone(), sub.clone(), spinner.clone(), refresh.clone(), here_icon.clone(), title_btn.clone());
        move || {
            let Some(p) = places::selected() else {
                title_btn.set_visible(false);
                sub.set_visible(false);
                refresh.set_visible(false);
                spinner.set_visible(false);
                return;
            };
            title_btn.set_visible(true);
            sub.set_visible(true);
            refresh.set_visible(true);
            title.set_label(&p.title());
            here_icon.set_visible(p.is_here());
            let s = weather::state(&p.id);
            spinner.set_visible(s.loading);
            refresh.set_sensitive(!s.loading);
            let text = match (&s.error, &s.forecast) {
                (Some(e), Some(fc)) => f("Offline · {when} · {error}", &[("when", &crate::time::ago(fc.fetched)), ("error", e)]),
                (Some(e), None) => e.clone(),
                (None, Some(fc)) => f("Updated {when} · {source}", &[("when", &crate::time::ago(fc.fetched)), ("source", &source_name(&fc.source))]),
                (None, None) if s.loading => t("Loading the forecast…").into(),
                _ => String::new(),
            };
            sub.set_label(&text);
            if s.error.is_some() {
                sub.add_css_class("error-text");
            } else {
                sub.remove_css_class("error-text");
            }
        }
    };
    update();
    let u = update.clone();
    places::watch(&b, move || u());
    let u = update.clone();
    weather::watch(&b, move |_| u());
    // "Updated 5 min ago" moves on.
    widgets::every(&b, 60, update);
    b
}

pub fn source_name(s: &str) -> String {
    match s {
        "met" => "MET Norway".into(),
        _ => "Open-Meteo".into(),
    }
}

/// The place switcher: every place, then "Manage places".
pub fn pick_place(win: &Window) {
    let ps = places::get();
    if ps.places.is_empty() {
        crate::ui::places::open_search(win);
        return;
    }
    let mut opts: Vec<(String, String)> = ps.places.iter().map(|p| (p.id.clone(), p.title())).collect();
    opts.push(("__manage".into(), t("Manage places").into()));
    let w = win.clone();
    widgets::choose(win, t("Places"), None, opts, Some(ps.selected.clone()), move |id| {
        if id == "__manage" {
            w.select_tab("places");
        } else {
            places::select(&id);
        }
    });
}

/// The floating tab bar: a pill only as wide as its tabs, centred. The selected tab shows its icon
/// and name on a soft block of a deeper accent tone; the others just their icon.
fn tab_bar(stack: &adw::ViewStack, tabs: &[(&'static str, &'static str, &'static str)]) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bar.add_css_class("ctrl-tabbar");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    let mut parts: Vec<(&'static str, gtk::Button, gtk::Image, gtk::Label)> = vec![];
    for (name, title, icon_name) in tabs {
        let img = gtk::Image::from_icon_name(icon_name);
        let label = gtk::Label::builder().label(*title).css_classes(["ctrl-tab-label"]).build();
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.set_halign(gtk::Align::Center);
        inner.append(&img);
        inner.append(&label);
        let b = gtk::Button::builder().child(&inner).css_classes(["ctrl-tab"]).tooltip_text(*title).build();
        b.update_property(&[gtk::accessible::Property::Label(title)]);
        let (st, n) = (stack.clone(), *name);
        b.connect_clicked(move |_| {
            if st.visible_child_name().as_deref() != Some(n) {
                widgets::haptic("button-pressed");
            }
            st.set_visible_child_name(n);
        });
        bar.append(&b);
        parts.push((name, b, img, label));
    }
    let update = move |st: &adw::ViewStack| {
        let cur = st.visible_child_name();
        for (name, b, img, label) in &parts {
            let sel = cur.as_deref() == Some(*name);
            if sel {
                b.add_css_class("selected");
            } else {
                b.remove_css_class("selected");
            }
            img.set_pixel_size(if sel { 20 } else { 22 });
            label.set_visible(sel);
            b.set_has_tooltip(!sel);
        }
    };
    update(stack);
    stack.connect_visible_child_name_notify(update);
    bar
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let stack = adw::ViewStack::new();
    let tabs: [(&str, &str, &str); 4] = [
        ("today", t("Today"), "weather-few-clouds-symbolic"),
        ("hourly", t("Hourly"), "sky-schedule-symbolic"),
        ("daily", t("Daily"), "x-office-calendar-symbolic"),
        ("places", t("Places"), "mark-location-symbolic"),
    ];
    for (name, title, icon) in tabs {
        let content = match name {
            "today" => crate::ui::today::tab(win),
            "hourly" => crate::ui::hourly::tab(win),
            "daily" => crate::ui::daily::tab(win),
            _ => crate::ui::places::tab(win),
        };
        let tv = adw::ToolbarView::new();
        tv.set_top_bar_style(adw::ToolbarStyle::Flat);
        tv.set_content(Some(&content));
        stack.add_titled_with_icon(&tv, Some(name), title, icon);
    }
    let bar = tab_bar(&stack, &tabs);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    overlay.add_overlay(&bar);
    win.set_tabs(Some(stack.clone()));
    let tv = adw::ToolbarView::new();
    let h = adw::HeaderBar::builder().show_title(false).build();
    h.set_visible(false);
    tv.add_top_bar(&h);
    tv.set_content(Some(&overlay));
    // Tablets and foldables: the tabs move to a header, the floating bar goes.
    let wide = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 700.0, adw::LengthUnit::Sp));
    wide.add_setter(&bar, "visible", Some(&false.to_value()));
    wide.add_setter(&h, "visible", Some(&true.to_value()));
    let top = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();
    h.set_title_widget(Some(&top));
    h.set_show_title(true);
    win.widget().add_breakpoint(wide);
    // Showing a place that hasn't been refreshed in a while: refresh it.
    {
        let w = win.clone();
        places::watch(&tv, move || refresh_selected(&w, false));
        let w = win.clone();
        widgets::every(&tv, 300, move || refresh_selected(&w, false));
    }
    adw::NavigationPage::builder().title("AskCtrl").tag("home").child(&tv).build()
}

/// Something to open once the tabs are shown (after the lock screen).
pub fn request_launch(target: &str) {
    PENDING.with(|p| p.replace(Some(target.to_string())));
    if let Some(w) = Window::current() {
        run_pending(&w);
    }
}

pub fn run_pending(win: &Window) {
    if !win.is_home() || crate::data::lock::enabled_and_locked() {
        return;
    }
    if let Some(target) = PENDING.with(|p| p.borrow_mut().take()) {
        let w = win.clone();
        gtk::glib::idle_add_local_once(move || crate::ui::open_target(&w, &target));
    }
}

/// Runs what was waiting for the tabs: a launch request, the first refresh, and the test hooks.
pub fn after_start(win: &Window) {
    run_pending(win);
    refresh_selected(win, false);
    // For checking screens on a device: ASKCTRL_TAB=daily, ASKCTRL_PAGE=you|settings|air|day/2|…
    if let Ok(t) = std::env::var("ASKCTRL_TAB") {
        win.select_tab(&t);
    }
    // Several, a few seconds apart: ASKCTRL_PAGE=settings,you.
    if let Ok(p) = std::env::var("ASKCTRL_PAGE") {
        for (i, target) in p.split(',').map(str::to_string).enumerate() {
            let w = win.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(300 + 6000 * i as u64), move || crate::ui::open_target(&w, &target));
        }
    }
}
