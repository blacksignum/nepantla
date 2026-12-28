// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use rtc::statistics::report::{RTCStatsReport, RTCStatsReportEntry as E};
use serde_json::{Value, json};

/// Omit fields whose zero or empty values indicate missing measurements.
const UNKNOWN_WHEN_EMPTY: [&str; 21] = [
    "url", "relayProtocol", "relatedAddress", "relatedPort", "tcpType", "protocol_", "issuerCertificateId", "rid", "mid",
    "encoderImplementation", "decoderImplementation", "qualityLimitationReason", "codecId", "remoteId", "localId",
    "mediaSourceId", "playoutId", "sdpFmtpLine", "channels", "trackIdentifier", "rtcpTransportStatsId",
];

fn tidy(mut v: Value) -> Value {
    if let Value::Object(m) = &mut v {
        m.retain(|k, v| {
            let empty = match &*v {
                Value::Null => return false,
                Value::String(s) => s.is_empty() || s == "unspecified" || s == "Unspecified",
                Value::Number(n) => n.as_f64() == Some(0.0),
                _ => false,
            };
            !(empty && UNKNOWN_WHEN_EMPTY.contains(&k.as_str()))
        });
        if let Some(hex) = m.get("base64Certificate").and_then(Value::as_str) {
            // The crate writes it in hexadecimal.
            let der = hex.as_bytes().chunks(2).map(|h| u8::from_str_radix(std::str::from_utf8(h).unwrap_or(""), 16));
            if let Ok(der) = der.collect::<Result<Vec<u8>, _>>() {
                m.insert("base64Certificate".into(), json!(crate::base64(&der)));
            }
        }
        for k in ["timestamp", "remoteTimestamp", "lastPacketReceivedTimestamp", "lastPacketSentTimestamp"] {
            if let Some(t) = m.get(k).and_then(Value::as_f64) {
                m.insert(k.into(), json!((t * 1e6).round() / 1e3));
            }
        }
    }
    v
}

pub fn json(report: &RTCStatsReport) -> Vec<Value> {
    let one = |e: &E| {
        let v = match e {
            E::PeerConnection(s) => serde_json::to_value(s),
            E::Transport(s) => serde_json::to_value(s),
            E::IceCandidatePair(s) => serde_json::to_value(s),
            E::LocalCandidate(s) | E::RemoteCandidate(s) => serde_json::to_value(s),
            E::Certificate(s) => serde_json::to_value(s),
            E::Codec(s) => serde_json::to_value(s),
            E::DataChannel(s) => serde_json::to_value(s),
            E::InboundRtp(s) => serde_json::to_value(s),
            E::OutboundRtp(s) => serde_json::to_value(s),
            E::RemoteInboundRtp(s) => serde_json::to_value(s),
            E::RemoteOutboundRtp(s) => serde_json::to_value(s),
            _ => return None,
        };
        v.ok().map(tidy)
    };
    report.iter().filter_map(one).collect()
}
