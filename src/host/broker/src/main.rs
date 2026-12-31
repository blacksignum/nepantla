// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use nepantla_link::{Order, check, listen, pair, retry};

const MAGIC: &[u8; 4] = b"NPT\x03";
const CLEARED: &[u8; 4] = b"NPC\x02";
const PROVIDER: &str = "io.github.blacksignum.nepantla";
const TOKEN: usize = 32;
const NAME: usize = 480;
const HELLO: usize = 4 + TOKEN + NAME;
const OLD: &str = "old";
const DOUBT: &str = "doubt";
const RENEWED: &str = "renewed";
const HELLO_TIME: Duration = Duration::from_secs(5);
const VIEW: usize = 0;
const COOKIES: usize = 1;
const DOORS: usize = 3;
const SOCKETS: [(&str, i32); DOORS] =
    [("nepantla.sock", libc::SOCK_SEQPACKET), ("nepantla-cookies.sock", libc::SOCK_STREAM), ("nepantla-net.sock", libc::SOCK_SEQPACKET)];
const LINK_FD: [RawFd; DOORS] = [3, 4, 5];
const MAX_HELLOS: usize = 16;
const MAX_HELD: usize = 64;
const MANY: usize = 16;
const MAX_ACCEPT: usize = 16;
const MAX_REFUSALS: u32 = 20;
const MAX_FRESH: u32 = 8;
const PACE: Duration = Duration::from_secs(10);
const MAX_RUNNING: usize = 8;
const MAX_PROFILES: usize = 64;
const MAX_REPLACED: usize = 256;
const MAX_FOLLOWED: usize = 64;
const ANSWER_TIME: Duration = Duration::from_secs(20);
const CLOSE_TIME: Duration = Duration::from_secs(10);
const STEADY: Duration = Duration::from_secs(30);
const BRIEF: u32 = 10;
const BRIEF_WAIT: Duration = Duration::from_secs(1);
const MEASURE_SOON: Duration = Duration::from_secs(5);
const MEASURE_LATER: Duration = Duration::from_secs(15);
const MEASURE_TIME: Duration = Duration::from_secs(60);
const TRIMS: u32 = 3;
const LATES: u32 = 3;
const GROWTH: u64 = 16 << 20;
const NEW: Duration = Duration::from_secs(60);
const ERASE_SOON: Duration = Duration::from_secs(30);
const ERASE_LATER: Duration = Duration::from_secs(3600);

macro_rules! log {
    ($($arg:tt)*) => { eprintln!("{:.3} nepantla-broker: {}", $crate::uptime().as_secs_f64(), format_args!($($arg)*)) };
}

macro_rules! detail {
    ($($arg:tt)*) => { if *$crate::DETAILS { log!($($arg)*) } };
}

mod disk;
mod limits;
mod packages;
mod plugins;

use limits::Limits;
use packages::Packages;
use plugins::Plugins;

static DETAILS: LazyLock<bool> = LazyLock::new(|| std::env::var_os("NEPANTLA_DETAILS").is_some_and(|v| v == "1"));

struct Config {
    apps: PathBuf,
    sockets: PathBuf,
    first: u32,
    count: u32,
    grace: Duration,
    idle: Duration,
    files: libc::rlimit,
    command: Vec<OsString>,
    limits: Limits,
    new: Duration,
    follows: Option<Follow>,
    plugins: Option<PathBuf>,
}

#[derive(Clone, Copy)]
enum Follow {
    Socket,
    Number,
}

struct Process {
    pid: i32,
    life: OwnedFd,
}

struct Caller {
    kind: usize,
    fd: OwnedFd,
    from: Option<Process>,
}

enum Hello {
    App(String, String),
    Cleared(u32, SystemTime, String),
}

struct Guest {
    caller: Caller,
    uid: u32,
    since: Instant,
    hello: Vec<u8>,
}

struct Link {
    fd: Option<OwnedFd>,
    out: VecDeque<Order>,
    answer: Option<(u32, Duration)>,
    asked: usize,
    unasked: usize,
}

struct Running {
    child: Child,
    links: [Link; DOORS],
    since: Instant,
    ask: u32,
    asked: Option<Instant>,
    changed: bool,
    next: Option<Instant>,
    closing: Option<Instant>,
    lost: bool,
    owners: Vec<Process>,
    owned: bool,
}

struct Job {
    child: Child,
    until: Instant,
}

struct Profile {
    uid: u32,
    token: String,
    name: String,
    running: Option<Running>,
    waiting: Vec<Caller>,
    failures: u32,
    not_before: Instant,
    replaced: bool,
    users: Vec<Process>,
    seen: Option<Duration>,
    job: Option<Job>,
    used: u64,
    measure: Instant,
    full: bool,
    aside: Option<PathBuf>,
    trimmed: bool,
    hits: [u64; 2],
    trims: u32,
    goal: u64,
    brief: u32,
    unmeasured: Duration,
    vague: bool,
    late: u32,
}

#[derive(Default)]
struct Pace(HashMap<u32, (Instant, u32)>);

impl Pace {
    fn count(&mut self, who: u32) -> u32 {
        let r = self.0.entry(who).or_insert((Instant::now(), 0));
        if r.0.elapsed() > PACE {
            *r = (Instant::now(), 0);
        }
        r.1 = r.1.saturating_add(1);
        r.1
    }
}

struct Broker {
    config: Config,
    profiles: Vec<Profile>,
    guests: Vec<Guest>,
    replaced: HashSet<(u32, String)>,
    told: HashMap<(u32, String), SystemTime>,
    refusals: Pace,
    fresh: Pace,
    eraser: Sender<PathBuf>,
    copies_at: Option<Instant>,
    copies_stay: bool,
    packages: Option<Packages>,
    plugins: Plugins,
    sweep: bool,
    stopped: Vec<Child>,
    ending: bool,
}

fn clock(kind: libc::clockid_t) -> Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(kind, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

fn uptime() -> Duration {
    clock(libc::CLOCK_MONOTONIC)
}

/// Goes on while the computer sleeps, as the age of a report does.
fn since_boot() -> Duration {
    clock(libc::CLOCK_BOOTTIME)
}

fn option<T>(fd: &OwnedFd, name: i32, mut value: T) -> io::Result<T> {
    let mut len = std::mem::size_of::<T>() as libc::socklen_t;
    check(unsafe { libc::getsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, name, (&raw mut value).cast(), &mut len) })?;
    Ok(value)
}

