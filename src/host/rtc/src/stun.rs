// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
pub type Id = [u8; 12];

/// Transmit at 0, 0.25, 0.75, 1.75, 3.75, 5.75 and 7.75 seconds. Time out after 9.75 seconds.
const FIRST_RTO: Duration = Duration::from_millis(250);
const MAX_RTO: Duration = Duration::from_secs(2);
const SENDS: u8 = 7;
/// Refresh the NAT mapping until a candidate pair is selected.
pub const KEEPALIVE: Duration = Duration::from_secs(10);

pub struct Binding {
    pub id: Id,
    /// Token of the socket it goes out on.
    pub sock: u64,
    pub server: SocketAddr,
    pub url: String,
    pub next: Instant,
    pub rto: Duration,
    pub sends: u8,
    /// After a successful response, send only keepalives.
    pub done: bool,
}

pub fn id() -> Id {
    let mut id = [0; 12];
    crate::random(&mut id);
    id
}

impl Binding {
    pub fn new(sock: u64, server: SocketAddr, url: String, at: Instant) -> Binding {
        Binding { id: id(), sock, server, url, next: at, rto: FIRST_RTO, sends: 0, done: false }
    }
    pub fn request(&self) -> [u8; 20] {
        let mut m = [0; 20];
        m[1] = 1;
        m[4..8].copy_from_slice(&COOKIE);
        m[8..].copy_from_slice(&self.id);
        m
    }
    /// Return true to send the next request, or false when the transaction times out.
    pub fn due(&mut self, now: Instant) -> bool {
        if self.done {
            self.next = now + KEEPALIVE;
            return true;
        }
        if self.sends >= SENDS {
            return false;
        }
        self.sends += 1;
        self.next = now + self.rto;
        self.rto = (self.rto * 2).min(MAX_RTO);
        true
    }
}

pub fn is_stun(m: &[u8]) -> bool {
    m.len() >= 20 && m[0] < 4 && m[4..8] == COOKIE
}

/// Id of a binding response, and its mapped address or error code.
pub fn response(m: &[u8]) -> Option<(Id, Result<SocketAddr, (u16, String)>)> {
    if !is_stun(m) || !matches!((m[0], m[1]), (1, 1 | 0x11)) {
        return None;
    }
    let id: Id = m[8..20].try_into().ok()?;
    let len = usize::from(u16::from_be_bytes([m[2], m[3]]));
    let mut a = m.get(20..20 + len)?;
    let ok = m[1] == 1;
    let mut plain = None;
    while a.len() >= 4 {
        let (kind, n) = (u16::from_be_bytes([a[0], a[1]]), usize::from(u16::from_be_bytes([a[2], a[3]])));
        let v = a.get(4..4 + n)?;
        match kind {
            0x20 if ok => return Some((id, Ok(address(v, Some(&id))?))),
            1 if ok => plain = address(v, None),
            9 if !ok && n >= 4 => {
                let text = String::from_utf8_lossy(&v[4..]).chars().take(256).collect();
                return Some((id, Err((u16::from(v[2] & 7) * 100 + u16::from(v[3].min(99)), text))));
            }
            _ => {}
        }
        a = a.get(4 + n.next_multiple_of(4)..).unwrap_or(&[]);
    }
    if ok { Some((id, Ok(plain?))) } else { Some((id, Err((0, String::new())))) }
}

fn address(v: &[u8], id: Option<&Id>) -> Option<SocketAddr> {
    let mut key = [0; 16];
    if let Some(id) = id {
        key[..4].copy_from_slice(&COOKIE);
        key[4..].copy_from_slice(id);
    }
    let port = u16::from_be_bytes([v.get(2)? ^ key[0], v.get(3)? ^ key[1]]);
    let mut ip = [0; 16];
    let n = match (v.get(1)?, v.len()) {
        (1, 8) => 4,
        (2, 20) => 16,
        _ => return None,
    };
    for i in 0..n {
        ip[i] = v[4 + i] ^ key[i];
    }
    let ip = if n == 4 { IpAddr::from([ip[0], ip[1], ip[2], ip[3]]) } else { IpAddr::V6(Ipv6Addr::from(ip)) };
    (port != 0 && !ip.is_unspecified()).then_some(SocketAddr::new(ip, port))
}

/// A binding request whose user name begins with our `ufrag`.
pub fn is_for(m: &[u8], ufrag: &[u8]) -> bool {
    if m.len() < 20 || m[..2] != [0, 1] || m[4..8] != 0x2112_A442u32.to_be_bytes() {
        return false;
    }
    let mut at = &m[20..];
    while let [a, b, c, d, rest @ ..] = at {
        let n = usize::from(u16::from_be_bytes([*c, *d]));
        let Some(value) = rest.get(..n) else { return false };
        if [*a, *b] == [0, 6] {
            return value.strip_prefix(ufrag).is_some_and(|r| r.starts_with(b":"));
        }
        at = rest.get(n.next_multiple_of(4)..).unwrap_or(&[]);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_xor_mapped_address_of_rfc_5769() {
        let m = b"\x01\x01\x00\x3c\x21\x12\xa4\x42\xb7\xe7\xa7\x01\xbc\x34\xd6\x86\xfa\x87\xdf\xae\x80\x22\x00\x0b\
            \x74\x65\x73\x74\x20\x76\x65\x63\x74\x6f\x72\x20\x00\x20\x00\x08\x00\x01\xa1\x47\xe1\x12\xa6\x43\x00\x08\x00\x14\
            \x2b\x91\xf5\x99\xfd\x9e\x90\xc3\x8c\x74\x89\xf9\x2a\xf9\xba\x53\xf0\x6b\xe7\xd7\x80\x28\x00\x04\xc0\x7d\x4c\x96";
        let (_, r) = response(m).unwrap();
        assert_eq!(r.unwrap(), "192.0.2.1:32853".parse::<SocketAddr>().unwrap());
        for n in 0..m.len() {
            assert!(response(&m[..n]).is_none());
        }
    }

    #[test]
    fn gives_up_after_the_last_wait() {
        let t = Instant::now();
        let mut b = Binding::new(1, "1.1.1.1:3478".parse().unwrap(), String::new(), t);
        while b.due(b.next) {}
        assert_eq!(b.next - t, Duration::from_millis(9750));
    }
}
