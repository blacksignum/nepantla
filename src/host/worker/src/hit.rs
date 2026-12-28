// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use crate::{View, emit, find, hears, layout, named, text};
use gtk::prelude::*;
use glib::gobject_ffi as gobj;
use glib::translate::IntoGlib;
use gtk::{gdk, gio, glib};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use webkit6::UserMessage;
use webkit6::prelude::*;

const EV_HIT: u32 = 192;
const EV_HELD: u32 = 193;
const EV_HOLDS: u32 = 36;
const UNKNOWN: u32 = 0;
const PHONE: u32 = 2;
const GEO: u32 = 3;
const EMAIL: u32 = 4;
const IMAGE: u32 = 5;
const SRC_ANCHOR: u32 = 7;
const SRC_IMAGE_ANCHOR: u32 = 8;
const EDIT_TEXT: u32 = 9;
const POINT: u32 = 1;
const FOCUS: u32 = 2;
const NOTE: u32 = 4;
const ENDED: u32 = 5;
const HELD: u32 = 6;
const MENU: u32 = 7;
const RAISED: u32 = 8;
const ASKED: u32 = 9;
const CANCEL: u32 = 0x117 - 0x10f + 4; // NEPANTLA_BTN_CANCEL as GDK numbers it
const EDITABLE: u32 = 1;
const UNSURE: u32 = 2;
const BLIND: u32 = 4;
const MAX_URL: usize = 2 * 1024 * 1024;
const SLOP: f64 = 8.0;
const LONG_PRESS: Duration = Duration::from_millis(500);
const NEAR: u32 = 20; // Allow 20 ms of clock skew when matching a press to the page event.
const AWAY: f64 = -10000.0; // NEPANTLA_PTR_AWAY
const LOST: u32 = 1;
const SETTLE: Duration = Duration::from_millis(50);
const QUIET: Duration = Duration::from_millis(100);
const LATE: Duration = Duration::from_millis(300);
const PRESS_FOCUS: Duration = Duration::from_millis(200);
const TAP_AGE: Duration = Duration::from_secs(5);
const MOUSE_UP: Duration = Duration::from_millis(500); // as long as the compositor holds the next finger
const ANSWERS: u32 = 2;

#[derive(Clone, Default)]
struct Target {
    link: String,
    image: String,
    editable: bool,
}

struct Tap {
    x: f64,
    y: f64,
    slop: f64,
    since: Instant,
}

struct Raised {
    pressed: u32,
    since: Instant,
    count: i32,
    x: f64,
    y: f64,
    answers: u32,
}

#[derive(Default)]
struct Hit {
    under: Target,
    tap: Option<Tap>,
    waiting: Option<(Instant, bool)>,
    down: Option<Instant>,
    fingers: u32,
    keyed: bool,
    spoke: bool,           // WebKit's target is of this press
    point: Option<Target>, // that target, once the finger moves on
    pressed: u32,
    asks: u64,
    held: Option<Target>,
    last_reported_target: (u32, String),
    click: Option<gtk::GestureClick>,
    taps: Vec<Raised>,
    unseen: u32, // taps handed to WebKit whose mouse release the page has not reported
    handed: Option<Instant>,
    taken: bool, // the page took this touch, so WebKit will not click
}

thread_local! {
    static HITS: RefCell<HashMap<u32, Hit>> = RefCell::new(HashMap::new());
}

fn with<T>(view: u32, f: impl FnOnce(&mut Hit) -> T) -> Option<T> {
    HITS.with(|m| m.borrow_mut().get_mut(&view).map(f))
}

fn unescaped(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|e| e.into_bytes().iter().map(|c| *c as char).collect())
}

fn judge(t: &Target) -> (u32, String) {
    let (link, image) = (named(&t.link), named(&t.image));
    let script = link.get(..11).is_some_and(|s| s.eq_ignore_ascii_case("javascript:"));
    if !link.is_empty() && !script {
        if !image.is_empty() {
            return (SRC_IMAGE_ANCHOR, image.to_owned());
        }
        for (start, kind) in [("geo:0,0?q=", GEO), ("tel:", PHONE), ("mailto:", EMAIL)] {
            if let Some(rest) = link.strip_prefix(start) {
                return (kind, unescaped(rest));
            }
        }
        return (SRC_ANCHOR, link.to_owned());
    }
    if link.is_empty() && !image.is_empty() {
        return (IMAGE, image.to_owned());
    }
    (if t.editable { EDIT_TEXT } else { UNKNOWN }, String::new())
}

