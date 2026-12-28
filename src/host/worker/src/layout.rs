// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use crate::{View, emit, emit_bytes, find, hears};
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use webkit6::prelude::*;
use webkit6::{UserContentInjectedFrames, UserMessage, UserStyleLevel, UserStyleSheet};

const EV_VIEW: u32 = 32;
const EV_FULL_SCREEN: u32 = 33;
const EV_BEYOND: u32 = 34;
const EV_TOUCHED: u32 = 35;
const SET_WIDE: u32 = 1 << 13;
const SET_OVERVIEW: u32 = 1 << 14;
const SET_PINCH: u32 = 1 << 15;
const SET_NATURAL: u32 = 1 << 19;
const LOOK: u32 = 0;
const SCROLL: u32 = 1;
const FINGER: u32 = 2;
const NATURAL: u32 = 3;
const AGAIN: u32 = 4;
const LEAVE: u32 = 5;
const PART: u32 = 6;
const BACK: u32 = 7;
const COUNT: u32 = 9;
const CAUGHT: u32 = 0;
const BEYOND: u32 = 1;
const RELEASED: u32 = 4;
const TAKEN: u32 = 5;
const COUNTED: u32 = 6;
const FALLBACK: f64 = 980.0;
const LEAST: f64 = 0.25;
const MOST: f64 = 5.0;
const TRIES: u32 = 3;
const PAUSE: Duration = Duration::from_millis(200);
const BARS: &str = ":root{scrollbar-width:none!important}";
const SETTLED: [u64; 3] = [60, 130, 240];
const FLUSHED: Duration = Duration::from_millis(1);
const LATEST: Duration = Duration::from_secs(2);
const SOON: Duration = Duration::from_millis(250);
const SLACK: i32 = 2;

#[derive(Clone, Copy, Default, PartialEq)]
enum Width {
    #[default]
    Auto,
    Device,
    Fixed(f64),
}

#[derive(Clone, Copy, PartialEq)]
struct Meta {
    width: Width,
    start: Option<f64>,
    least: Option<f64>,
    most: Option<f64>,
    zooms: bool,
}

impl Default for Meta {
    fn default() -> Self {
        Meta { width: Width::Auto, start: None, least: None, most: None, zooms: true }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Rules {
    wide: bool,
    overview: bool,
    pinch: bool,
    natural: bool,
    start: Option<f64>,
}

struct Shape {
    width: f64,
    start: f64,
    least: f64,
    most: f64,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Spot {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) scale: f64,
}

struct Page {
    x: f64,
    y: f64,
    scale: f64,
    width: f64,
    height: f64,
    serial: u32,
    turn: u32,
    placed: u32,
}

struct Layout {
    density: f64,
    percent: u32,
    rules: Rules,
    meta: Meta,
    page: Option<Page>,
    asked: f64,
    touched: bool,
    whole: Option<f64>,
    turn: u32,
    tries: u32,
    size: (i32, i32),
    serial: u32,
    sent: u32,
    said: [i32; 10],
    part: (u32, i32),
    looked: Option<Instant>,
    waiting: bool,
    back: Option<Spot>,
    sure: bool,
    shown: u32,
    due: bool,
    wanted: Option<i32>,
    round: u32,
    turns: u32,
}

thread_local! {
    static LAYOUTS: RefCell<HashMap<u32, Layout>> = RefCell::default();
}

fn with<T>(view: u32, f: impl FnOnce(&mut Layout) -> T) -> T {
    LAYOUTS.with(|m| {
        f(m.borrow_mut().entry(view).or_insert_with(|| Layout {
            density: 1.0,
            percent: 0,
            rules: Rules::default(),
            meta: Meta { width: Width::Device, ..Meta::default() },
            page: None,
            asked: 1.0,
            touched: false,
            whole: None,
            turn: 0,
            tries: 0,
            size: (0, 0),
            serial: 0,
            sent: 0,
            said: [0; 10],
            part: (0, 0),
            looked: None,
            waiting: false,
            back: None,
            sure: false,
            shown: 0,
            due: false,
            wanted: None,
            round: 0,
            turns: 0,
        }))
    })
}

fn number(text: &str) -> Option<f64> {
    let end = text.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || *i == 0 && matches!(c, '+' | '-'))).map_or(text.len(), |(i, _)| i);
    text[..end].parse().ok()
}

