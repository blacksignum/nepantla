// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::sync::mpsc::channel;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use gtk::gio;
use gtk::glib;
use webkit6::NetworkSession;

const LIBRARY: &CStr = c"libgnutls.so.30";
const EC: c_int = 4;
const P256: c_uint = 1 << 31 | 2;
const SHA256: c_int = 6;
const PEM: c_int = 1;
const PLAIN: c_uint = 1;
const COMMON_NAME: &CStr = c"2.5.4.3";
const NAME: &[u8] = b"Nepantla WebView";
const DAY: libc::time_t = 86400;
const VALID: libc::time_t = 3650 * DAY;
const ALLOW_TIME: Duration = Duration::from_secs(5);

type Handle = *mut c_void;

static MADE: LazyLock<Option<String>> = LazyLock::new(|| {
    let made = unsafe { make() };
    if made.is_none() {
        log!("local certificate not made");
    }
    made
});
static ALLOWED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

unsafe fn find<T: Copy>(library: Handle, name: &CStr) -> Option<T> {
    let p = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<Handle, T>(&p) })
}

unsafe fn make() -> Option<String> {
    type Init = unsafe extern "C" fn(*mut Handle) -> c_int;
    type Free = unsafe extern "C" fn(Handle);
    type Generate = unsafe extern "C" fn(Handle, c_int, c_uint, c_uint) -> c_int;
    type Number = unsafe extern "C" fn(Handle, c_uint) -> c_int;
    type Bytes = unsafe extern "C" fn(Handle, *const c_void, usize) -> c_int;
    type Time = unsafe extern "C" fn(Handle, libc::time_t) -> c_int;
    type Key = unsafe extern "C" fn(Handle, Handle) -> c_int;
    type Name = unsafe extern "C" fn(Handle, *const c_char, c_uint, *const c_void, c_uint) -> c_int;
    type Sign = unsafe extern "C" fn(Handle, Handle, Handle, c_int, c_uint) -> c_int;
    type Export = unsafe extern "C" fn(Handle, c_int, *mut c_void, *mut usize) -> c_int;
    type ExportKey = unsafe extern "C" fn(Handle, c_int, *const c_char, c_uint, *mut c_void, *mut usize) -> c_int;
    unsafe {
        let l = libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if l.is_null() {
            return None;
        }
        let (mut key, mut crt): (Handle, Handle) = (std::ptr::null_mut(), std::ptr::null_mut());
        let free_key: Free = find(l, c"gnutls_x509_privkey_deinit")?;
        let free_crt: Free = find(l, c"gnutls_x509_crt_deinit")?;
        if find::<Init>(l, c"gnutls_x509_privkey_init")?(&mut key) != 0 || find::<Init>(l, c"gnutls_x509_crt_init")?(&mut crt) != 0 {
            return None;
        }
        let now = libc::time(std::ptr::null_mut());
        let serial = (now as u64).to_be_bytes();
        let steps = [
            find::<Generate>(l, c"gnutls_x509_privkey_generate")?(key, EC, P256, 0),
            find::<Number>(l, c"gnutls_x509_crt_set_version")?(crt, 3),
            find::<Bytes>(l, c"gnutls_x509_crt_set_serial")?(crt, serial.as_ptr().cast(), serial.len()),
            find::<Time>(l, c"gnutls_x509_crt_set_activation_time")?(crt, now - DAY),
            find::<Time>(l, c"gnutls_x509_crt_set_expiration_time")?(crt, now + VALID),
            find::<Key>(l, c"gnutls_x509_crt_set_key")?(crt, key),
            find::<Name>(l, c"gnutls_x509_crt_set_dn_by_oid")?(crt, COMMON_NAME.as_ptr(), 0, NAME.as_ptr().cast(), NAME.len() as c_uint),
            find::<Sign>(l, c"gnutls_x509_crt_sign2")?(crt, crt, key, SHA256, 0),
        ];
        let (mut a, mut b) = (vec![0u8; 8192], vec![0u8; 8192]);
        let (mut an, mut bn) = (a.len(), b.len());
        let ok = steps.iter().all(|r| *r == 0)
            && find::<Export>(l, c"gnutls_x509_crt_export")?(crt, PEM, a.as_mut_ptr().cast(), &mut an) == 0
            && find::<ExportKey>(l, c"gnutls_x509_privkey_export_pkcs8")?(key, PEM, std::ptr::null(), PLAIN, b.as_mut_ptr().cast(), &mut bn) == 0;
        free_crt(crt);
        free_key(key);
        a.truncate(an);
        a.extend_from_slice(&b[..bn.min(b.len())]);
        ok.then(|| String::from_utf8(a).ok())?
    }
}

pub fn certificate() -> Option<gio::TlsCertificate> {
    gio::TlsCertificate::from_pem(MADE.as_deref()?).ok()
}

pub fn is_ours(peer: &gio::TlsCertificate) -> bool {
    static DER: LazyLock<Option<Vec<u8>>> = LazyLock::new(|| certificate().map(|c| crate::traffic::bytes(&c)));
    DER.as_ref().is_some_and(|der| *der == crate::traffic::bytes(peer))
}

pub fn allow(host: &str) -> bool {
    if ALLOWED.lock().unwrap_or_else(PoisonError::into_inner).contains(host) {
        return true;
    }
    let (tell, told) = channel();
    let name = if host.contains(':') { format!("[{host}]") } else { host.to_owned() };
    glib::MainContext::default().invoke(move || {
        let (Some(session), Some(c)) = (NetworkSession::default(), certificate()) else { return };
        session.allow_tls_certificate_for_host(&c, &name);
        if let Some(cookies) = session.cookie_manager() {
            cookies.accept_policy(gio::Cancellable::NONE, move |_| {
                let _ = tell.send(());
            });
        }
    });
    let ok = told.recv_timeout(ALLOW_TIME).is_ok();
    if ok {
        ALLOWED.lock().unwrap_or_else(PoisonError::into_inner).insert(host.to_owned());
    }
    ok
}
