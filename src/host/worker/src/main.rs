// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use webkit6::prelude::*;
use webkit6::{NavigationType, PolicyDecisionType};

macro_rules! log {
    ($($arg:tt)*) => { println!("{} {}", glib::monotonic_time() * 1000, format_args!($($arg)*)) };
}

mod cookies;
mod drawn;
mod files;
mod filters;
mod history;
mod hit;
mod im;
mod icons;
mod identity;
mod intercept;
mod layout;
mod local;
mod mixed;
mod net;
mod news;
mod picks;
mod player;
mod ports;
mod rtc;
mod rtc_media;
mod rules;
mod schemes;
mod supply;
mod sw;
mod traffic;
mod trust;
mod visual;
mod watch;

const MAX_COMMAND: usize = 64 * 1024 * 1024;
const TOKEN: usize = 32;
const WORLD: &str = "nepantla";
const MAX_EVENT: usize = 64 * 1024;
const EV_STARTED: u32 = 1;
const EV_COMMITTED: u32 = 2;
const EV_FINISHED: u32 = 3;
const EV_PROGRESS: u32 = 4;
const EV_TITLE: u32 = 5;
const EV_URI: u32 = 6;
const EV_ERROR: u32 = 7;
const EV_NAV: u32 = 8;
const EV_KEY_UNHANDLED: u32 = 12;
const EV_EVAL_LOST: u32 = 13;
const EV_SAME: u32 = 14;
const EV_ENTRY: u32 = 15;
const EV_HISTORY: u32 = 16;
const EV_WINDOW: u32 = 17;
const EV_CLOSE: u32 = 18;
const EV_DIALOG: u32 = 19;
const EV_CONSOLE: u32 = 20;
const EV_RESOURCE: u32 = 21;
const EV_RESOURCE_ERROR: u32 = 22;
const EV_DOWNLOAD: u32 = 23;
const EV_GONE: u32 = 24;
const EV_FOUND: u32 = 25;
const EV_STATE: u32 = 26;
const EV_PART: u32 = 27;
const EV_DRAWN: u32 = 37;
const EV_ICON: u32 = 160;
const EV_TOUCH_ICON: u32 = 161;
const EV_HTTP_ERROR: u32 = 28;
const EV_TLS: u32 = 29;
const EV_AUTH: u32 = 30;
const EV_CERTIFICATE: u32 = 31;
const EV_CLIENT_CERTIFICATE: u32 = 48;
const STARTED_FAILED: u32 = 2;
const FINISHED_DROPPED: u32 = 2;
const CMD_GO: u32 = 1;
const CMD_CLEAR_HISTORY: u32 = 2;
const CMD_ANSWER: u32 = 3;
const CMD_ADOPT: u32 = 4;
const CMD_REFUSE: u32 = 5;
const CMD_FIND: u32 = 6;
const CMD_FIND_NEXT: u32 = 7;
const CMD_SAVE: u32 = 8;
const CMD_RESTORE: u32 = 9;
const CMD_END_PROCESS: u32 = 10;
const CMD_TRUST: u32 = 11;
const CMD_PASSWORD: u32 = 12;
const CMD_CLEAR_CACHE: u32 = 13;
const CMD_FORGET_TRUST: u32 = 14;
const CMD_SCROLL: u32 = 15;
const CMD_SCALE: u32 = 16;
const CMD_LEAVE_FULL_SCREEN: u32 = 17;
const CMD_LONG_PRESS: u32 = 18;
const CMD_EDIT: u32 = 19;
const CMD_PART: u32 = 20;
const CMD_DRAWN: u32 = 21;
const CMD_PICTURE: u32 = 22;
const CMD_CLIENT_CERTIFICATE: u32 = 48;
const CMD_PORT: u32 = 128;
const CMD_COMPAT: u32 = 129;
const CMD_REPLY: u32 = 130;
const NAVF_GESTURE: u32 = 1;
const NAVF_REDIRECT: u32 = 2;
const NAVF_NEW_WINDOW: u32 = 4;
const NAVF_FRAME: u32 = 8;
const NAVF_CLICKED: u32 = 16;
const NAVF_RESEND: u32 = 32;
const WINDOWF_DIALOG: u32 = 1;
const WINDOWF_GESTURE: u32 = 2;
const SET_JS: u32 = 1;
const SET_DOM_STORAGE: u32 = 2;
const SET_IMAGES: u32 = 8;
const SET_MEDIA_GESTURE: u32 = 16;
const SET_JS_WINDOWS: u32 = 32;
const SET_MULTIPLE_WINDOWS: u32 = 64;
const SET_BLOCK_LOADS: u32 = 128;
const SET_OFFLINE: u32 = 256;
const SET_ASKS: u32 = 512;
const SET_FILE_FROM_FILE: u32 = 1024;
const SET_ALL_FROM_FILE: u32 = 2048;
const SET_THIRD_PARTY: u32 = 4096;
const SET_FULL_SCREEN: u32 = 1 << 18;
const SET_GUARDED: u32 = 1 << 26;
const ONLINE: &str = "Object.defineProperty(Navigator.prototype, 'onLine', {get: () => true, configurable: true, enumerable: true}); dispatchEvent(new Event('online'));";
const OFFLINE: &str = "Object.defineProperty(Navigator.prototype, 'onLine', {get: () => false, configurable: true, enumerable: true});";
const DECIDE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CONSOLE: usize = 32 * 1024;
const MAX_ADDRESS: usize = 2 * 1024 * 1024;
const LOAD_WAIT: Duration = Duration::from_millis(2);
const END_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_MATCHES: u32 = 100_000;

enum Pending {
    Decision(webkit6::PolicyDecision, bool, String),
    Resend(webkit6::PolicyDecision),
    NewWindow(String),
    Started,
    Apart(String),
}

type Held = Rc<RefCell<Option<Vec<(webkit6::PolicyDecision, PolicyDecisionType)>>>>;

struct Opened {
    opener: u32,
    web: webkit6::WebView,
    held: Held,
    closed: Rc<Cell<bool>>,
}

#[derive(Clone, Default)]
struct Options {
    flags: u32,
    fonts: u32,
    agent: String,
    more: Vec<String>,
}

#[derive(Clone)]
enum Load {
    Address,
    Page(String, String),
    Request { post: Option<Vec<u8>>, headers: Vec<(String, String)> },
}

#[derive(Clone)]
struct Kept {
    zoom: f64,
    options: Option<Options>,
    list: Option<Vec<u8>>,
    compat: Option<Vec<u8>>,
}

#[derive(Default)]
struct Deferred(Cell<Option<u32>>);

impl Deferred {
    fn begin(&self) -> u32 {
        let ticket = next_id();
        self.0.set(Some(ticket));
        ticket
    }

    fn take(&self, ticket: u32) -> bool {
        self.0.get() == Some(ticket) && self.0.take().is_some()
    }

    fn cancel(&self) {
        self.0.set(None);
    }

    fn pending(&self) -> bool {
        self.0.get().is_some()
    }
}

struct View {
    id: u32,
    win: gtk::Window,
    web: webkit6::WebView,
    app_loads: RefCell<VecDeque<String>>,
    progress: Cell<i32>,
    started_sent: Cell<bool>,
    error_page: Cell<bool>,
    failed: RefCell<Option<String>>,
    loaded: Cell<bool>,
    first: RefCell<String>,
    token: String,
    opened: bool,
    kept: RefCell<Kept>,
    history: RefCell<history::History>,
    reloading: Cell<u32>,
    framed: RefCell<Option<(String, u32, bool)>>,
    unasked: RefCell<Option<(u32, String, u32)>>,
    crash: Cell<bool>,
    ready: Cell<bool>,
    born: Cell<bool>,
    last_reported_title: RefCell<Option<String>>,
    lost: RefCell<Option<String>>,
    next: RefCell<Option<(String, Load)>>,
    last: RefCell<Option<(String, Load)>>,
    going: RefCell<Option<String>>,
    asked_by_app: Cell<bool>,
    posting: Cell<bool>,
    posted: Cell<bool>,
    retries: Cell<u32>,
    retrying: Deferred,
    fragment: Deferred,
    away: Cell<u32>,
    overtaken: Cell<u32>,
    held: RefCell<Option<String>>,
    answered: Cell<bool>,
    traffic: Cell<u32>,
    certificate: RefCell<Vec<u8>>,
}

thread_local! {
    static VIEWS: RefCell<HashMap<u32, Rc<View>>> = RefCell::new(HashMap::new());
    static OUT: RefCell<Option<UnixStream>> = const { RefCell::new(None) };
    static PENDING: RefCell<HashMap<u32, (u32, Pending)>> = RefCell::new(HashMap::new());
    static OPENED: RefCell<HashMap<u32, Opened>> = RefCell::new(HashMap::new());
    static DIALOGS: RefCell<HashMap<u32, (u32, webkit6::ScriptDialog)>> = RefCell::new(HashMap::new());
    static DOWNLOADS: Cell<bool> = const { Cell::new(false) };
    static NEXT_ID: Cell<u32> = const { Cell::new(1) };
}

fn find(id: u32) -> Option<Rc<View>> {
    VIEWS.with(|m| m.borrow().get(&id).cloned())
}

fn views() -> Vec<Rc<View>> {
    VIEWS.with(|m| m.borrow().values().cloned().collect())
}

fn source(id: u32, web: &webkit6::WebView) -> Option<Rc<View>> {
    find(id).filter(|s| s.web == *web)
}

fn coded(e: &glib::Error) -> String {
    format!("{} {}", e.domain().as_str(), e.code())
}

fn next_id() -> u32 {
    let id = NEXT_ID.get();
    NEXT_ID.set(id.wrapping_add(1).max(1));
    id
}

fn connected() -> bool {
    OUT.with(|o| o.borrow().is_some())
}

