// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gtk::glib;
use webkit6::prelude::*;
use webkit6::soup;

use crate::{SET_ASKS, View, find, net, same_uri, traffic, views, watch};

pub const MAIN: u32 = 1;
pub const REDIRECTED: u32 = 2;
pub const NO_NETWORK: u32 = 8;
pub const THIRD_PARTY: u32 = 64;
pub const PREFIX: &str = "nepantla-app:";
const SUPPLY: u32 = 4;
pub const NOTHING: i32 = 8;
const DENIED: i32 = 10;
const MISSING: i32 = 11;
const EMPTY: i32 = 12;
pub const TOO_LONG: i32 = -1;
const MAX_ASK: usize = 128 * 1024;
const MAX_FRAME: usize = 1 << 20;
const MAX_FACTS: usize = 512;
const MAX_RETIRED: usize = 4096;
const SOON: i32 = 15;
const MAIN_TIME: Duration = Duration::from_secs(5);
const KEY: usize = 10;

#[derive(Clone, Default)]
pub struct Who {
    pub view: u32,
    pub key: String,
    pub asks: bool,
}

#[derive(Clone, Default)]
pub struct Fact {
    pub failure: Option<(i32, &'static str)>,
    pub phrase: Option<String>,
    pub own: bool,
    pub dropped: bool,
    pub added: bool,
    pub silent: bool,
}

pub struct Given {
    pub status: u32,
    pub phrase: String,
    pub mime: String,
    pub charset: String,
    pub headers: Vec<(String, String)>,
    pub from: u64,
    whole: Option<u64>,
    pub body: Body,
}

pub struct Body {
    pipe: File,
    ended: bool,
}

pub enum Outcome {
    Given(Given),
    Nothing,
    Failed(i32, &'static str),
}

struct Destination {
    uri: String,
    interrupted: bool,
    app_only: bool,
}

static GIVEN: LazyLock<Mutex<HashMap<u32, String>>> = LazyLock::new(Mutex::default);
static GOING: LazyLock<Mutex<HashMap<u32, Destination>>> = LazyLock::new(Mutex::default);
static PAGES: LazyLock<Mutex<HashMap<u64, Who>>> = LazyLock::new(Mutex::default);
static RETIRED: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());
static CERTIFICATES: LazyLock<Mutex<HashMap<(String, u16), Vec<u8>>>> = LazyLock::new(Mutex::default);
type Replies = HashMap<(u32, String), (Instant, Fact)>;
static FACTS: LazyLock<Mutex<Replies>> = LazyLock::new(Mutex::default);

thread_local! {
    static BEGAN: Cell<u32> = const { Cell::new(0) };
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn plain(uri: &str) -> String {
    uri.split('#').next().unwrap_or_default().to_owned()
}

pub fn fact(view: u32, uri: &str) -> Option<Fact> {
    lock(&FACTS).get(&(view, plain(uri))).map(|(_, f)| f.clone())
}

pub fn note(view: u32, uri: &str, change: impl FnOnce(&mut Fact)) {
    let mut facts = lock(&FACTS);
    let key = (view, plain(uri));
    if facts.len() >= MAX_FACTS && !facts.contains_key(&key)
        && let Some(oldest) = facts.iter().min_by_key(|(_, (time, _))| *time).map(|(k, _)| k.clone())
    {
        facts.remove(&oldest);
    }
    let now = Instant::now();
    let (time, fact) = facts.entry(key).or_insert_with(|| (now, Fact::default()));
    *time = now;
    change(fact);
}

pub fn settle(view: u32, uri: &str) {
    lock(&FACTS).remove(&(view, plain(uri)));
}

pub fn seen(host: &str, port: u16, certificate: Vec<u8>) {
    lock(&CERTIFICATES).insert((host.to_ascii_lowercase(), port), certificate);
}

pub fn certificate(view: u32, uri: &str) -> Vec<u8> {
    if fact(view, uri).is_some_and(|f| f.own) || !uri.starts_with("https:") {
        return Vec::new();
    }
    let Ok(u) = glib::Uri::parse(uri, glib::UriFlags::ENCODED | glib::UriFlags::PARSE_RELAXED) else { return Vec::new() };
    let host = u.host().map(|h| h.trim_matches(['[', ']']).to_ascii_lowercase()).unwrap_or_default();
    let port = if u.port() > 0 { u.port() as u16 } else { 443 };
    lock(&CERTIFICATES).get(&(host, port)).cloned().unwrap_or_default()
}

pub fn who(s: &View) -> Who {
    let kept = s.kept.borrow();
    let o = kept.options.as_ref();
    Who {
        view: s.id,
        key: o.and_then(|o| o.more.get(KEY)).cloned().unwrap_or_default(),
        asks: o.is_some_and(|o| o.flags & SET_ASKS != 0),
    }
}

pub fn asks(s: &View) -> bool {
    who(s).asks
}

fn retire(view: u32, but: Option<u64>) {
    let old: Vec<u64> = lock(&PAGES).extract_if(|page, w| w.view == view && Some(*page) != but).map(|(page, _)| page).collect();
    let mut retired = lock(&RETIRED);
    retired.extend(old);
    while retired.len() > MAX_RETIRED {
        retired.pop_first();
    }
}

pub fn retired(page: u64) -> bool {
    lock(&RETIRED).contains(&page)
}

pub fn known(s: &View) {
    let page = s.web.page_id();
    retire(s.id, Some(page));
    lock(&PAGES).insert(page, who(s));
}

pub fn shows(view: u32, uri: &str) {
    lock(&GIVEN).insert(view, plain(uri));
}

pub fn shown(view: u32, uri: &str) -> bool {
    lock(&GIVEN).get(&view).is_some_and(|u| *u == plain(uri))
}

pub fn goes(view: u32, uri: &str, app_only: bool) {
    lock(&GOING).insert(view, Destination { uri: uri.to_owned(), interrupted: false, app_only });
}

fn same_resource(a: &str, b: &str) -> bool {
    fn address(uri: &str) -> &str {
        uri.split_once('#').map_or(uri, |(base, _)| base)
    }
    same_uri(address(a), address(b))
}

pub fn interrupted(view: u32, uri: &str) {
    if let Some(d) = lock(&GOING).get_mut(&view).filter(|d| same_resource(&d.uri, uri)) {
        d.interrupted = true;
    }
}

pub fn may_retry(view: u32, uri: &str) -> bool {
    lock(&GOING).get(&view).is_some_and(|d| d.interrupted && !d.app_only && same_uri(&d.uri, uri))
}

pub fn take_app_only(view: u32, uri: &str) -> bool {
    lock(&GOING).get_mut(&view).filter(|d| d.app_only && same_resource(&d.uri, uri))
        .is_some_and(|d| std::mem::take(&mut d.app_only))
}

pub fn gone(view: u32) {
    lock(&FACTS).retain(|(id, _), _| *id != view);
    lock(&GOING).remove(&view);
    lock(&GIVEN).remove(&view);
    retire(view, None);
}

pub fn begins(s: &View) {
    lock(&GIVEN).remove(&s.id);
    BEGAN.set(s.id);
}

pub fn nearest(view: u32) -> Option<std::rc::Rc<View>> {
    find(view).or_else(|| find(BEGAN.get())).or_else(|| views().into_iter().next())
}

pub fn on_main<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    on_main_within(MAIN_TIME, f)
}

pub fn on_main_within<T: Send + 'static>(time: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tell, told) = channel();
    glib::MainContext::default().invoke(move || drop(tell.send(f())));
    let _wait = watch::waits("main thread");
    told.recv_timeout(time).ok()
}

