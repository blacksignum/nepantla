// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use crate::net::{self, Answer, IN, Net, OUT, Owner};
use crate::pc::{Fault, Pc};
use bytes::BytesMut;
use rtc::peer_connection::certificate::RTCCertificate;
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::os::fd::OwnedFd;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::Instant;

const HEAD: usize = 8;
const BODY: usize = 61440;
/// Match Chrome's per-page connection limit.
const MAX_PCS: usize = 500;
const MAX_CERTS: usize = 1000;
/// Maximum number of bytes awaiting acknowledgment from the page.
const WINDOW: usize = 4 << 20;
const JSON_IN: usize = 1 << 20;
const DATA_MAX: usize = 262_144;
const FRAME_MAX: usize = 4 << 20;
/// Stop reading requests above OUT_FULL. Close the document if queued output exceeds OUT_DEAD.
const OUT_FULL: usize = 8 << 20;
const OUT_DEAD: usize = 64 << 20;
/// Maximum bytes queued for transmission across all data channels.
const SENDING_MAX: usize = 64 << 20;
const PACKETS_PER_TURN: usize = 16;

#[derive(Default)]
pub struct Out {
    queue: VecDeque<Vec<u8>>,
    bytes: usize,
    unconfirmed: usize,
}

impl Out {
    fn push(&mut self, kind: u8, id: u32, body: &[u8]) {
        let mut parts = body.chunks(BODY).peekable();
        let mut first = true;
        while first || parts.peek().is_some() {
            first = false;
            let part = parts.next().unwrap_or(&[]);
            let mut p = Vec::with_capacity(HEAD + part.len());
            p.extend_from_slice(&[kind, u8::from(parts.peek().is_some()), 0, 0]);
            p.extend_from_slice(&id.to_le_bytes());
            p.extend_from_slice(part);
            self.bytes += p.len();
            self.queue.push_back(p);
        }
    }
    pub fn json(&mut self, v: &Value) {
        self.push(0, 0, v.to_string().as_bytes());
    }
    pub fn data(&mut self, kind: u8, id: u32, body: &[u8]) {
        self.unconfirmed += body.len();
        self.push(kind, id, body);
    }
    pub fn frame(&mut self, t: u32, data: &[u8]) -> bool {
        if self.unconfirmed + data.len() > WINDOW || self.bytes + data.len() > WINDOW {
            return false;
        }
        self.data(4, t, data);
        true
    }
    pub fn room(&self) -> bool {
        self.unconfirmed < WINDOW && self.bytes < WINDOW
    }
}

pub struct Slot {
    pub pc: Pc,
    /// Next scheduled wake-up for this connection.
    pub armed: Option<Instant>,
}

pub struct Doc {
    id: u32,
    fd: OwnedFd,
    token: u64,
    watching: u32,
    out: Out,
    pub pcs: HashMap<u32, Slot>,
    certs: HashMap<u32, RTCCertificate>,
    next: Rc<Cell<u32>>,
    part: Option<(u8, u32, BytesMut)>,
}

fn kinds(kind: u8) -> Option<usize> {
    match kind {
        0 => Some(JSON_IN),
        1 | 2 => Some(DATA_MAX),
        3 => Some(FRAME_MAX),
        _ => None,
    }
}

impl Doc {
    pub fn new(net: &mut Net, id: u32, fd: OwnedFd) -> Option<Doc> {
        net::buffers(&fd, 4 << 20);
        let token = net.watch(&fd, Owner::Doc(id)).ok()?;
        Some(Doc {
            id,
            fd,
            token,
            watching: IN,
            out: Out::default(),
            pcs: HashMap::new(),
            certs: HashMap::new(),
            next: Rc::default(),
            part: None,
        })
    }

