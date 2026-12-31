// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use webkit6::prelude::*;
use webkit6::{AuthenticationRequest, AuthenticationScheme, Credential, CredentialPersistence, NavigationAction, NetworkSession, URIRequest, URIResponse};
use webkit6::{UserMessage, WebsiteDataTypes, soup};

use crate::{
    EV_AUTH, EV_CERTIFICATE, EV_CLIENT_CERTIFICATE, EV_ERROR, EV_FINISHED, EV_HTTP_ERROR, EV_STARTED, EV_TLS, Load, SET_BLOCK_LOADS, SET_GUARDED, SET_THIRD_PARTY, FINISHED_DROPPED, STARTED_FAILED, View, WORLD,
    android_error, app_load, coded, connected, cookies, emit, emit_bytes, filters, find, history, identity, intercept, local, mixed, navigating, net, next_id, normal, same_uri, supply, sw, text, trust, views,
};

const REFRESH: u32 = 2;
const CACHE_ONLY: u32 = 3;
const MAX_RETRIES: u32 = 4;
const MODES: u32 = 255;
const NO_LOADS: u32 = 256;
const OWN_PAGE: u32 = 512;
const TAGGED: u32 = 1024;
const ASKS: u32 = 2048;
const SIGNED: u32 = 1 << 20;
const NO_THIRD: u32 = 1 << 21;
const NO_STORE: u32 = 1 << 22;
const ID_MISMATCH: u32 = 2;
const UNTRUSTED: u32 = 3;
const DATE_INVALID: u32 = 4;
const INVALID: u32 = 5;
const WRITTEN: Duration = Duration::from_millis(1500);
const SETTLED: Duration = Duration::from_secs(3);
const QUIET: Duration = Duration::from_millis(500);
const MAX_WIPE: Duration = Duration::from_secs(10);
const MAIN: u32 = 1;
const REMEMBERED: u32 = 1 << 16;
const AGAIN: &str = "(uri => { for (const e of document.querySelectorAll('iframe,img,link')) for (const k of ['src', 'href'])
    if (e[k] === uri) { const load = () => { e[k] = uri; }; if (e.localName === 'iframe') load();
        else fetch(uri, {mode: 'no-cors', credentials: 'include'}).finally(load); } })";

enum Ask {
    Certificate { uri: String, certificate: gio::TlsCertificate, main: bool },
    Password(AuthenticationRequest),
    Doubt(Sender<bool>),
    Identity(AuthenticationRequest, u32),
    Introduction(Sender<Option<Vec<u8>>>),
}

