// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::os::fd::RawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use webkit6::prelude::*;
use webkit6::{UserMessage, soup};

use crate::intercept::Head;
use crate::supply::{self, Given, Who};
use crate::{View, cookies, net, rules, views};

const KEY: &str = "sw";
const SET_WORKERS: u32 = 1 << 24;
const ONLY_SETTINGS: u32 = 2;
const ONLY_CACHE: i32 = 20;
const CACHE_FIRST: i32 = 21;
const NO_CACHE: i32 = 22;
const MARK: &str = " Nepantla";
const DIGITS: usize = 16;
const SIGN: usize = MARK.len() + 1 + DIGITS;
const SCRIPT: &str = "serviceworker";
const HOP_TIME: Duration = Duration::from_secs(30);
const TURN_TIME: Duration = Duration::from_secs(10);
const SAVE_TIME: Duration = Duration::from_secs(60);
const AGAIN_TIME: Duration = Duration::from_secs(5);
const LATE: Duration = Duration::from_secs(1);
const SETTLED: i64 = 2;
const MAX_KNOWN: usize = 512;
const MAX_ANNOUNCED: usize = 4096;
const MAX_LIFE: i64 = 10 * 365 * 86400;
pub const CONDITIONS: [&str; 2] = ["if-none-match", "if-modified-since"];
const COMMON: [&str; 6] = ["cache-control", "pragma", "if-none-match", "if-modified-since", "upgrade-insecure-requests", "user-agent"];
const ASKED_AGAIN: [&str; 4] = ["if-none-match", "if-modified-since", "cache-control", "pragma"];
const MAX_FRESH: usize = 16384;
const RECORD: usize = 24;
const BYPASS: &str = "Cache-Control: no-cache\r\nPragma: no-cache\r\n";
const ANCIENT: &str = "Age: 10000000000000000000\r\n";
const PAGE_ONLY: &str = "Vary: User-Agent\r\n";
const OWN_TAG: &str = "W/\"nepantla-";
const RECENT: &str = "Age: 0\r\n";
const UNCHANGED: &[u8] = b"HTTP/1.1 304 Not Modified\r\nAge: 10000000000000000000\r\n\r\n";

static WANTED: AtomicBool = AtomicBool::new(false);
static REGISTERING: AtomicBool = AtomicBool::new(false);
static TURNING: AtomicUsize = AtomicUsize::new(0);
static SCRIPTS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static HOPS: Mutex<VecDeque<(Vec<u8>, Instant)>> = Mutex::new(VecDeque::new());
static TURNS: Mutex<VecDeque<(Vec<u8>, Instant, Who, u32)>> = Mutex::new(VecDeque::new());
static SAVES: Mutex<VecDeque<(Vec<u8>, Instant)>> = Mutex::new(VecDeque::new());
static ANNOUNCED: Mutex<VecDeque<Announced>> = Mutex::new(VecDeque::new());
static HOME: LazyLock<PathBuf> = LazyLock::new(cookies::home);
static SIGNING: LazyLock<String> = LazyLock::new(|| signing().unwrap_or_else(|e| {
    log!("the key of the pages' signature is not kept: {e}");
    glib::uuid_string_random().to_string()
}));
static FRESH: LazyLock<Mutex<Fresh>> = LazyLock::new(|| Mutex::new(Fresh::load()));

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Worker,
    Preflight,
    Replay,
    Nobody,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Usual,
    OnlyCache,
    CacheFirst,
    NoCache,
}

pub enum Answer {
    Given(Given),
    Failed,
    Settings(Mode),
}

struct Announced {
    place: Vec<u8>,
    sign: String,
    page: u64,
    flags: u32,
    until: Instant,
    used: bool,
    shared: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Term {
    until: i64,
    life: i64,
    fixed: bool,
}

#[derive(Default)]
pub struct Kept {
    pub raw: Vec<u8>,
    tag: u64,
    place: Option<(u64, i64)>,
}

#[derive(Default)]
struct Rules {
    life: Option<i64>,
    no_cache: bool,
    no_store: bool,
    fixed: bool,
}

struct Fresh {
    terms: HashMap<u64, Term>,
    file: Option<File>,
    written: usize,
}

fn now() -> i64 {
    glib::real_time() / 1_000_000
}

fn sum(parts: &[&str]) -> u64 {
    let mut hash = DefaultHasher::new();
    parts.hash(&mut hash);
    hash.finish()
}

fn record(key: u64, term: Term) -> [u8; RECORD] {
    let mut r = [0; RECORD];
    for (to, from) in r.chunks_exact_mut(8).zip([key.to_le_bytes(), term.until.to_le_bytes(), (term.life << 1 | term.fixed as i64).to_le_bytes()]) {
        to.copy_from_slice(&from);
    }
    r
}

impl Fresh {
    fn path() -> PathBuf {
        glib::user_cache_dir().join("nepantla-fresh")
    }

