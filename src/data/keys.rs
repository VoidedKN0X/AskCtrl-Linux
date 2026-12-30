// SPDX-License-Identifier: GPL-3.0-only
//! Secrets kept in the keyring (gnome-keyring through org.freedesktop.secrets), never in a file:
//! the providers' API keys, the key that seals your chats on disk, and the app lock's pepper and
//! fingerprint keys. Items carry the app id, so a test instance (ASKCTRL_TEST=1) has its own.
//! The 32-byte keys are random, made the first time and never replaced. Nothing here logs.

use super::guard::{self, Secret};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use aes_gcm::aead::{Aead, KeyInit};
use base64::Engine;
use rand::RngCore;

static CACHE: Mutex<Option<HashMap<&'static str, [u8; 32]>>> = Mutex::new(None);

pub const LOCK_PEPPER: &str = "lock-pepper";
pub const LOCK_BIOMETRIC: &str = "lock-biometric";
/// Seals the chats, projects and attachments on disk (AES-256-GCM).
pub const HISTORY: &str = "history";

static SECRETS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

/// The API key of provider `name`; remembered once the keyring has answered. Err: it didn't.
pub fn secret(name: &str) -> Result<Option<String>, ()> {
    if let Some(v) = SECRETS.lock().ok().and_then(|c| c.as_ref().and_then(|m| m.get(name).cloned())) {
        return Ok(v);
    }
    if silent() {
        return Err(());
    }
    let v = ask("api-key", Some(name), Secret::Get, patience())?.and_then(|b| String::from_utf8(b).ok()).filter(|s| !s.is_empty());
    // (One saved or removed while this was read stays as it is now.)
    let Ok(mut c) = SECRETS.lock() else { return Ok(v) };
    Ok(c.get_or_insert_with(HashMap::new).entry(name.to_string()).or_insert(v).clone())
}

/// Stores (or with an empty value removes) the API key of provider `name`. False when the keyring
/// can't be used.
pub fn set_secret(name: &str, value: &str) -> bool {
    let v = value.trim();
    guard::ask_again();
    let what = if v.is_empty() { Secret::Delete } else { Secret::Put { label: format!("AskCtrl API key ({name})"), value: v.as_bytes().to_vec() } };
    let ok = ask("api-key", Some(name), what, patience()).is_ok();
    if ok {
        if let Ok(mut c) = SECRETS.lock() {
            c.get_or_insert_with(HashMap::new).insert(name.to_string(), Some(v.to_string()).filter(|s| !s.is_empty()));
        }
    }
    ok
}

/// Test instances only (ASKCTRL_TEST=1 with ASKCTRL_TEST_KEY): a key for `name` kept in memory,
/// never in the keyring, for talking to the local mock server.
pub fn preset_for_test(name: &str, value: &str) {
    if crate::is_test() {
        if let Ok(mut c) = SECRETS.lock() {
            c.get_or_insert_with(HashMap::new).insert(name.to_string(), Some(value.to_string()));
        }
    }
}

pub fn has_secret(name: &str) -> bool {
    // (Not known while the keyring says nothing: then a chat says so when you send.)
    secret(name) != Ok(None)
}

fn label(kind: &str) -> String {
    format!("AskCtrl {kind}")
}

/// The keyring hasn't answered (yet): your chats and API keys can't be read, and nothing is taken for
/// missing.
static SILENT: AtomicBool = AtomicBool::new(false);
/// Ends the pause before the keyring is asked again.
static NOW: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);

pub fn silent() -> bool {
    SILENT.load(Ordering::SeqCst)
}

