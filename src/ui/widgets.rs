// SPDX-License-Identifier: GPL-3.0-only
//! Ctrl building blocks shared by every screen (Ui.kt, Ctrl.kt, Cards.kt): pages with a header,
//! groups of rows with a label and footer, switches, choices, confirmations, empty and error states,
//! chips, progress bars and the server chips.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::i18n::t;
use crate::ui::window::Window;

/// Space under a tab's content for the floating tab bar.
pub const BOTTOM_CLEARANCE: i32 = 92;

// ---------------------------------------------------------------- pages

/// Up to three lines at large text, two else, then "…". A word that alone is wider than the room gets smaller letters first,
/// and breaks only when they'd be too small.
fn fit_title(l: &gtk::Label, room: i32, least: f64) {
    use gtk::pango::{AttrFloat, AttrList, EllipsizeMode, WrapMode};
    l.set_attributes(None);
    if room <= 0 {
        return;
    }
    l.set_lines(if gtk::Settings::default().is_some_and(|s| s.gtk_xft_dpi() > 98304) { 3 } else { 2 });
    l.set_ellipsize(EllipsizeMode::None);
    l.set_wrap_mode(WrapMode::Word);
    let mut scale = 1.0;
    for _ in 0..3 {
        let word = l.measure(gtk::Orientation::Horizontal, -1).0;
        if word <= room {
            break;
        }
        scale = f64::max(scale * room as f64 / word as f64 * 0.98, least);
        let small = AttrList::new();
        small.insert(AttrFloat::new_scale(scale));
        l.set_attributes(Some(&small));
    }
    l.set_wrap_mode(WrapMode::WordChar);
    l.set_ellipsize(EllipsizeMode::End);
}

/// Text so large (above 1.35 times) that a longer text gets the lines it needs.
pub fn large_text() -> bool {
    gtk::Settings::default().map_or(98304, |s| s.gtk_xft_dpi()) > 98304 * 27 / 20
}

/// A title (in its [Slot](super::title_slot::Slot)) in a row that gives it the room it has over: two lines in it, a long word
/// in smaller letters ([fit_title]).
pub fn two_lines(title: &gtk::Label) {
    title.set_wrap(true);
    title.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
    title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    title.set_lines(2);
    // (It asks for next to nothing, so that what stands beside it keeps its own width.)
    title.set_max_width_chars(1);
    // (Once the row is laid out: a page that slides in has no width yet.)
    let fit = |l: &gtk::Label| {
        l.add_tick_callback(|l, _| match l.parent().map_or(0, |p| p.width()) {
            0 => gtk::glib::ControlFlow::Continue,
            room => {
                // (Never smaller than at the usual text size.)
                fit_title(l, room, 0.55);
                l.set_lines(2);
                gtk::glib::ControlFlow::Break
            }
        });
    };
    crate::ui::fit::when_sized(title, move |l, _| fit(l));
    title.connect_label_notify(move |l| {
        if l.is_mapped() {
            fit(l);
        }
    });
}

/// The title of a top bar keeps to the room that the bar's buttons leave ([fit_title]).
fn title_fits(title: &gtk::Label, bar: &adw::HeaderBar) {
    // (The bar's own padding, and the gaps between what stands in it.)
    fn beside(l: &gtk::Label, bar: &adw::HeaderBar) -> i32 {
        fn walk(w: &gtk::Widget, title: &gtk::Widget) -> i32 {
            if w == title || !w.is_visible() {
                return 0;
            }
            if w.is::<gtk::Button>() || w.is::<gtk::MenuButton>() {
                return w.measure(gtk::Orientation::Horizontal, -1).1 + 7;
            }
            let (mut sum, mut c) = (0, w.first_child());
            while let Some(x) = c {
                sum += walk(&x, title);
                c = x.next_sibling();
            }
            sum
        }
        walk(bar.upcast_ref(), l.upcast_ref()) + 52
    }
    let b = bar.downgrade();
    let again = move |l: &gtk::Label, width: i32| {
        if let Some(b) = b.upgrade().filter(|_| width > 0) {
            fit_title(l, width - beside(l, &b), 0.65);
        }
    };
    let b2 = again.clone();
    crate::ui::fit::when_sized(title, move |l, width| again(l, width));
    title.connect_label_notify(move |l| {
        if l.is_mapped() {
            b2(l, l.root().map_or(0, |r| r.width()));
        }
    });
}