    fn load() -> Fresh {
        let mut f = Fresh { terms: HashMap::new(), file: None, written: MAX_FRESH };
        let Ok(all) = fs::read(Fresh::path()) else { return f };
        for r in all.chunks_exact(RECORD) {
            let part = |i: usize| r[i * 8..][..8].try_into().unwrap_or_default();
            let life = i64::from_le_bytes(part(2));
            f.terms.insert(u64::from_le_bytes(part(0)), Term { until: i64::from_le_bytes(part(1)), life: life >> 1, fixed: life & 1 != 0 });
        }
        f.shrink();
        f
    }

    fn shrink(&mut self) {
        if self.terms.len() > MAX_FRESH / 2 {
            let mut all: Vec<(u64, Term)> = self.terms.drain().collect();
            all.sort_unstable_by_key(|(_, term)| std::cmp::Reverse(term.until));
            self.terms.extend(all.into_iter().take(MAX_FRESH / 2));
        }
        let whole: Vec<u8> = self.terms.iter().flat_map(|(key, term)| record(*key, *term)).collect();
        let (path, made) = (Fresh::path(), Fresh::path().with_extension("new"));
        let kept = fs::create_dir_all(glib::user_cache_dir()).and_then(|()| fs::write(&made, whole)).and_then(|()| fs::rename(&made, &path));
        self.file = kept.and_then(|()| File::options().append(true).open(&path)).inspect_err(|e| log!("service workers: freshness not kept: {e}")).ok();
        self.written = self.terms.len();
    }

