// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use nepantla_link::{Answer, Order, check, retry};
use gtk::glib;
use webkit6::{NetworkProxyMode, NetworkProxySettings, NetworkSession};

use crate::{identity, intercept, watch};

pub const CLEAR: u32 = 1;
pub const BLOCKED: u32 = 2;
pub const WORKER: u32 = 1 << 24;
const NAME: i32 = 1;
const REFUSED: i32 = 2;
pub const TIMEOUT: i32 = 3;
const UNREACHABLE: i32 = 4;
const NO_PERMISSION: i32 = 5;
const NO_CLEARTEXT: i32 = 6;
pub const FAILED: i32 = 7;
pub const NOT_MINE: i32 = 9;
const ASK_HEAD: usize = 12;
const FORGET: u32 = 35;
pub const JUDGE: u32 = 16;
const JUDGE_TIME: Duration = Duration::from_secs(30);
const ANSWER: usize = 8;
const MAX_HOST: usize = 255;
const MAX_CONNECTIONS: usize = 1024;
const FILES: libc::rlim_t = 4096;
const OWN_FILES: libc::rlim_t = 256;
const MAX_FAILURES: usize = 512;
const APP_TIME: Duration = Duration::from_secs(10);
const HANDSHAKE_TIME: Duration = Duration::from_secs(10);
const CHUNK: usize = 128 * 1024;
const TURNS: usize = 8;
const LISTEN: u64 = 0;
const BROKER: u64 = 1;
const APP: u64 = 2;
const CLIENT: u64 = 3;
const REMOTE: u64 = 4;
const INBOX: u64 = 5;
const REST: Duration = Duration::from_millis(250);
const BUSY_REST: Duration = Duration::from_secs(2);
const SETTLE: Duration = Duration::from_millis(300);
const PATIENCE: Duration = Duration::from_secs(60);
const FIRST: usize = 2048;
const METHODS: [&[u8]; 7] = [b"GET ", b"HEAD ", b"POST ", b"PUT ", b"DELETE ", b"OPTIONS ", b"PATCH "];
const IN: u32 = libc::EPOLLIN as u32;
const OUT: u32 = libc::EPOLLOUT as u32;
const HUNG: u32 = libc::EPOLLRDHUP as u32;

static FAILURES: LazyLock<Mutex<HashMap<(String, u16), i32>>> = LazyLock::new(Mutex::default);
static QUESTIONS: Mutex<Vec<Question>> = Mutex::new(Vec::new());
static BELL: OnceLock<OwnedFd> = OnceLock::new();
static CALM: Mutex<Option<(Sender<()>, bool)>> = Mutex::new(None);
static INTERCEPTS: AtomicBool = AtomicBool::new(false);
pub static LIVE: AtomicUsize = AtomicUsize::new(0);
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);
static CARRIED: AtomicU64 = AtomicU64::new(0);
static REPORT: AtomicBool = AtomicBool::new(false);

type Reply = (i32, Option<OwnedFd>);

struct Question {
    port: u32,
    flags: u32,
    payload: Vec<u8>,
    everyone: bool,
    reply: Sender<Reply>,
    left: Vec<u32>,
    until: Instant,
}

fn ring() {
    if let Some(b) = BELL.get() {
        unsafe { libc::eventfd_write(b.as_raw_fd(), 1) };
    }
}

pub fn report() {
    REPORT.store(true, Ordering::SeqCst);
    ring();
}

pub fn ask(port: u32, flags: u32, payload: Vec<u8>, everyone: bool) -> Reply {
    let (reply, answer) = channel();
    let limit = if flags == JUDGE { JUDGE_TIME } else { APP_TIME };
    let q = Question { port, flags, payload, everyone, reply, left: Vec::new(), until: Instant::now() + limit };
    QUESTIONS.lock().unwrap_or_else(PoisonError::into_inner).push(q);
    ring();
    if flags == JUDGE {
        return match answer.recv_timeout(limit) {
            Ok(result) => result,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => (TIMEOUT, None),
            Err(_) => (FAILED, None),
        };
    }
    answer.recv().unwrap_or((FAILED, None))
}

