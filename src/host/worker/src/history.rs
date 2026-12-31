// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use webkit6::prelude::*;
use webkit6::{BackForwardListItem, WebView, WebViewSessionState};

use crate::layout::{self, Spot};
use crate::{EV_ENTRY, EV_HISTORY, EV_SAME, EV_STATE, View, emit, emit_bytes, find, mixed, navigating, overtakes, same_uri, supply, source, traffic};

const STATE: &str = "(qa(s(ssssasmayxx(ii)dm(sa(uaysxmxmds))av)mtu)mu)";
const FORM: &str = "application/x-www-form-urlencoded";
const FIRST_TRY: &str = "data:nepantla-post";
const SAVED: &str = "(ayua(ssss)a(is(ddd)))";
const SKIP: u32 = 1;
const SHOWN: u32 = 2;
const ORIGINAL: u32 = 4;
const MAX_URI: usize = 56 * 1024;
const MAX_TITLE: usize = 4 * 1024;
const PART: usize = 60_000;
const CHILDREN: usize = 11;
const MAX_SAVED: usize = 32 * 1024 * 1024;

thread_local! {
    static NEXT_NUMBER: Cell<i64> = const { Cell::new(1 << 20) };
}

pub struct Page {
    pub html: String,
    pub base: String,
    pub mime: String,
    pub history: String,
}

impl Page {
    pub fn own(&self) -> String {
        format!("data:{};charset=utf-8;base64,", self.mime)
    }

    fn body(&self) -> Cow<'_, str> {
        if self.mime != "text/plain" {
            return Cow::Borrowed(&self.html);
        }
        let text = glib::markup_escape_text(&self.html);
        Cow::Owned(format!("<pre style=\"word-wrap: break-word; white-space: pre-wrap;\">{text}</pre>"))
    }

    fn shown(&self) -> String {
        if self.history.is_empty() {
            "about:blank".to_owned()
        } else if glib::Uri::is_valid(&self.history, glib::UriFlags::NONE).is_ok() {
            self.history.clone()
        } else {
            self.own()
        }
    }
}

#[derive(Clone, Default)]
struct Note {
    page: Option<Rc<Page>>,
    skip: bool,
    title: Option<String>,
    original: Option<String>,
    spot: Option<Spot>,
}

struct Entry {
    item: BackForwardListItem,
    note: Note,
    document: i64,
    sequence: i64,
    fresh: bool,
}

impl Entry {
    fn title(&self) -> String {
        self.note.title.clone().unwrap_or_else(|| self.item.title().map(|t| t.to_string()).unwrap_or_default())
    }
}

struct Before {
    state: glib::Variant,
    notes: Vec<Note>,
    current: usize,
}

struct Plan {
    uri: String,
    page: Option<Rc<Page>>,
    at: Option<usize>,
    before: Option<Before>,
    original: Option<String>,
    spot: Option<Spot>,
}

#[derive(Default)]
pub struct History {
    entries: Vec<Entry>,
    current: Option<usize>,
    live: Option<BackForwardListItem>,
    sent: Vec<(u32, String)>,
    last_reported_position: Option<(i32, usize)>,
    plans: VecDeque<Plan>,
    touched: bool,
}

fn list(web: &WebView) -> (Vec<BackForwardListItem>, Option<usize>) {
    let Some(l) = web.back_forward_list().filter(|l| l.current_item().is_some()) else { return (Vec::new(), None) };
    let (back, forward) = (l.back_list().len() as i32, l.forward_list().len() as i32);
    ((-back..=forward).filter_map(|i| l.nth_item(i)).collect(), Some(back as usize))
}

fn state(web: &WebView, items: usize) -> Option<glib::Variant> {
    let bytes = web.session_state()?.serialize()?;
    let v = glib::Variant::from_bytes_with_type(&bytes, glib::VariantTy::new(STATE).ok()?);
    (v.is_normal_form() && v.child_value(1).n_children() == items).then_some(v)
}

