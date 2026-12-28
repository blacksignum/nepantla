// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::ptr;
use std::time::{Duration, Instant};

pub const IN: u32 = libc::EPOLLIN as u32;
pub const OUT: u32 = libc::EPOLLOUT as u32;

/// Per-document limits for active and queued worker requests.
const IN_FLIGHT: usize = 64;
const ASK_TIME: Duration = Duration::from_secs(15);
const WAITING: usize = 4096;
const PIPE_MAX: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
pub enum Owner {
    Control,
    Doc(u32),
    /// Socket owned by a peer connection.
    Sock(u32, u32),
    /// Pipe carrying the response to request n.
    Pipe(u64),
}

/// Response to a worker request.
pub enum Answer {
    Failed(i64),
    Acknowledged,
    Socket(OwnedFd),
    Text(String),
}

/// Expected payload for a successful response.
#[derive(Clone, Copy, PartialEq)]
enum ReplyKind {
    Nothing,
    Socket,
    Text,
}

struct PendingRequest {
    doc: u32,
    pc: u32,
    reply_kind: ReplyKind,
    deadline: Option<Instant>,
    pipe: Option<(OwnedFd, u64, Vec<u8>)>,
}

#[derive(Default)]
struct Queue {
    active: usize,
    waiting: VecDeque<(u64, String)>,
    turns: usize,
    checks: Option<Instant>,
}

pub struct Net {
    ep: OwnedFd,
    owners: HashMap<u64, Owner>,
    next: u64,
    pending_requests: HashMap<u64, PendingRequest>,
    deadlines: BTreeSet<(Instant, u64)>,
    next_ask: u64,
    queues: HashMap<u32, Queue>,
    pub control: VecDeque<(u64, String)>,
    pub now: Instant,
}

pub fn cvt(r: isize) -> io::Result<usize> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r as usize) }
}

pub fn would_block(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted)
}

pub fn nonblocking(fd: RawFd) {
    // SAFETY: flags of a descriptor that is ours.
    unsafe {
        let f = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, f | libc::O_NONBLOCK);
        libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
    }
}

impl Net {
    pub fn new() -> io::Result<Net> {
        // SAFETY: a fresh descriptor.
        let ep = unsafe { OwnedFd::from_raw_fd(cvt(libc::epoll_create1(libc::EPOLL_CLOEXEC) as isize)? as RawFd) };
        Ok(Net {
            ep,
            owners: HashMap::new(),
            next: 1,
            pending_requests: HashMap::new(),
            next_ask: 1,
            deadlines: BTreeSet::new(),
            queues: HashMap::new(),
            control: VecDeque::new(),
            now: Instant::now(),
        })
    }

    fn apply(&self, op: i32, fd: RawFd, token: u64, events: u32) -> io::Result<()> {
        let mut e = libc::epoll_event { events, u64: token };
        // SAFETY: e outlives the call.
        cvt(unsafe { libc::epoll_ctl(self.ep.as_raw_fd(), op, fd, &mut e) } as isize).map(drop)
    }
    pub fn watch(&mut self, fd: &OwnedFd, owner: Owner) -> io::Result<u64> {
        nonblocking(fd.as_raw_fd());
        let token = self.next;
        self.next += 1;
        self.apply(libc::EPOLL_CTL_ADD, fd.as_raw_fd(), token, IN)?;
        self.owners.insert(token, owner);
        Ok(token)
    }
    pub fn change(&self, fd: &OwnedFd, token: u64, events: u32) {
        let _ = self.apply(libc::EPOLL_CTL_MOD, fd.as_raw_fd(), token, events);
    }
    /// Unregister the descriptor before closing it.
    pub fn unwatch(&mut self, fd: &OwnedFd, token: u64) {
        let _ = self.apply(libc::EPOLL_CTL_DEL, fd.as_raw_fd(), token, 0);
        self.owners.remove(&token);
    }
    pub fn owner(&self, token: u64) -> Option<Owner> {
        self.owners.get(&token).copied()
    }

