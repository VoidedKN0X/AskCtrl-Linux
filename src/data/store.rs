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
use crate::intact;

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
    /// The projects' file is there, but can't be read or kept aside: the empty list says nothing.
    projects_unread: bool,
    /// Files of chats that are there but can't be opened.
    unopened: Vec<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Weak: each screen keeps its own watcher (release::tie), so a closed screen goes with it.
    static WATCHERS: RefCell<Vec<std::rc::Weak<dyn Fn(&str)>>> = const { RefCell::new(Vec::new()) };
    /// Attachments stored since the app started: one may not be in a chat yet.
    static NEW: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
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
    let mut unopened = vec![];
    if let Ok(rd) = std::fs::read_dir(chats_dir()) {
        for e in rd.flatten() {
            if e.path().extension().is_some_and(|x| x == "chat") {
                match std::fs::read(e.path()).ok().and_then(|b| keys::open(&k, &b)).and_then(|p| serde_json::from_slice::<Conversation>(&p).ok()) {
                    Some(c) => chats.push(c),
                    // It stays as it is: nothing else is ever saved under its name.
                    None => unopened.push(e.file_name().to_string_lossy().into_owned()),
                }
            }
        }
    }
    for b in NEW.with(|n| left_behind(&chats_dir(), &blobs_dir(), &chats, &n.borrow())) {
        let _ = std::fs::remove_file(b);
    }
    let (projects, unread) = read_projects(&projects_file(), &k);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.loaded = true;
        s.chats = chats;
        s.projects = projects;
        s.projects_unread = unread;
        s.unopened = unopened;
    });
    true
}

/// Attachments no chat has: chosen, but never sent (earlier versions left them). None of them while anything about
/// the chats isn't certain: a chat that wasn't opened, or anything else in their folder, may have some of these.
fn left_behind(chats_dir: &std::path::Path, blobs_dir: &std::path::Path, chats: &[Conversation], new: &[String]) -> Vec<PathBuf> {
    let Ok(there) = std::fs::read_dir(chats_dir).and_then(|d| d.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<Result<Vec<_>, _>>()) else { return vec![] };
    let opened: std::collections::HashSet<String> = chats.iter().map(|c| format!("{}.chat", c.id)).collect();
    if there.is_empty() || there.len() != opened.len() || !there.iter().all(|n| opened.contains(n)) {
        return vec![];
    }
    let used: std::collections::HashSet<&str> = chats.iter().flat_map(|c| &c.nodes).flat_map(|n| &n.attachments).map(|a| a.blob.as_str()).chain(new.iter().map(|n| n.as_str())).collect();
    let Ok(blobs) = std::fs::read_dir(blobs_dir) else { return vec![] };
    blobs.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "blob") && p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| safe(s) && !used.contains(s))).collect()
}

pub fn projects_file() -> PathBuf {
    dir().join("projects.sealed")
}

/// A list that can't be opened is kept under another name before a new one is saved. True: it's there, but can't be
/// read now (nothing is written over it then).
fn read_projects(p: &std::path::Path, k: &[u8; 32]) -> (Vec<Project>, bool) {
    match intact::bytes(p) {
        Ok(Some(b)) => match keys::open(k, &b) {
            Some(plain) => (intact::parse(p, &plain).0, false),
            None => {
                intact::damaged(p);
                (vec![], false)
            }
        },
        Ok(None) => (vec![], false),
        Err(_) => (vec![], true),
    }
}

/// Whether [`projects`] is what is saved: not while the keyring is silent or the file can't be read. No backup is
/// made of it, and nothing said about it, until then.
pub fn projects_known() -> bool {
    load() && !STATE.with(|s| s.borrow().projects_unread)
}

