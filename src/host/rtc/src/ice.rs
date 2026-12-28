// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use crate::net::{self, Answer, IN, Net, OUT, Owner};
use crate::stun::{self, Binding};
use crate::turn::{Link, Said, Stream, Turn};
use bytes::BytesMut;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

/// Ignore additional ICE server URLs beyond this limit.
const MAX_URLS: usize = 32;
const MAX_TURNS: usize = 2 * MAX_URLS;
const DOC_TURNS: usize = 128;
/// Rate-limit ICE checks per connection and per document because the page chooses the destinations.
/// Both limits allow an initial burst.
const CHECK: (Duration, u32) = (Duration::from_millis(25), 4);
const DOC_CHECK: (Duration, u32) = (Duration::from_millis(5), 40);
const CHECKS: usize = 1024;
/// Limit how long unanswered worker requests can delay ICE gathering.
const LONGEST: Duration = Duration::from_secs(20);
const DATAGRAMS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gathering {
    New,
    Gathering,
    Complete,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Server {
    pub url: String,
    turn: bool,
    tls: bool,
    udp: bool,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub pass: String,
}

#[derive(Clone, Debug)]
pub struct Cand {
    pub text: String,
    pub url: Option<String>,
    pub protocol: Option<&'static str>,
}

pub enum Ev {
    State(Gathering),
    Cand(Cand),
    Error { address: Option<SocketAddr>, url: String, code: u16, text: String },
}

struct Host {
    fd: OwnedFd,
    token: u64,
    addr: SocketAddr,
    /// Keep sockets from the previous generation until the ICE restart is accepted.
    current: bool,
    previous: bool,
    held: Option<(BytesMut, SocketAddr)>,
}

enum What {
    Addresses,
    Udp(IpAddr),
    Resolve(Server),
    Tcp(Server),
}

pub struct Ice {
    doc: u32,
    pc: u32,
    pub servers: Vec<Server>,
    pub relay_only: bool,
    pub state: Gathering,
    ufrag: String,
    hosts: Vec<Host>,
    bindings: Vec<Binding>,
    turns: Vec<Turn>,
    pending_requests: HashMap<u64, What>,
    /// Server requests have already been issued for this generation.
    started: bool,
    deadline: Option<Instant>,
    /// Candidates of the current generation.
    pub cands: Vec<Cand>,
    previous: Vec<Cand>,
    pub events: VecDeque<Ev>,
    /// An active candidate pair maintains the NAT mapping without separate keepalives.
    pub quiet: bool,
    checks: Checks,
}

/// Queue only the latest pending connectivity check for each address pair.
#[derive(Default)]
struct Checks {
    packets: HashMap<(SocketAddr, SocketAddr), BytesMut>,
    order: VecDeque<(SocketAddr, SocketAddr)>,
    /// Prioritize peers whose incoming checks passed validation (RFC 8445 section 7.3.1.4).
    heard: VecDeque<SocketAddr>,
    next: Option<Instant>,
    /// Reserved send time for the next check.
    slot: Option<Instant>,
}

impl Checks {
    fn push(&mut self, pair: (SocketAddr, SocketAddr), data: BytesMut) {
        let first = self.heard.contains(&pair.1);
        if !self.packets.contains_key(&pair) && self.packets.len() >= CHECKS {
            return;
        }
        let new = self.packets.insert(pair, data).is_none();
        if first && self.order.front() != Some(&pair) {
            self.order.retain(|p| *p != pair);
            self.order.push_front(pair);
        } else if new {
            self.order.push_back(pair);
        }
    }
    fn pop(&mut self) -> Option<((SocketAddr, SocketAddr), BytesMut)> {
        let pair = self.order.pop_front()?;
        Some((pair, self.packets.remove(&pair)?))
    }
    fn heard(&mut self, from: SocketAddr) {
        if !self.heard.contains(&from) {
            self.heard.truncate(15);
            self.heard.push_front(from);
        }
    }
    /// Clear pending checks but keep the reserved send slot so the rate limit still applies.
    fn clear(&mut self) {
        self.packets.clear();
        self.order.clear();
        self.heard.clear();
    }
}

/// Reserve the next send time at intervals of `every`. After an idle period, allow up to `burst` immediate sends.
fn reserve(next: &mut Option<Instant>, now: Instant, (every, burst): (Duration, u32)) -> Instant {
    let rested = now.checked_sub(every * (burst - 1)).unwrap_or(now);
    let at = next.map_or(rested, |n| n.max(rested));
    *next = Some(at + every);
    at
}

fn port_allowed(p: u16) -> bool {
    matches!(p, 53 | 80 | 443 | 1024..)
}

/// Parse a STUN or TURN URL such as `stun:host:port` or `turn:host:port?transport=tcp`. Return None for unsupported
/// URLs.
fn server(url: &str, user: &str, pass: &str) -> Option<Server> {
    let (scheme, rest) = url.split_once(':')?;
    let (turn, tls) = match scheme.to_ascii_lowercase().as_str() {
        "stun" => (false, false),
        "stuns" => (false, true),
        "turn" => (true, false),
        "turns" => (true, true),
        _ => return None,
    };
    let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, port) = if let Some(v6) = place.strip_prefix('[') {
        let (h, p) = v6.split_once(']')?;
        (h, p.strip_prefix(':'))
    } else {
        place.split_once(':').map_or((place, None), |(h, p)| (h, Some(p)))
    };
    let port = match port {
        Some(p) => p.parse().ok()?,
        None => if tls { 5349 } else { 3478 },
    };
    if host.is_empty() || host.len() > 255 || host.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let udp = match query.strip_prefix("transport=") {
        Some("udp") => true,
        Some("tcp") => false,
        _ => !tls,
    };
    Some(Server {
        url: url.to_owned(),
        turn,
        tls,
        udp,
        host: host.to_owned(),
        port,
        user: user.to_owned(),
        pass: pass.to_owned(),
    })
}