    pub fn wait(&mut self, out: &mut Vec<(u64, u32)>, until: Option<Instant>) {
        let mut ev = [libc::epoll_event { events: 0, u64: 0 }; 64];
        // Round up the timeout to avoid waking before the timer expires.
        let until = until.into_iter().chain(self.deadlines.first().map(|d| d.0)).min();
        let ms = until.map_or(-1, |t| {
            t.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000).min(60_000) as i32
        });
        // SAFETY: the array outlives the call.
        let n = unsafe { libc::epoll_wait(self.ep.as_raw_fd(), ev.as_mut_ptr(), ev.len() as i32, ms) };
        self.now = Instant::now();
        out.clear();
        for e in ev.iter().take(n.max(0) as usize) {
            out.push((e.u64, e.events));
        }
    }

    /// Submit a request on behalf of a connection. Return None if the document has reached its request limit.
    pub fn ask(&mut self, doc: u32, pc: u32, mut what: Value) -> Option<u64> {
        let q = self.queues.entry(doc).or_default();
        if q.waiting.len() >= WAITING {
            return None;
        }
        let n = self.next_ask;
        self.next_ask = self.next_ask.checked_add(1)?;
        let reply_kind = match what["what"].as_str() {
            Some("addresses" | "resolve") => ReplyKind::Text,
            Some("trust") => ReplyKind::Nothing,
            _ => ReplyKind::Socket,
        };
        what["ask"] = json!(n);
        what["doc"] = json!(doc);
        self.pending_requests.insert(n, PendingRequest { doc, pc, reply_kind, deadline: None, pipe: None });
        if q.active < IN_FLIGHT {
            q.active += 1;
            self.dispatch(n, what.to_string());
        } else {
            q.waiting.push_back((n, what.to_string()));
        }
        Some(n)
    }

    fn dispatch(&mut self, n: u64, message: String) {
        if let Some(a) = self.pending_requests.get_mut(&n) {
            let end = self.now + ASK_TIME;
            a.deadline = Some(end);
            self.deadlines.insert((end, n));
            self.control.push_back((n, message));
        }
    }

    pub fn pending(&self, n: u64) -> bool {
        self.pending_requests.contains_key(&n)
    }

    fn finish(&mut self, n: u64) -> Option<PendingRequest> {
        let a = self.pending_requests.remove(&n)?;
        if let Some(end) = a.deadline {
            self.deadlines.remove(&(end, n));
        }
        if let Some((fd, token, _)) = &a.pipe {
            self.unwatch(fd, *token);
        }
        if let Some(q) = self.queues.get_mut(&a.doc) {
            match q.waiting.pop_front() {
                Some((id, message)) => self.dispatch(id, message),
                None => q.active -= 1,
            }
        }
        Some(a)
    }

    pub fn expire(&mut self) -> Option<(u32, u32, u64)> {
        let &(_, n) = self.deadlines.first().filter(|d| d.0 <= self.now)?;
        let a = self.finish(n)?;
        Some((a.doc, a.pc, n))
    }

    /// Process the worker's reply to request n. Return the connection ID once the response is complete.
    pub fn answered(&mut self, n: u64, result: i64, fd: Option<OwnedFd>) -> Option<(u32, u32, Answer)> {
        let ask = self.pending_requests.get_mut(&n)?;
        if ask.deadline.is_none() || ask.pipe.is_some() {
            return None;
        }
        let (doc, pc, reply_kind) = (ask.doc, ask.pc, ask.reply_kind);
        let answer = match fd {
            _ if result == 0 && reply_kind == ReplyKind::Nothing => Answer::Acknowledged,
            Some(fd) if result == 0 && reply_kind == ReplyKind::Text => {
                if let Ok(token) = self.watch(&fd, Owner::Pipe(n)) {
                    if let Some(ask) = self.pending_requests.get_mut(&n) {
                        ask.pipe = Some((fd, token, Vec::new()));
                    }
                    return self.pipe(n);
                }
                Answer::Failed(7)
            }
            Some(fd) if result == 0 => Answer::Socket(fd),
            _ => Answer::Failed(if result == 0 { 7 } else { result }),
        };
        self.finish(n)?;
        Some((doc, pc, answer))
    }

    /// Read the response pipe for request n until EOF.
    pub fn pipe(&mut self, n: u64) -> Option<(u32, u32, Answer)> {
        let ask = self.pending_requests.get_mut(&n)?;
        let (fd, _, text) = ask.pipe.as_mut()?;
        let mut buf = [0u8; 4096];
        let complete = loop {
            // SAFETY: buf outlives the call.
            match cvt(unsafe { libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) }) {
                Ok(0) => break true,
                Ok(k) if text.len() + k <= PIPE_MAX => text.extend_from_slice(&buf[..k]),
                Err(e) if would_block(&e) => return None,
                _ => break false,
            }
        };
        let ask = self.finish(n)?;
        if !complete {
            return Some((ask.doc, ask.pc, Answer::Failed(7)));
        }
        let (_, _, text) = ask.pipe?;
        Some((ask.doc, ask.pc, Answer::Text(String::from_utf8_lossy(&text).into_owned())))
    }

    /// Cancel outstanding requests when the document closes.
    pub fn forget(&mut self, doc: u32) {
        self.queues.remove(&doc);
        let gone: Vec<u64> = self.pending_requests.iter().filter(|(_, a)| a.doc == doc).map(|(n, _)| *n).collect();
        for n in gone {
            self.finish(n);
        }
        self.control.push_back((0, json!({"gone": doc}).to_string()));
    }

    pub fn turns(&mut self, doc: u32) -> &mut usize {
        &mut self.queues.entry(doc).or_default().turns
    }

    pub fn checks(&mut self, doc: u32) -> &mut Option<Instant> {
        &mut self.queues.entry(doc).or_default().checks
    }
}