thread_local! {
    static OPEN: RefCell<HashMap<u32, (u32, Ask)>> = RefCell::new(HashMap::new());
    static ALONE: Cell<bool> = const { Cell::new(false) };
    static LAST_RESPONSE: Cell<Option<(Instant, Option<Instant>)>> = const { Cell::new(None) };
    static OVERLAP: Cell<Option<Instant>> = const { Cell::new(None) };
    static TRANSFERS: Cell<usize> = const { Cell::new(0) };
    static SWITCH: Cell<bool> = const { Cell::new(false) };
    static EXCEPTED: Cell<bool> = const { Cell::new(false) };
    static FORGOTTEN: Cell<bool> = const { Cell::new(false) };
    static TRAFFIC: Cell<u32> = const { Cell::new(0) };
    static CLEARING: Cell<u32> = const { Cell::new(0) };
    static WIPING: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn is_http(uri: &str) -> bool {
    let scheme = uri.split(':').next().unwrap_or_default();
    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
}

pub fn host(uri: &str) -> Option<String> {
    glib::Uri::parse(uri, glib::UriFlags::ENCODED | glib::UriFlags::PARSE_RELAXED).ok()?.host().map(|h| h.to_string())
}

pub fn explain(view: u32, e: &glib::Error, uri: &str, begun: bool) -> Option<(i32, String)> {
    let code = android_error(e).filter(|_| !mixed::refused(e))?;
    if let Some((code, name)) = supply::fact(view, uri).and_then(|f| f.failure) {
        return Some((code, name.to_owned()));
    }
    if !is_http(uri) && !uri.starts_with("ws") {
        let strange = code == -10 || e.message().contains("scheme that is not HTTP");
        return Some(if strange { (-10, "net::ERR_UNKNOWN_URL_SCHEME".to_owned()) } else { (code, e.message().to_owned()) });
    }
    if let Some(k) = e.kind::<gio::IOErrorEnum>() {
        use gio::IOErrorEnum as K;
        let known = match k {
            K::ProxyFailed | K::ProxyNotAllowed | K::HostUnreachable | K::NetworkUnreachable | K::ConnectionRefused | K::TimedOut => net::reason(uri),
            K::PartialInput | K::BrokenPipe if begun => Some((-1, "net::ERR_CONTENT_LENGTH_MISMATCH")),
            K::PartialInput => Some((-1, "net::ERR_EMPTY_RESPONSE")),
            K::BrokenPipe => Some((-6, "net::ERR_CONNECTION_RESET")),
            _ => None,
        };
        let (code, name) = known.unwrap_or(match k {
            K::ConnectionRefused => (-6, "net::ERR_CONNECTION_REFUSED"),
            K::TimedOut => (-8, "net::ERR_TIMED_OUT"),
            K::HostUnreachable | K::NetworkUnreachable => (-2, "net::ERR_ADDRESS_UNREACHABLE"),
            _ => (-6, "net::ERR_CONNECTION_FAILED"),
        });
        return Some((code, name.to_owned()));
    }
    if e.kind::<gio::TlsError>().is_some() {
        let required = e.matches(gio::TlsError::CertificateRequired) || e.message().ends_with("TLS alert: Certificate is required");
        let name = if required { "BAD_SSL_CLIENT_AUTH_CERT" } else { "SSL_PROTOCOL_ERROR" };
        return Some((-11, format!("net::ERR_{name}")));
    }
    let message = e.message();
    let (code, name) = if message.contains("redirections") {
        (-9, "net::ERR_TOO_MANY_REDIRECTS")
    } else if message.contains("restricted network port") {
        (-1, "net::ERR_UNSAFE_PORT")
    } else if code == -1 && !message.starts_with("net::") {
        (code, "net::ERR_FAILED")
    } else {
        (code, message)
    };
    Some((code, name.to_owned()))
}

pub fn answered(s: &View, r: &URIResponse, method: &str, main: bool) {
    let status = r.status_code();
    if !(400..600).contains(&status) {
        return;
    }
    let Some(headers) = r.http_headers() else { return };
    let mut list: Vec<(String, String)> = Vec::new();
    headers.foreach(|n, v| match list.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(n)) {
        Some((_, all)) => *all = format!("{all}, {v}"),
        None => list.push((n.to_owned(), v.to_owned())),
    });
    let (mime, more) = headers.content_type().unwrap_or_default();
    let charset = more.get("charset").cloned().unwrap_or_default();
    let fact = supply::fact(s.id, &text(r.uri())).unwrap_or_default();
    let charset = if fact.added { String::new() } else { charset };
    if let Some((_, kind)) = list.iter_mut().find(|(n, _)| fact.added && n.eq_ignore_ascii_case("content-type")) {
        kind.truncate(kind.rfind("; charset=").unwrap_or(kind.len()));
    }
    list.retain(|(n, _)| !fact.own || !n.eq_ignore_ascii_case("transfer-encoding"));
    let reason = fact.phrase.unwrap_or_else(|| text(soup::Status::phrase(status)));
    let head = format!("{}\0{method}\0{reason}\0{mime}\0{charset}\0", text(r.uri()));
    let list: String = list.into_iter().map(|(n, v)| format!("{n}: {}\n", v.replace('\n', " "))).collect();
    emit(EV_HTTP_ERROR, s.id, status, if main { MAIN } else { 0 }, &(head + &list));
}

pub fn bytes(c: &gio::TlsCertificate) -> Vec<u8> {
    c.property::<Option<glib::ByteArray>>("certificate").map(|b| b.to_vec()).unwrap_or_default()
}

pub fn committed(s: &View) {
    s.retries.set(0);
    let peer = s.web.tls_info().map(|(c, _)| c);
    let now = match peer {
        Some(c) if !net::intercepts() || !local::is_ours(&c) => bytes(&c),
        _ if net::intercepts() => supply::certificate(s.id, &text(s.web.uri())),
        _ => Vec::new(),
    };
    if s.certificate.replace(now.clone()) != now {
        emit_bytes(EV_CERTIFICATE, s.id, 0, 0, &now);
    }
    tell(s, traffic(s));
}

