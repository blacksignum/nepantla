// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::HashMap;

const PACKETS: usize = 1024;
const AGE: Duration = Duration::from_millis(1600);
/// Allow retransmissions to borrow up to one second of the bitrate budget to recover from a burst of losses.
const BURST: Duration = Duration::from_secs(1);

type Key = (u32, u16);

#[derive(Default)]
pub struct History {
    /// Packet and last retransmission time, keyed by SSRC and RTP sequence number.
    packets: HashMap<Key, (Packet, Option<Instant>)>,
    order: VecDeque<(Instant, Key)>,
    /// Time when the full retransmission budget becomes available again.
    paid: Option<Instant>,
}

impl History {
    pub fn len(&self) -> usize { self.order.len() }

    pub fn push(&mut self, now: Instant, p: Packet) {
        if self.order.len() >= PACKETS { self.pop(); }
        let key = (p.header.ssrc, p.header.sequence_number);
        self.packets.insert(key, (p, None));
        self.order.push_back((now, key));
    }

    fn pop(&mut self) {
        if let Some((_, key)) = self.order.pop_front() { self.packets.remove(&key); }
    }

    pub fn expire(&mut self, now: Instant) {
        while self.order.front().is_some_and(|(when, _)|now >= *when+AGE) { self.pop(); }
    }

    pub fn forget(&mut self, gone: impl Fn(u32) -> bool) {
        self.packets.retain(|k, _|!gone(k.0));
        self.order.retain(|(_, k)|!gone(k.0));
    }

    pub fn clear(&mut self) {
        self.packets.clear();
        self.order.clear();
    }

    /// Look up a requested packet by SSRC and sequence number. Skip retransmission if the previous copy may
    /// still be in flight or the retransmission budget is exhausted. Each peer request costs one lookup.
    pub fn again(&mut self, now: Instant, ssrc: u32, seq: u16, rtt: u64, rate: u32) -> Option<&Packet> {
        let (p, last) = self.packets.get_mut(&(ssrc, seq))?;
        // Retry after half an RTT, bounded to avoid excessive retries and long stalls if a retransmission is lost.
        if last.is_some_and(|t|now < t+millis((rtt/2).clamp(5, 500))) { return None; }
        let paid = self.paid.map_or(now, |t|t.max(now));
        if paid >= now+BURST { return None; }
        // Charge the full estimated bitrate. Half of it starves recovery after a sudden bandwidth drop.
        self.paid = Some(paid+Duration::from_micros((p.payload.len() as u64+48)*8_000_000/u64::from(rate.max(64_000))));
        *last = Some(now);
        Some(p)
    }
}
