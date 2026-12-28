// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Dir {
    pub send: bool,
    pub recv: bool,
}

impl Dir {
    pub const SENDRECV: Dir = Dir { send: true, recv: true };
    pub const RECVONLY: Dir = Dir { send: false, recv: true };
    pub const INACTIVE: Dir = Dir { send: false, recv: false };

    pub fn parse(s: &str) -> Option<Dir> {
        Some(match s {
            "sendrecv" => Dir::SENDRECV,
            "sendonly" => Dir { send: true, recv: false },
            "recvonly" => Dir::RECVONLY,
            "inactive" => Dir::INACTIVE,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match (self.send, self.recv) {
            (true, true) => "sendrecv",
            (true, false) => "sendonly",
            (false, true) => "recvonly",
            (false, false) => "inactive",
        }
    }
    pub fn reverse(self) -> Dir {
        Dir { send: self.recv, recv: self.send }
    }
    pub fn and(self, o: Dir) -> Dir {
        Dir { send: self.send && o.send, recv: self.recv && o.recv }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Section {
    pub lines: Vec<String>,
}

#[derive(Clone, Default, Debug)]
pub struct Sdp {
    pub session: Section,
    pub media: Vec<Section>,
}

#[derive(Debug)]
pub struct Bad {
    pub line: usize,
    pub why: &'static str,
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix("a=")?.strip_prefix(key)?;
    if rest.is_empty() { Some("") } else { rest.strip_prefix(':') }
}

impl Section {
    /// Return the first value for an SDP attribute, or an empty string for a flag attribute.
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.lines.iter().find_map(|l| field(l, key))
    }
    pub fn attrs<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.lines.iter().filter_map(move |l| field(l, key))
    }
    pub fn drop_attr(&mut self, key: &str) {
        self.lines.retain(|l| field(l, key).is_none());
    }
    pub fn m(&self) -> impl Iterator<Item = &str> {
        self.lines.first().and_then(|l| l.strip_prefix("m=")).unwrap_or("").split_ascii_whitespace()
    }
    pub fn kind(&self) -> &str {
        self.m().next().unwrap_or("")
    }
    pub fn mid(&self) -> Option<&str> {
        self.attr("mid").filter(|m| !m.is_empty())
    }
    pub fn rejected(&self) -> bool {
        self.m().nth(1).is_none_or(|p| p.split('/').next() == Some("0")) && self.attr("bundle-only").is_none()
    }
    pub fn own_dir(&self) -> Option<Dir> {
        self.lines.iter().find_map(|l| l.strip_prefix("a=").and_then(Dir::parse))
    }
    pub fn set_dir(&mut self, dir: Dir) {
        let text = format!("a={}", dir.name());
        match self.lines.iter_mut().find(|l| l.strip_prefix("a=").and_then(Dir::parse).is_some()) {
            Some(l) => *l = text,
            None => self.lines.push(text),
        }
    }
    /// (stream ids, track id) of `a=msid`, or of the older `a=ssrc:N msid:`.
    pub fn msid(&self) -> (Vec<String>, Option<String>) {
        let mut streams = Vec::new();
        let mut track = None;
        let old = || self.attrs("ssrc").filter_map(|v| v.split_once(' ')?.1.trim().strip_prefix("msid:")).take(1);
        let new: Vec<&str> = self.attrs("msid").collect();
        for v in if new.is_empty() { old().collect() } else { new } {
            let mut p = v.split_ascii_whitespace();
            let Some(s) = p.next() else { continue };
            if s != "-" && !streams.iter().any(|x| x == s) {
                streams.push(s.to_owned());
            }
            if track.is_none() {
                track = p.next().map(str::to_owned);
            }
        }
        (streams, track)
    }
}

impl Sdp {
    pub fn parse(text: &str) -> Result<Sdp, Bad> {
        let mut out = Sdp::default();
        let mut n = 0;
        for raw in text.split('\n') {
            n += 1;
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            if line.is_empty() {
                continue;
            }
            let b = line.as_bytes();
            if b.len() < 2 || !b[0].is_ascii_lowercase() || b[1] != b'=' {
                return Err(Bad { line: n, why: "Expect line: <type>=<value>" });
            }
            if out.session.lines.is_empty() && line != "v=0" {
                return Err(Bad { line: n, why: "Expect line: v=0" });
            }
            if b[0] == b'm' {
                let s = Section { lines: vec![line.to_owned()] };
                let port = s.m().nth(1).and_then(|p| p.split('/').next()?.parse::<u16>().ok());
                if s.m().count() < 4 || port.is_none() {
                    return Err(Bad { line: n, why: "Expect line: m=<media> <port> <proto> <fmt>" });
                }
                if out.media.len() >= crate::MAX_SECTIONS {
                    return Err(Bad { line: n, why: "Too many m= sections" });
                }
                out.media.push(s);
            } else if let Some(m) = out.media.last_mut() {
                m.lines.push(line.to_owned());
            } else {
                out.session.lines.push(line.to_owned());
            }
        }
        for (i, need) in ["o=", "s=", "t="].iter().enumerate() {
            if !out.session.lines.iter().any(|l| l.starts_with(need)) {
                let line = (i + 2).min(out.session.lines.len() + 1);
                return Err(Bad { line, why: ["Expect line: o=", "Expect line: s=", "Expect line: t="][i] });
            }
        }
        Ok(out)
    }

    pub fn dir(&self, i: usize) -> Dir {
        let own = self.media.get(i).and_then(Section::own_dir);
        own.or_else(|| self.session.own_dir()).unwrap_or(Dir::SENDRECV)
    }
    pub fn find(&self, mid: &str) -> Option<usize> {
        self.media.iter().position(|m| m.mid() == Some(mid))
    }
    /// Attribute of a section, falling back to the session.
    pub fn attr(&self, i: usize, key: &str) -> Option<&str> {
        self.media.get(i).and_then(|m| m.attr(key)).or_else(|| self.session.attr(key))
    }
    /// Select the first usable section in the BUNDLE group, falling back to the first usable section in the session.
    pub fn transport(&self) -> Option<usize> {
        let group = self.session.attrs("group").find_map(|g| g.strip_prefix("BUNDLE "));
        let usable = |i: &usize| self.media.get(*i).is_some_and(|m| !m.rejected());
        let tag = group.and_then(|g| g.split_ascii_whitespace().filter_map(|m| self.find(m)).find(usable));
        tag.or_else(|| (0..self.media.len()).find(usable))
    }
    pub fn ufrag(&self) -> Option<&str> {
        self.transport().and_then(|i| self.attr(i, "ice-ufrag"))
    }
    pub fn trickles(&self) -> bool {
        let has = |s: &Section| s.attrs("ice-options").any(|o| o.split_ascii_whitespace().any(|x| x == "trickle"));
        has(&self.session) || self.media.iter().any(has)
    }
}

impl fmt::Display for Sdp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for l in self.session.lines.iter().chain(self.media.iter().flat_map(|m| &m.lines)) {
            f.write_str(l)?;
            f.write_str("\r\n")?;
        }
        Ok(())
    }
}

