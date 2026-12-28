// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

mod cert;
mod codecs;
mod doc;
mod ice;
mod media;
mod net;
mod pc;
mod sandbox;
mod sdp;
mod stats;
mod stun;
mod trust;
mod turn;

use doc::Doc;
use net::{Answer, IN, Net, OUT, Owner};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::os::fd::{FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

pub const MAX_SECTIONS: usize = 256;
const MAX_DOCS: usize = 512;
/// Close the largest document when the engine exceeds its memory budget.
const MEMORY: usize = 768 << 20;
const IDLE: Duration = Duration::from_secs(60);

pub fn random(buf: &mut [u8]) {
    let mut at = 0;
    while at < buf.len() {
        // SAFETY: the slice outlives the call.
        let n = unsafe { libc::getrandom(buf[at..].as_mut_ptr().cast(), buf.len() - at, 0) };
        // Key generation requires a working source of randomness.
        assert!(n > 0 || net::would_block(&std::io::Error::last_os_error()), "getrandom");
        at += n.max(0) as usize;
    }
}

pub fn base64(data: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() { SET[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Only enable dependency logs on request. Malformed network packets can otherwise flood the log.
struct Log {
    crates: bool,
}

impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata) -> bool {
        self.crates || m.target().starts_with("nepantla_rtc")
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("nepantla-rtc {} {}: {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

struct Engine {
    net: Net,
    control: OwnedFd,
    control_token: u64,
    control_out: bool,
    docs: HashMap<u32, Doc>,
    /// Connections ready to run.
    dirty: BTreeSet<(u32, u32)>,
    timers: BTreeSet<(Instant, u32, u32)>,
    /// Documents with pending writes.
    touched: BTreeSet<u32>,
}

impl Engine {
    /// Return false when the worker disconnects.
    fn control(&mut self, buf: &mut [u8]) -> bool {
        loop {
            let (n, fd) = match net::recv(&self.control, buf) {
                Ok(Some(x)) => x,
                Ok(None) => return false,
                Err(e) if net::would_block(&e) => return true,
                Err(_) => return false,
            };
            let Ok(v) = serde_json::from_slice::<Value>(&buf[..n]) else { continue };
            let num = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
            if let Some(n) = v["answer"].as_u64() {
                if let Some((doc, pc, a)) = self.net.answered(n, v["result"].as_i64().unwrap_or(7), fd) {
                    self.answer(doc, pc, n, a);
                }
            } else if let (Some(id), Some(fd)) = (num("doc"), fd) {
                if self.docs.len() < MAX_DOCS
                    && !self.docs.contains_key(&id)
                    && let Some(d) = Doc::new(&mut self.net, id, fd)
                {
                    self.docs.insert(id, d);
                } else {
                    self.net.forget(id);
                }
            }
        }
    }

    fn answer(&mut self, doc: u32, pc: u32, n: u64, a: Answer) {
        if let Some(d) = self.docs.get_mut(&doc) {
            d.answer(&mut self.net, pc, n, a);
            self.dirty.insert((doc, pc));
        }
    }

    fn close(&mut self, id: u32) {
        if let Some(d) = self.docs.remove(&id) {
            for (pc, s) in &d.pcs {
                if let Some(t) = s.armed {
                    self.timers.remove(&(t, id, *pc));
                }
            }
            let heavy = d.weight() > 8 << 20;
            d.close(&mut self.net);
            self.touched.remove(&id);
            if heavy {
                // SAFETY: gives free pages back to the system.
                unsafe { libc::malloc_trim(0) };
            }
        }
    }

    fn event(&mut self, token: u64, events: u32, buf: &mut [u8]) -> bool {
        match self.net.owner(token) {
            Some(Owner::Control) => {
                if events & !OUT != 0 && !self.control(buf) {
                    return false;
                }
            }
            Some(Owner::Doc(id)) => {
                self.touched.insert(id);
                if events & !OUT == 0 {
                    return true;
                }
                let Some(d) = self.docs.get_mut(&id) else { return true };
                let dirty = &mut self.dirty;
                if let Err(why) = d.readable(&mut self.net, buf, &mut |pc| {
                    dirty.insert((id, pc));
                }) {
                    if !why.is_empty() {
                        log::warn!("document {id} closed: {why}");
                    }
                    self.close(id);
                }
            }
            Some(Owner::Sock(doc, pc)) => {
                if let Some(d) = self.docs.get_mut(&doc) {
                    d.with_pc(&mut self.net, pc, |p, net, _| p.readable(net, token, events));
                    self.dirty.insert((doc, pc));
                }
            }
            Some(Owner::Pipe(n)) => {
                if let Some((doc, pc, a)) = self.net.pipe(n) {
                    self.answer(doc, pc, n, a);
                }
            }
            None => {}
        }
        true
    }

    fn timers(&mut self) {
        while let Some(&(t, doc, pc)) = self.timers.first().filter(|t| t.0 <= self.net.now) {
            self.timers.remove(&(t, doc, pc));
            if let Some(d) = self.docs.get_mut(&doc) {
                if let Some(s) = d.pcs.get_mut(&pc) {
                    s.armed = None;
                }
                d.with_pc(&mut self.net, pc, |p, net, _| p.expired(net));
                self.dirty.insert((doc, pc));
            }
        }
    }

    fn memory(&mut self) {
        // SAFETY: only reads the allocator's counters.
        let m = unsafe { libc::mallinfo2() };
        if m.uordblks + m.hblkhd > MEMORY
            && let Some(id) = self.docs.iter().max_by_key(|(_, d)| d.weight()).map(|(id, _)| *id)
        {
            log::error!("document {id} closed: {} MiB in use", (m.uordblks + m.hblkhd) >> 20);
            self.close(id);
        }
    }

    fn drive(&mut self) {
        for (doc, pc) in std::mem::take(&mut self.dirty) {
            let Some(d) = self.docs.get_mut(&doc) else { continue };
            self.touched.insert(doc);
            d.with_pc(&mut self.net, pc, |p, net, out| p.drive(net, out));
            if let Some(s) = d.pcs.get_mut(&pc)
                && s.armed != s.pc.wake
            {
                if let Some(t) = s.armed {
                    self.timers.remove(&(t, doc, pc));
                }
                s.armed = s.pc.wake;
                self.timers.extend(s.armed.map(|t| (t, doc, pc)));
            }
        }
        for id in std::mem::take(&mut self.touched) {
            let dirty = &mut self.dirty;
            if let Some(d) = self.docs.get_mut(&id)
                && !d.flush(&self.net, &mut |pc| {
                    dirty.insert((id, pc));
                })
            {
                log::warn!("document {id} closed: it does not read");
                self.close(id);
            }
        }
        while let Some((n, m)) = self.net.control.front() {
            if *n != 0 && !self.net.pending(*n) {
                self.net.control.pop_front();
                continue;
            }
            if net::send(&self.control, m.as_bytes()).is_err_and(|e| net::would_block(&e)) {
                break;
            }
            self.net.control.pop_front();
        }
        if self.control_out == self.net.control.is_empty() {
            self.control_out = !self.control_out;
            self.net.change(&self.control, self.control_token, if self.control_out { IN | OUT } else { IN });
        }
    }
}

fn main() {
    let level = std::env::var("NEPANTLA_RTC_LOG").ok().and_then(|l| l.parse().ok());
    let _ = log::set_logger(if level.is_some() { &Log { crates: true } } else { &Log { crates: false } });
    log::set_max_level(level.unwrap_or(log::LevelFilter::Error));
    sandbox::close(level.is_some());
    std::panic::set_hook(Box::new(|p| log::error!("{p}")));
    // SAFETY: the worker leaves the control socket at 3 and nothing here has used that number.
    let control = unsafe {
        if libc::fcntl(3, libc::F_GETFD) < 0 {
            eprintln!("nepantla-rtc is started by nepantla-worker");
            std::process::exit(2);
        }
        OwnedFd::from_raw_fd(3)
    };
    let Ok(mut net) = Net::new() else { std::process::exit(2) };
    let Ok(control_token) = net.watch(&control, Owner::Control) else { std::process::exit(2) };
    let mut e = Engine {
        net,
        control,
        control_token,
        control_out: false,
        docs: HashMap::new(),
        dirty: BTreeSet::new(),
        timers: BTreeSet::new(),
        touched: BTreeSet::new(),
    };
    let mut buf = vec![0u8; 128 * 1024];
    let mut events = Vec::new();
    let mut idle = Instant::now() + IDLE;
    let mut alive = Instant::now() - IDLE;
    loop {
        if e.docs.is_empty() && e.net.now >= idle {
            std::process::exit(0);
        }
        let mut until = e.timers.first().map(|t| t.0);
        if e.docs.is_empty() {
            until = Some(until.map_or(idle, |u| u.min(idle)));
        }
        if !e.dirty.is_empty() {
            until = Some(e.net.now);
        }
        e.net.wait(&mut events, until);
        if e.net.now > alive + Duration::from_millis(500) {
            alive = e.net.now;
            net::alive();
            e.memory();
        }
        while let Some((doc, pc, n)) = e.net.expire() {
            e.answer(doc, pc, n, Answer::Failed(7));
        }
        for (token, ev) in events.drain(..) {
            if !e.event(token, ev, &mut buf) {
                std::process::exit(0);
            }
        }
        e.timers();
        e.drive();
        if !e.docs.is_empty() {
            idle = e.net.now + IDLE;
        }
    }
}