fn ask(s: &View, a: Ask) -> u32 {
    let id = next_id();
    OPEN.with(|m| m.borrow_mut().insert(id, (s.id, a)));
    id
}

fn primary(errors: gio::TlsCertificateFlags) -> u32 {
    use gio::TlsCertificateFlags as F;
    let order = [(F::EXPIRED | F::NOT_ACTIVATED, DATE_INVALID), (F::UNKNOWN_CA, UNTRUSTED), (F::BAD_IDENTITY, ID_MISMATCH)];
    order.into_iter().find(|(f, _)| errors.intersects(*f)).map_or(INVALID, |(_, e)| e)
}

fn ask_trust(s: &View, id: u32, uri: &str, certificate: &[u8], errors: gio::TlsCertificateFlags) {
    let mut payload = uri.as_bytes().to_vec();
    payload.push(0);
    payload.extend_from_slice(certificate);
    emit_bytes(EV_TLS, s.id, id, primary(errors), &payload);
}

pub fn doubts(view: u32, uri: &str, certificate: Vec<u8>, errors: gio::TlsCertificateFlags, reply: Sender<bool>) {
    let Some(s) = supply::nearest(view).filter(|_| connected()) else { return };
    let id = next_id();
    OPEN.with(|m| m.borrow_mut().insert(id, (s.id, Ask::Doubt(reply))));
    ask_trust(&s, id, uri, &certificate, errors);
}

pub fn distrusted(s: &View, uri: &str, certificate: &gio::TlsCertificate, errors: gio::TlsCertificateFlags, main: bool) {
    let id = ask(s, Ask::Certificate { uri: uri.to_owned(), certificate: certificate.clone(), main });
    let question = host(uri).map(|h| trust::question(&h, certificate));
    let (view, address, leaf) = (s.id, uri.to_owned(), bytes(certificate));
    let judge = move || {
        let result = question.map_or(Ok(errors), |q| trust::review(q, errors));
        glib::MainContext::default().invoke(move || match result {
            Ok(errors) => judged(view, id, &address, &leaf, errors),
            Err((code, name)) => {
                let Some(s) = find(view) else { return };
                if let Some((_, Ask::Certificate { main, .. })) = taken(&s, id) {
                    if main {
                        fail(&s, &address, code, name);
                    } else {
                        emit(crate::EV_RESOURCE_ERROR, view, code as u32, 0, &format!("{address}\n{name}"));
                    }
                }
            }
        });
    };
    if let Err(e) = std::thread::Builder::new().name("judge".to_owned()).spawn(judge) {
        log!("view {} certificate ask {id}: {e}", s.id);
        self::trust(s, id, false);
    }
}

fn judged(view: u32, id: u32, uri: &str, leaf: &[u8], errors: gio::TlsCertificateFlags) {
    let Some(s) = find(view).filter(|_| OPEN.with(|m| m.borrow().contains_key(&id))) else { return };
    if errors.is_empty() {
        return decide_trust(&s, id, true, false);
    }
    ask_trust(&s, id, uri, leaf, errors);
}

pub fn password(s: &View, r: &AuthenticationRequest) {
    if !connected() || r.is_for_proxy() || r.scheme() == AuthenticationScheme::ClientCertificatePinRequested {
        r.authenticate(None);
        return;
    }
    if r.scheme() == AuthenticationScheme::ClientCertificateRequested {
        let id = ask(s, Ask::Identity(r.clone(), identity::era()));
        identity::met_server();
        r.connect_cancelled(move |_| withdraw(id));
        return ask_identity(s, id, &text(r.host()), r.port(), &[]);
    }
    let id = ask(s, Ask::Password(r.clone()));
    emit(EV_AUTH, s.id, id, !r.is_retry() as u32, &format!("{}\0{}", text(r.host()), text(r.realm())));
}

pub fn dropped(s: &View, uri: &str) {
    let (back, fwd) = crate::history(&s.web);
    let asked = s.last.borrow().as_ref().map(|(u, _)| u.clone()).unwrap_or_default();
    emit(EV_FINISHED, s.id, back, fwd | FINISHED_DROPPED, &format!("{uri}\0{asked}"));
}

pub fn trust(s: &View, id: u32, allow: bool) {
    decide_trust(s, id, allow, true);
}

