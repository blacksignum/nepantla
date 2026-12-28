// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{RecvError, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nepantla_link::{Answer, Order, check};
use gtk::gio;
use gtk::glib;
use webkit6::soup;
use webkit6::soup::prelude::*;
use webkit6::{CookieAcceptPolicy, CookieManager, CookiePersistentStorage, NetworkSession, WebsiteDataManager, WebsiteDataTypes};

use crate::rules::{Canonical, Expiry, Line, Target, base_domain, domain_match, on_path};
use crate::{coded, filters, news};

const SET: u32 = 1;
const GET: u32 = 2;
const REMOVE_SESSION: u32 = 3;
const REMOVE_ALL: u32 = 4;
const HAS: u32 = 5;
const FLUSH: u32 = 6;
const POLICY: u32 = 7;
const REMOVE_STORAGE: u32 = 8;
const SET_LENIENT: u32 = 1;
const SET_MODERN: u32 = 2;
const HEAD: usize = 12;
const MAX_REQUEST: usize = 2 * 1024 * 1024;
const MAX_LINKS: usize = 16;
const END_TIME: Duration = Duration::from_secs(6);
const SESSION: &str = "session-cookies";
const ASIDE: &str = "unread-cookies";
const SAVE_DELAY: Duration = Duration::from_millis(500);
const SAVE_AGAIN: Duration = Duration::from_secs(10);
const FILES: &str = "FileSystem";
const LOOK_AGAIN: Duration = Duration::from_millis(20);
const PF_EXITING: u32 = 4;
const REVIVE_TRIES: u32 = 100;
const FIND_TRIES: u32 = 3;
const REVIVE_STEP: Duration = Duration::from_millis(10);
const READ_TRIES: u32 = REVIVE_TRIES / 2;
const PATIENCE_S: u32 = 20;
const LAST_PATIENCE_S: u32 = 3;
const KILL_MS: i32 = 1000;
const SLOW: Duration = Duration::from_secs(2);
const STAGES: [&str; 4] = ["idle", "coming back", "network process", "trying again"];

static STAGE: AtomicU8 = AtomicU8::new(0);

struct Request {
    op: u32,
    data: Vec<u8>,
    /// A removal has already seen cookies, in this attempt or in one before.
    found: Cell<bool>,
    reply: SyncSender<(u32, String)>,
}

#[derive(Clone)]
struct Jar {
    pages: CookieManager,
    data: Option<WebsiteDataManager>,
    dir: PathBuf,
    off: Option<soup::CookieJar>,
}

struct Stored {
    raw: soup::Cookie,
    name: String,
    value: String,
    domain: String,
    path: String,
    expires: Option<i64>,
    secure: bool,
    http_only: bool,
    same_site: soup::SameSitePolicy,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Request>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static TRIES: Cell<u32> = const { Cell::new(0) };
    static SAVING: Cell<bool> = const { Cell::new(false) };
    static ACCEPTED: Cell<bool> = const { Cell::new(true) };
    static THIRD: Cell<bool> = const { Cell::new(false) };
    static LOOKING: Cell<bool> = const { Cell::new(false) };
    static UNSEEN: Cell<bool> = const { Cell::new(false) };
    static JAR: RefCell<Option<Jar>> = const { RefCell::new(None) };
    static NETWORK: RefCell<Option<(i32, OwnedFd)>> = const { RefCell::new(None) };
    static PATIENCE: Cell<u32> = const { Cell::new(PATIENCE_S) };
    static SILENT: Cell<bool> = const { Cell::new(false) };
    /// WebKit has the session cookies of the copy on disk.
    static RESTORED: Cell<bool> = const { Cell::new(false) };
    static UNREAD: Cell<u32> = const { Cell::new(0) };
    /// The jar in use is the one that `ACCEPTED` asks for.
    static SWITCHED: Cell<bool> = const { Cell::new(true) };
}

struct Links {
    open: Vec<(u64, UnixStream)>,
    next: u64,
    last: Instant,
    broker: Option<OwnedFd>,
}

struct Save {
    dir: PathBuf,
    /// `None` when WebKit did not list the cookies.
    text: Option<String>,
}

struct Disk {
    next: Option<Save>,
    asked: u64,
    done: u64,
    writing: bool,
    over: bool,
    stale: u64,
    failed: bool,
    again: bool,
    /// WebKit did not get the cookies of the copy put aside.
    unread: bool,
}