/// How many chats can't be opened, once: again only when there are more of them.
pub fn take_unopened() -> usize {
    let names = STATE.with(|s| s.borrow().unopened.clone());
    let told = dir().join("chats-unopened.json");
    let before: Vec<String> = std::fs::read(&told).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if names.iter().all(|n| before.contains(n)) {
        return 0;
    }
    if let Ok(j) = serde_json::to_vec(&names) {
        let _ = intact::write(&told, &j);
    }
    names.len()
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
    intact::write(path, &keys::seal(&k, plain)).is_ok()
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

/// [write_sealed], and a failure is said (saved.rs).
fn keep(path: &std::path::Path, plain: &[u8]) -> bool {
    crate::saved::tell(write_sealed(path, plain).then_some(()).ok_or(()))
}

/// Saves `c` (sealed) and tells the screens. False: it couldn't be saved, which is said.
pub fn save(c: &Conversation) -> bool {
    put(c);
    if !safe(&c.id) {
        return false;
    }
    let Ok(j) = serde_json::to_vec(c) else { return false };
    keep(&chats_dir().join(format!("{}.chat", c.id)), &j)
}

/// Changes chat `id` with `f` and saves it.
pub fn update(id: &str, f: impl FnOnce(&mut Conversation)) -> bool {
    let Some(mut c) = chat(id) else { return false };
    f(&mut c);
    save(&c)
}

/// False: its file couldn't be deleted, so the chat and its attachments stay.
pub fn delete(id: &str) -> bool {
    if safe(id) && std::fs::remove_file(chats_dir().join(format!("{id}.chat"))).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
        return false;
    }
    let blobs: Vec<String> = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let blobs = s.chats.iter().filter(|c| c.id == id).flat_map(|c| c.nodes.iter().flat_map(|n| n.attachments.iter().map(|a| a.blob.clone()))).collect();
        s.chats.retain(|c| c.id != id);
        blobs
    });
    for b in blobs {
        delete_blob(&b);
    }
    notify(id);
    true
}

/// Deletes every chat and attachment ("Delete all chats"). The projects' file isn't touched: it may not be readable now.
/// False: something is still there.
pub fn delete_chats() -> bool {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.chats.clear();
        s.unopened.clear();
    });
    let gone = [chats_dir(), blobs_dir()].iter().fold(true, |ok, d| remove_folder(d) && ok);
    if gone {
        let _ = std::fs::remove_file(dir().join("chats-unopened.json"));
    } else {
        // What is left is read again, so it shows.
        STATE.with(|s| s.borrow_mut().loaded = false);
    }
    notify("all");
    gone
}

/// True: nothing is there (any more).
fn remove_folder(d: &std::path::Path) -> bool {
    let _ = std::fs::remove_dir_all(d);
    d.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

#[cfg(test)]
#[test]
fn only_what_is_gone_is_called_deleted() {
    use std::os::unix::fs::PermissionsExt;
    unsafe extern "C" {
        fn setfsuid(uid: u32) -> i32;
    }
    // (Also refused when the tests run as root.)
    unsafe { setfsuid(65534) };
    let d = std::env::temp_dir().join(format!("askctrl-gone-{}", std::process::id()));
    let c = d.join("chats");
    assert!(remove_folder(&c), "never made");
    std::fs::create_dir_all(&c).unwrap();
    std::fs::write(c.join("a.chat"), b"x").unwrap();
    std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o500)).unwrap();
    assert!(!remove_folder(&c) && c.join("a.chat").exists());
    std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(remove_folder(&c));
    std::fs::remove_dir_all(&d).unwrap();
}

/// Deletes every chat, project and attachment ("Forgot PIN?").
pub fn delete_all() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.chats.clear();
        s.projects.clear();
        s.unopened.clear();
    });
    let _ = std::fs::remove_dir_all(chats_dir());
    let _ = std::fs::remove_dir_all(blobs_dir());
    let _ = std::fs::remove_file(projects_file());
    let _ = std::fs::remove_file(dir().join("chats-unopened.json"));
    intact::forget(&dir());
    notify("all");
}

// ---------------------------------------------------------------- attachments

/// Stores an attachment's bytes, sealed. Returns its id.
pub fn put_blob(bytes: &[u8]) -> Option<String> {
    let id = askcore::chat::new_id();
    NEW.with(|n| n.borrow_mut().push(id.clone()));
    write_sealed(&blobs_dir().join(format!("{id}.blob")), bytes).then_some(id)
}

/// Why an attachment can't be opened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoBlob {
    /// The keyring doesn't answer: the file is there, and opens later.
    Silent,
    /// The file is gone, or can't be read or decrypted.
    Lost,
}

pub fn blob(id: &str) -> Result<Vec<u8>, NoBlob> {
    if !safe(id) {
        return Err(NoBlob::Lost);
    }
    let k = key().ok_or(NoBlob::Silent)?;
    std::fs::read(blobs_dir().join(format!("{id}.blob"))).ok().and_then(|b| keys::open(&k, &b)).ok_or(NoBlob::Lost)
}