fn decide_trust(s: &View, id: u32, allow: bool, explicit: bool) {
    let (uri, certificate, main) = match taken(s, id) {
        Some((_, Ask::Certificate { uri, certificate, main })) => (uri, certificate, main),
        Some((_, Ask::Doubt(reply))) => {
            let _ = reply.send(allow);
            return;
        }
        _ => return,
    };
    if !allow {
        if main {
            dropped(s, &uri);
        }
        return;
    }
    if let (Some(session), Some(host)) = (NetworkSession::default(), host(&uri)) {
        session.allow_tls_certificate_for_host(&certificate, &host);
        EXCEPTED.set(!net::intercepts());
        if explicit {
            let port = glib::Uri::parse(&uri, glib::UriFlags::ENCODED | glib::UriFlags::PARSE_RELAXED).map_or(-1, |u| u.port());
            let port = if port > 0 { port as u16 } else { 443 };
            intercept::trust(&intercept::place(host.trim_matches(['[', ']']), port, false), bytes(&certificate));
        }
    }
    if main {
        again(s, &uri);
    } else {
        let script = format!("{AGAIN}({})", uri.to_variant().print(false));
        s.web.evaluate_javascript(&script, Some(WORLD), None, gio::Cancellable::NONE, |_| {});
    }
}

pub fn forget_trust(s: &View) {
    intercept::forget_trust();
    if EXCEPTED.get() && !net::intercepts() {
        FORGOTTEN.set(true);
        set(s);
    }
}

pub fn credential(s: &View, id: u32, given: bool, bytes: &[u8]) {
    let Some((_, Ask::Password(r))) = taken(s, id) else { return };
    let basic = r.scheme() == AuthenticationScheme::HttpBasic;
    let given = given.then(|| if basic { bytes.iter().map(|b| *b as char).collect() } else { String::from_utf8_lossy(bytes).into_owned() });
    let given = given.and_then(|t: String| {
        let (user, password) = t.split_once('\0')?;
        Some(Credential::new(user, password, CredentialPersistence::ForSession))
    });
    r.authenticate(given.as_ref());
}

fn ask_identity(s: &View, id: u32, host: &str, port: u32, issuers: &[Vec<u8>]) {
    let mut payload = host.as_bytes().to_vec();
    payload.push(0);
    for i in issuers {
        payload.extend_from_slice(&(i.len() as u32).to_le_bytes());
        payload.extend_from_slice(i);
    }
    emit_bytes(EV_CLIENT_CERTIFICATE, s.id, id, port, &payload);
}

pub fn introduce(view: u32, host: &str, port: u16, issuers: &[Vec<u8>], reply: Sender<Option<Vec<u8>>>) -> Option<u32> {
    let own = find(view);
    let quiet = if own.is_none() { REMEMBERED } else { 0 };
    let s = own.or_else(|| supply::nearest(view)).filter(|_| connected())?;
    let id = ask(&s, Ask::Introduction(reply));
    ask_identity(&s, id, host, u32::from(port) | quiet, issuers);
    Some(id)
}

pub fn introduced(s: &View, id: u32, given: bool, pem: &[u8]) {
    match taken(s, id) {
        Some((_, Ask::Introduction(reply))) => drop(reply.send(given.then(|| pem.to_vec()))),
        Some((_, Ask::Identity(r, era))) => {
            let own = (given && era == identity::era()).then(|| identity::certificate(pem)).flatten();
            r.authenticate(own.map(|c| Credential::for_certificate(Some(&c), CredentialPersistence::None)).as_ref());
            resume();
        }
        _ => {}
    }
}

fn taken(s: &View, id: u32) -> Option<(u32, Ask)> {
    OPEN.with(|m| {
        let mut m = m.borrow_mut();
        if m.get(&id).is_some_and(|(v, _)| *v == s.id) { m.remove(&id) } else { None }
    })
}

pub fn forget(view: u32) {
    let gone = OPEN.with(|m| m.borrow_mut().extract_if(|_, (v, _)| *v == view).collect::<Vec<_>>());
    for (_, (_, a)) in gone {
        if let Ask::Password(r) | Ask::Identity(r, _) = a {
            r.cancel();
        }
    }
}