static DISK: Mutex<Disk> = Mutex::new(Disk { next: None, asked: 0, done: 0, writing: false, over: false, stale: 0, failed: false, again: false, unread: false });
static WROTE: Condvar = Condvar::new();
static LINKS: LazyLock<Mutex<Links>> = LazyLock::new(|| Mutex::new(Links { open: Vec::new(), next: 0, last: Instant::now(), broker: None }));

fn links() -> MutexGuard<'static, Links> {
    LINKS.lock().unwrap_or_else(|e| e.into_inner())
}

impl Links {
    fn tell(&self, id: u32) {
        let Some(broker) = &self.broker else { return };
        if let Err(e) = nepantla_link::send_answer(broker, &Answer { id, open: self.open.len() as u32, idle: self.last.elapsed() }) {
            log!("broker not told: {e}");
        }
    }
}

fn jar() -> Option<Jar> {
    JAR.with(|j| j.borrow().clone())
}

impl Stored {
    fn new(mut raw: soup::Cookie) -> Stored {
        let text = |s: Option<glib::GString>| s.map(|s| s.to_string()).unwrap_or_default();
        Stored {
            name: text(raw.name()),
            value: text(raw.value()),
            domain: text(raw.domain()),
            path: text(raw.path()),
            expires: raw.expires().map(|d| d.to_unix()),
            secure: raw.is_secure(),
            http_only: raw.is_http_only(),
            same_site: raw.same_site_policy(),
            raw,
        }
    }

    fn same(&self, other: &Stored) -> bool {
        self.name == other.name && self.domain == other.domain && self.path == other.path
    }

    fn live(&self) -> bool {
        self.expires.is_none_or(|e| e.saturating_mul(1_000_000) > glib::real_time())
    }

    fn as_line(&self) -> String {
        let escaped = |s: &str| glib::Uri::escape_string(s, None, true).to_string();
        let same = match self.same_site {
            soup::SameSitePolicy::None => 'n',
            soup::SameSitePolicy::Strict => 's',
            _ => 'l',
        };
        let flag = |on: bool| if on { '1' } else { '0' };
        format!(
            "{} {} {} {}{}{same} {}={}\n",
            escaped(&self.domain),
            escaped(&self.path),
            escaped(&self.name),
            flag(self.secure),
            flag(self.http_only),
            self.expires.unwrap_or(0),
            escaped(&self.value)
        )
    }
}

fn from_line(line: &str) -> Option<soup::Cookie> {
    let (head, value) = line.split_once('=')?;
    let fields: Vec<&str> = head.split(' ').collect();
    let [domain, path, name, flags, expires] = fields.as_slice() else { return None };
    let plain = |s: &str| glib::Uri::unescape_string(s, None::<&str>).map(|s| s.to_string());
    let mut c = soup::Cookie::new(&plain(name)?, &plain(value)?, &plain(domain)?, &plain(path)?, -1);
    let flags = flags.as_bytes();
    if flags.len() != 3 {
        return None;
    }
    c.set_secure(flags[0] == b'1');
    c.set_http_only(flags[1] == b'1');
    c.set_same_site_policy(match flags[2] {
        b'n' => soup::SameSitePolicy::None,
        b's' => soup::SameSitePolicy::Strict,
        _ => soup::SameSitePolicy::Lax,
    });
    let expires: i64 = expires.parse().ok()?;
    if expires != 0 {
        c.set_expires(&glib::DateTime::from_unix_utc(expires).ok()?);
    }
    Some(c)
}

/// A damaged line does not take the others with it.
fn from_lines(bytes: &[u8]) -> impl Iterator<Item = soup::Cookie> {
    bytes.split(|b| *b == b'\n').filter_map(|l| from_line(std::str::from_utf8(l).ok()?))
}

/// Returns `None` if WebKit fails to respond. Measures the timeout in one-second intervals so that suspending the sandbox
/// does not consume the entire timeout.
async fn patient<T>(seconds: u32, question: impl Future<Output = Result<T, glib::Error>>) -> Option<T> {
    let mut question = std::pin::pin!(question);
    for _ in 0..seconds {
        if let Ok(given) = glib::future_with_timeout(Duration::from_secs(1), question.as_mut()).await {
            return given.inspect_err(|e| log!("WebKit's answer about cookies or site data: {}", coded(e))).ok();
        }
    }
    SILENT.set(true);
    None
}

/// Also `None` if WebKit's network process has ended: what it was asked is then answered as if there were no cookies.
async fn answer<T>(seconds: u32, question: impl Future<Output = Result<T, glib::Error>>) -> Option<T> {
    patient(seconds, question).await.filter(|_| network_runs())
}

