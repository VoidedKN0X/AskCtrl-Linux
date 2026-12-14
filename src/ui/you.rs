// SPDX-License-Identifier: GPL-3.0-only
//! You, opened from the profile button: your places and source at a glance, settings, where the data
//! comes from, and about.

use adw::prelude::*;

use crate::data::{places, prefs};
use crate::i18n::{f, p, t};
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

const SPONSOR_URL: &str = "https://github.com/sponsors/VoidedKN0X";
const REPO_URL: &str = "https://github.com/VoidedKN0X/AskCtrl-Linux";
const ISSUES_URL: &str = "https://github.com/VoidedKN0X/AskCtrl-Linux/issues";
const LICENCE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

pub fn open(win: &Window) {
    let body = widgets::column();
    let header = gtk::Box::builder().spacing(16).margin_start(20).margin_end(20).margin_top(10).margin_bottom(12).build();
    let badge = gtk::Image::builder().icon_name("weather-few-clouds-symbolic").pixel_size(32).css_classes(["icon-tile"]).build();
    badge.set_size_request(68, 68);
    header.append(&badge);
    let names = gtk::Box::new(gtk::Orientation::Vertical, 4);
    names.set_valign(gtk::Align::Center);
    names.append(&gtk::Label::builder().label("AskCtrl").xalign(0.0).css_classes(["title-2"]).build());
    let count = gtk::Label::builder().xalign(0.0).css_classes(["mono", "dim-label"]).build();
    names.append(&count);
    header.append(&names);
    body.append(&header);
    let fill_count = {
        let count = count.clone();
        move || {
            let n = places::get().places.len() as i64;
            count.set_label(&format!("{} · {}", p("{n} place", "{n} places", n, &[]), crate::ui::home::source_name(&prefs::load().source)));
        }
    };
    fill_count();
    places::watch(&count, fill_count);

    let g = Group::new(Some(t("App")));
    let w = win.clone();
    g.add(&widgets::nav_row(t("Settings"), None, Some("emblem-system-symbolic"), move || crate::ui::settings::open(&w)));
    let w = win.clone();
    g.add(&widgets::nav_row(t("Places"), Some(t("Add, rename, reorder")), Some("mark-location-symbolic"), move || {
        w.select_tab("places");
    }));
    body.append(&g.root);

    let g = Group::new(Some(t("Where the weather comes from"))).with_footer(t("No account, no key, no tracking: AskCtrl talks to these public services directly and sends them only the places you look at."));
    for (title, sub, url) in [
        ("Open-Meteo", t("Forecasts, the next 2 hours, air quality and pollen, place search. CC BY 4.0"), "https://open-meteo.com/"),
        ("MET Norway", t("Forecasts when you pick it as the source. CC BY 4.0"), "https://api.met.no/"),
        ("MeteoAlarm", t("Official warnings of Europe's weather services, the KMI/IRM's for Belgium"), "https://meteoalarm.org/"),
        ("GISCO (Eurostat)", t("Which region a place is in, to match warnings"), "https://gisco-services.ec.europa.eu/"),
    ] {
        let w = win.clone();
        g.add(&widgets::nav_row(title, Some(sub), Some("web-browser-symbolic"), move || widgets::open_url(&w, url)));
    }
    body.append(&g.root);

    let about = Group::new(Some(t("About")));
    for (title, sub, icon, url) in [
        (t("Report a bug"), t("Found a problem or have an idea? Open an issue on GitHub"), "dialog-warning-symbolic", ISSUES_URL),
        (t("Source code"), "github.com/VoidedKN0X/AskCtrl-Linux", "text-x-generic-symbolic", REPO_URL),
        (t("Licence"), t("GNU General Public License v3.0"), "x-office-document-symbolic", LICENCE_URL),
    ] {
        let w = win.clone();
        about.add(&widgets::nav_row(title, Some(sub), Some(icon), move || widgets::open_url(&w, url)));
    }
    body.append(&about.root);

    // Donations: the one accent button on the page.
    let w = win.clone();
    let support = widgets::cta(t("Support AskCtrl"), Some("starred-symbolic"), move |_| widgets::open_url(&w, SPONSOR_URL));
    support.set_margin_start(20);
    support.set_margin_end(20);
    support.set_margin_top(16);
    body.append(&support);
    let sub = widgets::text(t("AskCtrl is free and open source. Sponsor development on GitHub"), &["dim-label", "caption"]);
    sub.set_justify(gtk::Justification::Center);
    sub.set_xalign(0.5);
    sub.set_margin_top(8);
    body.append(&sub);
    for s in [f("AskCtrl {a0} · VKNXWorks", &[("a0", &env!("CARGO_PKG_VERSION"))]).to_uppercase(), "GOOGLE-FREE · TELEMETRY-FREE · AARCH64".to_string()] {
        body.append(&gtk::Label::builder().label(s).css_classes(["ctrl-label"]).margin_top(10).build());
    }
    let (page, _) = widgets::page(t("You"), &widgets::scroll(&body));
    win.push(&page);
}
