// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::hash::Hash;
use std::io::{self, Read};
use std::mem::{size_of, zeroed};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nepantla_link::{check, listen, pair, recv_with_fd, retry, send_with_fds};
use gtk::glib;
use gtk::prelude::*;
use serde_json::{Value, json};
use webkit6::prelude::*;

use crate::{SET_MEDIA_GESTURE, View, connected, emit, find, net, next_id, player, source, views};

const MEDIA: u32 = 524288;
const EV_PERMISSION: u32 = 64;
const EV_PERMISSION_CANCELED: u32 = 65;
pub const CMD_PERMISSION: u32 = 64;
const SOUND: &str = "nepantla-rtc-sound";
const CONTROL_FD: RawFd = 3;
const AUDIO: u32 = 1;
const VIDEO: u32 = 2;
const EFFECTS: u32 = 4 | 8 | 16;
const MAX_REQUEST: usize = 128 * 1024; // It may carry the address of what the page plays.
const MAX_LIST: usize = 12 * 1024;
const MAX_DOCUMENTS: usize = 256;
const MAX_OWN_DOCUMENTS: usize = 64; // Per-view cap to reserve capacity for other views.
const MAX_CAPTURE_REQUESTS: usize = 16; // Pending getUserMedia requests per document.
const MAX_BUSY: usize = 48;
const MAX_OWN_BUSY: usize = 16; // Concurrent requests per process.
const MAX_SPEAKERS: usize = 144;
const MAX_OWN_SPEAKERS: usize = 48;
const MAX_FOLLOWERS: usize = 128;
const MAX_OWN_FOLLOWERS: usize = 8;
const MAX_CAPTURES: usize = 64;
const MAX_OWN_CAPTURES: usize = 16; // Per process and device type.
const MAX_COPIED: usize = 2; // Shared camera slots awaiting a copy in one process.
const MAX_LENT: usize = 3; // Slots a single viewer can retain without copying.
const MAX_TURN: usize = 32; // Messages per page per scheduling turn.
const MAX_SIDE: u32 = 8192;
const REQUEST_TIME: Duration = Duration::from_secs(2);
const LIST_TIME: Duration = Duration::from_millis(1500);
const LATE_LIST_TIME: Duration = Duration::from_secs(10);
const SOUND_TIME: Duration = Duration::from_secs(11);
const OPENED_GRACE: Duration = Duration::from_millis(200);
const OPENED_TIME: Duration = Duration::from_secs(12);
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(30); // Expire unused approvals if the page never reports the result.
const REOPEN_TIME: Duration = Duration::from_secs(3); // Allow a brief reopen during camera resolution changes.
const LOOK: Duration = Duration::from_millis(15);

const RING: u32 = 5;
const FRAME: u32 = 6;
const RELEASE: u32 = 7;
const GONE: u32 = 10;

const SAY_SPEAKER: u32 = 1;
const SAY_MICROPHONE: u32 = 2;
const SAY_EFFECTS: u32 = 3;
const SAY_APP_SPEAKER: u32 = 4;
const SAY_APP_MICROPHONE: u32 = 5;
const SAY_RECORDS: u32 = 6;
const SAY_ENDED: u32 = 7;
const SAY_LOST: u32 = 8;

/// Tracks device permissions by document and active captures by process.
#[derive(Default)]
struct Shared {
    grants: HashMap<u32, Grant>, // Permissions keyed by document ID.
    pending_approvals: Vec<CaptureApproval>,
    ended: HashMap<(i32, u32), Instant>, // Last capture end time per process and device type.
    captures: Vec<Capture>,
    speakers: Vec<(i32, OwnedFd)>,
    results: HashMap<(i32, u32), (u64, i32)>, // Open count and last result per process and device type.
    opening: HashMap<(i32, u32), usize>,
    busy: HashMap<i32, usize>, // Active requests per process.
    sound: Option<Arc<OwnedFd>>,
    recorders: HashMap<u32, (i32, Sender<i32>)>, // Microphones keyed by their nepantla-rtc-sound IDs.
    last: u32,
    cameras: HashMap<u32, Arc<Camera>>,
}

struct Grant {
    pid: i32,
    kinds: u32,
    effects: u32,
}

/// Temporary authorization to open devices for one getUserMedia request.
struct CaptureApproval {
    document: u32,
    n: u64,
    pid: i32,
    kinds: u32,
    since: Instant,
}

struct Capture {
    pid: i32,
    kind: u32,
    number: u32,
    fd: OwnedFd,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);
static LIST: LazyLock<Mutex<List>> = LazyLock::new(Mutex::default);

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn shut(fd: &OwnedFd) {
    unsafe { libc::shutdown(fd.as_raw_fd(), libc::SHUT_RDWR) };
}

fn closed(fd: &OwnedFd) -> bool {
    wait(&[(fd.as_raw_fd(), 0)], Some(Duration::ZERO)).is_ok_and(|p| p[0] & (libc::POLLHUP | libc::POLLERR) != 0)
}

fn wait(fds: &[(RawFd, i16)], time: Option<Duration>) -> io::Result<Vec<i16>> {
    let mut p: Vec<libc::pollfd> = fds.iter().map(|&(fd, events)| libc::pollfd { fd, events, revents: 0 }).collect();
    let until = time.map(|t| Instant::now() + t);
    loop {
        let left = until.map_or(-1, |u| u.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000).min(1 << 30) as i32);
        match check(unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, left) }) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            r => return r.map(|_| p.iter().map(|p| p.revents).collect()),
        }
    }
}

fn less<K: Eq + Hash>(counts: &mut HashMap<K, usize>, key: &K) {
    if let Some(n) = counts.get_mut(key) {
        *n -= 1;
        if *n == 0 {
            counts.remove(key);
        }
    }
}

fn owner(fd: &OwnedFd) -> Option<i32> {
    let mut c: libc::ucred = unsafe { zeroed() };
    let mut n = size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe { libc::getsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut c).cast(), &mut n) };
    (r == 0 && c.pid > 0).then_some(c.pid)
}

fn ask_app(text: &str) -> Result<OwnedFd, i32> {
    match net::ask(0, MEDIA, text.as_bytes().to_vec(), false) {
        (0, Some(fd)) => Ok(fd),
        (0, None) => Err(net::FAILED),
        (code, _) => Err(code),
    }
}

impl Shared {
    fn number(&mut self) -> u32 {
        self.last = self.last.wrapping_add(1).max(1);
        self.last
    }

    /// Check whether any document in this process still has permission to use this device type.
    fn allows(&self, pid: i32, kind: u32) -> bool {
        self.grants.values().any(|g| g.pid == pid && g.kinds & kind != 0)
    }

