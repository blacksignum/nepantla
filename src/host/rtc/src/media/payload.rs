// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use bytes::{Bytes, BytesMut};

const MTU: usize = 1120;
pub const LIMIT: usize = (4 << 20) - 24;
pub const PARTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format { Audio, Vp8, Vp9, Avc }

fn start(data: &[u8]) -> Option<(usize, usize)> {
    let at = data.windows(3).position(|w| w == [0, 0, 1])?;
    Some((if at > 0 && data[at-1] == 0 { at-1 } else { at }, at+3))
}

fn append(out: &mut Vec<Bytes>, head: &[u8], body: &[u8]) -> Option<()> {
    if out.len() >= PARTS || body.is_empty() { return None; }
    let mut data = BytesMut::with_capacity(head.len()+body.len());
    data.extend_from_slice(head);
    data.extend_from_slice(body);
    out.push(data.freeze());
    Some(())
}

impl Format {
    pub fn split(self, data: Bytes, key: bool, pic: u16) -> Option<Vec<Bytes>> {
        if data.is_empty() || data.len() > LIMIT { return None; }
        let mut out = vec![];
        match self {
            Self::Audio => return (data.len() <= 1275).then(|| vec![data]),
            Self::Vp8 | Self::Vp9 => {
                let [hi, lo] = (pic | 0x8000).to_be_bytes();
                let mut parts = data.chunks(MTU).peekable();
                while let Some(body) = parts.next() {
                    let first = out.is_empty();
                    if self == Self::Vp8 {
                        append(&mut out, &[if first { 0x90 } else { 0x80 }, 0x80, hi, lo], body)?;
                    } else {
                        let h = 0x80 | u8::from(!key)*64 | u8::from(first)*8 | u8::from(parts.peek().is_none())*4;
                        append(&mut out, &[h, hi, lo], body)?;
                    }
                }
            }
            Self::Avc => {
                let (at, skip) = start(&data)?;
                if at != 0 { return None; }
                let mut rest = &data[skip..];
                loop {
                    let next = start(rest);
                    let nal = &rest[..next.map_or(rest.len(), |n| n.0)];
                    let (&h, body) = nal.split_first()?;
                    if h & 128 != 0 || !(1..=23).contains(&(h&31)) { return None; }
                    // One byte more than fits would make a single fragment, which RFC 6184 (5.8) forbids.
                    if body.len() <= MTU {
                        append(&mut out, &[], nal)?;
                    } else {
                        for (i, part) in body.chunks(MTU).enumerate() {
                            let f = h&31 | if i == 0 { 128 } else if (i+1)*MTU >= body.len() { 64 } else { 0 };
                            append(&mut out, &[h&0xe0 | 28, f], part)?;
                        }
                    }
                    let Some((_, offset)) = next else { break };
                    rest = &rest[offset..];
                }
            }
        }
        Some(out)
    }

    pub fn parse(self, data: &[u8]) -> Option<Piece> {
        let &h = data.first()?;
        let mut at = 1;
        let (first, key) = match self {
            Self::Audio => return None,
            Self::Vp8 => {
                if h&128 != 0 {
                    let x = *data.get(at)?;
                    at += 1;
                    if x&128 != 0 { at += 1 + usize::from(data.get(at)? & 128 != 0); }
                    at += usize::from(x&64 != 0) + usize::from(x&48 != 0);
                }
                (h&0x1f == 0x10, data.get(at)? & 1 == 0)
            }
            Self::Vp9 => {
                if h&128 != 0 { at += 1 + usize::from(data.get(at)? & 128 != 0); }
                if h&32 != 0 { at += 1 + usize::from(h&16 == 0); }
                if h&0x50 == 0x50 {
                    for i in 0..3 {
                        at += 1;
                        if data.get(at-1)? & 1 == 0 { break; }
                        if i == 2 { return None; }
                    }
                }
                if h&2 != 0 {
                    let s = *data.get(at)?;
                    at += 1;
                    if s&16 != 0 { at += 4*(1+usize::from(s>>5)); }
                    if s&8 != 0 {
                        let n = *data.get(at)?;
                        at += 1;
                        for _ in 0..n { at += 1 + usize::from((data.get(at)?>>2)&3); }
                    }
                }
                (h&8 != 0, h&64 == 0)
            }
            Self::Avc => return avc(data),
        };
        if at >= data.len() { return None; }
        Some(Piece { first, key: first && key, body: data[at..].to_vec(), ..Default::default() })
    }
}