    fn note(&mut self, key: u64, term: Term) {
        let old = self.terms.get(&key).copied().unwrap_or_default();
        if old == term {
            return;
        }
        self.terms.insert(key, term);
        if let Some(Err(e)) = self.file.as_mut().map(|f| f.write_all(&record(key, term))) {
            log!("service workers: freshness not kept: {e}");
            self.file = None;
        }
        self.written += 1;
        if self.written > MAX_FRESH {
            self.shrink();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn keep<T>(list: &Mutex<VecDeque<T>>, one: T, most: usize) {
    let mut list = lock(list);
    if list.len() >= most {
        list.pop_front();
    }
    list.push_back(one);
}

fn plain() -> glib::UriFlags {
    glib::UriFlags::ENCODED | glib::UriFlags::PARSE_RELAXED | glib::UriFlags::SCHEME_NORMALIZE
}

fn root(uri: &str) -> &str {
    let from = uri.find("://").map_or(0, |i| i + 3);
    uri[from..].find('/').map_or(uri, |i| &uri[..=from + i])
}

pub fn wanted() -> bool {
    WANTED.load(Ordering::SeqCst)
}

pub fn possible(url: &str) -> bool {
    rules::Target::new(url).is_some_and(|t| t.secure || t.local)
}

pub fn registering() -> bool {
    !REGISTERING.swap(true, Ordering::SeqCst)
}

fn registered() -> bool {
    let within = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    REGISTERING.load(Ordering::SeqCst) || within(HOME.join("serviceworkers/Scripts")).any(|version| within(version).next().is_some())
}

pub fn shut(blocked: bool) -> bool {
    blocked && !net::intercepts() && registered()
}

pub fn follow() -> bool {
    let asks = |s: &Rc<View>| s.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_WORKERS != 0);
    let wants = views().iter().any(asks);
    if WANTED.swap(wants, Ordering::SeqCst) != wants {
        log!("service workers: the app {} their requests", if wants { "wants" } else { "no longer wants" });
    }
    wants
}

pub struct Turn;

impl Turn {
    pub fn begin() -> Turn {
        TURNING.fetch_add(1, Ordering::SeqCst);
        Turn
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        TURNING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn turn(running: Vec<Rc<View>>, traffic: impl Fn(&View) -> u32) {
    for s in running {
        let turning = Turn::begin();
        let told = UserMessage::new("nepantla-traffic", Some(&(traffic(&s),).to_variant()));
        s.web.send_message_to_page(&told, gio::Cancellable::NONE, move |_| {
            glib::timeout_add_local_once(LATE, move || drop(turning));
        });
    }
}

pub fn without_shared(settings: &webkit6::Settings) {
    let features = webkit6::Settings::all_features();
    let shared = features.and_then(|l| (0..l.length()).filter_map(|i| l.get(i)).find(|f| f.identifier().is_some_and(|n| n == "SharedWorker")));
    if let Some(f) = shared {
        settings.set_feature_enabled(&f, false);
    }
}

fn learn(url: &str) {
    if !known(url) {
        keep(&SCRIPTS, url.to_owned(), MAX_KNOWN);
    }
}

fn known(url: &str) -> bool {
    lock(&SCRIPTS).iter().any(|u| u == url)
}

fn neighbour(referrer: &str) -> bool {
    lock(&SCRIPTS).iter().any(|u| root(u) == referrer)
}

fn imported(head: &Head, url: &str) -> Source {
    let ours = known(url) || head.get("Referer").map_or_else(|| !lock(&SCRIPTS).is_empty(), |r| known(r) || neighbour(r));
    if ours {
        learn(url);
        return Source::Worker;
    }
    Source::Replay
}

fn unnamed(head: &Head, url: &str) -> Source {
    let accept = head.get("Accept").unwrap_or_default();
    if head.get("Service-Worker") == Some("script") {
        learn(url);
        return Source::Worker;
    }
    if saved(url) {
        return Source::Nobody;
    }
    let within = head.get("Referer").is_none_or(possible) && registered();
    match accept.split([',', ';']).next().unwrap_or_default().trim() {
        "text/html" if !within || head.get("Upgrade-Insecure-Requests").is_some() => Source::Nobody,
        "text/css" if !within => Source::Replay,
        a if !within && a.starts_with("image/") => Source::Replay,
        _ => Source::Worker,
    }
}

pub fn source(head: &Head, method: &str, url: &str, upgrade: bool) -> Source {
    if head.purpose() == Some(SCRIPT) {
        learn(url);
        return Source::Worker;
    }
    if upgrade || TURNING.load(Ordering::SeqCst) > 0 {
        return Source::Nobody;
    }
    if method == "OPTIONS" && head.get("Access-Control-Request-Method").is_some() {
        return if ticket(head, url) || !registered() { Source::Preflight } else { Source::Worker };
    }
    let source = match head.purpose() {
        None => unnamed(head, url),
        Some("empty") => Source::Worker,
        Some("script") => imported(head, url),
        Some("style" | "image" | "font") => Source::Replay,
        Some(_) => Source::Nobody,
    };
    if source == Source::Replay && !(wanted() && CONDITIONS.iter().any(|c| head.get(c).is_some())) { Source::Nobody } else { source }
}

fn signing() -> std::io::Result<String> {
    let path = HOME.join("nepantla-sign");
    if let Some(known) = fs::read_to_string(&path).ok().filter(|k| k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Ok(known);
    }
    let mut raw = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut raw)?;
    let made: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    fs::create_dir_all(&*HOME)?;
    OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?.write_all(made.as_bytes())?;
    Ok(made)
}

pub fn key() -> String {
    SIGNING.clone()
}

fn sign(agent: &str) -> Option<(&str, &str)> {
    let at = agent.len().checked_sub(SIGN).filter(|at| agent.is_char_boundary(*at) && agent[*at..].starts_with(MARK));
    let whole = (agent.len() + 1 == SIGN && agent.starts_with(&MARK[1..])).then_some("");
    let bare = at.map(|at| &agent[..at]).or(whole)?;
    let sign = agent.get(agent.len() - DIGITS - 1..)?;
    let digits = sign[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (digits && sign.starts_with(['f', 'p', 'q'])).then_some((bare, sign))
}

fn signed(head: &Head) -> bool {
    head.get("User-Agent").and_then(sign).is_some()
}

fn place(url: &str) -> Vec<u8> {
    let place = url.split_once("://").map_or(url, |(_, place)| place);
    let place = place.split('#').next().unwrap_or(place);
    let host = |p: &str| p.find(['/', '?']).unwrap_or(p.len());
    let place = place[..host(place)].rfind('@').map_or(place, |i| &place[i + 1..]);
    let (host, bytes) = (host(place), place.as_bytes());
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let digits = bytes.get(i + 1..i + 3).filter(|d| bytes[i] == b'%' && d.iter().all(u8::is_ascii_hexdigit));
        let coded = digits.and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 16).ok());
        out.push(coded.unwrap_or(if i < host { bytes[i].to_ascii_lowercase() } else { bytes[i] }));
        i += if coded.is_some() { 3 } else { 1 };
    }
    out
}

fn made(kind: &str, place: &[u8]) -> String {
    let whole = [format!("{}\n{kind}", *SIGNING).as_bytes(), place, format!("\n{}", *SIGNING).as_bytes()].concat();
    let sum = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &whole);
    format!("{kind}{}", &sum.unwrap_or_default().as_str().get(..DIGITS).unwrap_or_default())
}

fn given(head: &Head) -> Option<&str> {
    head.get("User-Agent").and_then(sign).map(|(_, sign)| sign)
}

fn ticket(head: &Head, url: &str) -> bool {
    given(head).is_some_and(|sign| made(&sign[..1], &place(url)) == sign || owner(sign, &place(url)).is_some())
}

fn common(head: &Head) -> bool {
    let named = head.words("Access-Control-Request-Headers").all(|n| COMMON.contains(&n.to_ascii_lowercase().as_str()));
    named && matches!(head.get("Access-Control-Request-Method"), Some("GET" | "HEAD"))
}

fn with_page(place: &[u8], page: u64) -> Vec<u8> {
    [place, format!("\n{page}").as_bytes()].concat()
}

fn owner(sign: &str, place: &[u8]) -> Option<u64> {
    if !sign.starts_with('q') {
        return None;
    }
    let told = lock(&ANNOUNCED).iter().find(|a| a.shared && a.sign == sign && a.place == place).map(|a| a.page);
    told.or_else(|| supply::pages().into_iter().find(|page| made("q", &with_page(place, *page)) == sign))
}

pub fn announced(url: &str, page: u64, flags: u32) -> bool {
    let (place, now) = (place(url), Instant::now());
    let mut all = lock(&ANNOUNCED);
    all.retain(|a| a.until > now);
    let shared = all.iter().any(|a| a.page != page && a.place == place);
    let sign = if shared { made("q", &with_page(&place, page)) } else { made("p", &place) };
    if all.len() >= MAX_ANNOUNCED {
        all.pop_front();
    }
    all.push_back(Announced { place, sign, page, flags, until: now + SAVE_TIME, used: false, shared });
    shared
}

pub fn asker(head: &Head, url: &str) -> Option<(Who, u32)> {
    let here = common(head) || ticket(head, url) || !registered();
    let sign = given(head);
    let (page, flags) = {
        let (mut all, place, now) = (lock(&ANNOUNCED), place(url), Instant::now());
        all.retain(|a| a.until > now);
        let own = |a: &Announced| Some(a.sign.as_str()) == sign;
        let last = |used: bool| all.iter().rposition(|a| here && !a.shared && a.used == used && a.place == place);
        let at = all.iter().rposition(|a| a.shared && own(a) && a.place == place).or_else(|| last(false)).or_else(|| last(true));
        let at = at.or_else(|| all.iter().rposition(|a| a.flags != 0 && own(a)));
        if let Some(at) = at {
            let one = &mut all[at];
            (one.used, one.until) = (true, now + AGAIN_TIME);
            (one.page, one.flags)
        } else {
            drop(all);
            let page = owner(sign?, &place)?;
            (page, if supply::offline(page) { supply::NO_NETWORK } else { 0 })
        }
    };
    let who = if supply::retired(page) { None } else { supply::page(page) };
    Some((who.unwrap_or_default(), flags))
}

pub fn came(head: &Head, url: &str, page: u64) {
    let mut all = lock(&ANNOUNCED);
    if all.is_empty() || head.purpose().is_some_and(a_part) {
        return;
    }
    let place = place(url);
    let mine = |a: &Announced| a.page == page && a.place == place;
    if let Some(i) = all.iter().position(|a| a.used && mine(a)).or_else(|| all.iter().rposition(mine)) {
        all.remove(i);
    }
}

pub fn agent(signed: &str) -> &str {
    let mut agent = signed;
    while let Some((bare, _)) = sign(agent) {
        agent = bare;
    }
    agent
}

pub fn unsigned(line: &[u8]) -> Option<Vec<u8>> {
    let whole = std::str::from_utf8(line.strip_suffix(b"\r\n")?).ok()?;
    let value = whole.get(..11).filter(|n| n.eq_ignore_ascii_case("user-agent:")).and(whole.get(11..))?;
    let bare = agent(value);
    (bare.len() < value.len()).then(|| format!("{}{bare}\r\n", &whole[..11]).into_bytes())
}

pub fn saves(url: &str) {
    keep(&SAVES, (place(url), Instant::now()), MAX_KNOWN);
}

fn saved(url: &str) -> bool {
    let mut saves = lock(&SAVES);
    saves.retain(|(_, since)| since.elapsed() < SAVE_TIME);
    let place = place(url);
    let found = saves.iter().position(|(p, _)| *p == place);
    found.and_then(|i| saves.remove(i)).is_some()
}

fn hop(url: &str, method: &str) -> bool {
    let mut hops = lock(&HOPS);
    hops.retain(|(_, since)| since.elapsed() < HOP_TIME);
    let place = place(url);
    let found = hops.iter().position(|(p, _)| *p == place);
    if let Some(i) = found.filter(|_| method != "OPTIONS") {
        hops.remove(i);
    }
    found.is_some()
}

fn redirect(status: u32) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn next(url: &str, status: u32, location: Option<&str>) -> Option<String> {
    let to = glib::Uri::resolve_relative(Some(url), location.filter(|_| redirect(status))?, plain());
    let to = to.and_then(|u| glib::Uri::parse(&u, plain())).ok()?;
    Some(to.to_string_partial(glib::UriHideFlags::FRAGMENT).to_string())
}

pub fn sent_on(url: &str, asked: &Head, status: u32, location: Option<&str>) {
    let copied = asked.get("Accept").is_some_and(|a| a.starts_with("text/html")) && !asked.has("Sec-Fetch-Mode", "cors");
    let page = copied || asked.has("Sec-Fetch-Mode", "navigate");
    if let Some(to) = next(url, status, location).filter(|_| !page) {
        keep(&HOPS, (place(&to), Instant::now()), MAX_KNOWN);
    }
}

pub fn turns(url: &str, who: &Who, flags: u32, status: u32, location: Option<&str>) {
    if let Some(to) = next(url, status, location) {
        keep(&TURNS, (place(&to), Instant::now(), who.clone(), flags), MAX_KNOWN);
    }
}

pub fn turned(url: &str) -> Option<(Who, u32)> {
    let mut turns = lock(&TURNS);
    turns.retain(|(_, since, ..)| since.elapsed() < TURN_TIME);
    let place = place(url);
    let i = turns.iter().position(|(p, ..)| *p == place)?;
    turns.remove(i).map(|(_, _, who, flags)| (who, flags))
}

pub fn passed_on(url: &str, status: u32, location: Option<&str>) {
    if let Some(to) = next(url, status, location) {
        saves(&to);
    }
}

pub fn conditional(head: &Head) -> bool {
    CONDITIONS.iter().any(|c| head.get(c).is_some()) && !head.has("Cache-Control", "no-cache")
}

pub fn ask(url: &str, method: &str, headers: Vec<(String, String)>, watch: RawFd) -> Answer {
    let who = Who { key: KEY.to_owned(), ..Who::default() };
    let kind = if hop(url, method) { ONLY_SETTINGS } else { 0 };
    let answer = match supply::question(&who, url, method, &headers, kind, Some(watch)) {
        Err(supply::TOO_LONG) => supply::question(&who, root(url), method, &[], ONLY_SETTINGS, Some(watch)),
        a => a,
    };
    match answer {
        Ok(g) => Answer::Given(g),
        Err(ONLY_CACHE) => Answer::Settings(Mode::OnlyCache),
        Err(CACHE_FIRST) => Answer::Settings(Mode::CacheFirst),
        Err(NO_CACHE) => Answer::Settings(Mode::NoCache),
        Err(supply::NOTHING | net::NOT_MINE) => Answer::Settings(Mode::Usual),
        Err(_) => Answer::Failed,
    }
}

impl Mode {
    pub fn kept(self, head: &Head) -> Option<&'static [u8]> {
        let copy = conditional(head) && !head.has("Pragma", "no-cache");
        (matches!(self, Mode::OnlyCache | Mode::CacheFirst) && copy).then_some(UNCHANGED)
    }