fn tell(view: u32, t: &Target) {
    let now = judge(t);
    if with(view, |h| h.last_reported_target != now) == Some(true) {
        emit(EV_HIT, view, now.0, 0, &now.1);
        with(view, |h| h.last_reported_target = now);
    }
}

fn ask(s: &View, mode: u32, x: f64, y: f64) {
    let message = UserMessage::new("nepantla-hit", Some(&(mode, x, y).to_variant()));
    s.web.send_message_to_page(&message, gio::Cancellable::NONE, |_| {});
}

// Without JavaScript, the extension cannot observe focus events. Recheck focus after release because control
// messages can overtake queued clicks and key events.
fn look(view: u32, mode: u32) {
    if find(view).is_some_and(|s| !hears(&s)) {
        glib::timeout_add_local_once(SETTLE, move || {
            if let Some(s) = find(view) {
                ask(&s, mode, 0.0, 0.0);
            }
        });
    }
}

/// Skip the cancellation marker and synthetic motion to NEPANTLA_PTR_AWAY when forwarding events to WebKit.
pub(crate) fn input(view: u32, e: &gdk::Event) -> glib::Propagation {
    if e.downcast_ref::<gdk::ButtonEvent>().is_some_and(|b| b.button() == CANCEL) {
        if e.event_type() == gdk::EventType::ButtonPress {
            let pressed = with(view, |h| {
                h.tap = None;
                h.pressed
            });
            if let (Some(s), Some(t)) = (find(view), pressed) {
                ask(&s, ENDED, t as f64, 0.0);
            }
        }
        return glib::Propagation::Stop;
    }
    if e.event_type() == gdk::EventType::TouchEnd && e.time() == LOST {
        if let Some(s) = find(view) {
            with(view, |h| h.tap = None);
            layout::gestures::<gtk::Gesture>(&s.web).for_each(|g| g.reset());
        }
    }
    note(view, e);
    let away = e.event_type() == gdk::EventType::MotionNotify && e.position().is_some_and(|(x, _)| x <= AWAY);
    if away { glib::Propagation::Stop } else { glib::Propagation::Proceed }
}

fn note(view: u32, e: &gdk::Event) {
    use gdk::EventType::{ButtonPress, ButtonRelease, KeyPress, KeyRelease, MotionNotify, TouchBegin, TouchCancel, TouchEnd, TouchUpdate};
    match e.event_type() {
        ButtonPress | TouchBegin => {
            let (Some(s), Some((x, y))) = (find(view), e.position()) else { return };
            if e.event_type() == TouchBegin {
                let more = with(view, |h| {
                    h.fingers += 1;
                    h.fingers > 1
                });
                if more == Some(true) {
                    return still(&s);
                }
                layout::finger(&s, true, e.time());
            }
            let zoom = s.web.zoom_level().max(0.01);
            with(view, |h| {
                h.tap = Some(Tap { x, y, slop: SLOP * zoom, since: Instant::now() });
                h.waiting = None;
                h.down = Some(Instant::now());
                h.keyed = false;
                h.asks += 1;
                h.held = None;
                h.pressed = e.time();
                h.spoke = false;
                h.point = None;
                h.taken = false;
            });
            ask(&s, POINT, x / zoom, y / zoom);
        }
        MotionNotify | TouchUpdate => {
            let Some((x, y)) = e.position() else { return };
            if e.event_type() == TouchUpdate && find(view).is_some_and(|s| !hears(&s)) {
                layout::touched(view);
            }
            with(view, |h| {
                let moved = h.tap.as_ref().map_or(0.0, |t| (t.x - x).hypot(t.y - y));
                if moved > 0.0 && h.spoke {
                    h.waiting = None; // Discard the pending result once the pointer moves to another target.
                    if h.point.is_none() {
                        h.point = Some(h.under.clone());
                    }
                }
                if h.tap.as_ref().is_some_and(|t| moved > t.slop) {
                    h.tap = None;
                    h.waiting = None;
                    h.asks += 1;
                }
            });
        }
        ButtonRelease | TouchEnd | TouchCancel => {
            if e.event_type() != ButtonRelease {
                let more = with(view, |h| {
                    h.fingers = h.fingers.saturating_sub(1);
                    h.fingers > 0
                });
                if more != Some(false) {
                    return;
                }
                if let Some(s) = find(view) {
                    let slid = with(view, |h| h.tap.is_none()) == Some(true);
                    layout::finger(&s, false, u32::from(slid));
                }
                glib::idle_add_local_full(glib::Priority::HIGH, move || {
                    holds(view);
                    glib::ControlFlow::Break
                });
            }
            let done = with(view, |h| {
                h.down = None;
                h.waiting = h.waiting.filter(|w| w.1);
                let tapped = h.tap.as_ref().is_some_and(|t| t.since.elapsed() < LONG_PRESS);
                let focused = h.held.take().filter(|_| tapped);
                if focused.is_some() {
                    h.asks += 1;
                    h.waiting = None;
                }
                (tapped, focused)
            });
            let Some((tapped, focused)) = done else { return };
            if let Some(t) = focused {
                tell(view, &t);
            }
            look(view, if tapped { FOCUS } else { NOTE });
        }
        KeyPress => {
            with(view, |h| h.keyed = true);
        }
        KeyRelease => look(view, FOCUS),
        _ => {}
    }
}

