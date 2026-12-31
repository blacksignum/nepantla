// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::io;
use std::net::IpAddr;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::supply::{Given, MAIN, NO_NETWORK, Outcome, REDIRECTED, THIRD_PARTY, Who};
use crate::sw::{self, Answer, Mode, Source};
use crate::{coded, identity, local, net, supply, traffic, trust, watch};

const PURPOSE: &str = "sec-fetch-dest";
const PLAYER: &str = "Icy-MetaData"; // Only the player's requests carry it.
const CHUNK: usize = 64 * 1024;
const MAX_HEAD: usize = 256 * 1024;
const WHOLE: usize = 256 * 1024;
const STACK: usize = 512 * 1024;
const HANDSHAKE_S: u32 = 30;
const REFUSAL: &[u8] = b"Nepantla\r\n\r\n";
const HIDDEN: [&str; 7] = ["cookie", "host", "connection", "accept-encoding", "content-length", "transfer-encoding", "proxy-connection"];
const DROPPED: [&str; 9] = [
    "content-type", "content-length", "content-encoding", "transfer-encoding", "connection", "keep-alive", "set-cookie",
    "strict-transport-security", "trailer",
];

static TRUSTED: LazyLock<Mutex<HashSet<(String, Vec<u8>)>>> = LazyLock::new(Mutex::default);
static FORGOTTEN: AtomicU32 = AtomicU32::new(0);
static SECURE: LazyLock<Mutex<HashMap<String, (Instant, bool)>>> = LazyLock::new(Mutex::default);
const MAX_SECURE: usize = 4096;
const MAX_AGE: u64 = 365 * 86400;

#[derive(Clone, Copy, PartialEq)]
enum Length {
    None,
    Exact(u64),
    Chunked,
    Close,
}

pub struct Head {
    raw: Vec<u8>,
    first: String,
    headers: Vec<(String, String)>,
}

enum Origin {
    Page(u64, u32),
    ServiceWorker,
    Old,
    Unmarked,
}

struct Stream {
    fd: RawFd,
    io: gio::IOStream,
    input: gio::PollableInputStream,
    output: gio::OutputStream,
    pollable: gio::PollableOutputStream,
    buffer: Vec<u8>,
}

fn other(e: glib::Error) -> io::Error {
    let kind = match e.kind::<gio::IOErrorEnum>() {
        Some(gio::IOErrorEnum::WouldBlock) => io::ErrorKind::WouldBlock,
        Some(gio::IOErrorEnum::BrokenPipe | gio::IOErrorEnum::NotConnected) => io::ErrorKind::BrokenPipe,
        _ if e.matches(gio::TlsError::Eof) => io::ErrorKind::UnexpectedEof,
        _ => io::ErrorKind::Other,
    };
    io::Error::new(kind, e.message().to_owned())
}

fn poll(p: &mut [libc::pollfd]) -> io::Result<()> {
    loop {
        if unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, -1) } >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

fn pollfd(fd: RawFd, events: i16) -> libc::pollfd {
    libc::pollfd { fd, events, revents: 0 }
}

impl Stream {
    fn new(io: gio::IOStream, fd: RawFd) -> Option<Stream> {
        let output = io.output_stream();
        Some(Stream {
            fd,
            input: io.input_stream().dynamic_cast().ok()?,
            pollable: output.clone().dynamic_cast().ok()?,
            output,
            io,
            buffer: Vec::new(),
        })
    }

    fn try_fill(&mut self) -> io::Result<usize> {
        let from = self.buffer.len();
        self.buffer.resize(from + CHUNK, 0);
        let r = self.input.read_nonblocking(&mut self.buffer[from..], gio::Cancellable::NONE).map_err(other);
        self.buffer.truncate(from + *r.as_ref().unwrap_or(&0) as usize);
        r.map(|n| n as usize)
    }

