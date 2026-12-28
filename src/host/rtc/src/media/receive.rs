// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use payload::{LIMIT, PARTS, Piece};
use rtc::rtcp::reception_report::ReceptionReport;
use rtc::rtcp::sender_report::SenderReport;
use rtc::rtcp::transport_feedbacks::transport_layer_nack::{TransportLayerNack, NackPair};
use rtc::rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication;
use std::collections::BTreeMap;

/// Threshold in microseconds for detecting a forward jump in the RTP clock relative to elapsed time.
const JUMP: i64 = 2_000_000;

#[derive(Default)]
struct Assembly {
    stamp: u32,
    pt: u8,
    key: bool,
    fu: Option<u8>,
    parts: usize,
    /// The sequence number advanced but the RTP timestamp moved backward, suggesting a clock change.
    back: bool,
    data: Vec<u8>,
}

struct Fragment {
    stamp: u32,
    pt: u8,
    marker: bool,
    piece: Piece,
}

#[derive(Default)]
pub struct Receiver {
    pub ssrc: Option<u32>,
    pub repair: Option<u32>,
    pub codec: Option<Codec>,
    pub count: Counts,
    pub sr: Option<(Instant, u64, u32, u32, u32)>,
    pub reports: u64,
    pub jitter: f64,
    pub lost: u32,
    pub discarded: u64,
    pub headers: u64,
    pub last_us: Option<u64>,
    first: Option<i64>,
    high: Option<i64>,
    seen: u128,
    last: Option<Instant>,
    transit: Option<(Instant, u32)>,
    origin: Option<(u64, u32)>,
    prev: (u64, u64),
    next: Option<i64>,
    queue: BTreeMap<i64, Fragment>,
    bytes: usize,
    frame: Assembly,
    gap: Option<Instant>,
    retry: Option<Instant>,
    pli: Option<Instant>,
    broken: bool,
    loss: bool,
    pub need: bool,
    pub muted: bool,
    pub last_frame: Option<u32>,
    /// Last delivered frame as (delivery time, RTP timestamp, presentation time in microseconds).
    pub placed: Option<(Instant, u32, u64)>,
    pub recovered_rtt: Option<u64>,
    requested: Option<(Instant, i64)>,
}

impl Receiver {
    pub fn new(source: Option<(u32, Option<u32>)>) -> Self {
        Self { ssrc: source.map(|s|s.0), repair: source.and_then(|s|s.1), broken: true, muted: true, ..Default::default() }
    }

    pub fn memory(&self) -> usize {
        self.bytes+self.frame.data.capacity()+self.queue.len()*128
    }

    pub fn report(&mut self, now: Instant) -> Option<ReceptionReport> {
        let expected = (self.high? - self.first? + 1) as u64;
        let received = self.count.packets;
        let interval = expected.saturating_sub(self.prev.0);
        let missing = interval.saturating_sub(received.saturating_sub(self.prev.1));
        self.prev = (expected, received);
        let (lsr, delay) = self.sr.map_or((0, 0), |(when, n, ..)| ((n>>16) as u32, ((now-when).as_secs_f64()*65536.) as u32));
        Some(ReceptionReport {
            ssrc: self.ssrc?, fraction_lost: ((missing*256/interval.max(1)).min(255)) as u8,
            total_lost: self.lost.min(0x7fffff), last_sequence_number: self.high? as u32,
            jitter: self.jitter as u32, last_sender_report: lsr, delay,
        })
    }

    pub fn sender(&mut self, now: Instant, s: &SenderReport) {
        if s.ntp_time != 0 && self.sr.is_none_or(|(_, n, ..)| s.ntp_time>n) {
            self.sr = Some((now, s.ntp_time, s.rtp_time, s.packet_count, s.octet_count));
            self.reports += 1;
        }
    }

    /// A source can switch clocks without changing its SSRC or resetting its sequence numbers, for example
    /// when a server switches speakers. Rebase the new clock on the last delivered frame unless a sender
    /// report already matches the new timestamps.
    fn follow(&mut self, now: Instant, stamp: u32) {
        let (Some(c), Some((when, last, us))) = (&self.codec, self.placed) else { return };
        let since = |base: u32, then: Instant| {
            let passed = (now-then).as_micros() as i64;
            (i64::from(stamp.wrapping_sub(base) as i32)*1_000_000/i64::from(c.rate), passed)
        };
        let (step, passed) = since(last, when);
        if step >= 0 && step<passed+JUMP { return; }
        // The report of the new clock may have come before its first frame.
        if self.sr.is_some_and(|(then, _, base, ..)| { let (a, b) = since(base, then); (a-b).abs()<JUMP }) { return; }
        self.origin = Some((us.saturating_add_signed(passed), stamp));
        self.sr = None;
    }

