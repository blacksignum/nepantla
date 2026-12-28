// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use webkit6::{UserContentFilter, UserContentFilterStore, UserContentManager};

use crate::{mixed, traffic, views};

const SOCKETS: usize = 0;
const THIRD_PARTY: usize = 1;
const RULES: [(&str, &str); 2] = [
    ("nepantla-sockets", r#"[{"trigger":{"url-filter":".*","resource-type":["websocket"]},"action":{"type":"block"}}]"#),
    (
        "nepantla-third-party",
        r#"[{"trigger":{"url-filter":".*","load-type":["third-party"]},"action":{"type":"block-cookies"}},
            {"trigger":{"url-filter":".*","resource-type":["top-document"]},"action":{"type":"ignore-previous-rules"}}]"#,
    ),
];
const START_TIME: Duration = Duration::from_secs(3);
const MAX_OWNERS: usize = 100;

/// Once WebKit takes the cookies from a request, the ones it is redirected to go without them too, even back at the page's own
/// site. So a rule for the sites with cookies to lose is better than the one for every site, which serves until it is ready.
enum Owners {
    Unknown,
    Nobody,
    These(UserContentFilter),
}

struct Used {
    at: usize,
    manager: glib::WeakRef<UserContentManager>,
    filter: UserContentFilter,
}

thread_local! {
    static FILTERS: RefCell<[Option<UserContentFilter>; RULES.len()]> = const { RefCell::new([None, None]) };
    static USED: RefCell<Vec<Used>> = const { RefCell::new(Vec::new()) };
    static OWNERS: RefCell<Owners> = const { RefCell::new(Owners::Unknown) };
    static ASKED: RefCell<Option<BTreeSet<String>>> = const { RefCell::new(None) };
    static MADE: Cell<u32> = const { Cell::new(0) };
}

fn store(dir: PathBuf) -> UserContentFilterStore {
    UserContentFilterStore::new(&dir.join("nepantla-rules").to_string_lossy())
}

pub fn start() {
    for (at, (name, rule)) in RULES.into_iter().enumerate() {
        let store = store(glib::user_cache_dir());
        let again = store.clone();
        let done = move |r: Result<UserContentFilter, glib::Error>| match r {
            Ok(f) => {
                if at == THIRD_PARTY {
                    mixed::for_workers(&f);
                }
                FILTERS.with_borrow_mut(|all| all[at] = Some(f));
                follow();
            }
            Err(e) => log!("rule {name}: {}", crate::coded(&e)),
        };
        store.load(name, gio::Cancellable::NONE, move |known| match known {
            Ok(known) => done(Ok(known)),
            Err(_) => again.save(name, &glib::Bytes::from_static(rule.as_bytes()), gio::Cancellable::NONE, done),
        });
    }
    let late = Rc::new(Cell::new(false));
    let tell = late.clone();
    let timer = glib::timeout_add_local_once(START_TIME, move || tell.set(true));
    while !ready() && !late.get() {
        glib::MainContext::default().iteration(true);
    }
    if late.get() { log!("rule for third-party cookies is late") } else { timer.remove() }
}

fn at_hand(at: usize) -> Option<UserContentFilter> {
    FILTERS.with_borrow(|all| all[at].clone())
}

pub fn ready() -> bool {
    FILTERS.with_borrow(|all| all[THIRD_PARTY].is_some())
}

fn rule(sites: &BTreeSet<String>) -> Option<String> {
    let plain = |s: &String| s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.".contains(&b));
    if sites.len() > MAX_OWNERS || !sites.iter().all(plain) {
        return None;
    }
    let one = |s: &String| {
        let site = s.replace('.', r"\\.");
        format!(r#"{{"trigger":{{"url-filter":"^[a-z]+://([^/?#]*[.@])?{site}\\.?[:/]","load-type":["third-party"]}},"action":{{"type":"block-cookies"}}}},"#)
    };
    let all: String = sites.iter().map(one).collect();
    Some(format!(r#"[{all}{{"trigger":{{"url-filter":".*","resource-type":["top-document"]}},"action":{{"type":"ignore-previous-rules"}}}}]"#))
}

/// The sites whose cookies WebKit would send to third parties; `None` when they are not known.
pub fn owners(sites: Option<BTreeSet<String>>) {
    if ASKED.with_borrow(|a| a.is_some() && *a == sites) {
        return;
    }
    let text = sites.as_ref().filter(|s| !s.is_empty()).and_then(rule);
    let nobody = sites.as_ref().is_some_and(BTreeSet::is_empty);
    ASKED.set(sites);
    OWNERS.set(if nobody { Owners::Nobody } else { Owners::Unknown });
    follow();
    MADE.set(MADE.get() + 1);
    let Some(text) = text else { return };
    let (made, store) = (MADE.get(), store(glib::user_runtime_dir()));
    let (name, again) = (format!("nepantla-owners-{made}"), store.clone());
    store.save(&name.clone(), &glib::Bytes::from_owned(text), gio::Cancellable::NONE, move |r| {
        again.remove(&name, gio::Cancellable::NONE, |_| {});
        match r {
            Ok(f) if MADE.get() == made => {
                OWNERS.set(Owners::These(f));
                follow();
            }
            Ok(_) => {}
            Err(e) => log!("rule for the owners of cookies: {}", crate::coded(&e)),
        }
    });
}

fn third_party() -> Option<UserContentFilter> {
    let every = at_hand(THIRD_PARTY);
    if traffic::some_accepts() {
        return every;
    }
    OWNERS.with_borrow(|o| match o {
        Owners::Unknown => every,
        Owners::Nobody => None,
        Owners::These(f) => Some(f.clone()),
    })
}

pub fn follow() {
    let all: Vec<_> = views().into_iter().filter_map(|s| Some((mixed::manager(&s.web)?, s))).collect();
    let (sockets, third) = (at_hand(SOCKETS), third_party());
    for (manager, _) in &all {
        let mut group = all.iter().filter(|(m, _)| m == manager).map(|(_, s)| s);
        let shut = group.clone().any(|s| traffic::shut(s));
        turn(SOCKETS, manager, sockets.as_ref().filter(|_| shut));
        turn(THIRD_PARTY, manager, third.as_ref().filter(|_| group.all(|s| !traffic::accepts_third(s))));
    }
}

fn turn(at: usize, manager: &UserContentManager, filter: Option<&UserContentFilter>) {
    USED.with_borrow_mut(|used| {
        used.retain(|u| u.manager.upgrade().is_some());
        let place = used.iter().position(|u| u.at == at && u.manager.upgrade().as_ref() == Some(manager));
        if place.map(|i| &used[i].filter) == filter {
            return;
        }
        if let Some(f) = filter {
            manager.add_filter(f);
            used.push(Used { at, manager: manager.downgrade(), filter: f.clone() });
        }
        if let Some(i) = place {
            manager.remove_filter(&used.remove(i).filter);
        }
    });
}