/// Append missing candidates to section `mid` while preserving the rest of the SDP.
pub fn with_candidates(text: &str, mid: &str, cands: &[String], end: bool) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut start = None;
    let mut stop = text.len();
    let (mut at, mut from) = (0, 0);
    let mut in_media = false;
    for line in text.split_inclusive('\n') {
        if line.starts_with("m=") {
            if start.is_some() {
                stop = at;
                break;
            }
            in_media = true;
            from = at;
        } else if in_media && start.is_none() && field(line.trim_end(), "mid") == Some(mid) {
            start = Some(from);
        }
        at += line.len();
    }
    let Some(start) = start else { return text.to_owned() };
    let section = &text[start..stop];
    let has = |l: &str| section.lines().any(|x| x == l);
    let mut add = String::new();
    for c in cands {
        let line = format!("a={c}");
        if !has(&line) {
            add.push_str(&line);
            add.push_str(nl);
        }
    }
    if end && !has("a=end-of-candidates") {
        add.push_str("a=end-of-candidates");
        add.push_str(nl);
    }
    if add.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + add.len() + 2);
    out.push_str(&text[..stop]);
    if !out.ends_with('\n') {
        out.push_str(nl);
    }
    out.push_str(&add);
    out.push_str(&text[stop..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: &str = "v=0\r\no=- 1 1 IN IP4 0.0.0.0\r\ns=-\r\nt=0 0\r\na=group:BUNDLE 0 d\r\n\
        m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:0\r\na=recvonly\r\na=msid:s t\r\na=msid:- t\r\n\
        m=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\na=mid:d\r\n";

    #[test]
    fn reads_and_writes() {
        let s = Sdp::parse(S).unwrap();
        assert_eq!(s.to_string(), S);
        assert_eq!((s.dir(0), s.dir(1)), (Dir::RECVONLY, Dir::SENDRECV));
        assert_eq!(s.media[0].msid(), (vec!["s".to_owned()], Some("t".to_owned())));
        assert_eq!(s.transport(), Some(0));
        assert_eq!(Sdp::parse("v=0\r\nxx\r\n").unwrap_err().line, 2);
        assert!(Sdp::parse("").is_err());
    }

    #[test]
    fn adds_candidates_once_and_in_place() {
        let c = vec!["candidate:1 1 udp 1 1.1.1.1 1 typ host".to_owned()];
        let one = with_candidates(S, "0", &c, true);
        assert_eq!(with_candidates(&one, "0", &c, true), one);
        let s = Sdp::parse(&one).unwrap();
        assert!(s.media[0].attr("end-of-candidates").is_some() && s.media[1].attr("candidate").is_none());
        assert_eq!(with_candidates(S, "none", &c, true), S);
        assert!(with_candidates(S, "d", &c, false).ends_with("typ host\r\n"));
    }
}
