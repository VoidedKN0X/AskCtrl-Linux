// SPDX-License-Identifier: GPL-3.0-only
//! Your chats, projects and attachments, kept on the phone and encrypted at rest: every file is
//! sealed with AES-256-GCM under a random key that lives only in the keyring (keys.rs). Without
//! the keyring (a copy of the files, another user) they can't be read.
//!
//!   ~/.local/share/askctrl/chats/<id>.chat    one conversation (JSON, sealed)
//!   ~/.local/share/askctrl/blobs/<id>.blob    an attachment's bytes (sealed)
//!   ~/.local/share/askctrl/projects.sealed    projects and their instructions
//!
//! Everything is loaded once (a few hundred chats are a few MB) so the list and search are instant.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use askcore::chat::Conversation;
use serde::{Deserialize, Serialize};

use crate::data::keys;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// The project's system prompt (custom instructions).
    pub instructions: String,
    /// Chats started in the project use this model ("" = the default).
    pub provider: String,
    pub model: String,
    pub created: i64,
}

#[derive(Default)]
struct State {
    loaded: bool,
    chats: Vec<Conversation>,
    projects: Vec<Project>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Weak: each screen keeps its own watcher (release::tie), so a closed screen goes with it.
    static WATCHERS: RefCell<Vec<std::rc::Weak<dyn Fn(&str)>>> = const { RefCell::new(Vec::new()) };
}

pub fn dir() -> PathBuf {
    gtk::glib::user_data_dir().join(crate::folder())
}

fn chats_dir() -> PathBuf {
    dir().join("chats")
}

fn blobs_dir() -> PathBuf {
    dir().join("blobs")
}

fn safe(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// None: the keyring doesn't answer; nothing can be read or saved then.
fn key() -> Option<[u8; 32]> {
    if keys::silent() { None } else { keys::get(keys::HISTORY, true).ok().flatten() }
}

pub fn now() -> i64 {
    gtk::glib::real_time() / 1_000_000
}

/// Loads everything (once). False when the keyring doesn't answer; tried again next time.
pub fn load() -> bool {
    if STATE.with(|s| s.borrow().loaded) {
        return true;
    }
    let Some(k) = key() else {
        // It answered at the start, but not now: asked again by itself.
        ask();
        return false;
    };
    let mut chats = vec![];
    if let Ok(rd) = std::fs::read_dir(chats_dir()) {
        for e in rd.flatten() {
            if e.path().extension().is_some_and(|x| x == "chat") {
                if let Some(c) = std::fs::read(e.path()).ok().and_then(|b| keys::open(&k, &b)).and_then(|p| serde_json::from_slice::<Conversation>(&p).ok()) {
                    chats.push(c);
                }
            }
        }
    }
    let projects = std::fs::read(dir().join("projects.sealed")).ok().and_then(|b| keys::open(&k, &b)).and_then(|p| serde_json::from_slice(&p).ok()).unwrap_or_default();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.loaded = true;
        s.chats = chats;
        s.projects = projects;
    });
    true
}

/// Asks the keyring for the key; the lists fill in when it answers late.
pub fn ask() {
    keys::start(|| notify("all"));
}

pub fn available() -> bool {
    load()
}

/// Every chat, pinned first, then the most recent.
pub fn chats() -> Vec<Conversation> {
    load();
    let mut v = STATE.with(|s| s.borrow().chats.clone());
    v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.updated.cmp(&a.updated)));
    v
}

/// One chat by id.
pub fn chat(id: &str) -> Option<Conversation> {
    load();
    STATE.with(|s| s.borrow().chats.iter().find(|c| c.id == id).cloned())
}

fn notify(what: &str) {
    let list: Vec<_> = WATCHERS.with(|w| {
        let mut w = w.borrow_mut();
        w.retain(|f| f.strong_count() > 0);
        w.iter().filter_map(|f| f.upgrade()).collect()
    });
    for f in list {
        f(what);
    }
}

/// Calls `f` with a chat's id (or "projects") after every change while `owner` is alive.
pub fn watch(owner: &impl gtk::prelude::IsA<gtk::Widget>, f: impl Fn(&str) + 'static) {
    let f: Rc<dyn Fn(&str)> = Rc::new(f);
    let weak = crate::ui::release::tie(owner, f);
    WATCHERS.with(|w| w.borrow_mut().push(weak));
}

fn write_sealed(path: &std::path::Path, plain: &[u8]) -> bool {
    let Some(k) = key() else { return false };
    crate::data::prefs::write_private(path, &keys::seal(&k, plain))
}

