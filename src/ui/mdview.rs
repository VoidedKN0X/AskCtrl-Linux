// SPDX-License-Identifier: GPL-3.0-only
//! Markdown on screen: each block of [askcore::md] becomes widgets (labels with Pango markup, code
//! cards with colours and a copy button, tables in a sideways-scrolling grid, maths shown simply).
//! While an answer streams in, only the blocks that changed are built again.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use askcore::md::{self, Align, Block};
use askcore::{highlight, latex};

use crate::i18n::t;

pub struct MdView {
    pub root: gtk::Box,
    blocks: RefCell<Vec<Block>>,
    widgets: RefCell<Vec<gtk::Widget>>,
    dark: RefCell<bool>,
}

fn style(dark: bool) -> md::Style {
    let pal = crate::theme::palette();
    if dark {
        md::Style { code_bg: "#2B2928".into(), code_fg: "#EDEBE9".into(), link: pal.accent_text.hex() }
    } else {
        md::Style { code_bg: "#E9E6E3".into(), code_fg: "#1C1A19".into(), link: pal.accent_text.hex() }
    }
}

/// Opens links in the browser (and tells the app lock it's a short trip). To be called after the label got its text.
fn link_label(l: &gtk::Label) {
    l.connect_activate_link(|l, uri| {
        crate::ui::lock::expect_return();
        let launcher = gtk::UriLauncher::new(uri);
        launcher.launch(l.root().and_downcast_ref::<gtk::Window>(), gtk::gio::Cancellable::NONE, |_| {});
        gtk::glib::Propagation::Stop
    });
    crate::ui::links::free(l);
}

fn text_label(markup: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).hexpand(true).build();
    l.set_markup(markup);
    for c in classes {
        l.add_css_class(c);
    }
    link_label(&l);
    l
}

fn copy_text(w: &impl IsA<gtk::Widget>, text: &str) {
    w.clipboard().set_text(text);
    if let Some(win) = crate::ui::window::Window::current() {
        win.toast(t("Copied"));
    }
}

fn code_card(lang: &str, text: &str, dark: bool) -> gtk::Widget {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("md-code");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    head.add_css_class("md-code-head");
    head.append(&gtk::Label::builder().label(if lang.is_empty() { "code" } else { lang }).xalign(0.0).hexpand(true).css_classes(["md-code-lang"]).build());
    let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").tooltip_text(t("Copy code")).css_classes(["flat", "md-code-copy"]).build();
    let code = text.to_string();
    copy.connect_clicked(move |b| copy_text(b, &code));
    head.append(&copy);
    card.append(&head);
    let l = gtk::Label::builder().xalign(0.0).yalign(0.0).css_classes(["md-code-text"]).build();
    l.set_markup(&highlight::markup(text, lang, dark));
    let sc = gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::Automatic).propagate_natural_height(true).child(&l).build();
    card.append(&sc);
    card.upcast()
}

/// Long cells wrap at 28 characters; short ones stay on one line. The table scrolls sideways, so
/// its height is measured without a width: a wrapping cell then counts at its narrowest (one word a
/// line), which left empty rows' worth of space under the table. With a cell's narrowest width equal
/// to its normal width, that height is the real one.
fn cell_width(l: &gtk::Label, text: &str) {
    const MAX: i32 = 28;
    if md::plain(text).chars().count() as i32 > MAX {
        l.set_wrap(true);
        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        l.set_width_chars(MAX);
        l.set_max_width_chars(MAX);
    }
}

fn table(head: &[String], align: &[Align], rows: &[Vec<String>], st: &md::Style) -> gtk::Widget {
    let g = gtk::Grid::builder().css_classes(["md-table"]).build();
    let xa = |a: &Align| match a {
        Align::Left => 0.0,
        Align::Center => 0.5,
        Align::Right => 1.0,
    };
    for (c, h) in head.iter().enumerate() {
        let l = gtk::Label::builder().xalign(xa(align.get(c).unwrap_or(&Align::Left))).css_classes(["md-th"]).build();
        cell_width(&l, h);
        l.set_markup(&md::inline(h, st));
        link_label(&l);
        g.attach(&l, c as i32, 0, 1, 1);
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let l = gtk::Label::builder().xalign(xa(align.get(c).unwrap_or(&Align::Left))).css_classes(["md-td"]).build();
            cell_width(&l, cell);
            if r % 2 == 1 {
                l.add_css_class("odd");
            }
            l.set_markup(&md::inline(cell, st));
            link_label(&l);
            g.attach(&l, c as i32, r as i32 + 1, 1, 1);
        }
    }
    let sc = gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::Automatic).propagate_natural_height(true).child(&g).css_classes(["md-table-wrap"]).build();
    sc.upcast()
}