pub fn retry_document(s: &View, uri: &str) -> bool {
    if s.retries.get() != 0 || !s.asked_by_app.get() || s.posted.get() || s.next.borrow().is_some()
        || !s.last.borrow().as_ref().is_some_and(|(u, l)| same_uri(u, uri) && matches!(l, Load::Address | Load::Request { post: None, .. }))
        || !supply::asks(s) || !supply::may_retry(s.id, uri)
    {
        return false;
    }
    s.retries.set(1);
    soon(s, uri, |s, uri| {
        let last = s.last.borrow().clone();
        if let Some((u, l @ (Load::Address | Load::Request { post: None, .. }))) = last
            && same_uri(&u, uri) && s.next.borrow().is_none()
        {
            if supply::asks(s) {
                load_from(s, uri, &l, true);
            } else {
                fail(s, uri, -1, "net::ERR_FAILED");
            }
        }
    })
}

pub fn retry(s: &View, uri: &str) -> bool {
    if s.posted.get() || s.next.borrow().is_some()
        || s.asked_by_app.get() && s.last.borrow().as_ref().is_some_and(|(_, load)| matches!(load, Load::Request { post: Some(_), .. }))
    {
        return false;
    }
    if s.retries.replace(s.retries.get() + 1) >= MAX_RETRIES {
        return false;
    }
    log!("view {} connection dropped by WebKit itself, loading again", s.id);
    soon(s, uri, again)
}

pub fn give_up(s: &View, uri: &str) -> bool {
    soon(s, uri, |s, uri| {
        let (code, name) = supply::fact(s.id, uri).and_then(|f| f.failure).unwrap_or((-1, "net::ERR_CACHE_MISS"));
        fail(s, uri, code, name);
    })
}

fn soon(s: &View, uri: &str, then: fn(&View, &str)) -> bool {
    let ticket = s.retrying.begin();
    let (view, uri) = (s.id, uri.to_owned());
    glib::idle_add_local_once(move || {
        if let Some(s) = find(view).filter(|s| s.retrying.take(ticket) && s.next.borrow().is_none()) {
            then(&s, &uri);
        }
    });
    true
}

fn again(s: &View, uri: &str) {
    let last = s.last.borrow().clone();
    match last {
        Some((u, l @ Load::Request { post: Some(_), .. })) if s.asked_by_app.get() && same_uri(&u, uri) => load(s, uri, &l),
        Some((u, l @ Load::Request { post: None, .. })) if s.asked_by_app.get() && origin(&u) == origin(uri) => load(s, uri, &l),
        _ if s.posted.get() => fail(s, uri, -1, "net::ERR_CACHE_MISS"),
        _ => load(s, uri, &Load::Address),
    }
}

pub fn load(s: &View, uri: &str, l: &Load) {
    load_from(s, uri, l, false);
}

fn load_from(s: &View, uri: &str, l: &Load, app_only: bool) {
    done(s);
    let from = s.last.borrow().as_ref().map(|(u, _)| u.clone()).filter(|u| s.asked_by_app.get() && !same_uri(u, uri));
    app_load(s, uri, app_only);
    history::expect(s, uri, from.map(|u| normal(&u)));
    s.asked_by_app.set(true);
    match l {
        Load::Request { post: Some(body), .. } => history::visit(s, uri, Some(body)),
        Load::Request { headers, .. } => match with(uri, headers) {
            Some(r) => s.web.load_request(&r),
            None => s.web.load_uri(uri),
        },
        _ => s.web.load_uri(uri),
    }
}

fn with(uri: &str, headers: &[(String, String)]) -> Option<URIRequest> {
    let request = URIRequest::new(uri);
    let to = request.http_headers()?;
    let safer = |from: &str| from.starts_with("https:") && !uri.starts_with("https:");
    for (name, value) in headers {
        let is = |n: &str| name.eq_ignore_ascii_case(n);
        if is("Cookie") || (is("Referer") && safer(value)) {
            continue;
        }
        to.replace(name, value);
    }
    Some(request)
}

pub fn origin(uri: &str) -> String {
    let host = uri.find("://").map_or(uri.len(), |i| i + 3);
    let end = uri[host..].find(['/', '?', '#']).map_or(uri.len(), |i| host + i);
    uri[..end].to_ascii_lowercase()
}