    /// Read a bounded batch of packets. An error closes the document and may include a protocol violation.
    pub fn readable(&mut self, net: &mut Net, buf: &mut [u8], dirty: &mut impl FnMut(u32)) -> Result<(), &'static str> {
        for _ in 0..PACKETS_PER_TURN {
            match net::recv(&self.fd, buf) {
                Ok(Some((n, _))) => self.packet(net, &buf[..n], dirty)?,
                Ok(None) => return Err(""),
                Err(e) if net::would_block(&e) => break,
                Err(e) if e.raw_os_error() == Some(libc::EMSGSIZE) => return Err("packet too large"),
                Err(_) => return Err(""),
            }
            if self.full() {
                break;
            }
        }
        Ok(())
    }

    fn packet(&mut self, net: &mut Net, p: &[u8], dirty: &mut impl FnMut(u32)) -> Result<(), &'static str> {
        let (head, body) = p.split_at_checked(HEAD).ok_or("short packet")?;
        let (kind, more, id) = (head[0], head[1] & 1 != 0, u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
        let max = kinds(kind).ok_or("unknown kind")?;
        let whole = match self.part.take() {
            Some((k, i, mut data)) => {
                if (k, i) != (kind, id) {
                    return Err("mixed parts");
                }
                if data.len() + body.len() > max {
                    return Err("message too large");
                }
                data.extend_from_slice(body);
                data
            }
            None if body.len() > max => return Err("message too large"),
            None => BytesMut::from(body),
        };
        if more {
            self.part = Some((kind, id, whole));
            return Ok(());
        }
        match kind {
            0 => {
                let v: Value = serde_json::from_slice(&whole).map_err(|_| "invalid JSON")?;
                if !v.is_object() {
                    return Err("not a request");
                }
                self.request(net, &v, dirty);
            }
            1 | 2 => {
                // Channel IDs are unique within a document, so the header omits the connection ID.
                let at = self.pcs.iter().find(|(_, s)| s.pc.has_channel(id)).map(|(n, _)| *n);
                if let Some(n) = at
                    && let Some(s) = self.pcs.get_mut(&n)
                {
                    let r = catch_unwind(AssertUnwindSafe(|| s.pc.send(id, kind == 1, whole)));
                    match r {
                        Ok(Ok(())) => dirty(n),
                        Ok(Err(())) => return Err("too much queued, or text that is not UTF-8"),
                        Err(_) => self.broke(net, n),
                    }
                }
            }
            3 => {
                let mut senders = self.pcs.iter().filter(|(_, s)| s.pc.media.sending(id)).map(|(k, _)| *k);
                if let Some(pc) = senders.next() && senders.next().is_none() {
                    self.with_pc(net, pc, |p, net, _| p.media.frame(net.now, id, whole.freeze()));
                    dirty(pc);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn request(&mut self, net: &mut Net, v: &Value, dirty: &mut impl FnMut(u32)) {
        let op = v["op"].as_str().unwrap_or("");
        let n = &v["n"];
        let pc = v["pc"].as_u64().and_then(|p| u32::try_from(p).ok()).unwrap_or(0);
        let mut extra = None;
        let done = match op {
            "consumed" => {
                let bytes = v["bytes"].as_u64().unwrap_or(0) as usize;
                self.out.unconfirmed = self.out.unconfirmed.saturating_sub(bytes);
                self.pcs.iter().filter(|(_, s)| s.pc.stalled).for_each(|(n, _)| dirty(*n));
                Ok(json!({}))
            }
            "certificate" => self.certificate(v),
            "new" => self.open(net, pc, v),
            "close" => {
                self.close_pc(net, pc);
                Ok(json!({}))
            }
            "createChannel" if self.has_channel(v) => {
                Err(Fault { name: "OperationError", message: "channel number".into(), line: None })
            }
            _ => match self.pcs.get_mut(&pc) {
                None => Err(Fault { name: "InvalidStateError", message: "The connection is closed".into(), line: None }),
                Some(s) => match catch_unwind(AssertUnwindSafe(|| {
                    let r = s.pc.op(net, op, v);
                    (r.is_err() && op.starts_with("set")).then(|| extra = Some(s.pc.after_fault()));
                    r
                })) {
                    Ok(r) => {
                        dirty(pc);
                        r
                    }
                    Err(_) => {
                        self.broke(net, pc);
                        Err(Fault { name: "OperationError", message: "The connection failed inside the engine".into(), line: None })
                    }
                },
            },
        };
        if n.is_null() {
            if let Err(f) = done {
                log::warn!("{op:.40} of {pc}: {} {}", f.name, f.message);
            }
            return;
        }
        let reply = match done {
            Ok(v) => json!({"n": n, "ok": v}),
            Err(f) => {
                let mut e = json!({"name": f.name, "message": f.message});
                if f.name == "sdp-syntax-error" {
                    e["name"] = json!("OperationError");
                    e["detail"] = json!("sdp-syntax-error");
                    e["line"] = json!(f.line);
                }
                let mut r = json!({"n": n, "error": e});
                if let Some(s) = extra {
                    r["state"] = s;
                }
                r
            }
        };
        self.out.json(&reply);
    }

    fn has_channel(&self, v: &Value) -> bool {
        v["c"].as_u64().and_then(|c| u32::try_from(c).ok()).is_some_and(|c| self.pcs.values().any(|s| s.pc.has_channel(c)))
    }

    fn open(&mut self, net: &mut Net, pc: u32, v: &Value) -> Result<Value, Fault> {
        let no = |m: &str| Err(Fault { name: "UnknownError", message: m.into(), line: None });
        if !(1..1_000_000).contains(&pc) || self.pcs.contains_key(&pc) {
            return no("connection number");
        }
        if self.pcs.len() >= MAX_PCS {
            return no("Cannot create so many PeerConnections");
        }
        let certs = v["config"]["certs"].as_array().into_iter().flatten();
        let mut certs = certs.filter_map(|c| self.certs.get(&(c.as_u64()? as u32)).cloned());
        let cert = certs.next();
        let (doc, next) = (self.id, self.next.clone());
        let made = catch_unwind(AssertUnwindSafe(|| Pc::new(next, net, doc, pc, v, cert)));
        match made {
            Ok(r) => {
                self.pcs.insert(pc, Slot { pc: r?, armed: None });
                Ok(json!({}))
            }
            Err(_) => no("The connection failed inside the engine"),
        }
    }

    fn certificate(&mut self, v: &Value) -> Result<Value, Fault> {
        let err = |name, m: String| Fault { name, message: m, line: None };
        if v["algorithm"] != "ECDSA" {
            return Err(err("NotSupportedError", "Only ECDSA P-256 keys are generated".into()));
        }
        let id = v["cert"].as_u64().unwrap_or(0) as u32;
        if !(1..1_000_000).contains(&id) || self.certs.len() >= MAX_CERTS {
            return Err(err("OperationError", "certificate number".into()));
        }
        let (c, expires) = crate::cert::make(v["expires"].as_f64().map(|e| e.max(0.0) as u64))
            .ok_or_else(|| err("OperationError", "key generation failed".into()))?;
        let prints: Vec<Value> =
            crate::cert::prints(&c).into_iter().map(|(a, v)| json!({"algorithm": a, "value": v})).collect();
        self.certs.insert(id, c);
        Ok(json!({"expires": expires, "fingerprints": prints}))
    }

    /// Isolate a panic in the WebRTC library to the affected connection.
    fn broke(&mut self, net: &mut Net, pc: u32) {
        log::error!("connection {pc} broke");
        if let Some(mut s) = self.pcs.remove(&pc) {
            s.pc.ice.close(net);
            Pc::broken(pc, &mut self.out);
        }
    }

    pub fn close_pc(&mut self, net: &mut Net, pc: u32) {
        if let Some(mut s) = self.pcs.remove(&pc)
            && catch_unwind(AssertUnwindSafe(|| s.pc.close(net))).is_err()
        {
            s.pc.ice.close(net);
        }
    }

    /// Run a callback on an existing connection and close that connection if the callback panics.
    pub fn with_pc(&mut self, net: &mut Net, pc: u32, f: impl FnOnce(&mut Pc, &mut Net, &mut Out)) {
        let Some(s) = self.pcs.get_mut(&pc) else { return };
        let out = &mut self.out;
        if catch_unwind(AssertUnwindSafe(|| f(&mut s.pc, net, out))).is_err() {
            self.broke(net, pc);
        }
    }

    pub fn answer(&mut self, net: &mut Net, pc: u32, n: u64, a: Answer) {
        self.with_pc(net, pc, |p, net, _| p.answer(net, n, a));
    }

    pub fn weight(&self) -> usize {
        self.out.bytes + self.pcs.values().map(|s| s.pc.weight()).sum::<usize>()
    }

    fn full(&self) -> bool {
        self.out.bytes > OUT_FULL || self.pcs.values().map(|s| s.pc.outstanding()).sum::<usize>() > SENDING_MAX
    }

    /// Flush queued packets and update epoll interest. Return false if the output backlog exceeds OUT_DEAD.
    pub fn flush(&mut self, net: &Net, dirty: &mut impl FnMut(u32)) -> bool {
        let before = self.out.room();
        while let Some(p) = self.out.queue.front() {
            match net::send(&self.fd, p) {
                Ok(_) => {
                    self.out.bytes -= p.len();
                    self.out.queue.pop_front();
                }
                Err(e) if net::would_block(&e) || e.raw_os_error() == Some(libc::ENOBUFS) => break,
                // The next read will detect the disconnect.
                Err(_) => break,
            }
        }
        if !before && self.out.room() {
            self.pcs.iter().filter(|(_, s)| s.pc.stalled).for_each(|(n, _)| dirty(*n));
        }
        let mut want = if self.full() { 0 } else { IN };
        if !self.out.queue.is_empty() {
            want |= OUT;
        }
        if want != self.watching {
            self.watching = want;
            net.change(&self.fd, self.token, want);
        }
        self.out.bytes <= OUT_DEAD
    }

    pub fn close(mut self, net: &mut Net) {
        for n in self.pcs.keys().copied().collect::<Vec<_>>() {
            self.close_pc(net, n);
        }
        net.unwatch(&self.fd, self.token);
        net.forget(self.id);
    }
}