    fn fill(&mut self, watch: Option<RawFd>) -> io::Result<usize> {
        loop {
            match self.try_fill() {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                r => return r,
            }
            let mut p = [pollfd(self.fd, libc::POLLIN), pollfd(watch.unwrap_or(-1), libc::POLLRDHUP)];
            poll(&mut p)?;
            if p[1].revents != 0 && p[0].revents == 0 {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
        }
    }

    fn fail(&self) {
        let nowhere = libc::sockaddr { sa_family: libc::AF_UNSPEC as libc::sa_family_t, sa_data: [0; 14] };
        unsafe { libc::connect(self.fd, &nowhere, std::mem::size_of_val(&nowhere) as libc::socklen_t) };
    }

    fn give(&self, b: &[u8]) -> io::Result<()> {
        net::carried();
        self.output.write_all(b, gio::Cancellable::NONE).map_err(other).and_then(|(_, e)| e.map_or(Ok(()), |e| Err(other(e))))
    }

    fn head(&mut self, watch: Option<RawFd>) -> io::Result<Option<Head>> {
        let mut seen = 0;
        let end = loop {
            if let Some(i) = self.buffer[seen..].windows(4).position(|w| w == b"\r\n\r\n") {
                break seen + i + 4;
            }
            seen = self.buffer.len().saturating_sub(3);
            if self.buffer.len() > MAX_HEAD {
                return Err(io::ErrorKind::InvalidData.into());
            }
            match self.fill(watch) {
                Ok(0) if self.buffer.is_empty() => return Ok(None),
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof && self.buffer.is_empty() => return Ok(None),
                Err(e) => return Err(e),
            }
        };
        let raw: Vec<u8> = self.buffer.drain(..end).collect();
        let text = String::from_utf8_lossy(&raw).into_owned();
        let mut lines = text.split("\r\n");
        let first = lines.next().unwrap_or_default().to_owned();
        let headers = lines.filter_map(|l| l.split_once(':')).map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned())).collect();
        Ok(Some(Head { raw, first, headers }))
    }

    fn line(&mut self, watch: Option<RawFd>) -> io::Result<Vec<u8>> {
        loop {
            if let Some(i) = self.buffer.iter().position(|b| *b == b'\n') {
                return Ok(self.buffer.drain(..=i).collect());
            }
            if self.buffer.len() > MAX_HEAD || self.fill(watch)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        }
    }

    fn pass(&mut self, mut left: u64, to: Option<&Stream>, watch: Option<RawFd>) -> io::Result<()> {
        while left > 0 {
            if self.buffer.is_empty() && self.fill(watch)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let n = self.buffer.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            if let Some(to) = to {
                to.give(&self.buffer[..n])?;
            }
            self.buffer.drain(..n);
            left -= n as u64;
        }
        Ok(())
    }

    fn body(&mut self, length: Length, to: Option<&Stream>, watch: Option<RawFd>) -> io::Result<()> {
        match length {
            Length::None => Ok(()),
            Length::Exact(n) => self.pass(n, to, watch),
            Length::Chunked => loop {
                let line = self.line(watch)?;
                let size = String::from_utf8_lossy(&line);
                let size = u64::from_str_radix(size.split(';').next().unwrap_or_default().trim(), 16);
                let size = size.map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
                to.map_or(Ok(()), |to| to.give(&line))?;
                if size > 0 {
                    self.pass(size.saturating_add(2), to, watch)?;
                    continue;
                }
                loop {
                    let line = self.line(watch)?;
                    to.map_or(Ok(()), |to| to.give(&line))?;
                    if line == b"\r\n" || line == b"\n" {
                        return Ok(());
                    }
                }
            },
            Length::Close => loop {
                if !self.buffer.is_empty() {
                    to.map_or(Ok(()), |to| to.give(&self.buffer))?;
                    self.buffer.clear();
                }
                match self.fill(watch) {
                    Ok(0) => return Ok(()),
                    Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                    r => r?,
                };
            },
        }
    }
}

fn named(line: &[u8], name: &str) -> bool {
    line.len() > name.len() && line[..name.len()].eq_ignore_ascii_case(name.as_bytes()) && line[name.len()] == b':'
}

impl Head {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn words(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).flat_map(|(_, v)| v.split(',').map(str::trim))
    }

    pub fn has(&self, name: &str, word: &str) -> bool {
        self.words(name).any(|w| w.eq_ignore_ascii_case(word))
    }

    pub fn status(&self) -> u32 {
        self.first.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
    }

    fn length(&self, otherwise: Length) -> Length {
        if self.has("Transfer-Encoding", "chunked") {
            return Length::Chunked;
        }
        self.get("Content-Length").and_then(|n| n.split(',').next()?.trim().parse().ok()).map_or(otherwise, Length::Exact)
    }

    pub fn purpose(&self) -> Option<&str> {
        self.get(PURPOSE).map(|v| v.split(';').next().unwrap_or_default().trim())
    }

    fn origin(&self, method: &str) -> Origin {
        let Some((_, mark)) = self.get(PURPOSE).and_then(|v| v.split_once(';')) else {
            return if self.purpose() == Some("serviceworker") { Origin::ServiceWorker } else { Origin::Unmarked };
        };
        let mark = mark.strip_prefix(supply::SECRET.as_str()).and_then(|m| m.trim_start().split_once(' '));
        let Some((page, flags)) = mark.and_then(|(p, f)| Some((p.parse::<u64>().ok()?, f.parse::<u32>().ok()?))) else { return Origin::Old };
        match flags & MAIN {
            _ if self.purpose() == Some("serviceworker") => Origin::ServiceWorker,
            0 if method == "GET" && supply::retired(page) => Origin::Old,
            _ => Origin::Page(page, flags),
        }
    }

    fn unmarked(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.raw.len());
        for line in self.raw.split_inclusive(|b| *b == b'\n') {
            let named = line.get(..PURPOSE.len()).is_some_and(|n| n.eq_ignore_ascii_case(PURPOSE.as_bytes())) && line.get(PURPOSE.len()) == Some(&b':');
            let Some(end) = line.iter().position(|b| named && *b == b';') else {
                out.extend_from_slice(line);
                continue;
            };
            let kept = line[..end].trim_ascii_end();
            if kept.len() > PURPOSE.len() + 1 {
                out.extend_from_slice(kept);
                out.extend_from_slice(b"\r\n");
            }
        }
        out
    }

    pub fn with(&self, dropped: &[&str], added: &str) -> Vec<u8> {
        let whole = self.unmarked();
        let mut out = Vec::with_capacity(whole.len() + added.len());
        for line in whole.split_inclusive(|b| *b == b'\n').filter(|l| !dropped.iter().any(|d| named(l, d))) {
            out.extend_from_slice(if line == b"\r\n" { added.as_bytes() } else { b"" });
            match sw::unsigned(line) {
                Some(l) => out.extend_from_slice(&l),
                None => out.extend_from_slice(line),
            }
        }
        out
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.io.close(gio::Cancellable::NONE);
    }
}