pub fn dial(host: &str, port: u16, flags: u32) -> Result<OwnedFd, i32> {
    match ask(port as u32, flags, host.as_bytes().to_vec(), false) {
        (0, Some(fd)) if usable(&fd) => Ok(fd),
        (0, _) => Err(FAILED),
        (code, _) => Err(code),
    }
}

fn remembered() -> PathBuf {
    glib::user_cache_dir().join("nepantla-intercepts")
}

pub fn intercept(busy: bool) -> bool {
    if intercepts() {
        return false;
    }
    if let Err(e) = std::fs::create_dir_all(glib::user_cache_dir()).and_then(|()| File::create(remembered())) {
        log!("network: interception not remembered: {e}");
    }
    let (calm, wait) = channel();
    CALM.lock().unwrap_or_else(PoisonError::into_inner).replace((calm, busy));
    INTERCEPTS.store(true, Ordering::SeqCst);
    if BELL.get().is_some() {
        ring();
        let settled = wait.recv_timeout(SETTLE).is_ok();
        log!("network: intercepting, busy {busy}, settled {settled}");
    }
    true
}

pub fn carried() {
    CARRIED.fetch_max(STARTED.elapsed().as_micros() as u64 + 1, Ordering::Relaxed);
}

pub fn last_activity() -> Option<Instant> {
    let micros = CARRIED.load(Ordering::Relaxed).checked_sub(1)?;
    Some(*STARTED + Duration::from_micros(micros))
}

pub fn intercepts() -> bool {
    INTERCEPTS.load(Ordering::SeqCst)
}

pub fn reason(uri: &str) -> Option<(i32, &'static str)> {
    let u = glib::Uri::parse(uri, glib::UriFlags::ENCODED | glib::UriFlags::PARSE_RELAXED).ok()?;
    let port = match (u.port(), u.scheme().as_str()) {
        (p, _) if p > 0 => p as u16,
        (_, "https" | "wss") => 443,
        _ => 80,
    };
    let host = u.host()?.trim_matches(['[', ']']).to_ascii_lowercase();
    let code = *FAILURES.lock().unwrap_or_else(PoisonError::into_inner).get(&(host, port))?;
    Some(name(code))
}

pub fn name(code: i32) -> (i32, &'static str) {
    match code {
        NAME => (-2, "net::ERR_NAME_NOT_RESOLVED"),
        REFUSED => (-6, "net::ERR_CONNECTION_REFUSED"),
        TIMEOUT => (-8, "net::ERR_CONNECTION_TIMED_OUT"),
        UNREACHABLE => (-2, "net::ERR_ADDRESS_UNREACHABLE"),
        NO_PERMISSION => (-1, "net::ERR_CACHE_MISS"),
        NO_CLEARTEXT => (-1, "net::ERR_CLEARTEXT_NOT_PERMITTED"),
        _ => (-6, "net::ERR_CONNECTION_FAILED"),
    }
}

struct App {
    fd: OwnedFd,
    out: VecDeque<Vec<u8>>,
}

struct Side {
    fd: OwnedFd,
    out: Vec<u8>,
    ended: bool,
    shut: bool,
    interest: u32,
}

enum Stage {
    Greeting,
    Request,
    Asking { host: String, port: u16, app: Option<u32> },
    Open,
}

struct Connection {
    clear: bool,
    to: (String, u16),
    stage: Stage,
    input: Vec<u8>,
    client: Side,
    remote: Option<Side>,
    until: Instant,
    moved: Instant,
    old: bool,
    waits: bool,
    first: Vec<u8>,
}

struct Net {
    poll: OwnedFd,
    listeners: [TcpListener; 2],
    broker: Option<OwnedFd>,
    apps: Vec<(u32, App)>,
    connections: HashMap<u32, Connection>,
    questions: HashMap<u32, Question>,
    drained: bool,
    calm: Option<Sender<()>>,
    busy: bool,
    next: u32,
    room: usize,
    scratch: Vec<u8>,
}

fn token(kind: u64, id: u32) -> u64 {
    kind << 32 | id as u64
}

fn option(fd: RawFd, level: i32, name: i32) -> i32 {
    let mut v = 0i32;
    let mut len = 4 as libc::socklen_t;
    let r = unsafe { libc::getsockopt(fd, level, name, (&raw mut v).cast(), &mut len) };
    if r == 0 { v } else { -1 }
}