/// A pushed screen: Android's ScreenTopBar (a 44 square back button with a thin edge, then the title
/// on the left in the system font, 20 semibold, actions on the right), `content` below (put it in
/// [scroll] yourself when it should scroll). The title follows the page's title. Returns the page and
/// its header (for actions: pack_end).
pub fn page(title: &str, content: &impl IsA<gtk::Widget>) -> (adw::NavigationPage, adw::HeaderBar) {
    let header = adw::HeaderBar::builder().show_back_button(false).show_start_title_buttons(false).show_end_title_buttons(false).css_classes(["ctrl-backbar"]).build();
    header.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
    let back = gtk::Button::builder().icon_name("go-previous-symbolic").tooltip_text(t("Back")).css_classes(["square-button"]).valign(gtk::Align::Center).action_name("navigation.pop").build();
    header.pack_start(&back);
    // A title that doesn't fit beside the buttons goes on in a second line (with large text a third) instead of being cut off.
    let lines = if gtk::Settings::default().is_some_and(|s| s.gtk_xft_dpi() > 98304) { 3 } else { 2 };
    let tl = gtk::Label::builder().label(title).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).lines(lines).ellipsize(gtk::pango::EllipsizeMode::End).valign(gtk::Align::Center).css_classes(["back-title"]).build();
    header.pack_start(&super::title_slot::Slot::around(&tl));
    title_fits(&tl, &header);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(content));
    let page = adw::NavigationPage::builder().title(if title.is_empty() { "AskCtrl" } else { title }).child(&tv).build();
    // Pages that learn their title later (a stop's name) set it on the page.
    page.connect_title_notify(move |p| tl.set_label(&p.title()));
    (page, header)
}

/// A light tick through feedbackd, like Android's haptic feedback (switches, tabs, the PIN pad).
pub fn haptic(event: &'static str) {
    crate::haptic::haptic(crate::app_id(), event);
}

/// A vertical box in a scrolled, width-clamped column (the usual screen body).
pub fn scroll(body: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let clamp = adw::Clamp::builder().maximum_size(720).tightening_threshold(560).child(body).build();
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&clamp).build()
}

/// A vertical box for a screen body, with the usual bottom padding.
pub fn column() -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_margin_bottom(24);
    b
}

/// Big tab title ("Movies").
pub fn tab_title(win: &crate::ui::window::Window, text: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(0.0).css_classes(["tab-title"]).ellipsize(gtk::pango::EllipsizeMode::End).build();
    crate::ui::room::only_with(win.widget(), &l);
    l
}

/// A section label (CtrlLabel): small, in the muted colour.
pub fn label(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).css_classes(["ctrl-label"]).ellipsize(gtk::pango::EllipsizeMode::End).build()
}

// ---------------------------------------------------------------- groups and rows

/// A group of rows: optional label above, a rounded list, optional footer below.
#[derive(Clone)]
pub struct Group {
    pub root: gtk::Box,
    pub list: gtk::ListBox,
    footer: gtk::Label,
}

impl Group {
    pub fn new(title: Option<&str>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // CtrlLabel: upper case, in the muted tone, 16 in from the card's edge.
        let title_l = label(title.unwrap_or(""));
        title_l.add_css_class("group-title");
        title_l.set_visible(title.is_some());
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
        list.add_css_class("group-body");
        let footer = gtk::Label::builder().wrap(true).xalign(0.0).css_classes(["group-footer"]).visible(false).build();
        root.append(&title_l);
        root.append(&list);
        root.append(&footer);
        root.set_margin_top(if title.is_some() { 0 } else { 10 });
        Self { root, list, footer }
    }
    pub fn with_footer(self, text: &str) -> Self {
        self.set_footer(Some(text));
        self
    }
    pub fn set_footer(&self, text: Option<&str>) {
        self.footer.set_label(text.unwrap_or(""));
        self.footer.set_visible(text.is_some_and(|t| !t.is_empty()));
    }
    /// Adds a row (any widget).
    pub fn add(&self, w: &impl IsA<gtk::Widget>) {
        self.list.append(w);
    }
}