fn shown(head: &Head) -> Vec<(String, String)> {
    let hidden = |n: &str| HIDDEN.iter().chain([&PLAYER]).any(|h| n.eq_ignore_ascii_case(h)) || n.to_ascii_lowercase().starts_with("sec-");
    let repeated = |n: &str| sw::conditional(head) && sw::CONDITIONS.iter().any(|c| n.eq_ignore_ascii_case(c));
    let clean = |v: &str| sw::agent(v).to_owned();
    let agent = |n: &str| n.eq_ignore_ascii_case("user-agent");
    // Chromium's player always asks for a part.
    let part = (head.get(PLAYER).is_some() && head.get("Range").is_none()).then(|| ("Range".to_owned(), "bytes=0-".to_owned()));
    let given = head.headers.iter().filter(|(n, _)| !hidden(n) && !repeated(n));
    given.map(|(n, v)| (n.clone(), if agent(n) { clean(v) } else { v.clone() })).chain(part).collect()
}

fn foreign(head: &Head, url: &str) -> bool {
    let origin = head.get("Origin");
    let unsaid = if head.get("Sec-Fetch-Site") == Some("cross-site") { "null" } else { url };
    let from = origin.or_else(|| head.get("Referer")).unwrap_or(unsaid);
    head.purpose() != Some("document") && supply::refuse_third(from, url, origin.is_none())
}

fn without(raw: &[u8], name: &str) -> Vec<u8> {
    raw.split_inclusive(|b| *b == b'\n').filter(|l| !named(l, name)).flatten().copied().collect()
}

fn moved(r: &Request, status: u32, to: Option<&str>) {
    match r.head.purpose() {
        _ if r.worker => sw::sent_on(&r.url, r.head, status, to),
        None => sw::passed_on(&r.url, status, to),
        Some(_) if r.flags & MAIN == 0 => sw::turns(&r.url, &r.who, status, to),
        _ => {}
    }
}

struct Talk {
    host: String,
    port: u16,
    clear: bool,
    client: Stream,
    server: Option<Stream>,
    used: bool,
    sure: bool,
    trusted: u32,
    lacking: bool,
    shown: Option<u32>,
    unseen: bool,
    spoiled: bool,
    lent: bool,
}

struct Request<'a> {
    head: &'a Head,
    method: String,
    url: String,
    who: Who,
    flags: u32,
    upgrade: bool,
    worker: bool,
    third: bool,
    mode: Mode,
}

enum Trouble {
    Client,
    Server(i32, &'static str),
}

const BROKEN: Trouble = Trouble::Client;
const RESET: Trouble = Trouble::Server(-6, "net::ERR_CONNECTION_RESET");
const UNSHOWN: Trouble = Trouble::Server(-11, "net::ERR_BAD_SSL_CLIENT_AUTH_CERT");
const NO_ANSWER: Trouble = Trouble::Server(-1, "net::ERR_EMPTY_RESPONSE");

fn aborted(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::ConnectionAborted
}

fn can_repeat(method: &str, length: Length) -> bool {
    length == Length::None && matches!(method, "GET" | "HEAD" | "OPTIONS")
}

impl Talk {
    fn next(&mut self) -> bool {
        let Ok(Some(head)) = self.client.head(None) else { return false };
        let mut words = head.first.split(' ');
        let (method, target) = (words.next().unwrap_or_default().to_owned(), words.next().unwrap_or_default());
        let upgrade = head.has("Upgrade", "websocket");
        let scheme = match (upgrade, self.clear) {
            (false, true) => "http",
            (false, false) => "https",
            (true, true) => "ws",
            (true, false) => "wss",
        };
        let named = head.get("Host").unwrap_or(&self.host);
        if !self.mine(named) {
            log!("intercept: a request for another host was refused");
            return false;
        }
        let url = format!("{scheme}://{named}{target}");
        let preflight = method == "OPTIONS" && head.get("Access-Control-Request-Method").is_some();
        let marked = matches!(head.origin(&method), Origin::Page(..) | Origin::Old);
        let turn = || sw::turned(&url).map(|who| if supply::view_offline(who.view) { (who, NO_NETWORK) } else { (who, 0) });
        let turned = if preflight && !marked { turn().or_else(|| sw::asker(&head, &url)) } else { None };
        let source = match &turned {
            Some(_) => Some(Source::Preflight),
            None => (!marked).then(|| sw::source(&head, &method, &url, upgrade)),
        };
        if source == Some(Source::Replay) {
            let _ = self.client.give(REFUSAL);
            return false;
        }
        let origin = head.origin(&method);
        if matches!(origin, Origin::Page(_, flags) if flags & REDIRECTED != 0) {
            sw::turned(&url);
        }
        if let Origin::Page(page, _) = origin {
            sw::came(&head, &url, page);
        }
        let silent = matches!(origin, Origin::ServiceWorker);
        let (who, flags) = match origin {
            Origin::Page(page, flags) if flags & MAIN == 0 && supply::retired(page) => (None, flags),
            Origin::Page(page, flags) => (supply::page(page), flags),
            Origin::ServiceWorker => (None, 0),
            Origin::Old => {
                let _ = self.client.give(REFUSAL);
                return false;
            }
            Origin::Unmarked => (head.get("Origin").filter(|_| preflight).and_then(supply::from), 0),
        };
        let (worker, theirs) = (source == Some(Source::Worker), source == Some(Source::Preflight));
        let (who, flags) = match (source, turned) {
            (None, _) => (who, flags),
            (_, Some((who, flags))) => (Some(who), flags),
            _ if theirs => (who, if head.get("Origin").is_some_and(supply::barred) { NO_NETWORK } else { 0 }),
            _ => (None, 0),
        };
        let third = if marked { flags & THIRD_PARTY != 0 } else { foreign(&head, &url) };
        let mut r = Request { head: &head, method, url, who: who.unwrap_or_default(), flags, upgrade, worker, third, mode: Mode::Usual };
        supply::settle(r.who.view, &r.url);
        if silent {
            supply::note(r.who.view, &r.url, |f| f.silent = true);
        }
        if theirs && self.lent {
            self.server = None;
        }
        if worker && sw::wanted() {
            match sw::ask(&r.url, &r.method, shown(&head), self.client.fd) {
                Answer::Given(g) => return self.client.body(head.length(Length::None), None, None).is_ok() && self.write(&r, g).is_ok(),
                Answer::Failed => return self.refuse(&r, -1, "net::ERR_FAILED"),
                Answer::Settings(m) => r.mode = m,
            }
            if let Some(unchanged) = r.mode.kept(&head) {
                return self.client.give(unchanged).is_ok();
            }
            if r.mode == Mode::OnlyCache {
                return self.refuse(&r, -1, "net::ERR_CACHE_MISS");
            }
        }
        let app_only = flags & MAIN != 0 && supply::take_app_only(r.who.view, &r.url);
        if (r.who.asks || app_only) && !upgrade && flags & REDIRECTED == 0 {
            match supply::request(&r.who, &r.url, &r.method, &shown(&head), flags & MAIN != 0, Some(self.client.fd)) {
                Outcome::Given(g) => return self.client.body(head.length(Length::None), None, None).is_ok() && self.write(&r, g).is_ok(),
                Outcome::Failed(code, name) => return self.refuse(&r, code, name),
                Outcome::Nothing if app_only => return self.refuse(&r, -1, "net::ERR_FAILED"),
                Outcome::Nothing => {}
            }
        }
        if self.clear && !upgrade && secure(&self.host) {
            let _ = self.upgrade(&r);
            return false;
        }
        if let Some(unchanged) = sw::unchanged(&r.url, &head).filter(|_| r.mode == Mode::Usual) {
            return self.client.give(&unchanged).is_ok();
        }
        match self.forward(&r) {
            Ok(keep) => keep,
            Err(Trouble::Client) => false,
            Err(Trouble::Server(code, name)) => self.refuse(&r, code, name),
        }
    }