fn leaves(s: &View) {
    s.posting.set(false);
    s.retrying.cancel();
    s.fragment.cancel();
    s.held.take();
    if s.away.replace(0) > 0 {
        history::leave(s, false);
    }
    traffic::leaves(s);
    let old = PENDING.with(|m| m.borrow_mut().extract_if(|_, (v, p)| *v == s.id && matches!(p, Pending::Resend(_))).collect::<Vec<_>>());
    for (_, (_, p)) in old {
        if let Pending::Resend(d) = p {
            d.ignore();
        }
    }
}

fn navigating(s: &View) {
    traffic::cancel_identity(s);
    leaves(s);
    finish_failed(s);
    s.error_page.set(false);
    s.framed.take();
    s.unasked.take();
    s.asked_by_app.set(false);
    s.answered.set(false);
    traffic::begins(s);
}

fn overtakes(s: &View) {
    s.retrying.cancel();
    s.fragment.cancel();
    s.overtaken.set(s.overtaken.get() + s.reloading.replace(0));
}

fn finish_failed(s: &View) {
    let Some(failed) = s.failed.borrow_mut().take() else { return };
    let (back, fwd) = history(&s.web);
    if s.progress.replace(100) != 100 {
        emit(EV_PROGRESS, s.id, 100, 0, "");
    }
    emit(EV_FINISHED, s.id, back, fwd, &failed);
    emit(EV_COMMITTED, s.id, back, fwd, &failed);
}

fn app_load(s: &View, uri: &str, app_only: bool) {
    overtakes(s);
    {
        let mut q = s.app_loads.borrow_mut();
        if q.len() == 8 {
            q.pop_front();
        }
        q.push_back(uri.to_owned());
    }
    s.loaded.set(true);
    s.first.take();
    navigating(s);
    s.going.replace(Some(uri.to_owned()));
    supply::goes(s.id, uri, app_only);
    if supply::asks(s) {
        schemes::learn(uri);
    }
}

fn was_app_load(s: &View, uri: &str) -> bool {
    let mut q = s.app_loads.borrow_mut();
    let Some(i) = q.iter().position(|u| same_uri(u, uri)) else { return false };
    q.drain(..=i);
    true
}

fn normal(uri: &str) -> String {
    let flags = glib::UriFlags::ENCODED | glib::UriFlags::SCHEME_NORMALIZE | glib::UriFlags::PARSE_RELAXED;
    // WebKit keeps an address with these escaped, whatever the app wrote.
    let escaped = |c: char| match c {
        ' ' | '"' | '<' | '>' => format!("%{:02X}", c as u32),
        _ if c.is_ascii() => c.to_string(),
        _ => glib::Uri::escape_string(&c.to_string(), None, false).to_string(),
    };
    let uri = if is_data(uri) { uri.to_owned() } else { uri.trim_matches(|c: char| c <= ' ').chars().map(escaped).collect::<String>() };
    let uri = match uri.split_once(':') {
        Some((scheme, rest)) if traffic::is_http(&uri) => format!("{scheme}://{}", rest.trim_start_matches(['/', '\\'])),
        _ => uri.clone(),
    };
    let Ok(u) = glib::Uri::parse(&uri, flags) else { return uri };
    let host = u.host().map(|h| h.to_lowercase());
    let (query, fragment) = (u.query(), u.fragment());
    let port = u.port();
    let user = u.userinfo();
    glib::Uri::join(flags, Some(&u.scheme()), user.as_deref(), host.as_deref(), port, &u.path(), query.as_deref(), fragment.as_deref())
        .to_string()
}

fn same_uri(a: &str, b: &str) -> bool {
    a == b || (a.len() < 8192 && b.len() < 8192 && normal(a) == normal(b)) || (is_data(a) && is_data(b) && plain(a) == plain(b))
}

fn is_data(url: &str) -> bool {
    url.trim_start_matches(|c: char| c <= ' ').get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:"))
}

fn kept_spaces(url: String) -> String {
    let t = url.trim_matches(|c: char| c <= ' ');
    if !is_data(t) || !t.contains(['\t', '\n', '\r']) {
        return url;
    }
    t.replace('\t', "%09").replace('\n', "%0A").replace('\r', "%0D")
}

fn plain(uri: &str) -> Vec<u8> {
    let b = uri.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let (c, n) = match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => (h << 4 | l, 3),
            (c, _, _) => (c, 1),
        };
        if !matches!(c, b'\t' | b'\n' | b'\r') {
            out.push(c);
        }
        i += n;
    }
    let end = out.iter().rposition(|&c| c > b' ').map_or(0, |e| e + 1);
    let start = out[..end].iter().position(|&c| c > b' ').unwrap_or(end);
    out.truncate(end);
    out.drain(..start);
    out
}

enum Command {
    Create(String),
    Destroy,
    Load(String, Load),
    Zoom(f64),
    Settings(Options),
    Decide(u32, bool),
    Nav(u32),
    Interfaces(Vec<u8>),
    Eval(u32, bool, String, String),
    Ask(u32, u32, u32, Vec<u8>),
    Out(UnixStream),
}

fn hears(s: &View) -> bool {
    s.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_JS != 0)
}

fn emit(kind: u32, view: u32, a: u32, b: u32, text: &str) {
    emit_bytes(kind, view, a, b, text.as_bytes());
}

fn emit_bytes(kind: u32, view: u32, a: u32, b: u32, mut rest: &[u8]) {
    while rest.len() > MAX_EVENT {
        let (part, more) = rest.split_at(MAX_EVENT);
        emit_piece(EV_PART, view, 0, 0, part);
        rest = more;
    }
    emit_piece(kind, view, a, b, rest);
}

fn emit_piece(kind: u32, view: u32, a: u32, b: u32, payload: &[u8]) {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        let Some(s) = o.as_mut() else { return };
        let mut v = Vec::with_capacity(20 + payload.len());
        for x in [kind, view, a, b, payload.len() as u32] {
            v.extend_from_slice(&x.to_ne_bytes());
        }
        v.extend_from_slice(payload);
        if s.write_all(&v).is_err() {
            *o = None;
            log!("control gone");
        }
    });
}

fn history(view: &webkit6::WebView) -> (u32, u32) {
    (view.can_go_back() as u32, view.can_go_forward() as u32)
}

fn android_error(e: &glib::Error) -> Option<i32> {
    if let Some(k) = e.kind::<webkit6::NetworkError>() {
        return match k {
            webkit6::NetworkError::Cancelled => None,
            webkit6::NetworkError::FileDoesNotExist => Some(-14),
            webkit6::NetworkError::UnknownProtocol => Some(-10),
            webkit6::NetworkError::Transport => Some(-7),
            _ => Some(-1),
        };
    }
    if let Some(k) = e.kind::<webkit6::PolicyError>() {
        return match k {
            webkit6::PolicyError::FrameLoadInterruptedByPolicyChange => None,
            webkit6::PolicyError::CannotShowUri => Some(-10),
            _ => Some(-1),
        };
    }
    if e.kind::<gio::ResolverError>().is_some() {
        return Some(-2);
    }
    if let Some(k) = e.kind::<gio::IOErrorEnum>() {
        return match k {
            gio::IOErrorEnum::Cancelled => None,
            gio::IOErrorEnum::TimedOut => Some(-8),
            gio::IOErrorEnum::ConnectionRefused | gio::IOErrorEnum::HostUnreachable | gio::IOErrorEnum::NetworkUnreachable => {
                Some(-6)
            }
            gio::IOErrorEnum::NotFound => Some(-14),
            _ => Some(-7),
        };
    }
    if e.kind::<gio::TlsError>().is_some() {
        return Some(-11);
    }
    Some(-1)
}

fn ask(view: u32, p: Pending, flags: u32, uri: &str) {
    let id = next_id();
    PENDING.with(|m| m.borrow_mut().insert(id, (view, p)));
    emit(EV_NAV, view, id, flags, uri);
    if flags & NAVF_RESEND != 0 {
        return;
    }
    glib::timeout_add_local_once(DECIDE_TIMEOUT, move || {
        if PENDING.with(|m| m.borrow().contains_key(&id)) {
            log!("decide timeout {id}");
            resolve(id, true);
        }
    });
}

fn resolve(id: u32, allow: bool) {
    let Some((view, p)) = PENDING.with(|m| m.borrow_mut().remove(&id)) else { return };
    let Some(s) = find(view) else { return };
    match p {
        Pending::Decision(d, true, uri) if allow && uri.starts_with("data:") => {
            d.ignore();
            offer_data(view, &uri);
        }
        Pending::Decision(d, true, uri) if allow && traffic::blocks(&s, &uri) => {
            d.ignore();
            s.posted.set(false);
            traffic::fail(&s, &uri, -1, "net::ERR_CACHE_MISS");
        }
        Pending::Decision(d, true, uri) if allow => {
            let action = d.downcast_ref::<webkit6::NavigationPolicyDecision>().and_then(|n| n.navigation_action());
            s.posted.set(false);
            if action.as_ref().is_some_and(|a| a.navigation_type() == NavigationType::Reload) && history::given_text(&s) {
                d.ignore();
                history::reload(&s);
                return;
            }
            if action.as_ref().is_some_and(|a| method(a.request().as_ref()).eq_ignore_ascii_case("GET")) && traffic::shows_kept(&s, &uri) {
                d.ignore();
                return;
            }
            if action.is_some_and(|a| traffic::carries_away(&s, &uri, &a)) {
                d.ignore();
                traffic::load(&s, &uri, &Load::Address);
                return;
            }
            navigating(&s);
            rtc_media::accept(&s, &d)
        }
        Pending::Resend(d) if allow => {
            navigating(&s);
            s.posted.set(true);
            rtc_media::accept(&s, &d)
        }
        Pending::Resend(d) => d.ignore(),
        Pending::Decision(d, false, uri) if allow => {
            d.use_();
            let known = ["data:", "file:", "content:", "blob:", "about:"].iter().any(|k| uri.starts_with(k));
            if !known && !supply::asks(&s) {
                emit(EV_RESOURCE_ERROR, view, -10i32 as u32, 0, &format!("{uri}\nThe URL can’t be shown"));
            }
        }
        Pending::Decision(d, _, uri) => {
            let action = d.downcast_ref::<webkit6::NavigationPolicyDecision>().and_then(|n| n.navigation_action());
            d.ignore();
            if s.asked_by_app.get() && action.is_some_and(|a| a.is_redirect()) {
                traffic::dropped(&s, &uri);
            }
        }
        Pending::NewWindow(uri) if allow => {
            app_load(&s, &uri, false);
            s.web.load_uri(&uri);
        }
        Pending::Started if !allow => s.web.stop_loading(),
        Pending::Apart(uri) if allow => {
            log!("view {view} no longer has an opener, continues in a page of its own");
            replace(&s, webkit6::WebView::new(), false);
            if let Some(s) = find(view) {
                app_load(&s, &uri, false);
                s.web.load_uri(&uri);
            }
        }
        _ => {}
    }
}