fn factor(text: &str) -> Option<f64> {
    match text {
        "yes" => Some(1.0),
        "device-width" | "device-height" => Some(10.0),
        _ => Some(number(text).unwrap_or(0.0)).filter(|n| *n >= 0.0),
    }
    .map(|n| n.clamp(0.1, 10.0))
}

fn read(content: &str) -> Meta {
    let mut meta = Meta::default();
    let text = content.to_ascii_lowercase();
    let space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0');
    let gap = |c: char| space(c) || matches!(c, ',' | '=');
    let mut rest = text.trim_start_matches(gap);
    while !rest.is_empty() {
        let (name, after) = rest.split_at(rest.find(gap).unwrap_or(rest.len()));
        let value = after.trim_start_matches(|c: char| !matches!(c, ',' | '='));
        let value = value.trim_start_matches(|c: char| c == '=' || space(c));
        let (value, after) = value.split_at(value.find(gap).unwrap_or(value.len()));
        rest = after.trim_start_matches(gap);
        match name {
            "width" if matches!(value, "device-width" | "device-height") => meta.width = Width::Device,
            "width" => meta.width = number(value).filter(|n| *n >= 0.0).map_or(meta.width, |n| Width::Fixed(n.clamp(1.0, 10000.0))),
            "initial-scale" => meta.start = factor(value),
            "minimum-scale" => meta.least = factor(value),
            "maximum-scale" => meta.most = factor(value),
            "user-scalable" => {
                meta.zooms = match value {
                    "yes" | "device-width" | "device-height" => true,
                    _ => number(value).is_some_and(|n| n.abs() >= 1.0),
                }
            }
            _ => {}
        }
    }
    meta
}

fn shape(meta: &Meta, rules: &Rules, view: f64, content: f64) -> Shape {
    let most = match (meta.least, meta.most) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (_, b) => b,
    };
    let clamp = |v: f64| meta.least.unwrap_or(0.0).max(v.min(most.unwrap_or(f64::MAX)));
    let asked = meta.start.map(clamp);
    let extent = asked.or(most).map(|z| view / most.map_or(z, |m| z.min(m)));
    let mut width = match (meta.width, extent) {
        (Width::Auto, Some(e)) if asked.is_some() => e,
        (Width::Auto, e) => FALLBACK.max(e.unwrap_or(0.0)),
        (Width::Device, e) => view.max(e.unwrap_or(0.0)),
        (Width::Fixed(w), e) => w.max(e.unwrap_or(0.0)),
    };
    let (mut start, mut least, mut most) = (asked, meta.least, most);
    if !meta.zooms {
        let locked = asked.unwrap_or_else(|| clamp(view / width));
        (least, most) = (Some(locked), Some(locked));
    }
    let whole = meta.start.is_none();
    if !rules.overview && whole && (meta.width == Width::Auto || meta.width == Width::Device || rules.wide) {
        start = Some(1.0);
    }
    if rules.wide {
        if meta.width == Width::Auto && meta.start != Some(1.0) {
            width = FALLBACK;
        }
    } else {
        let small = meta.start.is_none_or(|z| z < 1.0);
        width = view / asked.filter(|_| !small || meta.width == Width::Device).unwrap_or(1.0);
        let mut first = 1.0;
        if let Some(app) = rules.start.filter(|_| meta.width == Width::Device || meta.width == Width::Auto && whole) {
            width /= app;
            first = app;
        }
        if small {
            start = Some(first);
            least = least.map(|l| l.min(first));
            most = most.map(|m| m.max(first));
        }
    }
    let least = least.unwrap_or(LEAST).min(rules.start.unwrap_or(f64::MAX)).max(view / content.max(width));
    let most = most.unwrap_or(MOST).max(least);
    Shape { width, start: rules.start.or(start).unwrap_or(least).clamp(least, most), least, most }
}

fn send(s: &View, mode: u32, x: f64, y: f64, serial: u32) {
    let message = UserMessage::new("nepantla-view", Some(&(mode, x, y, serial).to_variant()));
    s.web.send_message_to_page(&message, gio::Cancellable::NONE, |_| {});
}