fn arrange(web: &WebView, v: &glib::Variant, items: Vec<glib::Variant>, current: usize) {
    let items = glib::Variant::array_from_iter_with_type(v.child_value(1).type_().element(), items);
    let current = glib::Variant::from_some(&(current as u32).to_variant());
    let whole = glib::Variant::tuple_from_iter([v.child_value(0), items, current]);
    web.restore_session_state(&WebViewSessionState::new(&whole.data_as_bytes()));
}

fn cut(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn refresh(s: &View) -> Option<usize> {
    let (items, current) = list(&s.web);
    let numbers = state(&s.web, items.len()).map(|v| v.child_value(1));
    let mut h = s.history.borrow_mut();
    let committed = h.current.and_then(|i| h.entries.get(i)).map(|e| e.item.clone());
    let mut old = std::mem::take(&mut h.entries);
    h.entries = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let (document, sequence) = numbers
                .as_ref()
                .map(|n| self::numbers(&n.child_value(i)))
                .unwrap_or((0, i as i64));
            match old.iter().position(|e| e.item == item) {
                Some(k) => Entry { document, sequence, ..old.swap_remove(k) },
                None => Entry { item, note: Note::default(), document, sequence, fresh: true },
            }
        })
        .collect();
    h.current = committed.and_then(|c| h.entries.iter().position(|e| e.item == c));
    current
}

/// Takes the app's request for this address out of the plans.
fn asked(h: &mut History, uri: &str) -> bool {
    let i = h.plans.iter().position(|p| p.page.is_none() && same_uri(&p.uri, uri));
    i.is_some_and(|i| h.plans.drain(..=i).next_back().is_some())
}

fn pass_over(h: &mut History, document: i64, but: usize) {
    if h.touched {
        return;
    }
    for (_, e) in h.entries.iter_mut().enumerate().filter(|(i, e)| *i != but && e.document == document) {
        e.note.skip = true;
    }
}

fn send(s: &View) {
    let mut h = s.history.borrow_mut();
    let now: Vec<(u32, String)> = h
        .entries
        .iter()
        .map(|e| {
            let uri = e.item.uri().map(|u| u.to_string()).unwrap_or_default();
            let (own, shown, original) = match &e.note.page {
                Some(p) => (p.own(), p.shown(), None),
                None => (uri, String::new(), e.note.original.clone().or_else(|| e.item.original_uri().map(|u| u.to_string()))),
            };
            let mut flags = if e.note.skip { SKIP } else { 0 };
            let mut text = cut(&own, MAX_URI).to_owned();
            if e.note.page.is_none() || shown == own {
                flags |= SHOWN;
            } else {
                text = format!("{text}\0{}", cut(&shown, MAX_TITLE));
            }
            match original.filter(|o| *o != own && o.len() <= MAX_TITLE) {
                Some(o) => text = format!("{text}\0{o}"),
                None => flags |= ORIGINAL,
            }
            (flags, format!("{text}\0{}", cut(&e.title(), MAX_TITLE)))
        })
        .collect();
    let mut any = false;
    for (i, e) in now.iter().enumerate() {
        if h.sent.get(i) != Some(e) {
            emit(EV_ENTRY, s.id, i as u32, e.0, &e.1);
            any = true;
        }
    }
    let position_summary = (h.current.map_or(-1, |c| c as i32), now.len());
    if any || h.last_reported_position != Some(position_summary) {
        emit(EV_HISTORY, s.id, position_summary.0 as u32, position_summary.1 as u32, "");
    }
    h.sent = now;
    h.last_reported_position = Some(position_summary);
}

fn moved(s: &View, through: bool, again: bool) {
    let uri = {
        let h = s.history.borrow();
        let Some(e) = h.current.and_then(|c| h.entries.get(c)) else { return };
        match &e.note.page {
            Some(p) if through => p.base.clone(),
            Some(p) => p.own(),
            None => e.item.uri().map(|u| u.to_string()).unwrap_or_default(),
        }
    };
    emit(EV_SAME, s.id, through as u32, again as u32, &uri);
}