fn quick(fd: RawFd) {
    let on = 1i32;
    unsafe { libc::setsockopt(fd, libc::IPPROTO_TCP, libc::TCP_NODELAY, (&raw const on).cast(), 4) };
}

fn usable(fd: &OwnedFd) -> bool {
    let raw = fd.as_raw_fd();
    let inet = matches!(option(raw, libc::SOL_SOCKET, libc::SO_DOMAIN), libc::AF_INET | libc::AF_INET6);
    let stream = option(raw, libc::SOL_SOCKET, libc::SO_TYPE) == libc::SOCK_STREAM;
    let flags = unsafe { libc::fcntl(raw, libc::F_GETFL) };
    inet && stream && flags >= 0 && unsafe { libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK) } == 0
}

fn asks_again(fd: &OwnedFd) -> bool {
    let mut b = [0u8; 8];
    let n = unsafe { libc::recv(fd.as_raw_fd(), b.as_mut_ptr().cast(), b.len(), libc::MSG_PEEK | libc::MSG_DONTWAIT) };
    n > 0 && METHODS.iter().any(|m| b[..n as usize].starts_with(m))
}

fn reset(fd: &OwnedFd) {
    let l = libc::linger { l_onoff: 1, l_linger: 0 };
    let size = std::mem::size_of_val(&l) as libc::socklen_t;
    unsafe { libc::setsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, libc::SO_LINGER, (&raw const l).cast(), size) };
}