    fn mine(&self, named: &str) -> bool {
        let port = if self.clear { 80 } else { 443 };
        let (host, port) = match named.rsplit_once(':') {
            Some((h, p)) if !p.ends_with(']') => (h, p.parse().unwrap_or(0)),
            _ => (named, port),
        };
        let host = host.trim_matches(['[', ']']);
        let same = match (host.parse::<IpAddr>(), self.host.parse::<IpAddr>()) {
            (Ok(a), Ok(b)) => a == b,
            _ => host.eq_ignore_ascii_case(&self.host),
        };
        same && port == self.port
    }

    fn upgrade(&self, r: &Request) -> io::Result<()> {
        let host = r.head.get("Host").unwrap_or(&self.host);
        let to = format!("https://{host}{}", r.head.first.split(' ').nth(1).unwrap_or("/"));
        moved(r, 307, Some(&to));
        let mut out = format!("HTTP/1.1 307 Internal Redirect\r\nLocation: {to}\r\nContent-Length: 0\r\n");
        if let Some(o) = r.head.get("Origin") {
            out += &format!("Access-Control-Allow-Origin: {o}\r\nAccess-Control-Allow-Credentials: true\r\n");
        }
        self.client.give((out + "Connection: close\r\n\r\n").as_bytes())
    }

    fn refuse(&self, r: &Request, code: i32, name: &'static str) -> bool {
        if r.worker {
            supply::note(r.who.view, &r.url, |f| f.silent = true);
        } else {
            supply::note(r.who.view, &r.url, |f| f.failure = Some((code, name)));
        }
        let _ = self.client.give(REFUSAL);
        false
    }

