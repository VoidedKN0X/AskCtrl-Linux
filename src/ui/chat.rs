// SPDX-License-Identifier: GPL-3.0-only
//! A conversation: the messages (your bubbles, the model's answers in Markdown), streaming answers
//! with Stop, Regenerate, editing an earlier message into a new branch and flipping between
//! branches, copying, attachments (images, PDFs, text files), web search, the model picker,
//! and sharing the chat as Markdown.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use askcore::api::{self, ApiError, Ev, Params, Turn};
use askcore::chat::{AttachKind, Attachment, Conversation, Node, Role, Source, new_id};
use askcore::models::{self, Kind};
use gtk::{gdk, gio, glib};

use crate::data::{prefs, providers, store, usage};
use crate::i18n::{f, t};
use crate::rt;
use crate::ui::mdview::MdView;
use crate::ui::widgets;
use crate::ui::window::Window;

// ---------------------------------------------------------------- answers being written

/// What an answer being streamed has so far.
#[derive(Default, Clone)]
pub struct Live {
    pub text: String,
    pub thinking: String,
    /// A web search is running: its query ("" until known).
    pub searching: Option<String>,
    pub sources: Vec<Source>,
    pub notice: String,
}

struct Gen {
    node: String,
    abort: tokio::task::AbortHandle,
    live: Rc<RefCell<Live>>,
    /// Weak: each page keeps its own listener (release::tie).
    listeners: Vec<Weak<dyn Fn()>>,
}

thread_local! {
    static GENS: RefCell<HashMap<String, Gen>> = RefCell::new(HashMap::new());
    static PAGES: RefCell<Vec<Weak<Page>>> = const { RefCell::new(Vec::new()) };
    /// The pages on the navigation stack, kept alive until they're popped.
    static KEEP: RefCell<Vec<Rc<Page>>> = const { RefCell::new(Vec::new()) };
    static THUMBS: RefCell<HashMap<String, gdk::Texture>> = RefCell::new(HashMap::new());
}

pub fn generating(conv: &str) -> Option<String> {
    GENS.with(|g| g.borrow().get(conv).map(|x| x.node.clone()))
}

/// Whether an answer is being written in any chat.
pub fn any_generating() -> bool {
    GENS.with(|g| !g.borrow().is_empty())
}

fn live_of(conv: &str) -> Option<Rc<RefCell<Live>>> {
    GENS.with(|g| g.borrow().get(conv).map(|x| x.live.clone()))
}

fn listen(conv: &str, owner: &impl IsA<gtk::Widget>, f: impl Fn() + 'static) {
    GENS.with(|g| {
        if let Some(x) = g.borrow_mut().get_mut(conv) {
            x.listeners.retain(|f| f.strong_count() > 0);
            let f: Rc<dyn Fn()> = Rc::new(f);
            x.listeners.push(crate::ui::release::tie(owner, f));
        }
    });
}

fn tell(conv: &str) {
    let l: Vec<Rc<dyn Fn()>> = GENS.with(|g| g.borrow().get(conv).map(|x| x.listeners.iter().filter_map(|f| f.upgrade()).collect()).unwrap_or_default());
    for f in l {
        f();
    }
}

/// Nothing to save: drafts live with their page. Kept for the window's close handler.
pub fn save_drafts() {}

/// Stops every answer being written (the app lock's "Forgot PIN?").
pub fn stop_all() {
    let ids: Vec<String> = GENS.with(|g| g.borrow().keys().cloned().collect());
    for id in ids {
        stop(&id);
    }
}

/// Stops the answer being written in `conv`; what came so far is kept.
pub fn stop(conv: &str) {
    let Some(g) = GENS.with(|g| g.borrow_mut().remove(conv)) else { return };
    g.abort.abort();
    let live = g.live.borrow().clone();
    if let Some(mut c) = store::chat(conv) {
        if let Some(n) = c.node_mut(&g.node) {
            n.text = live.text;
            n.thinking = live.thinking;
            n.sources = live.sources;
            n.notice = live.notice;
            n.stop = "stopped".into();
        }
        c.updated = store::now();
        store::save(&c);
    }
    refresh_pages(conv);
}

fn refresh_pages(conv: &str) {
    let pages: Vec<Rc<Page>> = PAGES.with(|p| {
        let mut p = p.borrow_mut();
        p.retain(|w| w.upgrade().is_some());
        p.iter().filter_map(|w| w.upgrade()).collect()
    });
    for p in pages {
        if p.conv.borrow().id == conv {
            p.reload();
        }
    }
}

/// Why an address isn't used, and what to do.
pub const PLAIN_HTTP: &str = "AskCtrl uses plain http:// only for addresses on your own network (like 192.168…, a .lan name or this phone): over the internet, your API key and chats could be read on the way. Use https:// for a server on the internet.";

/// The text of an API error, in your language.
pub fn error_text(e: &ApiError, model: &str) -> String {
    let detail = if e.message.is_empty() { String::new() } else { format!("\n{}", e.message) };
    match (e.status, e.kind.as_str()) {
        (401 | 403, _) | (_, "authentication_error" | "permission_error") => format!("{}{detail}", t("The API key was refused. Check it in Settings > Providers.")),
        (429, _) | (_, "rate_limit_error") => format!("{}{detail}", t("Too many requests, or your credit ran out. Try again in a moment, or check your account's limits and balance.")),
        (529 | 503, _) | (_, "overloaded_error") => t("The service is overloaded. Try again in a moment.").to_string(),
        // (Asked for the list of models, not for one of them: it is the address.)
        (404, _) | (_, "not_found_error") if model.is_empty() => t("The server's answer wasn't understood. Check the server's address.").to_string(),
        (404, _) | (_, "not_found_error") => format!("{}{detail}", f("The model {model} wasn't found. Pick another one.", &[("model", &model)])),
        // The HTTP library's own words (URLs, "client error (SendRequest)") mean nothing to you.
        (0, "connect" | "network") => t("Couldn't reach the server. Check your connection and the server's address.").to_string(),
        (_, "bad_response") => t("The server's answer wasn't understood. Check the server's address.").to_string(),
        (0, "plain_http") => format!("{} {}", t(PLAIN_HTTP), t("Nothing was sent. Change the address in Settings > Providers; a saved key stays.")),
        (0, "timeout") => t("The server took too long to answer.").to_string(),
        (400 | 413, _) | (_, "invalid_request_error") => format!("{}{detail}", t("The request was refused.")),
        (s, _) if s > 0 => format!("{}{detail}", f("Error {code}", &[("code", &s)])),
        _ => format!("{}{detail}", t("Something went wrong.")),
    }
}

fn system_prompt(c: &Conversation) -> String {
    let p = prefs::load();
    let mut parts = vec![];
    if let Some(pr) = store::project(&c.project) {
        if !pr.instructions.trim().is_empty() {
            parts.push(pr.instructions.trim().to_string());
        }
    }
    if !p.about_you.trim().is_empty() {
        parts.push(format!("About the user (their own words):\n{}", p.about_you.trim()));
    }
    parts.join("\n\n")
}

/// What a running answer sends to the chat.
enum Out {
    Ev(Ev),
    /// Files of earlier messages that can't be opened any more, and that the chat hasn't named yet.
    Lost(Vec<Attachment>),
}

/// One more line under the answer.
fn note(notes: &mut String, line: &str) {
    if !notes.is_empty() {
        notes.push('\n');
    }
    notes.push_str(line);
}

/// The messages as sent, and the lost files to name in the chat. A file that can't be opened any more stops the
/// message it came with; from an earlier one it is left out, and the model reads which file is missing there.
fn turns(path: &[Node], anthropic: bool, open: impl Fn(&str) -> Result<Vec<u8>, store::NoBlob>) -> Result<(Vec<Turn>, Vec<Attachment>), ApiError> {
    let failed = |kind: &str, message: String| ApiError { status: 0, kind: kind.into(), message };
    let (mut turns, mut unsaid) = (vec![], vec![]);
    for (i, n) in path.iter().enumerate() {
        let (mut files, mut lost) = (vec![], vec![]);
        for a in &n.attachments {
            match open(&a.blob) {
                Ok(data) => files.push(api::File { name: a.name.clone(), mime: a.mime.clone(), kind: a.kind, data }),
                Err(store::NoBlob::Silent) => return Err(failed("files_silent", String::new())),
                Err(store::NoBlob::Lost) => lost.push(a),
            }
        }
        let names = lost.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
        if i + 1 == path.len() && !lost.is_empty() {
            return Err(failed("file_lost", names));
        }
        let mut text = n.text.clone();
        if !lost.is_empty() {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&format!("[Attached here, but no longer available on the user's device, so you can't see it: {names}]"));
        }
        unsaid.extend(lost.into_iter().filter(|a| !a.loss_said).cloned());
        turns.push(Turn {
            role: n.role,
            text,
            files,
            raw: if anthropic && providers::kind(&n.provider) == Kind::Anthropic && n.stop != "stopped" && n.stop != "error" { n.raw.clone() } else { None },
        });
    }
    Ok((turns, unsaid))
}