/// Remembers that a chat has said which of its files can't be opened any more.
pub fn loss_said(conv: &str, blobs: &[String]) {
    let Some(mut c) = chat(conv) else { return };
    for a in c.nodes.iter_mut().flat_map(|n| &mut n.attachments).filter(|a| blobs.contains(&a.blob)) {
        a.loss_said = true;
    }
    save(&c);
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
    let ok = serde_json::to_vec(&list).map(|j| keep(&projects_file(), &j)).unwrap_or(false);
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

/// Deletes a project; its chats stay, outside any project. False: it couldn't be saved, and nothing has changed.
pub fn delete_project(id: &str) -> bool {
    let list = projects().into_iter().filter(|p| p.id != id).collect();
    if !replace_projects(list) {
        return false;
    }
    let ids: Vec<String> = STATE.with(|s| s.borrow().chats.iter().filter(|c| c.project == id).map(|c| c.id.clone()).collect());
    for c in ids {
        update(&c, |c| c.project.clear());
    }
    true
}

/// False: nothing has changed on the disk (nor here, when the saved ones can't be read now).
pub fn replace_projects(list: Vec<Project>) -> bool {
    if !projects_known() {
        return false;
    }
    let before = STATE.with(|s| std::mem::replace(&mut s.borrow_mut().projects, list));
    let ok = save_projects();
    if !ok {
        STATE.with(|s| s.borrow_mut().projects = before);
        notify("projects");
    }
    ok
}

#[cfg(test)]
#[test]
fn projects_that_cant_be_read_arent_none() {
    let d = std::env::temp_dir().join(format!("askctrl-projects-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let (p, k) = (d.join("projects.sealed"), [7u8; 32]);
    assert_eq!(read_projects(&p, &k), (vec![], false), "none yet");
    let one = vec![Project { id: "a".into(), name: "Trip".into(), ..Default::default() }];
    std::fs::write(&p, keys::seal(&k, &serde_json::to_vec(&one).unwrap())).unwrap();
    assert_eq!(read_projects(&p, &k), (one, false));
    std::fs::remove_file(&p).unwrap();
    // (Something that can't be read as a file, also not by root.)
    std::fs::create_dir(&p).unwrap();
    assert_eq!(read_projects(&p, &k), (vec![], true));
    std::fs::remove_dir_all(&d).unwrap();
}

#[cfg(test)]
#[test]
fn only_attachments_of_no_chat_are_left_behind() {
    use askcore::chat::{AttachKind, Attachment, Node};
    let d = std::env::temp_dir().join(format!("askctrl-left-{}", std::process::id()));
    let (c, b) = (d.join("chats"), d.join("blobs"));
    std::fs::create_dir_all(&c).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    for n in ["sent.blob", "old.blob", "now.blob", "old.blob.tmp"] {
        std::fs::write(b.join(n), b"x").unwrap();
    }
    let new = vec!["now".to_string()];
    let att = Attachment { blob: "sent".into(), name: "a".into(), mime: "text/plain".into(), size: 1, kind: AttachKind::Text, loss_said: false };
    // (In any message, also one that isn't on the branch that shows.)
    let one = Conversation { id: "one".into(), nodes: vec![Node { attachments: vec![att], ..Default::default() }], ..Default::default() };
    assert!(left_behind(&c, &b, &[], &new).is_empty(), "no chats at all: nothing is certain");
    std::fs::write(c.join("one.chat"), b"x").unwrap();
    assert_eq!(left_behind(&c, &b, &[one.clone()], &new), vec![b.join("old.blob")]);
    // A chat that isn't opened, one kept aside, one whose name is another's, or a folder that can't be read.
    assert!(left_behind(&c, &b, &[], &new).is_empty());
    std::fs::write(c.join("one.chat.unreadable-1"), b"x").unwrap();
    assert!(left_behind(&c, &b, &[one.clone()], &new).is_empty());
    std::fs::rename(c.join("one.chat.unreadable-1"), c.join("two.chat")).unwrap();
    assert!(left_behind(&c, &b, &[one.clone()], &new).is_empty());
    assert!(left_behind(&c, &b, &[one.clone(), one.clone()], &new).is_empty());
    assert!(left_behind(&d.join("none"), &b, &[one], &new).is_empty());
    std::fs::remove_dir_all(&d).unwrap();
}
