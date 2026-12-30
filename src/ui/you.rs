// SPDX-License-Identifier: GPL-3.0-only
//! You, opened from the profile button: your chats and providers at a glance, settings, where your
//! words go, and about.

use adw::prelude::*;

use crate::data::{providers, store};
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
    let badge = gtk::Image::builder().icon_name("askctrl-sparkle-symbolic").pixel_size(32).css_classes(["icon-tile"]).build();
    badge.set_size_request(68, 68);
    badge.set_valign(gtk::Align::Center);
    header.append(&badge);
    let names = gtk::Box::new(gtk::Orientation::Vertical, 4);
    names.set_valign(gtk::Align::Center);
    names.append(&gtk::Label::builder().label("AskCtrl").xalign(0.0).css_classes(["title-2"]).build());
    let count = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label"]).build();
    names.append(&count);
    header.append(&names);
    body.append(&header);
    let fill_count = {
        let count = count.clone();
        move || {
            if !store::projects_known() {
                // ("0 chats" would be wrong.)
                count.set_label("");
                return;
            }
            let chats = store::chats().len() as i64;
            let projects = store::projects().len() as i64;
            count.set_label(&format!("{} · {}", p("{n} chat", "{n} chats", chats, &[]), p("{n} project", "{n} projects", projects, &[])));
        }
    };
    fill_count();
    let fc = fill_count.clone();
    store::watch(&count, move |_| fc());

    let g = Group::new(Some(t("App")));
    let w = win.clone();
    g.add(&widgets::nav_row(t("Settings"), None, Some("emblem-system-symbolic"), move || crate::ui::settings::open(&w)));
    let w = win.clone();
    let ready = || {
        let ready: Vec<String> = providers::all().iter().filter(|x| providers::ready(&x.id)).map(|x| x.name.clone()).collect();
        if ready.is_empty() { t("None set up yet").to_string() } else { ready.join(", ") }
    };
    let keys = widgets::nav_row(t("Providers and API keys"), Some(&ready()), Some("dialog-password-symbolic"), move || crate::ui::providers::open(&w));
    g.add(&keys);
    let w = win.clone();
    g.add(&widgets::nav_row(t("About you"), Some(t("Custom instructions for every chat")), Some("askctrl-person-symbolic"), move || crate::ui::settings::open_about_you(&w)));
    let w = win.clone();
    g.add(&widgets::nav_row(t("Usage"), Some(t("Tokens and estimated cost")), Some("askctrl-chart-symbolic"), move || w.select_tab("usage")));
    body.append(&g.root);

    let g = Group::new(Some(t("Where your words go"))).with_footer(t("No account with us, no tracking: AskCtrl sends a chat only to the provider of its model, with your key. Anthropic and OpenAI keep API data under their own API terms (not used for training by default). Chats are stored on this phone, encrypted."));
    for (title, sub, url) in [
        ("Anthropic", t("Claude models, through the Claude API"), "https://www.anthropic.com/legal/privacy"),
        ("OpenAI", t("GPT models, through the OpenAI API"), "https://openai.com/policies/privacy-policy/"),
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
    sub.set_margin_start(20);
    sub.set_margin_end(20);
    body.append(&sub);
    for s in [f("AskCtrl {a0} · VKNXWorks", &[("a0", &env!("CARGO_PKG_VERSION"))]).to_uppercase(), t("GOOGLE-FREE · TELEMETRY-FREE · AARCH64").to_string()] {
        body.append(&gtk::Label::builder().label(s).wrap(true).justify(gtk::Justification::Center).css_classes(["ctrl-label"]).margin_top(10).margin_start(20).margin_end(20).build());
    }
    let (page, _) = widgets::page(t("You"), &widgets::scroll(&body));
    // Back from the providers: with the keys there are now.
    page.connect_showing(move |_| keys.set_subtitle(&gtk::glib::markup_escape_text(&ready())));
    win.push(&page);
}