/// Writes a new answer under the message `user_node`, with the chat's model (or the one given).
fn generate(conv_id: &str, user_node: &str, provider: &str, model: &str) {
    if generating(conv_id).is_some() {
        return;
    }
    let Some(mut c) = store::chat(conv_id) else { return };
    let node = Node { role: Role::Assistant, provider: provider.into(), model: model.into(), created: store::now(), ..Default::default() };
    let node_id = c.push(node, Some(user_node.to_string()));
    c.updated = store::now();
    store::save(&c);
    let kind = providers::kind(provider);
    // The history as sent: up to and including your message.
    let path: Vec<Node> = c.path().into_iter().filter(|n| n.id != node_id).cloned().collect();
    let p = prefs::load();
    let params = Params {
        model: model.into(),
        system: system_prompt(&c),
        max_tokens: p.max_tokens,
        temperature: if kind == Kind::Anthropic { None } else { p.temperature },
        effort: p.effort.clone(),
        show_thinking: p.show_thinking,
        thinking_budget: p.thinking_budget,
        web_search: c.web_search && kind != Kind::Compatible,
        caching: p.caching,
        fallbacks: p.fallbacks,
    };
    let (tx, rx) = async_channel::unbounded::<Out>();
    let provider_s = provider.to_string();
    let task = rt::rt().spawn(async move {
        let ep = match tokio::task::spawn_blocking(move || providers::endpoint(&provider_s)).await.unwrap_or(Ok(None)) {
            Ok(Some(ep)) => ep,
            r => {
                let e = r.err().unwrap_or(ApiError { status: 0, kind: "no_provider".into(), message: String::new() });
                let _ = tx.send(Out::Ev(Ev::Error(e))).await;
                return;
            }
        };
        // Attachments: opened (decrypted) here, off the main thread.
        let (turns, lost) = match turns(&path, kind == Kind::Anthropic, store::blob) {
            Ok(x) => x,
            Err(e) => {
                let _ = tx.send(Out::Ev(Ev::Error(e))).await;
                return;
            }
        };
        if !lost.is_empty() {
            let _ = tx.send(Out::Lost(lost)).await;
        }
        let send = move |e: Ev| {
            let _ = tx.send_blocking(Out::Ev(e));
        };
        api::stream(&ep, &params, &turns, &send).await;
    });
    let live = Rc::new(RefCell::new(Live::default()));
    GENS.with(|g| g.borrow_mut().insert(conv_id.to_string(), Gen { node: node_id.clone(), abort: task.abort_handle(), live: live.clone(), listeners: vec![] }));
    refresh_pages(conv_id);
    let (conv, provider, model) = (conv_id.to_string(), provider.to_string(), model.to_string());
    rt::spawn_local(async move {
        while let Ok(ev) = rx.recv().await {
            // Stopped meanwhile: the rest is dropped.
            if generating(&conv).as_deref() != Some(node_id.as_str()) {
                return;
            }
            let ev = match ev {
                Out::Ev(ev) => ev,
                Out::Lost(files) => {
                    let names: Vec<&str> = files.iter().map(|a| a.name.as_str()).collect();
                    note(&mut live.borrow_mut().notice, &f("{name} can't be opened any more. The message was sent without it.", &[("name", &names.join(", "))]));
                    store::loss_said(&conv, &files.iter().map(|a| a.blob.clone()).collect::<Vec<_>>());
                    tell(&conv);
                    continue;
                }
            };
            match ev {
                Ev::Text(s) => live.borrow_mut().text.push_str(&s),
                Ev::Thinking(s) => live.borrow_mut().thinking.push_str(&s),
                Ev::Searching(q) => live.borrow_mut().searching = Some(q),
                Ev::Sources(list) => {
                    let mut l = live.borrow_mut();
                    l.searching = None;
                    for s in list {
                        if !l.sources.iter().any(|x| x.url == s.url) {
                            l.sources.push(s);
                        }
                    }
                }
                Ev::Notice(n) => {
                    let parts: Vec<&str> = n.splitn(3, ':').collect();
                    let n = if parts.len() == 3 && parts[0] == "fallback" { f("{to} answered after {from} declined.", &[("to", &models::display_name(parts[2])), ("from", &models::display_name(parts[1]))]) } else { n };
                    note(&mut live.borrow_mut().notice, &n);
                }
                Ev::Done(o) => {
                    GENS.with(|g| g.borrow_mut().remove(&conv));
                    let l = live.borrow().clone();
                    let answered_by = if o.model.is_empty() { model.clone() } else { o.model.clone() };
                    let mut u = o.usage.clone();
                    u.cost = models::cost(&answered_by, providers::kind(&provider), &u, prefs::load().price(&answered_by));
                    usage::add(&provider, &answered_by, &u);
                    if let Some(mut c) = store::chat(&conv) {
                        if let Some(n) = c.node_mut(&node_id) {
                            n.text = l.text;
                            n.thinking = l.thinking;
                            n.sources = l.sources;
                            n.notice = l.notice;
                            n.raw = o.raw;
                            n.usage = Some(u);
                            n.stop = o.stop;
                            if !o.model.is_empty() && models::known(&o.model).is_some() {
                                n.model = o.model;
                            }
                        }
                        c.updated = store::now();
                        store::save(&c);
                    }
                    refresh_pages(&conv);
                    crate::ui::away::answered(&conv, true);
                    return;
                }
                Ev::Error(e) => {
                    GENS.with(|g| g.borrow_mut().remove(&conv));
                    let l = live.borrow().clone();
                    let msg = if e.kind == "no_provider" { t("This chat's provider is gone. Pick another model.").to_string() } else if e.kind == "keyring" { t("This phone's keyring isn't answering, so your API key can't be read. It's still there. Try again.").to_string() } else if e.kind == "files_silent" { t("This phone's keyring isn't answering, so the files in this chat can't be opened. They're still there. Try again.").to_string() } else if e.kind == "file_lost" { f("{name} can't be opened any more, so this message wasn't sent. Add the file again in a new message.", &[("name", &e.message)]) } else { error_text(&e, &model) };
                    if let Some(mut c) = store::chat(&conv) {
                        if let Some(n) = c.node_mut(&node_id) {
                            n.text = l.text;
                            n.thinking = l.thinking;
                            n.sources = l.sources;
                            n.notice = l.notice;
                            n.stop = "error".into();
                            n.error = msg;
                        }
                        c.updated = store::now();
                        store::save(&c);
                    }
                    refresh_pages(&conv);
                    crate::ui::away::answered(&conv, false);
                    return;
                }
            }
            tell(&conv);
        }
    });
}

// ---------------------------------------------------------------- attachments

const MAX_IMAGE_SIDE: i32 = 1568;
const MAX_PDF: u64 = 30 * 1024 * 1024;
const MAX_TEXT: u64 = 1024 * 1024;

fn is_text_name(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    ["txt", "md", "markdown", "csv", "tsv", "json", "xml", "yaml", "yml", "toml", "ini", "log", "rs", "py", "js", "ts", "c", "h", "cpp", "hpp", "java", "kt", "go", "rb", "php", "sh", "html", "css", "sql", "swift", "lua", "conf", "srt", "vtt", "tex"].contains(&ext.as_str())
}

/// Reads a file into an attachment (sealed in the store). Images larger than 1568 pixels are made
/// smaller first (the models see no more than that). Err: a reason to show.
pub fn attach_file(path: &std::path::Path) -> Result<Attachment, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let meta = std::fs::metadata(path).map_err(|_| t("Couldn't read the file").to_string())?;
    let head = {
        use std::io::Read;
        let mut b = vec![0u8; 4096];
        let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut b)).unwrap_or(0);
        b.truncate(n);
        b
    };
    // (Whatever it is called: the system's reader for these can get stuck for ever.)
    if crate::picsize::jpeg_xl(&head) {
        return Err(t("This image type isn't supported. Use JPEG, PNG, GIF or WebP.").into());
    }
    let (ctype, _) = gio::content_type_guess(Some(path), Some(&head[..]));
    let mime = gio::content_type_get_mime_type(&ctype).map(|m| m.to_string()).unwrap_or_else(|| "application/octet-stream".into());
    let (kind, mime, bytes) = if ["image/png", "image/jpeg", "image/gif", "image/webp"].contains(&mime.as_str()) {
        // (Before anything decodes it: a small file can hold more pixels than there is memory for.)
        if !crate::picsize::file_opens(path, crate::picsize::OWN) {
            return Err(t("This image can't be opened: it's damaged, or has too many pixels.").into());
        }
        let pb = match gtk::gdk_pixbuf::Pixbuf::from_file(path) {
            Ok(pb) => pb,
            // No loader for it here (WebP without its loader): sent as it is when it's small enough.
            Err(_) if meta.len() <= 3_500_000 => {
                let blob = store::put_blob(&std::fs::read(path).map_err(|_| t("Couldn't read the file").to_string())?).ok_or_else(|| t("Couldn't save the attachment (is the keyring unlocked?)").to_string())?;
                return Ok(Attachment { blob, name, mime, size: meta.len(), kind: AttachKind::Image, loss_said: false });
            }
            Err(_) => return Err(t("Couldn't open the image").into()),
        };
        // (The mark that says how the phone was held is lost with the smaller size, and the models and GTK don't read it.)
        let turned = pb.option("orientation").is_some_and(|o| o != "1");
        let pb = if turned { pb.apply_embedded_orientation().unwrap_or(pb) } else { pb };
        if turned || pb.width() > MAX_IMAGE_SIDE || pb.height() > MAX_IMAGE_SIDE || meta.len() > 3_500_000 {
            let scale = (MAX_IMAGE_SIDE as f64 / pb.width().max(pb.height()) as f64).min(1.0);
            let small = pb.scale_simple(((pb.width() as f64 * scale) as i32).max(1), ((pb.height() as f64 * scale) as i32).max(1), gtk::gdk_pixbuf::InterpType::Bilinear).ok_or_else(|| t("Couldn't open the image").to_string())?;
            let small = if small.has_alpha() { small.composite_color_simple(small.width(), small.height(), gtk::gdk_pixbuf::InterpType::Nearest, 255, 8, 0xFFFFFF, 0xFFFFFF).unwrap_or(small) } else { small };
            let jpeg = small.save_to_bufferv("jpeg", &[("quality", "85")]).map_err(|_| t("Couldn't open the image").to_string())?;
            (AttachKind::Image, "image/jpeg".to_string(), jpeg)
        } else {
            (AttachKind::Image, mime, std::fs::read(path).map_err(|_| t("Couldn't read the file").to_string())?)
        }
    } else if mime == "application/pdf" {
        if meta.len() > MAX_PDF {
            return Err(t("PDFs can be up to 30 MB").into());
        }
        (AttachKind::Pdf, mime, std::fs::read(path).map_err(|_| t("Couldn't read the file").to_string())?)
    } else if mime.starts_with("image/") {
        return Err(t("This image type isn't supported. Use JPEG, PNG, GIF or WebP.").into());
    } else {
        if meta.len() > MAX_TEXT {
            return Err(t("Text files can be up to 1 MB").into());
        }
        let b = std::fs::read(path).map_err(|_| t("Couldn't read the file").to_string())?;
        let textish = mime.starts_with("text/") || is_text_name(&name) || ["application/json", "application/xml", "application/x-yaml", "application/toml", "application/x-shellscript", "application/javascript", "application/sql"].contains(&mime.as_str());
        if !textish || std::str::from_utf8(&b).is_err() {
            return Err(t("Only images, PDFs and text files can be attached").into());
        }
        (AttachKind::Text, "text/plain".to_string(), b)
    };
    let blob = store::put_blob(&bytes).ok_or_else(|| t("Couldn't save the attachment (is the keyring unlocked?)").to_string())?;
    Ok(Attachment { blob, name, mime, size: bytes.len() as u64, kind, loss_said: false })
}

