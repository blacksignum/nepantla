// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

mod history;
mod inbox;
mod negotiation;
mod payload;
mod receive;
mod send;
mod stats;

pub use inbox::Inbox;
use crate::doc::Out;
use crate::sdp::{Dir, Section};
use bytes::Bytes;
use history::History;
use negotiation::{Codec, Extensions};
use payload::Format;
use receive::Receiver;
use send::Sender;
use rtc::interceptor::{Attribute, Packet as Incoming};
use rtc::peer_connection::{RTCPeerConnection, message::{RTCMessage, TaggedRTCMessage}};
use rtc::rtp::{Header, Packet};
use rtc::rtcp::{receiver_report::ReceiverReport, sender_report::SenderReport,
    transport_feedbacks::transport_layer_nack::TransportLayerNack,
    payload_feedbacks::{picture_loss_indication::PictureLossIndication, full_intra_request::FullIntraRequest,
        receiver_estimated_maximum_bitrate::ReceiverEstimatedMaximumBitrate}};
use rtc::sansio::Protocol;
use rtc::shared::marshal::MarshalSize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type Control = Box<dyn rtc::rtcp::Packet>;
const START: u32 = 1_500_000;
fn millis(n: u64) -> Duration { Duration::from_millis(n) }

fn ticks(us: u64, hz: u32) -> u32 { (u128::from(us)*u128::from(hz)/1_000_000) as u32 }
fn ntp() -> u64 {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (d.as_secs()+2208988800)<<32 | (u64::from(d.subsec_nanos())<<32)/1_000_000_000
}
fn ntp_us(n: u64) -> u64 { ((u128::from(n)*1_000_000)>>32) as u64 }

fn unix_us(n: u64) -> u64 {
    let seconds = n>>32;
    let era = if seconds<2_208_988_800 { 1u64<<32 } else { 0 };
    ntp_us(n) + era*1_000_000 - 2_208_988_800_000_000
}

#[derive(Default)]
struct Counts {
    packets: u64, bytes: u64, repairs: u64, repair_bytes: u64,
    frames: u64, keys: u64, dropped: u64, nack: u64, pli: u64, fir: u64,
}
impl Counts {
    fn add(&mut self, n: usize, repair: bool) {
        self.packets += 1;
        self.bytes += n as u64;
        if repair { self.repairs += 1; self.repair_bytes += n as u64; }
    }
}

struct Stream {
    mid: String,
    direction: Dir,
    codecs: Vec<Codec>,
    ext: Extensions,
    tx: Vec<Sender>,
    rx: Receiver,
    event: Option<(u8, u32)>,
    announce: bool,
    enabled: u8,
}

impl Stream {
    fn options(&mut self, v: &Value) {
        for (i, s) in self.tx.iter_mut().enumerate() {
            s.options(&v[i], self.direction.send && (self.enabled & (1<<i)) != 0);
        }
    }
}

pub struct Media {
    pub inbox: Inbox,
    streams: BTreeMap<u32, Stream>,
    history: History,
    retries: VecDeque<(u32, usize, Packet)>,
    next: Option<Instant>,
    report: Option<Instant>,
    anchor: Option<(Instant, u64)>,
    local: u32,
    estimate: u32,
    remb: Option<(Instant, u32)>,
    rate_at: Option<Instant>,
    rtt: u64,
    cursor: usize,
    first_audio: Option<u64>,
    pub wake: Option<Instant>,
}

impl Media {
    pub fn new() -> Self {
        let mut b = [0; 4];
        crate::random(&mut b);
        Self { inbox: Inbox::default(), streams: BTreeMap::new(), history: History::default(), retries: VecDeque::new(), next: None,
            report: None, anchor: None, local: u32::from_ne_bytes(b)|1, estimate: START, remb: None, rate_at: None, rtt: 60, cursor: 0, first_audio: None, wake: None }
    }