pub static SECRET: LazyLock<String> = LazyLock::new(|| glib::uuid_string_random().to_string());

pub fn page(id: u64) -> Option<Who> {
    if let Some(w) = lock(&PAGES).get(&id) {
        return Some(w.clone());
    }
    on_main(move || {
        let s = views().into_iter().find(|s| s.web.page_id() == id).or_else(|| find(BEGAN.get()))?;
        Some(who(&s))
    })?
}

pub fn from(origin: &str) -> Option<Who> {
    let origin = origin.to_ascii_lowercase();
    on_main(move || {
        let (same, others): (Vec<_>, Vec<_>) = views().into_iter().partition(|s| s.web.uri().is_some_and(|u| traffic::origin(&u) == origin));
        (if same.is_empty() { others } else { same }).iter().map(|s| who(s)).find(|w| w.asks)
    })?
}

pub fn pages() -> Vec<u64> {
    lock(&PAGES).keys().copied().collect()
}

pub fn offline(page: u64) -> bool {
    on_main(move || views().iter().any(|s| s.web.page_id() == page && traffic::offline(s))).unwrap_or(true)
}

pub fn view_offline(view: u32) -> bool {
    on_main(move || find(view).is_some_and(|s| traffic::offline(&s))).unwrap_or(true)
}

pub fn barred(origin: &str) -> bool {
    let origin = origin.to_ascii_lowercase();
    on_main(move || {
        let shown = at(&origin, views());
        !shown.is_empty() && shown.iter().all(|s| traffic::offline(s))
    }) == Some(true)
}

