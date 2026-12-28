// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::private_dir;

const BOOT: Duration = Duration::from_secs(45);
const SOON: Duration = Duration::from_secs(5);
const TIME: Duration = Duration::from_secs(120);
const AGAIN: Duration = Duration::from_secs(30);
const TRIES: u32 = 3;
const GOOD: i32 = 0;
const OLD: i32 = 2;
const NONE: i32 = 3;
const FILES: [&str; 2] = ["stamp", "list"];
const IDLE: libc::c_int = 3 << 13;

struct Job {
    child: Child,
    until: Instant,
    build: bool,
}

pub struct Plugins {
    command: Vec<OsString>,
    ready: PathBuf,
    kept: PathBuf,
    work: PathBuf,
    job: Option<Job>,
    next: Option<Instant>,
    calm: Instant,
    not_before: Instant,
    old: bool,
    checked: bool,
    opened: Option<Instant>,
    failures: u32,
}

impl Plugins {
    pub fn new(command: &[OsString], apps: &Path) -> Plugins {
        let (dir, now) = (apps.join("plugins"), Instant::now());
        Plugins {
            command: command.to_vec(),
            ready: dir.join("ready"),
            kept: dir.join("kept"),
            work: dir.join("work"),
            job: None,
            next: Some(now),
            calm: now + BOOT,
            not_before: now,
            old: false,
            checked: false,
            opened: None,
            failures: 0,
        }
    }

    pub fn ready(&self) -> Option<PathBuf> {
        (self.failures < TRIES).then(|| self.ready.clone())
    }

    pub fn at(&self) -> Option<Instant> {
        self.job.as_ref().map(|j| j.until).or(self.next.filter(|_| self.failures < TRIES))
    }

    fn withdraw(&self) {
        FILES.iter().rev().for_each(|f| drop(fs::remove_file(self.ready.join(f))));
        let _ = fs::remove_dir_all(&self.kept);
    }

    fn publish(&self) -> io::Result<()> {
        FILES.iter().try_for_each(|f| fs::rename(self.work.join("home").join(f), self.ready.join(f)))?;
        let _ = fs::remove_dir_all(&self.kept);
        Ok(())
    }

    fn run(&mut self, now: Instant) -> io::Result<Job> {
        let (build, home) = (self.old, self.work.join("home"));
        let _ = fs::remove_dir_all(&self.work);
        private_dir(&home)?;
        private_dir(&self.ready)?;
        if !build {
            if !self.checked {
                private_dir(&self.kept)?;
                FILES.iter().rev().for_each(|f| drop(fs::rename(self.ready.join(f), self.kept.join(f))));
            }
            let from = if self.kept.exists() { &self.kept } else { &self.ready };
            FILES.iter().for_each(|f| drop(fs::hard_link(from.join(f), home.join(f))));
        }
        let mut c = Command::new(&self.command[0]);
        c.args(&self.command[1..]).args(["plugins", if build { "build" } else { "check" }]).env("NEPANTLA_DATA", &self.work);
        c.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        unsafe {
            c.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 19);
                libc::syscall(libc::SYS_ioprio_set, 1, 0, IDLE);
                Ok(())
            });
        }
        Ok(Job { child: c.spawn()?, until: now + TIME, build })
    }

    fn failed(&mut self, now: Instant) {
        self.failures += 1;
        self.not_before = now + AGAIN * self.failures;
        self.next = Some(self.not_before);
        if self.failures == TRIES {
            log!("no shared list of GStreamer plugins, each app makes its own");
        }
    }

    fn ended(&mut self, build: bool, code: Option<i32>, now: Instant) {
        match code {
            Some(GOOD) => match self.publish() {
                Ok(()) => {
                    detail!("list of GStreamer plugins {}", if build { "made" } else { "still good" });
                    (self.old, self.checked, self.failures) = (false, true, 0);
                }
                Err(e) => {
                    log!("list of GStreamer plugins not kept: {e}");
                    self.failed(now);
                }
            },
            Some(OLD) if !build => {
                self.withdraw();
                self.old = true;
                let when = if self.checked { now } else { self.calm };
                self.checked = true;
                self.next = Some(self.next.map_or(when, |n| n.min(when)));
            }
            Some(NONE) => {
                self.failures = TRIES - 1;
                self.failed(now);
            }
            code => {
                log!("list of GStreamer plugins not made: {}", code.map_or("out of time or killed".to_owned(), |c| format!("code {c}")));
                self.failed(now);
            }
        }
        let _ = fs::remove_dir_all(&self.work);
    }

    pub fn turn(&mut self, now: Instant, opened: Option<Instant>) {
        if opened > self.opened {
            self.opened = opened;
            let when = self.not_before.max(now + SOON);
            self.next = Some(self.next.map_or(when, |n| n.min(when)));
        }
        if let Some(job) = &mut self.job {
            let code = match job.child.try_wait() {
                Ok(None) => {
                    if now >= job.until {
                        let _ = job.child.kill();
                        job.until = now + TIME;
                    }
                    return;
                }
                Ok(Some(status)) => status.code(),
                Err(_) => None,
            };
            let build = job.build;
            self.job = None;
            self.ended(build, code, now);
        }
        if self.failures < TRIES && self.next.is_some_and(|n| now >= n) {
            self.next = None;
            match self.run(now) {
                Ok(job) => self.job = Some(job),
                Err(e) => {
                    log!("list of GStreamer plugins not started: {e}");
                    let _ = fs::remove_dir_all(&self.work);
                    self.failed(now);
                }
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut job) = self.job.take() {
            let _ = job.child.kill();
            let _ = job.child.wait();
            let _ = fs::remove_dir_all(&self.work);
        }
        self.next = None;
    }
}