    fn write(&mut self, r: &Request, mut g: Given) -> io::Result<()> {
        let fetched = r.head.purpose() == Some("empty");
        let player = r.head.get(PLAYER).is_some() && matches!(g.status, 200 | 206);
        let part = r.head.get("Range").filter(|_| player);
        let last = part.and_then(supply::last);
        let extent = if player { g.extent(last) } else { None };
        let more = last.is_none() && extent.is_some_and(|(end, size)| end < size);
        if player {
            (g.status, g.phrase) = if part.is_some() { (206, "Partial Content".to_owned()) } else { (200, "OK".to_owned()) };
        }
        let mut out = format!("HTTP/1.1 {} {}\r\n", g.status, g.phrase);
        let charset = Some(&g.charset).filter(|c| !c.is_empty() && !g.mime.contains(';') && !(fetched && c.eq_ignore_ascii_case("utf-8")));
        let mut added = false;
        let written = g.mime.starts_with("text/") || g.mime.contains("xml") || g.mime.contains("javascript") || g.mime.contains("json");
        if !g.mime.is_empty() {
            let charset = charset.filter(|_| written).map(|c| format!("; charset={c}")).unwrap_or_default();
            added = !charset.is_empty();
            out += &format!("Content-Type: {}{charset}\r\n", g.mime);
        }
        let mut cached = g.status == 410;
        let mut no_store = false;
        for (name, value) in &g.headers {
            if !DROPPED.iter().any(|d| name.eq_ignore_ascii_case(d)) && !(player && name.eq_ignore_ascii_case("content-range")) {
                cached |= ["cache-control", "expires", "last-modified", "etag"].iter().any(|c| name.eq_ignore_ascii_case(c));
                no_store |= name.eq_ignore_ascii_case("cache-control") && value.split(',').any(|w| w.trim().eq_ignore_ascii_case("no-store"));
                out += &format!("{name}: {value}\r\n");
            }
        }
        out += if cached && !no_store { "Cache-Control: no-store\r\n" } else { "" };
        out += "Client-Via: shouldInterceptRequest\r\n";
        supply::note(r.who.view, &r.url, |f| {
            f.phrase = Some(g.phrase.clone());
            f.own = true;
            f.added = added;
        });
        let watch = Some(self.client.fd);
        let mut start = Vec::new();
        let mut broken = None;
        let ended = loop {
            if start.len() > WHOLE || !g.body.ready() {
                break false;
            }
            match g.body.next(watch) {
                Ok(Some(b)) => start.extend_from_slice(&b),
                Ok(None) => break true,
                Err(e) if aborted(&e) => return Err(e),
                Err(e) => {
                    broken = Some(e);
                    break false;
                }
            }
        };
        let whole = ended && !more;
        let (mut from, mut read) = (g.from, g.from + start.len() as u64);
        let size = if whole && last.is_none() { Some(read) } else { extent.map(|(_, size)| size) };
        let end = if whole { Some(read) } else if more { size } else { extent.map(|(end, _)| end).filter(|end| read <= *end) };
        if let (Some(_), Some(end), Some(size)) = (part, end.filter(|end| *end > from), size) {
            out += &format!("Content-Range: bytes {from}-{}/{size}\r\n", end - 1);
        }
        let empty = r.method == "HEAD" || matches!(g.status, 204 | 304);
        if whole || empty {
            out += &format!("Content-Length: {}\r\n\r\n", start.len());
            let mut out = out.into_bytes();
            out.extend_from_slice(if empty { &[] } else { &start });
            return self.client.give(&out);
        }
        if let Some(end) = end {
            out += &format!("Content-Length: {}\r\n", end - from); // The player seeks by it, although the chunks tell the end.
        }
        out += "Transfer-Encoding: chunked\r\n\r\n";
        self.client.give(out.as_bytes())?;
        let mut piece = Some(start);
        while let Some(b) = piece {
            if !b.is_empty() {
                let mut chunk = format!("{:x}\r\n", b.len()).into_bytes();
                chunk.extend_from_slice(&b);
                chunk.extend_from_slice(b"\r\n");
                self.client.give(&chunk)?;
            }
            if let Some(e) = broken.take() {
                return self.cut(r, &g, e);
            }
            piece = match g.body.next(watch) {
                Ok(None) if more && size.is_some_and(|size| read < size) => {
                    let next = if read > from { self.following(r, read) } else { None };
                    let Some(next) = next else { return self.cut(r, &g, io::ErrorKind::UnexpectedEof.into()) };
                    (from, g.body) = (read, next.body);
                    Some(Vec::new())
                }
                Ok(b) => b,
                Err(e) => return self.cut(r, &g, e),
            };
            read += piece.as_ref().map_or(0, |b| b.len() as u64);
        }
        self.client.give(b"0\r\n\r\n")
    }

    /// An app may hand a long video in parts, and the player does not ask for the next one by itself.
    fn following(&self, r: &Request, from: u64) -> Option<Given> {
        let mut headers = shown(r.head);
        headers.retain(|(n, _)| !n.eq_ignore_ascii_case("range"));
        headers.push(("Range".to_owned(), format!("bytes={from}-")));
        match supply::request(&r.who, &r.url, &r.method, &headers, false, Some(self.client.fd)) {
            Outcome::Given(g) if matches!(g.status, 200 | 206) && g.from == from => Some(g),
            _ => None,
        }
    }

    fn cut(&self, r: &Request, g: &Given, e: io::Error) -> io::Result<()> {
        if !aborted(&e) && !r.worker {
            let document = r.flags & MAIN != 0 && r.method == "GET" && r.head.get("Range").is_none()
                && g.status == 200 && g.mime.split(';').next().is_some_and(|m| m.trim().eq_ignore_ascii_case("text/html"));
            if document && e.kind() == io::ErrorKind::UnexpectedEof {
                supply::interrupted(r.who.view, &r.url);
            }
            supply::note(r.who.view, &r.url, |f| f.failure = Some((-1, "net::ERR_FAILED")));
            log!("intercept: the app's content ended early: {e}");
        }
        Err(e)
    }