/// A row's icon in its small rounded tile (GroupRow: 36, corners 12, icon 18, the raised tone).
pub fn row_tile(name: &str) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.add_css_class("row-tile");
    i.set_valign(gtk::Align::Center);
    i
}

fn prefix_icon(row: &adw::ActionRow, icon: Option<&str>) {
    if let Some(i) = icon {
        row.add_prefix(&row_tile(i));
    }
}

/// A row with a title and optional subtitle and icon. Not tappable.
pub fn row(title: &str, subtitle: Option<&str>, icon: Option<&str>) -> adw::ActionRow {
    let r = adw::ActionRow::builder().title(glib::markup_escape_text(title)).build();
    if let Some(s) = subtitle.filter(|s| !s.is_empty()) {
        r.set_subtitle(&glib::markup_escape_text(s));
    }
    r.set_subtitle_lines(4);
    prefix_icon(&r, icon);
    r
}

/// A tappable row with a chevron.
pub fn nav_row(title: &str, subtitle: Option<&str>, icon: Option<&str>, on: impl Fn() + 'static) -> adw::ActionRow {
    let r = row(title, subtitle, icon);
    r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    r.set_activatable(true);
    r.connect_activated(move |_| on());
    r
}

/// A tappable row without a chevron.
pub fn button_row(title: &str, subtitle: Option<&str>, icon: Option<&str>, on: impl Fn() + 'static) -> adw::ActionRow {
    let r = row(title, subtitle, icon);
    r.set_activatable(true);
    r.connect_activated(move |_| on());
    r
}

/// A switch row; `on` gets the new value when you flip it.
pub fn switch_row(title: &str, subtitle: Option<&str>, icon: Option<&str>, active: bool, on: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let r = adw::SwitchRow::builder().title(glib::markup_escape_text(title)).active(active).build();
    if let Some(s) = subtitle.filter(|s| !s.is_empty()) {
        r.set_subtitle(&glib::markup_escape_text(s));
    }
    if let Some(i) = icon {
        r.add_prefix(&row_tile(i));
    }
    r.connect_active_notify(move |r| {
        // A light tick when flipped, like the system switches (islandToggle).
        haptic(if r.is_active() { crate::haptic::ON } else { crate::haptic::OFF });
        on(r.is_active())
    });
    r
}

/// A row showing the current choice; tapping it opens [choose].
pub fn choice_row<T: Clone + PartialEq + 'static>(win: &Window, title: &str, icon: Option<&str>, options: Vec<(T, String)>, selected: T, on: impl Fn(T) + 'static) -> adw::ActionRow {
    let current = options.iter().find(|(v, _)| *v == selected).map(|(_, l)| l.clone()).unwrap_or_default();
    let r = row(title, Some(&current), icon);
    r.add_suffix(&gtk::Image::from_icon_name("pan-down-symbolic"));
    r.set_activatable(true);
    let state = Rc::new(RefCell::new(selected));
    let on = Rc::new(on);
    let (w, t2) = (win.clone(), title.to_string());
    r.connect_activated(move |row| {
        let (row, state, on, options) = (row.clone(), state.clone(), on.clone(), options.clone());
        let sel = state.borrow().clone();
        choose(&w, &t2, None, options.clone(), Some(sel), move |v| {
            row.set_subtitle(&glib::markup_escape_text(&options.iter().find(|(x, _)| *x == v).map(|(_, l)| l.clone()).unwrap_or_default()));
            state.replace(v.clone());
            on(v);
        });
    });
    r
}

// ---------------------------------------------------------------- dialogs