    /// Opening a device requires a grant and either a pending authorization, an active capture or a recent close.
    fn may_open(&mut self, pid: i32, kind: u32) -> bool {
        self.sweep();
        self.pending_approvals.retain(|y| y.since.elapsed() < APPROVAL_TIMEOUT);
        self.allows(pid, kind)
            && (self.pending_approvals.iter().any(|y| y.pid == pid && y.kinds & kind != 0)
                || self.capturing(pid, kind)
                || self.ended.get(&(pid, kind)).is_some_and(|t| t.elapsed() < REOPEN_TIME))
    }

    /// Remove completed captures.
    fn sweep(&mut self) {
        for c in self.captures.extract_if(.., |c| closed(&c.fd)) {
            self.ended.insert((c.pid, c.kind), Instant::now());
        }
    }

    fn room(&mut self, pid: i32, kind: u32) -> Result<(), i32> {
        self.sweep();
        let own = self.captures.iter().filter(|c| c.pid == pid && c.kind == kind).count();
        if own < MAX_OWN_CAPTURES && self.captures.len() < MAX_CAPTURES { Ok(()) } else { Err(net::FAILED) }
    }

    fn effects(&self, pid: i32) -> u32 {
        self.grants.values().filter(|g| g.pid == pid && g.kinds & AUDIO != 0).fold(0, |all, g| all | g.effects)
    }

    /// Stop captures once no document in the process has permission to use them.
    fn cut(&mut self) {
        self.sweep();
        for c in std::mem::take(&mut self.captures) {
            if self.allows(c.pid, c.kind) {
                self.captures.push(c);
            } else {
                log!("rtc-media: process {} loses its {}", c.pid, name(c.kind));
                shut(&c.fd);
            }
        }
    }

    fn capturing(&self, pid: i32, kind: u32) -> bool {
        self.captures.iter().any(|c| c.pid == pid && c.kind == kind && !closed(&c.fd))
    }
}

fn name(kind: u32) -> &'static str {
    if kind == VIDEO { "camera" } else { "microphone" }
}

// Device enumeration

#[derive(Default)]
struct List {
    lines: Option<Vec<String>>, // Most recent device list from the app.
    known: bool,                // The app is sending device updates.
    followers: Vec<(i32, OwnedFd)>,
}

impl List {
    /// Cache changes and notify subscribers, including pages that previously received an empty list.
    fn set(&mut self, lines: Vec<String>) {
        if self.lines.as_ref() == Some(&lines) {
            return;
        }
        log!("rtc-media: {} devices now", lines.len());
        let p = packet(&lines);
        self.followers.retain(|(_, f)| send_with_fds(f.as_raw_fd(), &p, &[]).is_ok());
        self.lines = Some(lines.clone());
        on_main(move || tell_devices(&lines));
    }
}

fn list() -> MutexGuard<'static, List> {
    LIST.lock().unwrap_or_else(PoisonError::into_inner)
}

fn sane(line: &str) -> bool {
    let kind = line.split('\t').next().unwrap_or_default();
    line.len() < 4096 && matches!(kind, "camera" | "microphone" | "speaker") && !line.chars().any(|c| c.is_control() && c != '\t')
}

fn packet(lines: &[String]) -> Vec<u8> {
    let mut all = String::new();
    for l in lines.iter().filter(|l| !l.starts_with("speaker")) {
        if all.len() + l.len() < MAX_LIST {
            all.push_str(l);
            all.push('\n');
        }
    }
    all.push('\n');
    all.into_bytes()
}

fn devices() -> Result<Vec<String>, i32> {
    let mut l = list();
    if l.known {
        return l.lines.clone().ok_or(net::FAILED);
    }
    let pipe = match ask_app("devices") {
        Ok(p) => p,
        Err(e) => {
            log!("rtc-media: no list of devices: {e}");
            return l.lines.clone().ok_or(e);
        }
    };
    let mut reader = Lines { file: pipe.into(), text: Vec::new(), lines: Vec::new() };
    let mut late = false;
    match reader.next(Some(LIST_TIME)) {
        Ok(lines) => l.set(lines),
        Err(e) => {
            log!("rtc-media: no list of devices yet: {e}");
            late = e.kind() == io::ErrorKind::TimedOut;
            if !late {
                return l.lines.clone().ok_or(net::FAILED);
            }
        }
    }
    let follows = std::thread::Builder::new().spawn(move || {
        loop {
            let next = reader.next(std::mem::take(&mut late).then_some(LATE_LIST_TIME));
            let mut l = list();
            match next {
                Ok(lines) => l.set(lines),
                Err(_) => {
                    l.known = false;
                    return;
                }
            }
        }
    });
    l.known = follows.is_ok();
    l.lines.clone().ok_or(net::FAILED)
}

struct Lines {
    file: std::fs::File,
    text: Vec<u8>,
    lines: Vec<String>,
}