fn peer(fd: &OwnedFd) -> (u32, i32) {
    option(fd, libc::SO_PEERCRED, libc::ucred { pid: 0, uid: u32::MAX, gid: 0 }).map_or((u32::MAX, 0), |c| (c.uid, c.pid))
}

fn life(how: Follow, fd: &OwnedFd, pid: i32) -> io::Result<OwnedFd> {
    let life = match how {
        Follow::Socket => option(fd, libc::SO_PEERPIDFD, -1)?,
        Follow::Number => check(unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32)?,
    };
    Ok(unsafe { OwnedFd::from_raw_fd(life) })
}

fn follow() -> Option<Follow> {
    let (a, _b) = pair().ok()?;
    let found = [Follow::Socket, Follow::Number].into_iter().find(|how| life(*how, &a, peer(&a).1).is_ok());
    if found.is_none() {
        log!("apps' processes cannot be followed on this Linux");
    }
    found
}

/// Keeps those that still run, and adds one more.
fn follow_also(all: &mut Vec<Process>, one: Option<Process>) {
    all.retain(|p| !p.over());
    all.extend(one.filter(|o| all.len() < MAX_FOLLOWED && all.iter().all(|p| p.pid != o.pid)));
}

impl Process {
    fn over(&self) -> bool {
        let mut p = pollfd(self.life.as_raw_fd(), 0);
        unsafe { libc::poll(&mut p, 1, 0) > 0 }
    }

    fn copy(&self) -> Option<Process> {
        Some(Process { pid: self.pid, life: self.life.try_clone().ok()? })
    }
}

fn absent(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

fn listed(dir: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::read_dir(dir) {
        Err(e) if absent(&e) => Ok(Vec::new()),
        list => list?.map(|e| Ok(e?.path())).collect(),
    }
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    listed(dir).unwrap_or_default()
}

/// `None` indicates a missing name file. An unreadable or invalid name is an error because the folder's owner cannot be determined.
/// `UnexpectedEof` is a name that a power cut left without content.
fn name_of(dir: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(dir.join("name")) {
        Err(e) if absent(&e) => Ok(None),
        Ok(name) if name.trim_matches('\0').is_empty() => Err(io::ErrorKind::UnexpectedEof.into()),
        Ok(name) if !packages::valid(&name) => Err(io::ErrorKind::InvalidData.into()),
        name => name.map(Some),
    }
}

/// Does not wait for the disk: a busy one would stop every app for many seconds.
fn put(dir: &Path, file: &str, text: &str) -> io::Result<()> {
    let new = dir.join(format!("{file}.new"));
    fs::write(&new, text)?;
    fs::rename(new, dir.join(file))
}

/// Marks a folder that this report of cleared data kept without knowing that it is newer. The app using it again removes the mark.
fn doubt(dir: &Path, when: SystemTime) -> bool {
    let done = put(dir, DOUBT, &stamp(when));
    if let Err(e) = &done {
        log!("folder not marked: {e}");
    }
    done.is_ok()
}

/// A mark that a power cut left without content may be of any report.
fn doubted_by(dir: &Path, when: SystemTime) -> io::Result<bool> {
    match fs::read_to_string(dir.join(DOUBT)) {
        Err(e) if absent(&e) => Ok(false),
        mark => mark.map(|t| t == stamp(when) || t.trim_matches('\0').is_empty()),
    }
}

/// How old the folder was then, if it took the place of another before a report of cleared data explained why.
fn renewed(dir: &Path, when: SystemTime) -> io::Result<Option<Duration>> {
    match fs::metadata(dir.join(RENEWED)).and_then(|m| m.modified()) {
        Err(e) if absent(&e) => Ok(None),
        made => made.map(|made| when.duration_since(made).ok()),
    }
}

fn stamp(when: SystemTime) -> String {
    when.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis().to_string()
}

/// No report up to now is about this folder.
fn date(dir: &Path) -> bool {
    let done = fs::File::options().write(true).open(dir.join("name")).and_then(|f| f.set_modified(SystemTime::now()));
    if let Err(e) = &done {
        log!("folder not dated: {e}");
    }
    done.is_ok()
}

/// The app showed the secret after the clearing. Tells whether a report had left the folder in doubt.
fn trust(dir: &Path) -> bool {
    if !doubted(dir) || !date(dir) {
        return false;
    }
    let done = fs::remove_file(dir.join(DOUBT));
    if let Err(e) = &done {
        log!("mark of the folder not removed: {e}");
    }
    done.is_ok()
}

fn doubted(dir: &Path) -> bool {
    dir.join(DOUBT).exists()
}

fn of_package(dir: &Path, name: &str) -> bool {
    name_of(dir).is_ok_and(|n| n.is_some_and(|n| packages::package(&n) == packages::package(name)))
}

fn gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| absent(&e))
}

fn private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

/// Only while the app's sandbox is closed: the next one keeps its copies in the same place.
fn copies_aside(apps: &Path, dir: &Path) -> io::Result<Option<PathBuf>> {
    let copies = dir.join("data/home/.nepantla-files");
    if gone(&copies) {
        return Ok(None);
    }
    let old = apps.join(OLD);
    private_dir(&old)?;
    let last = |d: Option<&Path>| d.and_then(Path::file_name).unwrap_or_default().to_owned();
    let name = format!("{}-{}-files", last(dir.parent()).display(), last(Some(dir)).display());
    let free = |n: u64| Some(old.join(format!("{name}-{n}"))).filter(|a| !a.exists());
    let aside = (0..).find_map(free).unwrap_or_default();
    fs::rename(copies, &aside).map(|()| Some(aside))
}

/// Goes on after an error, and gives one back when some copies may have stayed.
fn all_aside(apps: &Path, open: &[PathBuf], eraser: &Sender<PathBuf>) -> io::Result<()> {
    let mut result = Ok(());
    for user in listed(apps)?.into_iter().filter(|d| !d.ends_with(OLD)) {
        let dirs = listed(&user).unwrap_or_else(|e| {
            result = Err(e);
            Vec::new()
        });
        for dir in dirs.iter().filter(|d| !open.contains(d)) {
            match copies_aside(apps, dir) {
                Ok(aside) => aside.into_iter().for_each(|a| drop(eraser.send(a))),
                Err(e) => result = Err(e),
            }
        }
    }
    result
}

