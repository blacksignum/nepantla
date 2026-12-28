// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CString;
use std::fs::{self, File, FileTimes};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use gtk::glib;
use webkit6::FileChooserRequest;

use crate::supply::{self, Body};
use crate::{View, emit, files, net};

pub const CMD_PICKED: u32 = 96;
const EV_PICK: u32 = 96;
const PICK: u32 = 8;
const MULTIPLE: u32 = 1;
const MAX_ACCEPT: usize = 16 * 1024;
const MAX_NAME: usize = 255;
const MAX_FILES: usize = 10_000;
const KEPT: u64 = 256 << 20;
const SPARE: u64 = 256 << 20;
const PIECE: u64 = 16 << 20;
const FRESH: Duration = Duration::from_secs(1);

struct Input {
    accept: String,
    flags: u32,
    at: Instant,
}

struct Request {
    view: u32,
    asked: FileChooserRequest,
    copying: Option<OwnedFd>,
}

struct Copies {
    view: u32,
    left: bool,
    size: u64,
    dir: PathBuf,
}

struct Item {
    name: String,
    size: Option<u64>,
    changed: Option<u64>,
}

thread_local! {
    static LAST: RefCell<HashMap<u32, Input>> = RefCell::new(HashMap::new());
    static OPEN: RefCell<HashMap<u32, Request>> = RefCell::new(HashMap::new());
    static SHELF: RefCell<Vec<Copies>> = const { RefCell::new(Vec::new()) };
}

pub fn noted(view: u32, accept: &str, flags: u32) {
    let accept = if accept.len() > MAX_ACCEPT { "" } else { accept }.to_owned();
    LAST.with_borrow_mut(|m| m.insert(view, Input { accept, flags, at: Instant::now() }));
}

fn kinds(accept: &str) -> (Vec<String>, Vec<String>) {
    let kinds = accept.split(',').map(|k| k.trim_matches([' ', '\t', '\n', '\r', '\x0c']).to_ascii_lowercase());
    let (dotted, typed): (Vec<_>, Vec<_>) = kinds.partition(|k| k.starts_with('.'));
    let token = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?=".contains(&b));
    let typed = typed.into_iter().filter(|k| k.split_once('/').is_some_and(|(a, b)| token(a) && token(b))).collect();
    (typed, dotted.into_iter().filter(|k| k.len() > 1).collect())
}

pub fn asked(s: &View, r: &FileChooserRequest) {
    let given: Vec<String> = r.mime_types().iter().map(|m| m.to_ascii_lowercase()).collect();
    let known = LAST.with_borrow_mut(|m| m.remove(&s.id)).filter(|i| i.at.elapsed() < FRESH).map(|i| (kinds(&i.accept), i.flags));
    let (all, flags) = match known.filter(|((typed, _), f)| *typed == given && (f & MULTIPLE != 0) == r.selects_multiple()) {
        Some(((typed, dotted), flags)) => ([typed, dotted].concat(), flags),
        None => (given, if r.selects_multiple() { MULTIPLE } else { 0 }),
    };
    let id = crate::next_id();
    OPEN.with_borrow_mut(|m| m.insert(id, Request { view: s.id, asked: r.clone(), copying: None }));
    emit(EV_PICK, s.id, id, flags, &all.join(","));
}