/// Receive a SEQPACKET message and return at most one file descriptor. Ok(None) indicates EOF.
pub fn recv(fd: &OwnedFd, buf: &mut [u8]) -> io::Result<Option<(usize, Option<OwnedFd>)>> {
    let mut iov = libc::iovec { iov_base: buf.as_mut_ptr().cast(), iov_len: buf.len() };
    let mut space = [0u64; 16];
    // SAFETY: every pointer refers to a local that outlives the calls; the control buffer is aligned and large enough.
    unsafe {
        let mut m: libc::msghdr = std::mem::zeroed();
        m.msg_iov = &mut iov;
        m.msg_iovlen = 1;
        m.msg_control = space.as_mut_ptr().cast();
        m.msg_controllen = size_of_val(&space) as _;
        let n = cvt(libc::recvmsg(fd.as_raw_fd(), &mut m, libc::MSG_DONTWAIT | libc::MSG_CMSG_CLOEXEC))?;
        let mut got = None;
        let mut c = libc::CMSG_FIRSTHDR(&m);
        while !c.is_null() {
            if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                let data = libc::CMSG_DATA(c).cast::<RawFd>();
                let count = ((*c).cmsg_len as usize - libc::CMSG_LEN(0) as usize) / size_of::<RawFd>();
                for i in 0..count {
                    got = Some(OwnedFd::from_raw_fd(ptr::read_unaligned(data.add(i))));
                }
            }
            c = libc::CMSG_NXTHDR(&m, c);
        }
        if n == 0 {
            return Ok(None);
        }
        if m.msg_flags & libc::MSG_TRUNC != 0 {
            return Err(io::Error::from_raw_os_error(libc::EMSGSIZE));
        }
        Ok(Some((n, got)))
    }
}