/// A bottom sheet / dialog listing `options`; the chosen one goes to `on` (ChoiceSheet).
pub fn choose<T: Clone + PartialEq + 'static>(win: &Window, title: &str, body: Option<&str>, options: Vec<(T, String)>, selected: Option<T>, on: impl Fn(T) + 'static) {
    let d = adw::Dialog::builder().title(title).content_width(360).build();
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let on = Rc::new(on);
    let mut group: Option<gtk::CheckButton> = None;
    for (v, l) in options {
        let r = adw::ActionRow::builder().title(glib::markup_escape_text(&l)).activatable(true).build();
        let check = gtk::CheckButton::new();
        if let Some(g) = &group {
            check.set_group(Some(g));
        } else {
            group = Some(check.clone());
        }
        check.set_active(selected.as_ref() == Some(&v));
        check.set_can_target(false);
        r.add_prefix(&check);
        let (d, on) = (d.clone(), on.clone());
        r.connect_activated(move |_| {
            d.close();
            on(v.clone());
        });
        list.append(&r);
    }
    let body_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body_box.set_margin_start(12);
    body_box.set_margin_end(12);
    body_box.set_margin_bottom(18);
    if let Some(b) = body {
        body_box.append(&gtk::Label::builder().label(b).wrap(true).xalign(0.0).css_classes(["dim-label"]).build());
    }
    body_box.append(&list);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(560).child(&body_box).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&sc));
    d.set_child(Some(&tv));
    d.present(Some(win.widget()));
}

/// Asks before doing something. `destructive` paints the confirm button red.
pub fn confirm(win: &Window, title: &str, body: Option<&str>, confirm_label: &str, destructive: bool, on: impl Fn() + 'static) {
    let d = adw::AlertDialog::new(Some(title), body);
    d.add_responses(&[("cancel", t("Cancel")), ("ok", confirm_label)]);
    d.set_response_appearance("ok", if destructive { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            on();
        }
    });
    d.present(Some(win.widget()));
}

/// Says something that is too long for a toast.
pub fn tell(win: &Window, title: &str, body: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(body));
    d.add_response("ok", t("OK"));
    d.present(Some(win.widget()));
}

/// Asks for a line of text.
pub fn prompt(win: &Window, title: &str, body: Option<&str>, initial: &str, placeholder: &str, confirm_label: &str, purpose: gtk::InputPurpose, on: impl Fn(String) + 'static) {
    prompt_again(win, title, body, initial, None, placeholder, confirm_label, purpose, on);
}

