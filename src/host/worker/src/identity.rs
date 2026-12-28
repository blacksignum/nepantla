// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::net::{Shutdown, TcpStream};
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;
use std::sync::{LazyLock, Mutex, PoisonError};

use gtk::glib::subclass::prelude::*;
use gtk::glib::translate::IntoGlib;
use gtk::{gio, glib};

use crate::traffic;

type Issuers = Vec<Vec<u8>>;

const MAX_ASKING: usize = 256;

static ASKING: LazyLock<Mutex<HashMap<(String, u16), Issuers>>> = LazyLock::new(Mutex::default);
static MET: AtomicBool = AtomicBool::new(false);
static OPENING: LazyLock<Mutex<HashMap<RawFd, TcpStream>>> = LazyLock::new(Mutex::default);
static ERA: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
pub struct Listener(AtomicBool);

#[glib::object_subclass]
impl ObjectSubclass for Listener {
    const NAME: &'static str = "NepantlaListener";
    type Type = Request;
    type ParentType = gio::TlsInteraction;
}

impl ObjectImpl for Listener {}

glib::wrapper! {
    pub struct Request(ObjectSubclass<Listener>) @extends gio::TlsInteraction;
}

unsafe impl IsSubclassable<Listener> for gio::TlsInteraction {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<Listener>(class);
        class.as_mut().request_certificate = Some(requested);
    }
}

unsafe extern "C" fn requested(
    listener: *mut gio::ffi::GTlsInteraction, _: *mut gio::ffi::GTlsConnection, _: gio::ffi::GTlsCertificateRequestFlags,
    _: *mut gio::ffi::GCancellable, _: *mut *mut glib::ffi::GError,
) -> gio::ffi::GTlsInteractionResult {
    let listener = unsafe { &*listener.cast::<<Listener as ObjectSubclass>::Instance>() };
    listener.imp().0.store(true, Ordering::SeqCst);
    gio::TlsInteractionResult::Unhandled.into_glib()
}

impl Request {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn made(&self) -> bool {
        self.imp().0.load(Ordering::SeqCst)
    }
}

pub fn era() -> u32 {
    ERA.load(Ordering::SeqCst)
}

pub fn forget() {
    let mut opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    ERA.fetch_add(1, Ordering::SeqCst);
    for (_, socket) in opening.drain() {
        let _ = socket.shutdown(Shutdown::Both);
    }
    log!("client certificates forgotten");
}

pub struct Handshake(RawFd);

impl Drop for Handshake {
    fn drop(&mut self) {
        OPENING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

pub fn begin(socket: &gio::Socket, selected: u32) -> Option<Handshake> {
    let mut opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    if selected != era() {
        return None;
    }
    let fd = socket.as_raw_fd();
    opening.insert(fd, TcpStream::from(socket.as_fd().try_clone_to_owned().ok()?));
    Some(Handshake(fd))
}

pub fn met_server() {
    MET.store(true, Ordering::SeqCst);
}

pub fn met() -> bool {
    MET.load(Ordering::SeqCst)
}

pub fn asking(host: &str, port: u16) -> Option<Issuers> {
    ASKING.lock().unwrap_or_else(PoisonError::into_inner).get(&(host.to_owned(), port)).cloned()
}

pub fn asks(host: &str, port: u16, issuers: Issuers) {
    let mut all = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
    if all.len() >= MAX_ASKING {
        all.clear();
    }
    all.insert((host.to_owned(), port), issuers);
}

pub fn choose(view: u32, host: &str, port: u16, issuers: Issuers, cancelled: impl Fn() -> bool) -> Option<gio::TlsCertificate> {
    let (reply, answer) = channel();
    let (started, pending) = channel();
    let host = host.to_owned();
    glib::MainContext::default().invoke(move || {
        let _ = started.send(traffic::introduce(view, &host, port, &issuers, reply));
    });
    let id = pending.recv().ok()??;
    loop {
        match answer.recv_timeout(Duration::from_millis(200)) {
            Ok(pem) => return certificate(&pem?),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) if cancelled() => {
                glib::MainContext::default().invoke(move || traffic::withdraw(id));
                return None;
            }
            _ => {}
        }
    }
}

pub fn certificate(pem: &[u8]) -> Option<gio::TlsCertificate> {
    let read = gio::TlsCertificate::from_pem(std::str::from_utf8(pem).ok()?);
    read.inspect_err(|e| log!("client certificate not read: {}", crate::coded(e))).ok()
}