/// CameraCtrl, when it is installed: it takes one photo for another app (`--take-photo FILE`).
fn camera_program() -> Option<std::path::PathBuf> {
    glib::find_program_in_path("cameractrl")
}

fn thumbnail(a: &Attachment) -> Option<gdk::Texture> {
    if let Some(t) = THUMBS.with(|t| t.borrow().get(&a.blob).cloned()) {
        return Some(t);
    }
    let bytes = store::blob(&a.blob).ok().filter(|b| crate::picsize::opens(b, crate::picsize::OWN))?;
    let tex = gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()?;
    THUMBS.with(|t| t.borrow_mut().insert(a.blob.clone(), tex.clone()));
    Some(tex)
}

fn human_size(n: u64) -> String {
    if n < 1024 * 1024 { format!("{} kB", (n / 1024).max(1)) } else { format!("{:.1} MB", n as f64 / 1048576.0) }
}

/// An attachment as a chip (images as a small picture). `remove`: an × to take it off.
fn attachment_chip(a: &Attachment, remove: Option<Rc<dyn Fn()>>) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    b.add_css_class("attach-chip");
    if a.kind == AttachKind::Image {
        if let Some(tex) = thumbnail(a) {
            let pic = gtk::Picture::for_paintable(&tex);
            pic.set_content_fit(gtk::ContentFit::Cover);
            // Over a square of its size: by itself the picture takes all the room the message has.
            let square = gtk::Overlay::builder().child(&adw::Bin::builder().width_request(44).height_request(44).build()).overflow(gtk::Overflow::Hidden).valign(gtk::Align::Center).css_classes(["attach-thumb"]).build();
            square.add_overlay(&pic);
            b.append(&square);
        }
    } else {
        b.append(&gtk::Image::builder().icon_name(if a.kind == AttachKind::Pdf { "x-office-document-symbolic" } else { "text-x-generic-symbolic" }).pixel_size(20).css_classes(["row-tile"]).build());
    }
    let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
    names.set_valign(gtk::Align::Center);
    names.append(&gtk::Label::builder().label(&a.name).ellipsize(gtk::pango::EllipsizeMode::Middle).max_width_chars(16).xalign(0.0).css_classes(["attach-name"]).build());
    let kind = match a.kind {
        AttachKind::Image => t("Image"),
        AttachKind::Pdf => "PDF",
        AttachKind::Text => t("Text"),
    };
    names.append(&gtk::Label::builder().label(format!("{kind} · {}", human_size(a.size))).xalign(0.0).css_classes(["caption", "dim-label"]).build());
    b.append(&names);
    if let Some(r) = remove {
        let x = gtk::Button::builder().icon_name("window-close-symbolic").tooltip_text(t("Remove")).css_classes(["flat", "circular"]).valign(gtk::Align::Center).build();
        x.connect_clicked(move |_| r());
        b.append(&x);
    }
    b.upcast()
}

// ---------------------------------------------------------------- the page

pub struct Page {
    win: Window,
    conv: RefCell<Conversation>,
    /// Saved at least once (a new chat isn't until its first message).
    saved: Cell<bool>,
    messages: gtk::Box,
    scroller: gtk::ScrolledWindow,
    title: gtk::Label,
    model_label: gtk::Label,
    input: gtk::TextView,
    placeholder: gtk::Label,
    send_btn: gtk::Button,
    pending: RefCell<Vec<Attachment>>,
    pending_box: gtk::FlowBox,
    banner: adw::Banner,
    web_toggle: gtk::Switch,
    /// Rebuilding the list was asked for while it was being built.
    stick_bottom: Cell<bool>,
    nav: adw::NavigationPage,
}

/// A new chat (in `project`): the model of the project, or your default.
pub fn new_chat(win: &Window, project: Option<&str>) {
    let p = prefs::load();
    let mut c = Conversation { id: new_id(), created: store::now(), updated: store::now(), provider: p.default_provider.clone(), model: p.default_model.clone(), web_search: p.web_search, ..Default::default() };
    if let Some(pr) = project.and_then(store::project) {
        c.project = pr.id.clone();
        if !pr.model.is_empty() && providers::get(&pr.provider).is_some() {
            c.provider = pr.provider.clone();
            c.model = pr.model.clone();
        }
    }
    if providers::get(&c.provider).is_none() {
        c.provider = providers::ANTHROPIC.into();
        c.model = models::ANTHROPIC_DEFAULT.into();
    }
    show(win, c, false);
}

pub fn new_chat_with_files(win: &Window, files: Vec<PathBuf>) {
    new_chat(win, None);
    if let Some(pg) = current_page_or_last() {
        for f in files {
            pg.add_attachment(&f);
        }
    }
}

/// A new chat that sends `text` at once (a test hook).
#[cfg(feature = "testhooks")]
pub fn new_chat_and_send(win: &Window, text: &str) {
    new_chat(win, None);
    if let Some(pg) = current_page_or_last() {
        pg.input.buffer().set_text(text);
        pg.send();
    }
}

/// Test hooks on the chat on screen: "regen" (the last answer again), "edit:<text>" (your last
/// message changed into a new branch), "prev" (the previous version of your last message), "stop".
#[cfg(feature = "testhooks")]
pub fn test_action(what: &str) {
    let Some(pg) = current_page_or_last() else { return };
    let path: Vec<Node> = pg.conv.borrow().path().into_iter().cloned().collect();
    let last_user = path.iter().rev().find(|n| n.role == Role::User).cloned();
    let last_answer = path.iter().rev().find(|n| n.role == Role::Assistant).cloned();
    match what.split_once(':').map(|(a, b)| (a, b.to_string())).unwrap_or((what, String::new())) {
        ("regen", _) => {
            if let Some(a) = last_answer {
                pg.regenerate(&a.id, None);
            }
        }
        // Opens the composer's "+" menu, as a tap on it does.
        ("attachmenu", _) => {
            let mut stack: Vec<gtk::Widget> = vec![pg.nav.clone().upcast()];
            while let Some(w) = stack.pop() {
                if let Some(m) = w.downcast_ref::<gtk::MenuButton>().filter(|m| m.has_css_class("composer-button")) {
                    m.popup();
                    break;
                }
                let mut c = w.first_child();
                while let Some(x) = c {
                    c = x.next_sibling();
                    stack.push(x);
                }
            }
        }
        // Opens the header's "More" menu, as a tap on it does.
        ("menu", _) => {
            let mut stack: Vec<gtk::Widget> = vec![pg.nav.clone().upcast()];
            while let Some(w) = stack.pop() {
                if let Some(m) = w.downcast_ref::<gtk::MenuButton>().filter(|m| m.has_css_class("square-button")) {
                    m.popup();
                    break;
                }
                let mut c = w.first_child();
                while let Some(x) = c {
                    c = x.next_sibling();
                    stack.push(x);
                }
            }
        }
        ("edit", text) => {
            if let Some(u) = last_user {
                pg.edit(&u.id);
                // Type into the editor and send, as a person would.
                if let Some(card) = pg.messages.last_child().filter(|w| w.has_css_class("edit-card")).or_else(|| {
                    let mut c = pg.messages.first_child();
                    while let Some(w) = c {
                        if w.has_css_class("edit-card") {
                            return Some(w);
                        }
                        c = w.next_sibling();
                    }
                    None
                }) {
                    let mut stack = vec![card];
                    while let Some(w) = stack.pop() {
                        if let Some(tv) = w.downcast_ref::<gtk::TextView>() {
                            tv.buffer().set_text(&text);
                        }
                        if let Some(b) = w.downcast_ref::<gtk::Button>().filter(|b| b.has_css_class("suggested-action")) {
                            let b = b.clone();
                            glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || b.emit_clicked());
                        }
                        let mut c = w.first_child();
                        while let Some(x) = c {
                            c = x.next_sibling();
                            stack.push(x);
                        }
                    }
                }
            }
        }
        ("prev", _) => {
            if let Some(u) = last_user {
                pg.conv.borrow_mut().switch_sibling(&u.id, -1);
                pg.persist();
                pg.reload();
            }
        }
        ("stop", _) => {
            let id = pg.conv.borrow().id.clone();
            stop(&id);
        }
        ("model", pm) => {
            if let Some((p, m)) = pm.split_once('/') {
                let mut c = pg.conv.borrow_mut();
                c.provider = p.to_string();
                c.model = m.to_string();
            }
            pg.reload();
        }
        ("web", on) => pg.web_toggle.set_active(on == "on"),
        ("say", text) => {
            pg.input.buffer().set_text(&text);
            pg.send();
        }
        ("attach", path) => pg.add_attachment(std::path::Path::new(&path)),
        ("photo", _) => pg.take_photo(),
        _ => {}
    }
}

fn current_page_or_last() -> Option<Rc<Page>> {
    PAGES.with(|p| p.borrow().iter().rev().find_map(|w| w.upgrade()))
}

pub fn open(win: &Window, id: &str) {
    if let Some(c) = store::chat(id) {
        show(win, c, true);
    }
}

pub fn open_model_picker_for_current(win: &Window) {
    if let Some(pg) = current_page_or_last() {
        pg.pick_model();
    } else {
        new_chat(win, None);
        if let Some(pg) = current_page_or_last() {
            pg.pick_model();
        }
    }
}