    fn connect(&mut self, r: &Request) -> Result<(), Trouble> {
        let mut issuers = if self.clear { None } else { identity::asking(&self.host, self.port) };
        loop {
            let known = issuers.is_some();
            let era = identity::era();
            let cancelled = || left(self.client.fd) || identity::era() != era;
            let own = issuers.and_then(|i| identity::choose(r.who.view, &self.host, self.port, i, cancelled));
            if known && cancelled() {
                return Err(BROKEN);
            }
            issuers = self.open(r, own.as_ref(), known.then_some(era))?;
            (self.shown, self.unseen) = (known.then_some(era), r.who.view == 0);
            let Some(i) = &issuers else { return Ok(()) };
            identity::asks(&self.host, self.port, i.clone());
        }
    }

    fn open(&mut self, r: &Request, own: Option<&gio::TlsCertificate>, selected: Option<u32>) -> Result<Option<Vec<Vec<u8>>>, Trouble> {
        let flags = (if self.clear { net::CLEAR } else { 0 }) | if r.flags & NO_NETWORK != 0 { net::BLOCKED } else { 0 } | if r.worker { net::WORKER } else { 0 };
        let fail = |code| {
            let (code, name) = net::name(code);
            Trouble::Server(code, name)
        };
        let wait = watch::waits("app connection");
        let fd = net::dial(&self.host, self.port, flags).map_err(fail)?;
        drop(wait);
        let raw = fd.as_raw_fd();
        let socket = gio::Socket::from_fd(fd).map_err(|_| fail(net::FAILED))?;
        let base = socket.connection_factory_create_connection();
        (self.used, self.lacking, self.lent) = (false, false, r.worker);
        if self.clear {
            self.server = Stream::new(base.upcast(), raw);
            return Ok(None);
        }
        let bad = Trouble::Server(-11, "net::ERR_SSL_PROTOCOL_ERROR");
        let Ok(tls) = gio::TlsClientConnection::new(&base, Some(&gio::NetworkAddress::new(&self.host, self.port))) else { return Err(bad) };
        tls.set_advertised_protocols(["http/1.1"]);
        if trust::guarded() {
            tls.set_database(gio::TlsDatabase::NONE);
        }
        let opening = if let Some(c) = own {
            let guard = identity::begin(&socket, selected.ok_or(BROKEN)?).ok_or(BROKEN)?;
            tls.set_certificate(c);
            Some(guard)
        } else {
            None
        };
        let request = identity::Request::new();
        tls.set_interaction(Some(&request));
        let (url, view, host) = (r.url.clone(), r.who.view, place(&self.host, self.port, r.upgrade));
        let (client, worker, name) = (self.client.fd, r.worker, self.host.clone());
        let forgotten = FORGOTTEN.load(Ordering::SeqCst);
        let doubted = Arc::new(AtomicBool::new(false));
        let judged = Rc::new(Cell::new(None));
        let (doubt, word) = (doubted.clone(), judged.clone());
        let judge = Rc::new(move |c: &gio::TlsCertificate, errors| {
            let errors = match trust::review(trust::question(&name, c), errors) {
                Ok(errors) => errors,
                Err(e) => {
                    word.set(Some(Err(e)));
                    return false;
                }
            };
            let fine = errors.is_empty() || {
                doubt.store(true, Ordering::SeqCst);
                if worker { accepted(&host, &traffic::bytes(c)) } else { trusts(view, &url, &host, c, errors, client) }
            };
            word.set(Some(Ok(fine)));
            fine
        });
        let first = judge.clone();
        tls.connect_accept_certificate(move |_, c, errors| first(c, errors));
        socket.set_timeout(HANDSHAKE_S);
        let mut shaken = tls.handshake(gio::Cancellable::NONE);
        drop(opening);
        socket.set_timeout(0);
        if selected.is_some_and(|e| e != identity::era()) {
            return Err(BROKEN);
        }
        // A resumed session accepts the certificate without asking.
        if shaken.is_ok() && judged.get().is_none() {
            let fine = tls.peer_certificate().is_some_and(|c| judge(&c, tls.peer_certificate_errors()));
            if !fine {
                shaken = Err(glib::Error::new(gio::TlsError::BadCertificate, "refused by the app's rules"));
            }
        }
        if let Some(Err((code, name))) = judged.get() {
            return Err(Trouble::Server(code, name));
        }
        let lacking = shaken.as_ref().is_err_and(|e| e.matches(gio::TlsError::CertificateRequired));
        self.lacking = lacking || request.made();
        if selected.is_none() && judged.get() != Some(Ok(false)) && self.lacking && tls.peer_certificate().is_some() {
            return Ok(Some(tls.accepted_cas().iter().map(|i| i.to_vec()).collect()));
        }
        let certificate = tls.peer_certificate().map(|c| traffic::bytes(&c));
        if let Err(e) = shaken {
            log!("intercept: handshake: {}", coded(&e));
            if left(client) {
                return Err(BROKEN);
            }
            if supply::fact(r.who.view, &r.url).is_some_and(|f| f.dropped) {
                return Err(Trouble::Server(-11, "net::ERR_SSL_PROTOCOL_ERROR"));
            }
            return Err(match e.kind::<gio::IOErrorEnum>() {
                _ if e.matches(gio::TlsError::Eof) || e.message().contains("non-properly terminated") => Trouble::Server(-6, "net::ERR_CONNECTION_CLOSED"),
                _ if lacking || request.made() && own.is_none() && e.message().ends_with("TLS alert: Handshake failed") => UNSHOWN,
                Some(gio::IOErrorEnum::BrokenPipe) => RESET,
                Some(gio::IOErrorEnum::TimedOut) => Trouble::Server(-8, "net::ERR_TIMED_OUT"),
                _ => bad,
            });
        }
        (self.sure, self.trusted) = (!doubted.load(Ordering::SeqCst), forgotten);
        if let Some(c) = &certificate {
            supply::seen(&self.host, self.port, c.clone());
        }
        self.server = Stream::new(tls.upcast(), raw);
        Ok(None)
    }