/// Asks the keyring for the key of the chats, off the main thread, and waits at most two seconds. When
/// it takes longer it's asked again by itself (after 5 seconds, then ever less often, up to once a
/// minute), and `later` runs on the main thread when it has answered.
pub fn start(later: impl FnOnce() + Send + 'static) {
    if SILENT.swap(true, Ordering::SeqCst) {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let (go, now) = mpsc::channel();
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(go);
    std::thread::spawn(move || {
        let mut wait = 5;
        while get(HISTORY, false).is_err() {
            let _ = now.recv_timeout(Duration::from_secs(wait));
            while now.try_recv().is_ok() {}
            wait = (wait * 2).min(60);
        }
        SILENT.store(false, Ordering::SeqCst);
        // (Nobody waits any more after two seconds: the receiver is gone.)
        if tx.send(()).is_err() {
            gtk::glib::MainContext::default().invoke(later);
        }
        // The API keys too, while the keyring is open: looked up only when a chat opens, the window stood still for up to
        // 15 seconds if the keyring had been shut meanwhile and asked for its password.
        for p in super::providers::all() {
            let _ = secret(&p.id);
        }
    });
    let _ = rx.recv_timeout(Duration::from_secs(2));
}

/// "Try again", or AskCtrl came back in front.
pub fn try_now() {
    if silent() {
        guard::ask_again();
        if let Some(n) = NOW.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = n.send(());
        }
    }
}

/// One keyring request (guard.rs's one function), from any thread (the GTK main thread or a Tokio
/// worker): on a thread and runtime of its own, as the shared one may have every worker waiting on
/// the keyring. Err: it didn't answer or refused, or not within `wait`; then nothing is known
/// about the item.
fn ask(kind: &str, provider: Option<&str>, what: Secret, wait: Duration) -> Result<Option<Vec<u8>>, ()> {
    std::thread::scope(|s| {
        s.spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| ())?;
            rt.block_on(async { tokio::time::timeout(wait, guard::keyring_of(crate::app_id(), kind, provider.map(|p| ("provider", p)), what)).await.map_err(|_| ())? })
        })
        .join()
        .unwrap_or(Err(()))
    })
}

/// Somebody is waiting for the answer in front of the screen: a keyring that says nothing (a prompt
/// nobody sees, a stuck service) is given up on after this.
const WAIT: Duration = Duration::from_secs(15);

/// The same for a request made on this thread. Every step of one has its own limit in guard.rs (15 s for an answer, two
/// minutes for the question about the keyring's password, so there is time to type it), and other threads need no more
/// than that. The window's own thread stands still meanwhile: never longer than [WAIT].
fn patience() -> Duration {
    if on_main() { WAIT } else { 10 * WAIT }
}

fn on_main() -> bool {
    std::thread::current().name() == Some("main")
}

static GETTING: Mutex<()> = Mutex::new(());

/// The turn for a lookup. Another one may have it as long as the keyring's question is up. None: not in time.
fn turn(until: Option<Instant>) -> Option<MutexGuard<'static, ()>> {
    let Some(t) = until else { return Some(GETTING.lock().unwrap_or_else(|e| e.into_inner())) };
    loop {
        match GETTING.try_lock() {
            Ok(g) => return Some(g),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() >= t => return None,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn cached(kind: &str) -> Option<[u8; 32]> {
    CACHE.lock().ok()?.as_ref()?.get(kind).copied()
}

/// The key `kind`, made (and stored) the first time when `create`. Ok(None): the keyring answered
/// and has none (or one that isn't a key). Err: it didn't answer; never taken for "none yet", as a
/// new key would take the place of the one in use.
pub fn get(kind: &'static str, create: bool) -> Result<Option<[u8; 32]>, ()> {
    if let Some(k) = cached(kind) {
        return Ok(Some(k));
    }
    // One lookup at a time: two callers at once must not each make (and store) a key.
    let _one_at_a_time = turn(on_main().then(|| Instant::now() + WAIT)).ok_or(())?;
    // (Found by the one before, perhaps.)
    if let Some(k) = cached(kind) {
        return Ok(Some(k));
    }
    let key = get_or_make(create, |what| ask(kind, None, what, patience()), &label(kind))?;
    if let (Some(k), Ok(mut c)) = (key, CACHE.lock()) {
        c.get_or_insert_with(HashMap::new).insert(kind, k);
    }
    Ok(key)
}

fn get_or_make(create: bool, ask: impl Fn(Secret) -> Result<Option<Vec<u8>>, ()>, label: &str) -> Result<Option<[u8; 32]>, ()> {
    let read = |b: Vec<u8>| std::str::from_utf8(&b).ok().and_then(unb64).and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok());
    if let Some(b) = ask(Secret::GetKey)? {
        return Ok(read(b));
    }
    if !create {
        return Ok(None);
    }
    let mut k = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut k);
    ask(Secret::PutNew { label: label.to_string(), value: b64(&k).into_bytes() })?;
    // Only used once it's safely in the keyring.
    match ask(Secret::GetKey)?.and_then(read) {
        Some(back) if back == k => Ok(Some(k)),
        _ => Err(()),
    }
}