pub fn changed(s: &View) {
    let Some(at) = refresh(s) else { return };
    let (tell, through, again) = {
        let mut h = s.history.borrow_mut();
        let Some(was) = h.current.filter(|was| *was != at) else { return };
        let (document, sequence, page) = {
            let e = &h.entries[was];
            (e.document, e.sequence, e.note.page.clone())
        };
        let e = &mut h.entries[at];
        if e.document != document || document == 0 {
            return;
        }
        let through = !e.fresh;
        let tell = e.sequence != sequence;
        let mut again = false;
        if e.fresh {
            e.fresh = false;
            e.note.page = page;
            let [left, here] = [was, at].map(|i| h.entries[i].item.uri().map(|u| u.to_string()).unwrap_or_default());
            // Where the app itself goes, the entry left is still a step back.
            if asked(&mut h, &here) {
                again = same_uri(&left, &here);
            } else {
                pass_over(&mut h, document, at);
            }
        }
        if through {
            h.touched = false;
        }
        h.live = Some(h.entries[at].item.clone());
        h.current = Some(at);
        (tell, through, again)
    };
    send(s);
    if tell {
        moved(s, through, again);
    }
}

pub fn replaced(s: &View) {
    if refresh(s).is_some_and(|at| s.history.borrow().current == Some(at)) {
        send(s);
        moved(s, false, false);
    }
}

pub fn titled(s: &View, title: &str) {
    {
        let mut h = s.history.borrow_mut();
        let Some(at) = h.current else { return };
        if list(&s.web).1 != Some(at) {
            return;
        }
        h.entries[at].note.title = Some(title.to_owned());
    }
    send(s);
}

pub fn stopped(s: &View) {
    s.history.borrow_mut().plans.clear();
}

pub fn committed(s: &View) {
    let Some(mut at) = refresh(s) else { return };
    let spot = layout::spot(s);
    let plan = {
        let mut h = s.history.borrow_mut();
        if let Some(was) = h.current.filter(|_| spot.is_some()) {
            h.entries[was].note.spot = spot;
        }
        let item = &h.entries[at].item;
        let named = [item.uri(), item.original_uri()];
        let mine = |p: &Plan| named.iter().flatten().any(|u| same_uri(&p.uri, u));
        let i = h.plans.iter().position(mine);
        let plan = i.and_then(|i| h.plans.drain(..=i).next_back());
        if plan.is_none() && h.entries[at].fresh {
            if let Some(document) = h.current.map(|was| h.entries[was].document) {
                pass_over(&mut h, document, at);
            }
        }
        if std::mem::replace(&mut h.entries[at].fresh, false) || plan.as_ref().is_some_and(|p| p.at.is_none()) {
            h.entries[at].note.title = None;
            h.entries[at].note.original = plan.as_ref().and_then(|p| p.original.clone());
        }
        h.entries[at].note.page = None;
        h.touched = false;
        h.live = Some(h.entries[at].item.clone());
        h.current = Some(at);
        let back = plan.as_ref().and_then(|p| p.spot);
        layout::returns(s, back.or(h.entries[at].note.spot), back.is_some());
        plan
    };
    if let Some(p) = plan {
        s.history.borrow_mut().entries[at].note.page = p.page;
        if let Some(mut b) = p.before {
            if let Some(n) = b.notes.get_mut(b.current).filter(|_| spot.is_some()) {
                n.spot = spot;
            }
            at = settle(s, b, p.at, at).or_else(|| refresh(s)).unwrap_or(0);
            let mut h = s.history.borrow_mut();
            h.current = Some(at).filter(|at| *at < h.entries.len());
        }
    }
    send(s);
}

fn fresh_number() -> i64 {
    NEXT_NUMBER.set(NEXT_NUMBER.get() + 1);
    NEXT_NUMBER.get()
}

fn numbers(item: &glib::Variant) -> (i64, i64) {
    let frame = item.child_value(1);
    (frame.child_value(6).get().unwrap_or(0), frame.child_value(7).get().unwrap_or(0))
}