/// A page left the navigation stack: let it go, and with it the attachments that weren't sent.
/// (Not when the page says it is hidden: it is let go before that.)
pub fn forget(nav: &adw::NavigationPage) {
    let left: Vec<Rc<Page>> = KEEP.with(|k| k.borrow().iter().filter(|p| p.nav == *nav).cloned().collect());
    for a in left.iter().flat_map(|p| p.pending.take()) {
        store::delete_blob(&a.blob);
    }
    KEEP.with(|k| k.borrow_mut().retain(|p| p.nav != *nav && p.nav.parent().is_some()));
}

fn show(win: &Window, c: Conversation, saved: bool) {
    let page = build(win, c, saved);
    KEEP.with(|k| k.borrow_mut().push(page.clone()));
    win.push(&page.nav);
    page.reload();
    page.scroll_to_end();
    // No focus on the message field here: that would pop up the keyboard over a new chat.
    let _ = saved;
}

fn build(win: &Window, c: Conversation, saved: bool) -> Rc<Page> {
    // Top bar: back, the title (tap to rename), the model, the menu.
    // Top bar as on Android: the title takes the room left between the back button and the model
    // chip and shortens with "…"; the chip and the menu stay at the right edge. (In a header bar the
    // packed title kept its full width and the model chip covered it.)
    let header = gtk::Box::builder().spacing(8).css_classes(["chat-topbar"]).build();
    let back = gtk::Button::builder().icon_name("go-previous-symbolic").tooltip_text(t("Back")).css_classes(["square-button"]).valign(gtk::Align::Center).action_name("navigation.pop").build();
    back.set_margin_end(4);
    header.append(&back);
    let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["back-title"]).build();
    // (There is little room beside the model: it goes on in a second line.)
    crate::ui::widgets::two_lines(&title);
    let title_btn = gtk::Button::builder().child(&super::title_slot::Slot::around(&title)).css_classes(["flat", "title-button"]).valign(gtk::Align::Center).hexpand(true).tooltip_text(t("Rename")).build();
    header.append(&title_btn);
    let model_label = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(12).build();
    // (Upright at large text there is hardly room for the title beside it; on its side there is.)
    super::fit::when_sized(&model_label, |l, width| {
        let little = crate::ui::widgets::large_text() && width < 600;
        l.set_max_width_chars(if little { 6 } else { 12 });
        let small = gtk::pango::AttrList::new();
        if little {
            small.insert(gtk::pango::AttrFloat::new_scale(0.65));
        }
        l.set_attributes(Some(&small));
    });
    let mb = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    mb.append(&model_label);
    mb.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
    let model_btn = gtk::Button::builder().child(&mb).css_classes(["model-chip"]).valign(gtk::Align::Center).tooltip_text(t("Model")).build();
    header.append(&model_btn);
    let menu = gtk::MenuButton::builder().icon_name("view-more-symbolic").css_classes(["square-button"]).valign(gtk::Align::Center).tooltip_text(t("More")).build();
    // Screen readers say "More", not the menu's items read in one go.
    menu.update_property(&[gtk::accessible::Property::Label(t("More"))]);
    header.append(&menu);

    // Messages.
    let messages = gtk::Box::new(gtk::Orientation::Vertical, 14);
    messages.add_css_class("messages");
    let clamp = adw::Clamp::builder().maximum_size(820).tightening_threshold(600).child(&messages).build();
    let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&clamp).build();

    // The composer.
    let banner = adw::Banner::new("");
    let composer = gtk::Box::new(gtk::Orientation::Vertical, 6);
    composer.add_css_class("composer");
    let pending_box = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(6).row_spacing(6).max_children_per_line(3).visible(false).build();
    // (Many of them scroll, so that the field and Send stay on the screen.)
    let pending_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(200).child(&pending_box).build();
    pending_box.bind_property("visible", &pending_scroll, "visible").sync_create().build();
    composer.append(&pending_scroll);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let attach = gtk::MenuButton::builder().icon_name("list-add-symbolic").tooltip_text(t("Attach")).css_classes(["circular", "composer-button"]).valign(gtk::Align::End).build();
    row.append(&attach);
    let input = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).hexpand(true).css_classes(["composer-input"]).top_margin(10).bottom_margin(10).left_margin(4).right_margin(4).build();
    input.set_input_hints(gtk::InputHints::SPELLCHECK | gtk::InputHints::UPPERCASE_SENTENCES | gtk::InputHints::WORD_COMPLETION);
    let placeholder = gtk::Label::builder().label(t("Ask anything")).xalign(0.0).css_classes(["dim-label"]).can_target(false).margin_start(6).build();
    let ov = gtk::Overlay::new();
    let input_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(150).child(&input).build();
    crate::ui::widgets::follows_width(&input);
    ov.set_child(Some(&input_scroll));
    ov.add_overlay(&placeholder);
    // (French at large text: it went on behind the send button. Once the row is laid out.)
    super::fit::when_sized(&placeholder, |l, _| {
        l.add_tick_callback(|l, _| match l.parent().map_or(0, |p| p.width()) {
            0 => glib::ControlFlow::Continue,
            room => {
                l.set_attributes(None);
                let wide = l.measure(gtk::Orientation::Horizontal, -1).1;
                if wide > room {
                    let small = gtk::pango::AttrList::new();
                    small.insert(gtk::pango::AttrFloat::new_scale(f64::max((room - 8) as f64 / wide as f64, 0.55)));
                    l.set_attributes(Some(&small));
                }
                glib::ControlFlow::Break
            }
        });
    });
    ov.set_hexpand(true);
    row.append(&ov);
    let send_btn = gtk::Button::builder().icon_name("askctrl-send-symbolic").tooltip_text(t("Send")).css_classes(["circular", "send-button"]).valign(gtk::Align::End).build();
    row.append(&send_btn);
    composer.append(&row);
    let bottom = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bottom.append(&banner);
    bottom.append(&composer);

    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    // (On its side with the keyboard open there is no room for both: the message field was below the screen's edge.)
    crate::ui::room::only_with(win.widget(), &header);
    // (Nor for the messages and the files as high as a scrollbar: with a file the field and Send lay below it.)
    crate::ui::room::gives(win.widget(), &scroller);
    crate::ui::room::gives(win.widget(), &pending_scroll);
    tv.set_content(Some(&scroller));
    tv.add_bottom_bar(&bottom);
    tv.set_bottom_bar_style(adw::ToolbarStyle::Flat);
    let nav = adw::NavigationPage::builder().title("AskCtrl").name("chat").child(&tv).build();

    let web_toggle = gtk::Switch::builder().valign(gtk::Align::Center).active(c.web_search).build();
    let page = Rc::new(Page {
        win: win.clone(),
        conv: RefCell::new(c),
        saved: Cell::new(saved),
        messages,
        scroller,
        title,
        model_label,
        input,
        placeholder,
        send_btn,
        pending: RefCell::new(vec![]),
        pending_box,
        banner,
        web_toggle,
        stick_bottom: Cell::new(true),
        nav,
    });
    PAGES.with(|p| p.borrow_mut().push(Rc::downgrade(&page)));

    // Wiring.
    {
        let pg = Rc::downgrade(&page);
        title_btn.connect_clicked(move |_| {
            if let Some(pg) = pg.upgrade() {
                pg.rename();
            }
        });
    }
    {
        let pg = Rc::downgrade(&page);
        model_btn.connect_clicked(move |_| {
            if let Some(pg) = pg.upgrade() {
                pg.pick_model();
            }
        });
    }
    {
        let pg = Rc::downgrade(&page);
        menu.connect_activate(move |m| {
            if let Some(pg) = pg.upgrade() {
                m.set_popover(Some(&pg.menu()));
            }
        });
        // Built when opened, so it shows the current pin and project.
        let pg = Rc::downgrade(&page);
        menu.set_create_popup_func(move |m| {
            if let Some(pg) = pg.upgrade() {
                m.set_popover(Some(&pg.menu()));
            }
        });
    }
    attach.set_popover(Some(&page.attach_menu()));
    {
        let pg = Rc::downgrade(&page);
        page.send_btn.connect_clicked(move |_| {
            if let Some(pg) = pg.upgrade() {
                if generating(&pg.conv.borrow().id).is_some() {
                    let id = pg.conv.borrow().id.clone();
                    stop(&id);
                } else {
                    pg.send();
                }
            }
        });
    }
    {
        let ph = page.placeholder.clone();
        page.input.buffer().connect_changed(move |b| ph.set_visible(b.char_count() == 0));
    }
    {
        // Enter sends (when chosen); Ctrl+Enter always does.
        let key = gtk::EventControllerKey::new();
        key.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pg = Rc::downgrade(&page);
        key.connect_key_pressed(move |_, k, _, m| {
            let Some(pg) = pg.upgrade() else { return glib::Propagation::Proceed };
            if k == gdk::Key::Return || k == gdk::Key::KP_Enter {
                let ctrl = m.contains(gdk::ModifierType::CONTROL_MASK);
                let shift = m.contains(gdk::ModifierType::SHIFT_MASK);
                if ctrl || (prefs::load().enter_sends && !shift) {
                    pg.send();
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
        page.input.add_controller(key);
    }
    {
        // Stay at the bottom while an answer streams in, unless you scrolled up.
        let pg = Rc::downgrade(&page);
        page.scroller.vadjustment().connect_value_changed(move |a| {
            if let Some(pg) = pg.upgrade() {
                pg.stick_bottom.set(a.value() + a.page_size() >= a.upper() - 60.0);
            }
        });
        let pg = Rc::downgrade(&page);
        page.scroller.vadjustment().connect_upper_notify(move |a| {
            if let Some(pg) = pg.upgrade() {
                if pg.stick_bottom.get() {
                    // After this layout: a value set in the middle of it isn't drawn until the next one.
                    let a = a.clone();
                    glib::idle_add_local_once(move || a.set_value(a.upper() - a.page_size()));
                }
            }
        });
    }
    {
        let pg = Rc::downgrade(&page);
        page.banner.connect_button_clicked(move |_| {
            if let Some(pg) = pg.upgrade() {
                let id = pg.conv.borrow().provider.clone();
                crate::ui::providers::open_provider(&pg.win, &id);
            }
        });
    }
    {
        let pg = Rc::downgrade(&page);
        page.web_toggle.connect_active_notify(move |s| {
            if let Some(pg) = pg.upgrade() {
                if pg.conv.borrow().web_search != s.is_active() {
                    pg.conv.borrow_mut().web_search = s.is_active();
                    pg.persist();
                    pg.update_header();
                }
            }
        });
    }
    {
        // Coming back from Settings (a key added): check the banner again.
        let pg = Rc::downgrade(&page);
        page.nav.connect_showing(move |_| {
            if let Some(pg) = pg.upgrade() {
                pg.update_header();
            }
        });
    }
    {
        // Saved chats change elsewhere too (renamed in the list, deleted).
        let pg = Rc::downgrade(&page);
        store::watch(&page.messages, move |id| {
            let Some(pg) = pg.upgrade() else { return };
            let mine = pg.conv.borrow().id.clone();
            if id == mine || id == "all" {
                match store::chat(&mine) {
                    Some(c) => {
                        let structural = c.leaf != pg.conv.borrow().leaf || c.nodes.len() != pg.conv.borrow().nodes.len();
                        let changed = c != *pg.conv.borrow();
                        *pg.conv.borrow_mut() = c;
                        if structural || (changed && generating(&mine).is_none()) {
                            pg.reload();
                        } else {
                            pg.update_header();
                        }
                    }
                    None if pg.saved.get() => {
                        if pg.nav.is_mapped() {
                            pg.win.pop();
                        }
                    }
                    None => {}
                }
            }
        });
    }
    page
}

impl Page {
    /// Keeps the chat (once it has messages).
    fn persist(&self) {
        if self.saved.get() {
            let c = self.conv.borrow().clone();
            store::save(&c);
        }
    }

    fn update_header(&self) {
        let c = self.conv.borrow();
        let title = if c.title.is_empty() && c.nodes.is_empty() { t("New chat").to_string() } else { c.shown_title() };
        self.title.set_label(&title);
        self.nav.set_title(&title);
        self.model_label.set_label(&providers::short_model(&c.model));
        self.model_label.set_tooltip_text(Some(&format!("{} · {}", providers::name(&c.provider), c.model)));
        let ready = providers::ready(&c.provider);
        if !ready {
            self.banner.set_title(&f("Add your {name} API key to start chatting", &[("name", &providers::name(&c.provider))]));
            self.banner.set_button_label(Some(t("Add key")));
        }
        self.banner.set_revealed(!ready);
        let busy = generating(&c.id).is_some();
        self.send_btn.set_icon_name(if busy { "media-playback-stop-symbolic" } else { "askctrl-send-symbolic" });
        self.send_btn.set_tooltip_text(Some(if busy { t("Stop") } else { t("Send") }));
        if busy { self.send_btn.add_css_class("stop") } else { self.send_btn.remove_css_class("stop") }
        if self.web_toggle.is_active() != c.web_search {
            self.web_toggle.set_active(c.web_search);
        }
    }

    fn scroll_to_end(&self) {
        self.stick_bottom.set(true);
        let sc = self.scroller.clone();
        glib::idle_add_local_once(move || {
            let a = sc.vadjustment();
            a.set_value(a.upper() - a.page_size());
        });
    }

    /// Builds the messages again (after a change in the chat's structure).
    pub fn reload(self: &Rc<Self>) {
        let id = self.conv.borrow().id.clone();
        if let Some(c) = store::chat(&id) {
            *self.conv.borrow_mut() = c;
        }
        widgets::clear(&self.messages);
        let c = self.conv.borrow().clone();
        let path = c.path();
        if path.is_empty() {
            self.messages.append(&self.empty_state());
        }
        let busy_node = generating(&c.id);
        for n in &path {
            let w = match n.role {
                Role::User => self.user_message(&c, n),
                Role::Assistant => self.answer(&c, n, busy_node.as_deref() == Some(n.id.as_str())),
            };
            self.messages.append(&w);
        }
        self.update_header();
    }

    fn empty_state(&self) -> gtk::Widget {
        let c = self.conv.borrow();
        let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
        b.set_valign(gtk::Align::Center);
        b.set_vexpand(true);
        b.set_margin_top(60);
        let icon = gtk::Image::builder().icon_name("askctrl-sparkle-symbolic").pixel_size(30).css_classes(["icon-tile"]).halign(gtk::Align::Center).build();
        icon.set_size_request(68, 68);
        b.append(&icon);
        b.append(&gtk::Label::builder().label(t("How can I help?")).css_classes(["title-1"]).wrap(true).justify(gtk::Justification::Center).build());
        let mut sub = f("{model} · {provider}", &[("model", &models::display_name(&c.model)), ("provider", &providers::name(&c.provider))]);
        if let Some(p) = store::project(&c.project) {
            sub = format!("{sub}\n{}", f("In {project}", &[("project", &p.name)]));
        }
        b.append(&gtk::Label::builder().label(sub).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).css_classes(["dim-label"]).build());
        b.upcast()
    }

    fn branch_nav(self: &Rc<Self>, c: &Conversation, n: &Node) -> Option<gtk::Widget> {
        let (pos, total) = c.sibling_pos(&n.id);
        if total < 2 {
            return None;
        }
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("branch-nav");
        let prev = gtk::Button::builder().icon_name("go-previous-symbolic").css_classes(["flat", "small-action"]).tooltip_text(t("Previous version")).sensitive(pos > 1).build();
        let next = gtk::Button::builder().icon_name("go-next-symbolic").css_classes(["flat", "small-action"]).tooltip_text(t("Next version")).sensitive(pos < total).build();
        b.append(&prev);
        b.append(&gtk::Label::builder().label(format!("{pos}/{total}")).css_classes(["caption", "numeric"]).build());
        b.append(&next);
        for (btn, d) in [(prev, -1), (next, 1)] {
            let (pg, id) = (Rc::downgrade(self), n.id.clone());
            btn.connect_clicked(move |_| {
                let Some(pg) = pg.upgrade() else { return };
                if generating(&pg.conv.borrow().id).is_some() {
                    return;
                }
                let ok = pg.conv.borrow_mut().switch_sibling(&id, d);
                if ok {
                    widgets::haptic(crate::haptic::TOUCH);
                    pg.persist();
                    pg.reload();
                }
            });
        }
        Some(b.upcast())
    }

    fn action(icon: &str, tip: &str, on: impl Fn() + 'static) -> gtk::Button {
        let b = gtk::Button::builder().icon_name(icon).tooltip_text(tip).css_classes(["flat", "small-action"]).build();
        b.connect_clicked(move |_| on());
        b
    }

    fn user_message(self: &Rc<Self>, c: &Conversation, n: &Node) -> gtk::Widget {
        let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
        col.set_halign(gtk::Align::End);
        col.add_css_class("user-message");
        if !n.attachments.is_empty() {
            let fb = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).halign(gtk::Align::End).max_children_per_line(2).column_spacing(6).row_spacing(6).build();
            for a in &n.attachments {
                fb.insert(&attachment_chip(a, None), -1);
            }
            col.append(&fb);
        }
        if !n.text.is_empty() {
            let bubble = gtk::Label::builder().label(&n.text).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).css_classes(["bubble-user"]).halign(gtk::Align::End).build();
            col.append(&bubble);
        }
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        actions.set_halign(gtk::Align::End);
        if let Some(b) = self.branch_nav(c, n) {
            actions.append(&b);
        }
        let text = n.text.clone();
        let w = self.win.clone();
        actions.append(&Self::action("edit-copy-symbolic", t("Copy"), move || {
            w.widget().clipboard().set_text(&text);
            w.toast(t("Copied"));
        }));
        let (pg, id) = (Rc::downgrade(self), n.id.clone());
        actions.append(&Self::action("document-edit-symbolic", t("Edit"), move || {
            if let Some(pg) = pg.upgrade() {
                pg.edit(&id);
            }
        }));
        col.append(&actions);
        col.upcast()
    }

    /// Editing an earlier message: an editor in its place; sending makes a new branch from there.
    fn edit(self: &Rc<Self>, id: &str) {
        if generating(&self.conv.borrow().id).is_some() {
            self.win.toast(t("Stop the answer first"));
            return;
        }
        let Some(n) = self.conv.borrow().node(id).cloned() else { return };
        let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        card.add_css_class("edit-card");
        let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).css_classes(["composer-input"]).top_margin(8).bottom_margin(8).left_margin(8).right_margin(8).build();
        tv.buffer().set_text(&n.text);
        card.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(260).child(&tv).build());
        crate::ui::widgets::follows_width(&tv);
        card.append(&gtk::Label::builder().label(t("Sending makes a new branch from here; the old one stays (use the arrows to switch).")).wrap(true).xalign(0.0).css_classes(["caption", "dim-label"]).build());
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_halign(gtk::Align::End);
        let cancel = gtk::Button::builder().label(t("Cancel")).css_classes(["secondary"]).build();
        let save = gtk::Button::builder().label(t("Send")).css_classes(["suggested-action", "pill"]).build();
        row.append(&cancel);
        row.append(&save);
        card.append(&row);
        // Put the editor where the message is.
        let path_ids: Vec<String> = self.conv.borrow().path().iter().map(|x| x.id.clone()).collect();
        let idx = path_ids.iter().position(|x| x == id).unwrap_or(0);
        let mut child = self.messages.first_child();
        // The empty state isn't there when there are messages: children match the path, but for other open editors.
        let mut left = idx;
        while let Some(c) = &child {
            if !c.has_css_class("edit-card") {
                if left == 0 {
                    break;
                }
                left -= 1;
            }
            child = c.next_sibling();
        }
        if let Some(old) = child {
            self.messages.insert_child_after(&card, Some(&old));
            old.set_visible(false);
            let (pg, old2) = (Rc::downgrade(self), old.clone());
            let card2 = card.clone();
            cancel.connect_clicked(move |_| {
                if let Some(pg) = pg.upgrade() {
                    pg.messages.remove(&card2);
                }
                old2.set_visible(true);
            });
        }
        let pg = Rc::downgrade(self);
        let tv2 = tv.clone();
        save.connect_clicked(move |_| {
            let Some(pg) = pg.upgrade() else { return };
            let b = tv2.buffer();
            let text = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            if text.trim().is_empty() && n.attachments.is_empty() {
                return;
            }
            let prov = pg.conv.borrow().provider.clone();
            if !pg.can_ask(&prov) {
                return;
            }
            let user = Node { role: Role::User, text, attachments: n.attachments.clone(), created: store::now(), ..Default::default() };
            let uid = pg.conv.borrow_mut().push(user, n.parent.clone());
            pg.conv.borrow_mut().updated = store::now();
            pg.persist();
            let (cid, prov, model) = {
                let c = pg.conv.borrow();
                (c.id.clone(), c.provider.clone(), c.model.clone())
            };
            generate(&cid, &uid, &prov, &model);
            pg.scroll_to_end();
        });
        tv.grab_focus();
    }

    fn answer(self: &Rc<Self>, c: &Conversation, n: &Node, live: bool) -> gtk::Widget {
        let col = gtk::Box::new(gtk::Orientation::Vertical, 8);
        col.add_css_class("answer");
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.append(&gtk::Image::builder().icon_name("askctrl-sparkle-symbolic").css_classes(["accent-icon"]).build());
        head.append(&gtk::Label::builder().label(models::display_name(&n.model)).xalign(0.0).css_classes(["answer-model"]).build());
        col.append(&head);

        // Thinking, folded.
        let think_label = gtk::Label::builder().wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).css_classes(["thinking-text"]).build();
        let expander = gtk::Expander::builder().child(&think_label).css_classes(["thinking"]).build();
        col.append(&expander);
        // A web search running.
        let status = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let spinner = adw::Spinner::new();
        spinner.set_size_request(16, 16);
        status.append(&spinner);
        let status_label = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["caption", "dim-label"]).build();
        status.append(&status_label);
        col.append(&status);
        let md = MdView::new();
        col.append(&md.root);
        let sources = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(6).row_spacing(6).max_children_per_line(3).build();
        col.append(&sources);
        let notice = gtk::Label::builder().wrap(true).xalign(0.0).css_classes(["caption", "notice"]).build();
        col.append(&notice);

        let fill_sources = {
            let (sources, win) = (sources.clone(), self.win.clone());
            move |list: &[Source]| {
                while let Some(ch) = sources.first_child() {
                    sources.remove(&ch);
                }
                sources.set_visible(!list.is_empty());
                for (i, s) in list.iter().enumerate() {
                    let host = s.url.split("://").nth(1).unwrap_or(&s.url).split('/').next().unwrap_or("").trim_start_matches("www.").to_string();
                    let b = gtk::Button::builder().label(format!("{} {}", i + 1, host)).tooltip_text(if s.title.is_empty() { &s.url } else { &s.title }).css_classes(["source-chip"]).build();
                    let (w, url) = (win.clone(), s.url.clone());
                    b.connect_clicked(move |_| widgets::open_url(&w, &url));
                    sources.insert(&b, -1);
                }
            }
        };

        if live {
            let Some(lv) = live_of(&c.id) else { return col.upcast() };
            let apply = {
                let (md, expander, think_label, status, status_label, notice, fill_sources) = (md.clone(), expander.clone(), think_label.clone(), status.clone(), status_label.clone(), notice.clone(), fill_sources.clone());
                let shown_sources = Cell::new(0usize);
                move |l: &Live| {
                    md.set_text(&l.text);
                    expander.set_visible(!l.thinking.is_empty());
                    expander.set_label(Some(if l.text.is_empty() { t("Thinking…") } else { t("Thought process") }));
                    think_label.set_label(l.thinking.trim());
                    let (show, label) = match &l.searching {
                        Some(q) if q.is_empty() => (true, t("Searching the web…").to_string()),
                        Some(q) => (true, f("Searching the web: {query}", &[("query", q)])),
                        None if l.text.is_empty() && l.thinking.is_empty() => (true, t("Writing…").to_string()),
                        None if l.text.is_empty() => (true, t("Thinking…").to_string()),
                        None => (false, String::new()),
                    };
                    status.set_visible(show);
                    status_label.set_label(&label);
                    if shown_sources.get() != l.sources.len() {
                        shown_sources.set(l.sources.len());
                        fill_sources(&l.sources);
                    }
                    notice.set_visible(!l.notice.is_empty());
                    notice.set_label(&l.notice);
                }
            };
            apply(&lv.borrow());
            let pending = Rc::new(Cell::new(false));
            let apply = Rc::new(apply);
            listen(&c.id, &col, move || {
                // At most every 80 ms: a long answer rebuilt per token would be slow on a phone.
                if pending.replace(true) {
                    return;
                }
                let (pending, apply, lv) = (pending.clone(), apply.clone(), lv.clone());
                glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
                    pending.set(false);
                    apply(&lv.borrow());
                });
            });
            return col.upcast();
        }

        status.set_visible(false);
        expander.set_visible(!n.thinking.trim().is_empty());
        expander.set_label(Some(t("Thought process")));
        think_label.set_label(n.thinking.trim());
        md.set_text(&n.text);
        fill_sources(&n.sources);
        let mut notes: Vec<String> = vec![];
        if !n.notice.is_empty() {
            notes.push(n.notice.clone());
        }
        match n.stop.as_str() {
            "stopped" => notes.push(t("Stopped").into()),
            "max_tokens" => notes.push(t("The answer reached the length limit (Settings > Answers > Maximum length).").into()),
            "refusal" => notes.push(t("The model declined to answer this.").into()),
            _ => {}
        }
        notice.set_visible(!notes.is_empty());
        notice.set_label(&notes.join("\n"));
        if n.stop == "error" {
            let err = gtk::Box::new(gtk::Orientation::Vertical, 8);
            err.add_css_class("error-card");
            err.append(&gtk::Label::builder().label(&n.error).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).build());
            let retry = gtk::Button::builder().label(t("Try again")).halign(gtk::Align::Start).css_classes(["secondary"]).build();
            let (pg, id) = (Rc::downgrade(self), n.id.clone());
            retry.connect_clicked(move |b| {
                let Some(prov) = pg.upgrade().map(|pg| pg.conv.borrow().provider.clone()) else { return };
                b.set_sensitive(false);
                let (pg, id, b) = (pg.clone(), id.clone(), b.clone());
                glib::spawn_future_local(async move {
                    // (The keyring may ask for its password once more, also after a "no": it keeps the API key. Not on the
                    // window's thread, which would stand still until it is typed.)
                    let _ = rt::run(async move {
                        let look = move || {
                            crate::data::guard::ask_again();
                            providers::ready(&prov)
                        };
                        tokio::task::spawn_blocking(look).await.unwrap_or(false)
                    })
                    .await;
                    b.set_sensitive(true);
                    if let Some(pg) = pg.upgrade() {
                        pg.regenerate(&id, None);
                    }
                });
            });
            err.append(&retry);
            col.append(&err);
        }

        // Actions and what it cost.
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let text = n.text.clone();
        let w = self.win.clone();
        actions.append(&Self::action("edit-copy-symbolic", t("Copy"), move || {
            w.widget().clipboard().set_text(&text);
            w.toast(t("Copied"));
        }));
        let (pg, id) = (Rc::downgrade(self), n.id.clone());
        actions.append(&Self::action("view-refresh-symbolic", t("Regenerate"), move || {
            if let Some(pg) = pg.upgrade() {
                pg.regenerate(&id, None);
            }
        }));
        let (pg, id) = (Rc::downgrade(self), n.id.clone());
        let more = widgets::menu_button(vec![
            (t("Regenerate with another model…").to_string(), false, {
                let (pg, id) = (pg.clone(), id.clone());
                Rc::new(move || {
                    if let Some(pg) = pg.upgrade() {
                        let id = id.clone();
                        let pg2 = Rc::downgrade(&pg);
                        model_picker(&pg.win, &pg.conv.borrow().provider.clone(), &pg.conv.borrow().model.clone(), move |prov, model| {
                            if let Some(pg) = pg2.upgrade() {
                                pg.regenerate(&id, Some((prov, model)));
                            }
                        });
                    }
                }) as Rc<dyn Fn()>
            }),
            (t("Select text").to_string(), false, {
                let (w, text) = (self.win.clone(), n.text.clone());
                Rc::new(move || select_text(&w, &text)) as Rc<dyn Fn()>
            }),
        ]);
        more.add_css_class("small-action");
        actions.append(&more);
        if let Some(b) = self.branch_nav(c, n) {
            actions.append(&b);
        }
        if let Some(u) = &n.usage {
            let mut s = format!("{} {} · {} {}", models::tokens(u.total_in()), t("in"), models::tokens(u.output), t("out"));
            if u.searches > 0 {
                s.push_str(&format!(" · {}", crate::i18n::p("{n} search", "{n} searches", u.searches as i64, &[])));
            }
            if u.cost > 0.0 {
                s.push_str(&format!(" · {}", models::money(u.cost)));
            }
            let l = gtk::Label::builder().label(s).xalign(0.0).wrap(true).css_classes(["caption", "dim-label", "numeric", "usage-line"]).build();
            l.set_tooltip_text(Some(&f("Input {input} · cached {cached} · cache writes {writes} · output {output} (thinking {thinking})", &[("input", &u.input), ("cached", &u.cache_read), ("writes", &u.cache_write), ("output", &u.output), ("thinking", &u.reasoning)])));
            col.append(&actions);
            col.append(&l);
        } else {
            col.append(&actions);
        }
        col.upcast()
    }

    fn regenerate(self: &Rc<Self>, answer_id: &str, other: Option<(String, String)>) {
        let cid = self.conv.borrow().id.clone();
        if generating(&cid).is_some() {
            return;
        }
        let Some(parent) = self.conv.borrow().node(answer_id).and_then(|n| n.parent.clone()) else { return };
        let (prov, model) = match other {
            Some(x) => x,
            None => {
                let c = self.conv.borrow();
                (c.provider.clone(), c.model.clone())
            }
        };
        if !self.can_ask(&prov) {
            return;
        }
        generate(&cid, &parent, &prov, &model);
        self.scroll_to_end();
    }

    /// Whether a question can go out now; says why not.
    fn can_ask(&self, prov: &str) -> bool {
        if !providers::ready(prov) {
            self.win.toast(&f("Add your {name} API key first", &[("name", &providers::name(prov))]));
            return false;
        }
        if !store::available() {
            self.win.toast(t("This phone's keyring isn't answering, so chats can't be saved now. Try again in a moment."));
            return false;
        }
        true
    }

    pub fn send(self: &Rc<Self>) {
        let cid = self.conv.borrow().id.clone();
        if generating(&cid).is_some() {
            return;
        }
        let b = self.input.buffer();
        let text = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
        let attachments: Vec<Attachment> = self.pending.borrow().clone();
        if text.trim().is_empty() && attachments.is_empty() {
            return;
        }
        let (prov, model) = {
            let c = self.conv.borrow();
            (c.provider.clone(), c.model.clone())
        };
        if !self.can_ask(&prov) {
            return;
        }
        let parent = self.conv.borrow().path().last().map(|n| n.id.clone());
        let user = Node { role: Role::User, text: text.trim_end().to_string(), attachments, created: store::now(), ..Default::default() };
        let uid = self.conv.borrow_mut().push(user, parent);
        {
            let mut c = self.conv.borrow_mut();
            c.updated = store::now();
            if c.title.is_empty() {
                c.title = c.guess_title();
            }
        }
        self.saved.set(true);
        let snapshot = self.conv.borrow().clone();
        store::save(&snapshot);
        b.set_text("");
        self.pending.borrow_mut().clear();
        self.refresh_pending();
        widgets::haptic(crate::haptic::TOUCH);
        generate(&cid, &uid, &prov, &model);
        self.scroll_to_end();
    }

    // ------------------------------------------------------------ attachments

    fn refresh_pending(self: &Rc<Self>) {
        while let Some(c) = self.pending_box.first_child() {
            self.pending_box.remove(&c);
        }
        let list = self.pending.borrow().clone();
        self.pending_box.set_visible(!list.is_empty());
        for a in list {
            let (pg, blob) = (Rc::downgrade(self), a.blob.clone());
            let remove: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(pg) = pg.upgrade() {
                    pg.pending.borrow_mut().retain(|x| x.blob != blob);
                    store::delete_blob(&blob);
                    pg.refresh_pending();
                }
            });
            self.pending_box.insert(&attachment_chip(&a, Some(remove)), -1);
        }
    }

    pub fn add_attachment(self: &Rc<Self>, path: &std::path::Path) {
        if self.pending.borrow().len() >= 20 {
            self.win.toast(t("Up to 20 attachments per message"));
            return;
        }
        let (pg, path) = (Rc::downgrade(self), path.to_path_buf());
        // Images are scaled and everything is sealed: off the main thread would need the store there;
        // these are quick enough for files the size the APIs take.
        glib::idle_add_local_once(move || {
            let Some(pg) = pg.upgrade() else { return };
            // (Again: several files picked at once all passed the check above.)
            if pg.pending.borrow().len() >= 20 {
                pg.win.toast(t("Up to 20 attachments per message"));
                return;
            }
            match attach_file(&path) {
                Ok(a) => {
                    pg.pending.borrow_mut().push(a);
                    pg.refresh_pending();
                }
                Err(e) => pg.win.toast(&e),
            }
        });
    }

    fn pick_files(self: &Rc<Self>, what: &str) {
        let filter = gtk::FileFilter::new();
        let (name, types): (&str, &[&str]) = match what {
            "image" => (t("Images"), &["image/png", "image/jpeg", "image/gif", "image/webp"]),
            "pdf" => ("PDF", &["application/pdf"]),
            _ => (t("Text files"), &["text/*", "application/json", "application/xml"]),
        };
        filter.set_name(Some(name));
        for m in types {
            filter.add_mime_type(m);
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let fd = gtk::FileDialog::builder().title(name).filters(&filters).default_filter(&filter).modal(true).build();
        crate::ui::lock::expect_return();
        let pg = Rc::downgrade(self);
        fd.open_multiple(Some(self.win.widget()), gio::Cancellable::NONE, move |r| {
            let (Some(pg), Ok(list)) = (pg.upgrade(), r) else { return };
            for i in 0..list.n_items() {
                if let Some(path) = list.item(i).and_downcast::<gio::File>().and_then(|f| f.path()) {
                    pg.add_attachment(&path);
                }
            }
        });
    }

    /// Opens CameraCtrl for one photo ("Use photo" or "Retake" there) and attaches it. The photo is
    /// written to AskCtrl's own cache folder only, and deleted from there once it is in the chat.
    fn take_photo(self: &Rc<Self>) {
        let Some(program) = camera_program() else { return };
        if self.pending.borrow().len() >= 20 {
            self.win.toast(t("Up to 20 attachments per message"));
            return;
        }
        let dir = glib::user_cache_dir().join("askctrl").join("camera");
        let _ = std::fs::create_dir_all(&dir);
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let file = dir.join(format!("photo-{}.jpg", new_id()));
        let args = [program.as_os_str(), std::ffi::OsStr::new("--take-photo"), file.as_os_str()];
        let Ok(child) = gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE) else {
            self.win.toast(t("Couldn't open the camera"));
            return;
        };
        crate::ui::lock::expect_return();
        let pg = Rc::downgrade(self);
        child.clone().wait_async(gio::Cancellable::NONE, move |_| {
            let _keep = &child;
            // No file: the photo was cancelled there.
            let taken = std::fs::metadata(&file).is_ok_and(|m| m.len() > 0);
            if let (Some(pg), true) = (pg.upgrade(), taken) {
                match attach_file(&file) {
                    Ok(mut a) => {
                        a.name = format!("{}.jpg", t("Photo"));
                        pg.pending.borrow_mut().push(a);
                        pg.refresh_pending();
                    }
                    Err(e) => pg.win.toast(&e),
                }
            }
            let _ = std::fs::remove_file(&file);
        });
    }

    fn attach_menu(self: &Rc<Self>) -> gtk::Popover {
        let pop = gtk::Popover::new();
        let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (what, icon, label) in [("image", "image-x-generic-symbolic", t("Photo or image")), ("pdf", "x-office-document-symbolic", t("PDF")), ("text", "text-x-generic-symbolic", t("Text file"))] {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            btn.set_child(Some(&adw::ButtonContent::builder().icon_name(icon).label(label).halign(gtk::Align::Start).can_shrink(true).build()));
            let (pg, p) = (Rc::downgrade(self), pop.clone());
            btn.connect_clicked(move |_| {
                p.popdown();
                if let Some(pg) = pg.upgrade() {
                    pg.pick_files(what);
                }
            });
            b.append(&btn);
        }
        // With CameraCtrl installed: one photo straight from its viewfinder (the file chooser can't
        // open a camera on Phosh).
        if camera_program().is_some() {
            let btn = gtk::Button::builder().css_classes(["flat"]).build();
            btn.set_child(Some(&adw::ButtonContent::builder().icon_name("camera-photo-symbolic").label(t("Take a photo")).halign(gtk::Align::Start).can_shrink(true).build()));
            let (pg, p) = (Rc::downgrade(self), pop.clone());
            btn.connect_clicked(move |_| {
                p.popdown();
                if let Some(pg) = pg.upgrade() {
                    pg.take_photo();
                }
            });
            b.append(&btn);
        }
        b.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.set_margin_start(8);
        row.set_margin_end(8);
        row.set_margin_top(4);
        row.set_margin_bottom(4);
        row.append(&gtk::Image::from_icon_name("askctrl-globe-symbolic"));
        let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
        names.set_hexpand(true);
        names.append(&gtk::Label::builder().label(t("Web search")).xalign(0.0).build());
        // (A menu that would be wider than the window doesn't open at all: large text.)
        names.append(&gtk::Label::builder().label(t("Claude and OpenAI search the web when it helps")).xalign(0.0).wrap(true).max_width_chars(if widgets::large_text() { 14 } else { 24 }).css_classes(["caption", "dim-label"]).build());
        row.append(&names);
        row.append(&self.web_toggle);
        b.append(&row);
        pop.set_child(Some(&b));
        pop
    }

    // ------------------------------------------------------------ chat actions

    fn rename(self: &Rc<Self>) {
        let cur = self.title.label().to_string();
        let pg = Rc::downgrade(self);
        widgets::prompt(&self.win, t("Rename chat"), None, &cur, t("Title"), t("Rename"), gtk::InputPurpose::FreeForm, move |s| {
            let Some(pg) = pg.upgrade() else { return };
            let s = s.trim().to_string();
            if s.is_empty() {
                return;
            }
            {
                let mut c = pg.conv.borrow_mut();
                c.title = s;
                c.titled = true;
            }
            pg.persist();
            pg.update_header();
        });
    }

    pub fn pick_model(self: &Rc<Self>) {
        let (prov, model) = {
            let c = self.conv.borrow();
            (c.provider.clone(), c.model.clone())
        };
        let pg = Rc::downgrade(self);
        model_picker(&self.win, &prov, &model, move |p, m| {
            let Some(pg) = pg.upgrade() else { return };
            {
                let mut c = pg.conv.borrow_mut();
                c.provider = p;
                c.model = m;
            }
            pg.persist();
            pg.update_header();
            if pg.conv.borrow().nodes.is_empty() {
                pg.reload();
            }
        });
    }

    fn menu(self: &Rc<Self>) -> gtk::Popover {
        let c = self.conv.borrow().clone();
        let mut items: Vec<(String, bool, Rc<dyn Fn()>)> = vec![];
        let pg = Rc::downgrade(self);
        items.push((t("Rename").into(), false, Rc::new(move || {
            if let Some(pg) = pg.upgrade() {
                pg.rename();
            }
        })));
        if self.saved.get() {
            let pg = Rc::downgrade(self);
            items.push((if c.pinned { t("Unpin") } else { t("Pin") }.into(), false, Rc::new(move || {
                if let Some(pg) = pg.upgrade() {
                    let p = !pg.conv.borrow().pinned;
                    pg.conv.borrow_mut().pinned = p;
                    pg.persist();
                    pg.win.toast(if p { t("Pinned") } else { t("Unpinned") });
                }
            })));
        }
        let pg = Rc::downgrade(self);
        items.push((t("Move to project…").into(), false, Rc::new(move || {
            if let Some(pg) = pg.upgrade() {
                let pg2 = Rc::downgrade(&pg);
                let cur = pg.conv.borrow().project.clone();
                choose_project(&pg.win, &cur, move |id| {
                    if let Some(pg) = pg2.upgrade() {
                        pg.conv.borrow_mut().project = id;
                        pg.persist();
                        pg.reload();
                    }
                });
            }
        })));
        if !c.nodes.is_empty() {
            let pg = Rc::downgrade(self);
            items.push((t("Copy as Markdown").into(), false, Rc::new(move || {
                if let Some(pg) = pg.upgrade() {
                    let md = pg.conv.borrow().to_markdown(t("You"), t("Assistant"));
                    pg.win.widget().clipboard().set_text(&md);
                    pg.win.toast(t("Copied the chat as Markdown"));
                }
            })));
            let pg = Rc::downgrade(self);
            items.push((t("Export as Markdown…").into(), false, Rc::new(move || {
                if let Some(pg) = pg.upgrade() {
                    export_markdown(&pg.win, &pg.conv.borrow());
                }
            })));
        }
        if self.saved.get() {
            let pg = Rc::downgrade(self);
            items.push((t("Delete").into(), true, Rc::new(move || {
                if let Some(pg) = pg.upgrade() {
                    let id = pg.conv.borrow().id.clone();
                    let w = pg.win.clone();
                    widgets::confirm(&pg.win, t("Delete this chat?"), Some(t("It's removed from this phone with its attachments. This can't be undone.")), t("Delete"), true, move || {
                        stop(&id);
                        w.toast(if store::delete(&id) { t("Deleted") } else { t("Not everything could be deleted. Try again.") });
                    });
                }
            })));
        }
        widgets::menu_popover(items)
    }
}

