// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use gtk::glib;

use crate::supply::{self, MAIN, NO_NETWORK, Outcome, Who};
use crate::{mixed, player, sw};

const FIXED: &str = "/android_asset/";
const LINUX: [&str; 12] = ["usr", "bin", "sbin", "lib", "lib64", "etc", "proc", "dev", "sys", "tmp", "run", "nepantla"];
const ANDROID: [&str; 9] = ["android_asset", "android_res", "data", "storage", "sdcard", "mnt", "system", "product", "vendor"];
const IN_MEMORY: usize = 4 << 20;
const MAX_MEMORY: usize = 64 << 20;
const MAX_DISK: usize = 1 << 30;
const MAX_ASK: usize = 1 << 20;
const READY: u8 = 0;
const REFUSED: u8 = 1;
const SHARED: u8 = 2;
const MIXED: u32 = 16;
const FIRST: u32 = 32;
const PLAYS: u32 = 128;

struct Kept {
    path: PathBuf,
    spill: Option<PathBuf>,
    size: usize,
}

#[derive(Default)]
struct Shelf {
    fixed: HashSet<PathBuf>,
    kept: VecDeque<Kept>,
}

static SHELF: LazyLock<Mutex<Shelf>> = LazyLock::new(Mutex::default);
static NEXT: AtomicU32 = AtomicU32::new(0);

fn shelf() -> MutexGuard<'static, Shelf> {
    SHELF.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn spills() -> PathBuf {
    Path::new(&std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned())).join(".nepantla-files")
}

pub fn places() -> Vec<String> {
    let dirs = ANDROID.iter().map(|d| format!("/{d}")).chain([spills().to_string_lossy().into_owned()]);
    dirs.filter(|d| fs::create_dir_all(d).is_ok()).collect()
}

fn place(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest[rest.find('/')?..].split(['?', '#']).next()?;
    let path = PathBuf::from(glib::Uri::unescape_string(rest, None)?.as_str());
    let mut parts = path.components();
    let safe = parts.next() == Some(Component::RootDir) && parts.clone().all(|c| matches!(c, Component::Normal(_)));
    let top = parts.next()?.as_os_str().to_str()?;
    (safe && !LINUX.contains(&top) && !rest.ends_with('/')).then_some(path)
}

fn store(path: &Path, body: supply::Body) -> io::Result<Kept> {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let new = place_at(path, body, id);
    if new.is_err() {
        let _ = fs::remove_file(spills().join(id.to_string()));
        let _ = path.parent().map(|p| fs::remove_file(p.join(format!(".nepantla-{id}"))));
    }
    new
}

fn place_at(path: &Path, mut body: supply::Body, id: u32) -> io::Result<Kept> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let near = parent.join(format!(".nepantla-{id}"));
    let mut start = Vec::new();
    let mut spill: Option<(PathBuf, File)> = None;
    let mut size = 0;
    while let Some(b) = body.next(None)? {
        size += b.len();
        if size > MAX_DISK {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        if let Some((_, f)) = &mut spill {
            f.write_all(&b)?;
            continue;
        }
        start.extend_from_slice(&b);
        if start.len() > IN_MEMORY {
            let dir = spills();
            fs::create_dir_all(&dir)?;
            let to = dir.join(id.to_string());
            let mut f = File::create(&to)?;
            f.write_all(&std::mem::take(&mut start))?;
            spill = Some((to, f));
        }
    }
    match &spill {
        Some((to, _)) => std::os::unix::fs::symlink(to, &near)?,
        None => fs::write(&near, &start)?,
    }
    fs::rename(&near, path)?;
    Ok(Kept { path: path.to_owned(), spill: spill.map(|(to, _)| to), size })
}

fn keep(new: Kept, fixed: bool) {
    let mut s = shelf();
    if let Some(i) = s.kept.iter().position(|k| k.path == new.path) {
        let old = s.kept.remove(i);
        if let Some(to) = old.and_then(|k| k.spill) {
            let _ = fs::remove_file(to);
        }
    }
    if fixed {
        s.fixed.insert(new.path.clone());
    }
    s.kept.push_back(new);
    for disk in [false, true] {
        let limit = if disk { MAX_DISK } else { MAX_MEMORY };
        let mut total: usize = s.kept.iter().filter(|k| k.spill.is_some() == disk).map(|k| k.size).sum();
        while total > limit {
            let Some(i) = s.kept.iter().position(|k| k.spill.is_some() == disk).filter(|i| i + 1 < s.kept.len()) else { break };
            let Some(old) = s.kept.remove(i) else { break };
            total -= old.size;
            s.fixed.remove(&old.path);
            let _ = fs::remove_file(&old.path);
            old.spill.map(fs::remove_file);
        }
    }
}

fn ready(who: &Who, uri: &str, main: bool) -> bool {
    let fail = |code, name| {
        supply::note(who.view, uri, |f| f.failure = Some((code, name)));
        false
    };
    if main && supply::shown(who.view, uri) {
        return true;
    }
    supply::settle(who.view, uri);
    let path = place(uri);
    let fixed = path.as_ref().is_some_and(|p| p.starts_with(FIXED));
    if fixed && path.as_ref().is_some_and(|p| shelf().fixed.contains(p) && p.exists()) {
        return true;
    }
    match (supply::request(who, uri, "GET", &[], main, None), path) {
        (Outcome::Given(g), Some(path)) => match store(&path, g.body) {
            Ok(k) => {
                keep(k, fixed && g.status == 0);
                true
            }
            Err(e) => {
                log!("files: {e}");
                fail(-1, "net::ERR_FAILED")
            }
        },
        (Outcome::Failed(code, name), _) => fail(code, name),
        _ => fail(-1, "net::ERR_FILE_NOT_FOUND"),
    }
}

fn serve(mut s: UnixStream) -> io::Result<()> {
    loop {
        let mut head = [0u8; 16];
        s.read_exact(&mut head)?;
        let word = |i: usize| u32::from_ne_bytes(head[i..i + 4].try_into().unwrap());
        let page = u64::from_ne_bytes(head[8..16].try_into().unwrap());
        let n = word(0) as usize;
        if n > MAX_ASK {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut uri = vec![0; n];
        s.read_exact(&mut uri)?;
        let uri = String::from_utf8_lossy(&uri);
        if word(4) & MIXED != 0 {
            s.write_all(&[mixed::of_page(page)])?;
            continue;
        }
        if word(4) & FIRST != 0 {
            let shared = sw::announced(&uri, page, word(4) & NO_NETWORK);
            s.write_all(&[if shared { SHARED } else { READY }])?;
            continue;
        }
        if word(4) & PLAYS != 0 {
            s.write_all(&[if player::asked(&uri, page) { READY } else { REFUSED }])?;
            continue;
        }
        let ok = supply::page(page).is_some_and(|w| ready(&w, &uri, word(4) & MAIN != 0));
        s.write_all(&[if ok { READY } else { REFUSED }])?;
    }
}

pub fn start(path: &str) -> io::Result<()> {
    let _ = fs::remove_dir_all(spills());
    let _ = fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            std::thread::spawn(move || serve(s));
        }
    });
    Ok(())
}
