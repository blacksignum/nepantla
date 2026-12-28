// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn counts(v: &mut Value, c: &Counts, send: bool, video: bool) {
    v["nackCount"] = json!(c.nack);
    v["pliCount"] = json!(c.pli);
    let suffix = if send {"Sent"} else {"Received"};
    for (name, n) in [("packets", c.packets), ("bytes", c.bytes), ("retransmittedPackets", c.repairs), ("retransmittedBytes", c.repair_bytes)] {
        v[format!("{name}{suffix}")] = json!(n);
    }
    if video {
        v["firCount"] = json!(c.fir);
        v[format!("frames{suffix}")] = json!(c.frames);
        if !send { v["framesDropped"] = json!(c.dropped); }
    }
}

impl Media {
    pub fn stats<'a>(&self, request: &Value, list: &mut Vec<Value>,
        tracks: impl Fn(u32) -> Option<(Option<&'a str>, Option<&'a str>)>) {
        list.retain(|s| !matches!(s["type"].as_str(), Some("inbound-rtp"|"outbound-rtp"|"remote-inbound-rtp"|"remote-outbound-rtp"|"codec")));
        let transport = list.iter().find(|x|x["type"] == "transport").map(|x|x["id"].clone());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()*1000.;
        for (&t, s) in &self.streams {
            if request["t"].as_u64().is_some_and(|v|v != u64::from(t)) { continue; }
            let (source, track) = tracks(t).unwrap_or_default();
            for (send, side) in [(true,"send"), (false,"receive")] {
                if request["side"].as_str().is_some_and(|v| v != side) || !(if send { s.direction.send } else { s.direction.recv }) { continue; }
                let c = if send { &s.codecs[0] } else { s.rx.codec.as_ref().unwrap_or(&s.codecs[0]) };
                let video = c.format != Format::Audio;
                let kind = if video {"video"} else {"audio"};
                let count = if send { s.tx.len() } else { 1 };
                for i in 0..count {
                    let ssrc = if send { s.tx[i].ssrc } else if let Some(n) = s.rx.ssrc { n } else { continue };
                    let id = format!("RTP-{side}-{t}-{i}-{ssrc}");
                    let remote = format!("remote-{id}");
                    let codec = format!("codec-{id}-{}", c.pt);
                    let mut base = json!({"t": t,"side": side,"encoding": i,"timestamp": now });
                    if let Some(transport) = &transport { base["transportId"] = transport.clone(); }
                    let mut desc = base.clone();
                    desc["id"] = json!(codec);
                    desc["type"] = json!("codec");
                    if let (Some(m), Some(a)) = (desc.as_object_mut(), c.info.as_object()) { m.extend(a.clone()); }
                    list.push(desc);
                    base["ssrc"] = json!(ssrc);
                    base["kind"] = json!(kind);
                    base["codecId"] = json!(codec);
                    let mut peer = base.clone();
                    peer["id"] = json!(remote);
                    peer["localId"] = json!(id);
                    base["id"] = json!(id);
                    base["mid"] = json!(s.mid);
                    if send {
                        let l = &s.tx[i];
                        base["type"] = json!("outbound-rtp");
                        if let Some(source) = source {
                            let id = format!("source-{t}-{i}");
                            base["mediaSourceId"] = json!(id);
                            list.push(json!({"id": id,"type": "media-source","t": t,"side": side,"encoding": i,
                                "timestamp": now,"kind": kind,"trackIdentifier": source }));
                        }
                        base["active"] = json!(!l.paused);
                        base["encodingIndex"] = json!(i);
                        if let Some(ssrc) = l.repair.filter(|_|c.rtx.is_some()) { base["rtxSsrc"] = json!(ssrc); }
                        if !l.rid.is_empty() { base["rid"] = json!(l.rid); }
                        base["headerBytesSent"] = json!(l.headers);
                        base["totalPacketSendDelay"] = json!(l.waited);
                        base["targetBitrate"] = json!(l.target.unwrap_or(0));
                        counts(&mut base, &l.count, true, video);
                        if let Some(r) = &l.feedback {
                            peer["type"] = json!("remote-inbound-rtp");
                            peer["packetsLost"] = json!(r.total_lost);
                            peer["fractionLost"] = json!(f64::from(r.fraction_lost)/256.);
                            peer["jitter"] = json!(f64::from(r.jitter)/f64::from(c.rate));
                            peer["roundTripTimeMeasurements"] = json!(l.measurements);
                            peer["totalRoundTripTime"] = json!(l.total_rtt);
                            if let Some(rtt) = l.rtt { peer["roundTripTime"] = json!(rtt); }
                            base["remoteId"] = json!(remote);
                            list.push(peer);
                        }
                    } else {
                        let r = &s.rx;
                        base["type"] = json!("inbound-rtp");
                        if let Some(track) = track { base["trackIdentifier"] = json!(track); }
                        base["packetsDiscarded"] = json!(r.discarded);
                        base["headerBytesReceived"] = json!(r.headers);
                        if let Some(ssrc) = r.repair.filter(|_|c.rtx.is_some()) { base["rtxSsrc"] = json!(ssrc); }
                        if let Some(us) = r.last_us { base["lastPacketReceivedTimestamp"] = json!(us as f64/1000.); }
                        base["packetsLost"] = json!(r.lost);
                        base["jitter"] = json!(r.jitter/f64::from(c.rate));
                        counts(&mut base, &r.count, false, video);
                        if let Some((_, n, _, packets, bytes)) = r.sr {
                            peer["type"] = json!("remote-outbound-rtp");
                            peer["remoteTimestamp"] = json!(unix_us(n) as f64/1000.);
                            peer["packetsSent"] = json!(packets);
                            peer["bytesSent"] = json!(bytes);
                            peer["reportsSent"] = json!(r.reports);
                            base["remoteId"] = json!(remote);
                            list.push(peer);
                        }
                    }
                    list.push(base);
                }
            }
        }
    }
}
