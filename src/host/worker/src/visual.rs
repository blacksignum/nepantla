// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gtk::gdk;
use gtk::prelude::DisplayExt;
use gtk::gio;
use gtk::glib::{self, ControlFlow};
use webkit6::prelude::*;
use webkit6::{SnapshotOptions, SnapshotRegion};

use crate::{EV_DRAWN, View, drawn, emit, find, layout};

const LIMIT: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(5);
const PICTURE: Duration = Duration::from_millis(450);
const STALLED: Duration = Duration::from_secs(1);
const STREAM_PICTURE: u8 = 6;

static DOOR: OnceLock<String> = OnceLock::new();

struct Request {
    id: u32,
    latest: u32,
    serial: u32,
    turns: Option<u32>,
    timeout: glib::SourceId,
}

thread_local! {
    /// One count per view. The app runs all callbacks through the ID we send.
    static ASKED: RefCell<HashMap<u32, Request>> = RefCell::default();
}

pub(crate) fn start(bridge: &str) {
    let _ = DOOR.set(format!("{bridge}/page.sock"));
}

pub(crate) fn ask(s: &View, id: u32) {
    if !s.loaded.get() && !s.opened {
        emit(EV_DRAWN, s.id, id, 0, "");
        return;
    }
    let waiting = ASKED.with_borrow_mut(|a| {
        let Some(r) = a.get_mut(&s.id) else { return false };
        r.latest = id;
        true
    });
    if !waiting {
        count(s, id);
    }
}

fn count(s: &View, id: u32) {
    let view = s.id;
    let serial = crate::next_id();
    // The page can disappear before it counts even one frame. Keep the next request moving.
    let timeout = glib::timeout_add_local_once(LIMIT, move || finish(view, serial, false));
    let next = Request { id, latest: id, serial, turns: None, timeout };
    if let Some(old) = ASKED.with_borrow_mut(|a| a.insert(view, next)) {
        old.timeout.remove();
    }
    layout::count(s, serial);
}

/// Another page took the place of the one asked.
pub(crate) fn again(s: &View) {
    if let Some(id) = ASKED.with_borrow(|a| a.get(&s.id).map(|r| r.latest)) {
        count(s, id);
    }
}

pub(crate) fn closed(view: u32) {
    if let Some(r) = ASKED.with_borrow_mut(|a| a.remove(&view)) {
        r.timeout.remove();
    }
}

fn current(view: u32, serial: u32) -> bool {
    ASKED.with_borrow(|a| a.get(&view).is_some_and(|r| r.serial == serial))
}

fn finish(view: u32, serial: u32, ready: bool) {
    if !current(view, serial) {
        return;
    }
    let Some(r) = ASKED.with_borrow_mut(|a| a.remove(&view)) else { return };
    if ready {
        r.timeout.remove();
        emit(EV_DRAWN, view, r.id, 0, "");
    }
    if r.latest != r.id && let Some(s) = find(view) {
        count(&s, r.latest);
    }
}

/// Start watching textures on the first animation frame. A change can reach GTK before the third frame.
pub(crate) fn counted(s: &View, serial: u32, first: bool) {
    let view = s.id;
    let Some(turns) = ASKED.with_borrow_mut(|a| {
        let r = a.get_mut(&view).filter(|r| r.serial == serial)?;
        if first {
            r.turns = Some(drawn::turns(&s.web));
            return None;
        }
        r.turns.take()
    }) else { return };
    let looks = drawn::looks(&s.web);
    let mut looked: Option<Instant> = None;
    s.web.queue_draw();
    glib::timeout_add_local(STEP, move || {
        if !current(view, serial) {
            return ControlFlow::Break;
        }
        let Some(s) = find(view) else { return ControlFlow::Break };
        if drawn::looks(&s.web) != looks {
            looked.get_or_insert_with(Instant::now);
        }
        if looked.is_none_or(|t| drawn::turns(&s.web) == turns && t.elapsed() < PICTURE) {
            return ControlFlow::Continue;
        }
        s.web.display().sync();
        finish(view, serial, true);
        ControlFlow::Break
    });
}

/// The whole page, for an app that draws the view on a bitmap larger than what is on the screen.
pub(crate) fn whole(s: &View, id: u32) {
    let (view, token) = (s.id, s.token.clone());
    if !s.loaded.get() && !s.opened {
        return hand(view, token, id, None);
    }
    s.web.snapshot(SnapshotRegion::FullDocument, SnapshotOptions::NONE, gio::Cancellable::NONE, move |picture| {
        if let Err(e) = &picture {
            log!("view {view} picture of the page: {e}");
        }
        hand(view, token, id, picture.ok());
    });
}

fn hand(view: u32, token: String, id: u32, picture: Option<gdk::Texture>) {
    let picture = picture.map(|p| {
        let (rows, stride) = gdk::TextureDownloader::new(&p).download_bytes();
        (p.width() as u32, p.height() as u32, stride, rows)
    });
    std::thread::spawn(move || {
        if let Err(e) = send(&token, id, picture) {
            log!("view {view} picture of the page not taken: {e}");
        }
    });
}

fn send(token: &str, id: u32, picture: Option<(u32, u32, usize, glib::Bytes)>) -> io::Result<()> {
    let mut app = UnixStream::connect(DOOR.get().ok_or(io::ErrorKind::NotFound)?)?;
    app.set_write_timeout(Some(STALLED))?;
    let (width, height) = picture.as_ref().map_or((0, 0), |p| (p.0, p.1));
    let mut head = token.as_bytes().to_vec();
    head.push(STREAM_PICTURE);
    [id, width, height, 0].iter().for_each(|n| head.extend_from_slice(&n.to_ne_bytes()));
    app.write_all(&head)?;
    let Some((.., stride, rows)) = picture else { return Ok(()) };
    let row = width as usize * 4;
    if stride == row {
        return app.write_all(&rows[..row * height as usize]);
    }
    rows.chunks(stride).take(height as usize).try_for_each(|r| app.write_all(&r[..row]))
}