fn method(r: Option<&webkit6::URIRequest>) -> String {
    r.and_then(|r| r.http_method()).map_or("GET".to_owned(), |m| m.to_string())
}

fn resend(s: &View, d: &webkit6::PolicyDecision, uri: &str) {
    s.posted.set(true);
    s.reloading.set(0);
    ask(s.id, Pending::Resend(d.clone()), NAVF_RESEND, uri);
}

fn moves_within(s: &View, uri: &str) -> bool {
    let Some((page, _)) = uri.split_once('#') else { return false };
    let item = s.web.back_forward_list().and_then(|l| l.current_item()).and_then(|i| i.uri());
    page == "about:srcdoc" || item.or(s.web.uri()).is_some_and(|u| u.split('#').next() == Some(page))
}

fn decide(view: u32, web: &webkit6::WebView, d: &webkit6::PolicyDecision, t: PolicyDecisionType) -> bool {
    if t == PolicyDecisionType::Response {
        let Some(r) = d.downcast_ref::<webkit6::ResponsePolicyDecision>() else { return false };
        let Some(answer) = r.response().filter(|_| r.is_main_frame_main_resource()) else { return false };
        if let Some(s) = source(view, web) {
            s.answered.set(true);
            traffic::answered(&s, &answer, &method(r.request().as_ref()), true);
        }
        let disposition = text(answer.http_headers().and_then(|h| h.one("Content-Disposition")));
        if r.is_mime_type_supported() && !disposition.trim_start().to_ascii_lowercase().starts_with("attachment") {
            let Some((_, uri, flags)) = source(view, web).and_then(|s| s.unasked.take()) else { return false };
            ask(view, Pending::Decision(d.clone(), true, String::new()), flags, &uri);
            return true;
        }
        d.ignore();
        offer(view, &answer);
        return true;
    }
    if !connected() {
        return false;
    }
    let Some(s) = source(view, web) else { return false };
    let Some(action) = d.downcast_ref::<webkit6::NavigationPolicyDecision>().and_then(|n| n.navigation_action()) else {
        return false;
    };
    let request = action.request();
    let uri = request.as_ref().and_then(|r| r.uri()).map(|u| u.to_string()).unwrap_or_default();
    traffic::done(&s);
    if supply::asks(&s) {
        schemes::learn(&uri);
    }
    let post = method(request.as_ref()).eq_ignore_ascii_case("POST");
    let kind = action.navigation_type();
    let mut flags = 0;
    if action.is_user_gesture() {
        flags |= NAVF_GESTURE;
    }
    if action.is_redirect() {
        flags |= NAVF_REDIRECT;
    }
    if t == PolicyDecisionType::NewWindowAction {
        if s.many() {
            return false;
        }
        d.ignore();
        ask(view, Pending::NewWindow(uri.clone()), flags | NAVF_NEW_WINDOW, &uri);
        return true;
    }
    if s.posting.get() && kind == NavigationType::FormResubmitted {
        s.posting.set(false);
        return false;
    }
    if s.posting.get() && kind == NavigationType::BackForward {
        s.posted.set(true);
        if traffic::blocks(&s, &uri) {
            d.ignore();
            traffic::fail(&s, &uri, -1, "net::ERR_CACHE_MISS");
            return true;
        }
        return false;
    }
    if kind == NavigationType::FormResubmitted && !action.is_redirect() {
        resend(&s, d, &uri);
        return true;
    }
    if kind == NavigationType::BackForward {
        let others = s.away.get().saturating_sub(1);
        if others > 0 {
            s.away.set(0);
        }
        navigating(&s);
        s.away.set(others);
        if post {
            s.posted.set(true);
            d.ignore();
            traffic::fail(&s, &uri, -1, "net::ERR_CACHE_MISS");
            return true;
        }
        if let Some(at) = history::target(&s) {
            d.ignore();
            history::show_later(view, at);
            return true;
        }
        return false;
    }
    if let Some(item) = history::left(&s, &uri).filter(|_| kind == NavigationType::Reload) {
        d.ignore();
        leaves(&s);
        if !traffic::shows_kept(&s, &item) {
            web.reload();
        }
        return true;
    }
    if kind == NavigationType::Reload && s.overtaken.get() > 0 {
        s.overtaken.set(s.overtaken.get() - 1);
        let kept = traffic::keeps(&s, &uri);
        if kept {
            d.ignore();
        }
        return kept;
    }
    let again = kind == NavigationType::Reload && s.reloading.get() > 0;
    if again {
        s.reloading.set(s.reloading.get() - 1);
    }
    let mine = again || (kind == NavigationType::Other && flags == 0 && was_app_load(&s, &uri));
    if mine && uri.starts_with("data:") && !opens(&uri) {
        d.ignore();
        offer_data(view, &uri);
        return true;
    }
    if mine {
        s.posted.set(false);
        if !post && traffic::shows_kept(&s, &uri) {
            d.ignore();
            return true;
        }
        if traffic::blocks(&s, &uri) {
            d.ignore();
            traffic::fail(&s, &uri, -1, "net::ERR_CACHE_MISS");
            return true;
        }
    }
    if traffic::carries_away(&s, &uri, &action) {
        ask(view, Pending::Decision(d.clone(), true, uri.clone()), flags, &uri);
        return true;
    }
    if mine || (kind != NavigationType::Reload && moves_within(&s, &uri)) || uri.starts_with("about:srcdoc") {
        return false;
    }
    if post && !s.opened {
        return posts(&s, d, &uri);
    }
    place(&s, d.clone(), if kind == NavigationType::LinkClicked { flags | NAVF_CLICKED } else { flags }, uri, post);
    true
}

fn posts(s: &View, d: &webkit6::PolicyDecision, uri: &str) -> bool {
    navigating(s);
    s.posted.set(true);
    let blocked = traffic::blocks(s, uri);
    if blocked {
        d.ignore();
        traffic::fail(s, uri, -1, "net::ERR_CACHE_MISS");
    }
    blocked
}

fn place(s: &View, d: webkit6::PolicyDecision, flags: u32, uri: String, post: bool) {
    let (view, opened) = (s.id, s.opened);
    let kept = !post && traffic::keeps(s, &uri);
    let waits = !kept && ["http:", "https:", "about:", "blob:"].iter().any(|p| uri.starts_with(p));
    let message = webkit6::UserMessage::new("nepantla-where", Some(&(flags, waits as u32, &s.token, &uri).to_variant()));
    let flags = flags & !NAVF_CLICKED;
    s.web.send_message_to_page(&message, gio::Cancellable::NONE, move |r| {
        let found = r.ok().and_then(|m| m.name()).map(|n| n.to_string()).unwrap_or_default();
        let Some(s) = find(view) else {
            d.ignore();
            return;
        };
        let orphan = opened && found.starts_with("orphan");
        let inside = !orphan && (found == "in-frame" || (!kept && matches!(found.as_str(), "frames" | "orphan-frames")));
        if found == "saved" && traffic::is_http(&uri) && traffic::offline(&s) {
            d.ignore();
        } else if found == "saved" {
            sw::saves(&uri);
            d.download();
        } else if inside && waits {
            *s.framed.borrow_mut() = Some((uri, flags, post));
            d.use_();
        } else if inside {
            ask(view, Pending::Decision(d, false, uri.clone()), flags | NAVF_FRAME, &uri);
        } else if orphan {
            d.ignore();
            ask(view, Pending::Apart(uri.clone()), flags, &uri);
        } else if s.born.replace(false) && uri == "about:blank" {
            d.use_();
        } else if post {
            if !posts(&s, &d, &uri) {
                rtc_media::accept(&s, &d);
            }
        } else if opens(&uri) {
            d.ignore();
        } else {
            s.going.replace(Some(uri.clone()));
            supply::goes(s.id, &uri, false);
            ask(view, Pending::Decision(d, true, uri.clone()), flags, &uri);
        }
    });
}

fn opens(uri: &str) -> bool {
    let Some(rest) = uri.strip_prefix("data:") else { return false };
    let mime = rest.split([',', ';']).next().unwrap_or_default().trim().to_ascii_lowercase();
    let kind = mime.split('/').next().unwrap_or_default();
    matches!(kind, "" | "text" | "image" | "audio" | "video") || mime.ends_with("json") || mime.ends_with("xml") || mime.ends_with("pdf")
}

fn unasked(s: &View) {
    let Some((uri, flags, post)) = s.framed.take() else { return };
    s.posted.set(post);
    let ticket = next_id();
    s.unasked.replace(Some((ticket, uri, flags)));
    let view = s.id;
    let message = webkit6::UserMessage::new("nepantla-asked", None);
    s.web.send_message_to_page(&message, gio::Cancellable::NONE, move |r| {
        let Some(s) = find(view) else { return };
        let Some((_, uri, flags)) = s.unasked.borrow_mut().take_if(|(id, _, _)| *id == ticket) else { return };
        if r.ok().and_then(|m| m.name()).is_none_or(|n| n != "asked") {
            ask(view, Pending::Started, flags, &uri);
        }
    });
}