impl Lines {
    /// Read through the next blank line. Preserve partial input across timeouts.
    fn next(&mut self, time: Option<Duration>) -> io::Result<Vec<String>> {
        let until = time.map(|t| Instant::now() + t);
        loop {
            while let Some(n) = self.text.iter().position(|c| *c == b'\n') {
                let line = String::from_utf8_lossy(&self.text[..n]).into_owned();
                self.text.drain(..=n);
                if line.is_empty() {
                    return Ok(std::mem::take(&mut self.lines));
                }
                if sane(&line) && self.lines.len() < 64 {
                    self.lines.push(line);
                }
            }
            if wait(&[(self.file.as_raw_fd(), libc::POLLIN)], until.map(|u| u.saturating_duration_since(Instant::now())))?[0] == 0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let mut b = [0u8; 4096];
            match self.file.read(&mut b) {
                Ok(n) if n > 0 && self.text.len() < 65536 => self.text.extend_from_slice(&b[..n]),
                Ok(_) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Err(e) if retry(&e) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

fn has(lines: &[String], kinds: u32) -> bool {
    [AUDIO, VIDEO].into_iter().filter(|k| kinds & k != 0).all(|k| lines.iter().any(|l| l.split('\t').next() == Some(name(k))))
}

// GStreamer plugin requests

fn serve(socket: OwnedFd) {
    loop {
        if wait(&[(socket.as_raw_fd(), libc::POLLIN)], None).is_err() {
            return;
        }
        let kind = libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        let fd = unsafe { libc::accept4(socket.as_raw_fd(), std::ptr::null_mut(), std::ptr::null_mut(), kind) };
        if fd < 0 {
            if !retry(&io::Error::last_os_error()) {
                std::thread::sleep(Duration::from_millis(100));
            }
            continue;
        }
        let client = unsafe { OwnedFd::from_raw_fd(fd) };
        let Some(pid) = owner(&client) else { continue };
        {
            let busy = &mut shared().busy;
            if busy.values().sum::<usize>() >= MAX_BUSY || busy.get(&pid).is_some_and(|n| *n >= MAX_OWN_BUSY) {
                continue;
            }
            *busy.entry(pid).or_default() += 1;
        }
        let made = std::thread::Builder::new().spawn(move || {
            let played = answer(&client, pid);
            less(&mut shared().busy, &pid);
            if let Some((from, url)) = played {
                player::give(&client, from, &url);
            }
        });
        if made.is_err() {
            less(&mut shared().busy, &pid);
        }
    }
}

/// Gives back what waits for the app's content, for as long as the app needs: where it starts and its address.
fn answer(client: &OwnedFd, pid: i32) -> Option<(u64, String)> {
    let mut m = vec![0u8; MAX_REQUEST];
    if !wait(&[(client.as_raw_fd(), libc::POLLIN)], Some(REQUEST_TIME)).is_ok_and(|p| p[0] & libc::POLLIN != 0) {
        return None;
    }
    let n = recv_with_fd(client.as_raw_fd(), &mut m).0;
    let text = std::str::from_utf8(&m[..n.max(0) as usize]).ok()?;
    if let Some((from, url)) = text.strip_prefix("content ").and_then(|t| t.split_once(' ')) {
        return Some((from.parse().ok()?, url.to_owned()));
    }
    let words: Vec<&str> = text.split(' ').collect();
    let number = |i: usize| words.get(i).and_then(|w| w.parse::<u32>().ok());
    let r = match (words[0], words.len()) {
        ("devices", 1) => follow(pid),
        ("speaker", 3) if (number(1), number(2)) == (Some(48000), Some(2)) => speaker(pid),
        ("microphone", 3) if (number(1), number(2)) == (Some(48000), Some(1)) => open(pid, AUDIO, || microphone(pid)),
        ("camera", 5) => match (number(1), number(2), number(3), number(4)) {
            (Some(id), Some(w @ 2..=MAX_SIDE), Some(h @ 2..=MAX_SIDE), Some(f @ 1..=1000)) => open(pid, VIDEO, || camera(pid, id, [w, h, f])),
            _ => Err(net::FAILED),
        },
        _ => Err(net::FAILED),
    };
    if let Err(code) = &r {
        log!("rtc-media: process {pid} {:.32}: {code}", words[0]);
    }
    let _ = match r {
        Ok(fd) => send_with_fds(client.as_raw_fd(), &0i32.to_ne_bytes(), &[fd.as_raw_fd()]),
        Err(code) => send_with_fds(client.as_raw_fd(), &code.to_ne_bytes(), &[]),
    };
    None
}

fn open(pid: i32, kind: u32, f: impl FnOnce() -> Result<OwnedFd, i32>) -> Result<OwnedFd, i32> {
    let key = (pid, kind);
    {
        let mut s = shared();
        if !s.may_open(pid, kind) {
            return Err(net::NOT_MINE);
        }
        *s.opening.entry(key).or_default() += 1;
    }
    let r = f();
    let mut s = shared();
    less(&mut s.opening, &key);
    let last = s.results.entry(key).or_default();
    *last = (last.0 + 1, r.as_ref().err().copied().unwrap_or(0));
    s.cut(); // The document may have closed while the app was opening the device.
    r
}

/// Record when either side closes an active capture.
fn follow_end(capture: OwnedFd) {
    let made = std::thread::Builder::new().spawn(move || {
        let _ = wait(&[(capture.as_raw_fd(), 0)], None);
        shared().sweep();
    });
    if let Err(e) = made {
        log!("rtc-media: {e}");
    }
}

fn io_failed(e: io::Error) -> i32 {
    log!("rtc-media: {e}");
    net::FAILED
}

/// Send an empty list until the app responds, then push an update. Returning an error would make WebKit retry on the
/// page's main thread.
fn follow(pid: i32) -> Result<OwnedFd, i32> {
    let _ = devices();
    let (ours, theirs) = pair().map_err(io_failed)?;
    let mut l = list();
    send_with_fds(ours.as_raw_fd(), &packet(l.lines.as_deref().unwrap_or_default()), &[]).map_err(io_failed)?;
    l.followers.retain(|(_, f)| !closed(f));
    if l.followers.iter().filter(|(p, _)| *p == pid).count() >= MAX_OWN_FOLLOWERS {
        let oldest = l.followers.iter().position(|(p, _)| *p == pid);
        oldest.map(|i| l.followers.remove(i));
    }
    if l.followers.len() < MAX_FOLLOWERS {
        l.followers.push((pid, ours));
    }
    Ok(theirs)
}

// Audio

fn say(control: &OwnedFd, words: [u32; 4], fd: Option<&OwnedFd>) -> io::Result<()> {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_ne_bytes()).collect();
    send_with_fds(control.as_raw_fd(), &bytes, fd.map(AsRawFd::as_raw_fd).as_slice())
}

fn beside(name: &str) -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(name))
}

fn sound(s: &mut Shared) -> io::Result<Arc<OwnedFd>> {
    if let Some(c) = &s.sound {
        return Ok(c.clone());
    }
    let (ours, theirs) = pair()?;
    let raw = theirs.as_raw_fd();
    let mut c = Command::new(beside(SOUND)?);
    c.current_dir("/").stdin(Stdio::null()).env_remove("NEPANTLA_LINK").env_remove("NEPANTLA_NET");
    unsafe {
        c.pre_exec(move || {
            check(if raw == CONTROL_FD { libc::fcntl(raw, libc::F_SETFD, 0) } else { libc::dup2(raw, CONTROL_FD) })?;
            check(libc::close_range(CONTROL_FD as u32 + 1, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as i32)).map(drop)
        });
    }
    let mut child = c.spawn()?;
    log!("rtc-media: sound process {}", child.id());
    let ours = Arc::new(ours);
    s.sound = Some(ours.clone());
    let control = ours.clone();
    std::thread::spawn(move || {
        hear(&control);
        let lost = {
            let mut s = shared();
            if s.sound.take_if(|c| Arc::ptr_eq(c, &control)).is_some() {
                s.speakers.clear(); // the pages see it at once and ask again
            }
            s.captures.iter().filter(|c| c.kind == AUDIO).for_each(|c| shut(&c.fd));
            s.sweep();
            std::mem::take(&mut s.recorders)
        };
        for (pid, answer) in lost.into_values() {
            let _ = answer.send(net::FAILED);
            on_main(move || ended(pid, AUDIO, None));
        }
        let _ = child.kill();
        log!("rtc-media: sound process ended {:?}", child.wait().ok());
    });
    Ok(ours)
}

fn hear(control: &Arc<OwnedFd>) {
    loop {
        if wait(&[(control.as_raw_fd(), libc::POLLIN)], None).is_err() {
            return;
        }
        let mut m = [0u8; 16];
        let n = recv_with_fd(control.as_raw_fd(), &mut m).0;
        if n < 0 && retry(&io::Error::last_os_error()) {
            continue;
        }
        if n != 16 {
            return;
        }
        let w: [u32; 4] = std::array::from_fn(|i| u32::from_ne_bytes([m[4 * i], m[4 * i + 1], m[4 * i + 2], m[4 * i + 3]]));
        match w[0] {
            SAY_APP_SPEAKER | SAY_APP_MICROPHONE => {
                let control = control.clone();
                std::thread::spawn(move || {
                    let r = ask_app(if w[0] == SAY_APP_SPEAKER { "speaker 48000 2" } else { "microphone 48000 1" });
                    let code = r.as_ref().err().copied().unwrap_or(0) as u32;
                    if let Err(e) = say(&control, [w[0], code, 0, 0], r.as_ref().ok()) {
                        log!("rtc-media: sound: {e}");
                    }
                });
            }
            SAY_RECORDS => {
                let mut s = shared();
                if let Some((_, answer)) = s.recorders.get(&w[1]) {
                    let _ = answer.send(w[2] as i32);
                }
                if w[2] != 0 {
                    s.recorders.remove(&w[1]);
                }
            }
            SAY_ENDED => {
                let mut s = shared();
                // Shut down the socket even if the page retains its endpoint after capture ends.
                s.captures.iter().filter(|c| c.kind == AUDIO && c.number == w[1]).for_each(|c| shut(&c.fd));
                if let Some((pid, _)) = s.recorders.remove(&w[1]) {
                    on_main(move || ended(pid, AUDIO, None));
                }
            }
            SAY_LOST => on_main(pause),
            _ => {}
        }
    }
}

/// Pause audible media on all pages when another app takes permanent audio focus.
fn pause() {
    log!("rtc-media: the app lost the sound");
    for s in views() {
        let message = webkit6::UserMessage::new("nepantla-rtc-pause", None);
        s.web.send_message_to_page(&message, gtk::gio::Cancellable::NONE, |_| {});
    }
}

fn speaker(pid: i32) -> Result<OwnedFd, i32> {
    let (page, ours) = pair().map_err(io_failed)?;
    let mut s = shared();
    s.speakers.retain(|(_, f)| !closed(f));
    if s.speakers.len() >= MAX_SPEAKERS || s.speakers.iter().filter(|(p, _)| *p == pid).count() >= MAX_OWN_SPEAKERS {
        return Err(net::FAILED);
    }
    let control = sound(&mut s).map_err(io_failed)?;
    say(&control, [SAY_SPEAKER, 0, 0, 0], Some(&ours)).map_err(io_failed)?;
    s.speakers.push((pid, ours));
    Ok(page)
}

fn microphone(pid: i32) -> Result<OwnedFd, i32> {
    let (page, ours) = pair().map_err(io_failed)?;
    let seen = ours.try_clone().map_err(io_failed)?;
    let (give, answer) = channel();
    let number = {
        let mut s = shared();
        s.room(pid, AUDIO)?;
        let (number, control, effects) = (s.number(), sound(&mut s).map_err(io_failed)?, s.effects(pid));
        say(&control, [SAY_MICROPHONE, number, effects, 0], Some(&ours)).map_err(io_failed)?;
        let live: HashSet<u32> = s.captures.iter().map(|c| c.number).collect();
        let opening = !s.opening.is_empty();
        s.recorders.retain(|n, _| opening || live.contains(n));
        s.recorders.insert(number, (pid, give));
        s.captures.push(Capture { pid, kind: AUDIO, number, fd: ours });
        number
    };
    match answer.recv_timeout(SOUND_TIME).unwrap_or(net::FAILED) {
        0 => {
            follow_end(seen);
            Ok(page)
        }
        code => {
            let mut s = shared();
            s.recorders.remove(&number);
            s.captures.retain(|c| c.number != number);
            Err(code)
        }
    }
}

// Camera sharing

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Message {
    kind: u32,
    a: u32,
    b: u32,
    c: u32,
    t: i64,
}

const MESSAGE: usize = size_of::<Message>();

fn read(fd: &OwnedFd) -> io::Result<Option<(Message, Option<OwnedFd>)>> {
    let mut m = [0u8; MESSAGE];
    let (n, fd) = recv_with_fd(fd.as_raw_fd(), &mut m);
    match n {
        n if n < 0 => {
            let e = io::Error::last_os_error();
            if retry(&e) { Ok(None) } else { Err(e) }
        }
        n if n as usize == MESSAGE => Ok(Some((unsafe { m.as_ptr().cast::<Message>().read_unaligned() }, fd))),
        _ => Err(io::ErrorKind::UnexpectedEof.into()),
    }
}

fn write(fd: &OwnedFd, m: Message, memory: Option<&OwnedFd>) -> bool {
    let bytes = unsafe { std::slice::from_raw_parts((&raw const m).cast::<u8>(), MESSAGE) };
    send_with_fds(fd.as_raw_fd(), bytes, memory.map(AsRawFd::as_raw_fd).as_slice()).is_ok()
}

/// Share one Android camera across viewers. Reopen it when a viewer requests a larger resolution.
struct Camera {
    id: u32,
    bell: OwnedFd,
    state: Mutex<CameraState>,
}

#[derive(Default)]
struct CameraState {
    joining: Vec<Viewer>,
    over: bool,
}

struct Viewer {
    pid: i32,
    fd: Arc<OwnedFd>,
    wants: [u32; 3],
    rings: u32,             // Number of rings sent to this viewer.
    holds: BTreeMap<(u32, u32), Held>, // Slots awaiting release, keyed by app ring ID and slot.
    answer: Option<Sender<i32>>,
}

struct Held {
    ring: u32, // Ring ID assigned to this viewer.
    lent: bool,
}

struct Ring {
    number: u32,
    memory: OwnedFd,
    ring_message: Message,
}

fn camera(pid: i32, id: u32, wants: [u32; 3]) -> Result<OwnedFd, i32> {
    let (page, ours) = pair().map_err(io_failed)?;
    let ours = Arc::new(ours);
    let (give, answer) = channel();
    let (cut, seen) = (ours.try_clone().map_err(io_failed)?, ours.try_clone().map_err(io_failed)?);
    let viewer = Viewer { pid, fd: ours.clone(), wants, rings: 0, holds: BTreeMap::new(), answer: Some(give) };
    let number = {
        let mut s = shared();
        s.room(pid, VIDEO)?;
        let number = s.number();
        s.captures.push(Capture { pid, kind: VIDEO, number, fd: cut });
        let known = s.cameras.get(&id).cloned();
        let mut viewer = Some(viewer);
        if let Some(c) = known {
            let mut state = c.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !state.over {
                state.joining.extend(viewer.take());
                unsafe { libc::eventfd_write(c.bell.as_raw_fd(), 1) };
            }
        }
        if let Some(v) = viewer {
            let bell = check(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) }).map_err(io_failed)?;
            let bell = unsafe { OwnedFd::from_raw_fd(bell) };
            let c = Arc::new(Camera { id, bell, state: Mutex::new(CameraState { joining: vec![v], over: false }) });
            let runs = c.clone();
            std::thread::Builder::new().spawn(move || runs.run()).map_err(io_failed)?;
            s.cameras.insert(id, c);
        }
        number
    };
    match answer.recv_timeout(SOUND_TIME).unwrap_or(net::FAILED) {
        0 => {
            follow_end(seen);
            Ok(page)
        }
        code => {
            // Only a successful open qualifies for the reopen grace period.
            shared().captures.retain(|c| c.number != number);
            shut(&ours);
            Err(code)
        }
    }
}

