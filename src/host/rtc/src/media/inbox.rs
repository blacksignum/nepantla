// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use rtc::interceptor::{Interceptor, Packet, StreamInfo, TaggedPacket};
use rtc::sansio::Protocol;
use rtc::shared::error::Error;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Default)]
pub struct Inbox(Arc<Mutex<VecDeque<TaggedPacket>>>);

impl Inbox {
    pub fn take(&self) -> VecDeque<TaggedPacket> {
        self.0.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }

    pub fn sink(&self) -> Sink {
        Sink { input: self.clone(), output: VecDeque::new() }
    }
}

pub struct Sink {
    input: Inbox,
    output: VecDeque<TaggedPacket>,
}

impl Protocol<TaggedPacket, TaggedPacket, ()> for Sink {
    type Time = Instant;
    type Error = Error;
    type Rout = TaggedPacket;
    type Wout = TaggedPacket;
    type Eout = ();

    fn handle_read(&mut self, p: TaggedPacket) -> Result<(), Error> {
        if let Ok(mut q) = self.input.0.lock() && q.len()<512 {
            match &p.message.packet {
                Packet::Rtp(r) if r.payload.len()>8192 => (),
                Packet::Rtcp(v) if v.len()>64 => (),
                _ => q.push_back(p),
            }
        }
        Ok(())
    }

    fn handle_write(&mut self, p: TaggedPacket) -> Result<(), Error> {
        self.output.push_back(p);
        Ok(())
    }
    fn poll_read(&mut self) -> Option<TaggedPacket> { None }
    fn poll_write(&mut self) -> Option<TaggedPacket> { self.output.pop_front() }
}

impl Interceptor for Sink {
    fn bind_local_stream(&mut self, _: &StreamInfo) {}
    fn unbind_local_stream(&mut self, _: &StreamInfo) {}
    fn bind_remote_stream(&mut self, _: &StreamInfo) {}
    fn unbind_remote_stream(&mut self, _: &StreamInfo) {}
}