fn numbered(item: &glib::Variant, document: i64, sequence: i64) -> glib::Variant {
    let frame = item.child_value(1).iter().enumerate().map(|(i, v)| match i {
        6 => document.to_variant(),
        7 => sequence.to_variant(),
        _ => v,
    });
    let frame = glib::Variant::tuple_from_iter(frame.collect::<Vec<_>>());
    glib::Variant::tuple_from_iter(item.iter().enumerate().map(|(i, v)| if i == 1 { frame.clone() } else { v }).collect::<Vec<_>>())
}

fn settle(s: &View, b: Before, at: Option<usize>, now: usize) -> Option<usize> {
    let count = s.history.borrow().entries.len();
    let v = state(&s.web, count)?;
    let landed = v.child_value(1).child_value(now);
    let (live, item) = numbers(&landed);
    let mut items: Vec<glib::Variant> = b.state.child_value(1).iter().collect();
    let mut notes = b.notes;
    let note = s.history.borrow().entries[now].note.clone();
    let (target, was) = match at {
        Some(t) if t < items.len() => (t, Some(numbers(&items[t]).0)),
        _ => {
            items.truncate(b.current + 1);
            notes.truncate(b.current + 1);
            items.push(landed.clone());
            notes.push(note.clone());
            (items.len() - 1, None)
        }
    };
    let other = fresh_number();
    for (_, e) in items.iter_mut().enumerate().filter(|(i, _)| *i != target) {
        let (document, sequence) = numbers(e);
        let moved = if Some(document) == was { live } else if document == live { other } else { document };
        let kept = if sequence == item { fresh_number() } else { sequence };
        if (moved, kept) != (document, sequence) {
            *e = numbered(e, moved, kept);
        }
    }
    items[target] = landed;
    notes[target].page = note.page;
    let kept = items.len();
    arrange(&s.web, &v, items, target);
    refresh(s);
    let mut h = s.history.borrow_mut();
    if h.entries.len() != kept {
        return None;
    }
    for (e, n) in h.entries.iter_mut().zip(notes) {
        (e.note, e.fresh) = (n, false);
    }
    Some(target)
}

fn before(s: &View) -> Option<Before> {
    refresh(s);
    let h = s.history.borrow();
    Some(Before {
        state: state(&s.web, h.entries.len())?,
        notes: h.entries.iter().map(|e| e.note.clone()).collect(),
        current: h.current?,
    })
}

fn plan(s: &View, uri: &str, page: Option<Rc<Page>>, at: Option<usize>, before: Option<Before>) {
    let here = layout::spot(s);
    let mut h = s.history.borrow_mut();
    let kept = at.and_then(|at| h.entries.get(at)).and_then(|e| e.note.spot);
    let spot = if at.is_some() && at == h.current { here.or(kept) } else { kept };
    if h.plans.len() == 8 {
        h.plans.pop_front();
    }
    h.plans.push_back(Plan { uri: uri.to_owned(), page, at, before, original: None, spot });
}

pub fn expect(s: &View, uri: &str, original: Option<String>) {
    plan(s, uri, None, None, None);
    if let Some(p) = s.history.borrow_mut().plans.back_mut() {
        p.original = original;
    }
}

pub fn show(s: &View, page: Rc<Page>, uri: &str, at: Option<usize>) {
    let same = list(&s.web).1.is_some() && s.web.uri().is_some_and(|u| same_uri(&u, uri));
    let replaces = {
        let h = s.history.borrow();
        same || h.current.and_then(|c| h.entries.get(c)?.item.uri()).is_some_and(|u| same_uri(&u, uri))
    };
    let b = if at.is_some() || replaces { before(s) } else { None };
    let at = at.filter(|_| b.is_some());
    navigating(s);
    supply::shows(s.id, uri);
    plan(s, uri, Some(page.clone()), at, b);
    traffic::supplies(s);
    mixed::moved(s, webkit6::LoadEvent::Started, uri);
    s.web.load_alternate_html(&page.body(), uri, Some(uri));
}

