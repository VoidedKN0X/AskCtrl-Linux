// SPDX-License-Identifier: GPL-3.0-only
//! The Usage tab: what your API keys were used for, from the usage the providers report with every
//! answer: tokens in and out (and from the cache), web searches and the estimated cost at list
//! prices, this month or all time, per provider and model.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use askcore::models::{self, Kind};

use crate::data::{providers, usage};
use crate::i18n::{f, p, t};
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

fn stat(value: &str, label: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.set_hexpand(true);
    // Both wrap: three of these side by side fit the screen with large text and long translations.
    b.append(&gtk::Label::builder().label(value).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["stat-value"]).build());
    b.append(&gtk::Label::builder().label(label).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["caption", "dim-label"]).build());
    b
}

pub fn tab(win: &Window) -> gtk::Widget {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&crate::ui::home::top_row(win, &[]));
    outer.append(&widgets::tab_title(win, t("Usage")));
    let month_only = Rc::new(RefCell::new(true));
    let chips_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&chips_box);
    let body = widgets::column();
    body.set_margin_bottom(widgets::BOTTOM_CLEARANCE);
    outer.append(&widgets::scroll(&body));
    // (For the button that is built with the rest.)
    let again: Rc<RefCell<Option<std::rc::Weak<dyn Fn()>>>> = Rc::default();
    let fill: Rc<dyn Fn()> = {
        let (body, month_only, w, again) = (body.clone(), month_only.clone(), win.clone(), again.clone());
        Rc::new(move || {
            widgets::clear(&body);
            let c = usage::load();
            let month = usage::this_month();
            let only = *month_only.borrow();
            let totals = usage::totals(&c, if only { Some(&month) } else { None });
            // The hero: the total.
            let mut all = askcore::chat::Usage::default();
            let mut requests = 0;
            for models in totals.values() {
                for ctr in models.values() {
                    all.add(&ctr.usage);
                    requests += ctr.requests;
                }
            }
            let hero = gtk::Box::new(gtk::Orientation::Vertical, 6);
            hero.add_css_class("hero");
            hero.set_margin_start(20);
            hero.set_margin_end(20);
            hero.append(&gtk::Label::builder().label(if only { t("This month, estimated") } else { t("All time, estimated") }).xalign(0.0).css_classes(["caption"]).build());
            hero.append(&gtk::Label::builder().label(models::money(all.cost)).xalign(0.0).css_classes(["hero-number"]).build());
            hero.append(&gtk::Label::builder().label(format!("{} · {} {} · {} {}", p("{n} answer", "{n} answers", requests as i64, &[]), models::tokens(all.total_in()), t("in"), models::tokens(all.output), t("out"))).xalign(0.0).wrap(true).css_classes(["caption"]).build());
            body.append(&hero);
            if totals.is_empty() {
                let nothing = widgets::empty("askctrl-chart-symbolic", t("Nothing used yet"), Some(t("Every answer's tokens and cost are counted here, per provider and model.")));
                // (The whole page scrolls: with a scroller of its own, large text ended in the middle of the sentence.)
                if let Some(sc) = nothing.first_child().and_downcast::<gtk::ScrolledWindow>() {
                    sc.set_vscrollbar_policy(gtk::PolicyType::Never);
                }
                body.append(&nothing);
            }
            for (prov, models_map) in &totals {
                let mut sum = askcore::chat::Usage::default();
                let mut req = 0;
                for ctr in models_map.values() {
                    sum.add(&ctr.usage);
                    req += ctr.requests;
                }
                let g = Group::new(Some(&providers::name(prov)));
                let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
                card.set_margin_start(16);
                card.set_margin_end(16);
                card.set_margin_top(14);
                card.set_margin_bottom(14);
                let r1 = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                r1.append(&stat(&models::money(sum.cost), t("Cost")));
                r1.append(&stat(&req.to_string(), t("Answers")));
                r1.append(&stat(&sum.searches.to_string(), t("Searches")));
                card.append(&r1);
                let r2 = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                r2.append(&stat(&models::tokens(sum.input + sum.cache_write), t("Input")));
                r2.append(&stat(&models::tokens(sum.cache_read), t("From cache")));
                r2.append(&stat(&models::tokens(sum.output), t("Output")));
                card.append(&r2);
                g.add(&card);
                for (model, ctr) in models_map {
                    let sub = format!("{} · {} {} · {} {}", p("{n} answer", "{n} answers", ctr.requests as i64, &[]), models::tokens(ctr.usage.total_in()), t("in"), models::tokens(ctr.usage.output), t("out"));
                    let r = widgets::row(&models::display_name(model), Some(&sub), None);
                    r.add_suffix(&gtk::Label::builder().label(models::money(ctr.usage.cost)).css_classes(["numeric"]).build());
                    g.add(&r);
                }
                let kind = providers::kind(prov);
                g.set_footer(Some(match kind {
                    Kind::Anthropic => t("At Anthropic's list prices, cache reads and writes and web searches ($10 per 1000) included. Your invoice at console.anthropic.com is what counts."),
                    Kind::OpenAI => t("At OpenAI's list prices for the models AskCtrl knows; cached input counted at the full input price. Your invoice at platform.openai.com is what counts."),
                    Kind::Compatible => t("Free unless you set a price for the model in Settings > Prices (e.g. for OpenRouter)."),
                }));
                body.append(&g.root);
            }
            if c.since > 0 {
                if let Ok(d) = gtk::glib::DateTime::from_unix_local(c.since) {
                    let s = crate::i18n::format_date(&d, "%e %B %Y").trim().to_string();
                    let l = gtk::Label::builder().label(f("Counting since {date}", &[("date", &s)])).css_classes(["caption", "dim-label"]).margin_top(12).build();
                    body.append(&l);
                }
            }
            let (w2, again) = (w.clone(), again.clone());
            let reset = widgets::secondary(t("Reset the counter"), Some("edit-clear-all-symbolic"), move |_| {
                let (w3, again) = (w2.clone(), again.clone());
                widgets::confirm(&w2, t("Reset the usage counter?"), Some(t("All counts start from zero. Your chats keep what each answer cost.")), t("Reset"), true, move || {
                    if usage::reset() {
                        w3.toast(t("Reset"));
                        if let Some(fill) = again.borrow().as_ref().and_then(|a| a.upgrade()) {
                            fill();
                        }
                    }
                });
            });
            reset.set_margin_start(20);
            reset.set_margin_end(20);
            reset.set_margin_top(16);
            body.append(&reset);
        })
    };
    *again.borrow_mut() = Some(Rc::downgrade(&fill));
    {
        let (month_only, fill) = (month_only.clone(), fill.clone());
        chips_box.append(&widgets::chips(vec![(true, t("This month").to_string()), (false, t("All time").to_string())], Some(true), move |v| {
            *month_only.borrow_mut() = v;
            fill();
        }));
    }
    fill();
    {
        // New answers come in: count them.
        let f1 = fill.clone();
        crate::data::store::watch(&body, move |_| f1());
        let fill2 = fill.clone();
        body.connect_map(move |_| fill2());
    }
    outer.upcast()
}