fn magnification(web: &webkit6::WebView) -> f64 {
    web.find_property("magnification").map_or(1.0, |_| web.property("magnification"))
}

fn magnify(web: &webkit6::WebView, m: f64) -> bool {
    let able = web.find_property("magnification").is_some();
    if able {
        web.set_property("magnification", m);
    }
    able
}

fn apply(s: &View, seen: Option<f64>) {
    let (across, zoom) = (f64::from(s.web.width()), s.web.zoom_level());
    if across <= 0.0 {
        return;
    }
    let (level, scale, pinch, again) = with(s.id, |l| {
        let shape = shape(&l.meta, &l.rules, across / l.density, l.page.as_ref().map_or(0.0, |p| p.width));
        let level = across / shape.width;
        let now = match (&l.page, &l.back) {
            (None, Some(b)) => b.scale,
            (p, _) => p.as_ref().map_or(l.asked, |p| p.scale) * level / l.density,
        };
        let want = if l.touched { now.clamp(shape.least, shape.most) } else { shape.start };
        let scale = want * l.density / level;
        let scale = if l.whole.is_some() || (scale - 1.0).abs() < 0.004 { 1.0 } else { scale };
        let again = seen.is_some_and(|m| (m - scale).abs() > 0.002 * scale) && l.tries < TRIES;
        l.tries += u32::from(again);
        l.asked = scale;
        (level, scale, l.rules.pinch && l.whole.is_none() && shape.most > shape.least + 0.001, again)
    });
    let mut moved = (level - zoom).abs() > 0.0005;
    if moved {
        s.web.set_zoom_level(level);
        s.kept.borrow_mut().zoom = level;
        crate::fonts(s);
    }
    let same = (scale - magnification(&s.web)).abs() < 0.0005;
    if again && same {
        magnify(&s.web, scale * 1.001);
    }
    if again || !same {
        moved |= magnify(&s.web, scale);
        keep(s, scale, false);
    }
    pinching(&s.web, pinch);
    if moved || seen.is_none() { order(s.id) } else { tell(s) }
}

fn keep(s: &View, scale: f64, centered: bool) {
    let (across, down, level) = (f64::from(s.web.width()), f64::from(s.web.height()), s.web.zoom_level());
    let to = with(s.id, |l| {
        let p = l.page.as_ref()?;
        let half = if centered { (1.0 / p.scale - 1.0 / scale) / level / 2.0 } else { 0.0 };
        let (x, y) = ((p.x + across * half).max(0.0), (p.y + down * half).max(0.0));
        (x > 0.0 || y > 0.0).then_some((nearest(x, level * scale), nearest(y, level * scale), l.sent))
    });
    if let Some((x, y, serial)) = to {
        send(s, SCROLL, x, y, serial);
    }
}

pub(crate) fn gestures<T: IsA<gtk::EventController> + IsA<glib::Object>>(web: &webkit6::WebView) -> impl Iterator<Item = T> {
    let list = web.observe_controllers();
    (0..list.n_items()).filter_map(move |i| list.item(i).and_downcast::<T>())
}

fn pinching(web: &webkit6::WebView, on: bool) {
    let phase = if on { gtk::PropagationPhase::Bubble } else { gtk::PropagationPhase::None };
    for g in gestures::<gtk::GestureZoom>(web).filter(|g| g.propagation_phase() != phase) {
        g.set_propagation_phase(phase);
    }
}