pub fn visit(s: &View, uri: &str, body: Option<&[u8]>) {
    let fallback = || {
        if body.is_some() {
            crate::was_app_load(s, uri);
            stopped(s);
            s.posted.set(true);
            traffic::fail(s, uri, -1, "net::ERR_FAILED");
        } else {
            s.web.load_uri(uri);
        }
    };
    let at = refresh(s);
    let notes: Vec<Note> = s.history.borrow().entries.iter().map(|e| e.note.clone()).collect();
    let same = s.web.uri().is_some_and(|u| same_uri(&u, uri));
    let kept = at.map_or(0, |at| if same { at } else { at + 1 });
    let Some(v) = state(&s.web, notes.len()) else {
        return fallback();
    };
    type Part = (u32, Vec<u8>, String, i64, Option<i64>, Option<f64>, String);
    let part = |b: &[u8]| -> Part { (0, b.to_vec(), String::new(), 0, None, None, String::new()) };
    let form = body.map(|b| (FORM.to_owned(), if b.is_empty() { Vec::new() } else { vec![part(b)] }));
    let (names, nothing) = (Vec::<String>::new(), None::<Vec<u8>>);
    let (document, sequence, top) = (fresh_number(), fresh_number(), (0i32, 0i32));
    let from = body.map_or("", |_| FIRST_TRY);
    let frame = (uri, uri, from, "", names, nothing, document, sequence, top, 0f64, form, Vec::<glib::Variant>::new());
    let mut items: Vec<glib::Variant> = v.child_value(1).iter().take(kept).collect();
    items.push(("", frame, None::<u64>, 0u32).to_variant());
    if body.is_some() && crate::moves_within(s, uri) {
        s.away.set(s.away.get() + 1);
        leave(s, true);
    }
    arrange(&s.web, &v, items, at.unwrap_or(0));
    if !go_apart(s, notes.into_iter().take(kept).collect(), at, kept, body.is_some()) {
        fallback();
    }
}

fn go_apart(s: &View, notes: Vec<Note>, at: Option<usize>, to: usize, posts: bool) -> bool {
    refresh(s);
    {
        let mut h = s.history.borrow_mut();
        for (e, n) in h.entries.iter_mut().zip(notes) {
            (e.note, e.fresh) = (n, false);
        }
        h.current = at;
    }
    let items = list(&s.web).0;
    let Some(item) = items.get(to) else { return false };
    s.posting.set(posts);
    s.web.go_to_back_forward_list_item(item);
    true
}

pub fn again(s: &View) {
    let Some(at) = refresh(s) else { return };
    let notes: Vec<Note> = s.history.borrow().entries.iter().map(|e| e.note.clone()).collect();
    let Some(v) = state(&s.web, notes.len()) else { return };
    let (item, whole) = {
        let h = s.history.borrow();
        let item = h.entries[at].item.clone();
        let whole = h.live.as_ref() == Some(&item) && !item.uri().is_some_and(|u| u.contains('#'));
        (item, whole && v.child_value(1).child_value(at).child_value(1).child_value(CHILDREN).n_children() == 0)
    };
    if whole {
        s.web.go_to_back_forward_list_item(&item);
        return;
    }
    let (old, new) = (numbers(&v.child_value(1).child_value(at)), (fresh_number(), fresh_number()));
    let items = v.child_value(1).iter().map(|e| match numbers(&e) {
        (document, sequence) if document == old.0 => numbered(&e, new.0, if sequence == old.1 { new.1 } else { sequence }),
        _ => e,
    });
    let items: Vec<glib::Variant> = items.collect();
    s.away.set(s.away.get() + 1);
    leave(s, true);
    arrange(&s.web, &v, items, at);
    go_apart(s, notes, Some(at), at, false);
}

pub fn leave(s: &View, leaves: bool) {
    let message = webkit6::UserMessage::new("nepantla-away", Some(&(leaves as u32,).to_variant()));
    s.web.send_message_to_page(&message, gio::Cancellable::NONE, |_| {});
}

pub fn left(s: &View, uri: &str) -> Option<String> {
    let item = s.web.back_forward_list()?.current_item()?.uri()?.to_string();
    let page = item.split('#').next()?;
    let mark = if page.contains('?') { '&' } else { '?' };
    same_uri(&format!("{page}{mark}nepantla"), uri).then_some(item)
}