impl Jar {
    /// `None` is no answer, which is not an empty list.
    async fn listed(&self) -> Option<Vec<Stored>> {
        let list = match &self.off {
            Some(j) => j.all_cookies().into_iter().rev().collect(),
            None => answer(PATIENCE.get(), self.pages.all_cookies_future()).await?,
        };
        Some(list.into_iter().map(Stored::new).collect())
    }

    async fn matching(&self, url: &str) -> Option<Vec<Stored>> {
        let list = match (&self.off, glib::Uri::parse(url, glib::UriFlags::ENCODED)) {
            (Some(j), Ok(uri)) => j.cookie_list(&uri, true),
            _ => answer(PATIENCE.get(), self.pages.cookies_future(url)).await?,
        };
        Some(list.into_iter().map(Stored::new).filter(Stored::live).collect())
    }

    async fn add(&self, mut c: soup::Cookie) -> Option<()> {
        match &self.off {
            Some(j) => {
                j.add_cookie(&mut c);
                Some(())
            }
            None => answer(PATIENCE.get(), self.pages.add_cookie_future(&mut c)).await,
        }
    }

    async fn delete(&self, mut list: Vec<Stored>) -> Option<()> {
        if let Some(j) = &self.off {
            for c in &mut list {
                j.delete_cookie(&mut c.raw);
            }
            return Some(());
        }
        let Some(mut last) = list.pop() else { return Some(()) };
        for mut c in list {
            self.pages.delete_cookie(&mut c.raw, gio::Cancellable::NONE, |_| {});
        }
        answer(PATIENCE.get(), self.pages.delete_cookie_future(&mut last.raw)).await
    }

    /// Once confirmed it is not repeated: the copy on disk is made without asking WebKit, and `changed` saves what a page adds.
    async fn remove(&self, session_only: bool, found: &Cell<bool>) -> Option<()> {
        let list: Vec<Stored> = self.listed().await?.into_iter().filter(|c| !session_only || c.expires.is_none()).collect();
        found.set(found.get() || list.iter().any(Stored::live));
        if session_only { self.delete(list).await? } else { self.empty(list).await? }
        let left = if self.off.is_some() { self.state().await.text? } else { String::new() };
        disk().put(Save { dir: self.dir.clone(), text: Some(left) }, true);
        changed();
        Some(())
    }

    async fn empty(&self, list: Vec<Stored>) -> Option<()> {
        let hidden: Vec<soup::Cookie> = list.iter().filter(|c| c.http_only && self.off.is_none()).map(|c| c.raw.clone()).collect();
        self.delete(list).await?;
        for mut c in hidden {
            c.set_http_only(false);
            self.pages.add_cookie(&mut c, gio::Cancellable::NONE, |_| {});
            self.pages.delete_cookie(&mut c, gio::Cancellable::NONE, |_| {});
        }
        if self.off.is_none() && !self.listed().await?.is_empty() {
            self.clear(WebsiteDataTypes::COOKIES).await?;
        }
        Some(())
    }

    async fn clear(&self, types: WebsiteDataTypes) -> Option<bool> {
        let Some(data) = &self.data else { return Some(false) };
        let done = gio::GioFuture::new(data, move |d, stop, end| {
            d.clear(types, glib::TimeSpan::from_seconds(0), Some(stop), move |r| end.resolve(r));
        });
        answer(PATIENCE.get() * 3, done).await.map(|()| true)
    }

    async fn remove_storage(&self) -> Option<bool> {
        let cleared = self.clear(WebsiteDataTypes::LOCAL_STORAGE | WebsiteDataTypes::SESSION_STORAGE | WebsiteDataTypes::INDEXEDDB_DATABASES).await?;
        let sites = home().join("storage");
        let removed = gio::spawn_blocking(move || remove_files(&sites)).await.unwrap_or(Err(io::ErrorKind::Other.into()));
        if let Err(e) = &removed {
            log!("site files not cleared: {e}");
        }
        Some(cleared && removed.is_ok())
    }