/// Read the ICE server list from the connection configuration.
pub fn servers(v: &Value) -> Vec<Server> {
    let mut out = Vec::new();
    for s in v.as_array().into_iter().flatten() {
        let text = |k: &str| s[k].as_str().unwrap_or("");
        let urls = match &s["urls"] {
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            Value::String(s) => vec![s.as_str()],
            _ => vec![],
        };
        out.extend(urls.iter().filter_map(|u| server(u, text("username"), text("credential"))));
    }
    out.truncate(MAX_URLS);
    out
}

fn foundation(kind: &str, base: IpAddr, server: &str, protocol: &str) -> u32 {
    // FNV-1a: only equality matters (RFC 8445 section 5.1.1.3).
    let text = format!("{kind} {base} {server} {protocol}");
    text.bytes().fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

impl Ice {
    pub fn new(doc: u32, pc: u32) -> Ice {
        Ice {
            doc,
            pc,
            servers: Vec::new(),
            relay_only: false,
            state: Gathering::New,
            ufrag: String::new(),
            hosts: Vec::new(),
            bindings: Vec::new(),
            turns: Vec::new(),
            pending_requests: HashMap::new(),
            started: false,
            deadline: None,
            cands: Vec::new(),
            previous: Vec::new(),
            events: VecDeque::new(),
            quiet: false,
            checks: Checks::default(),
        }
    }

    pub fn doc(&self) -> u32 {
        self.doc
    }
    pub fn ufrag(&self) -> &str {
        &self.ufrag
    }

    fn ask(&mut self, net: &mut Net, what: What, v: Value) -> bool {
        let n = net.ask(self.doc, self.pc, v);
        n.map(|n| self.pending_requests.insert(n, what)).is_some()
    }

    /// Gather candidates for new ICE credentials, reusing valid sockets and allocations.
    pub fn start(&mut self, net: &mut Net, ufrag: &str, stable: Option<&str>) {
        let advance = stable == Some(self.ufrag.as_str()) || stable == Some(ufrag);
        if advance {
            self.previous = std::mem::take(&mut self.cands);
        }
        for h in &mut self.hosts {
            if advance {
                h.previous = h.current;
            }
            h.current = false;
        }
        for t in &mut self.turns {
            if advance {
                t.previous = t.current;
            }
            t.current = false;
        }
        self.prune(net, true);
        self.ufrag = ufrag.to_owned();
        self.events.clear();
        self.cands.clear();
        self.bindings.clear();
        self.pending_requests.clear();
        self.checks.clear();
        self.started = false;
        self.deadline = Some(net.now + LONGEST);
        self.state = Gathering::Gathering;
        self.events.push_back(Ev::State(self.state));
        self.ask(net, What::Addresses, json!({"what": "addresses"}));
        self.check(net);
    }

    pub fn rollback(&mut self, net: &mut Net, stable: Option<&str>) {
        if stable == Some(&self.ufrag) {
            return;
        }
        self.ufrag = stable.unwrap_or_default().to_owned();
        self.cands = std::mem::take(&mut self.previous);
        self.pending_requests.clear();
        self.bindings.clear();
        self.events.clear();
        self.deadline = None;
        self.state = if stable.is_some() { Gathering::Complete } else { Gathering::New };
        self.events.push_back(Ev::State(self.state));
        for h in &mut self.hosts {
            h.current = h.previous;
        }
        for t in &mut self.turns {
            t.current = t.previous;
        }
        self.commit(net);
    }

    pub fn commit(&mut self, net: &mut Net) {
        self.previous.clear();
        self.prune(net, false);
    }

    fn prune(&mut self, net: &mut Net, previous: bool) {
        let hosts = &self.hosts;
        self.turns.retain_mut(|t| {
            if t.dead {
                return false;
            }
            if (previous && t.previous) || (!previous && t.current) {
                return true;
            }
            t.close(net, &mut |sock, data, to| {
                if let Some(h) = hosts.iter().find(|h| h.token == sock) {
                    let _ = net::send_to(&h.fd, data, to);
                }
            });
            *net.turns(self.doc) -= 1;
            false
        });
        self.hosts.retain(|h| {
            if (previous && h.previous) || (!previous && h.current) {
                return true;
            }
            net.unwatch(&h.fd, h.token);
            false
        });
    }

    pub fn answer(&mut self, net: &mut Net, n: u64, a: Answer) {
        let doubted = |t: &Turn| matches!(&t.link, Link::Stream(s) if s.trust_request_id == Some(n));
        if let Some(i) = self.turns.iter().position(doubted) {
            match (&mut self.turns[i].link, a) {
                (Link::Stream(s), Answer::Acknowledged) => s.trusted(),
                _ => self.turn_failed(net, i, 701, "The server's certificate is not trusted."),
            }
            self.turn(net, i, &mut |_, _, _| {});
            self.check(net);
            return;
        }
        let Some(what) = self.pending_requests.remove(&n) else { return };
        match (what, a) {
            (What::Addresses, Answer::Text(t)) => self.addresses(net, &t),
            (What::Udp(ip), Answer::Socket(fd)) => self.opened(net, ip, fd),
            (What::Resolve(s), Answer::Text(t)) => {
                let port = s.port;
                let list = t.lines().filter_map(|l| l.trim().split('%').next()?.parse::<IpAddr>().ok());
                self.resolved(net, s, list.map(|ip| SocketAddr::new(ip, port)).collect());
            }
            (What::Tcp(s), Answer::Socket(fd)) => self.connected(net, s, fd),
            (What::Resolve(s), _) => self.error(None, &s.url, 701, "Failed to resolve the server's address."),
            (What::Tcp(s), _) => self.error(None, &s.url, 701, "Failed to connect to the server."),
            (What::Addresses | What::Udp(_), Answer::Failed(e)) => log::info!("no local address: {e}"),
            _ => {}
        }
        self.after_hosts(net);
        // Process any newly started TURN allocations before checking the gathering state.
        for i in 0..self.turns.len() {
            self.turn(net, i, &mut |_, _, _| {});
        }
        self.check(net);
    }

    fn addresses(&mut self, net: &mut Net, text: &str) {
        let (mut v4, mut v6) = (false, false);
        for line in text.lines() {
            // name index address prefix default
            let f: Vec<&str> = line.split_ascii_whitespace().collect();
            let [_, _, address, _, "1"] = f[..] else { continue };
            let Some(Ok(ip)) = address.split('%').next().map(str::parse::<IpAddr>) else { continue };
            let seen = if ip.is_ipv4() { &mut v4 } else { &mut v6 };
            if std::mem::replace(seen, true) {
                continue;
            }
            if let Some(i) = self.hosts.iter().position(|h| h.addr.ip() == ip) {
                self.hosts[i].current = true;
                self.host_cand(i);
            } else {
                self.ask(net, What::Udp(ip), json!({"what": "udp", "address": address, "port": 0}));
            }
        }
    }

    fn opened(&mut self, net: &mut Net, ip: IpAddr, fd: OwnedFd) {
        let Some(port) = net::local_addr(&fd).map(|a| a.port()).filter(|p| *p != 0) else { return };
        net::buffers(&fd, 1 << 20);
        let Ok(token) = net.watch(&fd, Owner::Sock(self.doc, self.pc)) else { return };
        self.hosts.push(Host { fd, token, addr: SocketAddr::new(ip, port), current: true, previous: false, held: None });
        self.host_cand(self.hosts.len() - 1);
    }

    fn host_cand(&mut self, i: usize) {
        let addr = self.hosts[i].addr;
        if !self.relay_only {
            self.cand("host", 126, addr, addr, None, "udp");
        }
    }

    /// Defer server requests until the host sockets are ready.
    fn after_hosts(&mut self, net: &mut Net) {
        let opening = |w: &What| matches!(w, What::Addresses | What::Udp(_));
        if self.state != Gathering::Gathering || self.pending_requests.values().any(opening) {
            return;
        }
        for s in self.pending_servers() {
            if !port_allowed(s.port) || (s.tls && s.udp) || (!s.turn && (!s.udp || s.tls)) {
                self.error(None, &s.url, 701, "The server's port or transport is not supported.");
                continue;
            }
            if let Some(i) = self.turns.iter().position(|t| {
                !t.dead && t.url == s.url && t.user == s.user && t.pass == s.pass && match t.link {
                    Link::Udp(sock) => self.hosts.iter().any(|h| h.token == sock && h.current),
                    Link::Stream(_) => true,
                }
            }) {
                self.turns[i].current = true;
                self.relay_cand(i);
                continue;
            }
            if self.hosts.iter().all(|h| !h.current) {
                self.error(None, &s.url, 701, "There is no network.");
                continue;
            }
            if s.turn && !s.udp {
                let v = json!({"what": "tcp", "host": s.host, "port": s.port});
                self.ask(net, What::Tcp(s), v);
            } else if let Ok(ip) = s.host.parse::<IpAddr>() {
                let at = SocketAddr::new(ip, s.port);
                self.resolved(net, s, vec![at]);
            } else {
                let v = json!({"what": "resolve", "host": s.host});
                self.ask(net, What::Resolve(s), v);
            }
        }
    }

    /// Schedule requests to each ICE server once per generation.
    fn pending_servers(&mut self) -> Vec<Server> {
        if self.started {
            return Vec::new();
        }
        self.started = true;
        self.servers.clone()
    }

    fn resolved(&mut self, net: &mut Net, s: Server, list: Vec<SocketAddr>) {
        let mut any = false;
        if s.turn {
            if !self.has_room(net) {
                self.error(None, &s.url, 701, "TURN allocation limit reached.");
                return;
            }
            any = self.allocate(net, &s.url, &s.user, &s.pass, list);
        } else if !self.relay_only {
            for v4 in [true, false] {
                let host = self.hosts.iter().find(|h| h.current && h.addr.is_ipv4() == v4).map(|h| h.token);
                if let (Some(sock), Some(at)) = (host, list.iter().find(|a| a.is_ipv4() == v4)) {
                    // Space requests 20 ms apart to match browsers. RFC 8445 section 14.2 recommends 50 ms for Ta.
                    let after = net::SOON * self.bindings.len() as u32;
                    self.bindings.push(Binding::new(sock, *at, s.url.clone(), net.now + after));
                    any = true;
                }
            }
        } else {
            any = true;
        }
        if !any {
            self.error(None, &s.url, 701, "The server has no address that this network reaches.");
        }
    }

    fn has_room(&self, net: &mut Net) -> bool {
        self.turns.iter().filter(|t| !t.dead).count() < MAX_TURNS && *net.turns(self.doc) < DOC_TURNS
    }

    fn allocate(&mut self, net: &mut Net, url: &str, user: &str, pass: &str, mut list: Vec<SocketAddr>) -> bool {
        while !list.is_empty() {
            let at = list.remove(0);
            let Some(h) = self.hosts.iter().find(|h| h.current && h.addr.is_ipv4() == at.is_ipv4()) else { continue };
            let (link, base) = (Link::Udp(h.token), h.addr);
            if let Some(t) = Turn::new(net.now, url.into(), user.into(), pass.into(), link, at, base, list.clone()) {
                *net.turns(self.doc) += 1;
                self.turns.push(t);
                return true;
            }
        }
        false
    }

    fn connected(&mut self, net: &mut Net, s: Server, fd: OwnedFd) {
        if !self.has_room(net) {
            self.error(None, &s.url, 701, "TURN allocation limit reached.");
            return;
        }
        let base = net::local_addr(&fd).unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], 0)));
        let owner = Owner::Sock(self.doc, self.pc);
        let turn = Stream::new(net, owner, fd, s.tls.then_some((s.host.as_str(), s.port))).and_then(|st| {
            // The client only compares this address with where the bytes come from, and both are ours here.
            let server = SocketAddr::new(base.ip(), s.port);
            Turn::new(net.now, s.url.clone(), s.user.clone(), s.pass.clone(), Link::Stream(st), server, base, vec![])
        });
        match turn {
            Some(t) => {
                *net.turns(self.doc) += 1;
                self.turns.push(t);
            }
            None => self.error(Some(base), &s.url, 701, "Failed to talk to the server."),
        }
    }

    fn error(&mut self, address: Option<SocketAddr>, url: &str, code: u16, text: &str) {
        self.events.push_back(Ev::Error { address, url: url.to_owned(), code, text: text.to_owned() });
    }

    fn cand(
        &mut self,
        kind: &'static str,
        preference: u32,
        at: SocketAddr,
        base: SocketAddr,
        url: Option<&str>,
        via: &'static str,
    ) {
        // Give IPv6 a slight preference while trying both address families almost simultaneously (RFC 8421).
        let local = if at.is_ipv6() { 65535 } else { 65534 };
        let priority = (preference << 24) | (local << 8) | 255;
        let f = foundation(kind, base.ip(), url.unwrap_or(""), via);
        let mut text = format!("candidate:{f} 1 udp {priority} {} {} typ {kind}", at.ip(), at.port());
        if kind != "host" {
            // Hide the local address from the peer when the policy requires relay candidates.
            let hidden = if at.is_ipv6() { "::" } else { "0.0.0.0" };
            let (ip, port) = if self.relay_only { (hidden.to_owned(), 0) } else { (base.ip().to_string(), base.port()) };
            text += &format!(" raddr {ip} rport {port}");
        }
        text += &format!(" generation 0 ufrag {}", self.ufrag);
        if self.cands.iter().any(|c| c.text == text) {
            return;
        }
        let protocol = (kind == "relay").then_some(via);
        let c = Cand { text, url: url.map(str::to_owned), protocol };
        self.cands.push(c.clone());
        self.events.push_back(Ev::Cand(c));
    }

    fn relay_cand(&mut self, i: usize) {
        let t = &self.turns[i];
        let Some(at) = t.relayed else { return };
        let (base, url, via) = (t.base, t.url.clone(), t.protocol());
        let preference = match via {
            "udp" => 2,
            "tcp" => 1,
            _ => 0,
        };
        self.cand("relay", preference, at, base, Some(&url), via);
    }

    fn check(&mut self, net: &Net) {
        if self.state != Gathering::Gathering {
            return;
        }
        let late = self.deadline.is_some_and(|d| d <= net.now);
        let busy = !self.pending_requests.is_empty()
            || self.bindings.iter().any(|b| !b.done)
            || self.turns.iter().any(|t| t.current && t.relayed.is_none() && !t.dead);
        if !busy || late {
            self.state = Gathering::Complete;
            self.deadline = None;
            self.pending_requests.clear();
            self.events.push_back(Ev::State(self.state));
        }
    }

    /// Read a packet into `rx` with its local and remote addresses.
    pub fn readable(
        &mut self,
        net: &mut Net,
        token: u64,
        events: u32,
        mut rx: impl FnMut(SocketAddr, SocketAddr, BytesMut),
    ) {
        if let Some(i) = self.turns.iter().position(|t| matches!(&t.link, Link::Stream(s) if s.token == token)) {
            if self.turns[i].stream(net.now) {
                let mut request_limit_reached = false;
                if let Link::Stream(s) = &mut self.turns[i].link {
                    s.write(net);
                    if let Some(question) = s.doubt() {
                        s.trust_request_id = net.ask(self.doc, self.pc, question);
                        request_limit_reached = s.trust_request_id.is_none();
                    }
                }
                self.turn(net, i, &mut rx);
                if request_limit_reached {
                    self.turn_failed(net, i, 701, "Too much is asked for this page.");
                }
            } else {
                self.turn(net, i, &mut rx);
                self.turn_failed(net, i, 701, "The server closed the connection.");
            }
            self.check(net);
            return;
        }
        let Some(i) = self.hosts.iter().position(|h| h.token == token) else { return };
        if events & OUT != 0 {
            let h = &mut self.hosts[i];
            net.change(&h.fd, h.token, IN);
            if let Some((data, to)) = h.held.take() {
                let _ = net::send_to(&h.fd, &data, to);
            }
        }
        let mut buf = [0u8; 65536];
        for _ in 0..DATAGRAMS {
            let (n, from) = match net::recv_from(&self.hosts[i].fd, &mut buf) {
                Ok((n, Some(from))) => (n, from),
                Err(e) if net::would_block(&e) => break,
                // This error belongs to a previous datagram and is reported only once.
                Ok(_) | Err(_) => continue,
            };
            let m = &buf[..n];
            if !self.bindings.is_empty()
                && let Some((id, r)) = stun::response(m)
                && let Some(b) = self.bindings.iter().position(|b| b.id == id && b.server == from)
            {
                self.bound(b, r);
                self.check(net);
                continue;
            }
            if let Some(t) = self.turns.iter().position(|t| {
                t.server == from && !t.dead && matches!(t.link, Link::Udp(s) if s == token)
            }) {
                self.turns[t].datagram(net.now, m);
                self.turn(net, t, &mut rx);
                self.check(net);
                continue;
            }
            if !self.relay_only {
                rx(self.hosts[i].addr, from, BytesMut::from(m));
            }
        }
    }

    fn bound(&mut self, b: usize, r: Result<SocketAddr, (u16, String)>) {
        let Some(base) = self.hosts.iter().find(|h| h.token == self.bindings[b].sock).map(|h| h.addr) else { return };
        let (first, url) = (!self.bindings[b].done, self.bindings[b].url.clone());
        match r {
            Ok(at) if first => {
                self.bindings[b].done = true;
                self.bindings[b].next += stun::KEEPALIVE;
                // Keep one server-reflexive candidate per base address and omit redundant candidates when there is
                // no NAT (RFC 8445 section 5.1.3).
                let same = format!(" {} {} typ srflx raddr {} rport {} ", at.ip(), at.port(), base.ip(), base.port());
                if at != base && !self.cands.iter().any(|c| c.text.contains(&same)) {
                    self.cand("srflx", 100, at, base, Some(&url), "udp");
                }
            }
            Err((code, text)) if first => {
                self.bindings.swap_remove(b);
                self.error(Some(base), &url, code, &text);
            }
            _ => {}
        }
    }

    fn turn(&mut self, net: &mut Net, i: usize, rx: &mut dyn FnMut(SocketAddr, SocketAddr, BytesMut)) {
        let hosts = &self.hosts;
        let said = self.turns[i].drive(net, |sock, data, to| {
            if let Some(h) = hosts.iter().find(|h| h.token == sock) {
                let _ = net::send_to(&h.fd, data, to);
            }
        });
        for s in said {
            match s {
                Said::Relayed => {
                    if self.turns[i].current {
                        self.relay_cand(i);
                    }
                }
                Said::Failed(code, text) => self.turn_failed(net, i, code, &text),
                Said::Data(peer, data) => {
                    if let Some(at) = self.turns[i].relayed {
                        rx(at, peer, data);
                    }
                }
            }
        }
    }

    fn turn_failed(&mut self, net: &mut Net, i: usize, code: u16, text: &str) {
        let t = &mut self.turns[i];
        if t.dead {
            return;
        }
        t.close(net, &mut |_, _, _| {});
        *net.turns(self.doc) -= 1;
        if !t.current {
            return;
        }
        let (url, base, had, others) = (t.url.clone(), t.base, t.relayed.is_some(), std::mem::take(&mut t.others));
        let (user, pass) = (t.user.clone(), t.pass.clone());
        // Try the next address only on timeout. An explicit server error ends the attempt.
        if !had && (code != 701 || !self.allocate(net, &url, &user, &pass, others)) {
            self.error(Some(base), &url, code, text);
        }
    }

    /// Send an outgoing packet. On backpressure, return false and wait for the socket to become writable.
    pub fn send(&mut self, net: &mut Net, from: SocketAddr, to: SocketAddr, data: BytesMut) -> bool {
        // Send keepalives for the selected pair immediately.
        if data.len() >= 20 && data.starts_with(&[0, 1]) && !self.quiet {
            self.checks.push((from, to), data);
            self.pace(net);
            return !self.full();
        }
        if data.starts_with(&[1, 1]) {
            self.checks.heard(to);
        }
        self.transmit(net, from, to, data)
    }

    /// Send queued checks as their rate limits permit. Keep pending checks for up to `CHECKS` pairs because the
    /// library counts dropped checks as failed attempts.
    fn pace(&mut self, net: &mut Net) {
        while !self.checks.packets.is_empty() && !self.full() {
            let (now, checks) = (net.now, &mut self.checks);
            let slot = *checks.slot.get_or_insert_with(|| {
                reserve(&mut checks.next, now, CHECK).max(reserve(net.checks(self.doc), now, DOC_CHECK))
            });
            if slot > now {
                break;
            }
            checks.slot = None;
            if let Some(((from, to), data)) = checks.pop() {
                self.transmit(net, from, to, data);
            }
        }
    }

    pub fn waiting(&self) -> usize {
        self.checks.packets.len()
    }

    fn transmit(&mut self, net: &mut Net, from: SocketAddr, to: SocketAddr, data: BytesMut) -> bool {
        if let Some(h) = self.hosts.iter_mut().find(|h| h.addr == from) {
            if let Err(e) = net::send_to(&h.fd, &data, to)
                && e.kind() == std::io::ErrorKind::WouldBlock
            {
                h.held = Some((data, to));
                net.change(&h.fd, h.token, IN | OUT);
                return false;
            }
            return true;
        }
        if let Some(i) = self.turns.iter().position(|t| t.relayed == Some(from) && !t.dead) {
            self.turns[i].send(net.now, to, data);
            let hosts = &self.hosts;
            self.turns[i].flush(net, &mut |sock, data, to| {
                if let Some(h) = hosts.iter().find(|h| h.token == sock) {
                    let _ = net::send_to(&h.fd, data, to);
                }
            });
        }
        true
    }

    pub fn full(&self) -> bool {
        self.hosts.iter().any(|h| h.held.is_some())
    }

    pub fn timeout(&mut self) -> Option<Instant> {
        let quiet = self.quiet;
        let b = self.bindings.iter().filter(|b| !(b.done && quiet)).map(|b| b.next).min();
        let t = self.turns.iter_mut().filter_map(Turn::timeout).min();
        let c = self.checks.slot.filter(|_| !self.checks.packets.is_empty() && !self.full());
        [b, t, c, self.deadline].into_iter().flatten().min()
    }

    pub fn expired(&mut self, net: &mut Net, mut rx: impl FnMut(SocketAddr, SocketAddr, BytesMut)) {
        let mut i = 0;
        while i < self.bindings.len() {
            let b = &mut self.bindings[i];
            if b.next <= net.now && !(b.done && self.quiet) {
                let host = self.hosts.iter().find(|h| h.token == b.sock);
                if !b.due(net.now) || host.is_none() {
                    let b = self.bindings.swap_remove(i);
                    self.error(host.map(|h| h.addr), &b.url, 701, "STUN binding request timed out.");
                    continue;
                }
                if let Some(h) = host {
                    let _ = net::send_to(&h.fd, &b.request(), b.server);
                }
            }
            i += 1;
        }
        for i in 0..self.turns.len() {
            if self.turns[i].timeout().is_some_and(|t| t <= net.now) {
                self.turns[i].expired(net.now);
                self.turn(net, i, &mut rx);
                if self.turns[i].deadline.is_some_and(|d| d <= net.now) {
                    self.turn_failed(net, i, 701, "TURN allocate request timed out.");
                }
            }
        }
        self.turns.retain(|t| !t.dead);
        if self.quiet {
            self.checks.clear();
        }
        self.pace(net);
        self.check(net);
    }

    pub fn close(&mut self, net: &mut Net) {
        for t in &mut self.turns {
            t.current = false;
        }
        for h in &mut self.hosts {
            h.current = false;
        }
        self.prune(net, false);
        self.bindings.clear();
        self.pending_requests.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_are_spaced_by_connection_and_document() {
        let mut net = Net::new().unwrap();
        let now = net.now;
        let mut one = None;
        let at: Vec<_> = (0..6).map(|_| reserve(&mut one, now, CHECK).saturating_duration_since(now).as_millis()).collect();
        assert_eq!(at, [0, 0, 0, 0, 25, 50]);
        assert_eq!(reserve(&mut one, now + Duration::from_secs(9), CHECK), now + Duration::from_millis(8925));
        let late = (0..240).map(|_| reserve(net.checks(1), now, DOC_CHECK)).max().unwrap();
        assert_eq!(late, now + Duration::from_secs(1));
        assert!(reserve(net.checks(2), now, DOC_CHECK) <= now);
    }

    #[test]
    fn a_check_waits_and_is_not_lost() {
        let at = |n: u16| (SocketAddr::from(([127, 0, 0, 1], 1)), SocketAddr::from(([127, 0, 0, 1], n)));
        let mut net = Net::new().unwrap();
        let mut ice = Ice::new(1, 1);
        let mut check = [0u8; 20];
        check[1] = 1;
        for n in 2..12 {
            assert!(ice.send(&mut net, at(n).0, at(n).1, BytesMut::from(&check[..])));
        }
        assert_eq!(ice.waiting(), 6);
        // Replace the previous check for a pair and prioritize pairs that received valid checks.
        ice.send(&mut net, at(11).0, at(11).1, BytesMut::from(&check[..]));
        assert_eq!((ice.waiting(), ice.checks.order.front()), (6, Some(&at(6))));
        ice.send(&mut net, at(11).0, at(11).1, BytesMut::from(&[1u8, 1][..]));
        ice.send(&mut net, at(11).0, at(11).1, BytesMut::from(&check[..]));
        assert_eq!((ice.waiting(), ice.checks.order.len(), ice.checks.order.front()), (6, 6, Some(&at(11))));
        assert_eq!(ice.timeout(), Some(net.now + Duration::from_millis(25)));
        net.now += Duration::from_millis(25);
        ice.expired(&mut net, |_, _, _| {});
        assert_eq!((ice.waiting(), ice.checks.order.front()), (5, Some(&at(6))));
        // Send keepalives for the selected pair without waiting for a pacing slot.
        ice.quiet = true;
        ice.send(&mut net, at(6).0, at(6).1, BytesMut::from(&check[..]));
        assert_eq!(ice.waiting(), 5);
    }

    #[test]
    fn allocation_limits_and_release() {
        let mut net = Net::new().unwrap();
        let mut a = Ice::new(1, 1);
        let mut b = Ice::new(1, 2);
        let c = Ice::new(1, 3);
        let address = SocketAddr::from(([127, 0, 0, 1], 3478));
        for ice in [&mut a, &mut b] {
            for i in 0..MAX_TURNS {
                assert!(ice.has_room(&mut net));
                let t = Turn::new(net.now, "turn:x".into(), "u".into(), "p".into(),
                    Link::Udp(i as u64), address, address, vec![]).unwrap();
                ice.turns.push(t);
                *net.turns(1) += 1;
            }
            assert!(!ice.has_room(&mut net));
        }
        assert!(!c.has_room(&mut net));
        assert!(Ice::new(2, 1).has_room(&mut net));
        a.close(&mut net);
        assert!(c.has_room(&mut net));
        b.close(&mut net);
        assert_eq!(*net.turns(1), 0);
    }

    #[test]
    fn reads_server_urls() {
        let s = |u: &str| server(u, "u", "p").map(|s| (s.turn, s.tls, s.udp, s.host, s.port));
        assert_eq!(s("stun:a.b"), Some((false, false, true, "a.b".into(), 3478)));
        assert_eq!(s("turn:[::1]:5000?transport=tcp"), Some((true, false, false, "::1".into(), 5000)));
        assert_eq!(s("turns:x"), Some((true, true, false, "x".into(), 5349)));
        for bad in ["", "http:x", "stun:", "stun:a:b", "stun:a:99999", "turn:[::1", "stun:a b"] {
            assert_eq!(s(bad), None, "{bad}");
        }
    }
}