fn open(s: &View, action: &webkit6::NavigationAction) -> Option<gtk::Widget> {
    let uri = action.request().and_then(|r| r.uri()).map(|u| u.to_string()).filter(|u| !u.is_empty());
    let uri = uri.unwrap_or_else(|| "about:blank".to_owned());
    let (gesture, linked) = (action.is_user_gesture(), action.navigation_type() == NavigationType::LinkClicked);
    if !connected() {
        return None;
    }
    if !s.many() {
        ask(s.id, Pending::NewWindow(uri.clone()), NAVF_NEW_WINDOW | if gesture { NAVF_GESTURE } else { 0 }, &uri);
        return None;
    }
    let waiting: Vec<u32> =
        OPENED.with(|m| m.borrow().iter().filter(|(_, o)| o.opener == s.id).map(|(id, _)| *id).collect());
    waiting.into_iter().for_each(refuse);
    let (id, opener, given) = (next_id(), s.id, s.win.default_size());
    let web = webkit6::WebView::builder().related_view(&s.web).build();
    mixed::opened(&s.web, &web);
    let own = webkit6::Settings::new();
    let features = webkit6::Settings::all_features();
    let severs = features.and_then(|l| {
        (0..l.length()).filter_map(|i| l.get(i)).find(|f| f.identifier().is_some_and(|n| n == "CrossOriginOpenerPolicy"))
    });
    if let Some(f) = severs {
        own.set_feature_enabled(&f, false);
    }
    sw::without_shared(&own);
    rtc_media::dress(&own);
    web.set_settings(&own);
    let held: Held = Rc::new(RefCell::new(Some(Vec::new())));
    let closed = Rc::new(Cell::new(false));
    let h = held.clone();
    web.connect_decide_policy(move |_, d, t| {
        h.borrow_mut().as_mut().map(|h| h.push((d.clone(), t))).is_some()
    });
    let h = held.clone();
    web.connect_script_dialog(move |_, _| h.borrow().is_some());
    let c = closed.clone();
    web.connect_close(move |_| {
        c.set(true);
        OPENED.with(|m| m.borrow_mut().remove(&id));
    });
    let shown = Cell::new(false);
    web.connect_ready_to_show(move |w| {
        if shown.replace(true) {
            return;
        }
        let size = w.window_properties().map(|p| (p.geometry().width(), p.geometry().height()));
        let plain = linked || size.is_none_or(|s| s == given);
        let flags = if plain { 0 } else { WINDOWF_DIALOG } | if gesture { WINDOWF_GESTURE } else { 0 };
        emit(EV_WINDOW, opener, id, flags, &uri);
    });
    OPENED.with(|m| m.borrow_mut().insert(id, Opened { opener, web: web.clone(), held, closed }));
    drop_signal_reference(web.clone());
    Some(web.upcast())
}

fn drop_signal_reference(web: webkit6::WebView) {
    glib::idle_add_local_once(move || unsafe { glib::gobject_ffi::g_object_unref(web.as_ptr() as *mut _) });
}

type Ending = Rc<RefCell<Option<(webkit6::WebView, Box<dyn FnOnce()>)>>>;

fn finish(kept: Ending, wait: Duration) {
    glib::timeout_add_local_once(wait, move || {
        let last = kept.take();
        if let Some((web, then)) = last {
            drop(web);
            then();
        }
    });
}

fn end(web: webkit6::WebView, then: impl FnOnce() + 'static) {
    let kept: Ending = Rc::new(RefCell::new(Some((web.clone(), Box::new(then)))));
    finish(kept.clone(), END_TIMEOUT);
    web.evaluate_javascript("window.close()", Some(WORLD), None, gio::Cancellable::NONE, move |_| {
        finish(kept, Duration::from_millis(100));
    });
}

fn refuse(id: u32) {
    let Some(o) = OPENED.with(|m| m.borrow_mut().remove(&id)) else { return };
    log!("window {id} refused");
    for (d, _) in o.held.borrow_mut().iter_mut().flat_map(|h| h.drain(..)) {
        d.ignore();
    }
    end(o.web, || {});
}

fn adopt(s: &View, id: u32) {
    let Some(o) = OPENED.with(|m| m.borrow_mut().remove(&id)) else {
        log!("view {} window {id} unknown", s.id);
        emit(EV_CLOSE, s.id, 0, 0, "");
        return;
    };
    let (view, web) = (s.id, o.web.clone());
    replace(s, o.web, true);
    let held = o.held.take().unwrap_or_default();
    if held.is_empty() {
        emit(EV_URI, view, 0, 0, "about:blank");
    }
    for (d, t) in held {
        if !decide(view, &web, &d, t) && !rtc_media::accept_default(view, &web, &d, t) {
            d.use_();
        }
    }
    if o.closed.get() {
        emit(EV_CLOSE, view, 0, 0, "");
    }
}

fn replace(s: &View, web: webkit6::WebView, opened: bool) {
    let old = s.web.clone();
    ports::leaves(s.id, false);
    dress(&web, &s.win, &format!("view {} ", s.id));
    let kept = s.kept.borrow().clone();
    insert(s.id, s.win.clone(), web, s.token.clone(), opened);
    if let Some(s) = find(s.id) {
        s.web.set_zoom_level(kept.zoom);
        s.kept.borrow_mut().zoom = kept.zoom;
        if let Some(o) = kept.options {
            settings(&s, o);
        }
        s.kept.borrow_mut().compat = kept.compat.clone();
        if opened || kept.list.is_some() || kept.compat.is_some() {
            interfaces(&s, kept.list.unwrap_or_default());
        }
        visual::again(&s);
    }
    if s.opened {
        end(old, || {});
    }
}

fn new_view(win: &gtk::Window, tag: &str) -> webkit6::WebView {
    win.set_decorated(false);
    win.set_default_size(540, 960);
    let view = webkit6::WebView::new();
    dress(&view, win, tag);
    view
}

fn dress(view: &webkit6::WebView, win: &gtk::Window, tag: &str) {
    view.set_input_method_context(Some(&im::new(view, win)));
    let settings = WebViewExt::settings(view).expect("settings");
    settings.set_enable_page_cache(false);
    settings.set_enable_fullscreen(false);
    rtc_media::dress(&settings);
    sw::without_shared(&settings);
    let t = tag.to_owned();
    view.connect_web_process_terminated(move |_, r| log!("{t}web-process-terminated {r:?}"));
    win.set_child(Some(&drawn::hold(view)));
}

fn create(id: u32, token: String) {
    if find(id).is_some() {
        log!("view {id} create ignored, exists");
        return;
    }
    log!("view {id} create");
    let tag = format!("view {id} ");
    let win = gtk::Window::new();
    win.set_title(Some(&format!("nepantla-view {id}")));
    let web = new_view(&win, &tag);
    let input = gtk::EventControllerLegacy::new();
    input.set_propagation_phase(gtk::PropagationPhase::Capture);
    input.connect_event(move |_, e| {
        use gtk::gdk::EventType::{ButtonPress, KeyPress, TouchBegin};
        if matches!(e.event_type(), ButtonPress | KeyPress | TouchBegin) {
            if let Some(s) = find(id) {
                history::touched(&s);
            }
        }
        hit::input(id, e)
    });
    win.add_controller(input);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, _, code, _| {
        emit(EV_KEY_UNHANDLED, id, code.saturating_sub(8), 0, "");
        glib::Propagation::Proceed
    });
    win.add_controller(keys);
    insert(id, win.clone(), web.clone(), token, false);
    win.fullscreen();
    win.present();
    layout::follow(id, &win);
    web.grab_focus();
}

fn insert(id: u32, win: gtk::Window, web: webkit6::WebView, token: String, opened: bool) {
    connect_events(id, &web);
    history::watch(id, &web);
    mixed::born(id, &web);
    hit::watch(id, &web);
    web.grab_focus();
    let s = View {
        id,
        win,
        web,
        app_loads: RefCell::default(),
        progress: Cell::new(-1),
        started_sent: Cell::new(false),
        error_page: Cell::new(false),
        failed: RefCell::default(),
        loaded: Cell::new(false),
        first: RefCell::default(),
        token,
        opened,
        kept: RefCell::new(Kept { zoom: 1.0, options: None, list: None, compat: None }),
        history: RefCell::default(),
        reloading: Cell::new(0),
        framed: RefCell::default(),
        unasked: RefCell::default(),
        crash: Cell::new(false),
        ready: Cell::new(false),
        born: Cell::new(opened),
        last_reported_title: RefCell::default(),
        lost: RefCell::default(),
        next: RefCell::default(),
        last: RefCell::default(),
        going: RefCell::new(None),
        asked_by_app: Cell::new(false),
        posting: Cell::new(false),
        posted: Cell::new(false),
        retries: Cell::new(0),
        retrying: Deferred::default(),
        fragment: Deferred::default(),
        away: Cell::new(0),
        overtaken: Cell::new(0),
        held: RefCell::new(None),
        answered: Cell::new(false),
        traffic: Cell::new(0),
        certificate: RefCell::default(),
    };
    let s = Rc::new(s);
    VIEWS.with(|m| m.borrow_mut().insert(id, s.clone()));
    layout::watch(&s);
}

fn destroy(id: u32) {
    let Some(s) = VIEWS.with(|m| m.borrow_mut().remove(&id)) else {
        log!("view {id} destroy ignored, unknown");
        return;
    };
    watch::ended(id);
    log!("view {id} destroy");
    ports::closed(id);
    hit::closed(id);
    layout::closed(id);
    visual::closed(id);
    traffic::parties();
    let windows: Vec<u32> = OPENED.with(|m| m.borrow().iter().filter(|(_, o)| o.opener == id).map(|(w, _)| *w).collect());
    windows.into_iter().for_each(refuse);
    forget(id);
    if !s.opened {
        if let Some(manager) = s.web.user_content_manager() {
            manager.remove_all_scripts();
            mixed::script(&manager);
            at_start(&manager, "nepantlaListen", "", "");
        }
        s.win.destroy();
        return;
    }
    let win = s.win.clone();
    end(s.web.clone(), move || win.destroy());
}