impl Camera {
    fn open(&self, size: [u32; 3]) -> Result<OwnedFd, i32> {
        ask_app(&format!("camera {} {} {} {}", self.id, size[0], size[1], size[2]))
    }

    fn run(self: Arc<Self>) {
        let (mut viewers, mut size, mut app, mut opened) = (Vec::<Viewer>::new(), [0; 3], None::<OwnedFd>, 0u32);
        let mut rings: VecDeque<Ring> = VecDeque::new();
        let mut used: HashMap<(u32, u32), u32> = HashMap::new(); // Reference count per camera ring and slot.
        let mut first_ring = 0; // Older rings belong to a closed session.
        loop {
            let new = {
                let mut s = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                let new = std::mem::take(&mut s.joining);
                if new.is_empty() && viewers.is_empty() {
                    s.over = true;
                    break;
                }
                new
            };
            viewers.extend(new);
            let want = viewers.iter().fold(size, |s, v| std::array::from_fn(|i| s[i].max(v.wants[i])));
            if app.is_none() || want != size {
                let was = app.take(); // Serialize open requests for the same camera.
                drop(was);
                (first_ring, opened) = (opened, opened);
                rings.clear();
                used.clear();
                viewers.iter_mut().for_each(|v| v.holds.clear());
                let r = self.open(want).or_else(|e| if size[0] != 0 && size != want { self.open(size).map_err(|_| e) } else { Err(e) });
                match r {
                    Ok(fd) => {
                        size = want;
                        app = Some(fd);
                    }
                    Err(code) => {
                        for v in viewers.drain(..) {
                            self.lose(v, code);
                        }
                        size = [0; 3];
                        continue;
                    }
                }
            }
            for v in &mut viewers {
                if let Some(a) = v.answer.take() {
                    let _ = a.send(0);
                    if let Some(r) = rings.back() {
                        v.ring(r);
                    }
                }
            }
            let Some(camera) = &app else { continue };
            let mut fds = vec![(self.bell.as_raw_fd(), libc::POLLIN), (camera.as_raw_fd(), libc::POLLIN)];
            fds.extend(viewers.iter().map(|v| (v.fd.as_raw_fd(), libc::POLLIN)));
            let Ok(events) = wait(&fds, None) else { continue };
            if events[0] != 0 {
                let mut n = 0;
                unsafe { libc::eventfd_read(self.bell.as_raw_fd(), &mut n) };
            }
            let free = |used: &mut HashMap<(u32, u32), u32>, slot: (u32, u32)| {
                let Some(n) = used.get_mut(&slot) else { return };
                *n -= 1;
                if *n == 0 {
                    used.remove(&slot);
                    write(camera, Message { kind: RELEASE, a: slot.1, b: slot.0 - first_ring, ..Message::default() }, None);
                }
            };
            let mut left = Vec::new();
            for (i, v) in viewers.iter_mut().enumerate().filter(|(i, _)| events[i + 2] != 0) {
                for _ in 0..MAX_TURN {
                    match read(&v.fd) {
                        Ok(None) => break,
                        Ok(Some((Message { kind: RELEASE, a, b, .. }, _))) => {
                            let slot = v.holds.iter().find(|(k, h)| k.1 == a && h.ring == b).map(|(k, _)| *k);
                            if let Some(slot) = slot {
                                v.holds.remove(&slot);
                                free(&mut used, slot);
                            }
                        }
                        Ok(Some(_)) | Err(_) => {
                            left.push(i);
                            break;
                        }
                    }
                }
            }
            for i in left.into_iter().rev() {
                let v = viewers.swap_remove(i);
                shut(&v.fd);
                v.holds.into_keys().for_each(|slot| free(&mut used, slot));
            }
            let mut gone = false;
            while events[1] != 0 {
                match read(camera) {
                    Ok(None) => break,
                    Ok(Some((ring_message @ Message { kind: RING, .. }, Some(memory)))) => {
                        let r = Ring { number: opened, memory: read_only(memory), ring_message };
                        opened += 1;
                        viewers.iter_mut().for_each(|v| v.ring(&r));
                        rings.push_back(r);
                        while rings.len() > 1 {
                            rings.pop_front();
                        }
                    }
                    Ok(Some((m @ Message { kind: FRAME, .. }, _))) => {
                        let Some(r) = rings.back() else { continue };
                        let (slot, mut n) = ((r.number, m.a), 0);
                        // WebKit may keep several frames until new ones arrive. Lend slots directly to a single
                        // viewer up to MAX_LENT. Otherwise require a prompt copy and limit outstanding slots per
                        // process so a stalled viewer cannot block the others.
                        let alone = viewers.len() == 1;
                        let mut at: HashMap<i32, HashSet<(u32, u32)>> = HashMap::new();
                        for v in &viewers {
                            at.entry(v.pid).or_default().extend(v.holds.iter().filter(|(_, h)| !h.lent).map(|(k, _)| *k));
                        }
                        for v in &mut viewers {
                            let own = at.entry(v.pid).or_default();
                            let lent = alone && v.holds.values().filter(|h| h.lent).count() < MAX_LENT;
                            let room = lent || v.holds.values().all(|h| h.lent) && (own.contains(&slot) || own.len() < MAX_COPIED);
                            let takes = v.rings > 0 && room && !v.holds.contains_key(&slot);
                            if takes && write(&v.fd, Message { c: !lent as u32, ..m }, None) {
                                v.holds.insert(slot, Held { ring: v.rings - 1, lent });
                                if !lent {
                                    own.insert(slot);
                                }
                                n += 1;
                            }
                        }
                        used.insert(slot, n + 1);
                        free(&mut used, slot);
                    }
                    Ok(Some((Message { kind: GONE, .. }, _))) | Err(_) => {
                        gone = true;
                        break;
                    }
                    Ok(Some(_)) => {}
                }
            }
            if gone {
                log!("rtc-media: camera {} is gone", self.id);
                app = None;
                size = [0; 3];
                for v in viewers.drain(..) {
                    self.lose(v, net::FAILED);
                }
            }
        }
        let mut s = shared();
        if s.cameras.get(&self.id).is_some_and(|c| Arc::ptr_eq(c, &self)) {
            s.cameras.remove(&self.id);
        }
    }