fn erased(dir: &Path) -> bool {
    let done = Command::new("/proc/self/exe").args(["--erase", ""]).arg(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    done.is_ok_and(|s| s.success()) || gone(dir)
}

fn eraser(old: PathBuf) -> Sender<PathBuf> {
    let (send, dirs) = channel::<PathBuf>();
    std::thread::spawn(move || {
        let (mut left, mut pause, mut waited) = (HashSet::new(), Duration::ZERO, false);
        loop {
            let found = listed(&old);
            let unread = found.is_err();
            left.extend(found.unwrap_or_default());
            left.retain(|dir: &PathBuf| !erased(dir));
            let failed = unread || !left.is_empty();
            if failed == pause.is_zero() {
                log!("old data {}", if failed { "not deleted, trying again" } else { "deleted" });
            }
            pause = match failed {
                false => Duration::ZERO,
                true if waited => (pause * 2).min(ERASE_LATER),
                true => pause.max(ERASE_SOON),
            };
            let next = if failed { dirs.recv_timeout(pause) } else { dirs.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            waited = next == Err(RecvTimeoutError::Timeout);
            match next {
                Err(RecvTimeoutError::Disconnected) => return,
                next => left.extend(next),
            }
            left.extend(dirs.try_iter());
        }
    });
    send
}

fn files_limit(raise: bool, was: &libc::rlimit) -> io::Result<libc::rlimit> {
    let mut now: libc::rlimit = *was;
    if raise {
        check(unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut now) })?;
    }
    let want = if raise { libc::rlimit { rlim_cur: now.rlim_max, rlim_max: now.rlim_max } } else { *was };
    check(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &want) })?;
    Ok(now)
}

fn parse(hello: &[u8]) -> Option<Hello> {
    let (head, rest) = hello.split_at(MAGIC.len());
    let (token, name) = rest.split_at(TOKEN);
    let end = name.iter().position(|b| *b == 0).unwrap_or(NAME);
    let name = str::from_utf8(&name[..end]).ok().filter(|n| packages::valid(n))?;
    match head {
        h if h == MAGIC => Some(Hello::App(token.iter().map(|b| format!("{b:02x}")).collect(), name.to_owned())),
        h if h == CLEARED => {
            let (uid, rest) = token.split_first_chunk()?;
            let when = SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(u64::from_le_bytes(*rest.first_chunk()?)))?;
            Some(Hello::Cleared(u32::from_le_bytes(*uid), when, name.to_owned()))
        }
        _ => None,
    }
}

impl Link {
    fn flush(&mut self) {
        while let (Some(fd), Some(order)) = (&self.fd, self.out.front()) {
            match nepantla_link::send_order(fd, order) {
                Err(e) if retry(&e) => return,
                Err(e) => {
                    log!("link lost: {e}");
                    self.fd = None;
                    self.out.clear();
                }
                Ok(()) => drop(self.out.pop_front()),
            }
        }
    }

    fn push(&mut self, order: Order) {
        match order {
            Order::Hand(_) => self.unasked += 1,
            Order::Ask(_) => self.asked += std::mem::take(&mut self.unasked),
            Order::Close => {}
        }
        self.out.push_back(order);
        self.flush();
    }
}

impl Running {
    fn start(config: &Config, dir: &Path) -> io::Result<Running> {
        let (command, files) = (config.limits.wrap(&config.command), config.files);
        let log = fs::File::create(dir.join("log"))?;
        let (mut near, mut kept) = (Vec::new(), Vec::new());
        for _ in LINK_FD {
            let (n, f) = pair()?;
            near.push(Link { fd: Some(n), out: VecDeque::new(), answer: None, asked: 0, unasked: 0 });
            kept.push(f);
        }
        let far: [RawFd; DOORS] = std::array::from_fn(|i| kept[i].as_raw_fd());
        let mut c = Command::new(&command[0]);
        c.args(&command[1..]).env("NEPANTLA_DATA", dir.join("data")).process_group(0);
        c.envs(config.plugins.iter().map(|p| ("NEPANTLA_PLUGINS", p)));
        c.stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
        unsafe {
            c.pre_exec(move || {
                let mut set: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut set);
                libc::sigprocmask(libc::SIG_SETMASK, &set, std::ptr::null_mut());
                files_limit(false, &files)?;
                let mut above = far;
                for fd in &mut above {
                    *fd = check(libc::fcntl(*fd, libc::F_DUPFD, 10))?;
                }
                for (from, to) in above.into_iter().zip(LINK_FD) {
                    check(libc::dup2(from, to))?;
                    libc::close(from);
                }
                Ok(())
            });
        }
        let child = c.spawn()?;
        Ok(Running {
            child,
            links: near.try_into().map_err(|_| io::Error::other("links"))?,
            since: Instant::now(),
            ask: 0,
            asked: None,
            changed: false,
            next: None,
            closing: None,
            lost: false,
            owners: Vec::new(),
            owned: false,
        })
    }

    fn ask(&mut self) {
        self.ask = self.ask.wrapping_add(1).max(1);
        self.next = None;
        self.changed = false;
        self.asked = Some(Instant::now());
        for l in &mut self.links {
            l.answer = None;
            l.push(Order::Ask(self.ask));
        }
    }

    fn close(&mut self) {
        if self.closing.is_none() {
            self.closing = Some(Instant::now() + CLOSE_TIME);
            self.next = None;
            self.asked = None;
            self.owners.clear();
            self.links[COOKIES].push(Order::Close);
        }
    }

    fn belongs(&mut self, to: Option<Process>) {
        self.owned = true;
        follow_also(&mut self.owners, to);
    }

    fn left(&mut self) -> bool {
        self.owners.retain(|o| !o.over());
        self.closing.is_none() && self.owned && self.owners.is_empty()
    }

    fn hurry(&mut self, grace: Duration) {
        self.changed = true;
        if self.asked.is_none() {
            let soon = Instant::now() + grace;
            self.next = Some(self.next.map_or(soon, |n| n.min(soon)));
        }
    }

    fn broken(&self) -> bool {
        self.closing.is_none() && self.links.iter().any(|l| l.fd.is_none())
    }

    fn hear(&mut self, i: usize, grace: Duration) {
        loop {
            let Some(fd) = &self.links[i].fd else { return };
            let a = match nepantla_link::next_answer(fd) {
                Err(e) if retry(&e) => return,
                Ok(Some(a)) => a,
                _ => {
                    self.links[i].fd = None;
                    self.links[i].out.clear();
                    return;
                }
            };
            if self.closing.is_some() {
                continue;
            }
            if a.id == 0 {
                self.hurry(grace);
            } else if a.id == self.ask {
                self.links[i].asked = 0;
                self.links[i].answer = self.asked.map(|_| (a.open, a.idle));
            }
        }
    }

    fn decide(&mut self, grace: Duration, idle: Duration) -> bool {
        let (Some((views, no_view)), Some((links, no_call))) = (self.links[VIEW].answer, self.links[COOKIES].answer) else {
            return false;
        };
        self.links.iter_mut().for_each(|l| l.answer = None);
        self.asked = None;
        if views > 0 || self.changed {
            self.next = Some(Instant::now() + if self.changed { grace } else { idle });
            return false;
        }
        let (quiet, limit) = (no_view.min(no_call), if links == 0 { grace } else { idle });
        if quiet < limit {
            self.next = Some(Instant::now() + (limit - quiet) + Duration::from_millis(5));
        }
        quiet >= limit
    }
}