    pub fn weight(&self) -> usize {
        (self.history.len()+self.retries.len())*1500+self.streams.values().map(|s|
            s.rx.memory()+s.tx.iter().map(|l| l.bytes+l.queue.len()*160).sum::<usize>()).sum::<usize>()
    }

    pub fn retain(&mut self, live: impl Fn(u32) -> bool) {
        self.streams.retain(|t, _|live(*t));
        self.retries.retain(|(t, _, _)|live(*t));
    }

    pub fn configure(&mut self, t: u32, dir: Dir, here: &Section, there: &Section, v: &Value) {
        let codecs = negotiation::codecs(there, here);
        let Some(c) = codecs.first() else { self.stop(t); return; };
        let mid = here.mid().unwrap_or("").to_string();
        let sources = negotiation::sources(here);
        let remote = negotiation::sources(there).first().copied();
        let ext = Extensions::new(here, there);
        let event = negotiation::telephone(there, here, c.rate);
        let mut old = self.streams.remove(&t);
        let changed = old.as_ref().is_none_or(|s|s.codecs.first() != Some(c));
        let mut tx = vec![];
        let accepted: Vec<&str> = there.attrs("rid").take(16).filter_map(|r|{
            let mut w = r.split_ascii_whitespace();
            let rid = w.next()?;
            (w.next() == Some("recv")).then_some(rid)
        }).collect();
        for (i, (ssrc, rtx)) in sources.into_iter().take(3).enumerate() {
            let mut l = old.as_mut().and_then(|s|s.tx.iter().position(|x|x.ssrc == ssrc).map(|j|s.tx.remove(j)))
                .unwrap_or_else(|| Sender::new(ssrc, rtx));
            l.repair = rtx;
            if changed || !dir.send { l.reset(); }
            l.rid = v[i]["rid"].as_str().filter(|r|r.len() <= 16 && r.bytes().all(|b|b.is_ascii_alphanumeric())).unwrap_or("").into();
            tx.push(l);
        }
        let enabled = if tx.len()>1 && c.format == Format::Vp8 && !accepted.is_empty() {
            tx.iter().enumerate().filter(|(_, l)|accepted.contains(&l.rid.as_str())).fold(0u8, |mask, (i, _)|mask|(1<<i))
        } else { 1 };
        if tx.len() == 1 || accepted.is_empty() { for l in &mut tx { l.rid.clear(); }}
        if tx.is_empty() && let Some(o) = &mut old { tx = std::mem::take(&mut o.tx); }
        let announce = dir.send && (changed || old.as_ref().is_none_or(|o|!o.direction.send));
        let rx = old.filter(|o| !changed && dir.recv && o.direction.recv && remote.is_none_or(|r|Some(r.0) == o.rx.ssrc))
            .map_or_else(|| Receiver::new(remote), |s|s.rx);
        let mut s = Stream { mid, direction: dir, codecs, ext, tx, rx, event, announce, enabled };
        s.options(v);
        self.retries.retain(|r|r.0 != t);
        self.streams.insert(t, s);
    }

    pub fn stop(&mut self, t: u32) {
        self.streams.remove(&t);
        self.retries.retain(|r|r.0 != t);
    }

    pub fn change(&mut self, t: u32, v: &Value, now: Instant) {
        let Some(s) = self.streams.get_mut(&t) else { return };
        match v["op"].as_str() {
            Some("needkey") if s.direction.recv && s.codecs[0].format != Format::Audio => s.rx.need = true,
            Some("dtmf") if s.direction.send && s.event.is_some() => {
                if let Some(l) = s.tx.first_mut().filter(|l|!l.paused) { l.tones(v, now); }
            }
            Some("encodings") => {
                s.options(&v["encodings"]);
                for l in &mut s.tx { l.target = None; }
            }
            Some("track") => {
                self.retries.retain(|r|r.0 != t);
                self.history.forget(|ssrc|s.tx.iter().any(|l|l.ssrc == ssrc));
                for l in &mut s.tx { l.reset(); }
                s.announce = s.direction.send;
            }
            _ => (),
        }
    }

