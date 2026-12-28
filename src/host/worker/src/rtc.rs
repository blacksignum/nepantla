// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::mem::{size_of, zeroed};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use nepantla_link::{check, pair, recv_with_fd, retry, send_with_fds};
use gtk::{gio, glib};
use serde_json::{Value, json};

use crate::{SET_BLOCK_LOADS, View, find, net, trust};

const UDP: u32 = 65536;
const ADDRESSES: u32 = 131072;
const RESOLVE: u32 = 262144;
const NAME: &str = "nepantla-rtc";
const ENGINE_FD: RawFd = 3;
const MAX_DOCUMENTS: usize = 384;
const MAX_OWN_DOCUMENTS: usize = 192; // Limit documents per view so iframes cannot exhaust the global quota.
const MAX_ASKS: usize = 32; // Maximum concurrent requests across all views.
const MAX_VIEW_ASKS: usize = 12;
const MAX_OWN_ASKS: usize = 8;
const KEPT_ASKS: usize = 2; // Reserve slots in each view and document for requests that can complete locally.
const MAX_WAITING: usize = 512;
const MAX_VIEW_WAITING: usize = 192;
const MAX_OWN_WAITING: usize = 64;
const MAX_REFUSALS: usize = MAX_DOCUMENTS * 64; // Bound queued refusals by the maximum number of outstanding engine requests.
const MAX_OWN_UDP: usize = 128; // Per-document share of the app's 512 UDP sockets.
const MAX_VIEW_UDP: usize = 192;
const MAX_STARTS: usize = 8;
const STARTS_TIME: Duration = Duration::from_secs(10);
const MAX_MESSAGE: usize = 64 * 1024; // Includes requests carrying a certificate chain.
const MAX_TEXT: usize = 32 * 1024;
const TEXT_TIME: Duration = Duration::from_secs(10);
const SEND_TIME: Duration = Duration::from_secs(60); // Allow time for the engine's 20-second CPU watchdog to fire.
const END_TIME: Duration = Duration::from_secs(3);

struct Document {
    view: u32,
    link: Option<Arc<OwnedFd>>, // Engine currently serving this document.
    engine: OwnedFd, // Shut down this duplicate to disconnect the engine without retaining the page's endpoint.
}

struct Ask {
    id: u64,
    view: u32,
    document: u32,
    what: Want,
}

enum Want {
    Addresses,
    Udp(IpAddr),
    Resolve(String),
    Tcp(String, u16),
    Trust(String, u16, Vec<Vec<u8>>),
}

#[derive(Default)]
struct Rtc {
    link: Option<Arc<OwnedFd>>,
    documents: HashMap<u32, Document>,
    last: u32,
    starts: VecDeque<Instant>,
    busy: HashMap<(u32, u32), [usize; 2]>, // Long and short requests in flight per view and document.
    waiting: VecDeque<Ask>,
}

thread_local! {
    static RTC: RefCell<Rtc> = RefCell::default();
}

/// Track UDP sockets by view and document in an epoll set without retaining their descriptors. The kernel removes
/// each entry when the last descriptor closes.
static SOCKETS: Mutex<Option<OwnedFd>> = Mutex::new(None);

/// Register a UDP socket unless the document or view has reached its limit.
fn counted(fd: &OwnedFd, view: u32, document: u32) -> io::Result<()> {
    let mut set = SOCKETS.lock().unwrap_or_else(PoisonError::into_inner);
    let set = match &mut *set {
        Some(s) => s,
        none => none.insert(unsafe { OwnedFd::from_raw_fd(check(libc::epoll_create1(libc::EPOLL_CLOEXEC))?) }),
    };
    let key = |view: u32, document: u32| u64::from(view) << 32 | u64::from(document);
    let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{}", set.as_raw_fd()))?;
    let mark = |l: &str| u64::from_str_radix(l.strip_prefix("tfd:")?.split("data:").nth(1)?.split_whitespace().next()?, 16).ok();
    let (mut own, mut all) = (0, 0);
    for k in info.lines().filter_map(mark) {
        own += usize::from(k == key(view, document));
        all += usize::from(k >> 32 == u64::from(view));
    }
    if own >= MAX_OWN_UDP || all >= MAX_VIEW_UDP {
        return Err(refused("too many sockets"));
    }
    let mut e = libc::epoll_event { events: 0, u64: key(view, document) };
    check(unsafe { libc::epoll_ctl(set.as_raw_fd(), libc::EPOLL_CTL_ADD, fd.as_raw_fd(), &mut e) }).map(drop)
}