/// Reuse the last target until WebKit reports a change. Notifications can arrive late or be omitted for an unchanged
/// target.
fn later(view: u32, asks: u64) {
    glib::timeout_add_local_once(QUIET, move || {
        let under = with(view, |h| {
            (h.asks == asks).then(|| {
                h.spoke = true;
                h.point.clone().unwrap_or_else(|| h.under.clone())
            })
        });
        if let Some(t) = under.flatten() {
            tell(view, &t);
        }
    });
}

fn same(a: u32, b: u32) -> bool {
    a.wrapping_sub(b).wrapping_add(NEAR) <= 2 * NEAR
}

pub(crate) fn answered(view: u32, v: Option<glib::Variant>) {
    let Some((mode, link, image, flags)) = v.and_then(|v| v.get::<(u32, String, String, u32)>()) else { return };
    if mode == RAISED {
        return tapped(view, flags);
    }
    if mode == ASKED {
        let answers = with(view, |h| {
            let tap = h.taps.iter_mut().find(|t| t.pressed == flags)?;
            tap.answers += 1;
            Some(tap.answers)
        });
        match answers.flatten() {
            Some(n) if n < ANSWERS => {
                glib::timeout_add_local_once(SETTLE, move || {
                    if let Some(s) = find(view) {
                        ask(&s, ASKED, f64::from(flags), 0.0);
                    }
                });
            }
            Some(_) => tapped(view, flags),
            None => {}
        }
        return;
    }
    if mode == HELD {
        let held = with(view, |h| {
            let held = h.down.is_some() && same(flags, h.pressed);
            if held {
                h.pressed = flags; // Use the page's timestamp to match the same press on release.
            }
            held
        });
        if held == Some(true) {
            emit(EV_HELD, view, 0, 0, "");
        }
        return;
    }
    let t = Target { link, image, editable: flags & EDITABLE != 0 };
    let unsure = flags & UNSURE != 0 && t.link.is_empty() && t.image.is_empty() && !t.editable;
    let blind = flags & BLIND != 0;
    let now = with(view, |h| {
        // WebKit moves focus on press, while Chromium waits for tap completion. Preserve the original target for
        // long presses.
        if mode == FOCUS {
            if !(blind && !h.keyed) && h.down.is_some_and(|d| d.elapsed() < PRESS_FOCUS) {
                h.held = Some(t);
                return None;
            }
            if blind && !h.keyed {
                return None;
            }
            h.waiting = None;
            h.asks += 1;
            return Some(t);
        }
        h.waiting = (unsure && h.tap.is_some() && (blind || h.down.is_some())).then(|| (Instant::now(), blind));
        if unsure {
            if h.spoke {
                return Some(h.point.clone().unwrap_or_else(|| h.under.clone()));
            }
            later(view, h.asks);
        }
        Some(t)
    });
    if let Some(t) = now.flatten() {
        tell(view, &t);
    }
}

pub(crate) fn still(s: &View) {
    with(s.id, |h| h.tap = None);
    for g in layout::gestures::<gtk::GestureClick>(&s.web).filter(|g| g.is_touch_only()) {
        g.reset();
    }
}

pub(crate) fn caught(s: &View, pressed: u32) {
    if with(s.id, |h| same(pressed, h.pressed)) == Some(true) {
        still(s);
    }
    with(s.id, |h| h.taps.retain(|t| !same(pressed, t.pressed)));
    holds(s.id);
}

fn holds(view: u32) {
    if let Some(on) = with(view, |h| !h.taps.is_empty() || lifting(h)) {
        emit(EV_HOLDS, view, u32::from(on), 0, "");
    }
}

