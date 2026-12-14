// SPDX-License-Identifier: GPL-3.0-only
//! Settings: where the weather comes from, units, what's shown, location, notifications and the
//! background check, backup and restore, appearance, and privacy and security (the app lock).

use adw::prelude::*;

use crate::data::{backup, lock, places, prefs};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::lock::Request;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;
use crate::units;

pub fn open(win: &Window) {
    let body = widgets::column();
    let (page, _) = widgets::page(t("Settings"), &widgets::scroll(&body));
    fill(win, &body);
    let (w, b) = (win.clone(), body.clone());
    // Coming back from the PIN screens: show the current state.
    page.connect_showing(move |_| fill(&w, &b));
    win.push(&page);
}

fn refill(win: &Window, body: &gtk::Box) {
    let (w, b) = (win.clone(), body.clone());
    gtk::glib::idle_add_local_once(move || fill(&w, &b));
}

fn unit_options(list: &[(&'static str, &'static str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect()
}

fn fill(win: &Window, body: &gtk::Box) {
    widgets::clear(body);
    let p = prefs::load();

    // Source.
    let g = Group::new(Some(t("Weather source"))).with_footer(t("Open-Meteo picks the best weather model for each place (in Belgium the KMI/IRM's own ALARO model among others) and has 16 days, the next 2 hours and every detail. MET Norway, the Norwegian weather service, has about 10 days. The KMI/IRM has no public forecast service of its own; its warnings come through MeteoAlarm."));
    let w = win.clone();
    g.add(&widgets::choice_row(win, t("Forecast from"), Some("weather-few-clouds-symbolic"), vec![("open-meteo".to_string(), "Open-Meteo".to_string()), ("met".into(), "MET Norway".into())], p.source.clone(), move |v| {
        prefs::update(|p| p.source = v.clone());
        crate::ui::home::refresh_selected(&w, true);
    }));
    body.append(&g.root);

    // Units.
    let g = Group::new(Some(t("Units")));
    g.add(&widgets::choice_row(win, t("Temperature"), Some("sky-thermometer-symbolic"), unit_options(&units::TEMP), p.temp_unit.clone(), |v| {
        prefs::update(|p| p.temp_unit = v.clone());
    }));
    let mut winds = unit_options(&units::WIND);
    if let Some(b) = winds.iter_mut().find(|(k, _)| k == "bft") {
        b.1 = t("Beaufort").into();
    }
    g.add(&widgets::choice_row(win, t("Wind speed"), Some("weather-windy-symbolic"), winds, p.wind_unit.clone(), |v| {
        prefs::update(|p| p.wind_unit = v.clone());
    }));
    g.add(&widgets::choice_row(win, t("Precipitation"), Some("weather-showers-symbolic"), unit_options(&units::PRECIP), p.precip_unit.clone(), |v| {
        prefs::update(|p| p.precip_unit = v.clone());
    }));
    g.add(&widgets::choice_row(win, t("Pressure"), Some("sky-gauge-symbolic"), unit_options(&units::PRESSURE), p.pressure_unit.clone(), |v| {
        prefs::update(|p| p.pressure_unit = v.clone());
    }));
    g.add(&widgets::choice_row(win, t("Distance"), Some("view-reveal-symbolic"), unit_options(&units::DISTANCE), p.distance_unit.clone(), |v| {
        prefs::update(|p| p.distance_unit = v.clone());
    }));
    g.add(&widgets::choice_row(win, t("Time"), Some("preferences-system-time-symbolic"), vec![("system".to_string(), t("Like the phone").to_string()), ("24".into(), t("24 hours").into()), ("12".into(), t("12 hours").into())], p.clock.clone(), |v| {
        prefs::update(|p| p.clock = v.clone());
    }));
    body.append(&g.root);

    // What's shown.
    let g = Group::new(Some(t("Show"))).with_footer(t("Air quality and pollen come from Open-Meteo (CAMS); warnings from MeteoAlarm, for Europe. Each is one more request per refresh."));
    g.add(&widgets::switch_row(t("Animated backgrounds"), Some(t("A moving sky behind the current weather. Off: a still picture, less battery")), Some("weather-few-clouds-symbolic"), p.animations, |v| {
        prefs::update(|p| p.animations = v);
    }));
    g.add(&widgets::switch_row(t("Air quality and pollen"), None, Some("sky-air-symbolic"), p.air_quality, |v| {
        prefs::update(|p| p.air_quality = v);
    }));
    g.add(&widgets::switch_row(t("Weather warnings"), None, Some("weather-severe-alert-symbolic"), p.alerts_shown, |v| {
        prefs::update(|p| p.alerts_shown = v);
    }));
    body.append(&g.root);

    // Location.
    let g = Group::new(Some(t("Location"))).with_footer(t("Your position is only read when \"Current location\" is refreshed, rounded to about 100 m, and only sent to the weather services."));
    let w = win.clone();
    let b = body.clone();
    g.add(&widgets::switch_row(t("Current location"), Some(t("Weather where you are, from the phone's location service")), Some("sky-near-me-symbolic"), p.use_location, move |on| {
        if on == prefs::load().use_location {
            return;
        }
        let (w2, b2) = (w.clone(), b.clone());
        crate::ui::places::set_location(&w, on, move |_| refill(&w2, &b2));
    }));
    body.append(&g.root);

    // Notifications and the background check.
    let g = Group::new(Some(t("Notifications"))).with_footer(t("AskCtrl then starts when you log in and keeps running without a window. It only wakes up when a check is due (and after the phone wakes from sleep), so it uses very little battery. Phosh has no home-screen widgets: the current weather notification is the nearest thing, and it shows on the lock screen."));
    let (w, b) = (win.clone(), body.clone());
    g.add(&widgets::switch_row(t("Check in the background"), Some(t("Needed for every notification below")), Some("view-refresh-symbolic"), p.background, move |v| {
        prefs::update(|p| p.background = v);
        crate::notify::apply();
        refill(&w, &b);
    }));
    if p.background {
        let intervals: Vec<(u32, String)> = crate::notify::INTERVALS.iter().map(|m| (*m, if *m < 60 { f("Every {n} minutes", &[("n", m)]) } else { crate::i18n::p("Every hour", "Every {n} hours", (*m / 60) as i64, &[]) })).collect();
        g.add(&widgets::choice_row(win, t("How often"), Some("preferences-system-time-symbolic"), intervals, p.refresh_minutes, |v| {
            prefs::update(|p| p.refresh_minutes = v);
            crate::notify::apply();
        }));
        let ps = places::get();
        if !ps.places.is_empty() {
            let mut opts: Vec<(String, String)> = vec![(String::new(), t("The first place").to_string())];
            opts.extend(ps.places.iter().map(|x| (x.id.clone(), x.title())));
            let cur = if ps.places.iter().any(|x| x.id == p.notify_place) { p.notify_place.clone() } else { String::new() };
            g.add(&widgets::choice_row(win, t("Place"), Some("mark-location-symbolic"), opts, cur, |v| {
                prefs::update(|p| p.notify_place = v.clone());
            }));
        }
        g.add(&widgets::switch_row(t("Weather warnings"), Some(t("When a new warning comes in for the place")), Some("weather-severe-alert-symbolic"), p.notify_alerts, |v| {
            prefs::update(|p| p.notify_alerts = v);
        }));
        if p.notify_alerts {
            g.add(&widgets::choice_row(win, t("Warnings from"), Some("dialog-warning-symbolic"), vec![(2u8, t("Yellow up").to_string()), (3, t("Orange up").into()), (4, t("Red only").into())], p.notify_alert_level, |v| {
                prefs::update(|p| p.notify_alert_level = v);
            }));
        }
        g.add(&widgets::switch_row(t("Rain soon"), Some(t("When rain is about to start in the next 2 hours")), Some("weather-showers-symbolic"), p.notify_rain, |v| {
            prefs::update(|p| p.notify_rain = v);
        }));
        g.add(&widgets::switch_row(t("Current weather"), Some(t("One quiet notification that always shows the weather now, also on the lock screen")), Some("weather-few-clouds-symbolic"), p.notify_current, |v| {
            prefs::update(|p| p.notify_current = v);
            crate::notify::apply();
            if v {
                crate::notify::check(false);
            }
        }));
        let (w, b) = (win.clone(), body.clone());
        g.add(&widgets::switch_row(t("Morning forecast"), Some(t("The day's forecast every morning")), Some("x-office-calendar-symbolic"), p.notify_daily, move |v| {
            prefs::update(|p| p.notify_daily = v);
            crate::notify::apply();
            refill(&w, &b);
        }));
        if p.notify_daily {
            let times: Vec<(String, String)> = (5..=11).flat_map(|h| [format!("{h:02}:00"), format!("{h:02}:30")]).map(|s| (s.clone(), s)).collect();
            g.add(&widgets::choice_row(win, t("At"), Some("preferences-system-time-symbolic"), times, p.daily_time.clone(), |v| {
                prefs::update(|p| p.daily_time = v.clone());
                crate::notify::apply();
            }));
        }
    }
    body.append(&g.root);

    body.append(&backup_group(win).root);

    let g = Group::new(Some(t("Storage"))).with_footer(t("The last forecast of each place is kept so it shows without a connection."));
    let w = win.clone();
    g.add(&widgets::button_row(t("Clear saved forecasts"), None, Some("user-trash-symbolic"), move || {
        crate::weather::clear_all();
        crate::ui::home::refresh_selected(&w, true);
        w.toast(t("Cleared"));
    }));
    body.append(&g.root);

    let g = Group::new(Some(t("Appearance")));
    let themes = vec![("system".to_string(), t("Follow system").to_string()), ("dark".into(), t("Dark").into()), ("light".into(), t("Light").into()), ("black".into(), t("Pure black").into())];
    g.add(&widgets::choice_row(win, t("Theme"), Some("preferences-desktop-appearance-symbolic"), themes, p.theme.clone(), |v| {
        prefs::update(|p| p.theme = v.clone());
        crate::theme::apply(&v);
    }));
    g.add(&widgets::switch_row(t("Colour from wallpaper"), Some(t("Use your wallpaper's colour as the accent instead of this app's own")), Some("preferences-color-symbolic"), p.wallpaper_colour, |on| {
        let p = prefs::update(|p| p.wallpaper_colour = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    g.add(&widgets::switch_row(t("Reduce transparency"), Some(t("Solid panels instead of glass, nothing blurred")), Some("view-reveal-symbolic"), p.reduce_transparency, |on| {
        let p = prefs::update(|p| p.reduce_transparency = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    body.append(&g.root);

    let lock_on = lock::enabled();
    let g = Group::new(Some(t("Privacy and security")));
    if lock_on {
        g.set_footer(Some(t("While AskCtrl is locked, nothing is shown. Notifications still come, so turn them off if they shouldn't show your places.")));
    }
    let w = win.clone();
    g.add(&widgets::switch_row(t("App lock"), Some(t("Ask for an app PIN (and optionally your fingerprint) when opening AskCtrl")), Some("system-lock-screen-symbolic"), lock_on, move |on| {
        let w2 = w.clone();
        crate::ui::lock::pin_request(&w, if on { Request::Enable } else { Request::Disable }, move || w2.toast(t("Saved")));
    }));
    if lock_on {
        let w = win.clone();
        g.add(&widgets::nav_row(t("Change app PIN"), Some(&f("At least {a0} digits, separate from your phone's PIN", &[("a0", &lock::PIN_MIN)])), Some("dialog-password-symbolic"), move || {
            let w2 = w.clone();
            crate::ui::lock::pin_request(&w, Request::Change, move || w2.toast(t("Saved")));
        }));
        let fp = adw::SwitchRow::builder().title(t("Unlock with fingerprint")).subtitle(t("Only strong biometrics such as your fingerprint, checked by fprintd. The PIN is still needed after a restart and every 72 hours.")).active(lock::biometric_enabled()).build();
        fp.add_prefix(&widgets::row_tile("auth-fingerprint-symbolic"));
        let w = win.clone();
        let fp2 = fp.clone();
        fp.connect_active_notify(move |r| {
            widgets::haptic(if r.is_active() { "button-pressed" } else { "button-released" });
            if r.is_active() == lock::biometric_enabled() {
                return;
            }
            if !r.is_active() {
                lock::disable_biometric();
                return;
            }
            let (w, fp2) = (w.clone(), fp2.clone());
            rt::spawn_local(async move {
                let fingers = crate::ui::lock::fingers().await;
                if fingers.as_deref().is_none_or(str::is_empty) {
                    w.toast(t("Set up a fingerprint on this phone first"));
                    fp2.set_active(false);
                    return;
                }
                w.toast(t("Confirm your fingerprint"));
                if crate::ui::lock::verify_fingerprint().await && lock::enable_biometric(&fingers.unwrap_or_default()) {
                    w.toast(t("Saved"));
                } else {
                    w.toast(t("Couldn't set up fingerprint unlock"));
                    fp2.set_active(false);
                }
            });
        });
        g.add(&fp);
        let opts = vec![
            ("IMMEDIATELY".to_string(), t("As soon as you leave the app").to_string()),
            ("MINUTE_1".into(), t("After 1 minute away").into()),
            ("MINUTES_5".into(), t("After 5 minutes away").into()),
            ("MINUTES_15".into(), t("After 15 minutes away").into()),
            ("HOUR_1".into(), t("After 1 hour away").into()),
            ("RESTART".into(), t("Only when the app restarts").into()),
        ];
        g.add(&widgets::choice_row(win, t("Lock again"), Some("preferences-system-time-symbolic"), opts, p.lock_timeout.clone(), |v| {
            prefs::update(|p| p.lock_timeout = v.clone());
        }));
    }
    body.append(&g.root);
}

fn today_stamp() -> (String, String) {
    let z = crate::time::Zone::local();
    let now = crate::time::now();
    let (y, mo, d, h, mi, _) = z.parts(now);
    let off = z.at(now).map(|x| x.utc_offset().as_seconds() / 60).unwrap_or(0);
    let sign = if off < 0 { '-' } else { '+' };
    (format!("{y:04}-{mo:02}-{d:02}"), format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:00{sign}{:02}:{:02}", off.abs() / 60, off.abs() % 60))
}

/// Backup and restore of places and settings: a JSON file you pick. Never the PIN or where you are;
/// a restore shows what it will replace and asks first.
fn backup_group(win: &Window) -> Group {
    let g = Group::new(Some(t("Backup and restore"))).with_footer(t("A file with your places and settings. Never your PIN or app lock, and never where you are."));
    let w = win.clone();
    g.add(&widgets::button_row(t("Back up to a file"), Some(t("Places and settings")), Some("document-save-symbolic"), move || {
        let (date, created) = today_stamp();
        let fd = gtk::FileDialog::builder().initial_name(format!("askctrl-backup-{date}.json")).build();
        crate::ui::lock::expect_return();
        let w2 = w.clone();
        fd.save(Some(w.widget()), gtk::gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let Some(path) = file.path() else { return };
            let text = backup::export(&places::get(), &prefs::load(), created.clone());
            w2.toast(if std::fs::write(&path, text).is_ok() { t("Saved") } else { t("Couldn't write the file") });
        });
    }));
    let w = win.clone();
    g.add(&widgets::button_row(t("Restore from a file"), Some(t("Replaces your places and settings, after you confirm")), Some("document-open-symbolic"), move || {
        let fd = gtk::FileDialog::builder().build();
        crate::ui::lock::expect_return();
        let w2 = w.clone();
        fd.open(Some(w.widget()), gtk::gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let Some(path) = file.path() else { return };
            let text = match std::fs::metadata(&path) {
                Ok(m) if m.len() as usize <= backup::MAX_BYTES => std::fs::read_to_string(&path).ok(),
                _ => None,
            };
            let parsed = match text {
                Some(t) => backup::parse(&t),
                None => Err(backup::ImportError::NotValid),
            };
            match parsed {
                Err(backup::ImportError::TooNew) => w2.toast(t("This file was made by a newer AskCtrl. Update the app first.")),
                Err(_) => w2.toast(t("That isn't a AskCtrl backup")),
                Ok(e) => confirm_restore(&w2, e),
            }
        });
    }));
    g
}

fn confirm_restore(win: &Window, e: backup::SettingsExport) {
    let current = places::get().places.iter().filter(|p| !p.is_here()).count();
    let body = f(
        "Made on {date}.\n\nPlaces: {new} (replaces your {old})\n\nYour settings are replaced too. Your PIN, app lock and current location stay as they are.",
        &[("date", &e.created.as_deref().map(|c| c.chars().take(10).collect::<String>()).unwrap_or_else(|| "?".into())), ("new", &e.places.len()), ("old", &current)],
    );
    let w = win.clone();
    widgets::confirm(win, t("Restore this backup?"), Some(&body), t("Restore"), false, move || {
        places::update(|d| backup::apply_places(d, &e));
        let p = prefs::update(|p| backup::apply_settings(p, &e.settings));
        crate::theme::apply(&p.theme);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
        crate::notify::apply();
        w.toast(t("Restored"));
    });
}