pub fn carries_away(s: &View, uri: &str, action: &NavigationAction) -> bool {
    if !action.is_redirect() || !s.asked_by_app.get() {
        return false;
    }
    let last = s.last.borrow();
    let Some((_, Load::Request { headers, .. })) = last.as_ref().filter(|(u, _)| origin(u) != origin(uri)) else { return false };
    let Some(now) = action.request().and_then(|r| r.http_headers()) else { return false };
    headers.iter().any(|(n, v)| now.one(n).is_some_and(|w| w == v.as_str()))
}

pub fn shut(s: &View) -> bool {
    s.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_BLOCK_LOADS != 0)
}

pub fn accepts_third(s: &View) -> bool {
    s.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_THIRD_PARTY != 0)
}

/// Views that share their rules, as a window and its opener do, cannot have one filter each.
pub fn split() -> bool {
    let views = views();
    let refuses: Vec<_> = views.iter().filter(|s| s.loaded.get() || s.opened).map(|s| (mixed::manager(&s.web), !accepts_third(s))).collect();
    refuses.iter().any(|(m, no)| *no && (!filters::ready() || refuses.iter().any(|(other, no)| !no && other == m)))
}

pub fn some_accepts() -> bool {
    views().iter().any(|s| (s.loaded.get() || s.opened) && accepts_third(s))
}

pub fn parties() {
    let accepted = some_accepts();
    if !accepted {
        cookies::third(false);
    }
    filters::follow();
    if accepted {
        cookies::third(true);
    }
}

pub fn cached_only(s: &View) -> bool {
    traffic(s) & MODES == CACHE_ONLY
}

pub fn offline(s: &View) -> bool {
    traffic(s) & NO_LOADS != 0 || cached_only(s)
}

fn here(s: &View, uri: &str) -> Option<webkit6::BackForwardListItem> {
    s.web.back_forward_list()?.current_item().filter(|i| i.uri().is_some_and(|u| same_uri(&u, uri)))
}

pub fn keeps(s: &View, uri: &str) -> bool {
    cached_only(s) && is_http(uri) && here(s, uri).is_some()
}

pub fn shows_kept(s: &View, uri: &str) -> bool {
    keeps(s, uri) && soon(s, uri, |s, uri| match here(s, uri) {
        Some(_) if history::given_text(s) => history::visit(s, uri, None),
        Some(_) => history::again(s),
        None => {}
    })
}

pub fn blocks(s: &View, uri: &str) -> bool {
    is_http(uri) && traffic(s) & (NO_LOADS | TAGGED) == NO_LOADS
}

struct Transfer {
    may_store: bool,
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if let Some(last) = net::last_activity() {
            let write = if self.may_store { Some(last) } else { LAST_RESPONSE.get().and_then(|(_, write)| write) };
            LAST_RESPONSE.set(Some((last, write)));
        }
        ALONE.set(false);
        TRANSFERS.set(TRANSFERS.get() - 1);
        resume();
    }
}

fn last_write() -> Option<Instant> {
    let last = net::last_activity()?;
    match LAST_RESPONSE.get() {
        Some((end, before)) if last == end => before,
        _ => Some(last),
    }
}

pub fn watch(r: &webkit6::WebResource) {
    if !r.uri().is_some_and(|u| is_http(&u)) {
        return;
    }
    if TRANSFERS.get() == 0 {
        ALONE.set(true);
        r.connect_uri_notify(|_| ALONE.set(false));
    } else {
        ALONE.set(false);
        OVERLAP.set(Some(Instant::now()));
    }
    TRANSFERS.set(TRANSFERS.get() + 1);
    let pending = Cell::new(Some(Transfer { may_store: true }));
    r.connect_finished(move |r| {
        let Some(mut transfer) = pending.take() else { return };
        if ALONE.get() && !sw::wanted()
            && let Some(headers) = r.response().and_then(|r| r.http_headers())
            && headers.one("Cache-Control").is_some_and(|v| v.trim().eq_ignore_ascii_case("no-store"))
        {
            transfer.may_store = false;
        }
    });
}

fn resume() {
    if SWITCH.get() && TRANSFERS.get() == 0 {
        glib::idle_add_local_once(|| {
            if let Some(s) = views().first() {
                done(s);
            }
        });
    }
}

pub fn withdraw(id: u32) {
    let gone = OPEN.with(|m| m.borrow_mut().remove(&id));
    if matches!(gone, Some((_, Ask::Identity(..)))) {
        resume();
    }
}

