// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use rtc::rtcp::receiver_report::ReceiverReport;
use rtc::rtcp::sender_report::SenderReport;
use rtc::rtcp::source_description::{SourceDescription, SourceDescriptionChunk, SourceDescriptionItem, SdesType};
use rtc::rtcp::reception_report::ReceptionReport;

pub struct Sender {
    pub ssrc: u32,
    pub repair: Option<u32>,
    pub rid: String,
    pub count: Counts,
    pub target: Option<u32>,
    pub feedback: Option<ReceptionReport>,
    pub rtt: Option<f64>,
    pub measurements: u64,
    pub total_rtt: f64,
    pub reports: u64,
    pub queue: VecDeque<Packet>,
    pub bytes: usize,
    pub key: bool,
    pub paused: bool,
    pub sent: bool,
    pub headers: u64,
    /// Cumulative packet queueing time in seconds as of `since`.
    pub waited: f64,
    since: Option<Instant>,
    pub is_audio: bool,
    pub last: Option<u64>,
    sr_times: VecDeque<u32>,
    pub max_rate: u32,
    pub fps: f64,
    pub dtmf: Option<Tones>,
    seq: u16,
    rseq: u16,
    picture: u16,
    voice: bool,
    request: Option<Instant>,
}

pub struct Tones {
    pub tones: VecDeque<char>,
    pub duration: u64,
    pub gap: u64,
    pub next: Instant,
    start: Option<(Instant, u32)>,
    end: u8,
}

fn sequence() -> u16 {
    let mut b = [0; 2];
    crate::random(&mut b);
    u16::from_ne_bytes(b)
}

impl Sender {
    pub fn new(ssrc: u32, repair: Option<u32>) -> Self {
        Self { ssrc, repair, rid: String::new(), count: Counts::default(), target: None, feedback: None, rtt: None, measurements: 0, total_rtt: 0., reports: 0,
            queue: VecDeque::new(), bytes: 0, key: true, paused: false, sent: false, headers: 0, waited: 0., since: None, is_audio: false, last: None, sr_times: VecDeque::new(),
            max_rate: u32::MAX, fps: 0., dtmf: None, seq: sequence(), rseq: sequence(), picture: sequence(), voice: false, request: None }
    }

    pub fn options(&mut self, v: &Value, available: bool) {
        self.max_rate = v["maxBitrate"].as_u64().unwrap_or(u32::MAX.into()).min(u32::MAX.into()) as u32;
        self.fps = v["maxFramerate"].as_f64().unwrap_or(0.).clamp(0., 240.);
        self.paused = !available || v["active"] == false || self.max_rate == 0 || v["maxFramerate"].as_f64() == Some(0.);
        if self.paused { self.reset(); }
    }

    pub fn reset(&mut self) {
        self.queue.clear();
        self.bytes = 0;
        self.key = true;
        self.dtmf = None;
        self.last = None;
    }

    /// Update the cumulative wait time before changing the queue length.
    pub fn wait(&mut self, now: Instant) {
        let since = self.since.replace(now).unwrap_or(now);
        self.waited += self.queue.len() as f64*(now-since).as_secs_f64();
    }

    pub fn request(&mut self, now: Instant) -> bool {
        if self.request.is_some_and(|v|now<v+millis(150)) { return false; }
        self.request = Some(now);
        true
    }

    fn packet(&mut self, pt: u8, stamp: u32, marker: bool, payload: Bytes) -> Packet {
        let header = Header { version: 2, payload_type: pt, ssrc: self.ssrc, sequence_number: self.seq, timestamp: stamp, marker, ..Default::default() };
        self.seq = self.seq.wrapping_add(1);
        Packet { header, payload }
    }

    pub fn frame(&mut self, c: &Codec, stamp: u64, flags: u32, body: Bytes, mid: &str, ext: Extensions) -> bool {
        let video = c.format != Format::Audio;
        self.is_audio = !video;
        let key = flags&1 != 0;
        if self.paused || self.target == Some(0) || self.last.is_some_and(|n|stamp <= n) { return false; }
        if video && !key && self.key { return false; }
        if video && !key && self.fps>0. && self.last.is_some_and(|n| ((stamp-n) as f64+5000.)*self.fps<1e6) {
            self.key = true;
            return false;
        }
        let budget = self.target.unwrap_or(START).saturating_mul(3).clamp(800_000, 24_000_000) as usize / 64;
        if video && self.bytes > budget {
            self.key = true;
            return false;
        }
        if self.bytes+body.len()>4<<20 || self.queue.len()>512 {
            if video { self.key = true; }
            return false;
        }
        let Some(parts) = c.format.split(body, key, self.picture) else { return false };
        let n = parts.len();
        let voice = flags&2 != 0;
        let db = (flags>>16) as u8;
        let level = if video || db == 255 { 255 } else { db|u8::from(voice)*128 };
        for (i, data) in parts.into_iter().enumerate() {
            let marker = if video { i+1 == n } else { self.last.is_none() || voice && !self.voice };
            let mut p = self.packet(c.pt, ticks(stamp, c.rate), marker, data);
            ext.add(&mut p.header, mid, &self.rid, level, false);
            self.bytes += p.payload.len();
            self.queue.push_back(p);
        }
        self.last = Some(stamp);
        self.voice = voice;
        self.key = false;
        self.picture = self.picture.wrapping_add(1);
        self.count.frames += 1;
        self.count.keys += u64::from(key);
        true
    }