impl Profile {
    fn dir(&self, apps: &Path) -> PathBuf {
        apps.join(self.uid.to_string()).join(&self.token)
    }

    fn in_use(&self) -> bool {
        let waiting = self.waiting.iter().filter_map(|c| c.from.as_ref());
        waiting.chain(self.running.iter().flat_map(|r| &r.owners)).any(|o| !o.over())
    }

    fn open(&self) -> bool {
        self.running.is_some() || !self.waiting.is_empty() || self.full
    }

    fn serve(&mut self, config: &Config) {
        if self.waiting.is_empty() || self.replaced || self.full || Instant::now() < self.not_before {
            return;
        }
        if self.running.is_none() {
            match Running::start(config, &self.dir(&config.apps)) {
                Ok(r) => {
                    detail!("app {}: sandbox {} open", self.uid, r.child.id());
                    self.running = Some(r);
                    self.measure = Instant::now() + MEASURE_SOON.saturating_sub(self.unmeasured);
                    self.hits = [0; 2];
                }
                Err(e) => {
                    log!("sandbox not started: {e}");
                    self.failed(Duration::ZERO);
                    return;
                }
            }
        }
        self.leave(config);
        let Some(r) = self.running.as_mut().filter(|r| r.closing.is_none() && !r.broken()) else { return };
        for c in self.waiting.drain(..) {
            r.links[c.kind].push(Order::Hand(c.fd));
            r.belongs(c.from);
        }
        r.hurry(config.grace);
        if r.asked.is_none() && r.links.iter().any(|l| l.unasked >= MANY) {
            r.ask();
        }
    }

    fn leave(&mut self, config: &Config) {
        let Some(r) = self.running.as_mut().filter(|_| config.follows.is_some()) else { return };
        if r.left() {
            detail!("app {}: its process ended", self.uid);
            r.close();
        }
    }

    fn failed(&mut self, lived: Duration) {
        self.failures = if lived > STEADY { 1 } else { self.failures + 1 };
        self.not_before = Instant::now() + Duration::from_millis(250 << self.failures.min(7));
    }

    fn spent(&mut self, limits: &Limits) {
        let Some(group) = self.running.as_ref().and_then(|r| limits.group(r.child.id())) else { return };
        let now = limits::hits(&group);
        for ((what, n), old) in ["memory limit, processes ended", "process limit, refusals"].iter().zip(now).zip(self.hits) {
            if n > old {
                log!("{what}: {}", n - old);
            }
        }
        self.hits = now;
    }

    fn reap(&mut self) -> bool {
        let Some(r) = &mut self.running else { return false };
        let Ok(Some(status)) = r.child.try_wait() else { return false };
        let (lived, asked) = (r.since.elapsed(), r.closing.is_some() && !r.lost);
        if asked {
            detail!("app {}: sandbox closed after {:.1} s, {status}", self.uid, lived.as_secs_f64());
        } else {
            log!("sandbox lost, {status}");
        }
        self.running = None;
        self.unmeasured = if lived < MEASURE_SOON { self.unmeasured + lived } else { Duration::ZERO };
        self.brief = if lived > STEADY { 0 } else { self.brief + 1 };
        if asked {
            self.failures = 0;
            if self.brief > BRIEF {
                self.not_before = Instant::now() + BRIEF_WAIT;
            }
        } else {
            self.failed(lived);
        }
        true
    }

    fn measured(&mut self, config: &Config, ending: bool) {
        let data = self.dir(&config.apps).join("data");
        let Some(job) = &mut self.job else { return };
        let size = match job.child.try_wait() {
            Ok(None) if Instant::now() < job.until => return,
            Ok(None) => {
                let _ = job.child.kill();
                job.until += MEASURE_TIME;
                return;
            }
            Ok(Some(status)) => {
                let mut text = String::new();
                let read = job.child.stdout.take().is_some_and(|o| o.take(16384).read_to_string(&mut text).is_ok());
                let size = config.limits.size(&text, &data);
                if !self.full && self.vague != !status.success() {
                    self.vague = !self.vague;
                    log!("folder {}", if self.vague { "only partly measured" } else { "fully measured again" });
                }
                self.late = if self.full || matches!(status.code(), Some(0 | 1)) { 0 } else { self.late + 1 };
                size.filter(|_| read && (status.success() || !self.full))
            }
            Err(_) => None,
        };
        self.job = None;
        if self.full {
            self.trimmed(config, size.map(|(own, _)| own));
            return;
        }
        let disk = config.limits.disk;
        self.goal = if size.is_some_and(|(own, _)| own <= disk) { disk } else { disk / 4 * 3 };
        let size = size.map_or(self.used, |(own, copies)| own + copies);
        let soon = self.late > 0 || size > self.used + GROWTH || size > config.limits.disk / 2;
        (self.used, self.measure) = (size, Instant::now() + if soon { MEASURE_SOON } else { MEASURE_LATER });
        self.unmeasured = Duration::ZERO;
        self.spent(&config.limits);
        if self.replaced || size <= config.limits.disk && self.late < LATES {
            return;
        }
        let why = match size {
            _ if size <= config.limits.disk => "takes too long to measure".into(),
            disk::HUGE.. => "is nested too deep".into(),
            _ => format!("has {} MB", size >> 20),
        };
        self.late = 0;
        log!("folder {why}, over the limit, sandbox closed to make room");
        self.full = true;
        match &mut self.running {
            Some(r) => r.close(),
            None if !ending => self.trim(config),
            None => {}
        }
    }