fn read(fd: &OwnedFd, b: &mut [u8]) -> io::Result<usize> {
    let n = unsafe { libc::recv(fd.as_raw_fd(), b.as_mut_ptr().cast(), b.len(), libc::MSG_DONTWAIT) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
}

fn send(fd: &OwnedFd, b: &[u8]) -> io::Result<usize> {
    let n = unsafe { libc::send(fd.as_raw_fd(), b.as_ptr().cast(), b.len(), libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) };
    match n {
        n if n >= 0 => Ok(n as usize),
        _ => Err(io::Error::last_os_error()).or_else(|e: io::Error| if retry(&e) { Ok(0) } else { Err(e) }),
    }
}

impl Side {
    fn new(fd: OwnedFd) -> Side {
        quick(fd.as_raw_fd());
        Side { fd, out: Vec::new(), ended: false, shut: false, interest: 0 }
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.out.is_empty() {
            let n = send(&self.fd, &self.out)?;
            self.out.drain(..n);
        }
        Ok(())
    }

    fn give(&mut self, b: &[u8]) -> io::Result<()> {
        let n = if self.out.is_empty() { send(&self.fd, b)? } else { 0 };
        self.out.extend_from_slice(&b[n..]);
        Ok(())
    }
}

fn carry(from: &mut Side, to: &mut Side, scratch: &mut [u8], seen: &mut dyn FnMut(&[u8])) -> io::Result<()> {
    to.flush()?;
    for _ in 0..TURNS {
        if from.ended || !to.out.is_empty() {
            break;
        }
        match read(&from.fd, scratch) {
            Ok(0) => from.ended = true,
            Ok(n) => {
                seen(&scratch[..n]);
                to.give(&scratch[..n])?;
                if n < scratch.len() / 2 {
                    break;
                }
            }
            Err(e) if retry(&e) => break,
            Err(e) => return Err(e),
        }
    }
    if from.ended && to.out.is_empty() && !to.shut {
        to.shut = true;
        unsafe { libc::shutdown(to.fd.as_raw_fd(), libc::SHUT_WR) };
    }
    Ok(())
}

fn socket(first: &[u8]) -> bool {
    let has = |w: &[u8]| first.windows(w.len()).any(|x| x.eq_ignore_ascii_case(w));
    if first.first() == Some(&0x16) { has(b"\x08http/1.1") && !has(b"\x02h2") } else { has(b"\r\nupgrade: websocket") }
}

impl Connection {
    fn rest(&self, busy: bool) -> Option<Instant> {
        let still = self.client.out.is_empty() && self.remote.as_ref().is_none_or(|r| r.out.is_empty());
        (self.old && still && !self.clear).then(|| self.moved + if self.waits { PATIENCE } else if busy { BUSY_REST } else { REST })
    }
}

fn request(b: &[u8]) -> Option<Result<(String, u16, usize), u8>> {
    let kind = *b.get(3)?;
    if b[0] != 5 || b[1] != 1 {
        return Some(Err(7));
    }
    let (from, len) = match kind {
        1 => (4, 4),
        3 => (5, *b.get(4)? as usize),
        4 => (4, 16),
        _ => return Some(Err(8)),
    };
    let end = from + len;
    let port = b.get(end..end + 2)?;
    let host = &b[from..end];
    let host = match kind {
        1 => Ipv4Addr::from(<[u8; 4]>::try_from(host).ok()?).to_string(),
        4 => Ipv6Addr::from(<[u8; 16]>::try_from(host).ok()?).to_string(),
        _ => match str::from_utf8(host) {
            Ok(h) if !h.is_empty() && !h.chars().any(|c| c.is_control()) => h.to_owned(),
            _ => return Some(Err(1)),
        },
    };
    Some(Ok((host, u16::from_be_bytes([port[0], port[1]]), end + 2)))
}

fn room() -> usize {
    let mut l = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    unsafe {
        libc::getrlimit(libc::RLIMIT_NOFILE, &mut l);
        l.rlim_cur = l.rlim_cur.max(l.rlim_max.min(FILES));
        libc::setrlimit(libc::RLIMIT_NOFILE, &l);
        libc::getrlimit(libc::RLIMIT_NOFILE, &mut l);
    }
    (l.rlim_cur.saturating_sub(OWN_FILES) as usize / 2).clamp(1, MAX_CONNECTIONS)
}

impl Net {
    fn remove(&mut self, id: u32) -> Option<Connection> {
        let c = self.connections.remove(&id)?;
        for side in std::iter::once(&c.client).chain(&c.remote) {
            if side.interest != 0 {
                self.watch(side.fd.as_raw_fd(), libc::EPOLL_CTL_DEL, 0, 0);
            }
        }
        Some(c)
    }

    fn watch(&self, fd: RawFd, op: i32, events: u32, token: u64) {
        let mut e = libc::epoll_event { events, u64: token };
        unsafe { libc::epoll_ctl(self.poll.as_raw_fd(), op, fd, &mut e) };
    }

    fn accept(&mut self, which: usize) {
        loop {
            let from = self.listeners[which].as_raw_fd();
            let flags = libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
            let fd = unsafe { libc::accept4(from, std::ptr::null_mut(), std::ptr::null_mut(), flags) };
            if fd < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if !retry(&e) {
                    log!("network: accept: {e}");
                    std::thread::sleep(Duration::from_millis(50));
                }
                return;
            }
            let fd = unsafe { OwnedFd::from_raw_fd(fd) };
            if self.connections.len() + LIVE.load(Ordering::SeqCst) >= self.room {
                continue;
            }
            self.next = self.next.wrapping_add(1).max(1);
            let id = self.next;
            let mut client = Side::new(fd);
            client.interest = IN | HUNG;
            self.watch(client.fd.as_raw_fd(), libc::EPOLL_CTL_ADD, client.interest, token(CLIENT, id));
            let until = Instant::now() + HANDSHAKE_TIME;
            let c = Connection { clear: which == 0, to: Default::default(), stage: Stage::Greeting, input: Vec::new(), client, remote: None, until, moved: until, old: false, waits: false, first: Vec::new() };
            self.connections.insert(id, c);
        }
    }

    fn ask(&mut self, id: u32) {
        let Some((app, link)) = self.apps.last_mut() else { return };
        let Some(c) = self.connections.get_mut(&id) else { return };
        let Stage::Asking { host, port, app: pending_app } = &mut c.stage else { return };
        if pending_app.is_some() {
            return;
        }
        *pending_app = Some(*app);
        let mut m = Vec::with_capacity(ASK_HEAD + host.len());
        for w in [id, *port as u32, if c.clear { CLEAR } else { 0 }] {
            m.extend_from_slice(&w.to_ne_bytes());
        }
        m.extend_from_slice(host.as_bytes());
        link.out.push_back(m);
        let app = *app;
        self.tell(app);
    }

    fn tell(&mut self, app: u32) {
        let Some((_, link)) = self.apps.iter_mut().find(|(a, _)| *a == app) else { return };
        let mut events = IN;
        while let Some(m) = link.out.front() {
            match nepantla_link::send_with_fds(link.fd.as_raw_fd(), m, &[]) {
                Ok(()) => drop(link.out.pop_front()),
                Err(e) if retry(&e) => {
                    events |= OUT;
                    break;
                }
                Err(_) => {
                    link.out.clear();
                    break;
                }
            }
        }
        let fd = link.fd.as_raw_fd();
        self.watch(fd, libc::EPOLL_CTL_MOD, events, token(APP, app));
    }

    fn heard(&mut self, app: u32) {
        while let Some((_, link)) = self.apps.iter_mut().find(|(a, _)| *a == app) {
            let mut m = [0u8; ANSWER];
            let (n, fd) = nepantla_link::recv_with_fd(link.fd.as_raw_fd(), &mut m);
            if n < 0 && retry(&io::Error::last_os_error()) {
                return;
            }
            if n <= 0 {
                self.lost(app);
                return;
            }
            if n as usize != ANSWER {
                continue;
            }
            let word = |i: usize| u32::from_ne_bytes(m[i..i + 4].try_into().unwrap());
            let id = word(0);
            if (id, word(4)) == (0, FORGET) {
                identity::forget();
                link.out.push_back([0u32, 0, FORGET].into_iter().flat_map(u32::to_ne_bytes).collect());
                self.tell(app);
                continue;
            }
            if self.questions.contains_key(&id) {
                self.handle_app_reply(app, id, (word(4) as i32, fd));
                continue;
            }
            let Some(c) = self.connections.get(&id) else { continue };
            if !matches!(&c.stage, Stage::Asking { app: Some(a), .. } if *a == app) {
                continue;
            }
            match (word(4) as i32, fd.filter(usable)) {
                (0, Some(fd)) => self.open(id, fd),
                (0, None) => self.fail(id, FAILED),
                (code, _) => self.fail(id, code),
            }
        }
    }

    fn handle_app_reply(&mut self, app: u32, id: u32, reply: Reply) {
        let Some(q) = self.questions.get_mut(&id) else { return };
        q.left.retain(|a| *a != app);
        if reply.0 != NOT_MINE || q.left.is_empty() {
            let _ = q.reply.send(reply);
            self.questions.remove(&id);
        }
    }

    fn put(&mut self, id: u32) {
        let Some(q) = self.questions.get_mut(&id).filter(|q| q.left.is_empty()) else { return };
        let from = if q.everyone { 0 } else { self.apps.len().saturating_sub(1) };
        let mut m = Vec::with_capacity(ASK_HEAD + q.payload.len());
        for w in [id, q.port, q.flags] {
            m.extend_from_slice(&w.to_ne_bytes());
        }
        m.extend_from_slice(&q.payload);
        for (app, link) in &mut self.apps[from..] {
            link.out.push_back(m.clone());
            q.left.push(*app);
        }
        for app in q.left.clone() {
            self.tell(app);
        }
    }

    fn report(&self) {
        let stage = |c: &Connection| match &c.stage {
            Stage::Greeting | Stage::Request => ("greeting", c.until - HANDSHAKE_TIME),
            Stage::Asking { app: None, .. } => ("no app", c.until - APP_TIME),
            Stage::Asking { .. } => ("app connection", c.until - APP_TIME),
            Stage::Open => ("open", c.moved),
        };
        let asked = self.questions.values().map(|q| ("question", q.until - if q.flags == JUDGE { JUDGE_TIME } else { APP_TIME }));
        let unsent: usize = self.apps.iter().map(|(_, l)| l.out.len()).sum();
        let live = LIVE.load(Ordering::SeqCst);
        log!(
            "network: apps {}, unsent {unsent}, intercepted {live}, waiting for {}",
            self.apps.len(),
            watch::summary(self.connections.values().map(stage).chain(asked))
        );
    }

    fn inbox(&mut self) {
        let mut n = 0;
        if let Some(b) = BELL.get() {
            unsafe { libc::eventfd_read(b.as_raw_fd(), &mut n) };
        }
        if REPORT.swap(false, Ordering::SeqCst) {
            self.report();
        }
        let new = std::mem::take(&mut *QUESTIONS.lock().unwrap_or_else(PoisonError::into_inner));
        for q in new {
            self.next = self.next.wrapping_add(1).max(1);
            self.questions.insert(self.next, q);
            self.put(self.next);
        }
        if intercepts() && !std::mem::replace(&mut self.drained, true) {
            self.connections.values_mut().for_each(|c| c.old = matches!(c.stage, Stage::Open) && !socket(&c.first));
        }
        if let Some((calm, busy)) = CALM.lock().unwrap_or_else(PoisonError::into_inner).take() {
            (self.calm, self.busy) = (Some(calm), busy);
        }
    }

    fn lost(&mut self, app: u32) {
        log!("network: app {app} gone");
        self.apps.retain(|(a, _)| *a != app);
        let waiting: Vec<u32> = self.questions.iter().filter(|(_, q)| q.left.contains(&app)).map(|(id, _)| *id).collect();
        for id in waiting {
            self.handle_app_reply(app, id, (NOT_MINE, None));
        }
        for c in self.connections.values_mut() {
            if let Stage::Asking { app: pending_app, .. } = &mut c.stage {
                if *pending_app == Some(app) {
                    *pending_app = None;
                    c.until = Instant::now() + APP_TIME;
                }
            }
        }
        self.ask_all();
    }

    fn ask_all(&mut self) {
        let ids: Vec<u32> = self.connections.keys().copied().collect();
        ids.into_iter().for_each(|id| self.ask(id));
        let ids: Vec<u32> = self.questions.keys().copied().collect();
        ids.into_iter().for_each(|id| self.put(id));
    }

    fn remember(&self, id: u32, code: i32) {
        let Some(Connection { stage: Stage::Asking { host, port, .. }, .. }) = self.connections.get(&id) else { return };
        let mut f = FAILURES.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (host.to_ascii_lowercase(), *port);
        if code == 0 {
            f.remove(&key);
            return;
        }
        if f.len() >= MAX_FAILURES {
            f.clear();
        }
        f.insert(key, code);
    }

    fn open(&mut self, id: u32, fd: OwnedFd) {
        self.remember(id, 0);
        if intercepts() {
            let Some(Connection { stage: Stage::Asking { host, port, .. }, clear, mut client, .. }) = self.remove(id) else { return };
            if client.give(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).is_ok() {
                intercept::serve(client.fd, host, port, clear);
            }
            return;
        }
        let Some(c) = self.connections.get_mut(&id) else { return };
        let remote = Side::new(fd);
        c.remote = Some(remote);
        if let Stage::Asking { host, port, .. } = std::mem::replace(&mut c.stage, Stage::Open) {
            c.to = (host, port);
        }
        c.input = Vec::new();
        let greeted = c.client.give(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        if greeted.is_err() {
            self.remove(id);
        } else {
            self.relay(id);
        }
    }

    fn fail(&mut self, id: u32, code: i32) {
        self.remember(id, code);
        let answer = match code {
            NAME => 4,
            REFUSED => 5,
            TIMEOUT => 6,
            UNREACHABLE => 3,
            NO_PERMISSION | NO_CLEARTEXT => 2,
            _ => 1,
        };
        if let Some(mut c) = self.remove(id) {
            let _ = c.client.give(&[5, answer, 0, 1, 0, 0, 0, 0, 0, 0]);
        }
    }

    fn close(&mut self, id: u32) {
        let Some(c) = self.remove(id) else { return };
        let Stage::Asking { app: Some(app), .. } = c.stage else { return };
        if let Some((_, link)) = self.apps.iter_mut().find(|(a, _)| *a == app) {
            link.out.push_back([id, 0, 0].iter().flat_map(|w: &u32| w.to_ne_bytes()).collect());
            self.tell(app);
        }
    }

    fn handshake(&mut self, id: u32) {
        let Some(c) = self.connections.get_mut(&id) else { return };
        let mut b = [0u8; 4 + MAX_HOST + 4];
        match read(&c.client.fd, &mut b) {
            Ok(0) => return self.close(id),
            Ok(n) => c.input.extend_from_slice(&b[..n]),
            Err(e) if retry(&e) => return,
            Err(_) => return self.close(id),
        }
        if let Stage::Greeting = c.stage {
            let Some(end) = c.input.get(1).map(|n| 2 + *n as usize) else { return };
            if c.input.len() < end {
                return;
            }
            let known = c.input[0] == 5 && c.input[2..end].contains(&0);
            c.input.drain(..end);
            if !known || c.client.give(&[5, 0]).is_err() {
                return self.close(id);
            }
            c.stage = Stage::Request;
        }
        match request(&c.input) {
            None if c.input.len() > b.len() => self.close(id),
            None => {}
            Some(Err(code)) => {
                let _ = c.client.give(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]);
                self.close(id);
            }
            Some(Ok((host, port, _))) if intercepts() => {
                let Some(mut c) = self.remove(id) else { return };
                if c.client.give(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).is_ok() {
                    intercept::serve(c.client.fd, host, port, c.clear);
                }
            }
            Some(Ok((host, port, _))) => {
                c.stage = Stage::Asking { host, port, app: None };
                c.until = Instant::now() + APP_TIME;
                c.client.interest = HUNG;
                let raw = c.client.fd.as_raw_fd();
                self.watch(raw, libc::EPOLL_CTL_MOD, HUNG, token(CLIENT, id));
                self.ask(id);
            }
        }
    }

    fn relay(&mut self, id: u32) {
        let Some(c) = self.connections.get_mut(&id) else { return };
        let Some(remote) = &mut c.remote else { return };
        if c.old && c.clear && !c.waits && c.client.out.is_empty() && asks_again(&c.client.fd) {
            if let Some(Connection { client, to: (host, port), .. }) = self.remove(id) {
                intercept::serve(client.fd, host, port, true);
            }
            return;
        }
        c.moved = Instant::now();
        let (waits, first) = (&mut c.waits, &mut c.first);
        let up = carry(&mut c.client, remote, &mut self.scratch, &mut |b| {
            *waits = true;
            let room = FIRST - first.len();
            first.extend_from_slice(&b[..b.len().min(room)]);
        });
        let down = carry(remote, &mut c.client, &mut self.scratch, &mut |_| {
            carried();
            *waits = false;
        });
        if up.is_err() || down.is_err() {
            reset(&c.client.fd);
            reset(&remote.fd);
            self.remove(id);
            return;
        }
        if c.client.shut && remote.shut {
            self.remove(id);
            return;
        }
        let want = |own: &Side, other: &Side| {
            (if own.ended || !other.out.is_empty() { 0 } else { IN }) | if own.out.is_empty() { 0 } else { OUT }
        };
        let sides = [(want(&c.client, remote), CLIENT), (want(remote, &c.client), REMOTE)];
        let mut changes = Vec::new();
        for ((events, kind), side) in sides.into_iter().zip([&mut c.client, remote]) {
            if side.interest != events {
                let op = match (side.interest, events) {
                    (0, _) => libc::EPOLL_CTL_ADD,
                    (_, 0) => libc::EPOLL_CTL_DEL,
                    _ => libc::EPOLL_CTL_MOD,
                };
                side.interest = events;
                changes.push((side.fd.as_raw_fd(), op, events, token(kind, id)));
            }
        }
        for (fd, op, events, token) in changes {
            self.watch(fd, op, events, token);
        }
    }

    fn orders(&mut self) {
        while let Some(broker) = &self.broker {
            match nepantla_link::next_order(broker) {
                Ok(Order::Hand(fd)) => {
                    self.next = self.next.wrapping_add(1).max(1);
                    let app = self.next;
                    log!("network: app {app} connected");
                    self.watch(fd.as_raw_fd(), libc::EPOLL_CTL_ADD, IN, token(APP, app));
                    self.apps.push((app, App { fd, out: VecDeque::new() }));
                    self.ask_all();
                }
                Ok(Order::Ask(id)) => {
                    let open = (self.connections.len() + LIVE.load(Ordering::SeqCst)) as u32;
                    let _ = nepantla_link::send_answer(broker, &Answer { id, open, idle: Duration::ZERO });
                }
                Err(e) if retry(&e) => return,
                Ok(Order::Close) | Err(_) => self.broker = None,
            }
        }
    }

    fn event(&mut self, events: u32, token: u64) {
        let id = token as u32;
        match token >> 32 {
            LISTEN => self.accept(id as usize),
            BROKER => self.orders(),
            INBOX => self.inbox(),
            APP => {
                if events & OUT != 0 {
                    self.tell(id);
                }
                if events & !OUT != 0 {
                    self.heard(id);
                }
            }
            CLIENT | REMOTE => {
                let Some(c) = self.connections.get(&id) else { return };
                match c.stage {
                    Stage::Open => self.relay(id),
                    Stage::Asking { .. } => self.close(id),
                    _ => self.handshake(id),
                }
            }
            _ => {}
        }
    }

    fn late(&mut self) -> i32 {
        let now = Instant::now();
        let waits = |c: &Connection| match c.stage {
            Stage::Open | Stage::Asking { app: Some(_), .. } => false,
            _ => true,
        };
        let late: Vec<u32> = self.connections.iter().filter(|(_, c)| waits(c) && now >= c.until).map(|(id, _)| *id).collect();
        for id in late {
            log!("network: no app answered connection {id}");
            self.fail(id, FAILED);
        }
        let done: Vec<u32> = self.connections.iter().filter(|(_, c)| c.rest(self.busy).is_some_and(|t| now >= t)).map(|(id, _)| *id).collect();
        for id in done {
            self.remove(id);
        }
        if let Some(calm) = self.calm.take_if(|_| self.busy || !self.connections.values().any(|c| c.old && !c.clear)) {
            let _ = calm.send(());
        }
        let timed = |q: &Question| q.flags == JUDGE || q.left.is_empty();
        self.questions.retain(|_, q| {
            if !timed(q) || now < q.until {
                return true;
            }
            if q.flags == JUDGE {
                let _ = q.reply.send((TIMEOUT, None));
            }
            false
        });
        let olds = self.connections.values().filter_map(|c| c.rest(self.busy));
        let asks = self.questions.values().filter(|q| timed(q)).map(|q| q.until);
        let next = self.connections.values().filter(|c| waits(c)).map(|c| c.until).chain(olds).chain(asks).min();
        next.map_or(-1, |t| t.saturating_duration_since(now).as_millis() as i32 + 1)
    }

    fn run(mut self) {
        let mut events = vec![libc::epoll_event { events: 0, u64: 0 }; 64];
        loop {
            let wait = self.late();
            let n = unsafe { libc::epoll_wait(self.poll.as_raw_fd(), events.as_mut_ptr(), events.len() as i32, wait) };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                log!("network: {e}");
                return;
            }
            for e in events.iter().take(n as usize).copied().collect::<Vec<_>>() {
                self.event(e.events, e.u64);
            }
        }
    }
}