    pub fn sending(&self, t: u32) -> bool {
        self.streams.get(&t).is_some_and(|s|s.direction.send && !s.tx.is_empty())
    }

    pub fn frame(&mut self, now: Instant, t: u32, data: Bytes) {
        if data.len() <= 16 || self.weight()+data.len()>20<<20 { return; }
        let mut f = data.as_ref();
        use bytes::Buf;
        let (stamp, flags, pt) = (f.get_u64_le(), f.get_u32_le(), f.get_u32_le());
        let Some(s) = self.streams.get_mut(&t).filter(|s|s.direction.send) else { return };
        let c = &s.codecs[0];
        // A delayed encoder can send old audio after the call connects.
        if c.format == Format::Audio && self.first_audio.is_none_or(|first| stamp < first) { return; }
        if (128..255).contains(&((flags>>16)&255)) || flags & 0xff00_00fc != 0 || pt != 0 && pt != u32::from(c.pt) || stamp>9_007_199_254_740_991 { return; }
        let i = ((flags>>8)&255) as usize;
        let Some(l) = s.tx.get_mut(i) else { return };
        l.wait(now);
        if l.frame(c, stamp, flags, data.slice(16..), &s.mid, s.ext) {
            self.anchor.get_or_insert((now, stamp));
        }
    }

    fn incoming(&mut self, now: Instant, p: Packet, out: &mut Out) {
        let h = &p.header;
        let mut dest = None;
        for (&t, s) in &self.streams {
            if !s.direction.recv { continue; }
            if s.rx.ssrc == Some(h.ssrc) || s.rx.repair == Some(h.ssrc) { dest = Some(t); break; }
            if s.rx.ssrc.is_none() && s.codecs.iter().any(|c|c.pt == h.payload_type) {
                if let Some(mid) = h.get_extension(s.ext.mid) {
                    if mid.as_ref() == s.mid.as_bytes() { dest = Some(t); break; }
                } else if dest.is_none() { dest = Some(t); }
            }
        }
        if let Some(t) = dest && let Some(s) = self.streams.get_mut(&t) {
            s.rx.input(t, now, out, p, &s.codecs, s.ext);
            if let Some(rtt) = s.rx.recovered_rtt.take() { self.rtt = (self.rtt*7+rtt)/8; }
        }
    }

    /// Target bitrate in bits per second. Apply recent REMB feedback before enforcing the 64 kbps minimum.
    fn rate(&self, now: Instant) -> u32 {
        self.remb.filter(|r|now<r.0+millis(3000)).map_or(self.estimate, |r|r.1.min(self.estimate)).max(64000)
    }

    fn control(&mut self, now: Instant, v: Vec<Control>, pc: u32, out: &mut Out) {
        let mut budget = 64;
        let rate = self.rate(now);
        for p in v {
            let p = p.as_any();
            if let Some(r) = p.downcast_ref::<ReceiverEstimatedMaximumBitrate>() && r.bitrate.is_finite() && r.bitrate>0. {
                self.remb = Some((now, r.bitrate as u32));
            }
            let sr = p.downcast_ref::<SenderReport>();
            let reports = sr.map(|s|&s.reports).or_else(|| p.downcast_ref::<ReceiverReport>().map(|s|&s.reports));
            let nack = p.downcast_ref::<TransportLayerNack>();
            let pli = p.downcast_ref::<PictureLossIndication>();
            let fir = p.downcast_ref::<FullIntraRequest>();
            for (&t, s) in &mut self.streams {
                if let Some(r) = sr && Some(r.ssrc) == s.rx.ssrc { s.rx.sender(now, r); }
                if !s.direction.send { continue; }
                for (i, l) in s.tx.iter_mut().enumerate() {
                    if let Some(r) = reports.and_then(|v|v.iter().find(|r|r.ssrc == l.ssrc)) {
                        l.rr(r);
                        if let Some(rtt) = l.rtt { self.rtt = (3*self.rtt+(rtt*1000.) as u64)/4; }
                    }
                    if pli.is_some_and(|p|p.media_ssrc == l.ssrc) || fir.is_some_and(|p|p.fir.iter().take(64).any(|e|e.ssrc == l.ssrc)) {
                        if fir.is_some() { l.count.fir += 1; } else { l.count.pli += 1; }
                        if l.request(now) { out.json(&json!({"pc": pc,"ev": "keyframe","t": t,"encoding": i })); }
                    }
                    if let Some(n) = nack.filter(|n|n.media_ssrc == l.ssrc && s.codecs[0].nack) {
                        l.count.nack += 1;
                        for seq in n.nacks.iter().take(32).flat_map(|p|p.packet_list()) {
                            if budget == 0 || self.retries.len() >= 128 { break; }
                            budget -= 1;
                            if let Some(p) = self.history.again(now, l.ssrc, seq, self.rtt, rate)
                                && let Some(repair) = l.resend(p, &s.codecs[0], &s.mid, s.ext) {
                                self.retries.push_back((t, i, repair));
                            }
                        }
                    }
                }
            }
        }
    }