/// The same once more, with why what was typed (`initial`) can't be used.
#[allow(clippy::too_many_arguments)]
pub fn prompt_again(win: &Window, title: &str, body: Option<&str>, initial: &str, why: Option<&str>, placeholder: &str, confirm_label: &str, purpose: gtk::InputPurpose, on: impl Fn(String) + 'static) {
    let d = adw::AlertDialog::new(Some(title), body);
    let e = gtk::Entry::builder().text(initial).placeholder_text(placeholder).input_purpose(purpose).activates_default(true).build();
    crate::ui::hint::fits(&e);
    e.update_property(&[gtk::accessible::Property::Label(title)]);
    match why {
        None => d.set_extra_child(Some(&e)),
        Some(why) => {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
            b.append(&e);
            b.append(&gtk::Label::builder().label(why).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).css_classes(["error-text"]).build());
            d.set_extra_child(Some(&b));
        }
    }
    d.add_responses(&[("cancel", t("Cancel")), ("ok", confirm_label)]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    let e2 = e.clone();
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            on(e2.text().to_string());
        }
    });
    d.present(Some(win.widget()));
    e.grab_focus();
    if why.is_some() {
        // To go on with what you typed: while it opens, the dialog selects all of it, more than once, and the
        // next key would wipe it.
        let opened = std::time::Instant::now();
        e.add_tick_callback(move |e, _| {
            if e.selection_bounds().is_some() {
                let end = e.text().chars().count() as i32;
                e.select_region(end, end);
            }
            if opened.elapsed().as_millis() < 1000 { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
    }
}

// ---------------------------------------------------------------- states

/// A centred message with an icon and optional button (MessageView).
pub fn empty(icon: &str, title: &str, body: Option<&str>) -> adw::StatusPage {
    let s = adw::StatusPage::builder().icon_name(icon).title(title).build();
    if let Some(b) = body {
        s.set_description(Some(&glib::markup_escape_text(b)));
    }
    s.add_css_class("compact");
    s
}

pub fn empty_with_button(icon: &str, title: &str, body: Option<&str>, button: &str, on: impl Fn() + 'static) -> adw::StatusPage {
    let s = empty(icon, title, body);
    let b = gtk::Button::builder().label(button).halign(gtk::Align::Center).css_classes(["pill", "suggested-action"]).build();
    b.connect_clicked(move |_| on());
    s.set_child(Some(&b));
    s
}

// ---------------------------------------------------------------- small pieces

/// A wrapped body text label.
pub fn text(s: &str, css: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(s).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).build();
    for c in css {
        l.add_css_class(c);
    }
    l
}

/// The main call to action: accent fill, 52px tall.
pub fn cta(label: &str, icon: Option<&str>, on: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = gtk::Button::builder().css_classes(["cta"]).build();
    match icon {
        Some(i) => b.set_child(Some(&adw::ButtonContent::builder().label(label).icon_name(i).build())),
        None => b.set_label(label),
    }
    crate::ui::fit::button(&b);
    b.connect_clicked(on);
    b
}

/// A row of toggle chips, one per item, exactly one checked (server chips, filter chips).
pub fn chips<T: Clone + PartialEq + 'static>(items: Vec<(T, String)>, selected: Option<T>, on: impl Fn(T) + 'static) -> gtk::ScrolledWindow {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    b.add_css_class("filter-chips");
    b.set_margin_start(14);
    b.set_margin_end(14);
    b.set_margin_top(4);
    b.set_margin_bottom(6);
    let on = Rc::new(on);
    let mut first: Option<gtk::ToggleButton> = None;
    for (v, l) in items {
        let tb = gtk::ToggleButton::builder().label(l).build();
        if let Some(f) = &first {
            tb.set_group(Some(f));
        } else {
            first = Some(tb.clone());
        }
        tb.set_active(selected.as_ref() == Some(&v));
        let on = on.clone();
        tb.connect_toggled(move |tb| {
            if tb.is_active() {
                on(v.clone());
            }
        });
        b.append(&tb);
    }
    gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::Automatic).child(&b).build()
}

/// Saves what is typed in `tv` shortly after the last key, and at once when `page` or the window goes.
pub fn saved_while_typing(tv: &gtk::TextView, page: &adw::NavigationPage, save: impl Fn(String) + 'static) {
    let waiting: Rc<std::cell::Cell<u32>> = Rc::default();
    let last: Rc<std::cell::Cell<u32>> = Rc::default();
    let now: Rc<dyn Fn()> = {
        // (Weak: the buffer keeps this, through its own handler below.)
        let (b, waiting) = (tv.buffer().downgrade(), waiting.clone());
        Rc::new(move || {
            let Some(b) = b.upgrade() else { return };
            if waiting.replace(0) != 0 {
                save(b.text(&b.start_iter(), &b.end_iter(), false).to_string());
            }
        })
    };
    let (n2, last2) = (now.clone(), last);
    tv.buffer().connect_changed(move |_| {
        let n = last2.get().wrapping_add(1).max(1);
        last2.set(n);
        waiting.set(n);
        let (now, waiting) = (n2.clone(), waiting.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
            if waiting.get() == n {
                now();
            }
        });
    });
    let n2 = now.clone();
    page.connect_hiding(move |_| n2());
    tv.connect_unmap(move |_| now());
}

/// Opens a web link in the browser.
pub fn open_url(win: &Window, url: &str) {
    crate::ui::lock::expect_return();
    let launcher = gtk::UriLauncher::new(url);
    launcher.launch(Some(win.widget()), gtk::gio::Cancellable::NONE, |_| {});
}

// ---------------------------------------------------------------- more pieces

