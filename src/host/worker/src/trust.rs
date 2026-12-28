// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::{net, traffic};

const TRUSTED: i32 = 30;
const UNTRUSTED: i32 = 31;
const EXPIRED: i32 = 32;
const NOT_YET_VALID: i32 = 33;
const INVALID: i32 = 34;
pub const MAX_CHAIN: usize = 16;
const MAX_KNOWN: usize = 256;
const FRESH: Duration = Duration::from_secs(1800);
const SERVER: &str = "1.3.6.1.5.5.7.3.1"; // Server authentication OID for GTlsDatabase.

static GUARDED: AtomicBool = AtomicBool::new(false);
static KNOWN: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

pub fn guard() {
    if !GUARDED.swap(true, Ordering::SeqCst) {
        log!("the app judges every server");
    }
}

pub fn guarded() -> bool {
    GUARDED.load(Ordering::SeqCst)
}

pub fn question(host: &str, certificate: &gio::TlsCertificate) -> Vec<u8> {
    let mut q = host.trim_matches(['[', ']']).to_ascii_lowercase().into_bytes();
    q.push(0);
    let chain = std::iter::successors(Some(certificate.clone()), |c| c.issuer());
    for der in chain.take(MAX_CHAIN).map(|c| traffic::bytes(&c)) {
        q.extend_from_slice(&(der.len() as u32).to_le_bytes());
        q.extend_from_slice(&der);
    }
    q
}

type Verdict = Result<gio::TlsCertificateFlags, (i32, &'static str)>;

fn verdict(question: Vec<u8>) -> Verdict {
    use gio::TlsCertificateFlags as F;
    let failed = (-11, "net::ERR_SSL_PROTOCOL_ERROR");
    let key = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &question).ok_or(failed)?.to_string();
    if KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get(&key).is_some_and(|t| t.elapsed() < FRESH) {
        return Ok(F::empty());
    }
    Ok(match net::ask(0, net::JUDGE, question, false).0 {
        TRUSTED => {
            let mut all = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
            if all.len() >= MAX_KNOWN {
                all.clear();
            }
            all.insert(key, Instant::now());
            F::empty()
        }
        UNTRUSTED => F::UNKNOWN_CA,
        EXPIRED => F::EXPIRED,
        NOT_YET_VALID => F::NOT_ACTIVATED,
        INVALID => F::GENERIC_ERROR,
        net::TIMEOUT => return Err((-8, "net::ERR_TIMED_OUT")),
        _ => return Err(failed),
    })
}

pub fn review(question: Vec<u8>, errors: gio::TlsCertificateFlags) -> Verdict {
    let unknown = gio::TlsCertificateFlags::UNKNOWN_CA;
    if !guarded() && !errors.contains(unknown) {
        return Ok(errors);
    }
    verdict(question).map(|found| errors.difference(unknown) | found)
}

/// Apply the same trust policy to connections handled outside WebKit and intercept.rs.
/// This call may block waiting for the app. Run it off the main thread.
pub fn trusts(host: &str, port: u16, chain: &[Vec<u8>]) -> bool {
    let errors = seen(host, port, chain).and_then(|(c, errors)| review(question(host, &c), errors).ok());
    errors.is_some_and(|e| e.is_empty())
}

/// Build the certificate chain and return the leaf certificate with any errors reported by the system verifier.
fn seen(host: &str, port: u16, chain: &[Vec<u8>]) -> Option<(gio::TlsCertificate, gio::TlsCertificateFlags)> {
    let backend = gio::TlsBackend::default();
    let mut last = None::<gio::TlsCertificate>;
    for der in chain.iter().rev() {
        let made = gio::Initable::builder_with_type(backend.certificate_type());
        let made = made.property("certificate", glib::ByteArray::from(der)).property("issuer", &last);
        last = Some(made.build(gio::Cancellable::NONE).ok()?.downcast().ok()?);
    }
    let name = gio::NetworkAddress::new(host.trim_matches(['[', ']']), port);
    let (alone, plain) = (gio::TlsInteraction::NONE, gio::TlsDatabaseVerifyFlags::NONE);
    let errors = backend.default_database().verify_chain(last.as_ref()?, SERVER, Some(&name), alone, plain, gio::Cancellable::NONE);
    Some((last?, errors.ok()?))
}
