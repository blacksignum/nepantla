// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

mod echo;
mod plugins;

use std::collections::VecDeque;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::mpsc::{Receiver, channel};

use nepantla_link::{check, recv_with_fd};
use echo::Echo;

pub const RATE: usize = 48000;
pub const BLOCK: usize = RATE / 100;
const MS: u64 = (RATE / 1000) as u64;
const MILLI: i64 = 1_000_000;
const HEAD: usize = 24;
const PCM: u32 = 8;
const PLAYED: u32 = 9;
const GONE: u32 = 10;
const PAUSE: u32 = 11;

// Control messages on descriptor 3 contain four words and may carry a file descriptor.
const CONTROL: RawFd = 3;
const SPEAKER: u32 = 1; // client, number
const MICROPHONE: u32 = 2; // client, number, effects
const EFFECTS: u32 = 3; // number, effects
const APP_SPEAKER: u32 = 4; // The reply uses the request opcode and includes a result code.
const APP_MICROPHONE: u32 = 5;
const RECORDS: u32 = 6; // Report the microphone ID and open result to the worker.
const ENDED: u32 = 7; // Notify the worker when the microphone disconnects.
const LOST: u32 = 8; // Notify the worker of permanent audio focus loss.
pub const ECHO: u32 = 4;
pub const NOISE: u32 = 8;
pub const GAIN: u32 = 16;
const EFFECT_BITS: u32 = ECHO | NOISE | GAIN;

const AHEAD: u64 = 30 * MS; // Target number of frames queued in the app.
const LATEST: u64 = 10 * MS; // Skip late frames beyond this threshold.
const LIVE: i64 = 60 * MILLI;
const REST: i64 = 60 * MILLI; // Stop app output after this much silence.
const LET_GO: i64 = 10_000 * MILLI;
const PAGE_REST: i64 = 300 * MILLI; // Treat audio after a gap of this length as a new playback session.
const STALLED: i64 = 500 * MILLI;
const AGAIN: i64 = 1_000 * MILLI;
const WAITING: usize = RATE / 5; // Maximum buffered frames per page.
const TURN: usize = 32; // Maximum messages per page per turn.
const PAST: usize = RATE;
const EAR_AHEAD: i64 = 20 * MILLI; // Reference audio lead time for echo cancellation.
const EAR_OFF: u64 = 25 * MS;

fn now() -> i64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec * 1_000_000_000 + t.tv_nsec
}

fn frames(ns: i64) -> u64 {
    ns.max(0) as u64 * MS / MILLI as u64
}

fn period(frames: u64) -> i64 {
    (frames * MILLI as u64 / MS) as i64
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Media {
    kind: u32,
    a: u32,
    b: u32,
    c: u32,
    t: i64,
}

fn put(fd: &OwnedFd, m: Media, samples: &[i16]) -> bool {
    let mut v = [
        libc::iovec { iov_base: (&raw const m) as *mut _, iov_len: HEAD },
        libc::iovec { iov_base: samples.as_ptr() as *mut _, iov_len: size_of_val(samples) },
    ];
    let mut h: libc::msghdr = unsafe { std::mem::zeroed() };
    h.msg_iov = v.as_mut_ptr();
    h.msg_iovlen = v.len();
    unsafe { libc::sendmsg(fd.as_raw_fd(), &h, libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) > 0 }
}

enum Heard<'a> {
    Said(Media, &'a [i16]),
    Nothing,
    Over,
}

fn hear<'a>(fd: &OwnedFd, room: &'a mut [i16]) -> Heard<'a> {
    let mut m = Media::default();
    let mut v = [
        libc::iovec { iov_base: (&raw mut m).cast(), iov_len: HEAD },
        libc::iovec { iov_base: room.as_mut_ptr().cast(), iov_len: size_of_val(room) },
    ];
    let mut h: libc::msghdr = unsafe { std::mem::zeroed() };
    h.msg_iov = v.as_mut_ptr();
    h.msg_iovlen = v.len();
    let n = unsafe { libc::recvmsg(fd.as_raw_fd(), &mut h, libc::MSG_DONTWAIT) };
    match n {
        0 => Heard::Over,
        n if n < 0 && nepantla_link::retry(&io::Error::last_os_error()) => Heard::Nothing,
        n if n < HEAD as isize => Heard::Over,
        n => Heard::Said(m, &room[..(n as usize - HEAD) / 2]),
    }
}