    pub fn resend(&mut self, p: &Packet, c: &Codec, mid: &str, ext: Extensions) -> Option<Packet> {
        if self.paused || p.header.payload_type != c.pt { return None; }
        let Some((ssrc, pt)) = self.repair.zip(c.rtx) else { return Some(p.clone()) };
        let mut payload = Vec::with_capacity(p.payload.len()+2);
        payload.extend(p.header.sequence_number.to_be_bytes());
        payload.extend(&p.payload);
        let mut header = Header { version: 2, ssrc, payload_type: pt, sequence_number: self.rseq, timestamp: p.header.timestamp,
            marker: p.header.marker, ..Default::default() };
        self.rseq = self.rseq.wrapping_add(1);
        ext.add(&mut header, mid, &self.rid, 255, true);
        Some(Packet { header, payload: payload.into() })
    }

    pub fn tones(&mut self, v: &Value, now: Instant) {
        let tones = v["tones"].as_str().unwrap_or("").chars().take(128).map(|c|c.to_ascii_uppercase())
            .filter(|c|"0123456789*#ABCD,".contains(*c)).collect();
        self.dtmf = Some(Tones { tones, duration: v["duration"].as_u64().unwrap_or(100).clamp(40, 6000),
            gap: v["gap"].as_u64().unwrap_or(70).clamp(30, 6000), next: now, start: None, end: 0 });
    }

    pub fn tone(&mut self, now: Instant, clock: u64, (pt, rate): (u8, u32)) -> Option<String> {
        let d = self.dtmf.as_mut()?;
        if d.next>now { return None; }
        let Some(ch) = d.tones.front().copied() else { self.dtmf = None; return Some(String::new()); };
        let first = d.start.is_none();
        if ch == ',' { d.next = now+millis(2000); d.tones.pop_front(); return Some(",".into()); }
        let code = "0123456789*#ABCD".find(ch)? as u8;
        let (start, ts) = *d.start.get_or_insert((now, ticks(clock, rate)));
        let elapsed = ((now-start).as_millis() as u64+20).min(d.duration);
        let ended = elapsed >= d.duration;
        let duration = (elapsed*u64::from(rate)/1000).min(65535) as u16;
        let [a, b] = duration.to_be_bytes();
        d.next = now+millis(20);
        if ended {
            d.end += 1;
            if d.end == 3 {
                d.tones.pop_front();
                d.start = None;
                d.end = 0;
                d.next = now+millis(d.gap);
            }
        }
        self.wait(now);
        let p = self.packet(pt, ts, first, Bytes::from(vec![code, 10|u8::from(ended)*128, a, b]));
        if self.queue.len()<512 { self.bytes += 4; self.queue.push_back(p); }
        first.then(|| ch.to_string())
    }

    pub fn sr(&mut self, n: u64, clock: u64, rate: u32) -> Control {
        if self.sr_times.len() >= 8 { self.sr_times.pop_front(); }
        self.sr_times.push_back((n>>16) as u32);
        Box::new(SenderReport { ssrc: self.ssrc, ntp_time: n, rtp_time: ticks(clock, rate),
            packet_count: (self.count.packets-self.count.repairs) as u32,
            octet_count: (self.count.bytes-self.count.repair_bytes) as u32, ..Default::default() })
    }

    pub fn rr(&mut self, r: &ReceptionReport) {
        if r.last_sender_report != 0 && self.sr_times.contains(&r.last_sender_report) {
            let dt = ((ntp()>>16) as u32).wrapping_sub(r.last_sender_report).wrapping_sub(r.delay);
            if dt<10*65536 {
                let sample = f64::from(dt)/65536.;
                self.rtt = Some(sample);
                self.measurements += 1;
                self.total_rtt += sample;
            }
        }
        self.feedback = Some(r.clone());
        self.reports += 1;
    }
}

pub fn description(ssrc: u32, cname: &str) -> Control {
    Box::new(SourceDescription { chunks: vec![SourceDescriptionChunk { source: ssrc,
        items: vec![SourceDescriptionItem { sdes_type: SdesType::SdesCname, text: Bytes::copy_from_slice(cname.as_bytes()) }] }] })
}

pub fn rr(ssrc: u32, r: ReceptionReport) -> Control {
    Box::new(ReceiverReport { ssrc, reports: vec![r], ..Default::default() })
}