fn lifting(h: &Hit) -> bool {
    h.unseen > 0 && h.handed.is_some_and(|t| t.elapsed() < MOUSE_UP)
}

pub(crate) fn released(view: u32) {
    let last = with(view, |h| {
        let live = lifting(h);
        h.unseen = h.unseen.saturating_sub(1);
        live && h.unseen == 0
    });
    if last == Some(true) {
        holds(view);
    }
}

pub(crate) fn taken(view: u32) {
    let live = with(view, |h| {
        h.taken = true;
        std::mem::take(&mut h.unseen) > 0
    });
    if live == Some(true) {
        holds(view);
    }
}

pub(crate) fn long_press(s: &View, taken: bool) {
    let at = with(s.id, |h| h.tap.as_ref().map(|t| (t.x, t.y))).flatten();
    still(s);
    if let Some((x, y)) = at.filter(|_| !taken && hears(s)) {
        let zoom = s.web.zoom_level().max(0.01);
        ask(s, MENU, x / zoom, y / zoom);
    }
}

fn hold_taps(view: u32, web: &webkit6::WebView) {
    let Some(click) = layout::gestures::<gtk::GestureClick>(web).find(|g| g.is_touch_only()) else { return };
    hold(&click, true);
    let own = gtk::GestureClick::builder().touch_only(true).build();
    own.connect_released(move |_, count, x, y| {
        let pressed = with(view, |h| {
            h.taps.push(Raised { pressed: h.pressed, since: Instant::now(), count, x, y, answers: 0 });
            h.pressed
        });
        let Some(pressed) = pressed else { return };
        match find(view) {
            Some(s) if hears(&s) => ask(&s, ASKED, f64::from(pressed), 0.0),
            _ => tapped(view, pressed),
        }
    });
    web.add_controller(own);
    with(view, |h| h.click = Some(click));
}

fn hold(click: &gtk::GestureClick, on: bool) {
    let change = if on { gobj::g_signal_handlers_block_matched } else { gobj::g_signal_handlers_unblock_matched };
    let none = std::ptr::null_mut::<std::ffi::c_void>();
    unsafe {
        let signal = gobj::g_signal_lookup(c"released".as_ptr(), click.type_().into_glib());
        change(click.as_ptr().cast(), gobj::G_SIGNAL_MATCH_ID, signal, 0, none.cast(), none, none);
    }
}

fn tapped(view: u32, pressed: u32) {
    let ready = with(view, |h| {
        let last = h.taps.iter().rposition(|t| same(pressed, t.pressed))?;
        Some((h.click.clone()?, h.taps.drain(..=last).collect::<Vec<_>>()))
    });
    let Some((click, taps)) = ready.flatten() else { return };
    let mut handed = 0;
    for t in taps.into_iter().filter(|t| t.since.elapsed() < TAP_AGE) {
        hold(&click, false);
        click.emit_by_name::<()>("released", &[&t.count, &t.x, &t.y]);
        hold(&click, true);
        handed += 1;
    }
    // WebKit sends the press and the release one at a time, so a finger let go now could scroll the page between them.
    if handed > 0 && find(view).is_some_and(|s| hears(&s)) {
        with(view, |h| {
            if !h.taken {
                h.unseen = if lifting(h) { h.unseen } else { 0 } + handed;
                h.handed = Some(Instant::now());
            }
        });
    }
    holds(view);
}

pub(crate) fn watch(view: u32, web: &webkit6::WebView) {
    HITS.with(|m| m.borrow_mut().entry(view).or_default().under = Target::default());
    hold_taps(view, web);
    web.connect_mouse_target_changed(move |_, r, _| {
        let short = |s: String| if s.len() > MAX_URL { String::new() } else { s };
        let under = Target { link: short(text(r.link_uri())), image: short(text(r.image_uri())), editable: r.context_is_editable() };
        let late = with(view, |h| {
            h.under = under.clone();
            h.spoke = true;
            h.waiting.is_some_and(|(t, _)| t.elapsed() < LATE)
        });
        if late == Some(true) {
            tell(view, &under);
        }
    });
}

pub(crate) fn left(view: u32) {
    let had = with(view, |h| {
        let had = !h.taps.is_empty() || lifting(h);
        h.taps.clear();
        h.unseen = 0;
        had
    });
    if had == Some(true) {
        holds(view);
    }
}

pub(crate) fn closed(view: u32) {
    HITS.with(|m| m.borrow_mut().remove(&view));
}