fn room(at: &Path) -> io::Result<u64> {
    let at = CString::new(at.as_os_str().as_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(at.as_ptr(), &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((s.f_bavail as u64).saturating_mul(s.f_frsize as u64).saturating_sub(SPARE))
}

fn copy(from: OwnedFd, to: &Path, item: &Item, watch: RawFd) -> io::Result<u64> {
    let mut from = File::from(from);
    let kind = from.metadata()?;
    let mut out = File::create_new(to)?;
    let (mut free, mut done) = (room(to)?, 0);
    if kind.is_file() {
        if kind.len() > free {
            return Err(io::ErrorKind::StorageFull.into());
        }
        loop {
            let n = io::copy(&mut (&mut from).take(PIECE), &mut out)?;
            if n == 0 {
                out.set_times(FileTimes::new().set_modified(kind.modified()?))?;
                return Ok(done);
            }
            if dropped(watch) {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            free = free.checked_sub(n).ok_or(io::ErrorKind::StorageFull)?;
            done += n;
        }
    }
    if !kind.file_type().is_fifo() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if item.size.is_some_and(|n| n > free) {
        return Err(io::ErrorKind::StorageFull.into());
    }
    let mut body = Body::from(from);
    while let Some(b) = body.next(Some(watch))? {
        let n = b.len() as u64;
        free = free.checked_sub(n).ok_or(io::ErrorKind::StorageFull)?;
        out.write_all(&b)?;
        done += n;
    }
    if let Some(ms) = item.changed {
        out.set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_millis(ms)))?;
    }
    Ok(done)
}

fn named(name: &str) -> String {
    let mut name: String = name.chars().map(|c| if c == '/' { '_' } else { c }).collect();
    if name.len() > MAX_NAME {
        let end = name.rfind('.').filter(|at| name.len() - at <= MAX_NAME / 4).map(|at| name.split_off(at)).unwrap_or_default();
        name.truncate(name.floor_char_boundary(MAX_NAME - end.len()));
        name.push_str(&end);
    }
    if matches!(name.as_str(), "" | "." | "..") { "_".to_owned() } else { name }
}

fn dropped(watch: RawFd) -> bool {
    let mut p = libc::pollfd { fd: watch, events: 0, revents: 0 };
    unsafe { libc::poll(&mut p, 1, 0) > 0 }
}

fn take(key: &str, id: u32, i: usize, dir: &Path, item: &Item, watch: RawFd) -> io::Result<(PathBuf, u64)> {
    if dropped(watch) {
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    let own = dir.join(i.to_string());
    fs::create_dir_all(&own)?;
    let to = own.join(named(&item.name));
    let got = match net::ask(i as u32, PICK, format!("{key}\0{id}").into_bytes(), true) {
        (0, Some(fd)) => copy(fd, &to, item, watch),
        (code, _) => Err(io::Error::other(format!("the app answered {code}"))),
    };
    let size = got.unwrap_or_else(|e| {
        log!("pick {id} file {i} not read: {e}");
        let _ = fs::remove_file(&to);
        0
    });
    Ok((to, size))
}

pub fn picked(s: &View, id: u32, count: u32, bytes: &[u8]) {
    if OPEN.with_borrow(|m| m.get(&id).is_none_or(|r| r.view != s.id || r.copying.is_some())) {
        return;
    }
    let text = String::from_utf8_lossy(bytes);
    let parts: Vec<&str> = text.split('\0').collect();
    let items: Vec<Item> = parts
        .chunks_exact(3)
        .take((count as usize).min(MAX_FILES))
        .map(|p| Item { name: p[0].to_owned(), size: p[1].parse().ok(), changed: p[2].parse().ok() })
        .collect();
    let pipe = io::pipe();
    let (true, Ok((watch, copying))) = (!items.is_empty(), pipe) else {
        if let Some(r) = OPEN.with_borrow_mut(|m| m.remove(&id)) {
            r.asked.cancel();
        }
        return;
    };
    OPEN.with_borrow_mut(|m| m.get_mut(&id).map(|r| r.copying = Some(copying.into())));
    let (key, view, dir) = (supply::who(s).key, s.id, files::spills().join(format!("pick-{id}")));
    std::thread::spawn(move || {
        let taken: io::Result<Vec<_>> = items.iter().enumerate().map(|(i, item)| take(&key, id, i, &dir, item, watch.as_raw_fd())).collect();
        glib::MainContext::default().invoke(move || {
            let Some(r) = OPEN.with_borrow_mut(|m| m.remove(&id)) else {
                log!("view {view} pick {id} dropped");
                discard(vec![dir]);
                return;
            };
            let taken = taken.unwrap_or_else(|e| {
                log!("pick {id}: {e}");
                Vec::new()
            });
            let size = taken.iter().map(|(_, n)| n).sum();
            let paths: Vec<String> = taken.iter().map(|(p, _)| p.to_string_lossy().replace('%', "%25")).collect();
            if paths.is_empty() {
                r.asked.cancel();
                discard(vec![dir]);
                return;
            }
            SHELF.with_borrow_mut(|k| k.push(Copies { view, left: false, size, dir }));
            r.asked.select_files(&paths.iter().map(String::as_str).collect::<Vec<_>>());
        });
    });
}

fn discard(dirs: Vec<PathBuf>) {
    if !dirs.is_empty() {
        std::thread::spawn(move || dirs.iter().for_each(|d| drop(fs::remove_dir_all(d))));
    }
}

fn end(view: u32) {
    LAST.with_borrow_mut(|m| m.remove(&view));
    let open: Vec<_> = OPEN.with_borrow_mut(|m| m.extract_if(|_, r| r.view == view).collect());
    open.iter().for_each(|(_, r)| r.asked.cancel());
}

pub fn leaves(view: u32) {
    end(view);
    let old = SHELF.with_borrow_mut(|k| {
        k.iter_mut().filter(|c| c.view == view).for_each(|c| c.left = true);
        let mut total: u64 = k.iter().filter(|c| c.left).map(|c| c.size).sum();
        k.extract_if(.., |c| {
            let over = c.left && total > KEPT;
            total -= if over { c.size } else { 0 };
            over
        })
        .map(|c| c.dir)
        .collect()
    });
    discard(old);
}

pub fn forget(view: u32) {
    end(view);
    discard(SHELF.with_borrow_mut(|k| k.extract_if(.., |c| c.view == view).map(|c| c.dir).collect()));
}
