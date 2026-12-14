// SPDX-License-Identifier: GPL-3.0-only
//! Secrets kept in the keyring (gnome-keyring through org.freedesktop.secrets), never in a file:
//! the providers' API keys, the key that seals your chats on disk, and the app lock's pepper and
//! fingerprint keys. Items carry the app id, so a test instance (ASKCTRL_TEST=1) has its own.
//! The 32-byte keys are random, made the first time and never replaced. Nothing here logs.

use std::collections::HashMap;
use std::sync::Mutex;

use aes_gcm::aead::{Aead, KeyInit};
use base64::Engine;
use rand::RngCore;

static CACHE: Mutex<Option<HashMap<&'static str, [u8; 32]>>> = Mutex::new(None);

pub const LOCK_PEPPER: &str = "lock-pepper";
pub const LOCK_BIOMETRIC: &str = "lock-biometric";
/// Seals the chats, projects and attachments on disk (AES-256-GCM).
pub const HISTORY: &str = "history";

static SECRETS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

fn secret_attrs(name: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", crate::app_id()), ("kind", "api-key"), ("provider", name)])
}

/// The API key of provider `name` (cached after the first look).
pub fn secret(name: &str) -> Option<String> {
    if let Some(v) = SECRETS.lock().ok().and_then(|c| c.as_ref().and_then(|m| m.get(name).cloned())) {
        return v;
    }
    let n = name.to_string();
    let v = block(async move {
        let kr = keyring().await?;
        let items = kr.search_items(&secret_attrs(&n)).await.ok()?;
        let s = items.first()?.secret().await.ok()?;
        String::from_utf8(s.to_vec()).ok().filter(|s| !s.is_empty())
    });
    if let Ok(mut c) = SECRETS.lock() {
        c.get_or_insert_with(HashMap::new).insert(name.to_string(), v.clone());
    }
    v
}

/// Stores (or with an empty value removes) the API key of provider `name`. False when the keyring
/// can't be used.
pub fn set_secret(name: &str, value: &str) -> bool {
    let (n, v) = (name.to_string(), value.trim().to_string());
    let ok = block(async move {
        let Some(kr) = keyring().await else { return false };
        if v.is_empty() {
            return kr.delete(&secret_attrs(&n)).await.is_ok();
        }
        kr.create_item(&format!("AskCtrl API key ({n})"), &secret_attrs(&n), v.into_bytes(), true).await.is_ok()
    });
    if ok {
        if let Ok(mut c) = SECRETS.lock() {
            c.get_or_insert_with(HashMap::new).insert(name.to_string(), Some(value.trim().to_string()).filter(|s| !s.is_empty()));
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
    secret(name).is_some()
}

fn attrs(kind: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", crate::app_id()), ("kind", kind)])
}

fn label(kind: &str) -> String {
    format!("AskCtrl {kind}")
}

async fn keyring() -> Option<oo7::Keyring> {
    let kr = oo7::Keyring::new().await.ok()?;
    let _ = kr.unlock().await;
    Some(kr)
}

/// Runs `fut` to completion from any thread (the GTK main thread or a Tokio worker).
fn block<T: Send + Default + 'static>(fut: impl std::future::Future<Output = T> + Send + 'static) -> T {
    // A keyring that doesn't answer (a prompt nobody sees, a stuck service) gives up after 15 s
    // instead of hanging the window: the same as no keyring.
    let fut = async move { tokio::time::timeout(std::time::Duration::from_secs(15), fut).await.unwrap_or_default() };
    if tokio::runtime::Handle::try_current().is_ok() {
        // A runtime of its own: the shared one may have every worker waiting on the keyring.
        std::thread::spawn(move || tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime").block_on(fut)).join().expect("keyring thread")
    } else {
        crate::rt::rt().block_on(fut)
    }
}

static GETTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The key `kind`, made (and stored) the first time when `create`. None when the keyring can't be used.
pub fn get(kind: &'static str, create: bool) -> Option<[u8; 32]> {
    // One lookup at a time: two stores loading at once must not each make (and store) a key.
    let _one_at_a_time = GETTING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = CACHE.lock().ok().and_then(|c| c.as_ref().and_then(|m| m.get(kind).copied())) {
        return Some(k);
    }
    let key = block(async move {
        let kr = keyring().await?;
        if let Ok(items) = kr.search_items(&attrs(kind)).await {
            if let Some(item) = items.first() {
                if let Ok(s) = item.secret().await {
                    let b = base64::engine::general_purpose::STANDARD.decode(s.as_bytes()).ok()?;
                    if b.len() == 32 {
                        let mut k = [0u8; 32];
                        k.copy_from_slice(&b);
                        return Some(k);
                    }
                }
            }
        }
        if !create {
            return None;
        }
        let mut k = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut k);
        let v = base64::engine::general_purpose::STANDARD.encode(k);
        kr.create_item(&label(kind), &attrs(kind), v.into_bytes(), true).await.ok()?;
        Some(k)
    })?;
    if let Ok(mut c) = CACHE.lock() {
        c.get_or_insert_with(HashMap::new).insert(kind, key);
    }
    Some(key)
}

/// Deletes the key `kind` (turning the app lock off, fingerprint unlock off).
pub fn delete(kind: &'static str) {
    if let Ok(mut c) = CACHE.lock() {
        if let Some(m) = c.as_mut() {
            m.remove(kind);
        }
    }
    block(async move {
        if let Some(kr) = keyring().await {
            let _ = kr.delete(&attrs(kind)).await;
        }
    });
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