/// Attach a document to the engine. Leave the request unanswered on failure so the page can retry.
pub fn asked(s: &View, m: &webkit6::UserMessage) -> bool {
    let end = RTC.with_borrow_mut(|r| r.open(s.id));
    let list = match end {
        Ok(fd) => Some(gio::UnixFDList::from_array([fd])),
        Err(e) => {
            log!("view {} rtc refused: {e}", s.id);
            None
        }
    };
    m.send_reply(&webkit6::UserMessage::with_fd_list(NAME, None, list.as_ref()));
    true
}

/// Disconnect all documents when the view or its web process closes.
pub fn gone(view: u32) {
    RTC.with_borrow_mut(|r| {
        for d in r.documents.values().filter(|d| d.view == view) {
            shut(&d.engine);
        }
    });
}

fn shut(fd: &OwnedFd) {
    unsafe { libc::shutdown(fd.as_raw_fd(), libc::SHUT_RDWR) };
}

fn refused(why: &str) -> io::Error {
    io::Error::other(why)
}

impl Rtc {
    fn open(&mut self, view: u32) -> io::Result<OwnedFd> {
        if std::env::var_os("NEPANTLA_NET").is_none() {
            return Err(refused("no app to ask for sockets"));
        }
        if self.documents.len() >= MAX_DOCUMENTS || self.documents.values().filter(|d| d.view == view).count() >= MAX_OWN_DOCUMENTS {
            return Err(refused("too many documents"));
        }
        let (page, engine) = pair()?;
        self.last = self.last.wrapping_add(1).max(1);
        let id = self.last;
        self.documents.insert(id, Document { view, link: None, engine });
        if let Err(e) = self.hand(id) {
            self.documents.remove(&id);
            return Err(e);
        }
        Ok(page)
    }

    fn hand(&mut self, id: u32) -> io::Result<()> {
        loop {
            let (link, new) = match &self.link {
                Some(l) => (l.clone(), false),
                None => (self.start()?, true),
            };
            let Some(d) = self.documents.get_mut(&id) else { return Ok(()) };
            let order = json!({"doc": id, "view": d.view}).to_string();
            match send_with_fds(link.as_raw_fd(), order.as_bytes(), &[d.engine.as_raw_fd()]) {
                Err(e) if !new && !retry(&e) => self.link = None, // it ended just now
                Err(e) => return Err(e),
                Ok(()) => {
                    d.link = Some(link);
                    return Ok(());
                }
            }
        }
    }

    fn start(&mut self) -> io::Result<Arc<OwnedFd>> {
        while self.starts.front().is_some_and(|t| t.elapsed() > STARTS_TIME) {
            self.starts.pop_front();
        }
        if self.starts.len() >= MAX_STARTS {
            return Err(refused("the engine keeps ending"));
        }
        self.starts.push_back(Instant::now());
        let (own, theirs) = pair()?;
        let child = spawn(&theirs)?;
        log!("rtc engine {} started", child.id());
        let own = Arc::new(own);
        let link = own.clone();
        std::thread::spawn(move || listen(link, child));
        self.link = Some(own.clone());
        Ok(own)
    }

    fn heard(&mut self, link: &OwnedFd, refusals: &SyncSender<u64>, text: &[u8]) {
        let Ok(m) = serde_json::from_slice::<Value>(text) else { return };
        if let Some(id) = number(&m, "gone") {
            self.documents.remove(&id);
            self.waiting.retain(|a| a.document != id);
            return;
        }
        let (Some(id), Some(document)) = (m["ask"].as_u64(), number(&m, "doc")) else { return };
        let view = self.documents.get(&document).map(|d| d.view).filter(|view| {
            let its = |f: &dyn Fn(&Ask) -> bool| self.waiting.iter().filter(|a| f(a)).count();
            self.waiting.len() < MAX_WAITING && its(&|a| a.view == *view) < MAX_VIEW_WAITING && its(&|a| a.document == document) < MAX_OWN_WAITING
        });
        match view.zip(want(&m)) {
            Some((view, what)) => {
                self.waiting.push_back(Ask { id, view, document, what });
                self.next();
            }
            // Queue refusals separately so a slow engine cannot block other views.
            None if refusals.try_send(id).is_err() => shut(link),
            None => {}
        }
    }

