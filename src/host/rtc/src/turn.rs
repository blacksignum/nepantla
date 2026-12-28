// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use crate::net::{self, IN, Net, OUT, Owner};
use crate::trust::{self, Shown};
use bytes::BytesMut;
use rtc::sansio::Protocol;
use rtc::shared::error::Error;
use rtc::shared::turn_framing::TurnStreamDecoder;
use rtc::shared::{TaggedBytesMut, TransportContext, TransportProtocol};
use rtc_turn::client::{Client, ClientConfig, Event};
use rtc_turn::tls::{HandshakeProgress, TurnTlsHandshake, TurnTlsServerName, TurnTlsStream};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::os::fd::{AsRawFd, OwnedFd};
use std::time::{Duration, Instant};

/// Try the next server address if allocation exceeds this deadline.
const ALLOCATION_TIMEOUT: Duration = Duration::from_secs(10);
/// Drop complete packets when the stream backlog exceeds this limit.
const STREAM_MAX: usize = 512 * 1024;
const HELD_PER_PEER: usize = 8;

enum Tls {
    None,
    Handshake(Option<TurnTlsHandshake>),
    /// Wait for certificate verification before sending TURN requests.
    AwaitingTrust(Box<TurnTlsStream>),
    Open(Box<TurnTlsStream>),
}

pub enum Link {
    /// Token of the host socket.
    Udp(u64),
    Stream(Stream),
}

pub struct Stream {
    pub fd: OwnedFd,
    pub token: u64,
    tls: Tls,
    shown: Shown,
    server: (String, u16),
    /// Pending certificate verification request ID.
    pub trust_request_id: Option<u64>,
    decoder: TurnStreamDecoder,
    out: VecDeque<u8>,
    waiting: bool,
}

pub struct Turn {
    pub url: String,
    /// Reuse an allocation across ICE restarts when the server and credentials match.
    pub user: String,
    pub pass: String,
    pub link: Link,
    pub server: SocketAddr,
    /// Local base address used as the candidate's related address.
    pub base: SocketAddr,
    /// Alternative server addresses to try after a timeout.
    pub others: Vec<SocketAddr>,
    pub relayed: Option<SocketAddr>,
    pub deadline: Option<Instant>,
    pub dead: bool,
    pub current: bool,
    pub previous: bool,
    client: Client,
    held: HashMap<IpAddr, VecDeque<(SocketAddr, BytesMut)>>,
}

pub enum Said {
    Relayed,
    Failed(u16, String),
    Data(SocketAddr, BytesMut),
}