fn forget(view: u32) {
    let gone = PENDING.with(|m| m.borrow_mut().extract_if(|_, (v, _)| *v == view).collect::<Vec<_>>());
    for (_, (_, p)) in gone {
        if let Pending::Decision(d, ..) | Pending::Resend(d) = p {
            d.ignore();
        }
    }
    let dialogs = DIALOGS.with(|m| m.borrow_mut().extract_if(|_, (v, _)| *v == view).collect::<Vec<_>>());
    for (_, (_, d)) in dialogs {
        d.close();
    }
    traffic::forget(view);
    supply::gone(view);
    picks::forget(view);
    rtc::gone(view);
    rtc_media::gone(view);
}

fn settings(s: &View, o: Options) {
    let Some(st) = WebViewExt::settings(&s.web) else { return };
    st.set_enable_javascript(o.flags & SET_JS != 0);
    st.set_enable_html5_local_storage(o.flags & SET_DOM_STORAGE != 0);
    st.set_enable_html5_database(true);
    st.set_auto_load_images(o.flags & SET_IMAGES != 0);
    st.set_media_playback_requires_user_gesture(o.flags & SET_MEDIA_GESTURE != 0);
    st.set_javascript_can_open_windows_automatically(o.flags & SET_JS_WINDOWS != 0);
    st.set_allow_file_access_from_file_urls(o.flags & (SET_FILE_FROM_FILE | SET_ALL_FROM_FILE) != 0);
    st.set_allow_universal_access_from_file_urls(o.flags & SET_ALL_FROM_FILE != 0);
    st.set_enable_fullscreen(o.flags & SET_FULL_SCREEN != 0);
    let number = |i: usize| o.more.get(i).and_then(|n| n.parse::<u32>().ok());
    let zoom = number(1).filter(|z| *z > 0).unwrap_or(100);
    let zoomed = |size: u32| ((size as u64 * zoom as u64 + 50) / 100).clamp(1, 1000) as u32;
    let def = o.fonts >> 16;
    if (1..=72).contains(&def) {
        st.set_default_font_size(zoomed(def));
    }
    if let Some(fixed) = number(0).filter(|f| (1..=72).contains(f)) {
        st.set_default_monospace_font_size(zoomed(fixed));
    }
    let text = |i: usize| o.more.get(i).map(String::as_str).filter(|t| !t.is_empty());
    let set: [(usize, fn(&webkit6::Settings, &str)); 7] = [
        (2, webkit6::Settings::set_default_charset),
        (3, webkit6::Settings::set_default_font_family),
        (4, webkit6::Settings::set_monospace_font_family),
        (5, webkit6::Settings::set_sans_serif_font_family),
        (6, webkit6::Settings::set_serif_font_family),
        (7, webkit6::Settings::set_cursive_font_family),
        (8, webkit6::Settings::set_fantasy_font_family),
    ];
    for (i, f) in set {
        if let Some(t) = text(i) {
            f(&st, t);
        }
    }
    st.set_user_agent((!o.agent.is_empty()).then_some(o.agent.as_str()));
    let (flags, start, color) = (o.flags, number(12).unwrap_or(0), number(13));
    let offline = |o: &Options| o.flags & SET_OFFLINE != 0;
    let now = offline(&o);
    let was = s.kept.borrow_mut().options.replace(o).as_ref().is_some_and(offline);
    fonts(s);
    layout::set(s, flags, start);
    if let Some(color) = color {
        background(s, color);
    }
    traffic::set(s);
    mixed::set(s);
    if now != was {
        let list = s.kept.borrow().list.clone().unwrap_or_default();
        interfaces(s, list);
        let script = if now { format!("{OFFLINE} dispatchEvent(new Event('offline'))") } else { ONLINE.to_owned() };
        s.web.evaluate_javascript(&script, None, None, gio::Cancellable::NONE, |_| {});
    }
}

fn background(s: &View, color: u32) {
    let [a, r, g, b] = color.to_be_bytes().map(|c| f32::from(c) / 255.0);
    s.web.set_background_color(&gtk::gdk::RGBA::new(r, g, b, a));
    drawn::background(&s.web, color);
    if a < 1.0 {
        s.win.remove_css_class("background");
    } else {
        s.win.add_css_class("background");
    }
}

fn fonts(s: &View) {
    let kept = s.kept.borrow();
    let least = kept.options.as_ref().map(|o| o.fonts & 0xffff).filter(|m| (1..=72).contains(m));
    if let Some((st, least)) = WebViewExt::settings(&s.web).zip(least) {
        st.set_minimum_font_size((f64::from(least) * kept.zoom).round().clamp(1.0, 1000.0) as u32);
    }
}

fn interfaces(s: &View, bytes: Vec<u8>) {
    let list = glib::base64_encode(&bytes).to_string();
    s.kept.borrow_mut().list = Some(bytes);
    if !s.loaded.get() {
        s.first.replace(list.clone());
    }
    let compat = s.kept.borrow().compat.clone().filter(|c| c.iter().any(|&b| b != 0));
    let compat = compat.map(|c| glib::base64_encode(&c).to_string()).unwrap_or_default();
    if s.opened {
        let message = webkit6::UserMessage::new("nepantla-own", Some(&(&s.token, &list).to_variant()));
        s.web.send_message_to_page(&message, gio::Cancellable::NONE, |_| {});
        let message = webkit6::UserMessage::new("nepantla-listen", Some(&(&s.token, &compat).to_variant()));
        s.web.send_message_to_page(&message, gio::Cancellable::NONE, |_| {});
        return;
    }
    let Some(manager) = s.web.user_content_manager() else { return };
    manager.remove_all_scripts();
    mixed::script(&manager);
    if s.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_OFFLINE != 0) {
        let (frames, time) = (webkit6::UserContentInjectedFrames::AllFrames, webkit6::UserScriptInjectionTime::Start);
        manager.add_script(&webkit6::UserScript::new(OFFLINE, frames, time, &[], &[]));
    }
    if !list.is_empty() {
        at_start(&manager, "nepantlaAttach", &s.token, &list);
    }
    at_start(&manager, "nepantlaListen", &s.token, &compat);
}

fn at_start(manager: &webkit6::UserContentManager, name: &str, token: &str, data: &str) {
    let (frames, time) = (webkit6::UserContentInjectedFrames::AllFrames, webkit6::UserScriptInjectionTime::Start);
    manager.add_script(&webkit6::UserScript::for_world(&format!("{name}('{token}','{data}')"), frames, time, WORLD, &[], &[]));
}

fn order(s: &View, kind: u32, a: u32, b: u32, bytes: Vec<u8>) {
    match kind {
        CMD_GO => history::go(s, a as usize),
        CMD_CLEAR_HISTORY => history::clear(s),
        CMD_ANSWER => {
            let Some((_, d)) = DIALOGS.with(|m| m.borrow_mut().remove(&a)) else { return };
            match d.dialog_type() {
                webkit6::ScriptDialogType::Prompt if b != 0 => d.prompt_set_text(&String::from_utf8_lossy(&bytes).replace('\0', "")),
                webkit6::ScriptDialogType::Confirm | webkit6::ScriptDialogType::BeforeUnloadConfirm => d.confirm_set_confirmed(b != 0),
                _ => {}
            }
            d.close();
        }
        picks::CMD_PICKED => picks::picked(s, a, b, &bytes),
        CMD_ADOPT => adopt(s, a),
        CMD_REFUSE => refuse(a),
        CMD_FIND => {
            let Some(f) = s.web.find_controller() else { return };
            let text = String::from_utf8_lossy(&bytes).replace('\0', "");
            if text.is_empty() {
                f.search_finish();
            } else {
                let options = webkit6::FindOptions::CASE_INSENSITIVE | webkit6::FindOptions::WRAP_AROUND;
                f.search(&text, options.bits(), MAX_MATCHES);
            }
        }
        CMD_FIND_NEXT => {
            let Some(f) = s.web.find_controller() else { return };
            if a != 0 { f.search_next() } else { f.search_previous() }
        }
        CMD_SAVE => history::save(s, a),
        CMD_RESTORE => {
            s.loaded.set(true);
            s.first.take();
            history::restore(s, &bytes, a != 0);
        }
        CMD_TRUST => traffic::trust(s, a, b != 0),
        CMD_PASSWORD => traffic::credential(s, a, b != 0, &bytes),
        CMD_CLIENT_CERTIFICATE => traffic::introduced(s, a, b != 0, &bytes),
        CMD_CLEAR_CACHE => traffic::clear_cache(a != 0),
        CMD_FORGET_TRUST => traffic::forget_trust(s),
        CMD_SCROLL if bytes.len() == 4 => layout::scroll(s, a as i32, b as i32, u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        CMD_SCALE => layout::scale(s, f64::from(f32::from_bits(a))),
        CMD_LEAVE_FULL_SCREEN => layout::leave(s),
        CMD_LONG_PRESS => hit::long_press(s, a != 0),
        CMD_EDIT => s.web.execute_editing_command(&String::from_utf8_lossy(&bytes)),
        CMD_PART => layout::part(s, a, b as i32),
        CMD_DRAWN => visual::ask(s, a),
        CMD_PICTURE => visual::whole(s, a),
        rtc_media::CMD_PERMISSION => rtc_media::answered(s.id, a, b),
        CMD_END_PROCESS => {
            s.crash.set(a != 0);
            s.web.terminate_web_process();
        }
        CMD_PORT => ports::order(s, a, b, &bytes),
        CMD_COMPAT => {
            s.kept.borrow_mut().compat = Some(bytes);
            let list = s.kept.borrow().list.clone().unwrap_or_default();
            interfaces(s, list);
        }
        CMD_REPLY if bytes.len() >= 4 => {
            let kind = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let data = glib::Variant::array_from_fixed_array(&bytes[4..]);
            let reply = glib::Variant::tuple_from_iter([s.token.to_variant(), a.to_variant(), b.to_variant(), kind.to_variant(), data]);
            let message = webkit6::UserMessage::new("nepantla-reply", Some(&reply));
            s.web.send_message_to_page(&message, gio::Cancellable::NONE, |_| {});
        }
        _ => {}
    }
}

impl View {
    fn many(&self) -> bool {
        self.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_MULTIPLE_WINDOWS != 0)
    }
}