    /// Choose the oldest eligible request from the view with the fewest requests in flight.
    fn first(&self) -> Option<usize> {
        let count = |f: &dyn Fn(u32, u32) -> bool| self.busy.iter().filter(|(k, _)| f(k.0, k.1)).fold([0, 0], |[a, b], (_, n)| [a + n[0], b + n[1]]);
        let room = |[long, short]: [usize; 2], most: usize, a: &Ask| long + short < most && (!a.what.long() || long < most - KEPT_ASKS);
        let may = self.waiting.iter().enumerate().filter_map(|(i, a)| {
            let its = count(&|view, _| view == a.view);
            (room(its, MAX_VIEW_ASKS, a) && room(count(&|_, d| d == a.document), MAX_OWN_ASKS, a)).then_some((its[0] + its[1], i))
        });
        may.min().map(|(_, i)| i)
    }

    /// Dispatch blocking app requests on separate threads, subject to global, per-view and per-document limits.
    fn next(&mut self) {
        while self.busy.values().flatten().sum::<usize>() < MAX_ASKS {
            let Some(a) = self.first().and_then(|i| self.waiting.remove(i)) else { return };
            let Some(Document { view, link: Some(link), .. }) = self.documents.get(&a.document) else { continue };
            let (view, link) = (*view, link.clone());
            let blocks = find(view).is_none_or(|s| s.kept.borrow().options.as_ref().is_some_and(|o| o.flags & SET_BLOCK_LOADS != 0));
            let (key, long) = ((view, a.document), !a.what.long() as usize);
            self.busy.entry(key).or_default()[long] += 1;
            std::thread::spawn(move || {
                let r = ask(&a.what, if blocks { net::BLOCKED } else { 0 }).and_then(|fd| match (&a.what, &fd) {
                    (Want::Udp(_), Some(socket)) => counted(socket, view, a.document).map(|()| fd).map_err(|e| {
                        log!("view {view} rtc document {}: {e}", a.document);
                        net::FAILED
                    }),
                    _ => Ok(fd),
                });
                if let Err(code) = &r {
                    log!("rtc document {} {} failed: {code}", a.document, a.what.name());
                }
                answer(&link, a.id, r);
                on_main(move |r| {
                    if let Some(n) = r.busy.get_mut(&key) {
                        n[long] -= 1;
                        if *n == [0, 0] {
                            r.busy.remove(&key);
                        }
                    }
                    r.next();
                });
            });
        }
    }

    /// On a clean idle exit, hand any untouched document sockets to the next engine. Other exits terminate existing
    /// connections, but pages can still create new ones.
    fn ended(&mut self, link: &Arc<OwnedFd>, status: Option<ExitStatus>) {
        let idle = status.is_some_and(|s| s.success());
        self.link.take_if(|l| Arc::ptr_eq(l, link));
        let its = |d: &Document| d.link.as_ref().is_some_and(|l| Arc::ptr_eq(l, link));
        let left: Vec<u32> = self.documents.iter().filter(|(_, d)| its(d)).map(|(id, _)| *id).collect();
        log!("rtc engine ended: {}, {} documents", said(status), left.len());
        self.waiting.retain(|a| !left.contains(&a.document));
        for id in left {
            if !idle || self.hand(id).is_err() {
                self.documents.remove(&id);
            }
        }
    }
}

fn on_main(f: impl FnOnce(&mut Rtc) + Send + 'static) {
    glib::MainContext::default().invoke(move || RTC.with_borrow_mut(f));
}

fn said(status: Option<ExitStatus>) -> String {
    match status {
        None => "not waited for".to_owned(),
        Some(s) => s.signal().map_or_else(|| format!("code {}", s.code().unwrap_or_default()), |n| format!("signal {n}")),
    }
}

fn number(m: &Value, key: &str) -> Option<u32> {
    m[key].as_u64().and_then(|n| u32::try_from(n).ok())
}

fn want(m: &Value) -> Option<Want> {
    let port = || u16::try_from(m["port"].as_u64()?).ok().filter(|n| *n > 1023 || matches!(n, 53 | 80 | 443));
    let host = || {
        let h = m["host"].as_str()?;
        (!h.is_empty() && h.len() <= 255 && !h.chars().any(|c| c.is_control() || c.is_whitespace())).then(|| h.to_owned())
    };
    Some(match m["what"].as_str()? {
        "addresses" => Want::Addresses,
        "udp" => Want::Udp(m["address"].as_str().filter(|_| m["port"] == 0)?.parse().ok()?),
        "resolve" => Want::Resolve(host()?),
        "tcp" => Want::Tcp(host()?, port()?),
        "trust" => {
            let chain = m["chain"].as_array().filter(|c| (1..=trust::MAX_CHAIN).contains(&c.len()))?;
            let plain = |c: &&str| c.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b));
            Want::Trust(host()?, port()?, chain.iter().map(|c| c.as_str().filter(plain).map(glib::base64_decode)).collect::<Option<_>>()?)
        }
        _ => return None,
    })
}