impl Turn {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        now: Instant,
        url: String,
        user: String,
        pass: String,
        link: Link,
        server: SocketAddr,
        base: SocketAddr,
        others: Vec<SocketAddr>,
    ) -> Option<Turn> {
        let config = ClientConfig {
            turn_serv_addr: server.to_string(),
            local_addr: base,
            transport_protocol: match link {
                Link::Udp(_) => TransportProtocol::UDP,
                Link::Stream(_) => TransportProtocol::TCP,
            },
            username: user.clone(),
            password: pass.clone(),
            rto_in_ms: 250,
            allocation_refresh_interval_cap: Some(Duration::from_secs(240)),
            ..Default::default()
        };
        let mut client = Client::new(config, rtc_turn::crypto::default_provider().ok()?).ok()?;
        client.allocate(now).ok()?;
        Some(Turn {
            url,
            user,
            pass,
            link,
            server,
            base,
            others,
            relayed: None,
            deadline: Some(now + ALLOCATION_TIMEOUT),
            dead: false,
            current: true,
            previous: false,
            client,
            held: HashMap::new(),
        })
    }

    pub fn protocol(&self) -> &'static str {
        match &self.link {
            Link::Udp(_) => "udp",
            Link::Stream(Stream { tls: Tls::None, .. }) => "tcp",
            Link::Stream(_) => "tls",
        }
    }

    pub fn timeout(&mut self) -> Option<Instant> {
        if self.dead {
            return None;
        }
        [self.client.poll_timeout(), self.deadline].into_iter().flatten().min()
    }

    pub fn expired(&mut self, now: Instant) {
        if self.client.poll_timeout().is_some_and(|t| t <= now) {
            let _ = self.client.handle_timeout(now);
        }
    }

    /// Process a datagram from the TURN server.
    pub fn datagram(&mut self, now: Instant, m: &[u8]) {
        let transport = TransportContext {
            local_addr: self.base,
            peer_addr: self.server,
            transport_protocol: TransportProtocol::UDP,
            ecn: None,
        };
        let _ = self.client.handle_read(TaggedBytesMut { now, transport, message: BytesMut::from(m) });
    }

    /// Read pending stream data. Return false when the stream closes.
    pub fn stream(&mut self, now: Instant) -> bool {
        let Link::Stream(s) = &mut self.link else { return true };
        let mut buf = [0u8; 16384];
        for _ in 0..16 {
            let got = match net::read(&s.fd, &mut buf) {
                Ok(0) => return false,
                Ok(n) => &buf[..n],
                Err(e) if net::would_block(&e) => break,
                Err(_) => return false,
            };
            match &mut s.tls {
                Tls::None => s.decoder.extend_from_slice(got),
                Tls::Open(t) => match t.decrypt(got) {
                    Ok(p) => s.decoder.extend_from_slice(&p),
                    Err(_) => return false,
                },
                // While certificate verification is pending, accept TLS control traffic only. Reject application
                // data.
                Tls::AwaitingTrust(t) => {
                    if !t.decrypt(got).is_ok_and(|p| p.is_empty()) {
                        return false;
                    }
                }
                Tls::Handshake(h) => match h.take().map(|h| h.advance(got)) {
                    Some(Ok(HandshakeProgress::Pending(p))) => *h = Some(p),
                    Some(Ok(HandshakeProgress::Established(mut t))) => {
                        if !t.decrypt(&[]).is_ok_and(|p| p.is_empty()) {
                            return false;
                        }
                        s.tls = Tls::AwaitingTrust(Box::new(t));
                    }
                    Some(Err(e)) => {
                        log::info!("turns: {:?}", e.reason());
                        return false;
                    }
                    None => return false,
                },
            }
            loop {
                match s.decoder.next_message() {
                    Ok(Some(m)) => {
                        let transport = TransportContext {
                            local_addr: self.base,
                            peer_addr: self.server,
                            transport_protocol: TransportProtocol::TCP,
                            ecn: None,
                        };
                        let message = BytesMut::from(&m[..]);
                        let _ = self.client.handle_read(TaggedBytesMut { now, transport, message });
                    }
                    Ok(None) => break,
                    Err(_) => return false,
                }
            }
        }
        true
    }

    /// Queue data for the peer until the TURN permission is available.
    pub fn send(&mut self, now: Instant, peer: SocketAddr, data: BytesMut) {
        let Some(relayed) = self.relayed else { return };
        let Ok(mut relay) = self.client.relay(relayed) else { return };
        match relay.send_to(now, &data, peer) {
            Err(Error::ErrNoPermission) => {
                if relay.create_permission(now, peer).is_err() {
                    return;
                }
                if self.held.len() < 256 || self.held.contains_key(&peer.ip()) {
                    let q = self.held.entry(peer.ip()).or_default();
                    if q.len() < HELD_PER_PEER {
                        q.push_back((peer, data));
                    }
                }
            }
            Err(e) => log::debug!("turn send: {e}"),
            Ok(()) => {}
        }
    }

    /// Process pending TURN events and use `udp` to send datagrams to the server.
    pub fn drive(&mut self, net: &mut Net, mut udp: impl FnMut(u64, &[u8], SocketAddr)) -> Vec<Said> {
        let mut said = Vec::new();
        while let Some(e) = self.client.poll_event() {
            match e {
                Event::AllocateResponse(_, relayed) => {
                    self.relayed = Some(relayed);
                    self.deadline = None;
                    said.push(Said::Relayed);
                }
                Event::AllocateError(_, e) => {
                    let (code, text) = match e {
                        Error::ErrTurnAllocateRejected { code, reason } => (code, reason),
                        e => (701, e.to_string()),
                    };
                    said.push(Said::Failed(code, text));
                }
                Event::TransactionTimeout(_) if self.relayed.is_none() => {
                    said.push(Said::Failed(701, "TURN allocate request timed out.".into()));
                }
                Event::CreatePermissionResponse(_, peer) => {
                    for (peer, data) in self.held.remove(&peer.ip()).unwrap_or_default() {
                        if let Some(Ok(mut r)) = self.relayed.map(|r| self.client.relay(r)) {
                            let _ = r.send_to(net.now, &data, peer);
                        }
                    }
                }
                Event::DataIndicationOrChannelData(_, peer, data) => said.push(Said::Data(peer, data)),
                e => log::debug!("turn: {e:?}"),
            }
        }
        self.flush(net, &mut udp);
        said
    }

    pub fn flush(&mut self, net: &mut Net, udp: &mut dyn FnMut(u64, &[u8], SocketAddr)) {
        match &mut self.link {
            Link::Udp(sock) => {
                while let Some(m) = self.client.poll_write() {
                    udp(*sock, &m.message, self.server);
                }
            }
            Link::Stream(s) => {
                while !matches!(s.tls, Tls::Handshake(_) | Tls::AwaitingTrust(_)) {
                    let Some(m) = self.client.poll_write() else { break };
                    // Drop entire messages to preserve stream framing.
                    if s.out.len() > STREAM_MAX {
                        continue;
                    }
                    match &mut s.tls {
                        Tls::Open(t) => drop(t.encrypt(&m.message)),
                        _ => s.out.extend(&m.message[..]),
                    }
                }
                s.write(net);
            }
        }
    }

    pub fn close(&mut self, net: &mut Net, udp: &mut dyn FnMut(u64, &[u8], SocketAddr)) {
        if let Some(Ok(mut r)) = self.relayed.map(|r| self.client.relay(r)) {
            let _ = r.close(net.now);
        }
        self.flush(net, udp);
        if let Link::Stream(s) = &self.link {
            net.unwatch(&s.fd, s.token);
            unsafe { libc::shutdown(s.fd.as_raw_fd(), libc::SHUT_RDWR) };
        }
        self.dead = true;
    }
}

