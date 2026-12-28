// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use base64::{Engine, prelude::BASE64_STANDARD};
use rtc_turn::tls::{TurnTlsConfig, TurnTlsTrust};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, ring, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, Error, SignatureScheme};
use std::sync::{Arc, Mutex, PoisonError};

const MAX_CHAIN: usize = 16;
const MAX_BYTES: usize = 40 * 1024; // Leave room for the rest of the worker message.

/// Certificate chain presented during a single handshake.
#[derive(Clone, Debug, Default)]
pub struct Shown(Arc<Mutex<Vec<String>>>);

impl Shown {
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[derive(Debug)]
struct Verifier {
    shown: Shown,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        own: &CertificateDer<'_>,
        others: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if others.len() >= MAX_CHAIN || own.len() + others.iter().map(|c| c.len()).sum::<usize>() > MAX_BYTES {
            return Err(CertificateError::BadEncoding.into());
        }
        let chain = std::iter::once(own).chain(others).map(|c| BASE64_STANDARD.encode(c)).collect();
        *self.shown.0.lock().unwrap_or_else(PoisonError::into_inner) = chain;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        own: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, own, signed, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        own: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, own, signed, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Use a fresh TLS session for each handshake so the server presents its certificate chain.
#[allow(deprecated)] // Only the provider's signature verification algorithms are used.
pub fn config() -> Option<(TurnTlsConfig, Shown)> {
    let shown = Shown::default();
    let algorithms = ring::default_provider().signature_verification_algorithms;
    let verifier = Verifier { shown: shown.clone(), algorithms };
    Some((TurnTlsConfig::new(TurnTlsTrust::Verifier(Arc::new(verifier))).ok()?, shown))
}