/// Maps a range of frames from one page to its position in the mixed output.
struct Span {
    at: u64,
    first: u64,
    frames: u64,
}

struct Page {
    fd: OwnedFd,
    waiting: VecDeque<[i16; 2]>,
    taken: u64,
    spans: VecDeque<Span>,
    heard: u64,
    fed: i64,
    started: bool, // Playback restarted since the last check.
    last: [f32; 2],
    resume: bool,
    over: bool,
}

impl Page {
    fn new(fd: OwnedFd) -> Page {
        Page { fd, waiting: VecDeque::new(), taken: 0, spans: VecDeque::new(), heard: 0, fed: 0, started: false, last: [0.0; 2], resume: false, over: false }
    }

    fn read(&mut self, t: i64, room: &mut [i16]) {
        for _ in 0..TURN {
            match hear(&self.fd, room) {
                Heard::Said(Media { kind: PCM, .. }, samples) if samples.len() > 1 => {
                    self.waiting.extend(samples.as_chunks::<2>().0);
                    self.started |= t - self.fed > PAGE_REST;
                    self.fed = t;
                    if self.waiting.len() > WAITING {
                        self.over = true; // Disconnect a page that outpaces the playback clock.
                        return;
                    }
                }
                Heard::Nothing => return,
                Heard::Said(..) | Heard::Over => {
                    self.over = true;
                    return;
                }
            }
        }
    }

    fn late(&self, t: i64) -> bool {
        self.waiting.len() < BLOCK && !self.over && t - self.fed < LIVE && self.fed > 0
    }

    fn mix(&mut self, at: u64, sum: &mut [[f32; 2]; BLOCK]) {
        let n = self.waiting.len().min(BLOCK);
        // Blend only the returning page into its fading tail over two milliseconds.
        const BLEND: usize = RATE / 500;
        let tail = self.last;
        for (i, (out, s)) in sum.iter_mut().zip(self.waiting.drain(..n)).enumerate() {
            self.last = [s[0] as f32, s[1] as f32];
            if self.resume && i < BLEND {
                let x = (i + 1) as f32 / BLEND as f32;
                let gain = x * x * (3.0 - 2.0 * x);
                self.last = std::array::from_fn(|c| tail[c] + gain * (self.last[c] - tail[c]));
            }
            out[0] += self.last[0];
            out[1] += self.last[1];
        }
        if n > 0 {
            self.spans.push_back(Span { at, first: self.taken, frames: n as u64 });
            self.taken += n as u64;
        }
        self.resume = n < BLOCK && self.taken > 0;
        // Fade the final sample to silence to avoid a click when a page stops producing audio.
        for out in &mut sum[n..] {
            self.last = self.last.map(|l| if l.abs() < 0.5 { 0.0 } else { l * 0.98 });
            out[0] += self.last[0];
            out[1] += self.last[1];
        }
    }

    fn tell(&mut self, played: u64, on_way: u64) {
        let mut heard = self.heard;
        while let Some(s) = self.spans.front() {
            if played <= s.at {
                break;
            }
            heard = s.first + (played - s.at).min(s.frames);
            if played < s.at + s.frames {
                break;
            }
            self.spans.pop_front();
        }
        if heard != self.heard {
            self.heard = heard;
            put(&self.fd, Media { kind: PLAYED, a: on_way as u32, t: heard as i64, ..Media::default() }, &[]);
        }
    }
}

enum App {
    None(i64), // Earliest retry time.
    Asked(i64), // Time the request was sent.
    Open(OwnedFd),
}

#[derive(Default)]
struct Reference {
    next: Option<u64>,
    drift: i8,
}

impl Reference {
    fn position(&mut self, estimate: u64) -> u64 {
        let next = self.next.unwrap_or(estimate);
        // One late playback report can move the estimate by several blocks.
        // Realign only after three consecutive estimates drift in the same direction.
        self.drift = if next.abs_diff(estimate) < EAR_OFF {
            0
        } else if estimate > next {
            self.drift.max(0) + 1
        } else {
            self.drift.min(0) - 1
        };
        let at = if self.drift.abs() >= 3 {
            self.drift = 0;
            estimate
        } else {
            next
        };
        self.next = Some(at + BLOCK as u64);
        at
    }
}