pub fn target(s: &View) -> Option<usize> {
    let at = list(&s.web).1?;
    let h = s.history.borrow();
    let now = h.current.and_then(|c| h.entries.get(c)).map(|e| e.document);
    h.entries.get(at).filter(|e| e.note.page.is_some() && Some(e.document) != now).map(|_| at)
}

pub fn given(s: &View, uri: &str) -> Option<String> {
    let h = s.history.borrow();
    let p = h.plans.iter().rev().find(|p| same_uri(&p.uri, uri))?;
    p.page.as_ref().map(|p| p.own())
}

fn show_entry(s: &View, at: usize) -> bool {
    let found = {
        let h = s.history.borrow();
        h.entries.get(at).and_then(|e| Some((e.note.page.clone()?, e.item.uri()?.to_string())))
    };
    let Some((page, uri)) = found else { return false };
    show(s, page, &uri, Some(at));
    true
}

pub fn show_later(id: u32, at: usize) {
    glib::idle_add_local_once(move || {
        if let Some(s) = find(id) {
            show_entry(&s, at);
        }
    });
}

pub fn go(s: &View, at: usize) {
    let (item, same) = {
        let h = s.history.borrow();
        let Some(e) = h.entries.get(at) else { return };
        let now = h.current.and_then(|c| h.entries.get(c));
        (e.item.clone(), now.is_some_and(|n| n.document == e.document && n.document != 0))
    };
    overtakes(s);
    if same || !show_entry(s, at) {
        s.web.go_to_back_forward_list_item(&item);
    }
}

pub fn given_text(s: &View) -> bool {
    let h = s.history.borrow();
    h.current.and_then(|c| h.entries.get(c)).is_some_and(|e| e.note.page.is_some())
}

pub fn reload(s: &View) -> bool {
    let at = s.history.borrow().current;
    at.is_some_and(|at| show_entry(s, at))
}

pub fn touched(s: &View) {
    let again = {
        let mut h = s.history.borrow_mut();
        if std::mem::replace(&mut h.touched, true) {
            return;
        }
        let document = h.current.and_then(|c| h.entries.get(c)).map(|e| e.document);
        let skipped = h.entries.iter_mut().filter(|e| Some(e.document) == document && e.note.skip);
        skipped.map(|e| e.note.skip = false).count() > 0
    };
    if again {
        send(s);
    }
}

pub fn clear(s: &View) {
    refresh(s);
    let (count, at) = {
        let h = s.history.borrow();
        (h.entries.len(), h.current)
    };
    let Some(at) = at else { return };
    if let Some(v) = state(&s.web, count).filter(|_| count > 1) {
        let kept = v.child_value(1).child_value(at);
        let note = s.history.borrow().entries[at].note.clone();
        arrange(&s.web, &v, vec![kept.clone()], 0);
        refresh(s);
        let mut h = s.history.borrow_mut();
        if let Some(e) = h.entries.first_mut() {
            (e.note, e.fresh) = (note.clone(), false);
            h.current = Some(0);
        }
        let one = glib::Variant::array_from_iter_with_type(v.child_value(1).type_().element(), [kept]);
        let state = glib::Variant::tuple_from_iter([v.child_value(0), one, v.child_value(2)]);
        for p in h.plans.iter_mut().filter(|p| p.before.is_some()) {
            p.at = None;
            p.before = Some(Before { state: state.clone(), notes: vec![note.clone()], current: 0 });
        }
    }
    send(s);
}