    /// Also tells whether to write a new copy: this one was made with cookies turned off, when it has the permanent ones
    /// too, or some cookies came from the one put aside.
    async fn restore(&self) -> Option<(u32, bool)> {
        let copy = read(&self.dir.join(SESSION));
        if copy.is_err() && UNREAD.get() + 1 < READ_TRIES {
            UNREAD.set(UNREAD.get() + 1);
            return None;
        }
        let aside = read(&self.dir.join(ASIDE));
        let (mut back, mut due) = (0, false);
        for mut c in from_lines(copy.as_deref().unwrap_or_default()) {
            due |= c.expires().is_some();
            self.add(c).await?;
            back += 1;
        }
        let older: Vec<Stored> = from_lines(aside.as_deref().unwrap_or_default()).map(Stored::new).collect();
        if !older.is_empty() {
            due = true;
            let now = self.listed().await?;
            for c in older.into_iter().filter(|c| !now.iter().any(|n| n.same(c))) {
                self.add(c.raw).await?;
                back += 1;
            }
        }
        if let Err(e) = &aside {
            log!("cookies put aside not read yet: {e}");
        }
        if let Err(e) = &copy {
            let kept = fs::rename(self.dir.join(SESSION), self.dir.join(ASIDE));
            log!("cookies not read: {e}; put aside: {kept:?}");
        }
        disk().unread = copy.is_err() || aside.is_err();
        UNREAD.set(0);
        Some((back, due))
    }

    async fn state(&self) -> Save {
        let list = if self.off.is_some() || RESTORED.get() { self.listed().await } else { None };
        let kept = |c: &&Stored| self.off.is_some() || c.expires.is_none();
        let text = list.map(|l| l.iter().filter(kept).map(Stored::as_line).collect());
        Save { dir: self.dir.clone(), text }
    }

    async fn save(&self) -> Option<()> {
        let s = self.state().await;
        let known = s.text.is_some();
        disk().put(s, false);
        known.then_some(())
    }

    /// Starts WebKit's network process if there is none, and gives it the session cookies of the copy.
    async fn revive(&self) -> Option<u32> {
        RESTORED.set(false);
        for _ in 0..FIND_TRIES {
            patient(PATIENCE.get(), self.pages.cookies_future("http://localhost/")).await?;
            watch_network();
            if NETWORK.with_borrow(|n| n.is_some()) {
                break;
            }
        }
        if !network_runs() {
            return None;
        }
        self.accept();
        let (mut back, mut due) = (0, false);
        if self.off.is_none() {
            let _ = gio::spawn_blocking(settled).await;
            (back, due) = self.restore().await?;
            if NETWORK.with_borrow(|n| n.is_none()) {
                watch_network();
            }
        }
        RESTORED.set(true);
        if due {
            self.save().await?;
        }
        Some(back)
    }

    fn accept(&self) {
        self.pages.set_accept_policy(match (ACCEPTED.get(), THIRD.get()) {
            (false, _) => CookieAcceptPolicy::Never,
            (true, true) => CookieAcceptPolicy::Always,
            (true, false) => CookieAcceptPolicy::NoThirdParty,
        });
    }

    /// If something cuts it short, the next request starts it again.
    async fn policy(&self) -> Option<()> {
        self.accept();
        let pages = Jar { off: None, ..self.clone() };
        if ACCEPTED.get() {
            if self.off.is_some() {
                for c in self.listed().await? {
                    pages.add(c.raw).await?;
                }
                pages.save().await?;
                JAR.set(Some(pages));
            }
        } else {
            let list = pages.listed().await?;
            if self.off.is_none() {
                let aside = soup::CookieJar::new();
                for c in &list {
                    aside.add_cookie(&mut c.raw.clone());
                }
                let off = Jar { off: Some(aside), ..self.clone() };
                off.save().await?;
                let _ = gio::spawn_blocking(settled).await;
                JAR.set(Some(off));
            }
            if !list.is_empty() {
                pages.empty(list).await?;
            }
        }
        SWITCHED.set(true);
        Some(())
    }

    async fn set(&self, url: &str, line: &str, flags: u32) -> Option<bool> {
        let (Some(t), Some(l)) = (Target::new(url), Line::parse(line)) else { return Some(false) };
        let secure_url = t.secure || (flags & SET_LENIENT != 0 && l.secure && t.scheme == "http");
        if l.secure && !secure_url && !(t.local && t.scheme == "ws") {
            return Some(false);
        }
        let Some(c) = l.canonical(&t, secure_url, flags & SET_MODERN != 0, glib::real_time()) else { return Some(false) };
        if !secure_url && !t.local && self.listed().await?.iter().any(|o| shields(o, &c)) {
            return Some(false);
        }
        if t.host.parse::<std::net::IpAddr>().is_err() && soup::tld_domain_is_public_suffix(&c.domain) {
            log!("cookie refused, public suffix");
            return Some(c.expiry == Expiry::Past);
        }
        let mut raw = soup::Cookie::new(&c.name, &c.value, &c.domain, &c.path, -1);
        let expires = match c.expiry {
            Expiry::Session => None,
            Expiry::At(at) => Some(at),
            Expiry::Past => Some(1),
        };
        if let Some(at) = expires {
            let Ok(at) = glib::DateTime::from_unix_utc(at) else { return Some(false) };
            raw.set_expires(&at);
        }
        raw.set_secure(c.secure);
        raw.set_http_only(c.http_only);
        raw.set_same_site_policy(c.same_site);
        self.add(raw).await.map(|()| true)
    }