#[derive(Default)]
pub struct Piece {
    pub first: bool,
    pub key: bool,
    pub body: Vec<u8>,
    pub before: Option<u8>,
    pub after: Option<u8>,
}

fn avc(data: &[u8]) -> Option<Piece> {
    let (&h, rest) = data.split_first()?;
    if h & 128 != 0 { return None; }
    let mut p = Piece { first: true, ..Default::default() };
    let prefix = [0, 0, 0, 1];
    match h&31 {
        1..=23 => {
            p.key = h&31 == 5;
            p.body.extend(prefix);
            p.body.extend(data);
        }
        24 => {
            let mut rest = rest;
            while !rest.is_empty() {
                let n = usize::from(u16::from_be_bytes(rest.get(..2)?.try_into().ok()?));
                let nal = rest.get(2..2+n)?;
                let kind = *nal.first()? & 31;
                if nal[0]&128 != 0 || !(1..=23).contains(&kind) { return None; }
                p.key |= kind == 5;
                p.body.extend(prefix);
                p.body.extend(nal);
                rest = &rest[2+n..];
            }
        }
        28 => {
            let (&f, body) = rest.split_first()?;
            if f&192 == 192 || body.is_empty() || !(1..=23).contains(&(f&31)) { return None; }
            let nal = h&0xe0 | f&31;
            p.first = f&128 != 0;
            if p.first {
                p.key = f&31 == 5;
                p.body.extend(prefix);
                p.body.push(nal);
            } else { p.before = Some(nal); }
            if f&64 == 0 { p.after = Some(nal); }
            p.body.extend(body);
        }
        _ => return None,
    }
    (!p.body.is_empty()).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragment_round_trip() {
        for fmt in [Format::Vp8, Format::Vp9, Format::Avc] {
            let mut data = if fmt == Format::Avc { vec![0, 0, 0, 1, 103, 1, 0, 0, 0, 1, 101] } else { vec![0] };
            data.extend(vec![52; 9500]);
            let parts = fmt.split(data.clone().into(), true, 65535).expect("split");
            let mut merged = vec![];
            let mut fu = None;
            let mut key = false;
            for part in parts {
                let p = fmt.parse(&part).expect("packet");
                assert_eq!(fu, p.before);
                fu = p.after;
                key |= p.key;
                merged.extend(p.body);
            }
            assert!(key && fu.is_none());
            assert_eq!(merged, data);
        }
    }

    #[test]
    fn a_fragment_never_stands_alone() {
        for n in [1, MTU - 1, MTU, MTU + 1, MTU + 2, 2 * MTU, 2 * MTU + 1, 2 * MTU + 2] {
            let mut data = vec![0, 0, 0, 1, 101];
            data.extend(vec![52; n - 1]);
            let parts = Format::Avc.split(data.into(), true, 1).expect("split");
            let marks: Vec<u8> = parts.iter().map(|p| if p[0] & 31 == 28 { p[1] & 192 } else { 192 }).collect();
            if parts.len() > 1 {
                assert_eq!((marks[0], marks[marks.len() - 1]), (128, 64), "{n}");
                assert!(marks[1..marks.len() - 1].iter().all(|m| *m == 0));
            } else {
                assert_eq!(marks, [192], "{n}");
            }
        }
    }

    #[test]
    fn hostile_descriptors() {
        for fmt in [Format::Vp8, Format::Vp9, Format::Avc] {
            for h in 0..=255 {
                for n in 0..24 {
                    let _ = fmt.parse(&vec![h; n]);
                }
            }
        }
        assert!(Format::Avc.parse(&[24, 0, 10, 5]).is_none());
        assert!(Format::Avc.split(Bytes::from_static(&[0, 0, 1]), true, 1).is_none());
        assert!(Format::Vp9.parse(&[0x50, 1, 1, 1, 1]).is_none());
    }
}
