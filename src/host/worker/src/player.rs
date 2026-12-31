// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::VecDeque;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use gtk::glib;
use nepantla_link::send_with_fds;
use webkit6::prelude::*;

use crate::supply::{self, Outcome, PREFIX};
use crate::{intercept, net, schemes, text, traffic, views};

const MAX_KNOWN: usize = 512;
const MAX_WAITING: usize = 128; // The app may take long to answer, and each player waits in its own thread.
const UNKNOWN: u64 = u64::MAX;

static KNOWN: Mutex<VecDeque<(String, u64)>> = Mutex::new(VecDeque::new());
static WAITING: AtomicUsize = AtomicUsize::new(0);

fn known() -> MutexGuard<'static, VecDeque<(String, u64)>> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn keep(url: &str, page: u64) {
    let mut all = known();
    all.retain(|(u, _)| u != url);
    all.push_back((url.to_owned(), page));
    if all.len() > MAX_KNOWN {
        all.pop_front();
    }
}

/// A page is about to play content that only the app can give. The player itself knows just the address, so its page is
/// kept here.
pub fn asked(url: &str, page: u64) -> bool {
    let of_site = move || views().iter().find(|s| s.web.page_id() == page).map(|s| traffic::is_http(&text(s.web.uri())));
    if url.starts_with("content:") && supply::on_main(of_site).flatten() != Some(false) {
        return false;
    }
    keep(url, page);
    true
}

struct Opened {
    pipe: OwnedFd,
    more: bool, // The app gave only a part, and there is more after it.
    size: u64,
}

fn open(client: RawFd, from: u64, url: &str) -> Result<Opened, i32> {
    let page = known().iter().find(|(u, _)| u == url).map(|(_, page)| *page).ok_or(net::NOT_MINE)?;
    keep(url, page);
    let who = supply::page(page).ok_or(net::NOT_MINE)?;
    let url = url.strip_prefix(PREFIX).unwrap_or(url);
    let url = url.split('#').next().unwrap_or(url);
    supply::settle(who.view, url);
    let headers = [("Accept", "*/*".to_owned()), ("Range", format!("bytes={from}-"))].map(|(n, v)| (n.to_owned(), v));
    let (code, name) = match supply::request(&who, url, "GET", &headers, false, Some(client)) {
        Outcome::Given(g) if matches!(g.status, 200..=299) && g.from == from => {
            let (end, size) = g.extent(None).unwrap_or((UNKNOWN, UNKNOWN));
            return Ok(Opened { pipe: g.body.rest(), more: end < size, size });
        }
        _ if intercept::left(client) => return Err(net::FAILED),
        Outcome::Given(_) => return Err(net::FAILED),
        Outcome::Nothing => schemes::nothing(url),
        Outcome::Failed(code, name) => (code, name),
    };
    log!("player: the app gave nothing: {name}");
    supply::note(who.view, url, |f| f.failure = Some((code, name)));
    let url = url.to_owned();
    glib::MainContext::default().invoke(move || traffic::refused(who.view, &url));
    Err(net::FAILED)
}

/// The player reads the app's own pipe, so nothing is copied here.
pub fn give(client: &OwnedFd, from: u64, url: &str) {
    let waiting = WAITING.fetch_add(1, Ordering::Relaxed);
    let result = if waiting < MAX_WAITING { open(client.as_raw_fd(), from, url) } else { Err(net::FAILED) };
    WAITING.fetch_sub(1, Ordering::Relaxed);
    let (code, more, size) = result.as_ref().map_or_else(|code| (*code, false, UNKNOWN), |o| (0, o.more, o.size));
    let answer = [&code.to_ne_bytes()[..], &u32::from(more).to_ne_bytes()[..], &size.to_ne_bytes()[..]].concat();
    let pipe: Vec<RawFd> = result.iter().map(|o| o.pipe.as_raw_fd()).collect();
    let _ = send_with_fds(client.as_raw_fd(), &answer, &pipe);
}