    fn trim(&mut self, config: &Config) {
        let mut c = config.limits.wrap(&config.command);
        c.extend(["trim".into(), (self.goal >> 10).to_string().into()]);
        let mut c = c.into_iter();
        let child = Command::new(c.next().unwrap_or_default()).args(c).env("NEPANTLA_DATA", self.dir(&config.apps).join("data"))
            .process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        match child {
            Ok(child) => self.job = Some(Job { child, until: Instant::now() + MEASURE_TIME }),
            Err(_) => self.trimmed(config, None),
        }
    }

    fn trimmed(&mut self, config: &Config, size: Option<u64>) {
        self.trims += 1;
        if size.is_none() && self.trims < TRIMS {
            log!("folder not cleaned in time, trying again");
            self.trim(config);
            return;
        }
        (self.full, self.trims, self.trimmed) = (false, 0, true);
        if let Some(size) = size.filter(|s| *s <= config.limits.disk) {
            log!("folder down to {} MB", size >> 20);
            self.used = size;
            return;
        }
        let dir = self.dir(&config.apps);
        let (data, old) = (dir.join("data"), config.apps.join(OLD));
        let aside = old.join(format!("{}-{}-data", self.uid, self.token));
        let done = private_dir(&old).and_then(|()| fs::rename(&data, &aside)).and_then(|()| private_dir(&data));
        log!("folder could not be made smaller, {}", if done.is_ok() { "emptied" } else { "nor emptied" });
        self.used = 0;
        self.aside = done.is_ok().then_some(aside);
    }
}

impl Broker {
    fn refuse(&mut self, who: u32, why: &str) {
        match self.refusals.count(who) {
            n if n < MAX_REFUSALS => log!("refused, {why}"),
            MAX_REFUSALS => log!("refused, {why}; more are not logged for {} s", PACE.as_secs()),
            _ => {}
        }
    }

    fn held(&self, uid: u32) -> usize {
        let links = |r: &Running| r.links.iter().map(|l| l.asked + l.unasked).sum::<usize>();
        let own = self.profiles.iter().filter(|p| p.uid == uid);
        own.map(|p| p.waiting.len() + p.running.as_ref().map_or(0, links)).sum()
    }