    fn deliver(&mut self, now: Instant, out: &mut Out, t: u32, stamp: u32, key: bool, level: u8, data: &[u8]) {
        let Some(c) = &self.codec else { return };
        let (us, base) = self.sr.map(|(_, n, r, ..)| (unix_us(n), r))
            .unwrap_or_else(|| *self.origin.get_or_insert((unix_us(ntp()), stamp)));
        let diff = i64::from(stamp.wrapping_sub(base) as i32)*1_000_000/i64::from(c.rate);
        let flags = u32::from(key) | u32::from(self.loss)*2 | u32::from(self.sr.is_some())*4;
        let mut b = Vec::with_capacity(24+data.len());
        let us = us.saturating_add_signed(diff);
        b.extend(us.to_le_bytes());
        for n in [flags, u32::from(c.pt), self.ssrc.unwrap_or(0), u32::from(level)] { b.extend(n.to_le_bytes()); }
        b.extend(data);
        if out.frame(t, &b) {
            self.loss = false;
            self.count.frames += 1;
            self.count.keys += u64::from(key);
            self.last_frame = Some(stamp);
            self.placed = Some((now, stamp, us));
        } else {
            self.loss = true;
            if c.format != Format::Audio { self.damage(); }
        }
    }

    fn damage(&mut self) {
        self.broken = true;
        self.need = true;
        self.loss = true;
        self.frame = Assembly::default();
        self.count.dropped += 1;
    }

    fn drain(&mut self, t: u32, now: Instant, out: &mut Out) {
        while let Some(n) = self.next {
            let Some(p) = self.queue.remove(&n) else { break };
            self.bytes -= p.piece.body.len();
            self.next = Some(n+1);
            self.gap = None;
            self.retry = None;
            if p.piece.body.is_empty() { continue; }
            if self.frame.parts>0 && (p.stamp != self.frame.stamp || p.pt != self.frame.pt) { self.damage(); }
            if self.frame.parts == 0 {
                if !p.piece.first || self.last_frame == Some(p.stamp) {
                    self.damage();
                    continue;
                }
                self.frame.back = self.last_frame.is_some_and(|r| (p.stamp.wrapping_sub(r) as i32) < 0);
                self.frame.stamp = p.stamp;
                self.frame.pt = p.pt;
            }
            let f = &mut self.frame;
            if f.parts >= PARTS || f.data.len()+p.piece.body.len()>LIMIT || p.piece.before != f.fu {
                self.damage();
                continue;
            }
            f.parts += 1;
            f.key |= p.piece.key;
            f.fu = p.piece.after;
            f.data.extend(p.piece.body);
            if !p.marker { continue; }
            let f = std::mem::take(&mut self.frame);
            if f.fu.is_some() || (self.broken || f.back) && !f.key { self.damage(); continue; }
            self.broken = false;
            self.need = false;
            self.follow(now, f.stamp);
            self.deliver(now, out, t, f.stamp, f.key, 255, &f.data);
        }
        if !self.queue.is_empty() { self.gap.get_or_insert(now); }
    }