fn math(src: &str) -> gtk::Widget {
    let rendered = latex::render(src);
    let l = gtk::Label::builder().label(&rendered).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).css_classes(["md-math"]).build();
    l.set_tooltip_text(Some(t("Tap to show the TeX")));
    // Tap: the TeX source and back.
    let g = gtk::GestureClick::new();
    let (l2, src, showing) = (l.clone(), src.to_string(), Rc::new(std::cell::Cell::new(false)));
    g.connect_released(move |_, _, _, _| {
        let s = !showing.get();
        showing.set(s);
        l2.set_label(if s { &src } else { &rendered });
        if s { l2.add_css_class("monospace") } else { l2.remove_css_class("monospace") }
    });
    l.add_controller(g);
    l.upcast()
}

pub fn block(b: &Block, dark: bool) -> gtk::Widget {
    let st = style(dark);
    match b {
        Block::Heading(n, text) => text_label(&md::inline(text, &st), &[&format!("md-h{}", (*n).min(4))]).upcast(),
        Block::Para(text) => text_label(&md::inline(text, &st), &["md-p"]).upcast(),
        Block::Code { lang, text, .. } => code_card(lang, text, dark),
        Block::Math(src) => math(src),
        Block::Rule => gtk::Separator::builder().css_classes(["md-rule"]).build().upcast(),
        Block::Quote(inner) => {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.add_css_class("md-quote");
            row.append(&gtk::Box::builder().css_classes(["md-quote-bar"]).build());
            let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
            col.set_hexpand(true);
            for x in inner {
                col.append(&block(x, dark));
            }
            row.append(&col);
            row.upcast()
        }
        Block::Table { head, align, rows } => table(head, align, rows, &st),
        Block::List { ordered, start, items } => {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
            col.add_css_class("md-list");
            for (i, item) in items.iter().enumerate() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let marker = match (item.task, ordered) {
                    (Some(true), _) => "☑".to_string(),
                    (Some(false), _) => "☐".to_string(),
                    (None, true) => format!("{}.", start + i as u64),
                    (None, false) => "•".to_string(),
                };
                let m = gtk::Label::builder().label(&marker).yalign(0.0).xalign(1.0).css_classes(["md-marker"]).build();
                m.set_size_request(if *ordered { 22 } else { 12 }, -1);
                row.append(&m);
                let inner = gtk::Box::new(gtk::Orientation::Vertical, 4);
                inner.set_hexpand(true);
                for x in &item.blocks {
                    inner.append(&block(x, dark));
                }
                row.append(&inner);
                col.append(&row);
            }
            col.upcast()
        }
    }
}

impl MdView {
    pub fn new() -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.add_css_class("md");
        Rc::new(Self { root, blocks: RefCell::new(vec![]), widgets: RefCell::new(vec![]), dark: RefCell::new(crate::theme::palette().dark) })
    }

    /// Shows `text`, building again only the blocks that changed since the last call.
    pub fn set_text(&self, text: &str) {
        let dark = crate::theme::palette().dark;
        let new = md::parse(text);
        let mut old = self.blocks.borrow_mut();
        let mut widgets = self.widgets.borrow_mut();
        let same_theme = *self.dark.borrow() == dark;
        let keep = if same_theme { old.iter().zip(new.iter()).take_while(|(a, b)| a == b).count() } else { 0 };
        for w in widgets.drain(keep..) {
            self.root.remove(&w);
        }
        for b in &new[keep..] {
            let w = block(b, dark);
            self.root.append(&w);
            widgets.push(w);
        }
        *old = new;
        *self.dark.borrow_mut() = dark;
    }
}