fn tell(s: &View) {
    let level = s.web.zoom_level();
    let (across, down) = (f64::from(s.web.width()), f64::from(s.web.height()));
    let said = with(s.id, |l| {
        let p = l.page.as_ref()?;
        let shape = shape(&l.meta, &l.rules, across / l.density, p.width);
        let pixels = level * p.scale;
        let fit = |at: f64, all: f64, view: f64| {
            let all = if (all * pixels - view).abs() < pixels { view } else { all * pixels };
            let last = (all - view).max(0.0);
            let at = if last - at * pixels < pixels { last } else { at * pixels };
            (at.round() as i32, all.round() as i32)
        };
        let ((x, w), (y, h)) = (fit(p.x, p.width, across), fit(p.y, p.height, down));
        let part = |v: f64| (v as f32).to_bits() as i32;
        let least = if (pixels - shape.least * l.density).abs() < 0.004 * pixels { pixels } else { shape.least * l.density };
        let serial = if p.serial < l.sent { p.serial } else { l.serial };
        let now = [x, y, w, h, p.height.ceil() as i32, part(pixels), part(least), part(shape.most * l.density), serial as i32, l.shown as i32];
        (now != l.said).then(|| {
            l.said = now;
            now
        })
    });
    if let Some(v) = said {
        let rest: Vec<u8> = v[2..].iter().flat_map(|n| n.to_le_bytes()).collect();
        emit_bytes(EV_VIEW, s.id, v[0] as u32, v[1] as u32, &rest);
    }
}

impl Layout {
    fn start(&self) -> Option<f64> {
        (self.percent > 0).then(|| f64::from(self.percent) / 100.0 / self.density)
    }
}

pub(crate) fn density(s: &View, density: f64) {
    with(s.id, |l| {
        l.density = density.max(0.1);
        l.rules.start = l.start();
    });
    apply(s, None);
}

pub(crate) fn set(s: &View, flags: u32, percent: u32) {
    let (changed, natural) = with(s.id, |l| {
        let on = |bit: u32| flags & bit != 0;
        l.percent = percent;
        let start = l.start();
        let rules = Rules { wide: on(SET_WIDE), overview: on(SET_OVERVIEW), pinch: on(SET_PINCH), natural: on(SET_NATURAL), start };
        let was = std::mem::replace(&mut l.rules, rules);
        if (was.start, was.wide, was.overview) != (start, rules.wide, rules.overview) {
            l.touched = false;
        }
        (was != rules, (was.natural != rules.natural).then_some(rules.natural))
    });
    if let Some(on) = natural {
        send(s, NATURAL, f64::from(u8::from(on)), 0.0, 0);
    }
    if changed {
        apply(s, None);
    }
}

pub(crate) fn part(s: &View, height: u32, y: i32) {
    let drawn = s.web.height() * s.web.scale_factor();
    with(s.id, |l| {
        (l.shown, l.due) = (0, false);
        l.part = (height, y);
        l.wanted = (height != 0 && height as i32 != drawn).then_some(height as i32);
    });
    place(s);
}

fn place(s: &View) {
    let ((height, y), scale) = with(s.id, |l| {
        l.round = l.round.wrapping_add(1);
        (l.part, l.page.as_ref().map_or(l.asked, |p| p.scale))
    });
    let pixels = s.web.zoom_level() * scale;
    send(s, PART, f64::from(height) / pixels, whole(y, pixels), height);
    if height != 0 && !hears(s) {
        let id = s.id;
        SETTLED.into_iter().for_each(|ms| drop(glib::timeout_add_local_once(Duration::from_millis(ms), move || look(id))));
    }
}

pub(crate) fn scroll(s: &View, x: i32, y: i32, serial: u32) {
    let scale = with(s.id, |l| {
        l.serial = serial;
        l.sent = serial;
        l.back = None;
        l.page.as_ref().map_or(l.asked, |p| p.scale)
    });
    let pixels = s.web.zoom_level() * scale;
    send(s, SCROLL, whole(x, pixels), whole(y, pixels), serial);
}

fn nearest(at: f64, pixels: f64) -> f64 {
    whole((at * pixels).round() as i32, pixels)
}

fn whole(at: i32, pixels: f64) -> f64 {
    let low = (f64::from(at) / pixels).floor();
    let far = |n: f64| ((n * pixels).trunc() - f64::from(at)).abs();
    if far(low + 1.0) < far(low) { low + 1.0 } else { low }
}

pub(crate) fn scale(s: &View, by: f64) {
    let (across, level) = (f64::from(s.web.width()), s.web.zoom_level());
    let want = with(s.id, |l| {
        let p = l.page.as_ref()?;
        let shape = shape(&l.meta, &l.rules, across / l.density, p.width);
        let now = if p.turn == l.turn { p.scale } else { l.asked } * level / l.density;
        l.touched = true;
        l.asked = (now * by).clamp(shape.least, shape.most) * l.density / level;
        Some(l.asked)
    });
    if let Some(m) = want {
        magnify(&s.web, m);
        keep(s, m, true);
        order(s.id);
    }
}