/// Whether the app asks for the very address on screen and it names a part: the page only goes to that part.
fn stays(s: &View, uri: &str, load: &Load) -> bool {
    let same = |u: Option<glib::GString>| u.is_some_and(|u| normal(&u) == normal(uri));
    uri.contains('#')
        && !matches!(load, Load::Request { post: Some(_), .. })
        && s.lost.borrow().is_none()
        && s.failed.borrow().is_none()
        && !s.error_page.get()
        && !history::given_text(s)
        && same(s.web.uri())
        && same(s.web.back_forward_list().and_then(|l| l.current_item()).and_then(|i| i.uri()))
}

fn within(s: &View, uri: String, load: Load) {
    history::expect(s, &uri, None);
    let id = s.id;
    let ticket = s.fragment.begin();
    let message = webkit6::UserMessage::new("nepantla-within", None);
    s.web.send_message_to_page(&message, gio::Cancellable::NONE, move |r| {
        let Some(s) = find(id).filter(|s| s.fragment.take(ticket)) else { return };
        if r.is_ok_and(|m| m.name().is_some_and(|n| n == "went")) {
            return;
        }
        log!("view {id} did not go to the part, loading");
        history::stopped(&s);
        traffic::load(&s, &uri, &load);
    });
}

fn load_next(s: &View) {
    let Some((url, load)) = s.next.take() else { return };
    let url = kept_spaces(url);
    s.retries.set(0);
    watch::asked(s.id);
    let Load::Page(html, extra) = load else {
        s.last.replace(Some((url.clone(), load.clone())));
        if stays(s, &url, &load) {
            within(s, url, load);
        } else {
            traffic::load(s, &url, &load);
        }
        return;
    };
    let (mime, shown) = extra.split_once('\n').unwrap_or(("text/html", &url));
    let plain = url.is_empty() || url.starts_with("about:") || glib::Uri::is_valid(&url, glib::UriFlags::PARSE_RELAXED).is_err();
    let base = if plain { "about:blank".to_owned() } else { url.clone() };
    s.loaded.set(true);
    s.first.take();
    let page = history::Page { html, base: base.clone(), mime: mime.to_owned(), history: shown.to_owned() };
    history::show(s, Rc::new(page), &base, None);
}

fn apply(view: u32, c: Command) {
    let held = mixed::hold(view, c).and_then(|c| news::hold(view, c));
    if let Some(c) = held {
        perform(view, c);
    }
}

fn perform(view: u32, c: Command) {
    if let Command::Out(s) = c {
        log!("control events on");
        OUT.with(|o| *o.borrow_mut() = Some(s));
        return;
    }
    if let Command::Create(token) = c {
        create(view, token);
        return;
    }
    if let Command::Destroy = c {
        destroy(view);
        return;
    }
    let Some(s) = find(view) else {
        log!("view {view} command for unknown view ignored");
        return;
    };
    if let Command::Decide(id, allow) = c {
        if PENDING.with(|m| m.borrow().get(&id).is_some_and(|(v, _)| *v == view)) {
            resolve(id, allow);
        } else {
            log!("view {view} decide {id} unknown, ignored");
        }
        return;
    }
    match c {
        Command::Nav(4) => {
            s.next.take();
        }
        Command::Nav(_) | Command::Ask(..) | Command::Eval(..) => load_next(&s),
        _ => {}
    }
    let web = s.web.clone();
    match c {
        Command::Load(url, load) => {
            s.retrying.cancel();
            s.fragment.cancel();
            if s.next.replace(Some((url, load))).is_none() {
                glib::timeout_add_local_once(LOAD_WAIT, move || {
                    if let Some(s) = find(view) {
                        load_next(&s);
                    }
                });
            }
        }
        Command::Zoom(z) => {
            layout::density(&s, z);
        }
        Command::Settings(o) => {
            settings(&s, o);
        }
        Command::Nav(cmd) => {
            match cmd {
                1 | 2 => {
                    if if cmd == 1 { web.can_go_back() } else { web.can_go_forward() } {
                        overtakes(&s);
                    }
                    if cmd == 1 { web.go_back() } else { web.go_forward() }
                }
                3 => {
                    let lost = s.lost.take();
                    if let Some(uri) = lost {
                        if !history::resume(&s) {
                            app_load(&s, &uri, false);
                            web.load_uri(&uri);
                        }
                    } else if s.away.get() > 0 {
                        history::again(&s);
                    } else if !history::reload(&s) {
                        navigating(&s);
                        s.reloading.set(s.reloading.get() + 1);
                        web.reload();
                    }
                }
                4 => {
                    overtakes(&s);
                    traffic::cancel_identity(&s);
                    leaves(&s);
                    history::stopped(&s);
                    web.stop_loading();
                }
                _ => {}
            }
        }
        Command::Interfaces(list) => {
            interfaces(&s, list);
        }
        Command::Ask(kind, a, b, bytes) => order(&s, kind, a, b, bytes),
        Command::Eval(id, replace, token, script) => {
            let message = webkit6::UserMessage::new("nepantla-eval", Some(&(id, replace as u32, token, s.first.take(), script).to_variant()));
            let page = web.page_id();
            web.send_message_to_page(&message, gio::Cancellable::NONE, move |r| {
                if r.as_ref().is_err_and(|e| e.matches(gio::IOErrorEnum::Cancelled)) && news::waits(page, view, id) {
                    return;
                }
                let state = r.as_ref().ok().and_then(|m| m.name()).map(|n| n.to_string()).unwrap_or_default();
                if state != "sent" {
                    log!("view {view} eval {id} lost: {}", r.err().map_or(state, |e| coded(&e)));
                    if id != 0 {
                        emit(EV_EVAL_LOST, view, id, 0, "");
                    }
                }
            });
        }
        Command::Create(_) | Command::Destroy | Command::Decide(..) | Command::Out(_) => {}
    }
}

thread_local! {
    static WAITING: RefCell<(VecDeque<(u32, Command)>, bool)> = RefCell::default();
}

struct Reader {
    stream: UnixStream,
    held: Vec<u8>,
}

