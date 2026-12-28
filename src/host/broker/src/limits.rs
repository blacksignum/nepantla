// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::{CString, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const MIB: u64 = 1 << 20;
const TASKS: u64 = 2048;
const ALL_TASKS: u64 = 8192;
const DISK: u64 = 2048;
const FREE: u64 = 128;
const MEASURE: u64 = 25;

pub struct Limits {
    pub disk: u64,
    free: u64,
    measure: u64,
    scope: Vec<OsString>,
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn ram() -> u64 {
    let [pages, size] = [libc::_SC_PHYS_PAGES, libc::_SC_PAGESIZE].map(|n| unsafe { libc::sysconf(n) });
    u64::try_from(pages).unwrap_or(0) * u64::try_from(size).unwrap_or(0) / MIB
}

fn properties(memory: u64, tasks: u64) -> Vec<String> {
    let mut p = Vec::new();
    if memory > 0 {
        p.extend([format!("MemoryMax={memory}M"), format!("MemorySwapMax={}M", memory / 2)]);
    }
    if tasks > 0 {
        p.push(format!("TasksMax={tasks}"));
    }
    p
}

fn quietly(command: &[OsString]) -> bool {
    let mut c = Command::new(&command[0]);
    c.args(&command[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.status().is_ok_and(|s| s.success())
}

fn scope(slice: &str, own: &[String], more: &[&str]) -> Vec<OsString> {
    let mut c: Vec<OsString> = ["systemd-run", "--user", "--scope", "--quiet", "--collect"].map(OsString::from).into();
    c.push(format!("--slice={slice}").into());
    for p in own.iter().map(String::as_str).chain(more.iter().copied()) {
        c.extend(["-p".into(), p.into()]);
    }
    c.push("--".into());
    c
}

impl Limits {
    pub fn find() -> Limits {
        let ram = ram();
        let memory = number("NEPANTLA_LIMIT_MEM_MB", (ram / 4).clamp(1024, 4096));
        let own = properties(memory, number("NEPANTLA_LIMIT_TASKS", TASKS));
        let all = properties(number("NEPANTLA_LIMIT_ALL_MEM_MB", (ram / 2).max(memory)), number("NEPANTLA_LIMIT_ALL_TASKS", ALL_TASKS));
        let slice = std::env::var("NEPANTLA_LIMIT_SLICE").unwrap_or_else(|_| "nepantla.slice".into());
        let works = |c: &Vec<OsString>| quietly(&[c.as_slice(), &["true".into()]].concat());
        let scope = [&["OOMPolicy=continue"][..], &[]].into_iter().map(|more| scope(&slice, &own, more)).find(works).unwrap_or_default();
        let disk = number("NEPANTLA_LIMIT_DISK_MB", DISK) * MIB;
        if scope.is_empty() {
            log!("no memory or process limits: systemd-run --user does not work here");
        } else {
            let mut c: Vec<OsString> = ["systemctl", "--user", "set-property", "--runtime"].map(OsString::from).into();
            c.push(slice.clone().into());
            c.extend(all.iter().map(OsString::from));
            if !all.is_empty() && !quietly(&c) {
                log!("no limit for all apps together: {slice} not changed");
            }
            log!("limits of an app: {}; of all: {}; folder {} MB", own.join(" "), all.join(" "), disk / MIB);
        }
        Limits { disk, free: number("NEPANTLA_LIMIT_FREE_MB", FREE) * MIB, measure: number("NEPANTLA_LIMIT_MEASURE_S", MEASURE).clamp(1, MEASURE), scope }
    }

    pub fn wrap(&self, command: &[OsString]) -> Vec<OsString> {
        [self.scope.as_slice(), command].concat()
    }

    pub fn size(&self, measured: &str, data: &Path) -> Option<(u64, u64)> {
        let sizes: Option<Vec<u64>> = measured.lines().map(|l| Some(l.split_whitespace().next()?.parse::<u64>().ok()? << 10)).collect();
        match sizes?[..] {
            [copies, rest] => Some((rest, if free(data).is_some_and(|f| f < self.free) { copies } else { 0 })),
            [all] => Some((all, 0)),
            _ => None,
        }
    }

    pub fn measure(&self, data: &Path) -> io::Result<Child> {
        let mut c = Command::new("/proc/self/exe");
        c.args(["--size", &self.measure.to_string()]).arg(data.join("home/.nepantla-files")).arg(data);
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
    }

    pub fn group(&self, pid: u32) -> Option<PathBuf> {
        let text = fs::read_to_string(format!("/proc/{pid}/cgroup")).ok().filter(|_| !self.scope.is_empty())?;
        let path = text.lines().find_map(|l| l.strip_prefix("0::/"))?;
        path.ends_with(".scope").then(|| Path::new("/sys/fs/cgroup").join(path))
    }
}

pub fn hits(group: &Path) -> [u64; 2] {
    let count = |file: &str, key: &str| {
        let text = fs::read_to_string(group.join(file)).unwrap_or_default();
        text.lines().find_map(|l| l.strip_prefix(key)?.trim().parse().ok()).unwrap_or(0)
    };
    [count("memory.events", "oom_kill "), count("pids.events", "max ")]
}

fn free(at: &Path) -> Option<u64> {
    let at = CString::new(at.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(at.as_ptr(), &mut s) } == 0).then(|| (s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}