impl Stream {
    pub fn new(net: &mut Net, owner: Owner, fd: OwnedFd, tls_for: Option<(&str, u16)>) -> Option<Stream> {
        let (tls, shown) = match tls_for {
            Some((host, _)) => {
                let (config, shown) = trust::config()?;
                let h = TurnTlsHandshake::start(&config, &TurnTlsServerName::parse(host).ok()?).ok()?;
                (Tls::Handshake(Some(h)), shown)
            }
            None => (Tls::None, Shown::default()),
        };
        net::no_delay(&fd);
        let token = net.watch(&fd, owner).ok()?;
        let (host, port) = tls_for.unwrap_or_default();
        Some(Stream {
            fd,
            token,
            tls,
            shown,
            server: (host.to_owned(), port),
            trust_request_id: None,
            decoder: TurnStreamDecoder::new(),
            out: VecDeque::new(),
            waiting: false,
        })
    }

    /// Request certificate verification after the TLS handshake completes.
    pub fn doubt(&self) -> Option<Value> {
        let new = matches!(self.tls, Tls::AwaitingTrust(_)) && self.trust_request_id.is_none();
        new.then(|| json!({"what": "trust", "host": self.server.0, "port": self.server.1, "chain": self.shown.take()}))
    }

    pub fn trusted(&mut self) {
        self.tls = match std::mem::replace(&mut self.tls, Tls::None) {
            Tls::AwaitingTrust(t) => Tls::Open(t),
            other => other,
        };
    }

    pub fn write(&mut self, net: &mut Net) {
        match &mut self.tls {
            Tls::Handshake(Some(h)) => self.out.extend(h.take_outgoing()),
            Tls::Open(t) | Tls::AwaitingTrust(t) => self.out.extend(t.take_outgoing()),
            _ => {}
        }
        while !self.out.is_empty() {
            match net::send(&self.fd, self.out.as_slices().0) {
                Ok(n) => drop(self.out.drain(..n)),
                Err(e) if net::would_block(&e) => break,
                Err(_) => {
                    self.out.clear();
                    break;
                }
            }
        }
        if self.waiting == self.out.is_empty() {
            self.waiting = !self.waiting;
            net.change(&self.fd, self.token, if self.waiting { IN | OUT } else { IN });
        }
    }
}