    fn pace(&mut self, now: Instant, rtc: &mut RTCPeerConnection, rate: u32) {
        for _ in 0..8 {
            let next = self.next.unwrap_or(now);
            if next>now { break; }
            let mut packet = None;
            if let Some((t, i, p)) = self.retries.pop_front() {
                if let Some(s) = self.streams.get_mut(&t) && let Some(l) = s.tx.get_mut(i).filter(|l|!l.paused) {
                    l.count.add(p.payload.len(), true);
                    l.headers += p.header.marshal_size() as u64;
                    packet = Some(p);
                }
            } else {
                let priority = self.streams.values().flat_map(|s|s.tx.iter()).any(|l|l.is_audio && !l.queue.is_empty());
                let ready = |l: && mut Sender| !l.queue.is_empty() && !l.paused && (!priority || l.is_audio);
                let n = self.streams.values_mut().flat_map(|s|s.tx.iter_mut()).filter(ready).count();
                if n == 0 { self.next = None; break; }
                let mut all = self.streams.values_mut().flat_map(|s|s.tx.iter_mut()).filter(ready);
                if let Some(l) = all.nth(self.cursor%n) {
                    l.wait(now);
                    let Some(p) = l.queue.pop_front() else { continue };
                    l.headers += p.header.marshal_size() as u64;
                    self.cursor = self.cursor.wrapping_add(1);
                    l.bytes -= p.payload.len();
                    l.count.add(p.payload.len(), false);
                    l.sent = true;
                    self.history.push(now, p.clone());
                    packet = Some(p);
                }
            }
            let Some(p) = packet else { continue };
            let delay = (p.payload.len() as u64+48)*8_000_000/u64::from(rate.clamp(800_000, 24_000_000));
            self.next = Some(next.max(now.checked_sub(millis(2)).unwrap_or(now))+Duration::from_micros(delay));
            write(rtc, now, RTCMessage::RtpPacket(String::new(), p));
        }
    }

