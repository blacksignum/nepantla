// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nepantla_link::check;

const MAX_PACKAGE: usize = 223;

pub struct Packages {
    file: PathBuf,
    pub watch: OwnedFd,
}

pub struct List {
    pub made: SystemTime,
    known: HashSet<(u32, String)>,
}

pub fn package(name: &str) -> &str {
    name.split(':').next().unwrap_or(name)
}

/// The rule of Android's package parser, `FrameworkParsingPackageUtils.validateName`.
fn installable(package: &str) -> bool {
    let part = |p: &str| p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && !p.starts_with(|c: char| !c.is_ascii_alphabetic());
    package == "android" || package.contains('.') && package.len() <= MAX_PACKAGE && ![".", ".."].contains(&package) && package.split('.').all(part)
}

pub fn valid(name: &str) -> bool {
    installable(package(name)) && !name.chars().any(char::is_control)
}

impl List {
    pub fn has(&self, uid: u32, name: &str) -> bool {
        self.known.contains(&(uid, package(name).to_owned()))
    }

    pub fn count(&self, uid: u32) -> usize {
        self.known.iter().filter(|(u, _)| *u == uid).count()
    }

    pub fn only(&self, uid: u32, name: &str) -> bool {
        self.has(uid, name) && self.count(uid) == 1
    }
}

fn parse(text: &str) -> Option<HashSet<(u32, String)>> {
    let mut lines = text.strip_suffix('\n')?.split('\n');
    let count: usize = lines.next()?.strip_prefix("nepantla-packages 1 ")?.parse().ok()?;
    let row = |l: &str| {
        let (uid, name) = l.split_once(' ')?;
        Some((uid.parse().ok()?, Some(name).filter(|n| valid(n) && package(n) == *n)?.to_owned()))
    };
    let rows: Vec<_> = lines.map(row).collect::<Option<_>>()?;
    let whole = count > 0 && rows.len() == count;
    let known: HashSet<_> = rows.into_iter().collect();
    (whole && known.len() == count).then_some(known)
}

impl Packages {
    pub fn open(file: PathBuf) -> io::Result<Packages> {
        let watch = unsafe { OwnedFd::from_raw_fd(check(libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK))?) };
        let dir = file.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let dir = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
        check(unsafe { libc::inotify_add_watch(watch.as_raw_fd(), dir.as_ptr(), libc::IN_MOVED_TO | libc::IN_CLOSE_WRITE) })?;
        Ok(Packages { file, watch })
    }

    pub fn changed(&self) -> bool {
        let mut buf = [0u8; 4096];
        let mut any = false;
        while unsafe { libc::read(self.watch.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) } > 0 {
            any = true;
        }
        any
    }

    pub fn read(&self) -> Option<List> {
        let made = fs::metadata(&self.file).and_then(|m| m.modified()).ok()?;
        let known = parse(&fs::read_to_string(&self.file).ok()?);
        if known.is_none() {
            log!("list of packages not usable, nothing deleted");
        }
        Some(List { made, known: known? })
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, valid};

    #[test]
    fn names() {
        assert!(["android", "a.b_1", "Com.App2.x", "a.b:extra é", &format!("a.{}", "b".repeat(221))].into_iter().all(valid));
        assert!(!["", ":extra", "a b", "a.b\0", "a.b:x\n", "a/b", "é.b", "123", "app", "com.1app", "_example.app", "com._a", ".", "..", &format!("a.{}", "b".repeat(222))].into_iter().any(valid));
    }

    #[test]
    fn only_whole_lists() {
        let two = parse("nepantla-packages 1 2\n10001 a.b\n10001 c.d\n").unwrap();
        assert!(two.len() == 2 && two.contains(&(10001, "c.d".into())));
        for bad in ["", "\n", "nepantla-packages 1 0\n", "nepantla-packages 1 2\n10001 a.b\n", "nepantla-packages 1 1\n10001 a.b", "nepantla-packages 2 1\n10001 a.b\n", "nepantla-packages 1 1\nx a.b\n", "nepantla-packages 1 1\n10001 a.b\n\n",
            "nepantla-packages 1 1\n10001 \n", "nepantla-packages 1 1\n10001 a.b:x\n", "nepantla-packages 1 1\n10001 a.\u{fffd}\n", "nepantla-packages 1 2\n10001 a.b\n10001 a.b\n",
            "nepantla-packages 1 1\n10001 a.b\n10001 a.b\n", "nepantla-packages 1 1\n10001 123\n"] {
            assert!(parse(bad).is_none(), "{bad:?}");
        }
    }
}