    fn lose(&self, mut v: Viewer, code: i32) {
        match v.answer.take() {
            Some(a) => {
                let _ = a.send(code);
            }
            None => {
                write(&v.fd, Message { kind: GONE, ..Message::default() }, None);
                shut(&v.fd);
                let (pid, id) = (v.pid, self.id);
                on_main(move || ended(pid, VIDEO, Some(id)));
            }
        }
    }
}

impl Viewer {
    fn ring(&mut self, r: &Ring) {
        if write(&self.fd, r.ring_message, Some(&r.memory)) {
            self.rings += 1;
        }
    }
}

/// Give viewers read-only access because the app and other pages share the same frames.
fn read_only(memory: OwnedFd) -> OwnedFd {
    match std::fs::File::open(format!("/proc/self/fd/{}", memory.as_raw_fd())) {
        Ok(f) => f.into(),
        Err(e) => {
            log!("rtc-media: frames not read-only: {e}");
            memory
        }
    }
}

// Document state on the main thread

struct Document {
    view: u32,
    pid: i32,
    link: OwnedFd,
    origin: String,
    lists: Option<u64>, // Pending device enumeration request ID.
    requests: Vec<CaptureRequest>,
    watch: u32,
}

/// Tracks a getUserMedia request from device enumeration through capture startup.
struct CaptureRequest {
    n: u64,
    kinds: u32,
    effects: u32,
    stage: Stage,
    before: [u64; 2],
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Listing,
    AwaitingApp(u32), // Request ID sent to the Android app.
    Allowed,
    Used, // WebKit consumed this approval.
}