fn control(path: String) {
    std::thread::spawn(move || {
        let stream = loop {
            match UnixStream::connect(&path) {
                Ok(s) => break s,
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        glib::idle_add_once(move || listen(stream));
    });
}

fn listen(stream: UnixStream) {
    if let Ok(w) = stream.try_clone() {
        apply(0, Command::Out(w));
    }
    let fd = stream.as_raw_fd();
    let reader = Box::into_raw(Box::new(Reader { stream, held: Vec::new() }));
    let condition = glib::ffi::G_IO_IN | glib::ffi::G_IO_HUP | glib::ffi::G_IO_ERR;
    unsafe { rtc_media::g_unix_fd_add_full(glib::ffi::G_PRIORITY_HIGH, fd, condition, readable, reader.cast(), Some(dropped)) };
}

unsafe extern "C" fn readable(_: libc::c_int, _: glib::ffi::GIOCondition, data: glib::ffi::gpointer) -> glib::ffi::gboolean {
    let (open, urgent) = unsafe { &mut *data.cast::<Reader>() }.read();
    let later = WAITING.with(|w| {
        let mut w = w.borrow_mut();
        let later = !urgent && !w.0.is_empty() && !w.1;
        w.1 |= later;
        later
    });
    if urgent {
        drain();
    } else if later {
        glib::idle_add_local_once(drain);
    }
    glib::ffi::gboolean::from(open)
}

unsafe extern "C" fn dropped(data: glib::ffi::gpointer) {
    drop(unsafe { Box::from_raw(data.cast::<Reader>()) });
}

fn drain() {
    WAITING.with(|w| w.borrow_mut().1 = false);
    while let Some((view, c)) = WAITING.with(|w| w.borrow_mut().0.pop_front()) {
        apply(view, c);
    }
}

impl Reader {
    fn read(&mut self) -> (bool, bool) {
        let mut chunk = [0u8; 1 << 16];
        let mut open = loop {
            let n = unsafe { libc::recv(self.stream.as_raw_fd(), chunk.as_mut_ptr().cast(), chunk.len(), libc::MSG_DONTWAIT) };
            if n > 0 {
                self.held.extend_from_slice(&chunk[..n as usize]);
                continue;
            }
            let e = std::io::Error::last_os_error().kind();
            if n < 0 && e == std::io::ErrorKind::Interrupted {
                continue;
            }
            break n < 0 && e == std::io::ErrorKind::WouldBlock;
        };
        let (mut used, mut urgent) = (0, false);
        loop {
            match command(&self.held[used..]) {
                Ok(Some((n, view, c))) => {
                    used += n;
                    urgent |= matches!(c, Command::Ask(CMD_PART, ..));
                    WAITING.with(|w| w.borrow_mut().0.push_back((view, c)));
                }
                Ok(None) => break,
                Err(()) => {
                    open = false;
                    break;
                }
            }
        }
        self.held.drain(..used);
        (open, urgent)
    }
}

fn command(h: &[u8]) -> Result<Option<(usize, u32, Command)>, ()> {
    let Some(head) = h.get(..20) else { return Ok(None) };
    let word = |i: usize| u32::from_ne_bytes(head[i..i + 4].try_into().unwrap()) as usize;
    let (kind, view, a, b, len) = (word(0), word(4) as u32, word(8), word(12), word(16));
    if len > MAX_COMMAND + TOKEN {
        return Err(());
    }
    let Some(payload) = h.get(20..20 + len) else { return Ok(None) };
    let c = match kind {
        1 => {
            if a > len || b > len - a {
                return Err(());
            }
            let Ok(url) = String::from_utf8(payload[..a].to_vec()) else { return Err(()) };
            let body = payload[a..a + b].to_vec();
            let Ok(extra) = String::from_utf8(payload[a + b..].to_vec()) else { return Err(()) };
            let load = if let Some(lines) = extra.strip_prefix('\0') {
                let mut lines = lines.lines();
                let post = lines.next() == Some("POST");
                let headers = lines.filter_map(|l| l.split_once(": ")).map(|(n, v)| (n.to_owned(), v.to_owned())).collect();
                Load::Request { post: post.then_some(body), headers }
            } else if b > 0 || !extra.is_empty() {
                let Ok(html) = String::from_utf8(body) else { return Err(()) };
                Load::Page(html, extra)
            } else {
                Load::Address
            };
            Command::Load(url, load)
        }
        2 => Command::Zoom(a as f64 / 1000.0),
        3 => {
            let Some((n, rest)) = payload.split_first_chunk::<4>() else { return Err(()) };
            let Some((agent, more)) = rest.split_at_checked(u32::from_ne_bytes(*n) as usize) else { return Err(()) };
            let text = |b: &[u8]| String::from_utf8_lossy(b).replace('\0', "");
            let more = text(more).split('\n').map(str::to_owned).collect();
            Command::Settings(Options { flags: a as u32, fonts: b as u32, agent: text(agent), more })
        }
        4 => Command::Decide(a as u32, b != 0),
        5 => Command::Nav(a as u32),
        6 => {
            let Ok(token) = String::from_utf8(payload.to_vec()) else { return Err(()) };
            Command::Create(token)
        }
        7 => Command::Destroy,
        8 | 9 => {
            let Some((token, rest)) = payload.split_at_checked(TOKEN) else { return Err(()) };
            let Ok(token) = String::from_utf8(token.to_vec()) else { return Err(()) };
            if kind == 8 {
                Command::Interfaces(rest.to_vec())
            } else {
                Command::Eval(a as u32, b != 0, token, String::from_utf8_lossy(rest).replace('\0', ""))
            }
        }
        10 => {
            let Some((n, rest)) = payload.split_first_chunk::<4>() else { return Err(()) };
            Command::Ask(a as u32, b as u32, u32::from_ne_bytes(*n), rest.to_vec())
        }
        _ => return Err(()),
    };
    Ok(Some((20 + len, view, c)))
}

fn extension(control: &str) {
    let Some(context) = webkit6::WebContext::default() else { return };
    context.set_cache_model(webkit6::CacheModel::DocumentBrowser);
    let dir = "/nepantla/programs/extension";
    let bridge = format!("{control}-bridge");
    context.add_path_to_sandbox(dir, true);
    context.add_path_to_sandbox(&bridge, true);
    if let Some(list) = std::env::var_os("GST_REGISTRY").map(std::path::PathBuf::from)
        && let Some(dir) = list.parent()
    {
        context.add_path_to_sandbox(dir, true);
    }
    rtc_media::start(&bridge);
    visual::start(&bridge);
    if let Err(e) = files::start(&format!("{bridge}/file.sock")) {
        log!("files: {e}");
    }
    for dir in files::places() {
        context.add_path_to_sandbox(&dir, true);
    }
    schemes::start(&context);
    news::start(&context);
    mixed::start();
    filters::start();
    let key = sw::key();
    context.connect_initialize_web_process_extensions(move |context| {
        context.set_web_process_extensions_directory(dir);
        let data = (format!("{bridge}/page.sock"), traffic::for_new_process(), supply::SECRET.as_str(), key.as_str()).to_variant();
        context.set_web_process_extensions_initialization_user_data(&data);
    });
}

fn starved() -> bool {
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let events = std::fs::read_to_string("/sys/fs/cgroup/memory.events").unwrap_or_default();
    let kills = events.lines().find_map(|l| l.strip_prefix("oom_kill ")?.parse().ok()).unwrap_or(0);
    kills > SEEN.swap(kills, Ordering::Relaxed)
}

fn text(v: Option<glib::GString>) -> String {
    v.map(|t| t.to_string()).unwrap_or_default()
}

fn named(uri: &str) -> &str {
    uri.strip_prefix(supply::PREFIX).unwrap_or(uri)
}

fn titled(s: &View, t: &str) {
    if s.last_reported_title.borrow().as_deref() == Some(t) {
        return;
    }
    s.last_reported_title.replace(Some(t.to_owned()));
    history::titled(s, t);
    emit(EV_TITLE, s.id, 0, 0, t);
}

fn connect_events(id: u32, view: &webkit6::WebView) {
    rtc_media::watch(id, view);
    icons::watch(id, view);
    schemes::guard(view);
    view.connect_load_changed(move |v, ev| {
        let Some(s) = source(id, v) else { return };
        let quiet = s.error_page.get();
        let uri = text(v.uri());
        watch::moved(id, ev);
        mixed::moved(&s, ev, &uri);
        if matches!(ev, webkit6::LoadEvent::Started | webkit6::LoadEvent::Committed) {
            s.ready.set(false);
            s.last_reported_title.take();
        }
        if ev == webkit6::LoadEvent::Committed {
            s.lost.take();
            leaves(&s);
            s.overtaken.set(0);
            history::committed(&s);
            traffic::committed(&s);
            rtc_media::gone(id);
            supply::known(&s);
            picks::leaves(id);
            ports::leaves(id, true);
            news::left(id);
            hit::left(id);
            visual::again(&s);
        }
        let (back, fwd) = history(v);
        match ev {
            webkit6::LoadEvent::Started if !quiet => {
                s.progress.set(-1);
                s.started_sent.set(false);
                s.reloading.set(0);
                unasked(&s);
            }
            webkit6::LoadEvent::Committed if !quiet => {
                if !s.started_sent.replace(true) {
                    emit(EV_STARTED, id, back, fwd, &uri);
                }
                emit(EV_COMMITTED, id, back, fwd, &uri);
            }
            webkit6::LoadEvent::Finished if quiet => {
                s.error_page.set(false);
                finish_failed(&s);
            }
            webkit6::LoadEvent::Finished if s.failed.borrow().is_some() => s.error_page.set(true),
            webkit6::LoadEvent::Finished if s.started_sent.get() => emit(EV_FINISHED, id, back, fwd, &history::left(&s, &uri).unwrap_or(uri)),
            _ => {}
        }
        if ev == webkit6::LoadEvent::Finished {
            traffic::done(&s);
        }
    });
    view.connect_load_failed(move |v, stage, uri, e| {
        let Some(s) = source(id, v) else { return false };
        watch::ended(id);
        let lost = e.matches(gio::IOErrorEnum::Cancelled);
        let nowhere = uri.starts_with("nepantla-none:");
        if supply::fact(id, uri).is_some_and(|f| f.dropped) {
            s.posting.set(false);
            supply::settle(id, uri);
            traffic::dropped(&s, uri);
            return true;
        }
        if stage == webkit6::LoadEvent::Started && e.matches(gio::IOErrorEnum::PartialInput)
            && traffic::retry_document(&s, uri)
        {
            return true;
        }
        let code = match lost {
            _ if nowhere => None,
            true => Some((-6, "net::ERR_CONNECTION_FAILED".to_owned())),
            false => traffic::explain(id, e, uri, s.answered.get()),
        };
        s.posting.set(s.posting.get() && code.is_none());
        if code.is_some() {
            log!("view {id} load failed: {} {}", e.domain().as_str(), e.code());
        }
        if let Some((_, uri, flags)) = s.unasked.take().filter(|_| code.is_some()) {
            ask(id, Pending::Started, flags, &uri);
        }
        let held = s.held.take().filter(|_| nowhere);
        if lost && traffic::retry(&s, uri) || held.is_some_and(|u| traffic::give_up(&s, &u)) {
            return true;
        }
        if let Some((c, name)) = code {
            if !s.started_sent.replace(true) {
                let (back, fwd) = history(v);
                emit(EV_STARTED, id, back, fwd | STARTED_FAILED, uri);
            }
            emit(EV_ERROR, id, c as u32, s.posted.get() as u32, &format!("{uri}\n{name}"));
            *s.failed.borrow_mut() = Some(uri.to_owned());
        }
        nowhere
    });
    view.connect_load_failed_with_tls_errors(move |v, uri, certificate, errors| {
        let Some(s) = source(id, v).filter(|_| connected()) else { return false };
        s.posting.set(false);
        traffic::distrusted(&s, uri, certificate, errors, true);
        true
    });
    view.connect_authenticate(move |v, r| {
        let Some(s) = source(id, v) else { return false };
        traffic::password(&s, r);
        true
    });
    view.connect_estimated_load_progress_notify(move |v| {
        let Some(s) = source(id, v).filter(|s| !s.posting.get()) else { return };
        let p = (v.estimated_load_progress() * 100.0).round().clamp(0.0, 100.0) as i32;
        if s.progress.replace(p) != p {
            emit(EV_PROGRESS, id, p as u32, 0, "");
        }
    });
    view.connect_title_notify(move |v| {
        let Some(s) = source(id, v) else { return };
        let t = text(v.title());
        if s.ready.get() || !t.is_empty() {
            titled(&s, &t);
        }
    });
    view.connect_page_id_notify(move |v| {
        if let Some(s) = source(id, v) {
            supply::known(&s);
        }
    });
    view.connect_decide_policy(move |v, d, t| decide(id, v, d, t) || rtc_media::accept_default(id, v, d, t));
    view.connect_create(move |v, a| open(&*source(id, v)?, a));
    view.connect_close(move |v| {
        if source(id, v).is_some() {
            log!("view {id} closed by its page");
            emit(EV_CLOSE, id, 0, 0, "");
        }
    });
    view.connect_script_dialog(move |v, d| {
        use webkit6::ScriptDialogType as T;
        let kind = match d.dialog_type() {
            T::Alert => 0,
            T::Confirm => 1,
            T::Prompt => 2,
            _ => 3,
        };
        if source(id, v).is_none() || !connected() {
            return true;
        }
        let asked = next_id();
        let more = if kind == 2 { text(d.prompt_get_default_text()) } else { String::new() };
        DIALOGS.with(|m| m.borrow_mut().insert(asked, (id, d.clone())));
        let message: String = text(d.message()).chars().take(MAX_CONSOLE / 4).collect();
        emit(EV_DIALOG, id, asked, kind, &format!("{message}\0{more}"));
        true
    });
    view.connect_run_file_chooser(move |v, r| {
        match source(id, v).filter(|_| connected()) {
            Some(s) => picks::asked(&s, r),
            None => r.cancel(),
        }
        true
    });
    view.connect_user_message_received(move |v, m| {
        let Some(s) = source(id, v) else { return false };
        match m.name().as_deref() {
            Some("nepantla-rtc") => return rtc::asked(&s, m),
            Some("nepantla-rtc-ask") => return rtc_media::register_document(&s, m),
            Some("nepantla-moved") => history::replaced(&s),
            Some("nepantla-hit") => hit::answered(id, m.parameters()),
            Some(name @ ("nepantla-view" | "nepantla-viewport" | "nepantla-finger")) => layout::heard(&s, name, m.parameters()),
            Some("nepantla-blocked") => traffic::refused(id, &m.parameters().and_then(|p| p.get::<String>()).unwrap_or_default()),
            Some("nepantla-blocked-page") => {
                s.held.replace(m.parameters().and_then(|p| p.get::<String>()));
            }
            Some("nepantla-pick") => {
                if let Some((accept, flags)) = m.parameters().and_then(|p| p.get::<(String, u32)>()) {
                    picks::noted(id, &accept, flags);
                }
            }
            Some("nepantla-touch") => icons::touched(id, &m.parameters().and_then(|p| p.get::<String>()).unwrap_or_default()),
            Some("nepantla-title") => {
                s.ready.set(true);
                titled(&s, &m.parameters().and_then(|p| p.get::<String>()).unwrap_or_default());
            }
            Some("nepantla-console") => {
                let Some((level, line, from, said)) = m.parameters().and_then(|p| p.get::<(u32, u32, Vec<u8>, Vec<u8>)>()) else {
                    return true;
                };
                let text = |b: &[u8]| String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or(b)).into_owned();
                let from: String = text(&from).chars().take(2048).collect();
                emit(EV_CONSOLE, id, level, line, &format!("{from}\0{}", text(&said)));
            }
            _ => return false,
        }
        true
    });
    view.connect_resource_load_started(move |v, r, q| {
        traffic::watch(r);
        let Some(s) = source(id, v).filter(|s| !s.error_page.get() && !s.posting.get()) else { return };
        let registers = q.http_headers().is_some_and(|h| match h.one("Sec-Fetch-Dest") {
            Some(k) => k.starts_with("serviceworker"),
            None => h.one("Service-Worker").is_some_and(|k| k == "script") && sw::possible(&text(r.uri())),
        });
        if registers {
            if sw::registering() {
                views().iter().for_each(|s| traffic::set(s));
            }
            return;
        }
        let uri = named(&text(r.uri())).to_owned();
        let main = v.main_resource().as_ref() == Some(r);
        let given = history::given(&s, &uri).filter(|_| main);
        let reported_by_supply = given.is_none() && (uri.starts_with("file:") || uri.starts_with("content:") || supply::asks(&s) && !uri.starts_with("blob:"));
        let shown = given.unwrap_or_else(|| uri.clone());
        if !reported_by_supply && (main || !uri.starts_with("data:")) {
            emit(EV_RESOURCE, id, 0, 0, &shown);
        }
        if main {
            return;
        }
        let post = method(Some(q)).eq_ignore_ascii_case("POST");
        let weak = v.downgrade();
        let from = weak.clone();
        r.connect_failed(move |r, e| {
            let here = from.upgrade().and_then(|v| source(id, &v)).is_some() && !text(r.uri()).starts_with("nepantla-none:");
            let uri = named(&text(r.uri())).to_owned();
            if let Some((c, name)) = traffic::explain(id, e, &uri, r.response().is_some()).filter(|_| here && !supply::fact(id, &uri).is_some_and(|f| f.dropped || f.silent || f.own && f.failure.is_none())) {
                emit(EV_RESOURCE_ERROR, id, c as u32, post as u32, &format!("{uri}\n{name}"));
            }
        });
        let from = weak.clone();
        r.connect_failed_with_tls_errors(move |r, certificate, errors| {
            if let Some(s) = from.upgrade().and_then(|v| source(id, &v)).filter(|_| connected()) {
                traffic::distrusted(&s, &text(r.uri()), certificate, errors, false);
            }
        });
        r.connect_response_notify(move |r| {
            if let (Some(s), Some(answer)) = (weak.upgrade().and_then(|v| source(id, &v)), r.response()) {
                traffic::answered(&s, &answer, if post { "POST" } else { "GET" }, false);
            }
        });
    });
    view.connect_web_process_terminated(move |v, r| {
        let Some(s) = source(id, v) else { return };
        watch::ended(id);
        forget(id);
        navigating(&s);
        s.ready.set(false);
        let crash = s.crash.replace(false) || r != webkit6::WebProcessTerminationReason::TerminatedByApi && !starved();
        ports::leaves(id, false);
        hit::left(id);
        let whole = layout::fallen(id);
        emit(EV_GONE, id, crash as u32, 0, "");
        if s.opened || whole {
            let uri = text(v.uri());
            glib::idle_add_local_once(move || {
                let Some(old) = find(id).filter(|now| Rc::ptr_eq(now, &s)) else { return };
                replace(&old, webkit6::WebView::new(), false);
                if let Some(s) = find(id) {
                    if !old.opened {
                        history::carry(&old, &s);
                    }
                    s.lost.replace(Some(uri));
                }
            });
        }
    });
    if let Some(f) = view.find_controller() {
        f.connect_found_text(move |f, n| {
            if f.web_view().and_then(|v| source(id, &v)).is_some() {
                emit(EV_FOUND, id, n, 0, "");
            }
        });
        f.connect_failed_to_find_text(move |f| {
            if f.web_view().and_then(|v| source(id, &v)).is_some() {
                emit(EV_FOUND, id, 0, 0, "");
            }
        });
    }
    if let Some(session) = view.network_session().filter(|_| !DOWNLOADS.replace(true)) {
        session.connect_download_started(|_, d| {
            d.connect_decide_destination(|d, _| {
                download(d);
                d.cancel();
                true
            });
        });
    }
}

fn download(d: &webkit6::Download) {
    let (Some(web), Some(r)) = (d.web_view(), d.response()) else { return };
    if let Some(id) = VIEWS.with(|m| m.borrow().values().find(|s| s.web == web).map(|s| s.id)) {
        offer(id, &r);
    }
}

fn offer(view: u32, r: &webkit6::URIResponse) {
    let uri = text(r.uri());
    let size = if uri.starts_with("data:") { 0 } else { r.content_length() };
    let disposition = text(r.http_headers().and_then(|h| h.one("Content-Disposition")));
    offered(view, &uri, &disposition, &text(r.mime_type()), size);
}

fn offer_data(view: u32, uri: &str) {
    let mime = uri.trim_start_matches("data:").split([',', ';']).next().unwrap_or_default().trim();
    offered(view, uri, "", mime, 0);
}

fn offered(view: u32, uri: &str, disposition: &str, mime: &str, size: u64) {
    if uri.len() <= MAX_ADDRESS {
        emit(EV_DOWNLOAD, view, size as u32, (size >> 32) as u32, &format!("{uri}\0{disposition}\0{mime}"));
    }
}

fn main() -> glib::ExitCode {
    let Some(path) = std::env::var("NEPANTLA_CONTROL").ok().filter(|s| !s.is_empty()) else {
        log!("NEPANTLA_CONTROL is not set");
        return glib::ExitCode::FAILURE;
    };
    gtk::init().expect("GTK init");
    if let Some(s) = gtk::Settings::default() {
        s.set_gtk_xft_dpi(96 * 1024);
    }
    let main_loop = glib::MainLoop::new(None, false);
    let (link, network) = (nepantla_link::from_env("NEPANTLA_LINK"), nepantla_link::from_env("NEPANTLA_NET"));
    extension(&path);
    let socket = std::env::var("NEPANTLA_COOKIES").ok();
    if let Some(link) = link {
        cookies::start(None);
        let ml = main_loop.clone();
        cookies::follow(link, move || ml.quit());
    } else if socket.is_some() {
        cookies::start(socket.as_deref());
    }
    if let Some(Err(e)) = network.map(net::start) {
        log!("network: {e}");
    }
    control(path);
    log!(
        "webkit {}.{}.{} gtk {}.{}.{}",
        webkit6::functions::major_version(),
        webkit6::functions::minor_version(),
        webkit6::functions::micro_version(),
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version()
    );
    if std::env::var_os("NEPANTLA_LINK").is_none() {
        let secs: u32 = std::env::var("NEPANTLA_WORKER_S").ok().and_then(|s| s.parse().ok()).unwrap_or(30);
        let ml = main_loop.clone();
        glib::timeout_add_seconds_local_once(secs, move || ml.quit());
    }
    main_loop.run();
    for view in views() {
        destroy(view.id);
    }
    cookies::stop();
    log!("exit");
    glib::ExitCode::SUCCESS
}

#[test]
fn only_the_root_slash_is_optional() {
    assert!(same_uri("https://example.org", "https://example.org/"));
    assert!(!same_uri("https://example.org:0/", "https://example.org/"));
    assert!(!same_uri("data:text/plain,a/", "data:text/plain,a"));
    for tail in ["/article", "/?path=a", "/#section", "/"] {
        let url = format!("https://example.org{tail}");
        assert!(!same_uri(&url, &format!("{url}/")), "{tail}");
    }
}

#[test]
fn a_late_reply_cannot_take_the_next_navigation() {
    let action = Deferred::default();
    let first = action.begin();
    action.cancel();
    assert!(!action.take(first));
    let next = action.begin();
    assert!(!action.take(first));
    assert!(action.take(next));
    assert!(!action.take(next));
}