impl Want {
    fn name(&self) -> &'static str {
        match self {
            Want::Addresses => "addresses",
            Want::Udp(_) => "udp",
            Want::Resolve(_) => "resolve",
            Want::Tcp(..) => "tcp",
            Want::Trust(..) => "trust",
        }
    }

    /// Whether the request can block on a remote server.
    fn long(&self) -> bool {
        matches!(self, Want::Resolve(_) | Want::Tcp(..))
    }
}

fn ask(w: &Want, flags: u32) -> Result<Option<OwnedFd>, i32> {
    let put = |port: u16, kind: u32, text: &str| match net::ask(port.into(), kind | flags, text.as_bytes().to_vec(), false) {
        (0, Some(fd)) => Ok(fd),
        (0, None) => Err(net::FAILED),
        (code, _) => Err(code),
    };
    let fd = match w {
        Want::Addresses => text(put(0, ADDRESSES, "*")?, |l| {
            let mut p = l.split(' ');
            let (name, index, address, prefix, default) = (p.next()?, p.next()?, p.next()?, p.next()?, p.next()?);
            let good = !name.is_empty() && index.parse::<u32>().is_ok() && prefix.parse::<u8>().is_ok_and(|n| n <= 128);
            (good && matches!(default, "0" | "1") && address.parse::<IpAddr>().is_ok() && p.next().is_none()).then_some(())
        }),
        Want::Resolve(host) => text(put(0, RESOLVE, host)?, |l| l.parse::<IpAddr>().is_ok().then_some(())),
        Want::Udp(address) => {
            let fd = put(0, UDP, &address.to_string())?;
            if bound(&fd, *address) { Ok(fd) } else { Err(net::FAILED) }
        }
        Want::Tcp(host, port) => net::dial(host, *port, flags),
        Want::Trust(host, port, chain) => return if trust::trusts(host, *port, chain) { Ok(None) } else { Err(net::FAILED) },
    };
    fd.map(Some)
}

/// Read the complete list from the app before passing it to the engine through a pipe.
fn text(from: OwnedFd, good: impl Fn(&str) -> Option<()>) -> Result<OwnedFd, i32> {
    let given = read_all(from).map_err(|e| {
        log!("rtc: the app's list: {e}");
        net::FAILED
    })?;
    let lines: String = String::from_utf8_lossy(&given).lines().filter(|l| good(l).is_some()).flat_map(|l| [l, "\n"]).collect();
    pipe(lines.as_bytes()).map_err(|_| net::FAILED)
}

fn read_all(from: OwnedFd) -> io::Result<Vec<u8>> {
    let raw = from.as_raw_fd();
    unsafe { check(libc::fcntl(raw, libc::F_SETFL, libc::O_NONBLOCK))? };
    let mut file = std::fs::File::from(from);
    let (until, mut all, mut part) = (Instant::now() + TEXT_TIME, Vec::new(), [0u8; 4096]);
    loop {
        match file.read(&mut part) {
            Ok(0) => return Ok(all),
            Ok(n) if all.len() + n <= MAX_TEXT => all.extend_from_slice(&part[..n]),
            Ok(_) => return Err(refused("too long")),
            Err(e) if retry(&e) => ready(raw, libc::POLLIN, until)?,
            Err(e) => return Err(e),
        }
    }
}

fn pipe(text: &[u8]) -> io::Result<OwnedFd> {
    let mut p = [0; 2];
    check(unsafe { libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) })?;
    let (read, write) = unsafe { (OwnedFd::from_raw_fd(p[0]), OwnedFd::from_raw_fd(p[1])) };
    std::fs::File::from(write).write_all(text)?; // MAX_TEXT fits in an empty pipe
    Ok(read)
}

fn ready(fd: RawFd, events: i16, until: Instant) -> io::Result<()> {
    let left = until.saturating_duration_since(Instant::now()).as_millis() as i32;
    let mut p = libc::pollfd { fd, events, revents: 0 };
    match unsafe { libc::poll(&mut p, 1, left) } {
        0 => Err(io::ErrorKind::TimedOut.into()),
        n => check(n).map(drop).or_else(|e| if retry(&e) { Ok(()) } else { Err(e) }),
    }
}

