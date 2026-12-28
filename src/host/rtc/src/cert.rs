// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use rcgen::{CertificateParams, DistinguishedName, DnType};
use rtc::crypto::SignatureScheme;
use rtc::peer_connection::certificate::RTCCertificate;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400_000;

/// Returns the certificate and its expiration time in milliseconds since the Unix epoch.
/// The default lifetime is 30 days. Expiration is capped at 365 days from now.
pub fn make(expires: Option<u64>) -> Option<(RTCCertificate, u64)> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    let expires = expires.unwrap_or(now + 30 * DAY).min(now + 365 * DAY);
    let mut p = CertificateParams::new(vec![]).ok()?;
    p.distinguished_name = DistinguishedName::new();
    p.distinguished_name.push(DnType::CommonName, "WebRTC");
    let date = |ms: u64| time::OffsetDateTime::from_unix_timestamp((ms / 1000) as i64).ok();
    p.not_before = date(now.saturating_sub(DAY))?;
    p.not_after = date(expires)?;
    let crypto = rtc::crypto::default_provider().ok()?;
    let mut c = RTCCertificate::generate(crypto.crypto(), SignatureScheme::EcdsaP256Sha256, p).ok()?;
    c.expires = UNIX_EPOCH + Duration::from_millis(expires);
    Some((c, expires))
}

/// (algorithm, value) of each fingerprint.
pub fn prints(c: &RTCCertificate) -> Vec<(String, String)> {
    let made = rtc::crypto::default_provider().ok().and_then(|p| c.get_fingerprints(p.crypto()).ok());
    made.unwrap_or_default().into_iter().map(|f| (f.algorithm, f.value.to_lowercase())).collect()
}
