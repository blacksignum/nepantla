// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use crate::{View, emit};
use gtk::{gio, glib};
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use webkit6::UserMessage;
use webkit6::prelude::*;

const MAX_IDS: usize = 4096;
const POST: u32 = 1;
const EV_PAGE: u32 = 128;

#[derive(Clone, Copy, Default)]
struct Posts {
    last: u32,
    left: u32,
}

thread_local! {
    static POSTS: RefCell<HashMap<u32, Posts>> = RefCell::new(HashMap::new());
}

fn word(b: &[u8], at: &mut usize) -> Option<u32> {
    let w = b.get(*at..*at + 4)?;
    *at += 4;
    Some(u32::from_le_bytes(w.try_into().ok()?))
}

fn part<'a>(b: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let n = word(b, at)? as usize;
    let p = b.get(*at..at.checked_add(n)?)?;
    *at += n;
    Some(p)
}

fn reaches(view: u32, op: u32, post: u32) -> bool {
    POSTS.with(|m| {
        let mut m = m.borrow_mut();
        let p = m.entry(view).or_default();
        if op == POST && post.wrapping_sub(p.last) as i32 > 0 {
            p.last = post;
        }
        post.wrapping_sub(p.left) as i32 > 0
    })
}

pub(crate) fn expected(view: u32, op: u32, bytes: &[u8]) {
    if let Some(post) = word(bytes, &mut 0) {
        reaches(view, op, post);
    }
}

pub(crate) fn leaves(view: u32, shown: bool) {
    let left = POSTS.with(|m| {
        let mut m = m.borrow_mut();
        let p = m.entry(view).or_default();
        p.left = p.last;
        p.left
    });
    emit(EV_PAGE, view, left, shown as u32, "");
}

pub(crate) fn closed(view: u32) {
    POSTS.with(|m| m.borrow_mut().remove(&view));
}

pub(crate) fn order(s: &View, op: u32, id: u32, bytes: &[u8]) {
    let mut at = 0;
    let parsed = (|| {
        let post = word(bytes, &mut at)?;
        let kind = word(bytes, &mut at)?;
        let tag = word(bytes, &mut at)?;
        let target = std::str::from_utf8(part(bytes, &mut at)?).ok()?.to_owned();
        let data = part(bytes, &mut at)?.to_vec();
        let ids = part(bytes, &mut at)?;
        (at == bytes.len() && ids.len() % 4 == 0 && ids.len() / 4 <= MAX_IDS).then(|| (post, kind, tag, target, data, ids.to_vec()))
    })();
    let Some((post, kind, tag, target, data, ids)) = parsed else {
        eprintln!("nepantla-worker: view {} port order {op} malformed, {} bytes", s.id, bytes.len());
        return;
    };
    if !reaches(s.id, op, post) {
        return;
    }
    let [data, ids] = [data, ids].map(|b| glib::Variant::array_from_fixed_array(&b));
    let order = [s.token.to_variant(), op.to_variant(), id.to_variant(), kind.to_variant(), tag.to_variant(), target.to_variant(), data, ids];
    let message = UserMessage::new("nepantla-port", Some(&glib::Variant::tuple_from_iter(order)));
    s.web.send_message_to_page(&message, gio::Cancellable::NONE, |_| {});
}
