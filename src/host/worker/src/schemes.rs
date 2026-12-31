// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use webkit6::prelude::*;
use webkit6::{URISchemeRequest, URISchemeResponse, UserContentFilter, UserContentFilterStore, WebContext, WebView, soup};

use crate::supply::{self, Outcome, PREFIX, Who};
use crate::{same_uri, text, traffic, views};

const OWN: [&str; 15] = [
    "http", "https", "ws", "wss", "file", "data", "blob", "about", "javascript", "ftp", "webkit", "resource", "inspector", "nepantla-none", "webkit-pdfjs-viewer",
];
const WHOLE: usize = 1 << 20;

const GUARD: &str = r#"[{"trigger":{"url-filter":"^content:","if-frame-url":["^https?:"]},"action":{"type":"block"}}]"#;

thread_local! {
    static FILTER: RefCell<Option<UserContentFilter>> = const { RefCell::new(None) };
    static KNOWN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

enum Content {
    Whole(Vec<u8>),
    Piped(UnixStream, Arc<AtomicBool>),
}

struct Pipe(UnixStream, Arc<AtomicBool>);

impl Read for Pipe {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self.0.read(b)? {
            0 if self.1.load(Ordering::SeqCst) => Err(io::ErrorKind::UnexpectedEof.into()),
            n => Ok(n),
        }
    }
}

struct Page {
    status: u32,
    phrase: String,
    mime: Option<String>,
    headers: Vec<(String, String)>,
    content: Content,
}

fn page(url: &str, mut g: supply::Given) -> Result<Page, ()> {
    let mut start = Vec::new();
    let mut whole = false;
    while !whole && start.len() < WHOLE && (start.is_empty() || g.body.ready()) {
        match g.body.next(None).map_err(|_| ())? {
            Some(b) => start.extend_from_slice(&b),
            None => whole = true,
        }
    }
    let name = url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let mime = if g.mime.is_empty() {
        let (kind, _) = gio::content_type_guess(Some(name), &start[..start.len().min(4096)]);
        gio::content_type_get_mime_type(&kind).map(|m| m.to_string())
    } else if g.charset.is_empty() || g.mime.contains(';') || !g.mime.starts_with("text/") {
        Some(g.mime)
    } else {
        Some(format!("{}; charset={}", g.mime, g.charset))
    };
    let content = if whole {
        Content::Whole(start)
    } else {
        let (mut from, to) = UnixStream::pair().map_err(|_| ())?;
        let cut = Arc::new(AtomicBool::new(false));
        let broken = cut.clone();
        std::thread::spawn(move || {
            let mut piece = Ok(Some(start));
            while let Ok(Some(b)) = piece {
                if from.write_all(&b).is_err() {
                    return;
                }
                piece = g.body.next(None);
            }
            broken.store(piece.is_err(), Ordering::SeqCst);
        });
        Content::Piped(to, cut)
    };
    Ok(Page { status: g.status, phrase: g.phrase, mime, headers: g.headers, content })
}

fn finish(r: &URISchemeRequest, p: Page) -> Result<(), glib::Error> {
    let (stream, size): (gio::InputStream, i64) = match p.content {
        Content::Whole(b) => {
            let n = b.len() as i64;
            (gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(b)).upcast(), n)
        }
        Content::Piped(s, cut) => (gio::ReadInputStream::new(Pipe(s, cut)).upcast(), -1),
    };
    let answer = URISchemeResponse::new(&stream, size);
    if let Some(m) = &p.mime {
        answer.set_content_type(m);
    }
    if p.status > 0 {
        answer.set_status(p.status, Some(&p.phrase));
    }
    let headers = soup::MessageHeaders::new(soup::MessageHeadersType::Response);
    for (n, v) in p.headers.iter().filter(|(n, _)| !n.eq_ignore_ascii_case("content-type") && !n.eq_ignore_ascii_case("content-length")) {
        headers.append(n, v);
    }
    headers.replace("Cache-Control", "no-store");
    answer.set_http_headers(headers);
    r.finish_with_response(&answer);
    Ok(())
}