pub fn save(s: &View, id: u32) {
    refresh(s);
    let bytes = {
        let h = s.history.borrow();
        let mut pages: Vec<Rc<Page>> = Vec::new();
        let here = layout::spot(s);
        let notes: Vec<(i32, String, (f64, f64, f64))> = h
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let spot = here.filter(|_| h.current == Some(i)).or(e.note.spot).unwrap_or_default();
                let spot = (spot.x, spot.y, spot.scale);
                let Some(p) = &e.note.page else { return (-1, e.title(), spot) };
                let at = pages.iter().position(|q| Rc::ptr_eq(p, q)).unwrap_or_else(|| {
                    pages.push(p.clone());
                    pages.len() - 1
                });
                (at as i32, e.title(), spot)
            })
            .collect();
        let size: usize = pages.iter().map(|p| p.html.len()).sum();
        let state = s.web.session_state().and_then(|v| v.serialize()).filter(|b| b.len() + size <= MAX_SAVED);
        let pages: Vec<(&str, &str, &str, &str)> =
            pages.iter().map(|p| (p.html.as_str(), p.base.as_str(), p.mime.as_str(), p.history.as_str())).collect();
        match (h.current, state) {
            (Some(c), Some(b)) => (b.to_vec(), c as u32, pages, notes).to_variant().data().to_vec(),
            _ => Vec::new(),
        }
    };
    let mut left = bytes.len();
    for part in bytes.chunks(PART) {
        left -= part.len();
        emit_bytes(EV_STATE, s.id, id, left as u32, part);
    }
    if bytes.is_empty() {
        emit(EV_STATE, s.id, id, 0, "");
    }
}

pub fn restore(s: &View, bytes: &[u8], alone: bool) {
    let bytes = glib::Bytes::from(bytes);
    let v = glib::Variant::from_bytes_with_type(&bytes, glib::VariantTy::new(SAVED).unwrap());
    let Some((state, at, pages, notes)) =
        v.is_normal_form().then(|| v.get::<(Vec<u8>, u32, Vec<(String, String, String, String)>, Vec<(i32, String, (f64, f64, f64))>)>()).flatten()
    else {
        return;
    };
    let pages: Vec<Rc<Page>> =
        pages.into_iter().map(|(html, base, mime, history)| Rc::new(Page { html, base, mime, history })).collect();
    let state = glib::Bytes::from_owned(state);
    let whole = glib::Variant::from_bytes_with_type(&state, glib::VariantTy::new(STATE).unwrap());
    let one = Some(at as usize).filter(|at| alone && whole.is_normal_form() && *at < whole.child_value(1).n_children());
    match one {
        Some(at) => arrange(&s.web, &whole, vec![whole.child_value(1).child_value(at)], 0),
        None => s.web.restore_session_state(&WebViewSessionState::new(&state)),
    }
    refresh(s);
    let (at, before) = one.map_or((at as usize, 0), |at| (0, at));
    {
        let mut h = s.history.borrow_mut();
        for (e, (page, title, (x, y, scale))) in h.entries.iter_mut().zip(notes.into_iter().skip(before)) {
            let page = usize::try_from(page).ok().and_then(|p| pages.get(p)).cloned();
            e.note = Note { page, title: Some(title), spot: Some(Spot { x, y, scale }), ..Note::default() };
            e.fresh = false;
        }
        h.plans.clear();
        h.current = Some(at).filter(|at| *at < h.entries.len());
    }
    let at = s.history.borrow().current;
    if let Some(at) = at {
        send(s);
        if !show_entry(s, at) {
            let item = s.history.borrow().entries[at].item.clone();
            s.web.go_to_back_forward_list_item(&item);
        }
    }
}

pub fn carry(from: &View, to: &View) {
    refresh(from);
    if let Some(state) = from.web.session_state() {
        to.web.restore_session_state(&state);
    }
    refresh(to);
    let old = from.history.borrow();
    let mut h = to.history.borrow_mut();
    if h.entries.len() == old.entries.len() {
        for (e, was) in h.entries.iter_mut().zip(&old.entries) {
            (e.note, e.fresh) = (was.note.clone(), false);
        }
        h.current = old.current;
    }
}

pub fn resume(s: &View) -> bool {
    let at = s.history.borrow().current;
    let Some(at) = at else { return false };
    overtakes(s);
    if !show_entry(s, at) {
        let item = s.history.borrow().entries[at].item.clone();
        navigating(s);
        s.web.go_to_back_forward_list_item(&item);
    }
    true
}

pub fn watch(id: u32, web: &WebView) {
    let Some(l) = web.back_forward_list() else { return };
    let weak = web.downgrade();
    l.connect_local("changed", false, move |_| {
        if let Some(s) = weak.upgrade().and_then(|w| source(id, &w)) {
            changed(&s);
        }
        None
    });
}