/// Shows a message's text in a sheet where any part can be selected and copied.
fn select_text(win: &Window, text: &str) {
    let d = adw::Dialog::builder().title(t("Select text")).content_width(360).content_height(640).build();
    let tv = gtk::TextView::builder().editable(false).wrap_mode(gtk::WrapMode::WordChar).top_margin(12).bottom_margin(12).left_margin(16).right_margin(16).css_classes(["select-text"]).build();
    tv.buffer().set_text(text);
    let tbv = adw::ToolbarView::new();
    tbv.add_top_bar(&adw::HeaderBar::new());
    tbv.set_content(Some(&gtk::ScrolledWindow::builder().child(&tv).vexpand(true).build()));
    d.set_child(Some(&tbv));
    d.present(Some(win.widget()));
}

fn safe_file_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() { "chat".into() } else { n.chars().take(60).collect() }
}

pub fn export_markdown(win: &Window, c: &Conversation) {
    let md = c.to_markdown(t("You"), t("Assistant"));
    let title = if c.title.is_empty() { c.guess_title() } else { c.title.clone() };
    let fd = gtk::FileDialog::builder().initial_name(format!("{}.md", safe_file_name(&title))).build();
    crate::ui::lock::expect_return();
    let w = win.clone();
    fd.save(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        let Ok(file) = r else { return };
        let Some(path) = file.path() else { return };
        w.toast(if crate::data::save_as::write(&path, md.as_bytes()).is_ok() { t("Saved") } else { t("Couldn't write the file") });
    });
}

