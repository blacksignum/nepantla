// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use rtc::peer_connection::configuration::interceptor_registry::{Registry, Slot, configure_simulcast_extension_headers, configure_twcc};
use rtc::peer_connection::configuration::media_engine::MediaEngine;
use rtc::rtp_transceiver::rtp_sender::{
    RTCPFeedback, RTCRtpCodec, RTCRtpCodecParameters, RTCRtpHeaderExtensionCapability, RtpCodecKind,
};
use rtc::shared::error::Result;
use serde_json::{Value, json};

use crate::sdp::Dir;

const PER_KIND: usize = 40;

#[derive(Clone, Default)]
pub struct Codecs {
    pub audio: Vec<RTCRtpCodecParameters>,
    pub video: Vec<RTCRtpCodecParameters>,
    /// The payload types the system only decodes.
    received: Vec<u8>,
}

pub fn kind(name: &str) -> Option<RtpCodecKind> {
    match name {
        "audio" => Some(RtpCodecKind::Audio),
        "video" => Some(RtpCodecKind::Video),
        _ => None,
    }
}

fn feedback(video: bool) -> Vec<RTCPFeedback> {
    let list: &[(&str, &str)] =
        if video { &[("goog-remb", ""), ("ccm", "fir"), ("nack", ""), ("nack", "pli")] } else { &[] };
    list.iter().map(|(t, p)| RTCPFeedback { typ: (*t).into(), parameter: (*p).into() }).collect()
}

/// One codec of the page: `{mimeType, clockRate, channels, sdpFmtpLine}`.
fn read(v: &Value, video: bool) -> Option<RTCRtpCodec> {
    let mime = v["mimeType"].as_str()?;
    let name = mime.strip_prefix(if video { "video/" } else { "audio/" })?;
    let plain = |s: &str| s.len() <= 1024 && s.bytes().all(|b| (0x20..0x7f).contains(&b));
    if name.is_empty() || name.len() > 32 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) {
        return None;
    }
    let fmtp = v["sdpFmtpLine"].as_str().unwrap_or("");
    let channels = v["channels"].as_u64().filter(|c| *c > 1 && !video).unwrap_or(0);
    Some(RTCRtpCodec {
        mime_type: mime.to_owned(),
        clock_rate: u32::try_from(v["clockRate"].as_u64()?).ok()?,
        channels: u16::try_from(channels).ok()?,
        sdp_fmtp_line: plain(fmtp).then(|| fmtp.to_owned())?,
        rtcp_feedback: feedback(video),
    })
}

fn name(c: &RTCRtpCodec) -> String {
    c.mime_type.split_once('/').map_or("", |(_, n)| n).to_ascii_lowercase()
}

impl Codecs {
    pub fn new(v: &Value) -> Codecs {
        let mut out = Codecs::default();
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default().into_iter().take(PER_KIND);
        // Use RFC 3551 assignments and the dynamic payload types that legacy servers expect from browsers.
        let mut free = (96..=127u8).chain(35..=63).filter(|p| ![100, 103, 111, 126, 63].contains(p));
        for c in list("audio").filter_map(|v| read(&v, false)) {
            let fixed = match (name(&c).as_str(), c.clock_rate) {
                ("opus", _) => Some(111),
                ("pcmu", 8000) => Some(0),
                ("pcma", 8000) => Some(8),
                ("g722", 8000) => Some(9),
                ("cn", 8000) => Some(13),
                ("red", _) => Some(63),
                ("telephone-event", 48000) => Some(100),
                ("telephone-event", 8000) => Some(126),
                _ => None,
            };
            let taken = |p: u8| out.audio.iter().any(|x| x.payload_type == p);
            let Some(p) = fixed.filter(|p| !taken(*p)).or_else(|| free.next()) else { break };
            let mut c = c;
            if p == 63 && c.sdp_fmtp_line.is_empty() {
                c.sdp_fmtp_line = "111/111".into();
            }
            out.audio.push(RTCRtpCodecParameters { rtp_codec: c, payload_type: p });
        }
        for (c, received) in list("video").filter_map(|v| Some((read(&v, true)?, v["receiveOnly"] == true))) {
            // Assign RTX after its primary codec so the apt parameter points to the actual payload type.
            if matches!(name(&c).as_str(), "rtx" | "red" | "ulpfec" | "flexfec-03") {
                continue;
            }
            let (Some(p), Some(r)) = (free.next(), free.next()) else { break };
            out.video.push(RTCRtpCodecParameters { rtp_codec: c, payload_type: p });
            if received {
                out.received.extend([p, r]);
            }
            let rtx = RTCRtpCodec {
                mime_type: "video/rtx".into(),
                clock_rate: 90000,
                channels: 0,
                sdp_fmtp_line: format!("apt={p}"),
                rtcp_feedback: vec![],
            };
            out.video.push(RTCRtpCodecParameters { rtp_codec: rtx, payload_type: r });
        }
        // The library requires codecs to generate an offer. Fall back to Opus for audio and VP8 for video (RFC 7874
        // and RFC 7742).
        if out.audio.is_empty() {
            let v = json!({"audio": [{"mimeType": "audio/opus", "clockRate": 48000, "channels": 2,
                "sdpFmtpLine": "minptime=10;useinbandfec=1"}], "video": [{"mimeType": "video/VP8", "clockRate": 90000}]});
            let one = Codecs::new(&v);
            out.audio = one.audio;
        }
        if out.video.is_empty() {
            let v = json!({"audio": [{"mimeType": "audio/PCMU", "clockRate": 8000}],
                "video": [{"mimeType": "video/VP8", "clockRate": 90000}]});
            out.video = Codecs::new(&v).video;
        }
        if out.video.iter().all(|c| out.received.contains(&c.payload_type)) {
            out.received.clear();
        }
        out
    }