/// Tracks playback using the app's speaker clock or the monotonic clock when no output is available.
struct Speaker {
    app: App,
    base: u64, // Frame offset at which the app started counting.
    sent: u64,
    played: u64,
    on_way: u64,
    at: i64, // Timestamp of the last playback position.
    last_progress_ns: i64,
    paused: bool,
    lost: bool, // Audio focus was lost while output remained active.
    past: Vec<i16>, // Mono history of the mixed output for echo cancellation.
}

impl Speaker {
    fn ahead(&self, t: i64) -> u64 {
        let most = if matches!(self.app, App::Open(_)) { 10 * MS } else { u64::MAX };
        (self.sent - self.played).saturating_sub(frames(t - self.at).min(most))
    }

    fn goes_alone(&self) -> bool {
        !matches!(self.app, App::Open(_))
    }

    fn drop_app(&mut self, t: i64) {
        self.played = self.sent - self.ahead(t);
        self.at = t;
        self.on_way = 0;
        self.lost = false;
        self.app = App::None(t + AGAIN);
    }

    fn write(&mut self, sum: &[[f32; 2]; BLOCK]) -> bool {
        let mut out = [0i16; BLOCK * 2];
        for (i, (o, s)) in out.as_chunks_mut::<2>().0.iter_mut().zip(sum).enumerate() {
            *o = s.map(|v| v.round().clamp(-32768.0, 32767.0) as i16);
            self.past[(self.sent as usize + i) % PAST] = ((o[0] as i32 + o[1] as i32) / 2) as i16;
        }
        self.sent += BLOCK as u64;
        let App::Open(fd) = &self.app else { return true };
        put(fd, Media { kind: PCM, a: BLOCK as u32, ..Media::default() }, &out)
    }

    /// Return the playback reference block for time t. Keep consecutive blocks aligned unless the clocks drift too
    /// far apart.
    fn heard_at(&self, t: i64, reference: &mut Reference) -> [i16; BLOCK] {
        let ear = self.played as i64 - self.on_way as i64 + (t - self.at) * MS as i64 / MILLI;
        let at = reference.position(ear.max(0) as u64);
        std::array::from_fn(|i| {
            let p = at + i as u64;
            if p < self.sent && p + (PAST as u64) > self.sent && ear > 0 { self.past[p as usize % PAST] } else { 0 }
        })
    }
}

struct Recorder {
    fd: OwnedFd,
    number: u32,
    effects: u32,
    ready_reported: bool,
    over: bool,
}

struct Microphone {
    pages: Vec<Recorder>,
    app: App,
    waiting: Vec<i16>,
    first: i64, // when the first of these was heard
    far: Reference,
    echo: Option<Echo>,
    has: u32,
    building: Option<Receiver<Option<Echo>>>,
}

struct Sound {
    control: OwnedFd,
    bell: OwnedFd,
    pages: Vec<Page>,
    speaker: Speaker,
    microphone: Microphone,
    fed: i64,
}

fn log(text: std::fmt::Arguments) {
    println!("{} sound: {text}", now());
}

macro_rules! log {
    ($($arg:tt)*) => { log(format_args!($($arg)*)) };
}