/// Deletes the key `kind` (turning the app lock off, fingerprint unlock off).
pub fn delete(kind: &'static str) {
    if let Ok(mut c) = CACHE.lock() {
        if let Some(m) = c.as_mut() {
            m.remove(kind);
        }
    }
    let _ = ask(kind, None, Secret::Delete, patience());
}

/// AES-256-GCM with a random 12-byte nonce in front.
pub fn seal(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(key).expect("key length");
    let mut iv = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut iv);
    let mut out = iv.to_vec();
    out.extend(cipher.encrypt(aes_gcm::Nonce::from_slice(&iv), plain).expect("encrypt"));
    out
}

pub fn open(key: &[u8; 32], data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 12 + 16 {
        return None;
    }
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(key).ok()?;
    cipher.decrypt(aes_gcm::Nonce::from_slice(&data[..12]), &data[12..]).ok()
}

pub fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

pub fn unb64(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(s).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_waits_for_its_turn_only_so_long() {
        let held = GETTING.lock().unwrap_or_else(|e| e.into_inner());
        let t = Instant::now();
        assert!(turn(Some(t + Duration::from_millis(200))).is_none());
        assert!(t.elapsed() < Duration::from_secs(2));
        drop(held);
        assert!(turn(Some(Instant::now() + Duration::from_secs(5))).is_some());
        assert!(turn(None).is_some());
        // (No thread of a test is the window's.)
        assert!(patience() > Duration::from_secs(130));
    }
    use std::cell::RefCell;

    /// A keyring with one place: `up` says whether it answers.
    struct Fake {
        item: RefCell<Option<Vec<u8>>>,
        up: RefCell<Vec<bool>>,
    }

    impl Fake {
        fn ask(&self, what: Secret) -> Result<Option<Vec<u8>>, ()> {
            let mut up = self.up.borrow_mut();
            if !(if up.len() > 1 { up.remove(0) } else { up[0] }) {
                return Err(());
            }
            let mut item = self.item.borrow_mut();
            match what {
                Secret::Get | Secret::GetKey => return Ok(item.clone()),
                Secret::Put { value, .. } => *item = Some(value),
                Secret::PutNew { value, .. } => *item = Some(item.take().unwrap_or(value)),
                Secret::Delete => *item = None,
            }
            Ok(None)
        }
    }

    #[test]
    fn a_failed_read_never_makes_a_key() {
        let old = b64(&[9; 32]).into_bytes();
        // Silent for the read, back for whatever would come next: nothing comes next.
        let k = Fake { item: RefCell::new(Some(old.clone())), up: RefCell::new(vec![false, true]) };
        assert_eq!(get_or_make(true, |w| k.ask(w), "x"), Err(()));
        assert_eq!(*k.item.borrow(), Some(old.clone()));
        assert_eq!(get_or_make(true, |w| k.ask(w), "x"), Ok(Some([9; 32])));
        // Something that isn't a key isn't replaced either.
        let k = Fake { item: RefCell::new(Some(b"odd".to_vec())), up: RefCell::new(vec![true]) };
        assert_eq!(get_or_make(true, |w| k.ask(w), "x"), Ok(None));
        assert_eq!(*k.item.borrow(), Some(b"odd".to_vec()));
        // None there: one is made, once, and only used when it reads back.
        let k = Fake { item: RefCell::new(None), up: RefCell::new(vec![true]) };
        assert_eq!(get_or_make(false, |w| k.ask(w), "x"), Ok(None));
        let made = get_or_make(true, |w| k.ask(w), "x").unwrap().unwrap();
        assert_eq!(get_or_make(true, |w| k.ask(w), "x"), Ok(Some(made)));
        let k = Fake { item: RefCell::new(None), up: RefCell::new(vec![true, true, false]) };
        assert_eq!(get_or_make(true, |w| k.ask(w), "x"), Err(()));
    }
}