/// Picks a project ("" = none).
pub fn choose_project(win: &Window, current: &str, on: impl Fn(String) + 'static) {
    let mut opts: Vec<(String, String)> = vec![(String::new(), t("No project").to_string())];
    opts.extend(store::projects().into_iter().map(|p| (p.id, p.name)));
    widgets::choose(win, t("Move to project"), None, opts, Some(current.to_string()), on);
}

/// The model picker: every provider with its models; "Other model…" takes any id, and the lists
/// can be fetched from the providers again.
pub fn model_picker(win: &Window, provider: &str, model: &str, on: impl Fn(String, String) + 'static) {
    let d = adw::Dialog::builder().title(t("Model")).content_width(360).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_bottom(18);
    let on: Rc<dyn Fn(String, String)> = Rc::new(on);
    let mut group: Option<gtk::CheckButton> = None;
    for prov in providers::all() {
        let ready = providers::ready(&prov.id);
        body.append(&gtk::Label::builder().label(&prov.name).xalign(0.0).css_classes(["ctrl-label", "group-title-small"]).build());
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
        if !ready {
            let r = widgets::nav_row(t("Add an API key"), Some(t("Needed before this provider's models can be used")), Some("dialog-password-symbolic"), {
                let (w, id, d) = (win.clone(), prov.id.clone(), d.clone());
                move || {
                    d.close();
                    crate::ui::providers::open_provider(&w, &id);
                }
            });
            list.append(&r);
            body.append(&list);
            continue;
        }
        let mut entries = providers::models(&prov.id);
        if prov.id == provider && !entries.iter().any(|(m, _)| m == model) {
            entries.insert(0, (model.to_string(), models::display_name(model)));
        }
        for (id, name) in entries {
            let r = adw::ActionRow::builder().title(glib::markup_escape_text(&name)).activatable(true).build();
            if name != id {
                r.set_subtitle(&glib::markup_escape_text(&id));
            }
            let check = gtk::CheckButton::new();
            if let Some(g) = &group {
                check.set_group(Some(g));
            } else {
                group = Some(check.clone());
            }
            check.set_active(prov.id == provider && id == model);
            check.set_can_target(false);
            r.add_prefix(&check);
            if let Some(k) = models::known(&id) {
                r.add_suffix(&gtk::Label::builder().label(format!("{} / {}", models::price(k.price.0), models::price(k.price.1))).css_classes(["caption", "dim-label", "numeric"]).tooltip_text(t("US$ per million tokens in / out")).build());
            }
            let (d, on, p, m) = (d.clone(), on.clone(), prov.id.clone(), id.clone());
            r.connect_activated(move |_| {
                d.close();
                on(p.clone(), m.clone());
            });
            list.append(&r);
        }
        let other = widgets::button_row(t("Other model…"), Some(t("Type a model id")), Some("list-add-symbolic"), {
            let (w, d, on, p) = (win.clone(), d.clone(), on.clone(), prov.id.clone());
            move || {
                d.close();
                let (on, p) = (on.clone(), p.clone());
                widgets::prompt(&w, t("Model id"), Some(t("As the provider names it, e.g. claude-sonnet-5-5, gpt-6.2-sol or llama3.2")), "", "model-id", t("Use"), gtk::InputPurpose::FreeForm, move |s| {
                    let s = s.trim().to_string();
                    if !s.is_empty() {
                        on(p.clone(), s);
                    }
                });
            }
        });
        list.append(&other);
        body.append(&list);
    }
    let more = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).margin_top(10).build();
    more.append(&widgets::button_row(t("Get the model lists from the providers"), None, Some("view-refresh-symbolic"), {
        let (w, d) = (win.clone(), d.clone());
        move || {
            d.close();
            crate::ui::providers::refresh_lists(&w);
        }
    }));
    body.append(&more);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(640).child(&body).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&sc));
    d.set_child(Some(&tv));
    d.present(Some(win.widget()));
}