    pub fn out(self, head: &Head, dropped: Option<&'static str>) -> Vec<u8> {
        let ours = [("if-none-match", &CONDITIONS[..]), ("if-match", &["if-match"]), ("if-range", &["if-range", "range"])];
        let ours = ours.into_iter().filter(|(n, _)| head.get(n).is_some_and(|t| t.split(',').all(|e| e.contains(&OWN_TAG[2..])))).flat_map(|(_, d)| d).copied().chain(dropped);
        match self {
            Mode::NoCache => head.with(&ours.chain(ASKED_AGAIN).collect::<Vec<_>>(), BYPASS),
            _ => head.with(&ours.collect::<Vec<_>>(), ""),
        }
    }
}

fn since(head: &Head, name: &str) -> Option<i64> {
    soup::date_time_new_from_http_string(head.get(name)?).map(|d| d.to_unix())
}

fn first_part(s: &str) -> &str {
    s.split(['(', ')', '<', '>', '@', ',', ';', ':', '\\', '"', '/', '[', ']', '?', '=', '{', '}']).next().unwrap_or_default()
}

impl Rules {
    fn new(answer: &Head) -> Rules {
        let mut r = Rules { no_cache: answer.get("Pragma").is_some_and(|p| p.to_ascii_lowercase().contains("no-cache")), ..Rules::default() };
        for word in answer.words("Cache-Control") {
            let word: String = word.chars().filter(|c| !c.is_ascii_control() && *c != ' ').collect();
            let (name, value) = word.split_once('=').unwrap_or((&word, ""));
            let value = first_part(value.strip_prefix('"').unwrap_or(value));
            match first_part(name).to_ascii_lowercase().as_str() {
                "no-cache" => r.no_cache |= value.is_empty(),
                "no-store" => r.no_store = true,
                "immutable" => r.fixed = true,
                "max-age" => r.life = r.life.or(value.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| n as i64)),
                _ => {}
            }
        }
        r
    }

    fn lifetime(&self, answer: &Head) -> Option<i64> {
        let date = since(answer, "Date").unwrap_or_else(now);
        let whole = match self.life {
            _ if self.no_cache => 0,
            Some(n) => n,
            None if answer.get("Expires").is_some_and(|e| e.contains("9999 ")) => MAX_LIFE,
            None if answer.get("Expires").is_some() => since(answer, "Expires").map_or(0, |e| e - date),
            None if answer.get("Cache-Control").is_none() && answer.status() == 304 => return None,
            None => since(answer, "Last-Modified").map_or(0, |m| (date - m) / 10),
        };
        Some(whole.clamp(0, MAX_LIFE))
    }
}

