// SPDX-License-Identifier: GPL-3.0-only
//! Chats, Projects and Usage on the floating tab bar; the profile button at the top right opens You.

use std::cell::RefCell;

use adw::prelude::*;

use crate::i18n::t;
use crate::ui::widgets;
use crate::ui::window::Window;

thread_local! {
    /// A launch request (command line, app menu) waiting for the tabs to be shown.
    static PENDING: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The profile button, top right on every tab.
fn avatar(win: &Window) -> gtk::Widget {
    let b = gtk::Button::builder().icon_name("askctrl-person-symbolic").tooltip_text(t("You")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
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
        // Shortens (…) before the floating bar gets wider than the screen (large text, long translations).
        let label = gtk::Label::builder().label(*title).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["ctrl-tab-label"]).build();
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.set_halign(gtk::Align::Center);
        inner.append(&img);
        inner.append(&label);
        let b = gtk::Button::builder().child(&inner).css_classes(["ctrl-tab"]).tooltip_text(*title).build();
        b.update_property(&[gtk::accessible::Property::Label(title)]);
        let (st, n) = (stack.clone(), *name);
        b.connect_clicked(move |_| {
            if st.visible_child_name().as_deref() != Some(n) {
                widgets::haptic(crate::haptic::TOUCH);
            } else if let Some(page) = st.visible_child() {
                // The tab you are on: back to the top of its list.
                to_top(&page);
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
    // (Each tab as high as it needs to be, not as the highest of them.)
    stack.set_vhomogeneous(false);
    let tabs: [(&str, &str, &str); 3] = [("chats", t("Chats"), "askctrl-chat-symbolic"), ("projects", t("Projects"), "folder-symbolic"), ("usage", t("Usage"), "askctrl-chart-symbolic")];
    for (name, title, icon) in tabs {
        let content = match name {
            "chats" => crate::ui::chats::tab(win),
            "projects" => crate::ui::projects::tab(win),
            _ => crate::ui::usage::tab(win),
        };
        let tv = adw::ToolbarView::new();
        tv.set_top_bar_style(adw::ToolbarStyle::Flat);
        tv.set_content(Some(&content));
        stack.add_titled_with_icon(&tv, Some(name), title, icon);
    }
    let bar = tab_bar(&stack, &tabs);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    // The page scrolls on under the bar, blurred (blurbar.rs, like Android's blur behind CtrlBottomBar).
    let bar_blur = crate::ui::blurbar::BlurBar::new(&bar, &stack, 999.0, false);
    bar_blur.set_halign(gtk::Align::Center);
    bar_blur.set_valign(gtk::Align::End);
    overlay.add_overlay(&bar_blur);
    crate::ui::room::bar(win.widget(), &bar_blur);
    // ASKCTRL_TEST_FRAMES=<s> (test builds): measures scrolling under the bar.
    #[cfg(feature = "testhooks")]
    crate::ui::frametest::schedule(&stack, "ASKCTRL_TEST_FRAMES");
    // "New chat", floating above the tab bar on the right (on Chats).
    let fab = widgets::cta(t("New chat"), Some("list-add-symbolic"), {
        let w = win.clone();
        move |_| crate::ui::chat::new_chat(&w, None)
    });
    fab.add_css_class("fab");
    fab.set_halign(gtk::Align::End);
    fab.set_valign(gtk::Align::End);
    fab.set_margin_end(20);
    fab.set_margin_bottom(88);
    overlay.add_overlay(&fab);
    crate::ui::room::bar(win.widget(), &fab);
    {
        let fab = fab.clone();
        stack.connect_visible_child_name_notify(move |s| fab.set_visible(s.visible_child_name().as_deref() == Some("chats")));
    }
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
    // On a phone on its side "New chat" would cover the first row: with room beside the bar it stands next to it, down at the edge.
    let beside = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 780.0, adw::LengthUnit::Px));
    beside.add_setter(&fab, "margin-bottom", Some(&20.to_value()));
    wide.add_setter(&fab, "margin-bottom", Some(&20.to_value()));
    let top = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();
    h.set_title_widget(Some(&top));
    h.set_show_title(true);
    // (The last one that holds counts.)
    win.widget().add_breakpoint(beside);
    win.widget().add_breakpoint(wide);
    adw::NavigationPage::builder().title("AskCtrl").tag("home").child(&tv).build()
}

/// Something to open once the tabs are shown (after the lock screen). Only the last one: any program can ask.
pub fn request_launch(target: &str) {
    PENDING.with(|p| p.replace(Some(target.to_string())));
    if let Some(w) = Window::current() {
        run_pending(&w);
    }
}

pub fn run_pending(win: &Window) {
    if !win.is_home() || crate::ui::lock::shut() {
        return;
    }
    if let Some(target) = PENDING.with(|p| p.take()) {
        let w = win.clone();
        gtk::glib::idle_add_local_once(move || crate::ui::open_target(&w, &target));
    }
}

/// Runs what was waiting for the tabs: a launch request and the test hooks.
pub fn after_start(win: &Window) {
    run_pending(win);
    // For checking screens on a device: ASKCTRL_TAB=projects, ASKCTRL_PAGE=you|settings|chat/<id>|…
    if let Ok(t) = crate::hook!("ASKCTRL_TAB") {
        win.select_tab(&t);
    }
    // Several, a few seconds apart: ASKCTRL_PAGE=settings,you (ASKCTRL_PAGE_GAP milliseconds, 6000).
    if let Ok(p) = crate::hook!("ASKCTRL_PAGE") {
        let gap: u64 = crate::hook!("ASKCTRL_PAGE_GAP").ok().and_then(|s| s.parse().ok()).unwrap_or(6000);
        for (i, target) in p.split(',').map(str::to_string).enumerate() {
            let w = win.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(300 + gap * i as u64), move || crate::ui::open_target(&w, &target));
        }
    }
}

/// Scrolls the tab's main list back to its top (a tap on the tab that is already open): the first
/// scrolled list on screen under `page` that isn't at its top. Animated over a quarter of a second;
/// at once when animations are off or the way is long. At the top already: nothing happens.
fn to_top(page: &gtk::Widget) {
    use adw::prelude::*;
    let mut queue = std::collections::VecDeque::from([page.clone()]);
    while let Some(w) = queue.pop_front() {
        if !w.is_mapped() {
            continue;
        }
        if let Some(sc) = w.downcast_ref::<gtk::ScrolledWindow>() {
            let adj = sc.vadjustment();
            let from = adj.value();
            if from > adj.lower() {
                let animate = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations()) && from - adj.lower() < 20.0 * adj.page_size().max(1.0);
                if animate {
                    let (a2, to) = (adj.clone(), adj.lower());
                    let target = adw::CallbackAnimationTarget::new(move |v| a2.set_value(v));
                    adw::TimedAnimation::builder().widget(sc).value_from(from).value_to(to).duration(250).easing(adw::Easing::EaseOutCubic).target(&target).build().play();
                } else {
                    adj.set_value(adj.lower());
                }
                return;
            }
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            queue.push_back(x);
        }
    }
}