    fn send(&mut self, r: &Request, length: Length) -> Result<Head, Trouble> {
        let mut body = false;
        if r.flags & NO_NETWORK != 0 {
            self.server = None;
        }
        loop {
            let stale = self.server.as_ref().is_some_and(|s| {
                let mut p = [pollfd(s.fd, libc::POLLIN | libc::POLLRDHUP)];
                unsafe { libc::poll(p.as_mut_ptr(), 1, 0) != 0 }
            });
            let forgotten = self.shown.is_some_and(|e| e != identity::era());
            let unasked = self.lacking && self.unseen && r.who.view != 0;
            let doubtful = !self.clear && !self.sure && self.trusted != FORGOTTEN.load(Ordering::SeqCst);
            if stale || forgotten || unasked || doubtful || self.server.is_none() {
                self.server = None;
                self.connect(r)?;
            }
            if self.shown.is_some_and(|e| e != identity::era()) {
                return Err(BROKEN);
            }
            let again = self.used && !body && can_repeat(&r.method, length);
            let Some(server) = &mut self.server else { return Err(RESET) };
            let first = !std::mem::replace(&mut self.used, true);
            let given = server.give(&r.mode.out(r.head, r.third.then_some("cookie")));
            if given.is_ok() && length != Length::None {
                body = true;
                match self.client.body(length, Some(server), None) {
                    Err(e) if aborted(&e) || e.kind() == io::ErrorKind::UnexpectedEof => return Err(BROKEN),
                    Err(_) => self.spoiled = true,
                    Ok(()) => {}
                }
            }
            let _wait = watch::waits("server answer");
            match server.head(Some(self.client.fd)) {
                Ok(Some(h)) => return Ok(h),
                Err(e) if aborted(&e) => return Err(BROKEN),
                _ if again => self.server = None,
                Ok(None) | Err(_) if self.lacking && first => return Err(UNSHOWN),
                Ok(None) => return Err(NO_ANSWER),
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(NO_ANSWER),
                Err(_) => return Err(RESET),
            }
        }
    }