    pub fn input(&mut self, t: u32, now: Instant, out: &mut Out, mut p: Packet, codecs: &[Codec], ext: Extensions) {
        let h = &mut p.header;
        let repair = self.repair == Some(h.ssrc);
        // Count padding packets in the video sequence to avoid reporting them as lost.
        let filler = p.payload.is_empty();
        if h.version != 2 || filler && repair { return; }
        let Some(c) = codecs.iter().find(|c| if repair { c.rtx == Some(h.payload_type) } else { c.pt == h.payload_type }) else { return };
        if repair {
            if p.payload.len()<3 { return; }
            h.sequence_number = u16::from_be_bytes([p.payload[0], p.payload[1]]);
            p.payload = p.payload.slice(2..);
        } else if self.ssrc.is_some_and(|s|s != h.ssrc) { return; }
        let seq = i64::from(h.sequence_number);
        let old = self.high;
        let n = old.map_or(seq, |v| v+i64::from(h.sequence_number.wrapping_sub(v as u16) as i16));
        let video = c.format != Format::Audio;
        if video && (self.next.is_some_and(|v|n<v) || self.queue.contains_key(&n)) { self.discarded += 1; return; }
        if filler && (!video || self.next.is_none()) { return; }
        let piece = if filler {
            Some(Piece::default())
        } else if video {
            let Some(piece) = c.format.parse(&p.payload) else { return };
            Some(piece)
        } else {
            let back = old.unwrap_or(n)-n;
            if back >= 128 || back >= 0 && self.seen & (1u128<<back) != 0 { self.discarded += 1; return; }
            if back<0 {
                self.seen = self.seen.checked_shl((-back) as u32).unwrap_or(0);
                self.loss |= back < -1;
            }
            self.seen |= 1u128<<back.max(0);
            None
        };
        if repair && let Some((when, want)) = self.requested && want == n {
            self.recovered_rtt = Some(((now-when).as_millis() as u64).clamp(2, 500));
            self.requested = None;
        }
        if self.codec.as_ref().is_some_and(|x| x.pt != c.pt) {
            self.queue.clear();
            self.bytes = 0;
            self.origin = None;
            self.sr = None;
            self.transit = None;
            self.next = None;
            self.last_frame = None;
            self.placed = None;
            if video { self.damage(); }
        }
        if self.codec.as_ref() != Some(c) { self.codec = Some(c.clone()); }
        self.ssrc.get_or_insert(h.ssrc);
        self.last = Some(now);
        self.first = Some(self.first.unwrap_or(n).min(n));
        self.high = Some(old.unwrap_or(n).max(n));
        self.headers += h.marshal_size() as u64;
        self.last_us = Some(unix_us(ntp()));
        self.count.add(p.payload.len(), repair);
        self.lost = ((self.high.unwrap_or(n)-self.first.unwrap_or(n)+1) as u64).saturating_sub(self.count.packets).min(u32::MAX as u64) as u32;
        if !repair && let Some((then, r)) = self.transit.replace((now, h.timestamp)) {
            let d = (now-then).as_secs_f64()*f64::from(c.rate)-f64::from(h.timestamp.wrapping_sub(r) as i32);
            // Exclude jumps of 5 seconds or more from the jitter estimate.
            if d.abs()<5.*f64::from(c.rate) { self.jitter += (d.abs()-self.jitter)/16.; }
        }
        let Some(piece) = piece else {
            let level = h.get_extension(ext.level).and_then(|b| b.first().copied()).map_or(255, |b| b&127);
            if old.is_none_or(|v|n>v) { self.follow(now, h.timestamp); }
            self.deliver(now, out, t, h.timestamp, true, level, &p.payload);
            return;
        };
        if self.queue.len() >= PARTS || self.bytes+piece.body.len()>LIMIT || self.next.is_some_and(|v|n-v>PARTS as i64) {
            self.queue.clear();
            self.bytes = 0;
            self.damage();
            self.next = None;
            self.gap = None;
        }
        if self.next.is_none() && piece.first && self.queue.first_key_value().is_none_or(|(k, _)| n<*k) { self.next = Some(n); }
        self.bytes += piece.body.len();
        self.queue.insert(n, Fragment { stamp: h.timestamp, pt: c.pt, marker: h.marker, piece });
        self.drain(t, now, out);
    }

    pub fn tick(&mut self, t: u32, now: Instant, rtt: u64, local: u32, out: &mut Out, controls: &mut Vec<Control>) -> bool {
        let Some(ssrc) = self.ssrc else { return false };
        if self.frame.parts != 0 && self.queue.is_empty() && self.last.is_some_and(|d|now >= d+millis((rtt*4+100).clamp(300, 1200))) {
            self.damage();
        }
        if let Some(since) = self.gap {
            if now >= since+millis((rtt*3+25).clamp(90, 600)) {
                self.damage();
                self.next = self.queue.first_key_value().map(|(n, _)|*n);
                self.gap = None;
                self.drain(t, now, out);
            } else if now >= since+millis(8) && self.retry.is_none_or(|r|now >= r) && self.codec.as_ref().is_some_and(|c|c.nack)
                && let (Some(mut n), Some(high)) = (self.next, self.high) {
                if self.requested.is_none_or(|(_, old)|old != n) { self.requested = Some((now, n)); }
                let mut nacks = vec![];
                let end = high.min(n+511);
                while n <= end && nacks.len()<24 {
                    if self.queue.contains_key(&n) { n += 1; continue; }
                    let mut pair = NackPair::new(n as u16);
                    for i in 1..=16 {
                        if n+i <= end && !self.queue.contains_key(&(n+i)) { pair.lost_packets |= 1<<(i-1); }
                    }
                    nacks.push(pair);
                    n += 17;
                }
                if !nacks.is_empty() {
                    controls.push(Box::new(TransportLayerNack { sender_ssrc: local, media_ssrc: ssrc, nacks }));
                    self.count.nack += 1;
                }
                self.retry = Some(now+millis(rtt.clamp(30, 200)));
            }
        }
        if self.need && self.pli.is_none_or(|d|now >= d) && self.codec.as_ref().is_none_or(|c|c.pli) {
            controls.push(Box::new(PictureLossIndication { sender_ssrc: local, media_ssrc: ssrc }));
            self.count.pli += 1;
            self.pli = Some(now+millis(350));
        }
        let muted = self.last.is_none_or(|last| now >= last+millis(1800));
        std::mem::replace(&mut self.muted, muted) != muted
    }

    pub fn wake(&self, now: Instant) -> Option<Instant> {
        if self.gap.is_some() { return Some(now+millis(8)); }
        if self.frame.parts>0 { return Some(now+millis(100)); }
        if self.need && self.ssrc.is_some() && self.codec.as_ref().is_none_or(|x|x.pli) { return self.pli; }
        self.last.filter(|_| !self.muted).map(|v|v+millis(1800))
    }
}