/// Before a part is built again: without this GTK gives the focus of a tapped button that goes to the first button of
/// the page, and the page jumps there.
pub fn let_go(part: &impl IsA<gtk::Widget>) {
    if let Some(root) = part.root().filter(|r| r.focus().is_some_and(|w| w.is_ancestor(part))) {
        root.set_focus(None::<&gtk::Widget>);
    }
}

/// Removes every child of a box.
/// Empties `b` for good: the removed content is released (its handlers often hold it, so it would
/// otherwise stay in memory every time a list is built again).
pub fn clear(b: &gtk::Box) {
    let_go(b);
    while let Some(c) = b.first_child() {
        b.remove(&c);
        crate::ui::release::removed(&c);
    }
}

/// A whole row you can tap (any content), flat, full width.
pub fn row_button(child: &impl IsA<gtk::Widget>, on: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::builder().child(child).css_classes(["flat", "row-button"]).hexpand(true).build();
    b.connect_clicked(move |_| on());
    b
}

/// A 44px square button (refresh, close, map): surface fill and a hairline border.
pub fn square_button(icon: &str, tooltip: &str, on: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = gtk::Button::builder().icon_name(icon).tooltip_text(tooltip).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    b.connect_clicked(on);
    b
}

/// An outlined secondary button with an optional icon.
pub fn secondary(label: &str, icon: Option<&str>, on: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = gtk::Button::builder().css_classes(["secondary"]).build();
    match icon {
        Some(i) => b.set_child(Some(&adw::ButtonContent::builder().label(label).icon_name(i).build())),
        None => b.set_label(label),
    }
    crate::ui::fit::button(&b);
    b.connect_clicked(on);
    b
}

/// Calls `tick` every `every` seconds while `owner` is on screen (and once when it comes back after
/// longer), until `owner` is gone. The departure boards refresh this way only while you look at them.
pub fn every(owner: &impl IsA<gtk::Widget>, every: u32, tick: impl Fn() + 'static) {
    let weak = owner.upcast_ref::<gtk::Widget>().downgrade();
    let tick = Rc::new(tick);
    let last = Rc::new(std::cell::Cell::new(crate::data::store::now()));
    {
        let (tick, last) = (tick.clone(), last.clone());
        owner.upcast_ref::<gtk::Widget>().connect_map(move |_| {
            if crate::data::store::now() - last.get() >= every as i64 {
                last.set(crate::data::store::now());
                tick();
            }
        });
    }
    glib::timeout_add_seconds_local(every, move || {
        let Some(w) = weak.upgrade() else { return glib::ControlFlow::Break };
        let visible = w.is_mapped() && w.root().and_downcast::<gtk::Window>().is_some_and(|r| r.is_visible());
        if visible && !crate::data::lock::enabled_and_locked() {
            last.set(crate::data::store::now());
            tick();
        }
        glib::ControlFlow::Continue
    });
}

/// A ⋮ menu: each item is (label, destructive, action).
pub fn menu_button(items: Vec<(String, bool, Rc<dyn Fn()>)>) -> gtk::MenuButton {
    let pop = menu_popover(items);
    gtk::MenuButton::builder().icon_name("view-more-symbolic").popover(&pop).css_classes(["flat"]).valign(gtk::Align::Center).tooltip_text(t("More")).build()
}