pub fn start(link: OwnedFd) -> io::Result<()> {
    let session = NetworkSession::default().ok_or(io::Error::other("no session"))?;
    INTERCEPTS.store(remembered().exists(), Ordering::SeqCst);
    let listeners = [TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?, TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?];
    let poll = unsafe { OwnedFd::from_raw_fd(check(libc::epoll_create1(libc::EPOLL_CLOEXEC))?) };
    let mut address = Vec::new();
    for l in &listeners {
        l.set_nonblocking(true)?;
        address.push(format!("socks5://{}", l.local_addr()?));
    }
    let net = Net { poll, listeners, broker: Some(link), apps: Vec::new(), connections: HashMap::new(), questions: HashMap::new(), drained: false, calm: None, busy: false, next: 0, room: room(), scratch: vec![0; CHUNK] };
    for (i, l) in net.listeners.iter().enumerate() {
        net.watch(l.as_raw_fd(), libc::EPOLL_CTL_ADD, IN, token(LISTEN, i as u32));
    }
    net.watch(net.broker.as_ref().map_or(-1, |b| b.as_raw_fd()), libc::EPOLL_CTL_ADD, IN, token(BROKER, 0));
    let bell = unsafe { OwnedFd::from_raw_fd(check(libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK))?) };
    net.watch(bell.as_raw_fd(), libc::EPOLL_CTL_ADD, IN, token(INBOX, 0));
    let _ = BELL.set(bell);
    let room = net.room;
    std::thread::spawn(move || net.run());
    let mut proxies = NetworkProxySettings::new(Some(&address[0]), &[]);
    for scheme in ["https", "wss"] {
        proxies.add_proxy_for_scheme(scheme, &address[1]);
    }
    session.set_proxy_settings(NetworkProxyMode::Custom, Some(&proxies));
    log!("network ready, room for {room} connections");
    Ok(())
}
