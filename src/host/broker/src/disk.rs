// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const LATE: i32 = 2;
pub const HUGE: u64 = 1 << 58;
const DEEP: usize = 4096;
const SPARE: usize = 32;
const NAME: u64 = 2;

type Id = (u64, u64);

struct Level {
    dir: Option<File>,
    id: Id,
    name: OsString,
    left: Vec<OsString>,
}

struct Walk {
    erase: bool,
    held: usize,
    until: Option<Instant>,
    seen: HashSet<Id>,
    blocks: u64,
    failed: Option<io::Error>,
}

fn at(dir: &File, name: impl AsRef<OsStr>) -> PathBuf {
    Path::new("/proc/self/fd").join(dir.as_raw_fd().to_string()).join(name.as_ref())
}

fn id(dir: &File) -> io::Result<Id> {
    dir.metadata().map(|m| (m.dev(), m.ino()))
}

impl Walk {
    fn new(erase: bool, held: usize) -> Walk {
        Walk { erase, held, until: None, seen: HashSet::new(), blocks: 0, failed: None }
    }

    fn note<T>(&mut self, result: io::Result<T>) -> Option<T> {
        match result {
            Ok(v) => return Some(v),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => drop(self.failed.get_or_insert(e)),
        }
        None
    }

    fn late(&mut self) -> bool {
        let late = self.until.is_some_and(|t| Instant::now() > t);
        if late {
            self.note::<()>(Err(io::ErrorKind::TimedOut.into()));
        }
        late
    }

    fn open(&self, path: &Path) -> io::Result<File> {
        let held = OpenOptions::new().read(true).custom_flags(libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW).open(path)?;
        let (mode, need) = (held.metadata()?.mode(), if self.erase { 0o700 } else { 0o500 });
        if mode & need != need {
            fs::set_permissions(at(&held, ""), Permissions::from_mode(mode & 0o7777 | 0o700))?;
        }
        File::open(at(&held, ""))
    }

    fn list(&mut self, dir: &File) -> Vec<OsString> {
        let mut dirs = Vec::new();
        for entry in self.note(fs::read_dir(at(dir, ""))).into_iter().flatten() {
            if self.late() {
                break;
            }
            let Some(entry) = self.note(entry) else { continue };
            let Some(m) = self.note(entry.metadata()) else { continue };
            let id = (m.dev(), m.ino());
            self.blocks += NAME;
            let new = if m.is_dir() { !self.seen.contains(&id) } else { m.nlink() < 2 || self.erase || self.seen.insert(id) };
            if !new {
                continue;
            }
            self.blocks += m.blocks();
            if m.is_dir() {
                dirs.push(entry.file_name());
            } else if self.erase {
                self.note(fs::remove_file(at(dir, entry.file_name())));
            }
        }
        dirs
    }

    fn walk(&mut self, root: &Path) -> io::Result<()> {
        let mut here = self.open(root)?;
        let first = id(&here)?;
        if self.seen.contains(&first) {
            return Ok(());
        }
        if !self.erase {
            self.seen.insert(first);
        }
        self.blocks += here.metadata()?.blocks();
        let (mut left, mut levels) = (self.list(&here), Vec::<Level>::new());
        while !self.late() {
            if !self.erase && levels.len() >= DEEP {
                self.blocks = HUGE / 512;
                break;
            }
            if let Some(name) = left.pop() {
                let below = self.open(&at(&here, &name)).and_then(|dir| Ok((id(&here)?, dir)));
                if let Some((id, dir)) = self.note(below) {
                    let below = self.list(&dir);
                    let up = std::mem::replace(&mut here, dir);
                    levels.push(Level { dir: (levels.len() < self.held).then_some(up), id, name, left: std::mem::replace(&mut left, below) });
                }
                continue;
            }
            let Some(mut level) = levels.pop() else { break };
            let above = level.dir.take().map_or_else(|| self.open(&at(&here, "..")), Ok).and_then(|up| Ok((id(&up)?, up)));
            match above {
                Ok((id, up)) if id == level.id => {
                    if self.erase {
                        self.note(fs::remove_dir(at(&up, &level.name)));
                    }
                    (here, left) = (up, level.left);
                }
                above => {
                    self.note::<()>(Err(above.err().unwrap_or_else(|| io::Error::other("a folder moved"))));
                    let Some(level) = std::iter::from_fn(|| levels.pop()).find(|l| l.dir.is_some()) else { break };
                    (here, left) = (level.dir.unwrap_or(here), level.left);
                }
            }
        }
        Ok(())
    }
}

fn erase(path: &Path, keep: Option<Id>, held: usize) -> io::Result<()> {
    let mut walk = Walk::new(true, held);
    walk.seen.extend(keep);
    let done = match walk.walk(path) {
        Ok(()) => fs::remove_dir(path),
        Err(e) if e.kind() == io::ErrorKind::NotADirectory => fs::remove_file(path),
        Err(e) => Err(e),
    };
    walk.note(done);
    walk.failed.map_or(Ok(()), Err)
}

pub fn command(what: &str, mut paths: impl Iterator<Item = OsString>) -> io::Result<i32> {
    let files = crate::files_limit(true, &libc::rlimit { rlim_cur: 0, rlim_max: 0 })?.rlim_max;
    let held = usize::try_from(files).unwrap_or(usize::MAX).saturating_sub(SPARE).min(DEEP);
    let mut walk = Walk::new(false, held);
    let (mut failed, mut late) = (None, false);
    let first = paths.next().unwrap_or_default();
    let erasing = what == "--erase";
    let keep = if erasing { fs::symlink_metadata(&first).ok().map(|m| (m.dev(), m.ino())) } else { None };
    let time = first.to_str().and_then(|s| s.parse().ok()).and_then(|s| Duration::try_from_secs_f64(s).ok()).filter(|t| !t.is_zero());
    for path in paths.map(PathBuf::from) {
        if erasing {
            failed = erase(&path, keep, held).err().or(failed);
            continue;
        }
        failed = walk.failed.take().or(failed);
        (walk.blocks, walk.until) = (0, time.map(|t| Instant::now() + t));
        let done = walk.walk(&path);
        walk.note(done.or_else(|e| if e.kind() == io::ErrorKind::NotADirectory { Ok(()) } else { Err(e) }));
        late = walk.until.is_some_and(|t| Instant::now() > t);
        println!("{}", walk.blocks.div_ceil(2));
    }
    failed.or(walk.failed).map_or(Ok(0), |e| if late { Ok(LATE) } else { Err(e) })
}