/// Verify that the app returned a UDP socket bound to the requested address.
fn bound(fd: &OwnedFd, address: IpAddr) -> bool {
    let raw = fd.as_raw_fd();
    let option = |name: i32| {
        let (mut v, mut len) = (-1i32, 4 as libc::socklen_t);
        let r = unsafe { libc::getsockopt(raw, libc::SOL_SOCKET, name, (&raw mut v).cast(), &mut len) };
        if r == 0 { v } else { -1 }
    };
    let domain = option(libc::SO_DOMAIN);
    let udp = option(libc::SO_TYPE) == libc::SOCK_DGRAM && option(libc::SO_PROTOCOL) == libc::IPPROTO_UDP;
    if !udp || domain != if address.is_ipv4() { libc::AF_INET } else { libc::AF_INET6 } {
        return false;
    }
    let mut a: libc::sockaddr_storage = unsafe { zeroed() };
    let mut len = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    if unsafe { libc::getsockname(raw, (&raw mut a).cast(), &mut len) } != 0 {
        return false;
    }
    let (own, port) = if address.is_ipv4() {
        let a = unsafe { &*(&raw const a).cast::<libc::sockaddr_in>() };
        (IpAddr::from(Ipv4Addr::from(u32::from_be(a.sin_addr.s_addr))), a.sin_port)
    } else {
        let a = unsafe { &*(&raw const a).cast::<libc::sockaddr_in6>() };
        (IpAddr::from(Ipv6Addr::from(a.sin6_addr.s6_addr)), a.sin6_port)
    };
    let flags = unsafe { libc::fcntl(raw, libc::F_GETFL) };
    own == address && port != 0 && flags >= 0 && unsafe { libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK) } == 0
}

/// Limit how long a reply can block when the engine stops reading.
fn answer(link: &OwnedFd, id: u64, r: Result<Option<OwnedFd>, i32>) {
    let (result, fd) = r.map_or_else(|code| (code, None), |fd| (0, fd));
    let message = json!({"answer": id, "result": result}).to_string();
    let until = Instant::now() + SEND_TIME;
    let raw = link.as_raw_fd();
    let fds: Vec<RawFd> = fd.iter().map(AsRawFd::as_raw_fd).collect();
    while let Err(e) = send_with_fds(raw, message.as_bytes(), &fds) {
        if !retry(&e) || ready(raw, libc::POLLOUT, until).is_err() {
            shut(link);
            return;
        }
    }
}

fn spawn(theirs: &OwnedFd) -> io::Result<Child> {
    let path = std::env::current_exe()?.with_file_name(NAME);
    let raw = theirs.as_raw_fd();
    let mut c = Command::new(path);
    c.env_clear().current_dir("/").stdin(Stdio::null());
    c.envs(std::env::vars_os().filter(|(k, _)| k.to_str().is_some_and(|k| k.starts_with("NEPANTLA_RTC_") || k == "LANG")));
    unsafe {
        c.pre_exec(move || {
            let kept = if raw == ENGINE_FD { libc::fcntl(raw, libc::F_SETFD, 0) } else { libc::dup2(raw, ENGINE_FD) };
            check(kept)?;
            check(libc::close_range(ENGINE_FD as u32 + 1, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as i32)).map(drop)
        });
    }
    c.spawn()
}

fn listen(link: Arc<OwnedFd>, mut child: Child) {
    let mut m = vec![0u8; MAX_MESSAGE];
    let forever = Duration::from_secs(3600);
    let (refusals, refuse) = sync_channel(MAX_REFUSALS);
    let to = link.clone();
    std::thread::spawn(move || refuse.iter().for_each(|id| answer(&to, id, Err(net::FAILED))));
    loop {
        let n = recv_with_fd(link.as_raw_fd(), &mut m).0;
        if n < 0 && retry(&io::Error::last_os_error()) {
            let waited = ready(link.as_raw_fd(), libc::POLLIN, Instant::now() + forever);
            if waited.is_err_and(|e| e.kind() != io::ErrorKind::TimedOut) {
                break;
            }
            continue;
        }
        if n <= 0 {
            break;
        }
        let (text, link, refusals) = (m[..n as usize].to_vec(), link.clone(), refusals.clone());
        on_main(move |r| r.heard(&link, &refusals, &text));
    }
    let until = Instant::now() + END_TIME;
    let mut status = child.try_wait();
    while matches!(status, Ok(None)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
        status = child.try_wait();
    }
    if matches!(status, Ok(None)) {
        let _ = child.kill();
        status = child.wait().map(Some);
    }
    let status = status.ok().flatten();
    on_main(move |r| r.ended(&link, status));
}