    async fn get(&self, url: &str) -> Option<String> {
        let Some(t) = Target::new(url) else { return Some(String::new()) };
        let mut out = String::new();
        for c in self.matching(&t.lookup).await? {
            if !out.is_empty() {
                out.push_str("; ");
            }
            if !c.name.is_empty() {
                out.push_str(&c.name);
                out.push('=');
            }
            out.push_str(&c.value);
        }
        Some(out)
    }
}

pub fn third(accepted: bool) {
    if THIRD.replace(accepted) != accepted
        && let Some(j) = jar()
    {
        j.accept();
    }
}

fn read(copy: &Path) -> io::Result<Vec<u8>> {
    match fs::read(copy) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        bytes => bytes,
    }
}

fn remove_files(sites: &Path) -> io::Result<()> {
    let mut result = Ok(());
    for top in folders(sites, &mut result) {
        for site in folders(&top, &mut result) {
            match fs::remove_dir_all(site.join(FILES)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => result = Err(e),
                _ => {}
            }
        }
    }
    result
}

fn folders(dir: &Path, result: &mut io::Result<()>) -> Vec<PathBuf> {
    let list = match fs::read_dir(dir) {
        Ok(list) => list,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                *result = Err(e);
            }
            return Vec::new();
        }
    };
    let folder = |f: io::Result<fs::DirEntry>| -> io::Result<Option<PathBuf>> {
        let f = f?;
        Ok(f.file_type()?.is_dir().then(|| f.path()))
    };
    list.filter_map(|f| folder(f).unwrap_or_else(|e| {
        *result = Err(e);
        None
    })).collect()
}

fn shields(old: &Stored, new: &Canonical) -> bool {
    let bare = |d: &str| d.strip_prefix('.').unwrap_or(d).to_owned();
    old.secure
        && old.live()
        && old.name == new.name
        && (domain_match(&new.domain, &bare(&old.domain)) || domain_match(&old.domain, &bare(&new.domain)))
        && on_path(&old.path, &new.path)
}

impl Save {
    fn write(&self, part: &str) -> io::Result<fs::File> {
        let text = self.text.as_ref().ok_or_else(|| io::Error::other("WebKit did not answer"))?;
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(self.dir.join(part))?;
        f.write_all(text.as_bytes())?;
        Ok(f)
    }

    fn keep(&self, part: &str) -> io::Result<()> {
        fs::rename(self.dir.join(part), self.dir.join(SESSION))
    }