#[derive(Default)]
struct Media {
    documents: HashMap<u32, Document>,
    last: u32,
    listing: bool,
    tops: HashMap<u32, String>, // Last committed top-level URL by view.
}

thread_local! {
    static MEDIA_STATE: RefCell<Media> = RefCell::default();
}

fn media<T>(f: impl FnOnce(&mut Media) -> T) -> T {
    MEDIA_STATE.with_borrow_mut(f)
}

fn on_main(f: impl FnOnce() + Send + 'static) {
    glib::idle_add_once(f);
}

/// Open the media socket.
pub fn start(bridge: &str) {
    match listen(Path::new(&format!("{bridge}/nepantla-rtc-media")), libc::SOCK_SEQPACKET) {
        Ok(socket) => {
            std::thread::spawn(move || serve(socket));
        }
        Err(e) => log!("rtc-media: {e}"),
    }
    if std::env::var_os("GST_REGISTRY").is_none()
        && let Err(e) = std::fs::create_dir_all(glib::user_cache_dir().join("gstreamer-1.0"))
    {
        log!("rtc-media: no folder for the list of plugins: {e}");
    }
}

/// Configure each WebView before its first navigation.
pub fn dress(settings: &webkit6::Settings) {
    settings.set_enable_media_stream(true);
    let Some(all) = webkit6::Settings::all_features() else { return };
    // Allow background capture and expose device labels as soon as the app grants permission.
    let off = ["GetUserMediaRequiresFocus", "ExposeCaptureDevicesAfterCapture"];
    for f in (0..all.length()).filter_map(|i| all.get(i)) {
        let Some(name) = f.identifier() else { continue };
        let on = name == "MediaStreamTrackProcessing"; // Enable worker-based track processing for rtc-media.js.
        if on || off.contains(&name.as_str()) {
            settings.set_feature_enabled(&f, on);
        }
    }
}

/// Accept navigation. If the app allows autoplay with sound, set the website policy on the navigation decision.
pub fn accept(s: &View, d: &webkit6::PolicyDecision) {
    if s.kept.borrow().options.as_ref().is_none_or(|o| o.flags & SET_MEDIA_GESTURE != 0) {
        d.use_();
    } else {
        d.use_with_policies(&webkit6::WebsitePolicies::builder().autoplay(webkit6::AutoplayPolicy::Allow).build());
    }
}

/// Apply the same autoplay policy to default navigation actions. Return false for decisions WebKit should handle.
pub fn accept_default(id: u32, web: &webkit6::WebView, d: &webkit6::PolicyDecision, kind: webkit6::PolicyDecisionType) -> bool {
    let s = source(id, web).filter(|_| kind == webkit6::PolicyDecisionType::NavigationAction);
    s.map(|s| accept(&s, d)).is_some()
}

/// WebKit identifies the view but omits the requesting document. Consume one approval for the same device
/// types in this view. `opened` reconciles approvals when concurrent requests complete out of order.
pub fn watch(id: u32, web: &webkit6::WebView) {
    media(|m| m.tops.retain(|i, _| *i != id && find(*i).is_some()));
    web.connect_load_changed(move |v, e| {
        // Save the URL at commit time. A later permission check may run during the next navigation.
        if e == webkit6::LoadEvent::Committed && source(id, v).is_some() {
            media(|m| m.tops.insert(id, v.uri().unwrap_or_default().into()));
        }
    });
    web.connect_permission_request(move |v, r| {
        let Some(r) = r.downcast_ref::<webkit6::UserMediaPermissionRequest>() else { return false };
        let kinds = if r.is_for_audio_device() { AUDIO } else { 0 } | if r.is_for_video_device() { VIDEO } else { 0 };
        let mine = source(id, v).is_some();
        let good = kinds != 0 && mine && media(|m| {
            let mut requests = m.documents.values_mut().filter(|d| d.view == id).flat_map(|d| &mut d.requests);
            requests.find(|a| a.stage == Stage::Allowed && a.kinds == kinds).map(|a| a.stage = Stage::Used).is_some()
        });
        if good {
            r.allow();
        } else {
            log!("view {id} rtc-media {kinds} refused for WebKit");
            r.deny();
        }
        true
    });
    web.connect_query_permission_state(move |_, q| {
        let kind = match q.name().as_deref() {
            Some("camera") => VIDEO,
            Some("microphone") => AUDIO,
            _ => return false,
        };
        // WebKit reports the top-level origin for every frame, so a frame's grant also exposes device labels to the
        // top page.
        let s = shared();
        let known = media(|m| m.documents.iter().any(|(n, d)| d.view == id && s.grants.get(n).is_some_and(|g| g.kinds & kind != 0)));
        q.finish(if known { webkit6::PermissionState::Granted } else { webkit6::PermissionState::Prompt });
        true
    });
}

/// Check whether the reported origin is eligible for media capture.
fn trusted(origin: &str) -> bool {
    let Some(rest) = origin.strip_suffix('/').filter(|_| origin.len() < 2048 && origin.is_ascii()) else { return false };
    if let Some(host) = rest.strip_prefix("https://") {
        return !host.is_empty() && !host.contains(['/', '@', ' ']);
    }
    let Some(host) = rest.strip_prefix("http://") else { return rest == "file://" };
    let name = if host.starts_with('[') { host.split_inclusive(']').next() } else { host.split(':').next() }.unwrap_or_default();
    name == "localhost" || name.ends_with(".localhost") || name == "[::1]" || name.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback())
}