    fn forward(&mut self, r: &Request) -> Result<bool, Trouble> {
        let mut answer = self.send(r, r.head.length(Length::None))?;
        let watch = Some(self.client.fd);
        loop {
            let status = answer.status();
            let phrase = answer.first.splitn(3, ' ').nth(2).unwrap_or_default().to_owned();
            if let Some(rule) = answer.get("Strict-Transport-Security").filter(|_| self.sure && !self.clear) {
                learn(&self.host, rule);
            }
            if status >= 400 {
                supply::note(r.who.view, &r.url, |f| f.phrase = Some(phrase));
            }
            moved(r, status, answer.get("Location"));
            let kept = sw::stored(&r.url, &r.method, r.worker, r.head, &answer);
            let raw = kept.as_ref().map_or(&answer.raw, |k| &k.raw);
            let given = if r.third { self.client.give(&without(raw, "set-cookie")) } else { self.client.give(raw) };
            given.map_err(|_| BROKEN)?;
            let Some(server) = &mut self.server else { return Err(RESET) };
            if status == 101 {
                let _ = tunnel(&mut self.client, server);
                return Ok(false);
            }
            if (100..200).contains(&status) {
                answer = server.head(watch).ok().flatten().ok_or(BROKEN)?;
                continue;
            }
            let bare = r.method == "HEAD" || matches!(status, 204 | 304);
            let length = if bare { Length::None } else { answer.length(Length::Close) };
            let wait = watch::waits("server body");
            let sent = server.body(length, Some(&self.client), watch);
            drop(wait);
            sw::delivered(kept, sent.is_ok());
            if sent.is_err() {
                self.client.fail();
                return Err(BROKEN);
            }
            let old = answer.first.starts_with("HTTP/1.0") && !answer.has("Connection", "keep-alive");
            if old || length == Length::Close || answer.has("Connection", "close") {
                self.server = None;
            }
            return Ok(length != Length::Close && !self.spoiled);
        }
    }
}

fn tunnel(a: &mut Stream, b: &mut Stream) -> io::Result<()> {
    let mut open = [true, true];
    loop {
        let mut p = [pollfd(a.fd, 0), pollfd(b.fd, 0)];
        let mut moved = false;
        for i in 0..2 {
            let (from, to) = if i == 0 { (&mut *a, &*b) } else { (&mut *b, &*a) };
            if from.buffer.is_empty() && open[i] {
                match from.try_fill() {
                    Ok(0) => open[i] = false,
                    Ok(_) => moved = true,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => p[i].events |= libc::POLLIN,
                    Err(e) => return Err(e),
                }
            }
            if !from.buffer.is_empty() {
                match to.pollable.write_nonblocking(&from.buffer, gio::Cancellable::NONE).map_err(other) {
                    Ok(n) => {
                        from.buffer.drain(..n as usize);
                        moved = true;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => p[1 - i].events |= libc::POLLOUT,
                    Err(e) => return Err(e),
                }
            }
        }
        if (!open[0] && a.buffer.is_empty()) || (!open[1] && b.buffer.is_empty()) {
            return Ok(());
        }
        if !moved {
            poll(&mut p)?;
        }
    }
}

pub fn place(host: &str, port: u16, socket: bool) -> String {
    format!("{} {port} {socket}", host.to_ascii_lowercase())
}

pub fn trust(host: &str, certificate: Vec<u8>) {
    TRUSTED.lock().unwrap_or_else(PoisonError::into_inner).insert((host.to_owned(), certificate));
}

pub fn forget_trust() {
    TRUSTED.lock().unwrap_or_else(PoisonError::into_inner).clear();
    FORGOTTEN.fetch_add(1, Ordering::SeqCst);
}

fn rules() -> MutexGuard<'static, HashMap<String, (Instant, bool)>> {
    SECURE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn learn(host: &str, rule: &str) {
    let mut words = rule.split(';').map(|w| w.trim().to_ascii_lowercase());
    let below = words.clone().any(|w| w == "includesubdomains");
    let age = words.find_map(|w| w.strip_prefix("max-age")?.trim_start().strip_prefix('=')?.trim().trim_matches('"').parse::<u64>().ok());
    let Some(age) = age.filter(|_| host.parse::<IpAddr>().is_err()) else { return };
    let (mut known, host) = (rules(), host.trim_end_matches('.').to_ascii_lowercase());
    if age == 0 {
        known.remove(&host);
    } else if known.len() < MAX_SECURE || known.contains_key(&host) {
        known.insert(host, (Instant::now() + Duration::from_secs(age.min(MAX_AGE)), below));
    }
}

fn secure(host: &str) -> bool {
    let (known, host, now) = (rules(), host.trim_end_matches('.').to_ascii_lowercase(), Instant::now());
    let mut name = host.as_str();
    loop {
        if known.get(name).is_some_and(|(until, below)| *until > now && (*below || name.len() == host.len())) {
            return true;
        }
        let Some((_, rest)) = name.split_once('.') else { return false };
        name = rest;
    }
}

pub fn left(client: RawFd) -> bool {
    let mut p = [pollfd(client, libc::POLLRDHUP)];
    unsafe { libc::poll(p.as_mut_ptr(), 1, 0) > 0 }
}

fn accepted(place: &str, certificate: &[u8]) -> bool {
    let host = |p: &str| p.split(' ').next().map(str::to_owned);
    TRUSTED.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|(p, c)| c == certificate && host(p) == host(place))
}

fn trusts(view: u32, url: &str, host: &str, c: &gio::TlsCertificate, errors: gio::TlsCertificateFlags, client: RawFd) -> bool {
    let bytes = traffic::bytes(c);
    if TRUSTED.lock().unwrap_or_else(PoisonError::into_inner).contains(&(host.to_owned(), bytes.clone())) {
        return true;
    }
    let (reply, answer) = channel();
    let (uri, asked) = (url.to_owned(), bytes.clone());
    glib::MainContext::default().invoke(move || traffic::doubts(view, &uri, asked, errors, reply));
    let wait = watch::waits("certificate decision");
    let allowed = answer.recv().unwrap_or(false);
    drop(wait);
    if left(client) {
        return false;
    }
    if allowed {
        trust(host, bytes);
    } else {
        supply::note(view, url, |f| f.dropped = true);
    }
    allowed
}

fn talk(client: OwnedFd, host: String, port: u16, clear: bool) -> Option<()> {
    let raw = client.as_raw_fd();
    let base = gio::Socket::from_fd(client).ok()?.connection_factory_create_connection();
    let client = if clear {
        Stream::new(base.upcast(), raw)?
    } else {
        if !local::allow(&host) {
            return None;
        }
        let tls = gio::TlsServerConnection::new(&base, Some(&local::certificate()?)).ok()?;
        tls.set_advertised_protocols(["http/1.1"]);
        if let Err(e) = tls.handshake(gio::Cancellable::NONE) {
            log!("intercept: local handshake: {}", coded(&e));
            return None;
        }
        Stream::new(tls.upcast(), raw)?
    };
    let mut t = Talk { host, port, clear, client, server: None, used: false, sure: false, trusted: 0, lacking: false, shown: None, unseen: false, spoiled: false, lent: false };
    while t.next() {}
    Some(())
}

pub fn serve(client: OwnedFd, host: String, port: u16, clear: bool) {
    net::LIVE.fetch_add(1, Ordering::SeqCst);
    let made = std::thread::Builder::new().name("intercept".to_owned()).stack_size(STACK).spawn(move || {
        talk(client, host, port, clear);
        net::LIVE.fetch_sub(1, Ordering::SeqCst);
    });
    if let Err(e) = made {
        net::LIVE.fetch_sub(1, Ordering::SeqCst);
        log!("intercept: {e}");
    }
}

#[test]
fn retries_only_safe_requests_without_a_body() {
    for method in ["GET", "HEAD", "OPTIONS"] {
        assert!(can_repeat(method, Length::None));
        assert!(!can_repeat(method, Length::Chunked));
        assert!(!can_repeat(method, Length::Exact(3)));
    }
    for method in ["POST", "PATCH", "DELETE", "PUT", "CUSTOM"] {
        assert!(!can_repeat(method, Length::None), "{method}");
    }
}