    fn forget(&self, copy: &str) -> io::Result<()> {
        match fs::remove_file(self.dir.join(copy)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

impl Disk {
    /// Without a list from WebKit, one that waits to be written stays, except after a removal.
    fn put(&mut self, s: Save, removed: bool) {
        if s.text.is_some() || removed || self.next.is_none() {
            self.next = Some(s);
        }
        self.asked += 1;
        if removed {
            self.stale = self.asked;
        }
        if !std::mem::replace(&mut self.writing, true) {
            std::thread::spawn(write_all);
        }
    }

    /// Old copies that still have removed cookies must not be read again, even when the new one cannot be written.
    fn wrote(&mut self, s: &Save, n: u64, result: io::Result<()>) {
        let removed = (1..=n).contains(&self.stale);
        let aside = if removed || result.is_ok() && !self.unread { s.forget(ASIDE) } else { Ok(()) };
        let error = result.as_ref().err().or(aside.as_ref().err());
        if let Some(e) = error.filter(|_| !self.failed) {
            log!("cookies not saved, trying again: {e}");
        }
        let failed = error.is_some();
        let kept = if removed && result.is_err() { s.forget(SESSION) } else { result };
        if kept.and(aside).is_ok() && n >= self.stale {
            self.stale = 0;
        }
        self.failed = failed;
        if failed && !std::mem::replace(&mut self.again, true) {
            glib::timeout_add_once(SAVE_AGAIN, || {
                disk().again = false;
                flush();
            });
        }
    }
}

fn disk() -> MutexGuard<'static, Disk> {
    DISK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write_all() {
    let mut d = disk();
    while let Some(s) = d.next.take() {
        let n = d.asked;
        drop(d);
        let written = s.write("part").and_then(|f| f.sync_data());
        d = disk();
        if d.over {
            let _ = fs::remove_file(s.dir.join("part"));
        } else {
            d.wrote(&s, n, written.and_then(|()| s.keep("part")));
        }
        d.done = n;
        WROTE.notify_all();
    }
    d.writing = false;
}

fn settled() {
    let d = disk();
    let n = d.asked;
    drop(WROTE.wait_while(d, |d| d.done < n && !d.over));
}

fn changed() {
    if !SAVING.replace(true) {
        glib::timeout_add_local_once(SAVE_DELAY, || {
            SAVING.set(false);
            flush();
        });
    }
}

fn owner(c: &mut soup::Cookie) -> Option<String> {
    let domain = c.domain().filter(|_| c.same_site_policy() == soup::SameSitePolicy::None)?;
    let host = domain.trim_matches('.').to_ascii_lowercase();
    Some(base_domain(&host).unwrap_or(host))
}

fn look() {
    UNSEEN.set(true);
    if LOOKING.replace(true) {
        return;
    }
    glib::MainContext::default().spawn_local(async {
        while UNSEEN.take() {
            let Some(j) = jar() else { break };
            match glib::future_with_timeout(Duration::from_secs(1), j.pages.all_cookies_future()).await {
                Ok(Ok(mut list)) if network_runs() => filters::owners(Some(list.iter_mut().filter_map(owner).collect())),
                _ => filters::owners(None),
            }
            glib::timeout_future(LOOK_AGAIN).await;
        }
        LOOKING.set(false);
    });
}

fn flush() {
    push(Request { op: FLUSH, data: Vec::new(), found: Cell::new(false), reply: sync_channel(1).0 });
}

fn ended(process: &OwnedFd, wait_ms: i32) -> bool {
    let mut p = libc::pollfd { fd: process.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    unsafe { libc::poll(&mut p, 1, wait_ms) > 0 }
}

fn network_runs() -> bool {
    NETWORK.with_borrow(|n| n.as_ref().is_none_or(|(pid, p)| !ended(p, 0) && !exiting(*pid)))
}

fn exiting(pid: i32) -> bool {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let fields: Vec<&str> = stat.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let flags = fields.get(6).and_then(|f| f.parse::<u32>().ok());
    matches!(fields.first(), None | Some(&"Z" | &"X")) || flags.is_none_or(|f| f & PF_EXITING != 0)
}

/// The one that takes its place starts with the copy on disk.
fn stop_network() {
    watch_network();
    NETWORK.with_borrow(|n| {
        let Some((_, process)) = n else {
            log!("WebKit's network process not answering, and not found");
            return;
        };
        let sent = check(unsafe { libc::syscall(libc::SYS_pidfd_send_signal, process.as_raw_fd(), libc::SIGKILL, std::ptr::null::<libc::siginfo_t>(), 0) } as i32);
        match sent {
            _ if ended(process, KILL_MS) => log!("WebKit's network process not answering, ended"),
            Ok(_) => log!("WebKit's network process not answering, killed but not ended yet"),
            Err(e) => log!("WebKit's network process not answering, and not killed: {e}"),
        }
    });
}

fn network_process() -> Option<(i32, OwnedFd)> {
    let children = |t: fs::DirEntry| fs::read_to_string(t.path().join("children")).unwrap_or_default();
    let all: String = fs::read_dir("/proc/self/task").ok()?.flatten().map(children).collect();
    let open = |pid: i32| {
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32;
        (fd >= 0).then(|| (pid, unsafe { OwnedFd::from_raw_fd(fd) }))
    };
    let named = |p: &i32| fs::read_to_string(format!("/proc/{p}/comm")).is_ok_and(|c| c.starts_with("WebKitNetwork"));
    all.split_whitespace().filter_map(|p| p.parse().ok()).filter(named).filter_map(open).find(|(pid, fd)| !ended(fd, 0) && !exiting(*pid))
}

fn watch_network() {
    if NETWORK.with_borrow(|n| n.is_some()) && network_runs() {
        return;
    }
    let Some(process) = network_process() else { return };
    if let Ok(own) = process.1.try_clone() {
        std::thread::spawn(move || {
            while !ended(&own, -1) {}
            glib::idle_add_once(flush);
        });
    }
    NETWORK.set(Some(process));
}

async fn run(r: &Request) -> Option<(u32, String)> {
    let answer = perform(r).await;
    if SILENT.take() {
        TRIES.set(TRIES.get() + REVIVE_TRIES / 2);
        stop_network();
        return None;
    }
    answer
}

async fn ready(j: &Jar) -> Option<()> {
    if !network_runs() || !RESTORED.get() {
        STAGE.store(1, Ordering::Relaxed);
        let back = j.revive().await?;
        log!("WebKit's network process is back, {back} session cookies restored");
    }
    if !SWITCHED.get() {
        j.policy().await?;
    }
    Some(())
}

async fn perform(r: &Request) -> Option<(u32, String)> {
    let Some(j) = jar() else { return Some((0, String::new())) };
    ready(&j).await?;
    STAGE.store(2, Ordering::Relaxed);
    let Some(j) = jar() else { return Some((0, String::new())) };
    let d = &r.data;
    let word = |i: usize| d.get(i..i + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    let result = match r.op {
        SET => {
            let split = word(4) as usize;
            let Some((url, line)) = d.get(8..).and_then(|d| d.split_at_checked(split)) else { return Some((0, String::new())) };
            let (url, line) = (String::from_utf8_lossy(url), String::from_utf8_lossy(line));
            let stored = j.set(&url, &line, word(0)).await?;
            changed();
            stored
        }
        GET => return Some((1, j.get(&String::from_utf8_lossy(d)).await?)),
        REMOVE_SESSION | REMOVE_ALL => {
            j.remove(r.op == REMOVE_SESSION, &r.found).await?;
            r.found.get()
        }
        HAS => j.listed().await?.iter().any(Stored::live),
        FLUSH => {
            j.save().await?;
            true
        }
        POLICY => {
            ACCEPTED.set(word(0) != 0);
            SWITCHED.set(false);
            j.policy().await?;
            true
        }
        REMOVE_STORAGE => j.remove_storage().await?,
        _ => false,
    };
    Some((result as u32, String::new()))
}

fn push(r: Request) {
    QUEUE.with_borrow_mut(|q| q.push_back(r));
    if !BUSY.replace(true) {
        work();
    }
}

fn work() {
    glib::MainContext::default().spawn_local(async {
        while let Some(r) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
            let answer = run(&r).await;
            if matches!(r.op, SET | REMOVE_SESSION | REMOVE_ALL | POLICY) {
                news::changed();
            }
            if answer.is_none() && TRIES.get() < REVIVE_TRIES {
                TRIES.set(TRIES.get() + 1);
                QUEUE.with_borrow_mut(|q| q.push_front(r));
                STAGE.store(3, Ordering::Relaxed);
                glib::timeout_add_local_once(REVIVE_STEP, work);
                return;
            }
            if answer.is_none() {
                log!("WebKit's network process did not come back");
                let removed = matches!(r.op, REMOVE_SESSION | REMOVE_ALL);
                let mut d = disk();
                if let Some(j) = jar().filter(|_| removed || d.stale != 0) {
                    d.put(Save { dir: j.dir, text: None }, removed);
                }
            }
            TRIES.set(0);
            let _ = r.reply.send(answer.unwrap_or_default());
        }
        STAGE.store(0, Ordering::Relaxed);
        BUSY.set(false);
    });
}

fn serve(mut s: UnixStream) -> io::Result<()> {
    let mut heard = true;
    loop {
        let mut head = [0u8; HEAD];
        s.read_exact(&mut head)?;
        let word = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap());
        let (size, id, op) = (word(0) as usize, word(4), word(8));
        if size > MAX_REQUEST {
            return Err(io::Error::other("cookie request too long"));
        }
        let mut data = Vec::new();
        Read::by_ref(&mut s).take(size as u64).read_to_end(&mut data)?;
        if data.len() != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let (reply, answer) = sync_channel(1);
        glib::idle_add_once(move || push(Request { op, data, found: Cell::new(false), reply }));
        let asked = Instant::now();
        let given = match answer.recv_timeout(SLOW) {
            Err(RecvTimeoutError::Timeout) => {
                log!("cookie request {op} still waiting, {}", STAGES[STAGE.load(Ordering::Relaxed) as usize]);
                answer.recv().inspect(|_| log!("cookie request {op} answered after {} ms", asked.elapsed().as_millis()))
            }
            given => given.map_err(|_| RecvError),
        };
        let (result, text) = given.map_err(io::Error::other)?;
        if matches!(op, FLUSH | REMOVE_SESSION | REMOVE_ALL) {
            let saving = Instant::now();
            settled();
            if saving.elapsed() > SLOW {
                log!("cookie request {op} waited {} ms for the disk", saving.elapsed().as_millis());
            }
        }
        links().last = Instant::now();
        let mut out = Vec::with_capacity(HEAD + text.len());
        for w in [text.len() as u32, id, result] {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.extend_from_slice(text.as_bytes());
        heard = heard && s.write_all(&out).is_ok();
    }
}

fn take(s: UnixStream) {
    let mut l = links();
    let Ok(own) = s.try_clone() else { return };
    if l.open.len() >= MAX_LINKS || s.set_nonblocking(false).is_err() {
        log!("cookie link refused");
        return;
    }
    l.next += 1;
    l.last = Instant::now();
    let n = l.next;
    l.open.push((n, own));
    drop(l);
    std::thread::spawn(move || {
        if let Err(e) = serve(s)
            && e.kind() != io::ErrorKind::UnexpectedEof
        {
            log!("cookie link: {e}");
        }
        let mut l = links();
        l.open.retain(|(i, _)| *i != n);
        if l.open.is_empty() {
            l.last = Instant::now();
            l.tell(0);
        }
    });
}

fn listen(path: &str) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let l = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o666))?;
    std::thread::spawn(move || l.incoming().flatten().for_each(take));
    Ok(())
}

pub fn follow(broker: OwnedFd, end: impl FnOnce() + Send + 'static) {
    links().broker = broker.try_clone().ok();
    std::thread::spawn(move || {
        loop {
            match nepantla_link::next_order(&broker) {
                Ok(Order::Hand(fd)) => take(fd.into()),
                Ok(Order::Ask(id)) => links().tell(id),
                Err(e) if nepantla_link::retry(&e) => drop(ended(&broker, -1)),
                Ok(Order::Close) | Err(_) => break,
            }
        }
        for (_, s) in &links().open {
            let _ = s.shutdown(Shutdown::Read);
        }
        let limit = Instant::now() + END_TIME;
        while !links().open.is_empty() && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(5));
        }
        glib::idle_add_once(end);
    });
}