thread_local! {
    static MENU: std::cell::RefCell<glib::WeakRef<gtk::Popover>> = std::cell::RefCell::new(glib::WeakRef::new());
    static AFTER_MENU: std::cell::RefCell<Vec<std::rc::Weak<dyn Fn()>>> = const { std::cell::RefCell::new(vec![]) };
    static PRESSED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Sees when a finger or a mouse button goes down on the window and up again, and takes nothing.
pub fn watch_press(win: &impl IsA<gtk::Widget>) {
    use gtk::gdk::EventType::*;
    let c = gtk::EventControllerLegacy::new();
    c.set_propagation_phase(gtk::PropagationPhase::Capture);
    c.connect_event(|_, e| {
        match e.event_type() {
            ButtonPress | TouchBegin => PRESSED.set(Some(std::time::Instant::now())),
            ButtonRelease | TouchEnd | TouchCancel => {
                PRESSED.set(None);
                draw_waiting();
            }
            _ => {}
        }
        glib::Propagation::Proceed
    });
    win.add_controller(c);
}

/// What waited for the menu or the finger, once the click itself is dealt with. That takes a moment: a switch slides over
/// first and only then says that it was tapped, and one that is gone by then says nothing. 300 ms are enough for that.
fn draw_waiting() {
    glib::timeout_add_local_once(std::time::Duration::from_millis(300), || {
        for draw in AFTER_MENU.with(|l| l.take()) {
            if let Some(draw) = draw.upgrade() {
                after_menu(&draw);
            }
        }
    });
}

/// Runs `draw`, which makes a list's rows anew: now, or as soon as the open menu is gone and no finger is down.
/// (The menu would go with its row, and so would the button under the finger: that tap did nothing.)
pub fn after_menu(draw: &Rc<dyn Fn()>) {
    // (Asked of the menu itself: nothing that could stay set when it goes with its page or under the lock.)
    // (A finger that never went up, as far as the window saw, doesn't hold the page for longer than 15 s.)
    let pressed = PRESSED.get().is_some_and(|t| t.elapsed().as_secs() < 15);
    if !pressed && !MENU.with(|m| m.borrow().upgrade()).is_some_and(|p| p.is_visible() && p.is_mapped()) {
        return draw();
    }
    let draw = Rc::downgrade(draw);
    AFTER_MENU.with(|l| {
        let mut l = l.borrow_mut();
        if !l.iter().any(|d| d.ptr_eq(&draw)) {
            l.push(draw);
        }
    });
}

/// A popover with one flat button per item (label, destructive, action).
pub fn menu_popover(items: Vec<(String, bool, Rc<dyn Fn()>)>) -> gtk::Popover {
    let pop = gtk::Popover::new();
    pop.connect_map(|p| MENU.with(|m| m.borrow().set(Some(p))));
    pop.connect_unmap(|_| draw_waiting());
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    for (label, destructive, on) in items {
        let btn = gtk::Button::builder().css_classes(["flat"]).build();
        let l = gtk::Label::builder().label(&label).xalign(0.0).build();
        if destructive {
            l.add_css_class("error-text");
        }
        btn.set_child(Some(&l));
        let p = pop.clone();
        btn.connect_clicked(move |_| {
            p.popdown();
            on();
        });
        b.append(&btn);
    }
    crate::ui::menus::fill(&pop, &b);
    pop.connect_map(move |p| lines_fit(&b, p.root().map_or(0, |r| r.width())));
    pop
}

/// Smaller letters for the lines of a menu that would be wider than the window (large text): their beginning was off the screen.
fn lines_fit(b: &gtk::Box, width: i32) {
    let mut c = b.first_child();
    while let Some(x) = c {
        if let Some(l) = x.first_child().and_downcast::<gtk::Label>() {
            l.set_attributes(None);
            // (The menu's own edges and the button's.)
            let (wide, room) = (l.measure(gtk::Orientation::Horizontal, -1).1, width - 72);
            if width > 0 && wide > room {
                let small = gtk::pango::AttrList::new();
                small.insert(gtk::pango::AttrFloat::new_scale(f64::max(room as f64 / wide as f64, 0.55)));
                l.set_attributes(Some(&small));
            }
        }
        c = x.next_sibling();
    }
}

/// A text view knows how tall its text is only once it has its width, and what it stands in doesn't ask again: after the
/// screen was turned, the last lines of a text were gone or had a gap below them. So it asks when its width changes.
pub fn follows_width(view: &gtk::TextView) {
    use gtk::prelude::*;
    let Some(a) = view.hadjustment() else { return };
    let (width, view) = (std::cell::Cell::new(0.0), view.downgrade());
    a.connect_page_size_notify(move |a| {
        let before = width.replace(a.page_size());
        if let (Some(v), true) = (view.upgrade(), before != a.page_size()) {
            // (After this layout.)
            v.add_tick_callback(|v, _| {
                v.queue_resize();
                gtk::glib::ControlFlow::Break
            });
        }
    });
}
