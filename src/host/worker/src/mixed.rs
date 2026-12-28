// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::glib;
use webkit6::prelude::*;
use webkit6::{LoadEvent, PolicyError, UserContentFilter, UserContentFilterStore, UserContentInjectedFrames, UserContentManager, UserScript, UserScriptInjectionTime, WebContext, WebView};

use crate::{Command, View, apply, find, interfaces, news, supply, traffic, views};

const OPTION: usize = 11;
const ALWAYS: u32 = 0;
const NEVER: u32 = 1;
const COMPATIBILITY: u32 = 2;
const LISTS: [(&str, u32, bool); 4] =
    [("never", NEVER, false), ("compatibility", COMPATIBILITY, false), ("never-about", NEVER, true), ("compatibility-about", COMPATIBILITY, true)];
const HTTPS: &str = r#""^https://","^blob:https://""#;
const ABOUT: &str = r#""^about:""#;
const PORT: &str = "(:[0-9]+)?/";
const LOOPBACK: [&str; 4] = ["localhost", "[a-z0-9.-]+\\\\.localhost", "127\\\\.[0-9]+\\\\.[0-9]+\\\\.[0-9]+", "\\\\[::1\\\\]"];
const ADDRESSES: [&str; 2] = ["[0-9]+\\\\.[0-9]+\\\\.[0-9]+\\\\.[0-9]+(:[0-9]+)?/", "\\\\["];
const STRICT_MEDIA: u32 = 4096;
const NAMED_MEDIA: u32 = 8192;
const ABOUT_MEDIA: u32 = 16384;
const ANY_MEDIA: u32 = STRICT_MEDIA | NAMED_MEDIA;
pub const MEDIA: u32 = ANY_MEDIA | ABOUT_MEDIA;
const COMMIT_TIME: Duration = Duration::from_secs(1);
const NOT_TOLD: u8 = 8;
const BLOCKED_BY_RULE: i32 = 104;
const IMAGE: &str = r#""image""#;
const ACTIVE: &str = r#""style-sheet","script","font","raw","svg-document","other""#;
const INSECURE: &str = r#"(() => {
  const plain = (o) => /^http:/i.test(o) && !/^http:\/\/(localhost|[a-z0-9.-]+\.localhost|127(\.\d+){3}|\[::1\])(:\d+)?$/i.test(o);
  if (![self.origin, ...(location.ancestorOrigins || [])].some(plain)) return;
  const drop = (o, names) => names.forEach((n) => { try { if (o) delete o[n]; } catch {} });
  ['isSecureContext', 'crossOriginIsolated'].filter((n) => n in self).forEach((n) => Object.defineProperty(self, n, {get: () => false, enumerable: true, configurable: true}));
  drop(self.Navigator?.prototype, ['serviceWorker', 'mediaDevices', 'clipboard', 'credentials', 'storage', 'locks', 'share', 'canShare', 'wakeLock', 'gpu', 'xr', 'requestMediaKeySystemAccess']);
  drop(self.Crypto?.prototype, ['subtle', 'randomUUID']);
  drop(self.BaseAudioContext?.prototype, ['audioWorklet']);
  drop(self.PointerEvent?.prototype, ['getCoalescedEvents']);
  drop(self, ['caches', 'cookieStore', 'PushManager', 'AudioWorklet', 'AudioWorkletNode', 'Cache', 'CacheStorage', 'Clipboard', 'ClipboardItem', 'CookieChangeEvent', 'CookieStore', 'CryptoKey', 'InputDeviceInfo', 'Lock', 'LockManager', 'MediaDeviceInfo', 'MediaDevices', 'ServiceWorker', 'ServiceWorkerContainer', 'ServiceWorkerRegistration', 'SubtleCrypto', 'WakeLock', 'WakeLockSentinel']);
  drop(self, Object.getOwnPropertyNames(self).filter((n) => /^GPU[A-Z]/.test(n)));
})()"#;

const FROM: &str = "https: wss: data: blob: file: content: nepantla-app: http://localhost:* http://*.localhost:* http://127.0.0.1:* \
    ws://localhost:* ws://*.localhost:* ws://127.0.0.1:* intent: market: tel: mailto: sms: smsto: geo: \
    whatsapp: tg: fb: fb-messenger: instagram: vnd.youtube: spotify: upi:";
const FRAME: &str = r#"(() => {
  const above = location.ancestorOrigins;
  if (!/^(nepantla-app:)?https:/.test(location.href) || !above?.length || /^https:/.test(above[above.length - 1])) return;
  const make = (name) => document.createElementNS('http://www.w3.org/1999/xhtml', name), head = make('head'), meta = make('meta');
  meta.httpEquiv = 'Content-Security-Policy';
  meta.content = `@POLICY@`;
  head.append(meta);
  document.documentElement.prepend(head);
  head.remove();
})()"#;