fn aged(answer: &Head, life: i64) -> i64 {
    let told = answer.get("Age").and_then(|a| a.parse::<i64>().ok()).unwrap_or(0);
    since(answer, "Date").map_or(0, |d| now() - d).max(told).clamp(0, life)
}

pub fn forget() {
    let mut fresh = lock(&FRESH);
    if !fresh.terms.is_empty() {
        fresh.terms.clear();
        fresh.shrink();
    }
}

fn named(url: &str, asked: &Head, tag: &str) -> u64 {
    sum(&[url, tag, asked.get("Range").unwrap_or_default()])
}

fn varied(url: &str, asked: &Head, answer: &Head) -> u64 {
    let varies = answer.words("Vary").flat_map(|n| [n, asked.get(n).unwrap_or_default()]);
    sum(&[url, "", asked.get("Range").unwrap_or_default()].into_iter().chain(varies).collect::<Vec<_>>())
}

pub fn unchanged(url: &str, head: &Head) -> Option<Vec<u8>> {
    let tag = CONDITIONS.iter().find_map(|c| head.get(c)).filter(|_| conditional(head) && !head.has("Pragma", "no-cache"))?;
    let purpose = head.purpose().filter(|p| *p != SCRIPT)?;
    let term = lock(&FRESH).terms.get(&named(url, head, tag)).copied()?;
    let left = term.until - now();
    let part = term.fixed && a_part(purpose);
    let asks = head.get("Cache-Control").is_some_and(|c| !part || c != "max-age=0");
    let age = match wanted() {
        true => if signed(head) { String::new() } else { ANCIENT.to_owned() },
        false => format!("Age: {}\r\n", (term.life - left).max(0)),
    };
    (left > 0 && !asks).then(|| format!("HTTP/1.1 304 Not Modified\r\n{age}\r\n").into_bytes())
}