pub(crate) fn heard(s: &View, name: &str, v: Option<glib::Variant>) {
    match name {
        "nepantla-viewport" => {
            let Some((text, first, again)) = v.and_then(|v| v.get::<(String, bool, bool)>()) else { return };
            let (natural, part) = with(s.id, |l| {
                l.meta = read(&text);
                l.tries = 0;
                l.page = None;
                if !first || !again && !l.sure {
                    l.back = None;
                }
                l.touched = l.back.is_some();
                if first {
                    l.sent = 0;
                }
                (first && l.rules.natural, first && l.part.0 != 0)
            });
            if natural {
                send(s, NATURAL, 1.0, 0.0, 0);
            }
            apply(s, None);
            if part {
                with(s.id, |l| l.wanted = None);
                place(s);
            }
        }
        "nepantla-finger" => match v.and_then(|v| v.get::<(u32, f64, f64)>()) {
            Some((CAUGHT, pressed, _)) => crate::hit::caught(s, pressed as u32),
            Some((BEYOND, x, y)) => emit(EV_BEYOND, s.id, x as i32 as u32, y as i32 as u32, ""),
            Some((RELEASED, ..)) => crate::hit::released(s.id),
            Some((TAKEN, ..)) => crate::hit::taken(s.id),
            Some((COUNTED, serial, first)) => crate::visual::counted(s, serial as u32, first != 0.0),
            Some(_) => touched(s.id),
            None => {}
        },
        _ => {
            let Some((x, y, scale, width, height, serial, turn, placed)) = v.and_then(|v| v.get::<(f64, f64, f64, f64, f64, u32, u32, u32)>()) else { return };
            let same = with(s.id, |l| {
                if turn != l.turn {
                    return None;
                }
                let same = l.page.as_ref().is_some_and(|p| p.width == width && p.scale == scale);
                l.page = Some(Page { x, y, scale, width, height, serial, turn, placed });
                Some(same)
            });
            match same {
                Some(true) => tell(s),
                Some(false) => apply(s, Some(scale)),
                None => return,
            }
            let turns = crate::drawn::turns(&s.web);
            let (back, due) = with(s.id, |l| {
                let Some(p) = l.page.as_ref() else { return (None, None) };
                let due = (p.placed != 0 && p.placed != l.shown && !l.due).then_some((p.placed, l.round, l.wanted.is_some()));
                if due.is_some() {
                    (l.due, l.turns) = (true, turns);
                }
                if p.placed == 0 {
                    (l.shown, l.due) = (0, false);
                }
                (if p.turn == l.turn { l.back.take() } else { None }, due)
            });
            if let Some(b) = back.filter(|b| b.x > 0.0 || b.y > 0.0) {
                let pixels = s.web.zoom_level() * scale;
                send(s, BACK, nearest(b.x, pixels), nearest(b.y, pixels), 0);
            }
            if let Some((placed, round, grows)) = due {
                let id = s.id;
                s.web.queue_draw();
                glib::timeout_add_local_once(if grows { LATEST } else { SOON }, move || shown(id, placed, round));
            }
        }
    }
}

pub(crate) fn spot(s: &View) -> Option<Spot> {
    let level = s.web.zoom_level();
    with(s.id, |l| l.page.as_ref().map(|p| Spot { x: p.x, y: p.y, scale: l.whole.unwrap_or(p.scale) * level / l.density }))
}

pub(crate) fn returns(s: &View, spot: Option<Spot>, sure: bool) {
    with(s.id, |l| (l.back, l.sure) = (spot.filter(|b| b.scale > 0.0), sure));
}

pub(crate) fn touched(view: u32) {
    emit(EV_TOUCHED, view, 0, 0, "");
}

pub(crate) fn finger(s: &View, down: bool, about: u32) {
    send(s, FINGER, f64::from(u8::from(down)), f64::from(about), 0);
}