/// The request does not tell its view. The filters already deal with it, unless views that share theirs disagree: then
/// the one that refuses wins.
pub fn refuse_third(from: &str, to: &str, plain: bool) -> bool {
    let (from, to) = (from.to_owned(), to.to_owned());
    on_main(move || {
        if !traffic::split() {
            return false;
        }
        let all: Vec<_> = views().into_iter().filter(|s| s.loaded.get() || s.opened).collect();
        let target = site(&to);
        if plain && all.iter().any(|s| s.web.uri().is_some_and(|u| same_uri(&u, &to))) {
            return false;
        }
        if site(&from) == target && all.iter().any(|s| s.web.uri().is_some_and(|u| site(&u) == target)) {
            return false;
        }
        at(&traffic::origin(&from), all).iter().any(|s| !traffic::accepts_third(s))
    }) == Some(true)
}

fn at(origin: &str, all: Vec<Rc<View>>) -> Vec<Rc<View>> {
    let own: Vec<_> = all.iter().filter(|s| s.web.uri().is_some_and(|u| traffic::origin(&u) == origin)).cloned().collect();
    if own.is_empty() { all } else { own }
}

fn site(uri: &str) -> Option<String> {
    let host = traffic::host(uri)?.trim_end_matches('.').to_ascii_lowercase();
    let base = soup::tld_get_base_domain(&host).map(|b| b.to_string());
    Some(base.unwrap_or(host)).filter(|h| !h.is_empty())
}

fn wait(pipe: RawFd, watch: Option<RawFd>, time: i32) -> io::Result<bool> {
    let mut p = [libc::pollfd { fd: pipe, events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: watch.unwrap_or(-1), events: libc::POLLRDHUP, revents: 0 }];
    loop {
        let n = unsafe { libc::poll(p.as_mut_ptr(), 2, time) };
        let e = io::Error::last_os_error();
        match n {
            0 => return Ok(false),
            n if n < 0 && e.kind() == io::ErrorKind::Interrupted => continue,
            n if n < 0 => return Err(e),
            _ if p[1].revents != 0 => return Err(io::ErrorKind::ConnectionAborted.into()),
            _ => return Ok(true),
        }
    }
}

/// The last byte wanted by a request for `bytes=first-last`.
pub fn last(range: &str) -> Option<u64> {
    let (first, last) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    last.trim().parse().ok().filter(|_| !first.trim().is_empty())
}

/// The first byte, the end and the whole size in `bytes first-last/whole`.
fn said(range: &str) -> Option<(u64, u64, u64)> {
    let number = |n: &str| n.trim().parse::<u64>().ok();
    let (part, whole) = range.trim().strip_prefix("bytes ")?.split_once('/')?;
    let (first, last) = part.split_once('-')?;
    Some((number(first)?, number(last)?.checked_add(1)?, number(whole)?))
}

impl Given {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// Where this content ends and the size of all of it. The app's word comes before what its stream says.
    pub fn extent(&self, last: Option<u64>) -> Option<(u64, u64)> {
        let part = self.header("Content-Range").filter(|_| self.status == 206).and_then(said);
        if let Some((_, end, whole)) = part.filter(|&(first, end, whole)| first == self.from && first < end && end <= whole) {
            return Some((end, whole));
        }
        let length = self.header("Content-Length").filter(|_| self.status == 200).and_then(|n| n.trim().parse().ok());
        let whole = length.or(self.whole).filter(|w| *w > self.from)?;
        Some((last.map_or(whole, |l| l.saturating_add(1).min(whole)), whole))
    }
}

impl From<File> for Body {
    fn from(pipe: File) -> Body {
        Body { pipe, ended: false }
    }
}

impl Body {
    /// What was not read yet, for who reads the pieces by itself.
    pub fn rest(self) -> OwnedFd {
        self.pipe.into()
    }

    pub fn ready(&self) -> bool {
        self.ended || wait(self.pipe.as_raw_fd(), None, SOON).unwrap_or(true)
    }