fn a_part(purpose: &str) -> bool {
    matches!(purpose, "script" | "style" | "image" | "font")
}

pub fn stored(url: &str, method: &str, worker: bool, asked: &Head, answer: &Head) -> Option<Kept> {
    let (status, again) = (answer.status(), answer.status() == 304);
    if method != "GET" {
        if wanted() && !matches!(method, "HEAD" | "OPTIONS") {
            lock(&FRESH).note(sum(&[url, "", ""]), Term::default());
        }
        return None;
    }
    let before = CONDITIONS.iter().find_map(|c| asked.get(c));
    if status < 200 || (again && before.is_none()) {
        return None;
    }
    let rules = Rules::new(answer);
    let known = before.filter(|_| again).or_else(|| ["ETag", "Last-Modified"].iter().find_map(|n| answer.get(n)));
    let given = rules.lifetime(answer);
    let mut fresh = lock(&FRESH);
    if !wanted() || rules.no_store || answer.has("Vary", "*") {
        let key = known.map(|t| named(url, asked, t)).filter(|k| fresh.terms.contains_key(k));
        if let (Some(key), Some(life)) = (key, given) {
            let (life, age) = if wanted() || rules.no_store { (0, 0) } else { (life, aged(answer, life)) };
            fresh.note(key, if life > age { Term { until: now() + life - age, life, fixed: false } } else { Term::default() });
        }
        let old = !wanted() && again && answer.get("Age").is_none() && !fresh.terms.is_empty();
        return old.then(|| Kept { raw: answer.with(&[], RECENT), ..Kept::default() });
    }
    let direct = asked.has("Cache-Control", "no-cache") || asked.has("Pragma", "no-cache");
    let bare = before.is_none() && !direct && asked.get("Cache-Control").is_none();
    let when = given.filter(|life| *life > 0).map(|_| glib::real_time().to_string()).unwrap_or_default();
    let tag = known.map_or_else(|| format!("{OWN_TAG}{:016x}\"", sum(&[url, answer.get("Content-Length").unwrap_or_default(), &when])), str::to_owned);
    let (key, place) = (named(url, asked, &tag), varied(url, asked, answer));
    let copied = fresh.terms.get(&place).filter(|t| bare && t.until > now()).map(|t| t.until - t.life);
    if !worker && signed(asked) && asked.purpose().is_some_and(a_part) && (redirect(status) || copied.is_some_and(|since| now() - since >= SETTLED)) {
        return Some(Kept { raw: answer.with(&[], PAGE_ONLY), ..Kept::default() });
    }
    let life = given.unwrap_or_else(|| fresh.terms.get(&key).map_or(0, |t| t.life));
    let age = aged(answer, life);
    let fixed = url.starts_with("https:") && rules.fixed;
    let until = now() + life - age;
    let kept = life > age;
    fresh.note(key, if kept { Term { until, life, fixed } } else { Term::default() });
    let made = known.is_none() && (worker || life > 0);
    let line = if made { format!("{ANCIENT}ETag: {tag}\r\n") } else { ANCIENT.to_owned() };
    Some(Kept { raw: answer.with(&["age"], &line), tag: key, place: (copied.is_none() && !direct).then_some((place, if kept { until } else { 0 })) })
}

pub fn delivered(kept: Option<Kept>, whole: bool) {
    let Some(k) = kept else { return };
    let mut fresh = lock(&FRESH);
    match k.place {
        _ if !whole => fresh.note(k.tag, Term::default()),
        Some((place, until)) => fresh.note(place, Term { until, life: (until - now()).max(0), fixed: false }),
        None => {}
    }
}
