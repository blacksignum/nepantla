// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use gtk::{gio, glib};
use webkit6::UserMessage;
use webkit6::prelude::*;

use crate::{CMD_ANSWER, CMD_CLIENT_CERTIFICATE, CMD_COMPAT, CMD_DRAWN, CMD_GO, CMD_PASSWORD, CMD_PICTURE, CMD_PORT, CMD_REPLY, CMD_RESTORE, CMD_TRUST};
use crate::{Command, EV_EVAL_LOST, Load, View, coded, emit, find, mixed, perform, picks, ports, rtc_media};

const STOP: u32 = 4;
const MOVE_LIMIT: Duration = Duration::from_secs(1);
const LATE: Duration = Duration::from_millis(500);

struct Waiting {
    count: u64,
    page: u64,
    number: u64,
    command: Command,
}

#[derive(Default)]
struct Gate {
    seen: u64,
    asked: u64,
    turn: u32,
    since: Option<Instant>,
    page: u64,
    number: u64,
    due: Option<u64>,
    waiting: VecDeque<Waiting>,
}

#[derive(PartialEq)]
enum Way {
    Reads,
    Follows,
    Passes,
    Frees,
}

thread_local! {
    static CHANGES: Cell<u64> = const { Cell::new(0) };
    static GATES: RefCell<HashMap<u32, Gate>> = RefCell::new(HashMap::new());
}

pub fn changed() {
    CHANGES.set(CHANGES.get() + 1);
}

fn way(c: &Command) -> Way {
    match c {
        Command::Eval(..) | Command::Load(_, Load::Page(..)) | Command::Ask(CMD_PORT | CMD_REPLY | CMD_GO | CMD_RESTORE, ..) => Way::Reads,
        Command::Load(..) | Command::Zoom(_) | Command::Settings(_) | Command::Interfaces(_) | Command::Ask(CMD_COMPAT | CMD_DRAWN | CMD_PICTURE, ..) => Way::Follows,
        Command::Nav(n) if *n != STOP => Way::Reads,
        Command::Decide(_, false) => Way::Passes,
        Command::Ask(CMD_ANSWER | CMD_TRUST | CMD_PASSWORD | CMD_CLIENT_CERTIFICATE | picks::CMD_PICKED | rtc_media::CMD_PERMISSION, ..) => Way::Passes,
        _ => Way::Frees,
    }
}

fn moves(c: &Command) -> bool {
    matches!(c, Command::Load(..) | Command::Nav(_) | Command::Ask(CMD_GO | CMD_RESTORE, ..))
}

fn known<T>(view: u32, f: impl FnOnce(&mut Gate) -> T) -> Option<T> {
    GATES.with(|g| g.borrow_mut().get_mut(&view).map(f))
}

fn gate<T>(view: u32, f: impl FnOnce(&mut Gate) -> T) -> T {
    GATES.with(|g| f(g.borrow_mut().entry(view).or_default()))
}

pub fn hold(view: u32, c: Command) -> Option<Command> {
    let Some(s) = find(view) else {
        GATES.with(|g| g.borrow_mut().remove(&view));
        return Some(c);
    };
    let (now, way) = (CHANGES.get(), way(&c));
    let (closed, stale) = gate(view, |g| (g.since.is_some(), g.seen != now));
    if way == Way::Passes {
        return Some(c);
    }
    if way == Way::Frees {
        if closed {
            open(view, u64::MAX);
        }
        let c = mixed::hold(view, c);
        if matches!(c, Some(Command::Destroy)) {
            GATES.with(|g| g.borrow_mut().remove(&view));
        }
        return c;
    }
    if !closed && !(way == Way::Reads && stale && (s.loaded.get() || s.opened)) {
        return Some(c);
    }
    let bounded = moves(&c);
    if let Command::Ask(CMD_PORT, op, _, bytes) = &c {
        ports::expected(view, *op, bytes);
    }
    let number = gate(view, |g| {
        g.number += 1;
        g.waiting.push_back(Waiting { count: now, page: g.page, number: g.number, command: c });
        g.number
    });
    if !closed {
        ask(&s);
    }
    if bounded {
        glib::timeout_add_local_once(MOVE_LIMIT, move || {
            if known(view, |g| g.waiting.iter().any(|w| w.number == number)).unwrap_or(false) {
                log!("view {view} cookie news not confirmed, page busy");
                open(view, u64::MAX);
            }
        });
    }
    None
}

pub fn left(view: u32) {
    known(view, |g| g.page += 1);
}

pub fn closed(view: u32) -> bool {
    known(view, |g| g.since.is_some()).unwrap_or(false)
}

fn later(view: u32, seen: u64) -> bool {
    mixed::preparing()
        && known(view, |g| {
            g.since.get_or_insert_with(Instant::now);
            g.due = g.due.max(Some(seen));
        })
        .is_some()
}

fn ask(s: &View) {
    let (view, now) = (s.id, CHANGES.get());
    let turn = gate(view, |g| {
        (g.asked, g.since) = (now, Some(Instant::now()));
        g.turn = g.turn.wrapping_add(1);
        g.turn
    });
    s.web.send_message_to_page(&UserMessage::new("nepantla-news", None), gio::Cancellable::NONE, move |r| {
        let Some(took) = known(view, |g| g.since.filter(|_| g.turn == turn).map(|t| t.elapsed())).flatten() else { return };
        let said = r.map_or_else(|e| coded(&e), |m| m.name().unwrap_or_default().to_string());
        if said != "seen" || took > LATE {
            log!("view {view} cookie news: {said} after {} ms", took.as_millis());
        }
        open(view, now);
    });
}

pub fn resume() {
    let due: Vec<(u32, u64)> = GATES.with(|g| g.borrow_mut().iter_mut().filter_map(|(v, g)| Some((*v, g.due.take()?))).collect());
    due.into_iter().for_each(|(view, seen)| open(view, seen));
}

fn open(view: u32, seen: u64) {
    if later(view, seen) {
        return;
    }
    gate(view, |g| {
        g.since = None;
        g.seen = g.asked;
    });
    while let Some(w) = gate(view, |g| g.waiting.pop_front_if(|w| w.count <= seen)) {
        if let Command::Eval(id, ..) = w.command
            && known(view, |g| g.page != w.page).unwrap_or(false)
        {
            log!("view {view} eval {id} lost: its page left");
            if id != 0 {
                emit(EV_EVAL_LOST, view, id, 0, "");
            }
            continue;
        }
        perform(view, w.command);
        if later(view, seen) {
            return;
        }
    }
    let left = gate(view, |g| !g.waiting.is_empty());
    match find(view) {
        Some(s) if left => ask(&s),
        Some(_) => {}
        None => drop(GATES.with(|g| g.borrow_mut().remove(&view))),
    }
}