impl Sound {
    fn say(&self, words: [u32; 4]) {
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_ne_bytes()).collect();
        if let Err(e) = nepantla_link::send_with_fds(self.control.as_raw_fd(), &bytes, &[]) {
            log!("the worker does not hear: {e}");
        }
    }

    fn control(&mut self, t: i64) -> bool {
        loop {
            let mut m = [0u8; 16];
            let (n, fd) = recv_with_fd(self.control.as_raw_fd(), &mut m);
            if n < 0 && nepantla_link::retry(&io::Error::last_os_error()) {
                return true;
            }
            if n <= 0 {
                return false;
            }
            let w: [u32; 4] = std::array::from_fn(|i| u32::from_ne_bytes([m[4 * i], m[4 * i + 1], m[4 * i + 2], m[4 * i + 3]]));
            match (w[0], fd) {
                (SPEAKER, Some(fd)) => self.pages.push(Page::new(fd)),
                (MICROPHONE, Some(fd)) => {
                    self.microphone.pages.push(Recorder { fd, number: w[1], effects: w[2] & EFFECT_BITS, ready_reported: false, over: false })
                }
                (EFFECTS, _) => {
                    self.microphone.pages.iter_mut().filter(|r| r.number == w[1]).for_each(|r| r.effects = w[2] & EFFECT_BITS)
                }
                (APP_SPEAKER, fd) => self.speaker_opened(t, w[1], fd),
                (APP_MICROPHONE, fd) => self.microphone_opened(t, w[1], fd),
                _ => {}
            }
        }
    }

    fn speaker_opened(&mut self, t: i64, result: u32, fd: Option<OwnedFd>) {
        let s = &mut self.speaker;
        if !matches!(s.app, App::Asked(_)) {
            return;
        }
        match fd {
            Some(fd) if result == 0 => {
                s.base = s.sent;
                s.played = s.sent;
                (s.at, s.last_progress_ns, s.paused, s.on_way) = (t, t, false, 0);
                s.app = App::Open(fd);
                log!("speaker open");
            }
            _ => {
                log!("no speaker: {result}");
                s.app = App::None(t + AGAIN);
            }
        }
    }

    fn microphone_opened(&mut self, t: i64, result: u32, fd: Option<OwnedFd>) {
        let m = &mut self.microphone;
        if !matches!(m.app, App::Asked(_)) {
            return;
        }
        (m.waiting, m.far) = (Vec::new(), Reference::default());
        m.app = match fd {
            Some(fd) if result == 0 => App::Open(fd),
            _ => App::None(t),
        };
        log!("microphone: {result}");
        if matches!(m.app, App::None(_)) {
            let refused: Vec<Recorder> = m.pages.drain(..).collect();
            refused.iter().for_each(|r| self.say([RECORDS, r.number, result.max(1), 0]));
        }
    }

    fn app_plays(&mut self, t: i64, room: &mut [i16]) {
        let mut lost = false;
        let s = &mut self.speaker;
        while let App::Open(fd) = &s.app {
            match hear(fd, room) {
                Heard::Said(Media { kind: PLAYED, a, t: count, .. }, _) => {
                    let played = s.base.saturating_add(count.max(0) as u64).min(s.sent);
                    if played > s.played {
                        s.last_progress_ns = t;
                    }
                    s.played = s.played.max(played);
                    s.on_way = (a as u64).min(RATE as u64 / 2);
                    s.at = t;
                }
                Heard::Said(Media { kind: PAUSE, .. }, _) => lost = true,
                Heard::Nothing => break,
                Heard::Said(m, _) if m.kind != GONE => {}
                _ => {
                    log!("the speaker is gone");
                    s.drop_app(t);
                }
            }
        }
        if lost {
            self.speaker.lost = true;
            self.pages.iter_mut().for_each(|p| p.started = false);
            self.say([LOST, 0, 0, 0]);
        }
        self.tell();
    }

    /// After permanent focus loss, restart output when a page starts playback so the app can request focus again. A
    /// muted page may otherwise keep the old output open indefinitely.
    fn starts(&mut self) {
        let any = self.pages.iter_mut().fold(false, |any, p| std::mem::take(&mut p.started) | any);
        if any && std::mem::take(&mut self.speaker.lost) && let App::Open(fd) = &self.speaker.app {
            put(fd, Media { kind: PAUSE, ..Media::default() }, &[]);
        }
    }

    fn tell(&mut self) {
        let (played, on_way) = (self.speaker.played, self.speaker.on_way);
        self.pages.iter_mut().for_each(|p| p.tell(played, on_way));
    }

    /// Mix available audio and return the next wake-up time.
    fn play(&mut self, t: i64) -> Option<i64> {
        if self.speaker.goes_alone() && self.speaker.played < self.speaker.sent {
            let s = &mut self.speaker;
            let ahead = s.ahead(t);
            s.at += period(s.sent - ahead - s.played);
            s.played = s.sent - ahead;
            self.tell();
        }
        self.pages.retain(|p| !p.over || !p.waiting.is_empty() || p.last != [0.0; 2]);
        self.fed = self.pages.iter().map(|p| p.fed).fold(self.fed, i64::max);
        let s = &mut self.speaker;
        let has = self.pages.iter().any(|p| !p.waiting.is_empty() || p.last != [0.0; 2]);
        if has && let App::None(after) = s.app && t >= after {
            s.app = App::Asked(t);
            self.say([APP_SPEAKER, 0, 0, 0]);
        }
        let s = &mut self.speaker;
        if let App::Asked(since) = s.app && t - since < STALLED && s.sent == s.played {
            return Some(since + STALLED);
        }
        if !has {
            if s.ahead(t) == 0 && !s.paused && t - self.fed >= REST {
                if let App::Open(fd) = &s.app {
                    put(fd, Media { kind: PAUSE, ..Media::default() }, &[]);
                }
                (s.paused, s.lost) = (true, false);
                for page in &mut self.pages {
                    page.resume = page.taken > 0;
                }
            }
            if !s.paused {
                return Some(t + if s.sent > s.played { 10 * MILLI } else { REST - (t - self.fed).clamp(0, REST - MILLI) });
            }
            if self.pages.is_empty() && matches!(s.app, App::Open(_)) {
                if t - self.fed >= LET_GO {
                    s.app = App::None(t);
                    return None;
                }
                return Some(self.fed + LET_GO);
            }
            return None;
        }
        if s.sent == s.played {
            s.at = t;
        }
        if s.paused || s.sent == s.played {
            s.last_progress_ns = t;
        }
        s.paused = false;
        loop {
            let s = &mut self.speaker;
            let ahead = s.ahead(t);
            if ahead + BLOCK as u64 > AHEAD {
                if !s.goes_alone() && t - s.last_progress_ns > STALLED {
                    log!("the speaker does not play");
                    s.drop_app(t);
                    return Some(t);
                }
                return Some(t + period(ahead + BLOCK as u64 - AHEAD).max(MILLI / 2));
            }
            if !self.pages.iter().any(|p| !p.waiting.is_empty() || p.last != [0.0; 2]) {
                return Some(t + 10 * MILLI);
            }
            if ahead > LATEST && self.pages.iter().any(|p| p.late(t)) {
                return Some(t + period(ahead - LATEST));
            }
            let mut sum = [[0f32; 2]; BLOCK];
            self.pages.iter_mut().for_each(|p| p.mix(s.sent, &mut sum));
            if !s.write(&sum) {
                log!("the speaker does not take more");
                s.drop_app(t);
            }
        }
    }

    fn record(&mut self, t: i64, room: &mut [i16]) {
        let m = &mut self.microphone;
        let mut gone = false;
        while let App::Open(fd) = &m.app {
            let (at, samples) = match hear(fd, room) {
                Heard::Said(Media { kind: PCM, t: at, .. }, samples) => (at, samples),
                Heard::Nothing => break,
                Heard::Said(Media { kind, .. }, _) if kind != GONE => continue,
                _ => {
                    gone = true;
                    break;
                }
            };
            if m.waiting.is_empty() {
                let received = now();
                m.first = if at > received || at < received - 1000 * MILLI { received - period(samples.len() as u64) } else { at };
            }
            m.waiting.extend_from_slice(samples);
            while let Some(near) = m.waiting.first_chunk::<BLOCK>().copied() {
                let clean = match &mut m.echo {
                    Some(e) if m.pages.iter().any(|r| r.effects != 0) => {
                        let far = self.speaker.heard_at(m.first + EAR_AHEAD, &mut m.far);
                        e.clean(&near, &far).unwrap_or([0; BLOCK])
                    }
                    _ => near,
                };
                for r in m.pages.iter_mut().filter(|r| r.ready_reported) {
                    let said = Media { kind: PCM, a: BLOCK as u32, t: m.first, ..Media::default() };
                    put(&r.fd, said, if r.effects != 0 { &clean } else { &near });
                }
                m.first += period(BLOCK as u64);
                m.waiting.drain(..BLOCK);
            }
        }
        if gone {
            log!("the microphone is gone");
            m.app = App::None(t);
            let lost: Vec<Recorder> = m.pages.drain(..).collect();
            for r in &lost {
                put(&r.fd, Media { kind: GONE, ..Media::default() }, &[]);
                self.say([ENDED, r.number, 0, 0]);
            }
        }
    }

    /// Manage the shared microphone and configure the effects requested by active pages.
    fn recorders(&mut self, t: i64, room: &mut [i16]) {
        for r in &mut self.microphone.pages {
            r.over = !matches!(hear(&r.fd, room), Heard::Nothing); // A recorder should receive audio only. Unexpected input ends the session.
            if r.over {
                unsafe { libc::shutdown(r.fd.as_raw_fd(), libc::SHUT_RDWR) }; // Signal closure to the worker even if the page keeps its descriptor open.
            }
        }
        let m = &mut self.microphone;
        m.pages.retain(|r| !r.over);
        let wants = m.pages.iter().fold(0, |all, r| all | r.effects);
        if let Some(built) = m.building.as_ref().and_then(|b| b.try_recv().ok()) {
            (m.building, m.echo, m.far) = (None, built, Reference::default());
        }
        if m.pages.is_empty() {
            if matches!(m.app, App::Open(_)) {
                m.app = App::None(t);
                log!("microphone closed");
            }
            (m.echo, m.has) = (None, if m.building.is_some() { m.has } else { 0 });
            return;
        }
        if wants != 0 && wants != m.has && m.building.is_none() {
            let (give, built) = channel();
            let bell = self.bell.as_raw_fd();
            (m.has, m.building) = (wants, Some(built));
            std::thread::spawn(move || {
                let e = Echo::new(wants);
                let error = e.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
                log!("effects {wants} {error}");
                let _ = give.send(e.ok());
                unsafe { libc::eventfd_write(bell, 1) };
            });
        }
        if let App::None(_) = m.app {
            m.app = App::Asked(t);
            self.say([APP_MICROPHONE, 0, 0, 0]);
            return;
        }
        if matches!(m.app, App::Open(_)) && (m.building.is_none() || wants == 0) {
            let ready: Vec<u32> = m.pages.iter_mut().filter_map(|r| (!std::mem::replace(&mut r.ready_reported, true)).then_some(r.number)).collect();
            ready.into_iter().for_each(|n| self.say([RECORDS, n, 0, 0]));
        }
    }

    fn run(&mut self) -> io::Result<()> {
        let mut room = vec![0i16; 32768];
        loop {
            let next = self.play(now());
            let mut p = vec![self.control.as_raw_fd(), self.bell.as_raw_fd()];
            for app in [&self.speaker.app, &self.microphone.app] {
                p.push(if let App::Open(fd) = app { fd.as_raw_fd() } else { -1 });
            }
            p.extend(self.microphone.pages.iter().map(|r| r.fd.as_raw_fd()));
            let first = p.len();
            p.extend(self.pages.iter().map(|p| if p.over { -1 } else { p.fd.as_raw_fd() }));
            let mut p: Vec<libc::pollfd> = p.into_iter().map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
            let wait = next.map(|t| (t - now()).max(0)).map(|w| libc::timespec { tv_sec: w / 1_000_000_000, tv_nsec: w % 1_000_000_000 });
            let time = wait.as_ref().map_or(std::ptr::null(), |w| w as *const _);
            if let Err(e) = check(unsafe { libc::ppoll(p.as_mut_ptr(), p.len() as libc::nfds_t, time, std::ptr::null()) }) {
                if nepantla_link::retry(&e) {
                    continue;
                }
                return Err(e);
            }
            let t = now();
            for (page, _) in self.pages.iter_mut().zip(&p[first..]).filter(|(_, p)| p.revents != 0) {
                page.read(t, &mut room);
            }
            self.starts();
            if p[2].revents != 0 {
                self.app_plays(t, &mut room);
            }
            if p[3].revents != 0 {
                self.record(t, &mut room);
            }
            if p[1].revents != 0 {
                let mut n = 0;
                unsafe { libc::eventfd_read(self.bell.as_raw_fd(), &mut n) };
            }
            if p[0].revents != 0 && !self.control(t) {
                return Ok(());
            }
            if p[..2].iter().chain(&p[3..first]).any(|p| p.revents != 0) {
                self.recorders(t, &mut room);
            }
        }
    }
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "plugins") {
        std::process::exit(plugins::command(args.next().as_deref()));
    }
    unsafe { libc::prctl(libc::PR_SET_TIMERSLACK, 50_000) };
    check(unsafe { libc::fcntl(CONTROL, libc::F_SETFD, libc::FD_CLOEXEC) })?;
    let bell = unsafe { OwnedFd::from_raw_fd(check(libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK))?) };
    let speaker = Speaker {
        app: App::None(0),
        base: 0,
        sent: 0,
        played: 0,
        on_way: 0,
        at: now(),
        last_progress_ns: 0,
        paused: true,
        lost: false,
        past: vec![0; PAST],
    };
    let microphone = Microphone {
        pages: Vec::new(),
        app: App::None(0),
        waiting: Vec::new(),
        first: 0,
        far: Reference::default(),
        echo: None,
        has: 0,
        building: None,
    };
    let control = unsafe { OwnedFd::from_raw_fd(CONTROL) };
    Sound { control, bell, pages: Vec::new(), speaker, microphone, fed: 0 }.run()
}