#[cfg(test)]
mod lost_files {
    use super::*;

    fn node(role: Role, text: &str, files: &[&str]) -> Node {
        Node { role, text: text.into(), attachments: files.iter().map(|f| Attachment { blob: f.to_string(), name: format!("{f}.jpg"), ..Default::default() }).collect(), ..Default::default() }
    }

    fn open(id: &str) -> Result<Vec<u8>, store::NoBlob> {
        match id {
            "gone" | "bad" => Err(store::NoBlob::Lost),
            "asleep" => Err(store::NoBlob::Silent),
            _ => Ok(vec![1]),
        }
    }

    #[test]
    fn stops_the_message_it_came_with() {
        let e = turns(&[node(Role::User, "look", &["ok", "gone", "bad"])], false, open).err().unwrap();
        assert_eq!((e.kind.as_str(), e.message.as_str()), ("file_lost", "gone.jpg, bad.jpg"));
    }

    #[test]
    fn an_earlier_one_is_named_once_and_the_chat_goes_on() {
        let mut path = vec![node(Role::User, "look", &["ok", "gone"]), node(Role::Assistant, "a cat", &[]), node(Role::User, "", &["bad"]), node(Role::User, "and now?", &["ok"])];
        let (t, lost) = turns(&path, false, open).unwrap();
        assert_eq!(t.iter().map(|t| t.files.len()).collect::<Vec<_>>(), [1, 0, 0, 1]);
        assert!(t[0].text.starts_with("look\n\n[") && t[0].text.contains("gone.jpg") && !t[0].text.contains("ok.jpg"));
        assert!(t[2].text.starts_with('[') && t[2].text.contains("bad.jpg"));
        assert_eq!((t[1].text.as_str(), t[3].text.as_str()), ("a cat", "and now?"));
        assert_eq!(lost.iter().map(|a| a.blob.as_str()).collect::<Vec<_>>(), ["gone", "bad"]);
        path.iter_mut().flat_map(|n| &mut n.attachments).for_each(|a| a.loss_said = true);
        let (t, lost) = turns(&path, false, open).unwrap();
        assert!(lost.is_empty() && t[0].text.contains("gone.jpg"));
    }

    #[test]
    fn a_silent_keyring_loses_nothing() {
        for path in [vec![node(Role::User, "a", &["asleep"])], vec![node(Role::User, "a", &["asleep", "gone"]), node(Role::User, "b", &[])]] {
            assert_eq!(turns(&path, false, open).err().unwrap().kind, "files_silent");
        }
    }
}
