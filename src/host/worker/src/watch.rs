// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use gtk::glib;
use webkit6::LoadEvent;
use webkit6::prelude::*;

use crate::{PENDING, View, find, net, news};

const SLOW: Duration = Duration::from_secs(10);

struct Load {
    turn: u32,
    stage: &'static str,
    began: Instant,
    moved: Instant,
    told: bool,
}

thread_local! {
    static TURN: Cell<u32> = const { Cell::new(0) };
    static LOADS: RefCell<HashMap<u32, Load>> = RefCell::new(HashMap::new());
}

static WAITS: Mutex<Vec<(u64, &'static str, Instant)>> = Mutex::new(Vec::new());

pub struct Wait(u64);

pub fn waits(what: &'static str) -> Wait {
    let mut w = WAITS.lock().unwrap_or_else(PoisonError::into_inner);
    let id = w.last().map_or(1, |l| l.0 + 1);
    w.push((id, what, Instant::now()));
    Wait(id)
}

impl Drop for Wait {
    fn drop(&mut self) {
        WAITS.lock().unwrap_or_else(PoisonError::into_inner).retain(|w| w.0 != self.0);
    }
}

pub fn summary(all: impl Iterator<Item = (&'static str, Instant)>) -> String {
    let mut kinds: Vec<(&str, usize, Instant)> = Vec::new();
    for (what, since) in all {
        match kinds.iter_mut().find(|k| k.0 == what) {
            Some(k) => (k.1, k.2) = (k.1 + 1, k.2.min(since)),
            None => kinds.push((what, 1, since)),
        }
    }
    let one = |(what, n, since): &(&str, usize, Instant)| format!("{what} {n} for {} ms", since.elapsed().as_millis());
    if kinds.is_empty() { "nothing".to_owned() } else { kinds.iter().map(one).collect::<Vec<_>>().join(", ") }
}

fn began(view: u32, stage: &'static str) {
    let now = Instant::now();
    let turn = TURN.get().wrapping_add(1);
    TURN.set(turn);
    LOADS.with_borrow_mut(|l| l.insert(view, Load { turn, stage, began: now, moved: now, told: false }));
    glib::timeout_add_local_once(SLOW, move || tell(view, turn));
}

pub fn asked(view: u32) {
    began(view, "asked");
}

pub fn moved(view: u32, event: LoadEvent) {
    let stage = match event {
        LoadEvent::Started => "started",
        LoadEvent::Redirected => "redirected",
        LoadEvent::Committed => "committed",
        _ => return ended(view),
    };
    let known = LOADS.with_borrow_mut(|l| {
        l.get_mut(&view).filter(|l| event != LoadEvent::Started || l.stage == "asked").map(|l| (l.stage, l.moved) = (stage, Instant::now())).is_some()
    });
    if !known {
        began(view, stage);
    }
}

pub fn ended(view: u32) {
    if let Some(l) = LOADS.with_borrow_mut(|l| l.remove(&view)).filter(|l| l.told) {
        log!("view {view} load went on, over after {} ms", l.began.elapsed().as_millis());
    }
}

fn tell(view: u32, turn: u32) {
    let Some(s) = find(view) else { return ended(view) };
    let still = LOADS.with_borrow_mut(|l| {
        l.get_mut(&view).filter(|l| l.turn == turn).map(|l| {
            l.told = true;
            (l.stage, l.moved.elapsed())
        })
    });
    let Some((stage, time)) = still else { return };
    if stage == "asked" && !s.web.is_loading() && !waits_for_us(&s) {
        LOADS.with_borrow_mut(|l| l.remove(&view));
        return;
    }
    let open = WAITS.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|w| (w.1, w.2)).collect::<Vec<_>>();
    log!(
        "view {view} load open, {stage} {} ms ago, loading {}, progress {:.2}, retrying {}, answered {}, decisions {}, cookie news {}, waiting for {}",
        time.as_millis(),
        s.web.is_loading(),
        s.web.estimated_load_progress(),
        s.retrying.pending(),
        s.answered.get(),
        decisions(view),
        news::closed(view),
        summary(open.into_iter())
    );
    net::report();
}

fn decisions(view: u32) -> usize {
    PENDING.with(|p| p.borrow().values().filter(|(v, _)| *v == view).count())
}

fn waits_for_us(s: &View) -> bool {
    s.retrying.pending() || decisions(s.id) > 0 || news::closed(s.id)
}