pub fn send(fd: &OwnedFd, data: &[u8]) -> io::Result<usize> {
    // SAFETY: data outlives the call.
    cvt(unsafe {
        libc::send(fd.as_raw_fd(), data.as_ptr().cast(), data.len(), libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL)
    })
}

pub fn read(fd: &OwnedFd, buf: &mut [u8]) -> io::Result<usize> {
    // SAFETY: buf outlives the call.
    cvt(unsafe { libc::recv(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT) })
}

fn to_c(a: SocketAddr) -> (libc::sockaddr_storage, libc::socklen_t) {
    // SAFETY: all-zero is a valid sockaddr_storage, which is large and aligned enough for both families.
    unsafe {
        let mut s: libc::sockaddr_storage = std::mem::zeroed();
        let len = match a {
            SocketAddr::V4(a) => {
                let p = &mut *(&raw mut s).cast::<libc::sockaddr_in>();
                p.sin_family = libc::AF_INET as _;
                p.sin_port = a.port().to_be();
                p.sin_addr.s_addr = u32::from_ne_bytes(a.ip().octets());
                size_of::<libc::sockaddr_in>()
            }
            SocketAddr::V6(a) => {
                let p = &mut *(&raw mut s).cast::<libc::sockaddr_in6>();
                p.sin6_family = libc::AF_INET6 as _;
                p.sin6_port = a.port().to_be();
                p.sin6_addr.s6_addr = a.ip().octets();
                p.sin6_scope_id = a.scope_id();
                size_of::<libc::sockaddr_in6>()
            }
        };
        (s, len as _)
    }
}

fn from_c(s: &libc::sockaddr_storage) -> Option<SocketAddr> {
    // SAFETY: the family says which of the two layouts the kernel wrote.
    unsafe {
        match i32::from(s.ss_family) {
            libc::AF_INET => {
                let p = &*(&raw const *s).cast::<libc::sockaddr_in>();
                Some(SocketAddr::new(IpAddr::from(p.sin_addr.s_addr.to_ne_bytes()), u16::from_be(p.sin_port)))
            }
            libc::AF_INET6 => {
                let p = &*(&raw const *s).cast::<libc::sockaddr_in6>();
                let ip = std::net::Ipv6Addr::from(p.sin6_addr.s6_addr);
                Some(SocketAddr::new(ip.to_ipv4_mapped().map_or(IpAddr::V6(ip), IpAddr::V4), u16::from_be(p.sin6_port)))
            }
            _ => None,
        }
    }
}

pub fn send_to(fd: &OwnedFd, data: &[u8], to: SocketAddr) -> io::Result<usize> {
    let (s, len) = to_c(to);
    // SAFETY: both buffers outlive the call.
    cvt(unsafe {
        libc::sendto(
            fd.as_raw_fd(),
            data.as_ptr().cast(),
            data.len(),
            libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL,
            (&raw const s).cast(),
            len,
        )
    })
}

pub fn recv_from(fd: &OwnedFd, buf: &mut [u8]) -> io::Result<(usize, Option<SocketAddr>)> {
    // SAFETY: the buffers outlive the call and len says how much of s there is.
    unsafe {
        let mut s: libc::sockaddr_storage = std::mem::zeroed();
        let mut len = size_of_val(&s) as libc::socklen_t;
        let n = cvt(libc::recvfrom(
            fd.as_raw_fd(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            libc::MSG_DONTWAIT,
            (&raw mut s).cast(),
            &mut len,
        ))?;
        Ok((n, from_c(&s)))
    }
}

pub fn local_addr(fd: &OwnedFd) -> Option<SocketAddr> {
    // SAFETY: s outlives the call and len says how much of it there is.
    unsafe {
        let mut s: libc::sockaddr_storage = std::mem::zeroed();
        let mut len = size_of_val(&s) as libc::socklen_t;
        cvt(libc::getsockname(fd.as_raw_fd(), (&raw mut s).cast(), &mut len) as isize).ok()?;
        from_c(&s)
    }
}

/// Disable Nagle's algorithm to avoid delaying small request and response packets.
pub fn no_delay(fd: &OwnedFd) {
    let one = 1i32;
    // SAFETY: the value outlives the call.
    unsafe { libc::setsockopt(fd.as_raw_fd(), libc::IPPROTO_TCP, libc::TCP_NODELAY, (&raw const one).cast(), 4) };
}

/// Request larger socket buffers, subject to system limits.
pub fn buffers(fd: &OwnedFd, bytes: i32) {
    for what in [libc::SO_RCVBUF, libc::SO_SNDBUF] {
        // SAFETY: the option value outlives the call.
        unsafe {
            libc::setsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, what, (&raw const bytes).cast(), 4);
        }
    }
}