    fn accept(&mut self, listener: &OwnedFd, kind: usize) {
        for _ in 0..MAX_ACCEPT {
            let fd = unsafe {
                libc::accept4(listener.as_raw_fd(), std::ptr::null_mut(), std::ptr::null_mut(), libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK)
            };
            if fd < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if !retry(&e) {
                    log!("accept: {e}");
                    std::thread::sleep(Duration::from_millis(50));
                }
                return;
            }
            let fd = unsafe { OwnedFd::from_raw_fd(fd) };
            let (host, pid) = peer(&fd);
            let Some(uid) = host.checked_sub(self.config.first).filter(|u| *u < self.config.count).map(|u| u + 10000) else {
                self.refuse(0, "a user of Linux that is no app");
                continue;
            };
            if self.guests.iter().filter(|g| g.uid == uid).count() >= MAX_HELLOS || self.held(uid) >= MAX_HELD {
                self.refuse(uid, "too many connections at once");
                continue;
            }
            let from = self.config.follows.and_then(|how| life(how, &fd, pid).ok()).map(|life| Process { pid, life });
            self.guests.push(Guest { caller: Caller { kind, fd, from }, uid, since: Instant::now(), hello: Vec::with_capacity(HELLO) });
            let last = self.guests.len() - 1;
            self.hello(last);
        }
    }

    fn hello(&mut self, i: usize) {
        let g = &mut self.guests[i];
        let mut buf = [0u8; HELLO];
        let want = HELLO - g.hello.len();
        let n = unsafe { libc::recv(g.caller.fd.as_raw_fd(), buf.as_mut_ptr().cast(), want, libc::MSG_DONTWAIT) };
        if n < 0 && retry(&io::Error::last_os_error()) {
            return;
        }
        if n > 0 {
            g.hello.extend_from_slice(&buf[..n as usize]);
            if g.hello.len() < HELLO && g.caller.kind == COOKIES {
                return;
            }
        }
        let g = self.guests.swap_remove(i);
        match (g.hello.len() == HELLO).then(|| parse(&g.hello)).flatten() {
            Some(Hello::App(token, name)) => {
                if let Err(why) = self.arrive(g.uid, token, &name, g.caller) {
                    self.refuse(g.uid, &why);
                }
            }
            Some(Hello::Cleared(uid, when, package)) => {
                let done = self.cleared(g.uid, uid, when, &package).unwrap_or_else(|why| {
                    self.refuse(g.uid, &why);
                    false
                });
                unsafe { libc::send(g.caller.fd.as_raw_fd(), [done as u8].as_ptr().cast(), 1, libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) };
            }
            None if n > 0 => self.refuse(g.uid, "no name"),
            None => {}
        }
    }

    fn arrive(&mut self, uid: u32, token: String, name: &str, caller: Caller) -> Result<(), String> {
        if self.replaced.contains(&(uid, token.clone())) {
            return Err("its data was replaced".into());
        }
        let i = match self.profiles.iter().position(|p| p.uid == uid && p.token == token) {
            Some(i) => i,
            None => self.load(uid, token, name).map_err(|e| e.to_string())?,
        };
        if self.profiles[i].name != name {
            return Err("the data belongs to another app".into());
        }
        // One that ended may have asked before the clearing.
        if caller.from.as_ref().map_or(self.config.follows.is_none(), |p| !p.over()) {
            let dir = self.profiles[i].dir(&self.config.apps);
            // The app is back after a report, so the next one is of another clearing.
            if trust(&dir) {
                for d in folders(&self.config.apps.join(uid.to_string())).iter().filter(|d| of_package(d, name)) {
                    let _ = fs::remove_file(d.join(RENEWED));
                }
            }
            follow_also(&mut self.profiles[i].users, caller.from.as_ref().and_then(Process::copy));
            self.profiles[i].seen = Some(since_boot());
        }
        let open = self.profiles.iter().filter(|p| p.uid == uid && p.open()).count();
        let p = &mut self.profiles[i];
        if !p.open() && open >= MAX_RUNNING {
            return Err("too many kinds of data in use".into());
        }
        p.waiting.push(caller);
        p.serve(&self.config);
        Ok(())
    }

    fn installed(&self) -> Option<packages::List> {
        self.packages.as_ref().and_then(Packages::read)
    }

    fn load(&mut self, uid: u32, token: String, name: &str) -> io::Result<usize> {
        let all = self.config.apps.join(uid.to_string());
        let dir = all.join(&token);
        let known = match name_of(&dir) {
            // Only this app has the secret that led here.
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => None,
            Err(e) if e.kind() == io::ErrorKind::InvalidData && self.installed().is_some_and(|l| l.only(uid, name)) => None,
            known => known?,
        };
        if known.is_none() {
            if self.fresh.count(uid) > MAX_FRESH {
                return Err(io::Error::other("too many new kinds of data at once"));
            }
            let others: Vec<PathBuf> = listed(&all)?.into_iter().filter(|d| *d != dir).collect();
            let (mut old, mut kept): (Vec<_>, Vec<_>) = others.into_iter().partition(|d| name_of(d).is_ok_and(|n| n.is_none_or(|n| n == name)));
            // The secret of a folder in doubt is gone: the report was of a newer clearing, which took the app's other secrets too.
            if old.iter().any(|d| doubted(d)) {
                old.extend(kept.extract_if(.., |d| doubted(d) && of_package(d, name)));
            }
            let reported = |d: &PathBuf| self.profiles.iter().any(|p| p.uid == uid && p.replaced && d.ends_with(&p.token));
            let renewal = !old.iter().all(reported) || kept.iter().any(|d| d.join(RENEWED).exists() && of_package(d, name));
            for d in old {
                self.replace(uid, &d);
            }
            if kept.len() >= MAX_PROFILES || self.replaced.iter().filter(|(u, _)| *u == uid).count() >= MAX_REPLACED {
                return Err(io::Error::other("too many kinds of data"));
            }
            private_dir(&dir.join("data"))?;
            if renewal {
                put(&dir, RENEWED, "")?;
            }
            put(&dir, "name", name)?;
            detail!("app {uid}: new data folder");
        }
        self.profiles.push(Profile {
            uid,
            token,
            name: known.unwrap_or_else(|| name.to_owned()),
            running: None,
            waiting: Vec::new(),
            failures: 0,
            not_before: Instant::now(),
            replaced: false,
            users: Vec::new(),
            seen: None,
            job: None,
            used: 0,
            measure: Instant::now(),
            full: false,
            aside: None,
            trimmed: false,
            hits: [0; 2],
            trims: 0,
            goal: 0,
            brief: 0,
            unmeasured: Duration::ZERO,
            vague: false,
            late: 0,
        });
        Ok(self.profiles.len() - 1)
    }

    fn replace(&mut self, uid: u32, dir: &Path) {
        let token = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.replaced.insert((uid, token));
        self.remove(uid, dir);
    }

    fn cleared(&mut self, who: u32, uid: u32, when: SystemTime, package: &str) -> Result<bool, String> {
        let list = self.installed().ok_or("no list of packages")?;
        if !list.has(who, PROVIDER) {
            return Err("only the WebView package reports cleared data".into());
        }
        let (key, now, late) = ((uid, package.to_owned()), since_boot(), when.elapsed().unwrap_or_default());
        if self.told.get(&key) == Some(&when) {
            return Ok(true);
        }
        // The app may have opened pages again before this report arrived. Android ends the app before it clears the data and
        // reports only then, so a process alive now is newer than the clearing. Without one, a new folder stays in doubt for as
        // long as the report may take: it may hold what the app had before its data was cleared once more. Several reports may
        // be late, so only the app coming back after one of them makes the next one count as another clearing.
        let mut done = true;
        for dir in listed(&self.config.apps.join(uid.to_string())).map_err(|e| format!("data not read: {e}"))? {
            let made = match name_of(&dir) {
                Ok(Some(name)) if packages::package(&name) != package => continue,
                Err(e) if !list.only(uid, package) => Err(e),
                // Never finished, or being deleted in place.
                Ok(None) => {
                    self.remove(uid, &dir);
                    done &= gone(&dir);
                    continue;
                }
                _ => fs::metadata(dir.join("name")).and_then(|m| m.modified()),
            };
            let Ok(made) = made else {
                done = false;
                continue;
            };
            let own = self.profiles.iter().find(|p| p.uid == uid && dir.ends_with(&p.token));
            let alive = own.is_some_and(|p| !p.replaced && p.users.iter().any(|u| !u.over()));
            let used = own.is_some_and(|p| !p.replaced && (p.in_use() || alive));
            let shown = own.is_some_and(|p| !p.replaced && p.seen.is_some_and(|s| now - s < late));
            let (Ok(renewed), Ok(doubted)) = (renewed(&dir, when), doubted_by(&dir, when)) else {
                done = false;
                continue;
            };
            let renewed = renewed.is_some_and(|age| alive || age < self.config.new);
            if renewed && alive {
                done &= date(&dir);
                continue;
            }
            if made > when || shown {
                continue;
            }
            if used || renewed || doubted {
                done &= doubt(&dir, when) && !used;
                continue;
            }
            self.remove(uid, &dir);
            done &= gone(&dir);
        }
        if done {
            detail!("app {uid}: data cleared on Android");
            self.told.insert(key, when);
        }
        Ok(done)
    }

    fn remove(&mut self, uid: u32, dir: &Path) {
        if let Some(p) = self.profiles.iter_mut().find(|p| p.uid == uid && dir.ends_with(&p.token)) {
            p.replaced = true;
            p.waiting.clear();
            if let Some(r) = &mut p.running {
                r.close();
                return;
            }
        }
        self.discard(uid, dir);
    }

    fn discard(&mut self, uid: u32, dir: &Path) {
        for mut p in self.profiles.extract_if(.., |p| p.uid == uid && dir.ends_with(&p.token)) {
            if let Some(mut j) = p.job.take() {
                let _ = j.child.kill();
                self.stopped.push(j.child);
            }
        }
        let old = self.config.apps.join(OLD);
        let aside = old.join(format!("{uid}-{}", dir.file_name().unwrap_or_default().display()));
        match private_dir(&old).and_then(|()| fs::rename(dir, &aside)) {
            Ok(()) => {
                detail!("app {uid}: old data out of reach");
                let _ = self.eraser.send(aside);
            }
            Err(e) => {
                log!("old data not moved: {e}");
                self.replaced.insert((uid, dir.file_name().unwrap_or_default().to_string_lossy().into_owned()));
                let _ = self.eraser.send(dir.to_owned());
            }
        }
    }

    fn uninstalled(&mut self) {
        let Some(list) = self.installed() else { return };
        for all in folders(&self.config.apps) {
            let Some(uid) = all.file_name().and_then(|n| n.to_str()?.parse::<u32>().ok()) else { continue };
            for dir in folders(&all) {
                let (file, has) = match name_of(&dir) {
                    Ok(Some(name)) => (dir.join("name"), list.has(uid, &name)),
                    Ok(None) => (dir.clone(), false),
                    Err(_) => (dir.join("name"), list.count(uid) > 0),
                };
                let made = fs::metadata(&file).and_then(|m| m.modified()).ok();
                let old = made.and_then(|m| list.made.duration_since(m).ok()).is_some_and(|d| d >= self.config.new);
                let open = self.profiles.iter().any(|p| p.uid == uid && p.open() && dir.ends_with(&p.token));
                if old && !open && !has {
                    detail!("app {uid}: no longer installed");
                    self.discard(uid, &dir);
                }
            }
            let _ = fs::remove_dir(&all);
        }
    }

    fn copies_tried(&mut self, result: io::Result<()>, next: Instant) {
        let stay = result.is_err();
        if let Err(e) = result
            && !self.copies_stay
        {
            log!("copies of files not moved, trying again: {e}");
        }
        (self.copies_stay, self.copies_at) = (stay, stay.then_some(next));
    }

    fn copies_again(&mut self, now: Instant) {
        if self.copies_at.is_none_or(|t| now < t) {
            return;
        }
        // An open sandbox may be using its own. They all go when it closes.
        let open: Vec<PathBuf> = self.profiles.iter().filter(|p| p.running.is_some()).map(|p| p.dir(&self.config.apps)).collect();
        let result = all_aside(&self.config.apps, &open, &self.eraser);
        self.copies_tried(result, now + ERASE_SOON);
    }

    fn list_plugins(&mut self, now: Instant) {
        if self.ending {
            self.plugins.stop();
            return;
        }
        let opened = self.profiles.iter().filter_map(|p| p.running.as_ref()).map(|r| r.since).max();
        self.plugins.turn(now, opened);
        self.config.plugins = self.plugins.ready();
    }

    fn turn(&mut self) {
        let now = Instant::now();
        self.list_plugins(now);
        self.copies_again(now);
        let (mut gone, mut stayed) = (Vec::new(), None);
        self.stopped.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        for p in &mut self.profiles {
            if p.reap() {
                self.sweep = true;
                if p.replaced {
                    gone.push((p.uid, p.dir(&self.config.apps)));
                } else if p.full && !self.ending {
                    if let Some(mut j) = p.job.take() {
                        let _ = j.child.kill();
                        self.stopped.push(j.child);
                    }
                    p.trim(&self.config);
                } else {
                    match copies_aside(&self.config.apps, &p.dir(&self.config.apps)) {
                        Ok(aside) => p.aside = aside,
                        Err(e) => stayed = Some(e),
                    }
                }
            }
            p.measured(&self.config, self.ending);
            if std::mem::take(&mut p.trimmed) {
                self.copies_at.get_or_insert(now);
            }
            if let Some(aside) = p.aside.take() {
                let _ = self.eraser.send(aside);
            }
            let settled = p.running.as_ref().is_some_and(|r| r.closing.is_none());
            if settled && p.job.is_none() && now >= p.measure {
                match self.config.limits.measure(&p.dir(&self.config.apps).join("data")) {
                    Ok(child) => p.job = Some(Job { child, until: now + MEASURE_TIME }),
                    Err(_) => p.measure = now + MEASURE_TIME,
                }
            }
            if let Some(r) = &mut p.running {
                if r.broken() {
                    let _ = r.child.kill();
                    (r.asked, r.next, r.closing, r.lost) = (None, None, Some(now + CLOSE_TIME), true);
                }
            }
            p.leave(&self.config);
            if let Some(r) = &mut p.running {
                if r.decide(self.config.grace, self.config.idle) {
                    detail!("app {}: no longer in use", p.uid);
                    r.close();
                } else if r.next.is_some_and(|n| now >= n) && r.asked.is_none() {
                    r.ask();
                }
                let mute = r.asked.is_some_and(|a| now >= a + ANSWER_TIME);
                let views = r.links[VIEW].answer.is_some_and(|(v, _)| v > 0);
                if mute && views {
                    (r.asked, r.next) = (None, Some(now + self.config.idle));
                } else if mute || r.closing.is_some_and(|c| now >= c) {
                    log!("sandbox not answering, killed");
                    let _ = r.child.kill();
                    (r.asked, r.closing, r.lost) = (None, Some(now + CLOSE_TIME), true);
                }
            }
            if !self.ending {
                p.serve(&self.config);
            }
        }
        for (uid, dir) in gone {
            self.discard(uid, &dir);
        }
        if let Some(e) = stayed {
            self.copies_tried(Err(e), self.copies_at.unwrap_or(now + ERASE_SOON));
        }
        if std::mem::take(&mut self.sweep) && !self.ending {
            self.uninstalled();
        }
        self.guests.retain(|g| g.since.elapsed() < HELLO_TIME);
    }

    fn wait(&self) -> i32 {
        let mut at = self.guests.iter().map(|g| g.since + HELLO_TIME).min();
        let mut sooner = |t: Option<Instant>| at = [at, t].into_iter().flatten().min();
        sooner(self.copies_at);
        sooner(self.plugins.at());
        for p in &self.profiles {
            sooner(p.job.as_ref().map(|j| j.until));
            if let Some(r) = &p.running {
                sooner(Some(p.measure).filter(|_| p.job.is_none() && r.closing.is_none()));
                [r.next, r.closing, r.asked.map(|a| a + ANSWER_TIME)].into_iter().for_each(&mut sooner);
            } else if !p.waiting.is_empty() {
                sooner(Some(p.not_before));
            }
        }
        at.map_or(-1, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as i32 + 1)
    }
}