    pub fn of(&self, kind: RtpCodecKind) -> &[RTCRtpCodecParameters] {
        if kind == RtpCodecKind::Audio { &self.audio } else { &self.video }
    }

    /// Match setCodecPreferences entries to registered codecs in the order requested by the page.
    pub fn preferred(&self, kind: RtpCodecKind, v: &Value) -> Vec<RTCRtpCodecParameters> {
        let mine = self.of(kind);
        let (mut out, mut repaired): (Vec<RTCRtpCodecParameters>, bool) = (Vec::new(), false);
        for v in v.as_array().into_iter().flatten().take(2 * PER_KIND) {
            let mime = v["mimeType"].as_str().unwrap_or("");
            let fmtp = v["sdpFmtpLine"].as_str().unwrap_or("");
            let same = |c: &&RTCRtpCodecParameters| {
                c.rtp_codec.mime_type.eq_ignore_ascii_case(mime)
                    && (fmtp.is_empty() || c.rtp_codec.sdp_fmtp_line == fmtp)
                    && !out.iter().any(|o| o.payload_type == c.payload_type)
            };
            if mime.eq_ignore_ascii_case("video/rtx") {
                repaired = true;
            } else if let Some(c) = mine.iter().find(same) {
                out.push(c.clone());
            }
        }
        // A single RTX preference enables retransmission for each selected codec. Place each RTX entry after its
        // primary codec.
        let repair = |c: &RTCRtpCodecParameters| {
            let apt = format!("apt={}", c.payload_type);
            mine.iter().find(|r| repaired && name(&r.rtp_codec) == "rtx" && r.rtp_codec.sdp_fmtp_line == apt).cloned()
        };
        out.into_iter().flat_map(|c| { let r = repair(&c); std::iter::once(c).chain(r) }).collect()
    }

    /// Select codecs for the requested direction. Return `None` for audio or if all video codecs support sending.
    /// The flag is true when the only matching codecs are decode-only. Otherwise, exclude decode-only codecs
    /// from sections that send video.
    pub fn directed(&self, kind: RtpCodecKind, wanted: Option<&Value>, theirs: Option<&Value>, d: Dir) -> Option<(Vec<RTCRtpCodecParameters>, bool)> {
        if kind != RtpCodecKind::Video || self.received.is_empty() {
            return None;
        }
        let all = wanted.map(|v| self.preferred(kind, v)).filter(|l| !l.is_empty()).unwrap_or_else(|| self.video.clone());
        let both: Vec<_> = all.iter().filter(|c| !self.received.contains(&c.payload_type)).cloned().collect();
        let profile = |fmtp: &str| fmtp.split_once("profile-level-id=").and_then(|(_, v)| v.get(..2)).map(str::to_ascii_lowercase);
        let common = |list: &[RTCRtpCodecParameters]| {
            list.iter().map(|c| &c.rtp_codec).filter(|c| name(c) != "rtx").any(|c| {
                theirs.is_none_or(|v| v.as_array().into_iter().flatten().any(|o| {
                    o["mimeType"].as_str().is_some_and(|m| m.eq_ignore_ascii_case(&c.mime_type))
                        && profile(o["sdpFmtpLine"].as_str().unwrap_or("")) == profile(&c.sdp_fmtp_line)
                }))
            })
        };
        let only = !common(&both) && common(&all);
        Some((if d.send && !only { both } else { all }, only))
    }

    pub fn engine(&self, inbox: &crate::media::Inbox) -> Result<(MediaEngine, Registry)> {
        let mut m = MediaEngine::default();
        for (list, kind) in [(&self.audio, RtpCodecKind::Audio), (&self.video, RtpCodecKind::Video)] {
            for c in list {
                m.register_codec(c.clone(), kind)?;
            }
        }
        let both = ["urn:ietf:params:rtp-hdrext:sdes:mid", "http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time"];
        for (uri, kind) in both
            .iter()
            .flat_map(|u| [(*u, RtpCodecKind::Audio), (*u, RtpCodecKind::Video)])
            .chain([("urn:ietf:params:rtp-hdrext:ssrc-audio-level", RtpCodecKind::Audio)])
        {
            m.register_header_extension(RTCRtpHeaderExtensionCapability { uri: uri.into() }, kind, None)?;
        }
        use rtc::interceptor::{CongestionControlBuilder, Gcc};
        configure_simulcast_extension_headers(&mut m)?;
        let gcc = Gcc::new(1_500_000., 96_000., 12_000_000.);
        let r = configure_twcc(Registry::new(), &mut m)?
            .with(Slot::CongestionControl, CongestionControlBuilder::new(gcc).build())
            .with(Slot::from(14000), inbox.sink());
        Ok((m, r))
    }
}
