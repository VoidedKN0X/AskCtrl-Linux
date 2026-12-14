// SPDX-License-Identifier: GPL-3.0-only
//! The app's settings: a JSON file in ~/.config/askctrl. Not secret: the lock's keys live in lock.rs
//! and the keyring, your places in places.rs.

use std::cell::RefCell;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// "system", "light", "dark" or "black".
    pub theme: String,
    /// "Colour from wallpaper" (on by default): the tones come from the phone's accent colour
    /// instead of AskCtrl's purple.
    pub wallpaper_colour: bool,
    /// Solid panels instead of glass.
    pub reduce_transparency: bool,
    /// App lock: "IMMEDIATELY", "MINUTE_1", "MINUTES_5", "MINUTES_15", "HOUR_1" or "RESTART".
    pub lock_timeout: String,
    /// Where forecasts come from: "open-meteo" or "met".
    pub source: String,
    /// "c" or "f".
    pub temp_unit: String,
    /// "kmh", "ms", "mph", "kn" or "bft".
    pub wind_unit: String,
    /// "mm" or "in".
    pub precip_unit: String,
    /// "hpa", "inhg" or "mmhg".
    pub pressure_unit: String,
    /// "km" or "mi".
    pub distance_unit: String,
    /// "system", "24" or "12".
    pub clock: String,
    /// The moving sky behind the current weather (and its little animations).
    pub animations: bool,
    /// Air quality and pollen (one more request per refresh).
    pub air_quality: bool,
    /// Official warnings from MeteoAlarm.
    pub alerts_shown: bool,
    /// "Current location": you allowed AskCtrl to use where you are (off until you turn it on).
    pub use_location: bool,
    /// Keep running in the background (started at login) to check the weather now and then.
    pub background: bool,
    /// How often the background check runs, in minutes.
    pub refresh_minutes: u32,
    /// A notification for new warnings.
    pub notify_alerts: bool,
    /// Only warnings from this level up: 2 yellow, 3 orange, 4 red.
    pub notify_alert_level: u8,
    /// A notification with the day's forecast, every morning.
    pub notify_daily: bool,
    /// When ("07:00").
    pub daily_time: String,
    /// One notification that always shows the current weather (on the lock screen too).
    pub notify_current: bool,
    /// Rain in the next two hours: a notification when it's about to start.
    pub notify_rain: bool,
    /// The place the notifications are about (empty: the first place).
    pub notify_place: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            wallpaper_colour: true,
            reduce_transparency: false,
            lock_timeout: "IMMEDIATELY".into(),
            source: "open-meteo".into(),
            temp_unit: "c".into(),
            wind_unit: "kmh".into(),
            precip_unit: "mm".into(),
            pressure_unit: "hpa".into(),
            distance_unit: "km".into(),
            clock: "system".into(),
            animations: true,
            air_quality: true,
            alerts_shown: true,
            use_location: false,
            background: false,
            refresh_minutes: 60,
            notify_alerts: true,
            notify_alert_level: 2,
            notify_daily: false,
            daily_time: "07:00".into(),
            notify_current: false,
            notify_rain: false,
            notify_place: String::new(),
        }
    }
}

impl Prefs {
    pub fn lock_timeout_secs(&self) -> Option<i64> {
        match self.lock_timeout.as_str() {
            "MINUTE_1" => Some(60),
            "MINUTES_5" => Some(300),
            "MINUTES_15" => Some(900),
            "HOUR_1" => Some(3600),
            "RESTART" => None,
            _ => Some(0),
        }
    }
}

pub fn dir() -> PathBuf {
    gtk::glib::user_config_dir().join("askctrl")
}

fn path() -> PathBuf {
    dir().join("settings.json")
}

thread_local! {
    static CACHE: RefCell<Option<Prefs>> = const { RefCell::new(None) };
    static WATCHERS: RefCell<Vec<(gtk::glib::WeakRef<gtk::Widget>, std::rc::Rc<dyn Fn(&Prefs)>)>> = const { RefCell::new(Vec::new()) };
}

/// Reads the settings file (any thread).
pub fn read_file() -> Prefs {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn load() -> Prefs {
    if let Some(p) = CACHE.try_with(|c| c.borrow().clone()).ok().flatten() {
        return p;
    }
    let p = read_file();
    let _ = CACHE.try_with(|c| c.replace(Some(p.clone())));
    p
}

/// Writes a file atomically, readable only by you.
pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> bool {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("tmp");
    let ok = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|_| f.sync_all())).is_ok();
    ok && std::fs::rename(&tmp, path).is_ok()
}

pub fn save(p: &Prefs) {
    if let Ok(j) = serde_json::to_vec_pretty(p) {
        write_private(&path(), &j);
    }
    let _ = CACHE.try_with(|c| c.replace(Some(p.clone())));
    let list: Vec<_> = WATCHERS.with(|w| {
        let mut w = w.borrow_mut();
        w.retain(|(r, _)| r.upgrade().is_some());
        w.iter().map(|(_, f)| f.clone()).collect()
    });
    for f in list {
        f(p);
    }
}

/// Changes the settings with `f` and saves them.
pub fn update(f: impl FnOnce(&mut Prefs)) -> Prefs {
    let mut p = load();
    f(&mut p);
    save(&p);
    p
}

/// Calls `f` after every change while `owner` is alive.
pub fn watch(owner: &impl gtk::prelude::IsA<gtk::Widget>, f: impl Fn(&Prefs) + 'static) {
    use gtk::prelude::*;
    let weak = owner.upcast_ref::<gtk::Widget>().downgrade();
    WATCHERS.with(|w| w.borrow_mut().push((weak, std::rc::Rc::new(f))));
}