    pub fn drive(&mut self, rtc: &mut RTCPeerConnection, now: Instant, up: bool, pc: u32, cname: &str, out: &mut Out) {
        self.wake = None;
        // The page dates each 20 ms block by its end. Skip the block that straddles the first connection too.
        if up && self.first_audio.is_none() { self.first_audio = Some(unix_us(ntp()) + 20_000); }
        for msg in self.inbox.take() {
            for a in &msg.message.attributes {
                if let Attribute::TargetBitrateChanged { bits_per_second: b } = a && b.is_finite() {
                    self.estimate = (*b as u32).clamp(96_000, 12_000_000);
                }
            }
            match msg.message.packet {
                Incoming::Rtp(p) => self.incoming(msg.now, p, out),
                Incoming::Rtcp(v) => self.control(msg.now, v, pc, out),
                _ => (),
            }
        }
        if self.streams.is_empty() { self.history.clear(); self.retries.clear(); return; }
        let clock = self.anchor.map_or_else(|| unix_us(ntp()), |(when, us)|us.saturating_add((now-when).as_micros() as u64));
        let due = up && self.report.is_none_or(|d|now >= d);
        let rate = self.rate(now);
        let update = self.rate_at.is_none_or(|d|now >= d);
        if update { self.rate_at = Some(now+millis(500)); }
        let mut controls = vec![];
        let layers = self.streams.values().filter(|s|s.codecs[0].format != Format::Audio)
            .flat_map(|s|s.tx.iter()).filter(|l|!l.paused).count().max(1) as u32;
        for (&t, s) in &mut self.streams {
            let c = &s.codecs[0];
            let video = c.format != Format::Audio;
            let announce = std::mem::take(&mut s.announce);
            if announce { out.json(&json!({"pc": pc,"ev": "sendcodec","t": t,"codec": c.info })); }
            for (i, l) in s.tx.iter_mut().enumerate() {
                let target = if l.paused { 0 } else if video {(rate/layers).min(l.max_rate) } else { 32000.min(l.max_rate) };
                if (announce || l.target.is_none_or(|n|n == 0 || target == 0 || update && n.abs_diff(target)>n/15)) && s.direction.send {
                    if announce || l.target != Some(target) {
                        l.target = Some(target);
                        out.json(&json!({"pc": pc,"ev": "bitrate","t": t,"encoding": i,"bps": target }));
                    }
                }
                if l.paused || !up { continue; }
                if video && l.key && l.request(now) {
                    out.json(&json!({"pc": pc,"ev": "keyframe","t": t,"encoding": i }));
                }
                if let Some(e) = s.event && let Some(tone) = l.tone(now, clock, e) {
                    out.json(&json!({"pc": pc,"ev": "tone","t": t,"tone": tone }));
                }
                earlier(&mut self.wake, l.dtmf.as_ref().map(|d|d.next));
                if due && l.sent {
                    write(rtc, now, RTCMessage::RtcpPacket(String::new(), vec![l.sr(ntp(), clock, c.rate), send::description(l.ssrc, cname)]));
                }
            }
            if s.direction.recv && up {
                let local = s.tx.first().map_or(self.local, |l|l.ssrc);
                if s.rx.tick(t, now, self.rtt, local, out, &mut controls) {
                    out.json(&json!({"pc": pc,"ev": "mute","t": t,"muted": s.rx.muted }));
                }
                earlier(&mut self.wake, s.rx.wake(now));
                if due && let Some(r) = s.rx.report(now) {
                    write(rtc, now, RTCMessage::RtcpPacket(String::new(), vec![send::rr(local, r), send::description(local, cname)]));
                }
            }
        }
        if !up { return; }
        for c in controls { write(rtc, now, RTCMessage::RtcpPacket(String::new(), vec![c])); }
        if due { self.report = Some(now+millis(1000)); }
        earlier(&mut self.wake, self.report);
        self.history.expire(now);
        if !self.retries.is_empty() || self.streams.values().any(|s|s.tx.iter().any(|l|!l.queue.is_empty())) {
            self.pace(now, rtc, rate.saturating_mul(3));
        } else { self.next = None; }
        earlier(&mut self.wake, self.next);
        if !self.retries.is_empty() && self.next.is_none() { earlier(&mut self.wake, Some(now+millis(1))); }
    }
}

fn earlier(at: &mut Option<Instant>, when: Option<Instant>) {
    if let Some(d) = when { *at = Some(at.map_or(d, |v|v.min(d))); }
}

fn write(rtc: &mut RTCPeerConnection, now: Instant, message: RTCMessage) {
    if let Err(e) = rtc.handle_write(TaggedRTCMessage { now, message }) { log::debug!("media write: {e}"); }
}

#[cfg(test)]
mod tests;