pub fn home() -> PathBuf {
    let base = NetworkSession::default().and_then(|s| s.website_data_manager()?.base_data_directory()).map(PathBuf::from);
    base.unwrap_or_else(|| glib::user_data_dir().join(glib::prgname().unwrap_or_default().as_str()))
}

pub fn start(path: Option<&str>) {
    let Some(session) = NetworkSession::default() else { return };
    let Some(m) = session.cookie_manager() else { return };
    if let Some(s) = std::env::var("NEPANTLA_PATIENCE_S").ok().and_then(|s| s.parse().ok()) {
        PATIENCE.set(s);
    }
    let data = session.website_data_manager();
    let dir = home().join("cookies");
    if let Err(e) = fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir) {
        log!("cookie folder: {e}");
    }
    for left in ["part", "last"] {
        let _ = fs::remove_file(dir.join(left));
    }
    m.set_persistent_storage(&dir.join("cookies.sqlite").to_string_lossy(), CookiePersistentStorage::Sqlite);
    let j = Jar { pages: m.clone(), data, dir, off: None };
    let began = Instant::now();
    let back = glib::MainContext::default().block_on(j.revive());
    if began.elapsed() > SLOW {
        log!("WebKit's network process took {} ms to start", began.elapsed().as_millis());
    }
    if NETWORK.with_borrow(|n| n.is_none()) {
        log!("WebKit's network process not found");
    }
    if SILENT.take() {
        stop_network();
    }
    m.connect_changed(|_| {
        look();
        changed();
    });
    JAR.set(Some(j));
    look();
    match path.map_or(Ok(()), listen) {
        Ok(()) => log!("cookies ready, {} cookies back", back.unwrap_or(0)),
        Err(e) => log!("cookie socket: {e}"),
    }
}

pub fn stop() {
    let Some(j) = jar() else { return };
    PATIENCE.set(LAST_PATIENCE_S);
    let s = glib::MainContext::default().block_on(j.state());
    if s.text.is_none() {
        settled();
    }
    let mut d = disk();
    d.over = true;
    let _ = fs::remove_file(s.dir.join("part"));
    let n = d.asked + 1;
    d.wrote(&s, n, s.write("last").and_then(|_| s.keep("last")));
}