/// Reset the CPU watchdog. SIGPROF terminates the process if it consumes 20 seconds of CPU time without a reset.
pub fn alive() {
    let t = libc::timeval { tv_sec: 20, tv_usec: 0 };
    let it = libc::itimerval { it_interval: t, it_value: t };
    // SAFETY: SIGPROF keeps its default action, which ends the process.
    unsafe { libc::syscall(libc::SYS_setitimer, libc::ITIMER_PROF, &raw const it, 0usize) };
}

pub const SOON: Duration = Duration::from_millis(20);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_does_not_spend_the_deadline() {
        let mut net = Net::new().unwrap();
        let mut ask = || net.ask(1, 2, json!({"what": "tcp"})).unwrap();
        let first = ask();
        for _ in 1..IN_FLIGHT {
            ask();
        }
        let waiting = ask();
        assert!(net.answered(waiting, 7, None).is_none());
        net.now += ASK_TIME;
        assert_eq!(net.expire(), Some((1, 2, first)));
        assert_eq!(net.pending_requests[&waiting].deadline, Some(net.now + ASK_TIME));
        assert!(net.answered(first, 7, None).is_none());
        assert_eq!(net.queues[&1].active, IN_FLIGHT);
        net.forget(1);
        assert!(net.deadlines.is_empty() && net.pending_requests.is_empty());
    }

    #[test]
    fn numbers_do_not_wrap() {
        let mut net = Net::new().unwrap();
        net.next_ask = u32::MAX as u64;
        for n in [u32::MAX as u64, u32::MAX as u64 + 1] {
            assert_eq!(net.ask(1, 2, json!({"what": "udp"})), Some(n));
            assert!(matches!(net.answered(n, 7, None), Some((1, 2, Answer::Failed(7)))));
        }
        net.next_ask = u64::MAX;
        assert!(net.ask(1, 2, json!({"what": "udp"})).is_none());
        assert_eq!(net.queues[&1].active, 0);
    }

    #[test]
    fn unfinished_resolve_wakes_epoll() {
        let mut net = Net::new().unwrap();
        let n = net.ask(1, 2, json!({"what": "resolve"})).unwrap();
        let (reader, _writer) = std::io::pipe().unwrap();
        assert!(net.answered(n, 0, Some(reader.into())).is_none());
        let (fd, token, _) = net.pending_requests[&n].pipe.as_ref().unwrap();
        assert!(net.owner(*token).is_some() && fd.as_raw_fd() >= 0);
        let token = *token;
        net.deadlines.clear();
        let end = Instant::now() + Duration::from_millis(10);
        net.pending_requests.get_mut(&n).unwrap().deadline = Some(end);
        net.deadlines.insert((end, n));
        net.wait(&mut Vec::new(), Some(end + Duration::from_secs(1)));
        assert!(net.now < end + Duration::from_millis(500));
        assert_eq!(net.expire(), Some((1, 2, n)));
        assert!(net.owner(token).is_none() && net.deadlines.is_empty());
        assert_eq!(net.queues[&1].active, 0);
    }
}