    pub fn next(&mut self, watch: Option<RawFd>) -> io::Result<Option<Vec<u8>>> {
        if self.ended {
            return Ok(None);
        }
        wait(self.pipe.as_raw_fd(), watch, -1)?;
        let mut n = [0u8; 4];
        self.pipe.read_exact(&mut n)?;
        let n = u32::from_ne_bytes(n) as usize;
        if n > MAX_FRAME {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut b = vec![0; n];
        self.pipe.read_exact(&mut b)?;
        self.ended = n == 0;
        Ok((n > 0).then_some(b))
    }
}

fn read(fd: OwnedFd, watch: Option<RawFd>) -> io::Result<Given> {
    let mut body = Body { pipe: File::from(fd), ended: false };
    let head = body.next(watch)?.ok_or(io::ErrorKind::UnexpectedEof)?;
    let head = String::from_utf8_lossy(&head);
    let mut parts = head.splitn(6, '\0');
    let mut part = || parts.next().unwrap_or_default().to_owned();
    let (status, phrase, mime, charset, lines, place) = (part(), part(), part(), part(), part(), part());
    let headers = lines.lines().filter_map(|l| l.split_once(": ")).map(|(n, v)| (n.to_owned(), v.to_owned())).collect();
    let (from, whole) = place.split_once(' ').unwrap_or_default();
    let (from, whole) = (from.parse().unwrap_or(0), whole.parse().ok());
    Ok(Given { status: status.parse().unwrap_or(200), phrase, mime, charset, headers, from, whole, body })
}

pub fn question(who: &Who, url: &str, method: &str, headers: &[(String, String)], kind: u32, watch: Option<RawFd>) -> Result<Given, i32> {
    let whole = lock(&GOING).get(&who.view).filter(|d| kind & MAIN != 0 && plain(&d.uri) == plain(url)).map(|d| d.uri.clone());
    let url = whole.as_deref().unwrap_or(url);
    let mut payload = format!("{}\0{url}\0{method}\0", who.key).into_bytes();
    if payload.len() > MAX_ASK {
        return Err(TOO_LONG);
    }
    for (name, value) in headers {
        let line = format!("{name}: {value}\n");
        if payload.len() + line.len() <= MAX_ASK {
            payload.extend_from_slice(line.as_bytes());
        }
    }
    let _wait = watch::waits("app answer");
    match net::ask(kind, SUPPLY, payload, true) {
        (0, Some(fd)) => read(fd, watch).map_err(|e| {
            log!("supply: answer not read: {e}");
            net::FAILED
        }),
        (0, None) => Err(net::FAILED),
        (code, _) => Err(code),
    }
}

pub fn request(who: &Who, url: &str, method: &str, headers: &[(String, String)], main: bool, watch: Option<RawFd>) -> Outcome {
    match question(who, url, method, headers, if main { MAIN } else { 0 }, watch) {
        Ok(g) => Outcome::Given(g),
        Err(NOTHING | TOO_LONG | net::NOT_MINE) => Outcome::Nothing,
        Err(MISSING) => Outcome::Failed(-1, "net::ERR_FILE_NOT_FOUND"),
        Err(DENIED) => Outcome::Failed(-1, "net::ERR_ACCESS_DENIED"),
        Err(EMPTY) => Outcome::Failed(-1, "net::ERR_INVALID_RESPONSE"),
        Err(_) => Outcome::Failed(-1, "net::ERR_FAILED"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SERIAL: Mutex<()> = Mutex::new(());

    #[test]
    fn views_keep_separate_errors_for_the_same_address() {
        let _guard = lock(&SERIAL);
        let uri = "https://example.org/article";
        note(31, uri, |f| f.failure = Some((-1, "failed")));
        note(32, uri, |f| f.phrase = Some("different".into()));
        assert_eq!(fact(32, uri).unwrap().failure, None);
        settle(32, uri);
        assert_eq!(fact(31, "https://example.org/article#top").unwrap().failure, Some((-1, "failed")));
        gone(31);
        assert!(fact(31, uri).is_none());
    }

    #[test]
    fn a_full_table_keeps_recent_replies_and_updates() {
        let _guard = lock(&SERIAL);
        for i in 0..MAX_FACTS {
            note(33, &format!("https://example.org/{i}"), |f| f.own = true);
        }
        let recent = format!("https://example.org/{}", MAX_FACTS - 1);
        note(33, &recent, |f| f.added = true);
        note(33, "https://example.org/another", |f| f.silent = true);
        let f = fact(33, &recent).unwrap();
        assert!(f.own && f.added);
        assert!(lock(&FACTS).len() <= MAX_FACTS);
        gone(33);
    }
}

#[test]
fn interrupted_articles_keep_their_encoded_address() {
    let original = "https://example.org/letter \u{e9}#top";
    let encoded = "https://example.org/letter%20%C3%A9";
    goes(34, original, false);
    interrupted(34, encoded);
    assert!(may_retry(34, &format!("{encoded}#top")));
    assert!(!may_retry(34, &format!("{encoded}#elsewhere")));
    goes(34, original, true);
    assert!(!take_app_only(34, &format!("{encoded}/")));
    assert!(take_app_only(34, encoded));
    assert!(!take_app_only(34, encoded));
    gone(34);
}