/// Format the origin with a trailing slash to match WebKit's Document::origin.
fn origin_of(uri: &str) -> Option<String> {
    let uri = uri.strip_prefix("blob:").unwrap_or(uri);
    if uri.starts_with("file:") {
        return Some("file:///".to_owned());
    }
    let (scheme, rest) = uri.split_once("://")?;
    let place = rest.split(['/', '?', '#']).next()?;
    Some(format!("{scheme}://{}/", place.rsplit('@').next()?))
}

/// The worker can verify the top-level URL independently. The web process supplies frame origins, but a frame cannot
/// capture under an ineligible top page. For a window without a committed URL, require a matching origin in a live
/// view.
fn vouched(m: &Media, view: u32, origin: &str) -> bool {
    match m.tops.get(&view).map(String::as_str).filter(|t| !t.is_empty() && !t.starts_with("about:")) {
        Some(top) => origin_of(top).is_some_and(|o| trusted(&o)),
        None => m.tops.iter().any(|(id, t)| find(*id).is_some() && origin_of(t).as_deref() == Some(origin)),
    }
}

unsafe extern "C" {
    // glib-rs has this one in a crate of its own
    pub(crate) fn g_unix_fd_add_full(
        priority: i32, fd: RawFd, conditions: u32, f: unsafe extern "C" fn(RawFd, u32, *mut c_void) -> i32, data: *mut c_void,
        gone: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> u32;
}

unsafe extern "C" fn readable(_fd: RawFd, _conditions: u32, data: *mut c_void) -> i32 {
    let id = data as usize as u32;
    let goes_on = heard(id);
    if !goes_on {
        forget(id, true);
    }
    goes_on as i32
}

/// Register the document's socket and origin on its first nepantla-rtc-ask message.
pub fn register_document(s: &View, m: &webkit6::UserMessage) -> bool {
    let origin = m.parameters().and_then(|p| p.get::<(String,)>()).map(|p| p.0).unwrap_or_default();
    let fd = m.fd_list().and_then(|l| l.get(0).ok());
    let added = fd.ok_or("no socket".to_owned()).and_then(|fd| add(s.id, fd, origin));
    if let Err(e) = &added {
        log!("view {} rtc-media document refused: {e}", s.id);
    }
    m.send_reply(&webkit6::UserMessage::new(if added.is_ok() { "nepantla-rtc-ask" } else { "refused" }, None));
    true
}

fn add(view: u32, link: OwnedFd, origin: String) -> Result<(), String> {
    let pid = owner(&link).ok_or("whose?")?;
    if !trusted(&origin) || !media(|m| vouched(m, view, &origin)) {
        return Err(format!("not from {} bytes of origin", origin.len()));
    }
    if !room(view) {
        return Err("too many documents".to_owned());
    }
    check(unsafe { libc::fcntl(link.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) }).map_err(|e| e.to_string())?;
    media(|m| {
        m.last = m.last.wrapping_add(1).max(1);
        let id = m.last;
        let conditions = glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR;
        // Yield to app commands and main-thread callbacks so a busy document cannot monopolize the event loop.
        let turn = glib::ffi::G_PRIORITY_DEFAULT_IDLE;
        let watch = unsafe { g_unix_fd_add_full(turn, link.as_raw_fd(), conditions.bits(), readable, id as usize as *mut c_void, None) };
        m.documents.insert(id, Document { view, pid, link, origin, lists: None, requests: Vec::new(), watch });
        Ok(())
    })
}

/// If the document limit is reached, evict the oldest idle document without a grant. It can reconnect on demand.
fn room(view: u32) -> bool {
    let (full, idle) = media(|m| {
        let crowded = m.documents.values().filter(|d| d.view == view).count() >= MAX_OWN_DOCUMENTS;
        let s = shared();
        let idle = m.documents.iter().filter(|(id, d)| {
            (!crowded || d.view == view) && d.lists.is_none() && d.requests.is_empty() && !s.grants.contains_key(id)
        });
        (crowded || m.documents.len() >= MAX_DOCUMENTS, idle.map(|(id, _)| *id).min())
    });
    if let Some(id) = idle.filter(|_| full) {
        forget(id, false);
    }
    !full || idle.is_some()
}

fn forget(id: u32, by_itself: bool) {
    let Some(d) = media(|m| m.documents.remove(&id)) else { return };
    if !by_itself {
        unsafe { glib::ffi::g_source_remove(d.watch) };
    }
    for a in &d.requests {
        if let Stage::AwaitingApp(number) = a.stage {
            emit(EV_PERMISSION_CANCELED, d.view, number, 0, "");
        }
    }
    let mut s = shared();
    s.grants.remove(&id);
    s.pending_approvals.retain(|y| y.document != id);
    s.cut();
    if !s.grants.values().any(|g| g.pid == d.pid) {
        s.results.retain(|(pid, _), _| *pid != d.pid);
        s.ended.retain(|(pid, _), _| *pid != d.pid);
    }
}

/// Revoke all document permissions for a view when the page, process or view closes.
pub fn gone(view: u32) {
    let ids: Vec<u32> = media(|m| m.documents.iter().filter(|(_, d)| d.view == view).map(|(id, _)| *id).collect());
    ids.into_iter().for_each(|id| forget(id, false));
}

fn tell(id: u32, v: &Value) {
    let text = v.to_string();
    let sent = media(|m| m.documents.get(&id).map(|d| send_with_fds(d.link.as_raw_fd(), text.as_bytes(), &[])));
    if let Some(Err(e)) = sent {
        log!("rtc-media document {id} does not hear: {e}");
    }
}

fn all(pid: Option<i32>) -> Vec<u32> {
    media(|m| m.documents.iter().filter(|(_, d)| pid.is_none_or(|p| p == d.pid)).map(|(id, _)| *id).collect())
}

fn tell_devices(lines: &[String]) {
    all(None).into_iter().for_each(|id| tell(id, &json!({"devices": lines})));
}

fn ended(pid: i32, kind: u32, camera: Option<u32>) {
    all(Some(pid)).into_iter().for_each(|id| tell(id, &json!({"ended": kind, "camera": camera})));
}

fn heard(id: u32) -> bool {
    for _ in 0..MAX_TURN {
        let mut b = [0u8; 1024];
        let Some(fd) = media(|m| m.documents.get(&id).map(|d| d.link.as_raw_fd())) else { return false };
        let n = recv_with_fd(fd, &mut b).0;
        if n < 0 && retry(&io::Error::last_os_error()) {
            return true;
        }
        if n <= 0 {
            return false;
        }
        let Ok(m) = serde_json::from_slice::<Value>(&b[..n as usize]) else { return false };
        let word = |k: &str| m[k].as_u64().unwrap_or(0) as u32;
        let (n, kinds, effects) = (m["n"].as_u64().unwrap_or(0), word("kinds") & (AUDIO | VIDEO), word("effects") & EFFECTS);
        match m["op"].as_str() {
            Some("ask") => queue_capture_request(id, CaptureRequest { n, kinds, effects, stage: Stage::Listing, before: [0; 2] }),
            Some("opened") => opened(id, n, m["of"].as_u64().unwrap_or(0), kinds),
            Some("effects") => change(id, effects),
            Some("devices") => {
                media(|m| m.documents.get_mut(&id).map(|d| d.lists = Some(n)));
                want_devices();
            }
            _ => return false,
        }
    }
    true
}

fn queue_capture_request(id: u32, a: CaptureRequest) {
    let n = a.n;
    let taken = a.kinds != 0 && connected() && media(|m| {
        let d = m.documents.get_mut(&id).filter(|d| d.requests.len() < MAX_CAPTURE_REQUESTS);
        d.map(|d| d.requests.push(a)).is_some()
    });
    if taken {
        want_devices();
    } else {
        tell(id, &json!({"n": n, "kinds": 0}));
    }
}

/// Share one device enumeration request among all waiting documents.
fn want_devices() {
    if media(|m| std::mem::replace(&mut m.listing, true)) {
        return;
    }
    let made = std::thread::Builder::new().spawn(|| {
        let lines = devices();
        on_main(move || listed(lines.as_deref().ok()));
    });
    if let Err(e) = made {
        log!("rtc-media: {e}");
        on_main(|| listed(None));
    }
}

/// A missing reply allows another attempt on the next request.
fn listed(lines: Option<&[String]>) {
    media(|m| m.listing = false);
    for id in all(None) {
        let Some((view, origin, lists, requests)) = media(|m| {
            m.documents.get_mut(&id).map(|d| {
                let requests: Vec<CaptureRequest> = d.requests.extract_if(.., |a| a.stage == Stage::Listing).collect();
                (d.view, d.origin.clone(), d.lists.take(), requests)
            })
        }) else { continue };
        if let Some(n) = lists {
            tell(id, &json!({"n": n, "devices": lines}));
        }
        for mut a in requests {
            if !has(lines.unwrap_or_default(), a.kinds) {
                tell(id, &json!({"n": a.n, "kinds": 0, "none": true}));
                continue;
            }
            let (number, kinds) = (next_id(), a.kinds);
            a.stage = Stage::AwaitingApp(number);
            media(|m| m.documents.get_mut(&id).map(|d| d.requests.push(a)));
            emit(EV_PERMISSION, view, number, kinds, &origin);
        }
    }
}

/// Reject the entire getUserMedia request if the app grants only some of the requested devices.
pub fn answered(view: u32, number: u32, kinds: u32) {
    let decision = media(|m| {
        let (id, d, i) = m.documents.iter_mut().filter(|(_, d)| d.view == view).find_map(|(id, d)| {
            let i = d.requests.iter().position(|a| a.stage == Stage::AwaitingApp(number))?;
            Some((*id, d, i))
        })?;
        let a = &mut d.requests[i];
        let (n, requested_kinds, given) = (a.n, a.kinds, kinds & a.kinds == a.kinds);
        if given {
            a.stage = Stage::Allowed;
            let mut s = shared();
            let g = s.grants.entry(id).or_insert(Grant { pid: d.pid, kinds: 0, effects: 0 });
            g.kinds |= requested_kinds;
            if requested_kinds & AUDIO != 0 {
                g.effects = a.effects;
            }
            a.before = [AUDIO, VIDEO].map(|k| s.results.get(&(d.pid, k)).map_or(0, |r| r.0));
            s.pending_approvals.push(CaptureApproval { document: id, n, pid: d.pid, kinds: requested_kinds, since: Instant::now() });
        } else {
            d.requests.remove(i);
            shared().ended.retain(|(pid, k), _| *pid != d.pid || requested_kinds & *k == 0);
        }
        Some((id, d.pid, n, requested_kinds, given))
    });
    let Some((id, pid, n, requested_kinds, given)) = decision else { return };
    tell(id, &json!({"n": n, "kinds": if given { requested_kinds } else { 0 }}));
    if given && requested_kinds & AUDIO != 0 {
        effects(pid);
    }
}

fn change(id: u32, effects_now: u32) {
    let pid = {
        let mut s = shared();
        let Some(g) = s.grants.get_mut(&id) else { return };
        g.effects = effects_now;
        g.pid
    };
    effects(pid);
}

fn effects(pid: i32) {
    let s = shared();
    let now = s.effects(pid);
    let Some(control) = &s.sound else { return };
    for c in s.captures.iter().filter(|c| c.pid == pid && c.kind == AUDIO) {
        let _ = say(control, [SAY_EFFECTS, c.number, now, 0], None);
    }
}

/// Match a getUserMedia result to the original `request_id`. Keep its temporary approval until the device open
/// attempts finish.
fn opened(id: u32, n: u64, request_id: u64, kinds: u32) {
    let capture_state = media(|m| {
        let d = m.documents.get_mut(&id)?;
        let i = d.requests.iter().position(|a| a.n == request_id && matches!(a.stage, Stage::Allowed | Stage::Used))?;
        let (a, view, pid) = (d.requests.remove(i), d.view, d.pid);
        if a.stage == Stage::Allowed {
            // WebKit may have consumed another matching approval. Restore it for the request still waiting.
            let mut requests = m.documents.values_mut().filter(|d| d.view == view).flat_map(|d| &mut d.requests);
            requests.find(|o| o.stage == Stage::Used && o.kinds == a.kinds).map(|o| o.stage = Stage::Allowed);
        }
        Some((pid, a.before))
    });
    if let Some((pid, before)) = capture_state {
        check_capture_status(id, [n, request_id], kinds, pid, before, Instant::now());
    }
}

/// WebKit can return tracks before the devices open. Notify the page once capture starts, fails or times out.
fn check_capture_status(id: u32, [n, request_id]: [u64; 2], kinds: u32, pid: i32, before: [u64; 2], since: Instant) {
    let (mut failed, mut waits) = (0, false);
    {
        let s = shared();
        for (i, k) in [AUDIO, VIDEO].into_iter().enumerate().filter(|(_, k)| kinds & k != 0) {
            match s.results.get(&(pid, k)) {
                _ if s.opening.contains_key(&(pid, k)) => waits = true,
                Some((count, code)) if *count > before[i] => failed |= if *code != 0 { k } else { 0 },
                _ if s.capturing(pid, k) && since.elapsed() > OPENED_GRACE => {} // WebKit reused an existing capture.
                _ => waits = true,
            }
        }
    }
    if waits && failed == 0 && since.elapsed() < OPENED_TIME {
        glib::timeout_add_local_once(LOOK, move || check_capture_status(id, [n, request_id], kinds, pid, before, since));
        return;
    }
    shared().pending_approvals.retain(|y| (y.document, y.n) != (id, request_id));
    tell(id, &json!({"n": n, "failed": failed}));
}