/// Keeps `c` in memory (and tells the screens), without writing it yet (while an answer streams).
pub fn put(c: &Conversation) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match s.chats.iter_mut().find(|x| x.id == c.id) {
            Some(x) => *x = c.clone(),
            None => s.chats.push(c.clone()),
        }
    });
    notify(&c.id);
}

/// Saves `c` (sealed) and tells the screens.
pub fn save(c: &Conversation) -> bool {
    put(c);
    if !safe(&c.id) {
        return false;
    }
    let Ok(j) = serde_json::to_vec(c) else { return false };
    write_sealed(&chats_dir().join(format!("{}.chat", c.id)), &j)
}

/// Changes chat `id` with `f` and saves it.
pub fn update(id: &str, f: impl FnOnce(&mut Conversation)) -> Option<Conversation> {
    let mut c = chat(id)?;
    f(&mut c);
    save(&c);
    Some(c)
}

pub fn delete(id: &str) {
    let blobs: Vec<String> = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let blobs = s.chats.iter().filter(|c| c.id == id).flat_map(|c| c.nodes.iter().flat_map(|n| n.attachments.iter().map(|a| a.blob.clone()))).collect();
        s.chats.retain(|c| c.id != id);
        blobs
    });
    if safe(id) {
        let _ = std::fs::remove_file(chats_dir().join(format!("{id}.chat")));
    }
    for b in blobs {
        delete_blob(&b);
    }
    notify(id);
}

/// Deletes every chat, project and attachment ("Forgot PIN?", "Delete all chats").
pub fn delete_all() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.chats.clear();
        s.projects.clear();
    });
    let _ = std::fs::remove_dir_all(chats_dir());
    let _ = std::fs::remove_dir_all(blobs_dir());
    let _ = std::fs::remove_file(dir().join("projects.sealed"));
    notify("all");
}

// ---------------------------------------------------------------- attachments

/// Stores an attachment's bytes, sealed. Returns its id.
pub fn put_blob(bytes: &[u8]) -> Option<String> {
    let id = askcore::chat::new_id();
    write_sealed(&blobs_dir().join(format!("{id}.blob")), bytes).then_some(id)
}

pub fn blob(id: &str) -> Option<Vec<u8>> {
    if !safe(id) {
        return None;
    }
    let k = key()?;
    keys::open(&k, &std::fs::read(blobs_dir().join(format!("{id}.blob"))).ok()?)
}

pub fn delete_blob(id: &str) {
    if safe(id) {
        let _ = std::fs::remove_file(blobs_dir().join(format!("{id}.blob")));
    }
}

/// Space used by chats and attachments, in bytes.
pub fn disk_usage() -> u64 {
    let mut n = 0;
    for d in [chats_dir(), blobs_dir()] {
        if let Ok(rd) = std::fs::read_dir(d) {
            n += rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>();
        }
    }
    n
}

// ---------------------------------------------------------------- projects

pub fn projects() -> Vec<Project> {
    load();
    let mut v = STATE.with(|s| s.borrow().projects.clone());
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

pub fn project(id: &str) -> Option<Project> {
    if id.is_empty() {
        return None;
    }
    load();
    STATE.with(|s| s.borrow().projects.iter().find(|p| p.id == id).cloned())
}

fn save_projects() -> bool {
    let list = STATE.with(|s| s.borrow().projects.clone());
    let ok = serde_json::to_vec(&list).map(|j| write_sealed(&dir().join("projects.sealed"), &j)).unwrap_or(false);
    notify("projects");
    ok
}

pub fn save_project(p: &Project) -> bool {
    load();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match s.projects.iter_mut().find(|x| x.id == p.id) {
            Some(x) => *x = p.clone(),
            None => s.projects.push(p.clone()),
        }
    });
    save_projects()
}

/// Deletes a project; its chats stay, outside any project.
pub fn delete_project(id: &str) {
    STATE.with(|s| s.borrow_mut().projects.retain(|p| p.id != id));
    save_projects();
    let ids: Vec<String> = STATE.with(|s| s.borrow().chats.iter().filter(|c| c.project == id).map(|c| c.id.clone()).collect());
    for c in ids {
        update(&c, |c| c.project.clear());
    }
}

pub fn replace_projects(list: Vec<Project>) {
    load();
    STATE.with(|s| s.borrow_mut().projects = list);
    save_projects();
}