/// The failure of an address that only the app could answer, and it did not.
pub fn nothing(url: &str) -> (i32, &'static str) {
    if url.starts_with("content:") { (-1, "net::ERR_FILE_NOT_FOUND") } else { (-10, "net::ERR_UNKNOWN_URL_SCHEME") }
}

fn refuse(view: u32, r: &URISchemeRequest, url: &str, code: i32, name: &'static str) {
    supply::note(view, url, |f| f.failure = Some((code, name)));
    r.finish_error(&mut glib::Error::new(gio::IOErrorEnum::Failed, name));
}

fn asked(r: &URISchemeRequest) {
    let uri = text(r.uri());
    let url = uri.strip_prefix(PREFIX).unwrap_or(&uri).to_owned();
    let Some(s) = r.web_view().and_then(|w| views().into_iter().find(|s| s.web == w)) else {
        return refuse(0, r, &url, -1, "net::ERR_FAILED");
    };
    let main = s.going.borrow().as_deref().is_some_and(|u| same_uri(u, &url));
    if url.starts_with("content:") && traffic::is_http(&text(s.web.uri())) && !main {
        supply::note(s.id, &url, |f| f.dropped = true);
        return refuse(s.id, r, &url, -1, "net::ERR_ACCESS_DENIED");
    }
    supply::settle(s.id, &url);
    let who: Who = supply::who(&s);
    let method = r.http_method().map_or_else(|| "GET".to_owned(), |m| m.to_string());
    let mut headers = Vec::new();
    if let Some(h) = r.http_headers() {
        h.foreach(|n, v| headers.push((n.to_owned(), v.to_owned())));
    }
    let waiting = glib::thread_guard::ThreadGuard::new(r.clone());
    std::thread::spawn(move || {
        let outcome = match supply::request(&who, &url, &method, &headers, main, None) {
            Outcome::Given(g) => page(&url, g).map_err(|_| (-1, "net::ERR_FAILED")),
            Outcome::Failed(code, name) => Err((code, name)),
            Outcome::Nothing => Err(nothing(&url)),
        };
        glib::MainContext::default().invoke(move || {
            let r = waiting.into_inner();
            match outcome {
                Ok(p) => {
                    if let Err(e) = finish(&r, p) {
                        log!("schemes: {}", crate::coded(&e));
                        refuse(who.view, &r, &url, -1, "net::ERR_FAILED");
                    }
                }
                Err((code, name)) => refuse(who.view, &r, &url, code, name),
            }
        });
    });
}

fn register(context: &WebContext, scheme: &str) {
    if KNOWN.with(|k| k.borrow_mut().insert(scheme.to_owned())) {
        context.register_uri_scheme(scheme, asked);
    }
}

pub fn learn(uri: &str) {
    let Some((scheme, _)) = uri.split_once(':') else { return };
    let scheme = scheme.to_ascii_lowercase();
    let valid = scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    if let Some(c) = WebContext::default().filter(|_| valid && !OWN.contains(&scheme.as_str())) {
        register(&c, &scheme);
    }
}

pub fn guard(web: &WebView) {
    FILTER.with_borrow(|f| {
        if let (Some(f), Some(m)) = (f, web.user_content_manager()) {
            m.add_filter(f);
        }
    });
}

pub fn start(context: &WebContext) {
    let store = UserContentFilterStore::new(&glib::user_cache_dir().join("nepantla-rules").to_string_lossy());
    let kept = store.clone();
    store.save("content", &glib::Bytes::from_static(GUARD.as_bytes()), gio::Cancellable::NONE, move |r| {
        let _ = &kept;
        match r {
            Ok(f) => {
                FILTER.replace(Some(f));
                views().iter().for_each(|s| guard(&s.web));
            }
            Err(e) => log!("schemes: {}", crate::coded(&e)),
        }
    });
    register(context, "content");
    register(context, PREFIX.trim_end_matches(':'));
}