pub fn cancel_identity(s: &View) {
    let gone = OPEN.with(|m| m.borrow_mut().extract_if(|_, (v, a)| *v == s.id && matches!(a, Ask::Identity(..))).collect::<Vec<_>>());
    for (_, (_, a)) in gone {
        if let Ask::Identity(r, _) = a {
            r.cancel();
        }
    }
    resume();
}

fn ready() -> bool {
    SWITCH.get() && TRANSFERS.get() == 0 && !OPEN.with(|m| m.borrow().values().any(|(_, a)| matches!(a, Ask::Identity(..))))
}

pub fn done(s: &View) {
    if !net::intercepts() && identity::met() {
        SWITCH.set(true);
        if ready() {
            set(s);
        }
    }
}

pub fn fail(s: &View, uri: &str, code: i32, name: &str) {
    navigating(s);
    s.progress.set(-1);
    s.started_sent.set(true);
    let (back, fwd) = crate::history(&s.web);
    log!("view {} load given up: {name}", s.id);
    emit(EV_STARTED, s.id, back, fwd | STARTED_FAILED, uri);
    emit(EV_ERROR, s.id, code as u32, s.posted.get() as u32, &format!("{uri}\n{name}"));
    s.failed.replace(Some(uri.to_owned()));
    s.error_page.set(true);
    s.web.load_alternate_html(name, uri, None);
}

fn traffic(s: &View) -> u32 {
    let kept = s.kept.borrow();
    let o = kept.options.as_ref();
    let mode = o.and_then(|o| o.more.get(9)?.parse::<u32>().ok()).filter(|m| *m <= 3).unwrap_or(0);
    let blocked = o.is_some_and(|o| o.flags & SET_BLOCK_LOADS != 0);
    let tagged = if net::intercepts() { TAGGED | if sw::wanted() { SIGNED } else { 0 } } else { 0 };
    let asks = if supply::asks(s) { ASKS } else { 0 };
    let third = if accepts_third(s) { 0 } else { NO_THIRD };
    let clearing = CLEARING.get() > 0;
    let shut = blocked || (clearing && mode == CACHE_ONLY);
    (if clearing { REFRESH | NO_STORE } else { mode }) | if shut { NO_LOADS } else { 0 } | tagged | asks | third | mixed::media(s)
}

pub fn set(s: &View) {
    supply::known(s);
    let turning = (!net::intercepts()).then(sw::Turn::begin);
    let guarded = s.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_GUARDED != 0);
    if guarded {
        trust::guard();
    }
    if (supply::asks(s) | sw::follow() | sw::shut(shut(s)) || cached_only(s) || guarded || split() || FORGOTTEN.get() || ready()) && net::intercept(views().iter().any(|s| s.web.is_loading())) {
        SWITCH.set(false);
        views().iter().for_each(|s| set(s));
        sw::turn(views().into_iter().filter(|s| s.last.borrow().is_some()).collect(), traffic);
    }
    drop(turning);
    parties();
    let now = traffic(s);
    TRAFFIC.set(now);
    if s.traffic.replace(now) != now || s.opened {
        tell(s, now);
    }
}

pub fn leaves(s: &View) {
    OPEN.with(|m| m.borrow_mut().retain(|_, (v, a)| *v != s.id || !matches!(a, Ask::Certificate { main: true, .. })));
}

pub fn begins(s: &View) {
    if !net::intercepts() && split() {
        set(s);
    }
    parties();
    supply::begins(s);
    TRAFFIC.set(s.traffic.get());
    let data = NetworkSession::default().and_then(|n| n.website_data_manager()).filter(|_| s.traffic.get() & MODES == REFRESH);
    if let Some(d) = data {
        d.clear(WebsiteDataTypes::MEMORY_CACHE, glib::TimeSpan::from_seconds(0), gio::Cancellable::NONE, |_| {});
    }
}

pub fn supplies(s: &View) {
    tell(s, s.traffic.get() | OWN_PAGE);
}

pub fn for_new_process() -> u32 {
    TRAFFIC.get() & !mixed::MEDIA | mixed::unknown()
}

fn tell(s: &View, traffic: u32) {
    s.web.send_message_to_page(&UserMessage::new("nepantla-traffic", Some(&(traffic,).to_variant())), gio::Cancellable::NONE, |_| {});
}