fn look(view: u32) {
    let Some(s) = find(view) else { return };
    let turn = with(view, |l| {
        l.looked = Some(Instant::now());
        l.waiting = false;
        l.turn
    });
    send(&s, LOOK, 0.0, 0.0, turn);
}

fn order(view: u32) {
    with(view, |l| l.turn += 1);
    look(view);
}

fn shown(view: u32, placed: u32, round: u32) {
    let Some(s) = find(view) else { return };
    let done = with(view, |l| {
        let done = l.due && l.round == round && l.page.as_ref().is_some_and(|p| p.placed == placed);
        if done {
            (l.shown, l.due) = (placed, false);
        }
        done
    });
    if done {
        tell(&s);
    }
}

fn painted(view: u32) {
    let Some(s) = find(view) else { return };
    let (drawn, turns) = (crate::drawn::height(&s.web), crate::drawn::turns(&s.web));
    let ready = with(view, |l| {
        let fits = l.wanted.map_or(turns != l.turns, |h| drawn.is_some_and(|d| (d - h).abs() <= SLACK));
        l.page.as_ref().filter(|_| l.due && fits).map(|p| (p.placed, l.round))
    });
    if let Some((placed, round)) = ready {
        glib::timeout_add_local_once(FLUSHED, move || shown(view, placed, round));
    }
    let since = with(view, |l| (!l.waiting).then(|| l.looked.map_or(PAUSE, |t| t.elapsed())));
    let Some(since) = since else { return };
    if !hears(&s) || since >= PAUSE {
        look(view);
        return;
    }
    with(view, |l| l.waiting = true);
    glib::timeout_add_local_once(PAUSE - since, move || look(view));
}

pub(crate) fn count(s: &View, id: u32) {
    send(s, COUNT, 0.0, 0.0, id);
}

pub(crate) fn leave(s: &View) {
    send(s, LEAVE, 0.0, 0.0, 0);
}

fn full_screen(id: u32, on: bool) {
    if on {
        with(id, |l| l.whole = l.whole.or(Some(l.asked)));
    } else {
        fallen(id);
    }
    emit(EV_FULL_SCREEN, id, u32::from(on), 0, "");
    if let Some(s) = find(id) {
        apply(&s, None);
    }
}

pub(crate) fn fallen(view: u32) -> bool {
    with(view, |l| {
        let whole = l.whole.take();
        if let (Some(m), Some(p)) = (whole, l.page.as_mut()) {
            p.scale = m;
        }
        whole.is_some()
    })
}

pub(crate) fn watch(s: &View) {
    let id = s.id;
    if let Some(manager) = s.web.user_content_manager() {
        manager.add_style_sheet(&UserStyleSheet::new(BARS, UserContentInjectedFrames::TopFrame, UserStyleLevel::User, &[], &[]));
    }
    pinching(&s.web, false);
    for g in gestures::<gtk::GestureLongPress>(&s.web) {
        g.set_propagation_phase(gtk::PropagationPhase::None);
    }
    s.web.connect_context_menu(|_, _, _| true);
    for (name, on) in [("enter-fullscreen", true), ("leave-fullscreen", false)] {
        s.web.connect_local(name, false, move |_| {
            full_screen(id, on);
            Some(false.to_value())
        });
    }
    if s.opened {
        send(s, AGAIN, 0.0, 0.0, 0);
    }
    if s.web.find_property("magnification").is_some() {
        s.web.connect_notify_local(Some("magnification"), move |_, _| look(id));
    }
    for g in gestures::<gtk::GestureZoom>(&s.web) {
        g.connect_scale_changed(move |_, _| with(id, |l| l.touched = true));
    }
}

pub(crate) fn follow(id: u32, win: &gtk::Window) {
    let Some(surface) = win.surface() else { return };
    surface.connect_layout(move |_, _, _| {
        glib::idle_add_local_once(move || {
            let Some(s) = find(id) else { return };
            let size = (s.web.width(), s.web.height());
            if with(id, |l| std::mem::replace(&mut l.size, size)) != size {
                apply(&s, None);
            }
        });
    });
    surface.frame_clock().connect_after_paint(move |_| painted(id));
}

pub(crate) fn closed(view: u32) {
    LAYOUTS.with(|m| m.borrow_mut().remove(&view));
}