fn pollfd(fd: RawFd, more: i16) -> libc::pollfd {
    libc::pollfd { fd, events: libc::POLLIN | more, revents: 0 }
}

fn config() -> Result<Config, String> {
    let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).ok_or(format!("{n} missing"));
    let secs = |n: &str, d: f64| std::env::var(n).ok().and_then(|v| v.parse().ok()).and_then(|v| Duration::try_from_secs_f64(v).ok()).unwrap_or(Duration::from_secs_f64(d));
    let uids = var("NEPANTLA_UIDS")?.into_string().map_err(|_| "NEPANTLA_UIDS not text")?;
    let (first, count) = uids.split_once(':').and_then(|(f, c)| Some((f.parse().ok()?, c.parse().ok()?))).ok_or("NEPANTLA_UIDS is not FIRST:COUNT")?;
    let command: Vec<OsString> = std::env::args_os().skip(1).collect();
    if command.is_empty() {
        return Err("usage: nepantla-broker COMMAND... (the sandbox of one app)".into());
    }
    Ok(Config {
        apps: var("NEPANTLA_APPS")?.into(),
        sockets: var("NEPANTLA_SOCKETS")?.into(),
        first,
        count,
        grace: secs("NEPANTLA_GRACE_S", 3.0),
        idle: secs("NEPANTLA_IDLE_S", 60.0),
        files: files_limit(true, &libc::rlimit { rlim_cur: 0, rlim_max: 0 }).map_err(|e| e.to_string())?,
        command,
        limits: Limits::find(),
        new: secs("NEPANTLA_NEW_S", NEW.as_secs_f64()),
        follows: follow(),
        plugins: None,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    if let Some(what @ ("--size" | "--erase")) = args.next().as_deref().and_then(|a| a.to_str()) {
        std::process::exit(disk::command(what, args)?);
    }
    let config = config()?;
    let signals = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGCHLD] {
            libc::sigaddset(&mut set, s);
        }
        check(libc::sigprocmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()))?;
        OwnedFd::from_raw_fd(check(libc::signalfd(-1, &set, libc::SFD_CLOEXEC | libc::SFD_NONBLOCK))?)
    };
    private_dir(&config.apps)?;
    let eraser = eraser(config.apps.join(OLD));
    let paths = SOCKETS.map(|(name, _)| config.sockets.join(name));
    let mut doors = Vec::new();
    for (path, (_, kind)) in paths.iter().zip(SOCKETS) {
        doors.push(listen(path, kind)?);
    }
    log!("ready");
    let packages = std::env::var_os("NEPANTLA_PACKAGES").filter(|v| !v.is_empty()).map(|f| Packages::open(f.into())).transpose();
    let packages = packages.unwrap_or_else(|e| {
        log!("list of packages not watched: {e}");
        None
    });
    let plugins = Plugins::new(&config.command, &config.apps);
    let mut b = Broker { config, packages, plugins, sweep: true, stopped: Vec::new(), profiles: Vec::new(), guests: Vec::new(), replaced: HashSet::new(), told: HashMap::new(), refusals: Pace::default(), fresh: Pace::default(), eraser, copies_at: Some(Instant::now()), copies_stay: false, ending: false };
    loop {
        b.turn();
        if b.ending && b.profiles.iter().all(|p| p.running.is_none()) {
            break;
        }
        let mut fds = vec![pollfd(signals.as_raw_fd(), 0)];
        fds.extend(SOCKETS.iter().enumerate().map(|(i, _)| pollfd(doors.get(i).map_or(-1, |d| d.as_raw_fd()), 0)));
        fds.extend(b.guests.iter().map(|g| pollfd(g.caller.fd.as_raw_fd(), 0)));
        let mut links = Vec::new();
        for (p, profile) in b.profiles.iter().enumerate() {
            for (l, link) in profile.running.iter().flat_map(|r| r.links.iter().enumerate()) {
                links.push((p, l));
                fds.push(pollfd(link.fd.as_ref().map_or(-1, |f| f.as_raw_fd()), if link.out.is_empty() { 0 } else { libc::POLLOUT }));
            }
        }
        let list = fds.len();
        fds.push(pollfd(b.packages.as_ref().map_or(-1, |p| p.watch.as_raw_fd()), 0));
        let owners = b.profiles.iter().flat_map(|p| &p.running).filter(|r| r.closing.is_none()).flat_map(|r| &r.owners);
        fds.extend(owners.map(|o| pollfd(o.life.as_raw_fd(), 0)));
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, b.wait()) } < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e.into());
        }
        if fds[list].revents != 0 && b.packages.as_ref().is_some_and(Packages::changed) {
            b.sweep = true;
        }
        let guests = b.guests.len();
        for ((p, l), f) in links.into_iter().zip(&fds[1 + DOORS + guests..]) {
            let grace = b.config.grace;
            let Some(r) = b.profiles[p].running.as_mut().filter(|_| f.revents != 0) else { continue };
            if f.revents & libc::POLLOUT != 0 {
                r.links[l].flush();
            }
            if f.revents & !libc::POLLOUT != 0 {
                r.hear(l, grace);
            }
        }
        for i in (0..guests).rev().filter(|i| fds[1 + DOORS + i].revents != 0) {
            b.hello(i);
        }
        for (i, door) in doors.iter().enumerate().filter(|(i, _)| fds[1 + i].revents != 0) {
            b.accept(door, i);
        }
        let mut info: libc::signalfd_siginfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of_val(&info);
        while unsafe { libc::read(signals.as_raw_fd(), (&raw mut info).cast(), size) } == size as isize {
            if info.ssi_signo as i32 != libc::SIGCHLD && !b.ending {
                log!("ending");
                b.ending = true;
                doors.clear();
                b.guests.clear();
                for p in &mut b.profiles {
                    p.waiting.clear();
                    p.running.iter_mut().for_each(Running::close);
                }
            }
        }
    }
    for path in &paths {
        let _ = fs::remove_file(path);
    }
    log!("done");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_folders() {
        let dir = std::env::temp_dir().join(format!("nepantla-names-{}", std::process::id()));
        private_dir(&dir).unwrap();
        let kind = |r: io::Result<Option<String>>| r.map_err(|e| e.kind());
        assert_eq!(kind(name_of(&dir)), Ok(None));
        put(&dir, "name", "app.a").unwrap();
        assert_eq!(kind(name_of(&dir)), Ok(Some("app.a".into())));
        assert!(gone(&dir.join("name.new")));
        for (text, want) in [("", io::ErrorKind::UnexpectedEof), ("\0\0\0", io::ErrorKind::UnexpectedEof), ("app", io::ErrorKind::InvalidData)] {
            fs::write(dir.join("name"), text).unwrap();
            assert_eq!(kind(name_of(&dir)), Err(want), "{text:?}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