struct Rules {
    manager: UserContentManager,
    now: Cell<[bool; LISTS.len()]>,
    frame: RefCell<Option<UserScript>>,
}

struct Page {
    web: glib::WeakRef<WebView>,
    rules: Rc<Rules>,
    from_https: bool,
    https: Cell<bool>,
    mode: Cell<Option<u32>>,
}

enum State {
    Off,
    Preparing(Vec<(u32, Command)>),
    Ready(Vec<UserContentFilter>),
    Failed,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State::Off) };
    static PAGES: RefCell<Vec<Page>> = const { RefCell::new(Vec::new()) };
    static WORKERS: UserContentManager = UserContentManager::new();
    static GUARDED: Cell<bool> = const { Cell::new(false) };
    static COMMITTED: Cell<bool> = const { Cell::new(false) };
}

fn block(list: &mut Vec<String>, url: &str, types: &str, condition: &str, tops: &str) {
    list.push(format!(r#"{{"trigger":{{"url-filter":"{url}","resource-type":[{types}],"{condition}":[{tops}]}},"action":{{"type":"block"}}}}"#));
}

fn except_loopback(mut list: Vec<String>) -> String {
    for scheme in ["http", "ws"] {
        for host in LOOPBACK {
            list.push(format!(r#"{{"trigger":{{"url-filter":"^{scheme}://{host}{PORT}"}},"action":{{"type":"ignore-previous-rules"}}}}"#));
        }
    }
    format!("[{}]", list.join(","))
}

fn workers() -> String {
    let mut list = Vec::new();
    for condition in ["if-top-url", "if-frame-url"] {
        block(&mut list, "^http://", r#""other""#, condition, r#""^http://""#);
    }
    except_loopback(list)
}

fn rules(mode: u32, about: bool) -> String {
    let mut list = Vec::new();
    let tops = if about { ABOUT } else { HTTPS };
    let mut block = |url: &str, types: &str, condition: &str| block(&mut list, url, types, condition, tops);
    for scheme in ["http", "ws"] {
        let start = format!("^{scheme}://");
        for (condition, frames) in [("if-top-url", r#","child-document""#), ("if-frame-url", "")] {
            if about && condition == "if-frame-url" {
                continue;
            }
            if mode == NEVER {
                block(&start, &format!("{IMAGE},{ACTIVE}{frames}"), condition);
                continue;
            }
            block(&start, &format!("{ACTIVE}{frames}"), condition);
            for address in ADDRESSES {
                block(&format!("{start}{address}"), IMAGE, condition);
                block(&format!("{start}[^/@]*@{address}"), IMAGE, condition);
            }
        }
    }
    except_loopback(list)
}

fn frame_script(mode: u32) -> Option<UserScript> {
    let passive: &[&str] = match mode {
        NEVER => &["img-src", "media-src"],
        COMPATIBILITY => &[],
        _ => return None,
    };
    let active = ["connect-src", "font-src", "frame-src", "object-src", "worker-src"];
    let mut policy: Vec<String> = active.iter().chain(passive).map(|d| format!("{d} {FROM}")).collect();
    policy.extend(["script-src-elem", "style-src-elem"].map(|d| format!("{d} {FROM} 'unsafe-inline'")));
    let source = FRAME.replace("@POLICY@", &policy.join("; "));
    let (frames, time) = (UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start);
    Some(UserScript::for_world(&source, frames, time, "nepantla-mixed", &[], &[]))
}

fn wanted(s: &View) -> u32 {
    let kept = s.kept.borrow();
    kept.options.as_ref().and_then(|o| o.more.get(OPTION)?.parse().ok()).filter(|m| *m <= COMPATIBILITY).unwrap_or(NEVER)
}

fn secure(uri: &str) -> bool {
    uri.starts_with("https:") || uri.starts_with("blob:https:")
}

fn page<T>(web: &WebView, f: impl FnOnce(&Page) -> T) -> Option<T> {
    PAGES.with(|p| p.borrow().iter().find(|p| p.web.upgrade().as_ref() == Some(web)).map(f))
}

fn add(web: &WebView, rules: Rc<Rules>, from_https: bool, mode: Option<u32>) {
    let page = Page { web: web.downgrade(), rules, from_https, https: Cell::new(false), mode: Cell::new(mode) };
    PAGES.with(|p| p.borrow_mut().push(page));
    web.add_weak_ref_notify_local(|| {
        glib::idle_add_local_once(|| {
            PAGES.with(|p| p.borrow_mut().retain(|p| p.web.upgrade().is_some()));
            enforce();
        });
    });
}

pub fn hold(view: u32, c: Command) -> Option<Command> {
    STATE.with(|s| match &mut *s.borrow_mut() {
        State::Preparing(waiting) => {
            waiting.push((view, c));
            None
        }
        _ => Some(c),
    })
}

pub fn preparing() -> bool {
    STATE.with(|s| matches!(&*s.borrow(), State::Preparing(_)))
}

fn ready() -> bool {
    STATE.with(|s| matches!(&*s.borrow(), State::Ready(_)))
}

pub fn manager(web: &WebView) -> Option<UserContentManager> {
    page(web, |p| p.rules.manager.clone())
}

pub fn opened(by: &WebView, web: &WebView) {
    let group = page(by, |p| (p.rules.clone(), p.from_https || p.https.get()));
    if let Some((rules, from_https)) = group {
        add(web, rules, from_https || by.uri().is_some_and(|u| secure(&u)), None);
        enforce();
    }
    guard();
}

pub fn born(view: u32, web: &WebView) {
    let mode = Some(find(view).map_or(NEVER, |s| wanted(&s)));
    if page(web, |p| p.mode.set(mode)).is_none() {
        let Some(manager) = web.user_content_manager() else { return };
        script(&manager);
        add(web, Rc::new(Rules { manager, now: Cell::default(), frame: RefCell::default() }), false, mode);
    }
    enforce();
    guard();
}

fn guard() {
    if !GUARDED.get() {
        return;
    }
    WORKERS.with(|m| drop(WebView::builder().user_content_manager(m).build()));
    log!("service workers keep the strict rules");
}

pub fn start() {
    list(0, |never| match never {
        Ok(never) if !COMMITTED.get() => {
            WORKERS.with(|m| m.add_filter(&never));
            GUARDED.set(true);
            if PAGES.with(|p| !p.borrow().is_empty()) {
                guard();
            }
        }
        never => log!("mixed content stays blocked, strict rules late or missing: {:?}", never.err().map(|e| crate::coded(&e))),
    });
}

pub fn moved(s: &View, event: LoadEvent, uri: &str) {
    if event == LoadEvent::Committed {
        COMMITTED.set(true);
    }
    let leaves = event == LoadEvent::Committed || event == LoadEvent::Finished || uri.starts_with("about:");
    if secure(uri) || leaves {
        page(&s.web, |p| p.https.set(secure(uri)));
        enforce();
    }
}

pub fn for_workers(filter: &UserContentFilter) {
    WORKERS.with(|m| m.add_filter(filter));
}

fn insecure(manager: &UserContentManager) {
    manager.add_script(&UserScript::new(INSECURE, UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start, &[], &[]));
}

pub fn script(manager: &UserContentManager) {
    if ready() {
        insecure(manager);
        PAGES.with(|p| {
            let pages = p.borrow();
            let rules = pages.iter().map(|p| &p.rules).find(|r| r.manager == *manager);
            if let Some(frame) = rules.and_then(|r| r.frame.borrow().clone()) {
                manager.add_script(&frame);
            }
        });
    }
}

pub fn media(s: &View) -> u32 {
    if !ready() {
        return 0;
    }
    page(&s.web, bits).unwrap_or(STRICT_MEDIA)
}

fn bits(p: &Page) -> u32 {
    let [never, compatibility, never_about, compatibility_about] = p.rules.now.get();
    let mode = if never { STRICT_MEDIA } else if compatibility { NAMED_MEDIA } else { ANY_MEDIA };
    mode | if never_about || compatibility_about { ABOUT_MEDIA } else { 0 }
}

pub fn refused(e: &glib::Error) -> bool {
    ready() && e.kind::<PolicyError>().is_some() && unsafe { (*e.as_ptr()).code } == BLOCKED_BY_RULE
}

pub fn unknown() -> u32 {
    if ready() { ABOUT_MEDIA } else { 0 }
}

pub fn of_page(id: u64) -> u8 {
    let began = Instant::now();
    let found = move || {
        let of = |p: &Page| p.web.upgrade().filter(|w| w.page_id() == id).map(|_| bits(p));
        if ready() { PAGES.with(|p| p.borrow().iter().find_map(of)) } else { Some(0) }
    };
    let mut now = None;
    while let (None, Some(left)) = (now, COMMIT_TIME.checked_sub(began.elapsed())) {
        now = supply::on_main_within(left, found).flatten();
        if now.is_none() {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    now.map_or(NOT_TOLD, |bits| (bits / STRICT_MEDIA) as u8)
}

pub fn set(s: &View) {
    let mode = wanted(s);
    page(&s.web, |p| p.mode.set(Some(mode)));
    if mode != NEVER && STATE.with(|s| matches!(&*s.borrow(), State::Off)) {
        prepare();
    }
    enforce();
}

fn enforce() {
    let mut changed = false;
    STATE.with(|s| {
        let State::Ready(filters) = &*s.borrow() else { return };
        PAGES.with(|p| {
            let pages = p.borrow();
            for rules in pages.iter().map(|p| &p.rules) {
                let group = || pages.iter().filter(|p| Rc::ptr_eq(&p.rules, rules));
                let has = |mode| group().any(|p| p.mode.get() == Some(mode));
                let mode = [NEVER, COMPATIBILITY, ALWAYS].into_iter().find(|m| has(*m)).unwrap_or(NEVER);
                let https = group().any(|p| p.from_https || p.https.get());
                let next = LISTS.map(|(_, m, about)| m == mode && (https || !about));
                let now = rules.now.replace(next);
                if now == next {
                    continue;
                }
                changed = true;
                for (_, f) in filters.iter().enumerate().filter(|(i, _)| next[*i] && !now[*i]) {
                    rules.manager.add_filter(f);
                }
                for (_, f) in filters.iter().enumerate().filter(|(i, _)| now[*i] && !next[*i]) {
                    rules.manager.remove_filter(f);
                }
                let frame = frame_script(mode);
                if let Some(f) = &frame {
                    rules.manager.add_script(f);
                }
                if let Some(f) = rules.frame.replace(frame) {
                    rules.manager.remove_script(&f);
                }
            }
        });
    });
    if changed {
        views().iter().for_each(|s| traffic::set(s));
    }
}

fn prepare() {
    STATE.set(State::Preparing(Vec::new()));
    lists(Vec::new(), finish);
}

fn lists(mut done: Vec<UserContentFilter>, then: impl FnOnce(Result<Vec<UserContentFilter>, glib::Error>) + 'static) {
    if done.len() > LISTS.len() {
        return then(Ok(done));
    }
    let then: Box<dyn FnOnce(Result<Vec<UserContentFilter>, glib::Error>)> = Box::new(then);
    list(done.len(), move |filter| match filter {
        Ok(f) => {
            done.push(f);
            lists(done, then);
        }
        Err(e) => then(Err(e)),
    });
}

fn list(at: usize, then: impl FnOnce(Result<UserContentFilter, glib::Error>) + 'static) {
    let store = UserContentFilterStore::new(&glib::user_cache_dir().join("nepantla-rules").to_string_lossy());
    let (name, text) = LISTS.get(at).map_or_else(|| ("workers", workers()), |(name, mode, about)| (*name, rules(*mode, *about)));
    let sum = glib::compute_checksum_for_string(glib::ChecksumType::Sha256, &text).unwrap_or_default();
    let id = format!("nepantla-mixed-{name}-{}", &sum[..sum.len().min(16)]);
    let again = store.clone();
    store.load(&id.clone(), gio::Cancellable::NONE, move |known| match known {
        Ok(known) => then(Ok(known)),
        Err(_) => again.save(&id, &glib::Bytes::from_owned(text), gio::Cancellable::NONE, then),
    });
}

fn finish(filters: Result<Vec<UserContentFilter>, glib::Error>) {
    let security = WebContext::default().and_then(|c| c.security_manager());
    let (next, security) = match (filters, security) {
        (Ok(mut filters), Some(security)) if GUARDED.get() => {
            WORKERS.with(|m| filters.pop().iter().for_each(|f| m.add_filter(f)));
            guard();
            (State::Ready(filters), Some(security))
        }
        (filters, _) => {
            log!("mixed content stays blocked: {:?} guarded {}", filters.err().map(|e| crate::coded(&e)), GUARDED.get());
            (State::Failed, None)
        }
    };
    let State::Preparing(waiting) = STATE.replace(next) else { return };
    enforce();
    if let Some(security) = security {
        security.register_uri_scheme_as_secure("http");
        security.register_uri_scheme_as_secure("ws");
        PAGES.with(|p| p.borrow().iter().for_each(|p| insecure(&p.rules.manager)));
    }
    for s in views() {
        let list = s.kept.borrow().list.clone().unwrap_or_default();
        interfaces(&s, list);
        traffic::set(&s);
    }
    news::resume();
    for (view, c) in waiting {
        apply(view, c);
    }
}
