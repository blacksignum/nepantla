// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use super::{Format, Value, json};
use crate::sdp::Section;
use bytes::Bytes;
use rtc::rtp::Header;

#[derive(Clone, Debug, PartialEq)]
pub struct Codec {
    pub format: Format,
    pub pt: u8,
    pub rate: u32,
    pub info: Value,
    pub rtx: Option<u8>,
    pub nack: bool,
    pub pli: bool,
}

fn attribute<'a>(m: &'a Section, k: &'a str, pt: u8) -> Option<&'a str> {
    m.attrs(k).find_map(|a| {
        let (p, v) = a.split_once(' ')?;
        (p.parse::<u8>().ok()? == pt).then_some(v.trim())
    })
}

fn parameter<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(';').find_map(|s| {
        let (k, v) = s.trim().split_once('=')?;
        k.eq_ignore_ascii_case(name).then_some(v.trim())
    })
}

fn types(m: &Section) -> impl Iterator<Item = u8> + '_ {
    m.m().skip(3).take(128).filter_map(|p| p.parse::<u8>().ok()).filter(|p| *p<128 && !(64..96).contains(p))
}

fn mapping(m: &Section, pt: u8) -> Option<&str> {
    attribute(m,"rtpmap", pt).or(match pt { 0 => Some("PCMU/8000"), 8 => Some("PCMA/8000"), _ => None })
}

pub fn codecs(m: &Section, other: &Section) -> Vec<Codec> {
    let pts: Vec<_>  = types(other).collect();
    let feedback = |p: u8, kind: &str| [m, other].iter().all(|side|side.attrs("rtcp-fb").any(|a| {
        a.split_once(' ').is_some_and(|(n, k)| (n == "*" || n.parse() == Ok(p)) && k.trim() == kind)
    }));
    let mut out = Vec::new();
    for pt in types(m).filter(|p| pts.contains(p)) {
        let Some(map) = mapping(m, pt) else { continue };
        let Some(peer) = mapping(other, pt) else { continue; };
        if !peer.strip_suffix("/1").unwrap_or(peer).eq_ignore_ascii_case(map.strip_suffix("/1").unwrap_or(map)) { continue; }
        let mut words = map.split('/');
        let name = words.next().unwrap_or("");
        let rate = words.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let fmtp = attribute(m,"fmtp", pt).unwrap_or("");
        if fmtp.len()>1024 { continue; }
        let format = match (m.kind(), name.to_ascii_lowercase().as_str(), rate) {
            ("audio","opus", 48000) | ("audio","pcmu"|"pcma", 8000) => Format::Audio,
            ("video","vp8", 90000) => Format::Vp8,
            ("video","vp9", 90000) if parameter(fmtp,"profile-id").unwrap_or("0") == "0" => Format::Vp9,
            ("video","h264", 90000) if parameter(fmtp,"packetization-mode") == Some("1") => Format::Avc,
            _ => continue,
        };
        let mut info = json!({"mimeType": format!("{}/{}", m.kind(), name),"payloadType": pt,"clockRate": rate,"sdpFmtpLine": fmtp });
        if format == Format::Audio {
            info["channels"] = json!(words.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(1));
        }
        let rtx = types(m).find(|p| pts.contains(p) && mapping(m, *p).is_some_and(|x| x.eq_ignore_ascii_case("rtx/90000"))
            && attribute(m,"fmtp", *p).and_then(|s| parameter(s,"apt")).and_then(|s| s.parse().ok()) == Some(pt));
        out.push(Codec { format, pt, rate, info, rtx, nack: feedback(pt,"nack"), pli: feedback(pt,"nack pli") });
        if out.len() == 40 { break; }
    }
    out
}

pub fn telephone(m: &Section, other: &Section, rate: u32) -> Option<(u8, u32)> {
    let mut events = types(m).filter_map(|p| {
        if !types(other).any(|n| n == p) { return None; }
        let (name, hz) = mapping(m, p)?.split_once('/')?;
        let hz = hz.parse().ok()?;
        (name.eq_ignore_ascii_case("telephone-event") && matches!(hz, 8000|48000)).then_some((p, hz))
    }).collect::<Vec<_>>();
    events.sort_by_key(|e| e.1 != rate);
    events.first().copied()
}

pub fn sources(m: &Section) -> Vec<(u32, Option<u32>)> {
    let pairs: Vec<(u32, u32)>  = m.attrs("ssrc-group").take(16).filter_map(|a| {
        let mut f = a.strip_prefix("FID ")?.split_ascii_whitespace();
        Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
    }).collect();
    let mut out = vec![];
    for s in m.attrs("ssrc").take(64).filter_map(|a| a.split_ascii_whitespace().next()?.parse::<u32>().ok()) {
        if !pairs.iter().any(|p| p.1 == s) && !out.iter().any(|&(ssrc, _)| ssrc == s) {
            out.push((s, pairs.iter().find(|p| p.0 == s).map(|p| p.1)));
        }
    }
    out
}

#[derive(Default, Clone, Copy)]
pub struct Extensions {
    pub mid: u8,
    pub level: u8,
    pub rid: u8,
    repair: u8,
    abs: u8,
}

impl Extensions {
    pub fn new(m: &Section, other: &Section) -> Self {
        let mut e = Self::default();
        for v in m.attrs("extmap").take(64) {
            let Some((id, uri)) = v.split_once(' ') else { continue };
            let Some(id) = id.split('/').next().and_then(|n| n.parse::<u8>().ok()).filter(|i| (1..=14).contains(i)) else { continue };
            if !other.attrs("extmap").take(64).any(|x| x.split_ascii_whitespace().nth(1) == Some(uri)) { continue; }
            match uri {
                "urn:ietf:params:rtp-hdrext:sdes:mid" => e.mid = id,
                "urn:ietf:params:rtp-hdrext:ssrc-audio-level" => e.level = id,
                "urn:ietf:params:rtp-hdrext:sdes:rtp-stream-id" => e.rid = id,
                "urn:ietf:params:rtp-hdrext:sdes:repaired-rtp-stream-id" => e.repair = id,
                "http://www.webrtc.org/experiments/rtp-hdrext/abs-send-time" => e.abs = id,
                _ => (),
            }
        }
        e
    }

    pub fn add(&self, h: &mut Header, mid: &str, rid: &str, level: u8, repair: bool) {
        let mut set = |id: u8, data: &[u8]| {
            if id != 0 && (1..=16).contains(&data.len()) { let _ = h.set_extension(id, Bytes::copy_from_slice(data)); }
        };
        set(self.mid, mid.as_bytes());
        set(if repair { self.repair } else { self.rid }, rid.as_bytes());
        if level != 255 { set(self.level, &[level]); }
        if self.abs != 0 { set(self.abs, &(super::ntp()>>14).to_be_bytes()[5..]); }
    }
}