#[derive(Clone, Copy)]
struct Wipe {
    began: Instant,
    look: Duration,
    early: bool,
}

fn clearing(change: i32) {
    CLEARING.set(CLEARING.get().saturating_add_signed(change));
    for s in views() {
        set(&s);
    }
}

fn cache_data() -> Option<webkit6::WebsiteDataManager> {
    NetworkSession::default().and_then(|n| n.website_data_manager())
}

pub fn clear_cache(files: bool) {
    if files {
        return wipe();
    }
    if let Some(data) = cache_data() {
        clear_memory(&data);
    }
}

fn clear_memory(data: &webkit6::WebsiteDataManager) {
    data.clear(WebsiteDataTypes::MEMORY_CACHE, glib::TimeSpan::from_seconds(0), gio::Cancellable::NONE, |r| {
        if let Err(e) = r {
            log!("memory cache clear failed: {}", coded(&e));
        }
    });
}

fn recent_overlap() -> bool {
    OVERLAP.get().is_some_and(|at| at.elapsed() < SETTLED)
}

fn write_delay() -> Duration {
    let Some(last) = net::last_activity() else { return Duration::ZERO };
    if last.elapsed() >= SETTLED {
        return Duration::ZERO;
    }
    if TRANSFERS.get() != 0 || sw::wanted() || recent_overlap() {
        return WRITTEN;
    }
    last_write().map_or(Duration::ZERO, |at| WRITTEN.saturating_sub(at.elapsed()))
}

fn wipe() {
    let look = write_delay();
    let wipe = Wipe { began: Instant::now(), look, early: look == WRITTEN && recent_overlap() };
    if WIPING.replace(Some(wipe.began)).is_none() {
        clearing(1);
    }
    glib::timeout_add_local_once(MAX_WIPE, move || wipe.end("timed out"));
    wipe.clear();
}

impl Wipe {
    fn current(self) -> bool {
        WIPING.get() == Some(self.began)
    }

    fn retry(self, step: fn(Self)) {
        glib::timeout_add_local_once(QUIET, move || {
            if self.current() {
                step(self);
            }
        });
    }

    fn clear(self) {
        let Some(data) = cache_data() else { return self.retry(Self::clear) };
        sw::forget();
        let all = glib::TimeSpan::from_seconds(0);
        // A busy page can hold up the memory callback even after its view has closed.
        clear_memory(&data);
        data.clear(WebsiteDataTypes::DISK_CACHE, all, gio::Cancellable::NONE, move |r| {
            if !self.current() {
                return;
            }
            sw::forget();
            match r {
                Ok(()) => {
                    let delay = if self.early { self.look - QUIET } else { self.look };
                    self.check_after(delay);
                }
                Err(_) => self.retry(Self::clear),
            }
        });
    }

    fn check_after(self, delay: Duration) {
        glib::timeout_add_local_once(delay.saturating_sub(self.began.elapsed()), move || self.check());
    }

    fn check(self) {
        if !self.current() {
            return;
        }
        let Some(data) = cache_data() else { return self.retry(Self::check) };
        data.fetch(WebsiteDataTypes::DISK_CACHE, gio::Cancellable::NONE, move |r| {
            if !self.current() {
                return;
            }
            match r {
                Err(_) => self.retry(Self::check),
                Ok(left) if left.is_empty() && self.began.elapsed() < self.look => self.check_after(self.look),
                Ok(left) if left.is_empty() => self.end("empty"),
                // Requests made during the wipe carry no-store. Old writes can still finish late.
                Ok(_) => Wipe { look: self.began.elapsed() + QUIET, early: false, ..self }.clear(),
            }
        });
    }

    fn end(self, how: &str) {
        if self.current() {
            WIPING.set(None);
            clearing(-1);
            log!("disk cache clear ended: {how}");
        }
    }
}

pub fn refused(id: u32, uri: &str) {
    if find(id).is_some_and(|s| !s.web.uri().is_some_and(|u| same_uri(&u, uri))) {
        let (code, name) = supply::fact(id, uri).and_then(|f| f.failure).unwrap_or((-1, "net::ERR_CACHE_MISS"));
        emit(crate::EV_RESOURCE_ERROR, id, code as u32, 0, &format!("{uri}\n{name}"));
    }
}
