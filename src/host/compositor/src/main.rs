// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

mod layouts;

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::ffi::CString;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, FileExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nepantla_link::{Answer, Order, recv_with_fd, send_with_fds};
use wayland_protocols::wp::linux_dmabuf::zv1::server::{
    zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_feedback_v1::{self, ZwpLinuxDmabufFeedbackV1},
    zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1},
};
use wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3::{self, ZwpTextInputManagerV3},
    zwp_text_input_v3::{self, ZwpTextInputV3},
};
use wayland_protocols::xdg::shell::server::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::{self, XdgPositioner},
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use wayland_server::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::{self, WlCompositor},
    wl_data_device::{self, WlDataDevice},
    wl_data_device_manager::{self, WlDataDeviceManager},
    wl_data_offer::{self, WlDataOffer},
    wl_data_source::{self, WlDataSource},
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_pointer::{self, WlPointer},
    wl_region::{self, WlRegion},
    wl_seat::{self, WlSeat},
    wl_shm::{self, WlShm},
    wl_shm_pool::{self, WlShmPool},
    wl_subcompositor::{self, WlSubcompositor},
    wl_subsurface::{self, WlSubsurface},
    wl_surface::{self, WlSurface},
    wl_touch::{self, WlTouch},
};
use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New, Resource};

const FRAME: u32 = 1;
const PRESENTED: u32 = 2;
const RELEASE: u32 = 3;
const REFUSED: u32 = 24;
const POINTER: u32 = 4;
const FRAME_DMABUF: u32 = 5;
const BUFFER_GONE: u32 = 6;
const VSYNC: u32 = 7;
const LOAD: u32 = 8;
const RESIZE: u32 = 9;
const EVENT: u32 = 10;
const SETTINGS: u32 = 11;
const DECIDE: u32 = 12;
const NAV: u32 = 13;
const KEYMAP: u32 = 14;
const KEY: u32 = 15;
const FOCUS: u32 = 16;
const SCROLL: u32 = 17;
const IME: u32 = 18;
const JS: u32 = 19;
const EVAL: u32 = 20;
const BIG: u32 = 21;
const PEER: u32 = 22;
const COMMAND: u32 = 23;
const TOUCH: u32 = 25;
const CLIP: u32 = 26;
const CMD_CLEAR_HISTORY: u32 = 2;
const CMD_ANSWER: u32 = 3;
const CMD_REFUSE: u32 = 5;
const CMD_RESTORE: u32 = 9;
const CMD_DRAWN: u32 = 21;
const CMD_PICTURE: u32 = 22;
const CMD_EDIT: u32 = 19;
const CMD_PART: u32 = 20;
const CMD_TRUST: u32 = 11;
const CMD_PASSWORD: u32 = 12;
const CMD_CLIENT_CERTIFICATE: u32 = 48;
const CMD_CLEAR_CACHE: u32 = 13;
const CMD_COMPAT: u32 = 129;
const EV_IME: u32 = 9;
const EV_SURROUNDING: u32 = 10;
const EV_CARET: u32 = 11;
const EV_EVAL_LOST: u32 = 13;
const EV_WINDOW: u32 = 17;
const EV_DIALOG: u32 = 19;
const EV_TLS: u32 = 29;
const EV_AUTH: u32 = 30;
const EV_TOUCHED: u32 = 35;
const EV_HOLDS: u32 = 36;
const EV_CLIENT_CERTIFICATE: u32 = 48;
const IME_PREEDIT: u32 = 1;
const IME_COMMIT: u32 = 2;
const IME_DELETE: u32 = 3;
const IME_DONE: u32 = 4;
const MOD_KEYS: [u32; 10] = [29, 42, 54, 56, 58, 69, 97, 100, 125, 126];
const CONTROL_LOAD: u32 = 1;
const CONTROL_ZOOM: u32 = 2;
const CONTROL_SETTINGS: u32 = 3;
const CONTROL_DECIDE: u32 = 4;
const CONTROL_NAV: u32 = 5;
const CONTROL_CREATE: u32 = 6;
const CONTROL_DESTROY: u32 = 7;
const CONTROL_JS: u32 = 8;
const CONTROL_EVAL: u32 = 9;
const CONTROL_COMMAND: u32 = 10;
const CONTROL_HEADER: usize = 20;
const VIEW_TITLE: &str = "nepantla-view ";
const EV_NAV: u32 = 8;
const SET_HIDDEN: u32 = 1 << 17;
const TOUCH_DOWN: u32 = 0;
const TOUCH_MOVE: u32 = 1;
const TOUCH_UP: u32 = 2;
const TOUCH_CANCEL: u32 = 3;
const LOST: u32 = 1;
const CLIP_TEXT: u32 = 1;
const CLIP_HTML: u32 = 2;
const PEER_COPIED_HTML: u32 = 2;
const PEER_COPIED_TEXT: u32 = 3;
const PEER_PASTE_HTML: u32 = 4;
const PEER_PASTE_TEXT: u32 = 5;
const PEER_PICTURE: u32 = 6;
const HTML: &str = "text/html";
const TEXTS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING"];
const NAVF_RESEND: u32 = 32;
const MAX_DGRAM: usize = 256 * 1024;
const MAX_EVENT: usize = 64 * 1024;
const MAX_BIG: usize = 64 * 1024 * 1024;
const MAX_HELLOS: usize = 32;
const MAX_WAITING: usize = 32;
const MAX_WAITING_BYTES: usize = 64 * 1024 * 1024;
const MAX_OUT: usize = 1024;
const HELLO_TIME: Duration = Duration::from_secs(5);
const TOKEN: usize = 32;
const HELLO: usize = TOKEN + 1;
const MARGIN_NS: u64 = 2_000_000;
const PTR_MOTION: u32 = 0;
const PTR_PRESS: u32 = 1;
const PTR_CANCEL: u32 = 3;
const BTN_CANCEL: u32 = 0x117; // NEPANTLA_BTN_CANCEL
const DMABUF_FDS: u32 = 1;
const MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;
const MOD_LINEAR: u64 = 0;
const FOURCCS: [u32; 4] = [0x3432_5241, 0x3432_5258, 0x3432_4241, 0x3432_4258];
const MOST_REFUSALS: u32 = 20;
const TICK: Duration = Duration::from_millis(16);
const HINT: f64 = 6.0;
const ANSWER: Duration = Duration::from_millis(100);
const UNSEEN: Duration = Duration::from_millis(100);
const PATIENCE: Duration = Duration::from_millis(500);
const RECENT: Duration = Duration::from_secs(5);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Msg {
    kind: u32,
    frame_id: u32,
    buffer_id: u32,
    width: i32,
    height: i32,
    stride: i32,
    format: u32,
    offset: u32,
    pool_size: u32,
    dx: i32,
    dy: i32,
    dw: i32,
    dh: i32,
    pad0: u32,
    commit_ns: u64,
    px: i32,
    py: i32,
    pstate: u32,
    pad1: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DmabufMsg {
    kind: u32,
    frame_id: u32,
    buffer_id: u32,
    width: i32,
    height: i32,
    fourcc: u32,
    planes: u32,
    flags: u32,
    modifier: u64,
    commit_ns: u64,
    offset: [u32; 4],
    stride: [u32; 4],
    dx: i32,
    dy: i32,
    dw: i32,
    dh: i32,
}

const _: () = assert!(std::mem::size_of::<Msg>() == 80);
const _: () = assert!(std::mem::size_of::<DmabufMsg>() == 96);

fn as_bytes<T: Copy>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, std::mem::size_of::<T>()) }
}

fn now_ns() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

fn now_ms() -> u32 {
    (now_ns() / 1_000_000) as u32
}

struct Pool {
    fd: OwnedFd,
    size: Mutex<i32>,
}

enum Kind {
    Shm { pool: Arc<Pool>, offset: i32, stride: i32, format: u32 },
    Dmabuf { planes: Vec<(OwnedFd, u32, u32)>, fourcc: u32, modifier: u64 },
}

struct Buf {
    res: Option<WlBuffer>,
    kind: Kind,
    width: i32,
    height: i32,
    holds: u32,
    sent_gen: u64,
    view: u32,
}

struct Surf {
    res: WlSurface,
    pending: Option<Option<u32>>,
    cbs: Vec<WlCallback>,
    xdg: Option<XdgSurface>,
    toplevel: Option<XdgToplevel>,
    configured: bool,
    entered: bool,
    dmg: Option<[i32; 4]>,
    title: Option<String>,
    sent: u32,
    acked: u32,
}

struct DmabufInfo {
    dev: u64,
    table: OwnedFd,
    table_size: u32,
    formats: Vec<(u32, u64)>,
    known: Vec<(u32, u64)>,
    told: Vec<ZwpLinuxDmabufFeedbackV1>,
}

#[derive(Default)]
struct Params {
    planes: [Option<(OwnedFd, u32, u32)>; 4],
    modifier: Option<u64>,
    used: bool,
}

#[derive(Clone, Default, PartialEq)]
struct TiState {
    enabled: bool,
    text: Option<(String, i32, i32)>,
    hint: u32,
    purpose: u32,
    rect: Option<[i32; 4]>,
}

struct Ti {
    res: ZwpTextInputV3,
    pending: TiState,
    current: TiState,
    commits: u32,
    entered: bool,
}

#[derive(Default)]
struct Sent {
    ime: Option<(bool, u32)>,
    text: Option<(String, i32, i32)>,
    rect: Option<[i32; 4]>,
}

#[derive(Default)]
struct Pace {
    on: bool,
    vsync_ns: u64,
    period_ns: u64,
    ready: Vec<WlCallback>,
    deadline_ns: Option<u64>,
    fired: Option<u64>,
    window: VecDeque<u64>,
}

struct View {
    app: OwnedFd,
    out: VecDeque<(Vec<u8>, Vec<OwnedFd>)>,
    lend_gen: u64,
    sid: Option<u32>,
    out_w: i32,
    out_h: i32,
    density_milli: u32,
    page: Option<Vec<u8>>,
    clear: Option<Vec<u8>>,
    settings: Option<Vec<u8>>,
    js: Option<Vec<u8>>,
    compat: Option<Vec<u8>>,
    part: Option<Vec<u8>>,
    asks: Vec<Vec<u8>>,
    last_eval: u32,
    token: [u8; TOKEN],
    keymap: Option<Vec<u8>>,
    focused: bool,
    hidden: bool,
    pace: Pace,
    waiting: Vec<(WlCallback, u32, Instant)>,
    sent: Sent,
    redraw: bool,
    refusals: u32,
    first: Option<First>,
    held: Option<Instant>,
    kept: Vec<Vec<u8>>,
}

struct Finger {
    view: u32,
    app: i32,
    id: i32,
    x: f64,
    y: f64,
}

#[derive(Default)]
struct First {
    since: Option<Instant>,
    kept: Vec<u8>,
}

struct Hello {
    stream: UnixStream,
    token: Vec<u8>,
    since: Instant,
}

struct State {
    dh: DisplayHandle,
    out_w: i32,
    out_h: i32,
    next_id: u32,
    next_frame: u32,
    serial: u32,
    surfaces: HashMap<u32, Surf>,
    buffers: HashMap<u32, Buf>,
    idle: Vec<WlCallback>,
    pointers: Vec<WlPointer>,
    touches: Vec<WlTouch>,
    fingers: Vec<Finger>,
    used: Option<Instant>,
    devices: Vec<WlDataDevice>,
    copied: Option<WlDataSource>,
    clip: u32,
    outputs: Vec<WlOutput>,
    ptr_surface: Option<WlSurface>,
    pointer_at: Option<(i32, i32)>,
    views: HashMap<u32, View>,
    next_view: u32,
    next_gen: u64,
    focus_view: Option<u32>,
    asked: Option<Option<Child>>,
    dmabuf: Option<DmabufInfo>,
    pace_on: bool,
    control: Option<UnixStream>,
    link: Option<OwnedFd>,
    no_view: Instant,
    rx: Vec<u8>,
    control_rx: Vec<u8>,
    hellos: Vec<Hello>,
    keyboards: Vec<WlKeyboard>,
    keymap: Option<Vec<u8>>,
    kb_entered: Option<WlSurface>,
    ti_wait: bool,
    mods: (u32, u32),
    text_inputs: Vec<Ti>,
}

struct ClientState;

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

impl View {
    fn post(&mut self, bytes: &[u8], fds: &[RawFd]) -> bool {
        if self.out.is_empty() {
            match send_with_fds(self.app.as_raw_fd(), bytes, fds) {
                Ok(()) => return true,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => return false,
            }
        }
        if self.out.len() >= MAX_OUT {
            return false;
        }
        let own: io::Result<Vec<OwnedFd>> = fds.iter().map(|f| unsafe { BorrowedFd::borrow_raw(*f) }.try_clone_to_owned()).collect();
        own.map(|own| self.out.push_back((bytes.to_vec(), own))).is_ok()
    }

    fn flush(&mut self) {
        while let Some((bytes, fds)) = self.out.front() {
            let raw: Vec<RawFd> = fds.iter().map(|f| f.as_raw_fd()).collect();
            match send_with_fds(self.app.as_raw_fd(), bytes, &raw) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                _ => self.out.pop_front(),
            };
        }
    }
}

impl State {
    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn serial(&mut self) -> u32 {
        self.serial += 1;
        self.serial
    }

    fn send_to(&mut self, v: u32, bytes: &[u8], fds: &[RawFd]) -> bool {
        let Some(w) = self.views.get_mut(&v) else { return false };
        w.post(bytes, fds)
    }

    fn fire(&mut self, cb: WlCallback) {
        cb.done(now_ms());
    }

    fn view_of(&self, sid: u32) -> Option<u32> {
        self.views.iter().find(|(_, w)| w.sid == Some(sid)).map(|(k, _)| *k)
    }

    fn surface_view(&self, s: &WlSurface) -> Option<u32> {
        let sid = self.surfaces.iter().find(|(_, x)| x.res.id() == s.id()).map(|(k, _)| *k)?;
        self.view_of(sid)
    }

    fn view_surface(&self, v: u32) -> Option<WlSurface> {
        let s = self.surfaces.get(&self.views.get(&v)?.sid?)?;
        (s.toplevel.is_some() && s.configured).then(|| s.res.clone())
    }

    fn lead_ns(pace: &Pace) -> u64 {
        let p = pace.period_ns;
        let want = match pace.window.iter().max() {
            Some(m) => m + MARGIN_NS,
            None => p / 2,
        };
        want.clamp(1_000_000, p.saturating_sub(1_000_000).max(1_000_000))
    }

    fn presented_cbs(&mut self, v: u32, cbs: Vec<WlCallback>) {
        if cbs.is_empty() {
            return;
        }
        let now = now_ns();
        let direct = self
            .views
            .get(&v)
            .is_none_or(|w| !w.pace.on || w.pace.period_ns == 0 || now.saturating_sub(w.pace.vsync_ns) > 100_000_000);
        if direct {
            for cb in cbs {
                self.fire(cb);
            }
            return;
        }
        let pace = &mut self.views.get_mut(&v).unwrap().pace;
        pace.ready.extend(cbs);
        if pace.deadline_ns.is_none() {
            let lead = Self::lead_ns(pace);
            let p = pace.period_ns;
            let mut target = pace.vsync_ns + p;
            while target.saturating_sub(lead) <= now {
                target += p;
            }
            pace.deadline_ns = Some(target - lead);
        }
    }

    fn fire_ready(&mut self, v: u32) {
        let Some(w) = self.views.get_mut(&v) else { return };
        w.pace.deadline_ns = None;
        w.pace.fired = Some(now_ns());
        let ready = std::mem::take(&mut w.pace.ready);
        for cb in ready {
            self.fire(cb);
        }
    }

    fn tick(&mut self) {
        let mut late = Vec::new();
        for w in self.views.values_mut() {
            let (old, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut w.waiting).into_iter().partition(|(_, _, t)| t.elapsed() >= UNSEEN);
            w.waiting = keep;
            late.extend(old.into_iter().map(|(c, ..)| c));
        }
        late.into_iter().for_each(|c| self.fire(c));
        let views: Vec<u32> = self.views.keys().copied().collect();
        for v in views {
            self.go_on(v, Some(ANSWER));
            if self.views.get(&v).and_then(|w| w.held).is_some_and(|t| t.elapsed() >= PATIENCE) {
                self.let_go(v);
            }
        }
    }

    fn note_commit(&mut self, v: u32) {
        let Some(w) = self.views.get_mut(&v) else { return };
        let pace = &mut w.pace;
        let Some(fired) = pace.fired.take() else { return };
        let r = now_ns() - fired;
        if r > pace.period_ns {
            return;
        }
        pace.window.push_back(r);
        if pace.window.len() > 32 {
            pace.window.pop_front();
        }
    }

    fn release(&mut self, bid: u32) {
        if let Some(b) = self.buffers.get_mut(&bid) {
            b.holds = b.holds.saturating_sub(1);
            if b.holds == 0 {
                if let Some(r) = &b.res {
                    r.release();
                }
            }
        }
        self.maybe_free(bid);
    }

    fn maybe_free(&mut self, bid: u32) {
        let free = matches!(self.buffers.get(&bid), Some(b) if b.res.is_none() && b.holds == 0);
        if !free {
            return;
        }
        let b = self.buffers.remove(&bid).unwrap();
        if matches!(b.kind, Kind::Dmabuf { .. }) && self.views.get(&b.view).is_some_and(|w| w.lend_gen == b.sent_gen) {
            let m = Msg { kind: BUFFER_GONE, buffer_id: bid, ..Default::default() };
            self.send_to(b.view, as_bytes(&m), &[]);
        }
        for s in self.surfaces.values_mut() {
            if s.pending == Some(Some(bid)) {
                s.pending = Some(None);
            }
        }
    }

    fn configure(&mut self, sid: u32) {
        let w = self.view_of(sid).and_then(|v| self.views.get(&v).map(|w| (v, w)));
        let (width, height) = w.map_or((self.out_w, self.out_h), |(_, w)| (w.out_w, w.out_h - i32::from(w.redraw && w.out_h > 1)));
        let active = w.is_some_and(|(v, w)| w.focused && self.focus_view == Some(v));
        let hidden = w.is_some_and(|(_, w)| w.hidden);
        let serial = self.serial();
        let Some(s) = self.surfaces.get_mut(&sid) else { return };
        let (Some(tl), Some(xs)) = (&s.toplevel, &s.xdg) else { return };
        s.sent = serial;
        let mut states = vec![xdg_toplevel::State::Fullscreen as u32];
        if active {
            states.push(xdg_toplevel::State::Activated as u32);
        }
        if hidden && tl.version() >= 6 {
            states.push(xdg_toplevel::State::Suspended as u32);
        }
        let states: Vec<u8> = states.iter().flat_map(|v| v.to_ne_bytes()).collect();
        tl.configure(width, height, states);
        xs.configure(serial);
    }

    fn configure_all(&mut self) {
        let sids: Vec<u32> = self.surfaces.iter().filter(|(_, s)| s.toplevel.is_some()).map(|(k, _)| *k).collect();
        for sid in sids {
            self.configure(sid);
        }
    }

    fn bind(&mut self, v: u32, sid: u32) {
        let Some(w) = self.views.get_mut(&v) else { return };
        if w.sid == Some(sid) {
            return;
        }
        w.sid = Some(sid);
        self.configure(sid);
        if self.focus_view == Some(v) {
            self.sync_focus();
        }
    }

    fn unbind(&mut self, sid: u32) {
        if let Some(v) = self.view_of(sid) {
            self.views.get_mut(&v).unwrap().sid = None;
        }
    }

    fn refused(&mut self, v: u32, bid: u32) {
        let Some(Buf { kind: Kind::Dmabuf { modifier, .. }, view, .. }) = self.buffers.get(&bid) else { return };
        if *view != v || *modifier == MOD_LINEAR || self.views[&v].refusals >= MOST_REFUSALS {
            return;
        }
        let Some(d) = &mut self.dmabuf else { return };
        if d.formats.iter().any(|(_, m)| *m != MOD_LINEAR) {
            let Some((table, size)) = format_table(&linear()) else { return };
            eprintln!("nepantla-compositor: the app cannot read modifier {modifier:x}; linear from now on");
            (d.table, d.table_size, d.formats) = (table, size, linear());
            d.known.extend(linear());
            d.told.retain(Resource::is_alive);
            let told = d.told.clone();
            told.iter().for_each(|fb| self.send_feedback(fb));
        }
        let Some(w) = self.views.get_mut(&v) else { return };
        w.redraw = true;
        w.refusals += 1;
        if let Some(sid) = w.sid {
            self.configure(sid);
        }
    }

    fn commit(&mut self, sid: u32) {
        let view = self.view_of(sid);
        let Some(s) = self.surfaces.get_mut(&sid) else { return };
        let newbuf = s.pending.take();
        let cbs = std::mem::take(&mut s.cbs);
        let dmg = s.dmg.take();
        let top = s.toplevel.is_some() && s.configured;
        let view = view.filter(|_| top);
        let nb = newbuf.flatten().filter(|b| self.buffers.contains_key(b));
        if let Some(v) = view {
            if self.focus_view == Some(v) && self.views[&v].focused && self.kb_entered.is_none() {
                self.sync_focus();
            }
        }
        let Some(s) = self.surfaces.get_mut(&sid) else { return };
        if view.is_some() && nb.is_some() && !s.entered {
            for o in &self.outputs {
                if o.id().same_client_as(&s.res.id()) {
                    s.res.enter(o);
                }
            }
            s.entered = true;
        }
        if let (Some(v), Some(bid)) = (view, nb) {
            self.note_commit(v);
            if self.views.get_mut(&v).is_some_and(|w| std::mem::take(&mut w.redraw)) {
                self.configure(sid);
            }
            let frame_id = self.next_frame;
            self.next_frame += 1;
            if self.lend(v, bid, frame_id, dmg) {
                let b = self.buffers.get_mut(&bid).unwrap();
                b.holds += 1;
                b.view = v;
                self.views.get_mut(&v).unwrap().waiting.extend(cbs.into_iter().map(|c| (c, frame_id, Instant::now())));
            } else {
                if let Some(r) = &self.buffers[&bid].res {
                    r.release();
                }
                self.idle.extend(cbs);
            }
        } else {
            if let Some(bid) = nb {
                let b = &self.buffers[&bid];
                if b.holds == 0 {
                    if let Some(r) = &b.res {
                        r.release();
                    }
                }
            }
            self.idle.extend(cbs);
        }
    }

    fn lend(&mut self, v: u32, bid: u32, frame_id: u32, dmg: Option<[i32; 4]>) -> bool {
        let [x0, y0, x1, y1] = dmg.unwrap_or([0, 0, 0, 0]);
        let gen_now = self.views[&v].lend_gen;
        let b = &self.buffers[&bid];
        match &b.kind {
            Kind::Shm { pool, offset, stride, format } => {
                let m = Msg {
                    kind: FRAME,
                    frame_id,
                    buffer_id: bid,
                    width: b.width,
                    height: b.height,
                    stride: *stride,
                    format: *format,
                    offset: *offset as u32,
                    pool_size: *pool.size.lock().unwrap() as u32,
                    dx: x0,
                    dy: y0,
                    dw: x1 - x0,
                    dh: y1 - y0,
                    commit_ns: now_ns(),
                    ..Default::default()
                };
                let fd = pool.fd.as_raw_fd();
                self.send_to(v, as_bytes(&m), &[fd])
            }
            Kind::Dmabuf { planes, fourcc, modifier } => {
                let first = b.sent_gen != gen_now;
                let mut m = DmabufMsg {
                    kind: FRAME_DMABUF,
                    frame_id,
                    buffer_id: bid,
                    width: b.width,
                    height: b.height,
                    fourcc: *fourcc,
                    planes: planes.len() as u32,
                    flags: if first { DMABUF_FDS } else { 0 },
                    modifier: *modifier,
                    commit_ns: now_ns(),
                    dx: x0,
                    dy: y0,
                    dw: x1 - x0,
                    dh: y1 - y0,
                    ..Default::default()
                };
                for (i, (_, off, stride)) in planes.iter().enumerate() {
                    m.offset[i] = *off;
                    m.stride[i] = *stride;
                }
                let fds: Vec<RawFd> = if first { planes.iter().map(|p| p.0.as_raw_fd()).collect() } else { Vec::new() };
                let ok = self.send_to(v, as_bytes(&m), &fds);
                if ok {
                    self.buffers.get_mut(&bid).unwrap().sent_gen = gen_now;
                }
                ok
            }
        }
    }

    fn new_view(&mut self, app: OwnedFd) {
        let Some(token) = new_token() else { return };
        self.next_view += 1;
        self.next_gen += 1;
        let v = self.next_view;
        let pace = Pace { on: self.pace_on, ..Pace::default() };
        self.views.insert(
            v,
            View {
                app,
                out: VecDeque::new(),
                lend_gen: self.next_gen,
                sid: None,
                out_w: self.out_w,
                out_h: self.out_h,
                density_milli: 0,
                page: None,
                clear: None,
                settings: None,
                js: None,
                compat: None,
                part: None,
                asks: Vec::new(),
                last_eval: 0,
                token,
                keymap: None,
                focused: false,
                hidden: false,
                pace,
                waiting: Vec::new(),
                sent: Sent::default(),
                redraw: false,
                refusals: 0,
                first: None,
                held: None,
                kept: Vec::new(),
            },
        );
        eprintln!("nepantla-compositor: app connected, view {v}");
        self.send_view(v);
    }

    fn drop_view(&mut self, v: u32) {
        let surface = self.view_surface(v);
        let Some(w) = self.views.remove(&v) else { return };
        let held: Vec<u32> = self.buffers.iter().filter(|(_, b)| b.holds > 0 && b.view == v).map(|(k, _)| *k).collect();
        for bid in held {
            self.buffers.get_mut(&bid).unwrap().holds = 1;
            self.release(bid);
        }
        for (cb, ..) in w.waiting {
            self.fire(cb);
        }
        for cb in w.pace.ready {
            self.fire(cb);
        }
        if let (Some(s), Some(p)) = (&surface, self.ptr_surface.clone()) {
            if s.id() == p.id() {
                let serial = self.serial();
                for ptr in &self.pointers {
                    if ptr.id().same_client_as(&p.id()) {
                        ptr.leave(serial, &p);
                        if ptr.version() >= 5 {
                            ptr.frame();
                        }
                    }
                }
                self.ptr_surface = None;
            }
        }
        if let Some(s) = &surface {
            self.cancel_touch(v, s);
        }
        self.fingers.retain(|f| f.view != v);
        if self.focus_view == Some(v) {
            self.focus_view = None;
        }
        self.sync_focus();
        self.send_control(CONTROL_DESTROY, v, 0, 0, &[]);
        eprintln!("nepantla-compositor: app gone, view {v}");
        if self.views.is_empty() {
            self.no_view = Instant::now();
            self.tell(0);
        }
    }

    fn tell(&mut self, id: u32) {
        let Some(link) = &self.link else { return };
        let answer = Answer { id, open: self.views.len() as u32, idle: self.no_view.elapsed() };
        if let Err(e) = nepantla_link::send_answer(link, &answer) {
            eprintln!("nepantla-compositor: broker not told: {e}");
        }
    }

    fn on_link(&mut self) -> bool {
        while let Some(link) = &self.link {
            match nepantla_link::next_order(link) {
                Ok(Order::Hand(app)) => self.new_view(app),
                Ok(Order::Ask(id)) => self.tell(id),
                Err(e) if nepantla_link::retry(&e) => return true,
                Ok(Order::Close) | Err(_) => return false,
            }
        }
        true
    }

    fn send_control(&mut self, kind: u32, view: u32, a: u32, b: u32, payload: &[&[u8]]) {
        let Some(s) = &mut self.control else { return };
        let len = payload.iter().map(|p| p.len()).sum::<usize>();
        let mut v = Vec::with_capacity(CONTROL_HEADER + len);
        for x in [kind, view, a, b, len as u32] {
            v.extend_from_slice(&x.to_ne_bytes());
        }
        for p in payload {
            v.extend_from_slice(p);
        }
        if s.write_all(&v).is_err() {
            self.control_gone();
        }
    }

    fn control_gone(&mut self) {
        self.control = None;
        self.control_rx.clear();
        eprintln!("nepantla-compositor: control gone");
        let lost: Vec<(u32, u32)> = self.views.iter().map(|(v, w)| (*v, w.last_eval)).collect();
        for (v, last) in lost {
            self.forward(v, EV_EVAL_LOST, 0, last, &[]);
        }
    }

    fn send_view(&mut self, v: u32) {
        let Some(w) = self.views.get(&v) else { return };
        let (density, settings, page) = (w.density_milli, w.settings.clone(), w.page.clone());
        let (js, compat, part, token) = (w.js.clone(), w.compat.clone(), w.part.clone(), w.token);
        self.send_control(CONTROL_CREATE, v, 0, 0, &[&token]);
        if density != 0 {
            self.send_control(CONTROL_ZOOM, v, density, 0, &[]);
        }
        if let Some(d) = settings {
            self.send_settings(v, &d);
        }
        if let Some(list) = js {
            self.send_control(CONTROL_JS, v, 0, 0, &[&token, &list]);
        }
        for d in [compat, part].into_iter().flatten() {
            self.send_page(v, &d);
        }
        if let Some(d) = self.views.get_mut(&v).and_then(|w| w.clear.take()) {
            self.send_page(v, &d);
        }
        if let Some(d) = page {
            self.send_page(v, &d);
            if let Some(w) = self.views.get_mut(&v).filter(|_| posts(&d)) {
                w.page = None;
            }
        }
        for d in self.views.get_mut(&v).map(|w| std::mem::take(&mut w.asks)).unwrap_or_default() {
            if word(&d, 0) == EVAL { self.on_eval(v, &d) } else { self.send_page(v, &d) }
        }
    }

    fn on_control(&mut self, s: UnixStream) {
        self.control = Some(s);
        self.control_rx.clear();
        eprintln!("nepantla-compositor: control connected");
        let mut ids: Vec<u32> = self.views.keys().copied().collect();
        ids.sort_unstable();
        for v in ids {
            self.send_view(v);
        }
    }

    fn on_settings(&mut self, v: u32, d: &[u8]) {
        if word(d, 12) as usize > d.len() - 16 {
            eprintln!("nepantla-compositor: view {v} bad settings of {} bytes", d.len());
            return;
        }
        self.send_settings(v, d);
        let Some(w) = self.views.get_mut(&v) else { return };
        w.settings = Some(d.to_vec());
        let hidden = word(d, 4) & SET_HIDDEN != 0;
        if std::mem::replace(&mut w.hidden, hidden) != hidden {
            if let Some(sid) = w.sid {
                self.configure(sid);
            }
        }
    }

    fn send_settings(&mut self, v: u32, d: &[u8]) {
        self.send_control(CONTROL_SETTINGS, v, word(d, 4), word(d, 8), &[&d[12..]]);
    }

    fn send_page(&mut self, v: u32, d: &[u8]) {
        if word(d, 0) == LOAD {
            self.send_control(CONTROL_LOAD, v, word(d, 4), word(d, 8), &[&d[16..]]);
        } else {
            self.send_control(CONTROL_COMMAND, v, word(d, 4), word(d, 8), &[&d[12..]]);
        }
    }

    fn on_command(&mut self, v: u32, d: &[u8]) {
        let kind = word(d, 4);
        let waits = self.control.is_none();
        if kind == CMD_EDIT {
            self.used = Some(Instant::now());
        }
        self.send_page(v, d);
        let Some(w) = self.views.get_mut(&v) else { return };
        match kind {
            CMD_RESTORE => w.page = Some(d.to_vec()),
            CMD_CLEAR_HISTORY => {
                if let Some(p) = w.page.as_mut().filter(|p| word(p, 0) == COMMAND) {
                    p[8..12].copy_from_slice(&1u32.to_ne_bytes());
                }
            }
            CMD_COMPAT => w.compat = Some(d.to_vec()),
            CMD_PART => w.part = Some(d.to_vec()),
            CMD_CLEAR_CACHE if waits => w.clear = Some(d.to_vec()),
            CMD_DRAWN if waits => {
                w.asks.retain(|d| word(d, 0) == EVAL);
                w.asks.push(d.to_vec());
            }
            CMD_PICTURE if waits => self.hand_pipe(v, PEER_PICTURE, |_| ()),
            _ => {}
        }
    }

    fn on_js(&mut self, v: u32, d: &[u8]) {
        let Some(w) = self.views.get_mut(&v) else { return };
        let (list, token) = (d[16..].to_vec(), w.token);
        w.js = Some(list.clone());
        self.send_control(CONTROL_JS, v, 0, 0, &[&token, &list]);
    }

    fn on_eval(&mut self, v: u32, d: &[u8]) {
        let queued: usize = self.views.values().flat_map(|w| &w.asks).map(|d| d.len()).sum();
        let Some(w) = self.views.get_mut(&v) else { return };
        let (id, token) = (word(d, 8), w.token);
        if self.control.is_none() {
            if w.asks.len() < MAX_WAITING && queued + d.len() <= MAX_WAITING_BYTES {
                w.asks.push(d.to_vec());
            } else if id != 0 {
                self.forward(v, EV_EVAL_LOST, id, 0, &[]);
            }
            return;
        }
        if id != 0 {
            w.last_eval = id;
        }
        self.send_control(CONTROL_EVAL, v, id, word(d, 12), &[&token, &d[16..]]);
    }

    fn on_hello(&mut self, i: usize) -> bool {
        let h = &mut self.hellos[i];
        let mut buf = [0u8; HELLO];
        let want = HELLO - h.token.len();
        match h.stream.read(&mut buf[..want]) {
            Ok(n) if n > 0 => h.token.extend_from_slice(&buf[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => return true,
            _ => return false,
        }
        if h.token.len() < HELLO {
            return true;
        }
        let found = self.views.iter().find(|(_, w)| w.token[..] == h.token[..TOKEN]);
        let Some((v, _)) = found else {
            eprintln!("nepantla-compositor: web process with an unknown token refused");
            return false;
        };
        let (v, kind, fd) = (*v, u32::from(h.token[TOKEN]), h.stream.as_raw_fd());
        if kind > 1 && kind != PEER_PICTURE || !self.hand(v, kind, fd) {
            eprintln!("nepantla-compositor: view {v} web process lost");
        }
        false
    }

    fn read_control(&mut self) {
        let mut buf = vec![0u8; MAX_EVENT];
        loop {
            let Some(s) = &self.control else { return };
            let n = unsafe { libc::recv(s.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT) };
            if n > 0 {
                self.control_rx.extend_from_slice(&buf[..n as usize]);
                continue;
            }
            let e = io::Error::last_os_error().raw_os_error();
            if n < 0 && (e == Some(libc::EAGAIN) || e == Some(libc::EINTR)) {
                break;
            }
            self.control_gone();
            return;
        }
        while self.control_rx.len() >= CONTROL_HEADER {
            let r = &self.control_rx;
            let (kind, view, a, b, len) = (word(r, 0), word(r, 4), word(r, 8), word(r, 12), word(r, 16) as usize);
            if len > MAX_EVENT {
                eprintln!("nepantla-compositor: control event of {len} bytes refused");
                self.control_gone();
                return;
            }
            if self.control_rx.len() < CONTROL_HEADER + len {
                break;
            }
            let payload: Vec<u8> = self.control_rx.drain(..CONTROL_HEADER + len).skip(CONTROL_HEADER).collect();
            self.on_event(view, kind, a, b, &payload);
        }
    }

    fn forward(&mut self, v: u32, kind: u32, a: u32, b: u32, payload: &[u8]) -> bool {
        self.views.get_mut(&v).is_some_and(|w| {
            let mut buf = Vec::with_capacity(16 + payload.len());
            for x in [EVENT, kind, a, b] {
                buf.extend_from_slice(&x.to_ne_bytes());
            }
            buf.extend_from_slice(payload);
            w.post(&buf, &[])
        })
    }

    fn on_event(&mut self, v: u32, kind: u32, a: u32, b: u32, payload: &[u8]) {
        if kind == EV_TOUCHED {
            return self.go_on(v, Some(Duration::ZERO));
        }
        if kind == EV_HOLDS {
            return if a == 0 { self.let_go(v) } else { self.hold(v) };
        }
        if !self.forward(v, kind, a, b, payload) {
            let none = 0u32.to_ne_bytes();
            match kind {
                EV_NAV => self.send_control(CONTROL_DECIDE, v, a, (b & NAVF_RESEND == 0) as u32, &[]),
                EV_WINDOW => self.send_control(CONTROL_COMMAND, v, CMD_REFUSE, a, &[&none]),
                EV_DIALOG => self.send_control(CONTROL_COMMAND, v, CMD_ANSWER, a, &[&none]),
                EV_TLS => self.send_control(CONTROL_COMMAND, v, CMD_TRUST, a, &[&none]),
                EV_AUTH => self.send_control(CONTROL_COMMAND, v, CMD_PASSWORD, a, &[&none]),
                EV_CLIENT_CERTIFICATE => self.send_control(CONTROL_COMMAND, v, CMD_CLIENT_CERTIFICATE, a, &[&none]),
                _ => {}
            }
        }
    }

    fn on_load(&mut self, v: u32, d: &[u8]) {
        let (ul, hl, el) = (word(d, 4) as usize, word(d, 8) as usize, word(d, 12) as usize);
        if 16 + ul + hl + el != d.len() {
            eprintln!("nepantla-compositor: view {v} bad load of {} bytes", d.len());
            return;
        }
        let waits = self.control.is_none();
        self.send_page(v, d);
        if let Some(w) = self.views.get_mut(&v) {
            w.page = (waits || !posts(d)).then(|| d.to_vec());
        }
    }

    fn on_resize(&mut self, v: u32, m: &Msg) {
        let (w, h) = (m.width.clamp(16, 8192), m.height.clamp(16, 8192));
        let density = m.pool_size.clamp(500, 8000);
        let Some(view) = self.views.get_mut(&v) else { return };
        let resized = (w, h) != (view.out_w, view.out_h);
        let zoom = density != view.density_milli;
        (view.out_w, view.out_h, view.density_milli) = (w, h, density);
        let sid = view.sid;
        if let (true, Some(sid)) = (resized, sid) {
            self.configure(sid);
        }
        if zoom {
            self.send_control(CONTROL_ZOOM, v, density, 0, &[]);
        }
    }

    fn on_app(&mut self, v: u32) {
        let mut buf = std::mem::take(&mut self.rx);
        buf.resize(MAX_DGRAM, 0);
        self.app_messages(v, &mut buf);
        self.rx = buf;
    }

    fn app_messages(&mut self, v: u32, buf: &mut [u8]) {
        loop {
            let Some(fd) = self.views.get(&v).map(|w| w.app.as_raw_fd()) else { return };
            let (n, big) = recv_with_fd(fd, buf);
            if n < 0 {
                let e = io::Error::last_os_error().raw_os_error();
                if e == Some(libc::EAGAIN) || e == Some(libc::EINTR) {
                    return;
                }
            }
            if n >= 16 && matches!(word(buf, 0), LOAD | SETTINGS | KEYMAP | IME | JS | EVAL | BIG | COMMAND | TOUCH | CLIP) {
                let mut d = buf[..n as usize].to_vec();
                if word(&d, 0) == BIG {
                    let Some(whole) = big.and_then(|f| read_big(f, word(&d, 8) as usize)) else {
                        eprintln!("nepantla-compositor: view {v} big message refused");
                        continue;
                    };
                    d = whole;
                }
                match word(&d, 0) {
                    LOAD => self.on_load(v, &d),
                    SETTINGS => self.on_settings(v, &d),
                    KEYMAP => self.on_keymap(v, &d),
                    IME => self.on_ime(v, &d),
                    JS => self.on_js(v, &d),
                    EVAL => self.on_eval(v, &d),
                    COMMAND => self.on_command(v, &d),
                    TOUCH => self.on_touch(v, &d),
                    CLIP => self.on_clip(word(&d, 4)),
                    _ => {}
                }
                continue;
            }
            if n != std::mem::size_of::<Msg>() as isize {
                self.drop_view(v);
                return;
            }
            let m: Msg = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast()) };
            match m.kind {
                PRESENTED | REFUSED => {
                    if m.kind == REFUSED {
                        self.refused(v, m.buffer_id);
                    }
                    let Some(w) = self.views.get_mut(&v) else { return };
                    let (fire, keep): (Vec<_>, Vec<_>) =
                        std::mem::take(&mut w.waiting).into_iter().partition(|(_, f, _)| *f <= m.frame_id);
                    w.waiting = keep;
                    self.presented_cbs(v, fire.into_iter().map(|(c, ..)| c).collect());
                }
                VSYNC => {
                    if let Some(w) = self.views.get_mut(&v) {
                        w.pace.vsync_ns = m.commit_ns;
                        if (4_000_000..50_000_000).contains(&m.pool_size) {
                            w.pace.period_ns = m.pool_size as u64;
                        }
                    }
                }
                RELEASE => {
                    if self.buffers.get(&m.buffer_id).is_some_and(|b| b.view == v) {
                        self.release(m.buffer_id);
                    }
                }
                POINTER => self.inject_pointer(v, &m),
                RESIZE => self.on_resize(v, &m),
                DECIDE => self.send_control(CONTROL_DECIDE, v, m.buffer_id, m.pstate, &[]),
                NAV => self.send_control(CONTROL_NAV, v, m.pstate, 0, &[]),
                KEY => self.on_key(v, &m),
                FOCUS => self.on_focus(v, m.pstate == 1),
                SCROLL => self.on_scroll(v, &m),
                _ => {}
            }
        }
    }

    fn pointer_focus(&mut self, top: &WlSurface, x: f64, y: f64) -> bool {
        if self.ptr_surface.as_ref().is_some_and(|s| s.id() == top.id()) {
            return false;
        }
        if let Some(old) = self.ptr_surface.take() {
            if old.is_alive() {
                let serial = self.serial();
                for p in &self.pointers {
                    if p.id().same_client_as(&old.id()) {
                        p.leave(serial, &old);
                        if p.version() >= 5 {
                            p.frame();
                        }
                    }
                }
            }
        }
        let serial = self.serial();
        for p in &self.pointers {
            if p.id().same_client_as(&top.id()) {
                p.enter(serial, top, x, y);
            }
        }
        self.ptr_surface = Some(top.clone());
        self.pointer_at = None;
        true
    }

    fn inject_pointer(&mut self, v: u32, m: &Msg) {
        let Some(top) = self.view_surface(v) else { return };
        let (x, y) = (m.px as f64, m.py as f64);
        if m.pstate == PTR_PRESS {
            self.used = Some(Instant::now());
        }
        self.pointer_focus(&top, x, y);
        let serial = self.serial();
        for p in &self.pointers {
            if !p.id().same_client_as(&top.id()) {
                continue;
            }
            if m.pstate == PTR_MOTION {
                p.motion(now_ms(), x, y);
            } else {
                if m.pstate == PTR_CANCEL {
                    for state in [wl_pointer::ButtonState::Pressed, wl_pointer::ButtonState::Released] {
                        p.button(serial, now_ms(), BTN_CANCEL, state);
                        if p.version() >= 5 {
                            p.frame();
                        }
                    }
                }
                let state = if m.pstate == PTR_PRESS { wl_pointer::ButtonState::Pressed } else { wl_pointer::ButtonState::Released };
                p.button(serial, now_ms(), 0x110, state);
            }
            if p.version() >= 5 {
                p.frame();
            }
        }
        if m.pstate == PTR_MOTION {
            self.pointer_at = Some((m.px, m.py));
        }
    }

    fn hold(&mut self, v: u32) {
        if let Some(w) = self.views.get_mut(&v) {
            w.held = Some(Instant::now());
        }
    }

    fn let_go(&mut self, v: u32) {
        let Some(w) = self.views.get_mut(&v) else { return };
        w.held = None;
        for d in std::mem::take(&mut w.kept) {
            self.on_touch(v, &d);
        }
    }

    fn on_touch(&mut self, v: u32, d: &[u8]) {
        let (action, by) = (word(d, 4), word(d, 8) as i32);
        if action == TOUCH_DOWN {
            self.used = Some(Instant::now());
        }
        let Some(w) = self.views.get_mut(&v) else { return };
        if w.held.is_some() {
            return w.kept.push(d.to_vec());
        }
        let Some(top) = self.view_surface(v) else { return self.fingers.retain(|f| f.view != v) };
        if action == TOUCH_CANCEL {
            return self.cancel_touch(v, &top);
        }
        if action == TOUCH_MOVE && self.waits(v, d) {
            return;
        }
        self.go_on(v, None);
        if action == TOUCH_DOWN {
            let (x, y) = d[16..].chunks_exact(12).find(|p| word(p, 0) as i32 == by).map_or((0.0, 0.0), place);
            self.fingers.retain(|f| (f.view, f.app) != (v, by));
            let id = (0..).find(|n| self.fingers.iter().all(|f| f.id != *n)).unwrap_or(0);
            let alone = self.fingers.iter().all(|f| f.view != v);
            if let Some(w) = self.views.get_mut(&v) {
                w.first = alone.then(First::default);
            }
            self.fingers.push(Finger { view: v, app: by, id, x, y });
        }
        self.touch(v, &top, d);
        if action == TOUCH_UP {
            self.fingers.retain(|f| (f.view, f.app) != (v, by));
            if self.fingers.iter().all(|f| f.view != v) {
                self.hold(v);
            }
        }
    }

    fn touch(&mut self, v: u32, top: &WlSurface, d: &[u8]) {
        let (action, by, time, serial) = (word(d, 4), word(d, 8) as i32, word(d, 12), self.serial());
        for t in self.touches.iter().filter(|t| t.id().same_client_as(&top.id())) {
            for p in d[16..].chunks_exact(12) {
                let (app, (x, y)) = (word(p, 0) as i32, place(p));
                let Some(f) = self.fingers.iter().find(|f| (f.view, f.app) == (v, app)) else { continue };
                match action {
                    TOUCH_DOWN if app == by => t.down(serial, time, top, f.id, x, y),
                    TOUCH_UP if app == by => t.up(serial, time, f.id),
                    _ => t.motion(time, f.id, x, y),
                }
            }
            t.frame();
        }
    }

    fn waits(&mut self, v: u32, d: &[u8]) -> bool {
        let Some(first) = self.views.get(&v).and_then(|w| w.first.as_ref()) else { return false };
        let hint = first.since.is_none().then(|| self.fingers.iter().find(|f| f.view == v).map(|f| (f.x, f.y))).flatten();
        if let (Some((x, y)), Some(top), Some(p)) = (hint, self.view_surface(v), d[16..].chunks_exact(12).next()) {
            let (dx, dy) = (place(p).0 - x, place(p).1 - y);
            let part = (HINT / dx.hypot(dy).max(HINT)).min(1.0);
            let mut hint = d[..28].to_vec();
            for (at, n) in [(20, x + dx * part), (24, y + dy * part)] {
                hint[at..at + 4].copy_from_slice(&((n * 256.0) as i32).to_ne_bytes());
            }
            self.touch(v, &top, &hint);
        }
        if let Some(first) = self.views.get_mut(&v).and_then(|w| w.first.as_mut()) {
            first.since = first.since.or(Some(Instant::now()));
            first.kept = d.to_vec();
        }
        true
    }

    fn go_on(&mut self, v: u32, after: Option<Duration>) {
        let Some(w) = self.views.get_mut(&v) else { return };
        if w.first.as_ref().is_some_and(|f| after.is_some_and(|t| f.since.is_none_or(|s| s.elapsed() < t))) {
            return;
        }
        let Some(first) = w.first.take().filter(|f| !f.kept.is_empty()) else { return };
        if let Some(top) = self.view_surface(v) {
            self.touch(v, &top, &first.kept);
        }
    }

    fn cancel_touch(&mut self, v: u32, top: &WlSurface) {
        let (gone, others) = std::mem::take(&mut self.fingers).into_iter().partition::<Vec<_>, _>(|f| f.view == v);
        self.fingers = others;
        if gone.is_empty() {
            return;
        }
        if let Some(w) = self.views.get_mut(&v) {
            w.first = None;
        }
        let serial = self.serial();
        for t in self.touches.iter().filter(|t| t.id().same_client_as(&top.id())) {
            for f in &gone {
                t.up(serial, LOST, f.id);
            }
            t.frame();
        }
    }

    fn on_clip(&mut self, has: u32) {
        self.clip = has;
        if let Some(old) = self.copied.take().filter(Resource::is_alive) {
            old.cancelled();
        }
        self.offer_all();
    }

    fn offer_all(&mut self) {
        for d in self.devices.clone() {
            self.offer(&d);
        }
    }

    fn recent(&self) -> bool {
        self.used.is_some_and(|t| t.elapsed() < RECENT)
    }

    fn offer(&mut self, d: &WlDataDevice) {
        let made = d.client().filter(|_| self.clip != 0).and_then(|c| c.create_resource::<WlDataOffer, (), State>(&self.dh, d.version(), ()).ok());
        let Some(offer) = made else { return d.selection(None) };
        d.data_offer(&offer);
        if self.clip & CLIP_HTML != 0 {
            offer.offer(HTML.into());
        }
        if self.clip & CLIP_TEXT != 0 {
            TEXTS.iter().for_each(|t| offer.offer((*t).into()));
        }
        d.selection(Some(&offer));
    }

    fn on_copied(&mut self, source: Option<WlDataSource>) {
        if let Some(source) = source.as_ref().filter(|_| self.kb_entered.is_none() && !self.recent()) {
            source.cancelled();
            return self.offer_all();
        }
        let same = |a: &WlDataSource, b: &WlDataSource| a.id() == b.id();
        if let Some(old) = self.copied.take().filter(|old| old.is_alive() && !source.as_ref().is_some_and(|s| same(old, s))) {
            old.cancelled();
        }
        let Some(source) = source else { return };
        self.clip = 0;
        let types = source.data::<Mutex<Vec<String>>>().map(|t| t.lock().unwrap().clone()).unwrap_or_default();
        let text = TEXTS.iter().find(|t| types.iter().any(|has| has == **t));
        let html = types.iter().any(|t| t == HTML);
        if let Some(v) = self.focus_view.or_else(|| self.views.keys().next().copied()).filter(|_| html || text.is_some()) {
            if html {
                self.hand_pipe(v, PEER_COPIED_HTML, |fd| source.send(HTML.into(), fd));
            }
            self.hand_pipe(v, PEER_COPIED_TEXT, |fd| text.into_iter().for_each(|t| source.send((*t).into(), fd)));
        }
        self.copied = Some(source);
    }

    fn hand_pipe(&mut self, v: u32, kind: u32, write: impl FnOnce(BorrowedFd)) {
        let mut ends = [0; 2];
        if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return;
        }
        let (read, end) = unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
        if self.hand(v, kind, read.as_raw_fd()) {
            write(end.as_fd());
        }
    }

    fn hand(&mut self, v: u32, kind: u32, fd: RawFd) -> bool {
        let mut head = [0u8; 16];
        head[..4].copy_from_slice(&PEER.to_ne_bytes());
        head[4..8].copy_from_slice(&kind.to_ne_bytes());
        self.send_to(v, &head, &[fd])
    }

    fn send_keymap(&mut self, k: &WlKeyboard) {
        let Some(text) = &self.keymap else { return };
        match keymap_fd(text) {
            Some(fd) => k.keymap(wl_keyboard::KeymapFormat::XkbV1, fd.as_fd(), text.len() as u32 + 1),
            None => eprintln!("nepantla-compositor: keymap fd failed"),
        }
    }

    fn apply_keymap(&mut self, text: Vec<u8>) {
        if self.keymap.as_ref() == Some(&text) {
            return;
        }
        self.keymap = Some(text);
        let entered = self.kb_entered.clone();
        let serial = self.serial();
        for k in self.keyboards.clone() {
            self.send_keymap(&k);
            if entered.as_ref().is_some_and(|s| k.id().same_client_as(&s.id())) {
                k.modifiers(serial, self.mods.0, 0, self.mods.1, 0);
            }
        }
    }

    fn on_keymap(&mut self, v: u32, d: &[u8]) {
        if word(d, 4) != 1 || d.len() <= 16 {
            eprintln!("nepantla-compositor: view {v} keymap refused: format {} size {}", word(d, 4), d.len());
            return;
        }
        let text = d[16..].to_vec();
        let Some(w) = self.views.get_mut(&v) else { return };
        w.keymap = Some(text.clone());
        if self.focus_view == Some(v) || self.keymap.is_none() {
            self.apply_keymap(text);
        }
    }

    fn enter_keyboard(&mut self, k: &WlKeyboard, s: &WlSurface) {
        let serial = self.serial();
        k.enter(serial, s, Vec::new());
        k.modifiers(serial, self.mods.0, 0, self.mods.1, 0);
    }

    fn on_focus(&mut self, v: u32, on: bool) {
        let Some(w) = self.views.get_mut(&v) else { return };
        w.focused = on;
        if on {
            self.focus_view = Some(v);
        }
        self.sync_focus();
    }

    fn sync_focus(&mut self) {
        let fv = self.focus_view.filter(|v| self.views.get(v).is_some_and(|w| w.focused));
        let want = fv.and_then(|v| self.view_surface(v));
        let same = match (&self.kb_entered, &want) {
            (Some(a), Some(b)) => a.id() == b.id(),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        if let Some(old) = self.kb_entered.take() {
            if old.is_alive() {
                let serial = self.serial();
                for k in &self.keyboards {
                    if k.id().same_client_as(&old.id()) {
                        k.leave(serial, &old);
                    }
                }
                for t in &mut self.text_inputs {
                    if t.entered {
                        t.res.leave(&old);
                        t.entered = false;
                        t.pending = TiState::default();
                        t.current = TiState::default();
                    }
                }
            }
            if let Some(ov) = self.surface_view(&old) {
                self.report_ime(ov);
            }
        }
        if let (Some(s), Some(v)) = (want, fv) {
            if let Some(text) = self.views[&v].keymap.clone() {
                self.apply_keymap(text);
            }
            for k in self.keyboards.clone() {
                if k.id().same_client_as(&s.id()) {
                    self.enter_keyboard(&k, &s);
                }
            }
            self.kb_entered = Some(s);
        }
        self.ti_wait = false;
        self.configure_all();
        self.ti_wait = self.kb_entered.is_some();
        self.enter_text_inputs();
    }

    fn enter_text_inputs(&mut self) {
        if !self.ti_wait || self.surfaces.values().any(|s| s.xdg.is_some() && s.toplevel.is_some() && s.acked < s.sent) {
            return;
        }
        self.ti_wait = false;
        let Some(s) = self.kb_entered.clone() else { return };
        for t in &mut self.text_inputs {
            if !t.entered && t.res.id().same_client_as(&s.id()) {
                t.res.enter(&s);
                t.entered = true;
            }
        }
    }

    fn on_key(&mut self, v: u32, m: &Msg) {
        let Some(s) = self.kb_entered.clone().filter(|_| self.focus_view == Some(v)) else {
            return;
        };
        if m.pstate == 1 {
            self.used = Some(Instant::now());
        }
        let (code, dep, locked) = (m.buffer_id, m.width as u32, m.height as u32);
        let modkey = MOD_KEYS.contains(&code);
        let changed = (dep, locked) != self.mods;
        self.mods = (dep, locked);
        let state = if m.pstate == 1 { wl_keyboard::KeyState::Pressed } else { wl_keyboard::KeyState::Released };
        let serial = self.serial();
        for k in &self.keyboards {
            if !k.id().same_client_as(&s.id()) {
                continue;
            }
            if changed && !modkey {
                k.modifiers(serial, dep, 0, locked, 0);
            }
            k.key(serial, now_ms(), code, state);
            if changed && modkey {
                k.modifiers(serial, dep, 0, locked, 0);
            }
        }
    }

    fn on_scroll(&mut self, v: u32, m: &Msg) {
        let Some(top) = self.view_surface(v) else { return };
        let (x, y) = (m.px as f64, m.py as f64);
        let entered = self.pointer_focus(&top, x, y);
        let moved = entered || self.pointer_at != Some((m.px, m.py));
        let t = now_ms();
        for p in &self.pointers {
            if !p.id().same_client_as(&top.id()) {
                continue;
            }
            if moved {
                p.motion(t, x, y);
                if p.version() >= 5 {
                    p.frame();
                }
            }
            if p.version() >= 5 {
                p.axis_source(wl_pointer::AxisSource::Wheel);
            }
            for (axis, v) in [(wl_pointer::Axis::VerticalScroll, m.dx), (wl_pointer::Axis::HorizontalScroll, m.dy)] {
                if v == 0 {
                    continue;
                }
                if p.version() >= 8 {
                    p.axis_value120(axis, v);
                } else if p.version() >= 5 && v / 120 != 0 {
                    p.axis_discrete(axis, v / 120);
                }
                p.axis(t, axis, v as f64 / 12.0);
            }
            if p.version() >= 5 {
                p.frame();
            }
        }
        self.pointer_at = Some((m.px, m.py));
    }

    fn on_ime(&mut self, v: u32, d: &[u8]) {
        let (op, a, b) = (word(d, 4), word(d, 8), word(d, 12));
        let text = String::from_utf8_lossy(&d[16..]).into_owned();
        let focused = self.focus_view == Some(v);
        let Some(t) = self.text_inputs.iter().find(|t| focused && t.entered && t.current.enabled) else {
            return;
        };
        match op {
            IME_PREEDIT => t.res.preedit_string((!text.is_empty()).then_some(text), a as i32, b as i32),
            IME_COMMIT => t.res.commit_string(Some(text)),
            IME_DELETE => t.res.delete_surrounding_text(a, b),
            IME_DONE => t.res.done(t.commits),
            _ => return,
        }
    }

    fn report_ime(&mut self, v: u32) {
        let surface = self.view_surface(v);
        let here = surface.is_some_and(|s| self.kb_entered.as_ref().is_some_and(|k| k.id() == s.id()));
        let cur = if here {
            self.text_inputs.iter().find(|t| t.entered && t.current.enabled).map(|t| t.current.clone()).unwrap_or_default()
        } else {
            TiState::default()
        };
        let Some(mut sent) = self.views.get_mut(&v).map(|w| std::mem::take(&mut w.sent)) else { return };
        self.report_ime_to(v, &cur, &mut sent);
        if let Some(w) = self.views.get_mut(&v) {
            w.sent = sent;
        }
    }

    fn report_ime_to(&mut self, v: u32, cur: &TiState, sent: &mut Sent) {
        let ime = (cur.enabled, if cur.enabled { cur.purpose | cur.hint << 8 } else { 0 });
        if sent.ime.is_none() && !cur.enabled {
            return;
        }
        if sent.ime != Some(ime) && self.forward(v, EV_IME, ime.0 as u32, ime.1, &[]) {
            sent.ime = Some(ime);
            if cur.enabled {
                sent.text = None;
                sent.rect = None;
            }
        }
        if !cur.enabled {
            return;
        }
        if cur.text.is_some() && cur.text != sent.text {
            let (mut text, mut cursor, mut anchor) = cur.text.clone().unwrap();
            if matches!(cur.purpose, 8 | 9) || cur.hint & 0x40 != 0 {
                (text, cursor, anchor) = (String::new(), 0, 0);
            }
            if self.forward(v, EV_SURROUNDING, cursor as u32, anchor as u32, text.as_bytes()) {
                sent.text = cur.text.clone();
            }
        }
        if let Some(r) = cur.rect.filter(|_| cur.rect != sent.rect) {
            let wh: Vec<u8> = [r[2], r[3]].iter().flat_map(|v| v.to_ne_bytes()).collect();
            if self.forward(v, EV_CARET, r[0] as u32, r[1] as u32, &wh) {
                sent.rect = cur.rect;
            }
        }
    }

    fn learn_layouts(&mut self) {
        if let Some(asked) = self.asked.take() {
            self.dmabuf = dmabuf_info(asked);
        }
    }

    fn send_feedback(&self, fb: &ZwpLinuxDmabufFeedbackV1) {
        let Some(d) = &self.dmabuf else { return };
        fb.format_table(d.table.as_fd(), d.table_size);
        let dev = d.dev.to_ne_bytes().to_vec();
        fb.main_device(dev.clone());
        fb.tranche_target_device(dev);
        let idx: Vec<u8> = (0..d.formats.len() as u16).flat_map(|i| i.to_ne_bytes()).collect();
        fb.tranche_formats(idx);
        fb.tranche_flags(zwp_linux_dmabuf_feedback_v1::TrancheFlags::empty());
        fb.tranche_done();
        fb.done();
    }
}

fn keymap_fd(text: &[u8]) -> Option<OwnedFd> {
    let name = CString::new("nepantla-keymap").ok()?;
    let raw = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING) };
    if raw < 0 {
        return None;
    }
    let mut f = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(raw) });
    f.write_all(text).ok()?;
    f.write_all(&[0]).ok()?;
    let fd = OwnedFd::from(f);
    let seals = libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_WRITE | libc::F_SEAL_SEAL;
    unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_ADD_SEALS, seals) };
    Some(fd)
}

fn posts(d: &[u8]) -> bool {
    word(d, 0) == LOAD && d[16 + word(d, 4) as usize + word(d, 8) as usize..].starts_with(b"\0POST")
}

fn word(d: &[u8], i: usize) -> u32 {
    u32::from_ne_bytes(d[i..i + 4].try_into().unwrap())
}

fn place(finger: &[u8]) -> (f64, f64) {
    (f64::from(word(finger, 4) as i32) / 256.0, f64::from(word(finger, 8) as i32) / 256.0)
}

fn new_token() -> Option<[u8; TOKEN]> {
    let mut raw = [0u8; TOKEN / 2];
    let n = unsafe { libc::getrandom(raw.as_mut_ptr().cast(), raw.len(), 0) };
    if n != raw.len() as isize {
        return None;
    }
    let mut token = [0u8; TOKEN];
    for (i, b) in raw.iter().enumerate() {
        token[2 * i] = b"0123456789abcdef"[(b >> 4) as usize];
        token[2 * i + 1] = b"0123456789abcdef"[(b & 15) as usize];
    }
    Some(token)
}

fn read_big(fd: OwnedFd, size: usize) -> Option<Vec<u8>> {
    if !(16..=MAX_BIG).contains(&size) {
        return None;
    }
    let file = std::fs::File::from(fd);
    let kind = file.metadata().ok()?;
    if !kind.is_file() || kind.len() < size as u64 {
        return None;
    }
    let mut d = vec![0u8; size];
    file.read_exact_at(&mut d, 0).ok()?;
    Some(d)
}

fn render_node() -> Option<String> {
    if let Ok(p) = std::env::var("NEPANTLA_DRM_NODE") {
        return Some(p).filter(|p| !p.is_empty());
    }
    let mut nodes: Vec<String> = std::fs::read_dir("/dev/dri")
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path().to_string_lossy().into_owned())
        .filter(|p| p.contains("renderD"))
        .collect();
    nodes.sort();
    nodes.into_iter().next()
}

fn linear() -> Vec<(u32, u64)> {
    FOURCCS.map(|f| (f, MOD_LINEAR)).to_vec()
}

fn format_table(formats: &[(u32, u64)]) -> Option<(OwnedFd, u32)> {
    let mut table = Vec::new();
    for (f, m) in formats {
        table.extend_from_slice(&f.to_ne_bytes());
        table.extend_from_slice(&0u32.to_ne_bytes());
        table.extend_from_slice(&m.to_ne_bytes());
    }
    let fd = unsafe { libc::memfd_create(c"nepantla-formats".as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING) };
    if fd < 0 {
        return None;
    }
    let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
    file.write_all(&table).ok()?;
    let fd: OwnedFd = file.into();
    unsafe {
        libc::fcntl(fd.as_raw_fd(), libc::F_ADD_SEALS, libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_WRITE | libc::F_SEAL_SEAL)
    };
    Some((fd, table.len() as u32))
}

fn dmabuf_info(asked: Option<Child>) -> Option<DmabufInfo> {
    let mut formats = asked.map(layouts::answer).unwrap_or_default();
    formats.retain(|(_, m)| *m != MOD_INVALID);
    if formats.is_empty() {
        formats = linear();
    }
    let node = render_node()?;
    let dev = std::fs::metadata(&node).ok()?.rdev();
    let (table, table_size) = format_table(&formats)?;
    let mods: BTreeSet<u64> = formats.iter().map(|(_, m)| *m).collect();
    eprintln!("nepantla-compositor: dmabuf on {node} ({}:{}), modifiers {mods:x?}", libc::major(dev), libc::minor(dev));
    Some(DmabufInfo { dev, table, table_size, known: formats.clone(), formats, told: Vec::new() })
}

impl GlobalDispatch<WlCompositor, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<WlCompositor>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(r, ());
    }
}

impl Dispatch<WlCompositor, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                let sid = state.id();
                let res = init.init(id, sid);
                state.surfaces.insert(
                    sid,
                    Surf {
                        res,
                        pending: None,
                        cbs: Vec::new(),
                        xdg: None,
                        toplevel: None,
                        configured: false,
                        entered: false,
                        dmg: None,
                        title: None,
                        sent: 0,
                        acked: 0,
                    },
                );
            }
            wl_compositor::Request::CreateRegion { id } => {
                init.init(id, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, u32> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlSurface,
        request: wl_surface::Request,
        sid: &u32,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_surface::Request::Attach { buffer, .. } => {
                if let Some(s) = state.surfaces.get_mut(sid) {
                    s.pending = Some(buffer.and_then(|b| b.data::<u32>().copied()));
                }
            }
            wl_surface::Request::Damage { x, y, width, height }
            | wl_surface::Request::DamageBuffer { x, y, width, height } => {
                if let (Some(s), true) = (state.surfaces.get_mut(sid), width > 0 && height > 0) {
                    let r = [x, y, x + width, y + height];
                    s.dmg = Some(match s.dmg {
                        None => r,
                        Some(d) => [d[0].min(r[0]), d[1].min(r[1]), d[2].max(r[2]), d[3].max(r[3])],
                    });
                }
            }
            wl_surface::Request::Frame { callback } => {
                let cb = init.init(callback, ());
                if let Some(s) = state.surfaces.get_mut(sid) {
                    s.cbs.push(cb);
                }
            }
            wl_surface::Request::Commit => state.commit(*sid),
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &WlSurface, sid: &u32) {
        state.unbind(*sid);
        if let Some(s) = state.surfaces.remove(sid) {
            if state.kb_entered.as_ref().is_some_and(|k| k.id() == s.res.id()) {
                state.kb_entered = None;
                state.ti_wait = false;
                for t in &mut state.text_inputs {
                    t.entered = false;
                }
            }
        }
        state.enter_text_inputs();
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlCallback, _: wl_callback::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl Dispatch<WlRegion, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlRegion, _: wl_region::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl GlobalDispatch<WlSubcompositor, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<WlSubcompositor>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(r, ());
    }
}

impl Dispatch<WlSubcompositor, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlSubcompositor,
        request: wl_subcompositor::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_subcompositor::Request::GetSubsurface { id, .. } = request {
            init.init(id, ());
        }
    }
}

impl Dispatch<WlSubsurface, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlSubsurface, _: wl_subsurface::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<WlShm>, _: &(), init: &mut DataInit<'_, Self>) {
        let shm = init.init(r, ());
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for State {
    fn request(_: &mut Self, _: &Client, shm: &WlShm, request: wl_shm::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            if size <= 0 {
                shm.post_error(wl_shm::Error::InvalidFd, "bad pool size");
                return;
            }
            init.init(id, Arc::new(Pool { fd, size: Mutex::new(size) }));
        }
    }
}

impl Dispatch<WlShmPool, Arc<Pool>> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        res: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Arc<Pool>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer { id, offset, width, height, stride, format } => {
                let format = match format.into_result() {
                    Ok(f @ (wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888)) => f as u32,
                    _ => {
                        res.post_error(wl_shm::Error::InvalidFormat, "format");
                        return;
                    }
                };
                let size = *pool.size.lock().unwrap() as i64;
                if width <= 0 || height <= 0 || width > 8192 || height > 8192 || stride < width * 4 || offset < 0
                    || offset as i64 + stride as i64 * height as i64 > size
                {
                    res.post_error(wl_shm::Error::InvalidStride, "bad buffer geometry");
                    return;
                }
                let bid = state.id();
                let buffer = init.init(id, bid);
                state.buffers.insert(
                    bid,
                    Buf {
                        res: Some(buffer),
                        kind: Kind::Shm { pool: pool.clone(), offset, stride, format },
                        width,
                        height,
                        holds: 0,
                        sent_gen: u64::MAX,
                        view: 0,
                    },
                );
            }
            wl_shm_pool::Request::Resize { size } => {
                let mut s = pool.size.lock().unwrap();
                if size > *s {
                    *s = size;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, u32> for State {
    fn request(_: &mut Self, _: &Client, _: &WlBuffer, _: wl_buffer::Request, _: &u32, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: ClientId, _: &WlBuffer, bid: &u32) {
        if let Some(b) = state.buffers.get_mut(bid) {
            b.res = None;
        }
        state.maybe_free(*bid);
    }
}

impl GlobalDispatch<ZwpLinuxDmabufV1, ()> for State {
    fn bind(state: &mut Self, _: &DisplayHandle, _: &Client, r: New<ZwpLinuxDmabufV1>, _: &(), init: &mut DataInit<'_, Self>) {
        let d = init.init(r, ());
        state.learn_layouts();
        let Some(info) = &state.dmabuf else { return };
        if d.version() >= 4 {
            return;
        }
        if d.version() >= 3 {
            for (f, m) in &info.formats {
                d.modifier(*f, (m >> 32) as u32, *m as u32);
            }
        } else {
            for f in FOURCCS {
                d.format(f);
            }
        }
    }
}

impl Dispatch<ZwpLinuxDmabufV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpLinuxDmabufV1,
        request: zwp_linux_dmabuf_v1::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwp_linux_dmabuf_v1::Request::CreateParams { params_id } => {
                init.init(params_id, Mutex::new(Params::default()));
            }
            zwp_linux_dmabuf_v1::Request::GetDefaultFeedback { id }
            | zwp_linux_dmabuf_v1::Request::GetSurfaceFeedback { id, .. } => {
                let fb = init.init(id, ());
                state.send_feedback(&fb);
                if let Some(d) = &mut state.dmabuf {
                    d.told.retain(Resource::is_alive);
                    d.told.push(fb);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpLinuxDmabufFeedbackV1, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZwpLinuxDmabufFeedbackV1,
        _: zwp_linux_dmabuf_feedback_v1::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

enum Made {
    Ok(u32, Vec<(OwnedFd, u32, u32)>, u64),
    Failed(Option<(zwp_linux_buffer_params_v1::Error, &'static str)>),
}

fn take_params(state: &State, params: &Mutex<Params>, width: i32, height: i32, format: u32, flags: u32) -> Made {
    use zwp_linux_buffer_params_v1::Error as E;
    let mut p = params.lock().unwrap();
    if p.used {
        return Made::Failed(Some((E::AlreadyUsed, "params already used")));
    }
    p.used = true;
    let n = p.planes.iter().take_while(|x| x.is_some()).count();
    if n == 0 || p.planes[n..].iter().any(|x| x.is_some()) {
        return Made::Failed(Some((E::Incomplete, "missing planes")));
    }
    if width <= 0 || height <= 0 || width > 8192 || height > 8192 {
        return Made::Failed(Some((E::InvalidDimensions, "bad dimensions")));
    }
    let modifier = p.modifier.unwrap_or(MOD_INVALID);
    let known = state.dmabuf.as_ref().is_some_and(|d| d.known.contains(&(format, modifier)));
    if !known || flags != 0 {
        return Made::Failed(None);
    }
    let planes: Vec<(OwnedFd, u32, u32)> = p.planes.iter_mut().take(n).map(|x| x.take().unwrap()).collect();
    Made::Ok(format, planes, modifier)
}

fn add_dmabuf(state: &mut State, buffer_res: WlBuffer, bid: u32, w: i32, h: i32, fourcc: u32, planes: Vec<(OwnedFd, u32, u32)>, modifier: u64) {
    state.buffers.insert(
        bid,
        Buf { res: Some(buffer_res), kind: Kind::Dmabuf { planes, fourcc, modifier }, width: w, height: h, holds: 0, sent_gen: u64::MAX, view: 0 },
    );
}

impl Dispatch<ZwpLinuxBufferParamsV1, Mutex<Params>> for State {
    fn request(
        state: &mut Self,
        client: &Client,
        res: &ZwpLinuxBufferParamsV1,
        request: zwp_linux_buffer_params_v1::Request,
        params: &Mutex<Params>,
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use zwp_linux_buffer_params_v1::Error as E;
        match request {
            zwp_linux_buffer_params_v1::Request::Add { fd, plane_idx, offset, stride, modifier_hi, modifier_lo } => {
                let mut p = params.lock().unwrap();
                if p.used {
                    res.post_error(E::AlreadyUsed, "params already used");
                } else if plane_idx >= 4 {
                    res.post_error(E::PlaneIdx, "plane index");
                } else if p.planes[plane_idx as usize].is_some() {
                    res.post_error(E::PlaneSet, "plane already set");
                } else {
                    let m = ((modifier_hi as u64) << 32) | modifier_lo as u64;
                    if p.modifier.is_some_and(|x| x != m) {
                        res.post_error(E::InvalidFormat, "modifier differs between planes");
                        return;
                    }
                    p.modifier = Some(m);
                    p.planes[plane_idx as usize] = Some((fd, offset, stride));
                }
            }
            zwp_linux_buffer_params_v1::Request::Create { width, height, format, flags } => {
                match take_params(state, params, width, height, format, u32::from(flags)) {
                    Made::Ok(fourcc, planes, modifier) => {
                        let bid = state.id();
                        match client.create_resource::<WlBuffer, u32, State>(dh, 1, bid) {
                            Ok(b) => {
                                res.created(&b);
                                add_dmabuf(state, b, bid, width, height, fourcc, planes, modifier);
                            }
                            Err(_) => res.failed(),
                        }
                    }
                    Made::Failed(Some((e, why))) => res.post_error(e, why),
                    Made::Failed(None) => res.failed(),
                }
            }
            zwp_linux_buffer_params_v1::Request::CreateImmed { buffer_id, width, height, format, flags } => {
                match take_params(state, params, width, height, format, u32::from(flags)) {
                    Made::Ok(fourcc, planes, modifier) => {
                        let bid = state.id();
                        let b = init.init(buffer_id, bid);
                        add_dmabuf(state, b, bid, width, height, fourcc, planes, modifier);
                    }
                    Made::Failed(Some((e, why))) => res.post_error(e, why),
                    Made::Failed(None) => res.post_error(E::InvalidWlBuffer, "unsupported buffer"),
                }
            }
            _ => {}
        }
    }
}

impl GlobalDispatch<WlOutput, ()> for State {
    fn bind(state: &mut Self, _: &DisplayHandle, _: &Client, r: New<WlOutput>, _: &(), init: &mut DataInit<'_, Self>) {
        let o = init.init(r, ());
        let mm = |px: i32| (px as f64 * 25.4 / 96.0).round() as i32;
        o.geometry(0, 0, mm(state.out_w), mm(state.out_h), wl_output::Subpixel::Unknown, "Nepantla".into(), "WebView".into(), wl_output::Transform::Normal);
        o.mode(wl_output::Mode::Current | wl_output::Mode::Preferred, state.out_w, state.out_h, 60000);
        if o.version() >= 2 {
            o.scale(1);
            o.done();
        }
        state.outputs.push(o);
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlOutput, _: wl_output::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: ClientId, r: &WlOutput, _: &()) {
        state.outputs.retain(|o| o.id() != r.id());
    }
}

impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<WlSeat>, _: &(), init: &mut DataInit<'_, Self>) {
        let s = init.init(r, ());
        s.capabilities(wl_seat::Capability::Pointer | wl_seat::Capability::Keyboard | wl_seat::Capability::Touch);
        if s.version() >= 2 {
            s.name("nepantla".into());
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlSeat, request: wl_seat::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match request {
            wl_seat::Request::GetPointer { id } => {
                let p = init.init(id, ());
                state.pointers.push(p);
            }
            wl_seat::Request::GetKeyboard { id } => {
                let k = init.init(id, ());
                state.send_keymap(&k);
                if k.version() >= 4 {
                    k.repeat_info(0, 0);
                }
                if let Some(s) = state.kb_entered.clone() {
                    if k.id().same_client_as(&s.id()) {
                        state.enter_keyboard(&k, &s);
                    }
                }
                state.keyboards.push(k);
            }
            wl_seat::Request::GetTouch { id } => state.touches.push(init.init(id, ())),
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlPointer, _: wl_pointer::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: ClientId, r: &WlPointer, _: &()) {
        state.pointers.retain(|p| p.id() != r.id());
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlKeyboard, _: wl_keyboard::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: ClientId, r: &WlKeyboard, _: &()) {
        state.keyboards.retain(|k| k.id() != r.id());
    }
}

impl GlobalDispatch<ZwpTextInputManagerV3, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<ZwpTextInputManagerV3>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(r, ());
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpTextInputManagerV3,
        request: zwp_text_input_manager_v3::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zwp_text_input_manager_v3::Request::GetTextInput { id, .. } = request {
            let res = init.init(id, ());
            let mut entered = false;
            if let Some(s) = state.kb_entered.as_ref().filter(|_| !state.ti_wait) {
                if res.id().same_client_as(&s.id()) {
                    res.enter(s);
                    entered = true;
                }
            }
            state.text_inputs.push(Ti { res, pending: TiState::default(), current: TiState::default(), commits: 0, entered });
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn request(state: &mut Self, _: &Client, r: &ZwpTextInputV3, request: zwp_text_input_v3::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let Some(t) = state.text_inputs.iter_mut().find(|t| t.res.id() == r.id()) else { return };
        match request {
            zwp_text_input_v3::Request::Enable => t.pending = TiState { enabled: true, ..TiState::default() },
            zwp_text_input_v3::Request::Disable => t.pending.enabled = false,
            zwp_text_input_v3::Request::SetSurroundingText { text, cursor, anchor } => t.pending.text = Some((text, cursor, anchor)),
            zwp_text_input_v3::Request::SetContentType { hint, purpose } => {
                t.pending.hint = match hint {
                    wayland_server::WEnum::Value(h) => h.bits(),
                    wayland_server::WEnum::Unknown(u) => u,
                };
                t.pending.purpose = match purpose {
                    wayland_server::WEnum::Value(p) => p as u32,
                    wayland_server::WEnum::Unknown(u) => u,
                };
            }
            zwp_text_input_v3::Request::SetCursorRectangle { x, y, width, height } => t.pending.rect = Some([x, y, width, height]),
            zwp_text_input_v3::Request::Commit => {
                t.commits = t.commits.wrapping_add(1);
                t.current = t.pending.clone();
                if t.entered {
                    if let Some(v) = state.kb_entered.clone().and_then(|s| state.surface_view(&s)) {
                        state.report_ime(v);
                    }
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, r: &ZwpTextInputV3, _: &()) {
        state.text_inputs.retain(|t| t.res.id() != r.id());
    }
}

impl Dispatch<WlTouch, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &WlTouch, _: wl_touch::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}

    fn destroyed(state: &mut Self, _: ClientId, r: &WlTouch, _: &()) {
        state.touches.retain(|t| t.id() != r.id());
    }
}

impl GlobalDispatch<WlDataDeviceManager, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<WlDataDeviceManager>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(r, ());
    }
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlDataDeviceManager,
        request: wl_data_device_manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_data_device_manager::Request::CreateDataSource { id } => {
                init.init(id, Mutex::default());
            }
            wl_data_device_manager::Request::GetDataDevice { id, .. } => {
                let d = init.init(id, ());
                if state.clip != 0 {
                    state.offer(&d);
                }
                state.devices.push(d);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, Mutex<Vec<String>>> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlDataSource,
        request: wl_data_source::Request,
        types: &Mutex<Vec<String>>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let wl_data_source::Request::Offer { mime_type } = request {
            types.lock().unwrap().push(mime_type);
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, r: &WlDataSource, _: &Mutex<Vec<String>>) {
        if state.copied.as_ref().is_some_and(|c| c.id() == r.id()) {
            state.copied = None;
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlDataDevice, request: wl_data_device::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let wl_data_device::Request::SetSelection { source, .. } = request {
            state.on_copied(source);
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, r: &WlDataDevice, _: &()) {
        state.devices.retain(|d| d.id() != r.id());
    }
}

impl Dispatch<WlDataOffer, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &WlDataOffer, request: wl_data_offer::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let wl_data_offer::Request::Receive { mime_type, fd } = request else { return };
        let kind = if mime_type == HTML { PEER_PASTE_HTML } else { PEER_PASTE_TEXT };
        if let Some(v) = state.focus_view.filter(|_| state.recent() && (mime_type == HTML || TEXTS.contains(&mime_type.as_str()))) {
            state.hand(v, kind, fd.as_raw_fd());
        }
    }
}

impl GlobalDispatch<XdgWmBase, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<XdgWmBase>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(r, ());
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn request(state: &mut Self, _: &Client, _: &XdgWmBase, request: xdg_wm_base::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match request {
            xdg_wm_base::Request::CreatePositioner { id } => {
                init.init(id, ());
            }
            xdg_wm_base::Request::GetXdgSurface { id, surface } => {
                let sid = surface.data::<u32>().copied().unwrap_or(0);
                let xs = init.init(id, sid);
                if let Some(s) = state.surfaces.get_mut(&sid) {
                    s.xdg = Some(xs);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgPositioner, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &XdgPositioner, _: xdg_positioner::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

impl Dispatch<XdgSurface, u32> for State {
    fn request(state: &mut Self, _: &Client, _: &XdgSurface, request: xdg_surface::Request, sid: &u32, _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        match request {
            xdg_surface::Request::GetToplevel { id } => {
                let tl = init.init(id, *sid);
                if let Some(s) = state.surfaces.get_mut(sid) {
                    s.toplevel = Some(tl);
                    state.configure(*sid);
                }
            }
            xdg_surface::Request::GetPopup { id, .. } => {
                let p = init.init(id, ());
                p.popup_done();
            }
            xdg_surface::Request::AckConfigure { serial } => {
                if let Some(s) = state.surfaces.get_mut(sid) {
                    s.configured = true;
                    s.acked = s.acked.max(serial);
                }
                state.enter_text_inputs();
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &XdgSurface, sid: &u32) {
        if let Some(s) = state.surfaces.get_mut(sid) {
            s.xdg = None;
        }
        state.enter_text_inputs();
    }
}

impl Dispatch<XdgToplevel, u32> for State {
    fn request(state: &mut Self, _: &Client, _: &XdgToplevel, request: xdg_toplevel::Request, sid: &u32, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match request {
            xdg_toplevel::Request::SetFullscreen { .. } => state.configure(*sid),
            xdg_toplevel::Request::SetTitle { title } => {
                let view = title.strip_prefix(VIEW_TITLE).and_then(|n| n.parse::<u32>().ok());
                if let Some(s) = state.surfaces.get_mut(sid) {
                    s.title = Some(title);
                }
                if let Some(v) = view.filter(|v| state.views.contains_key(v)) {
                    state.bind(v, *sid);
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &XdgToplevel, sid: &u32) {
        state.unbind(*sid);
        if let Some(s) = state.surfaces.get_mut(sid) {
            s.toplevel = None;
        }
        state.enter_text_inputs();
    }
}

impl Dispatch<XdgPopup, ()> for State {
    fn request(_: &mut Self, _: &Client, _: &XdgPopup, _: xdg_popup::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}

fn pollfd(fd: RawFd) -> libc::pollfd {
    libc::pollfd { fd, events: libc::POLLIN, revents: 0 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: nepantla-compositor <app socket, or - with NEPANTLA_LINK> [width height]");
        std::process::exit(2);
    }
    if args[1] == "layouts" {
        layouts::print(&render_node().unwrap_or_default(), &FOURCCS);
    }
    let rows = std::env::var("NEPANTLA_MODIFIERS").is_ok_and(|v| v == "linear");
    let asked = render_node().map(|_| if rows { None } else { layouts::ask() });
    let (out_w, out_h) = if args.len() >= 4 { (args[2].parse()?, args[3].parse()?) } else { (540, 960) };
    let sigfd = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        OwnedFd::from_raw_fd(libc::signalfd(-1, &set, libc::SFD_CLOEXEC))
    };
    let mut display: Display<State> = Display::new()?;
    let mut dh = display.handle();
    dh.create_global::<State, WlCompositor, ()>(4, ());
    dh.create_global::<State, WlSubcompositor, ()>(1, ());
    dh.create_global::<State, WlShm, ()>(1, ());
    dh.create_global::<State, WlOutput, ()>(3, ());
    dh.create_global::<State, WlSeat, ()>(8, ());
    dh.create_global::<State, ZwpTextInputManagerV3, ()>(1, ());
    dh.create_global::<State, WlDataDeviceManager, ()>(3, ());
    dh.create_global::<State, XdgWmBase, ()>(6, ());
    if asked.is_some() {
        dh.create_global::<State, ZwpLinuxDmabufV1, ()>(4, ());
    }
    let socket = ListeningSocket::bind("nepantla-0")?;
    let listen = match args[1].as_str() {
        "-" => None,
        path => Some(nepantla_link::listen(Path::new(path), libc::SOCK_SEQPACKET)?),
    };
    let control_path = std::env::var("NEPANTLA_CONTROL").ok().filter(|s| !s.is_empty()).ok_or("NEPANTLA_CONTROL is not set")?;
    let _ = std::fs::remove_file(&control_path);
    let control_listen = UnixListener::bind(&control_path)?;
    control_listen.set_nonblocking(true)?;
    let bridge = format!("{control_path}-bridge");
    let _ = std::fs::remove_dir_all(&bridge);
    std::fs::DirBuilder::new().mode(0o700).create(&bridge)?;
    let page_listen = UnixListener::bind(format!("{bridge}/page.sock"))?;
    page_listen.set_nonblocking(true)?;
    let mut state = State {
        dh: display.handle(),
        out_w,
        out_h,
        next_id: 0,
        next_frame: 1,
        serial: 0,
        surfaces: HashMap::new(),
        buffers: HashMap::new(),
        idle: Vec::new(),
        pointers: Vec::new(),
        touches: Vec::new(),
        fingers: Vec::new(),
        used: None,
        devices: Vec::new(),
        copied: None,
        clip: 0,
        outputs: Vec::new(),
        ptr_surface: None,
        pointer_at: None,
        views: HashMap::new(),
        next_view: 0,
        next_gen: 0,
        focus_view: None,
        asked,
        dmabuf: None,
        pace_on: std::env::var("NEPANTLA_PACE").as_deref() == Ok("vsync"),
        control: None,
        link: nepantla_link::from_env("NEPANTLA_LINK"),
        no_view: Instant::now(),
        rx: Vec::new(),
        control_rx: Vec::new(),
        hellos: Vec::new(),
        keyboards: Vec::new(),
        keymap: None,
        kb_entered: None,
        ti_wait: false,
        mods: (0, 0),
        text_inputs: Vec::new(),
    };
    eprintln!("nepantla-compositor: ready, output {out_w}x{out_h}");
    let mut next_tick = Instant::now() + TICK;
    loop {
        let mut fds = vec![
            pollfd(socket.as_raw_fd()),
            pollfd(display.backend().poll_fd().as_raw_fd()),
            pollfd(listen.as_ref().map_or(-1, |l| l.as_raw_fd())),
            pollfd(sigfd.as_raw_fd()),
            pollfd(control_listen.as_raw_fd()),
            pollfd(state.control.as_ref().map_or(-1, |s| s.as_raw_fd())),
            pollfd(page_listen.as_raw_fd()),
            pollfd(state.link.as_ref().map_or(-1, |l| l.as_raw_fd())),
        ];
        let fixed = fds.len();
        let mut ids: Vec<u32> = state.views.keys().copied().collect();
        ids.sort_unstable();
        fds.extend(ids.iter().map(|v| {
            let w = &state.views[v];
            let mut p = pollfd(w.app.as_raw_fd());
            p.events |= if w.out.is_empty() { 0 } else { libc::POLLOUT };
            p
        }));
        fds.extend(state.hellos.iter().map(|h| pollfd(h.stream.as_raw_fd())));
        let mut wait = next_tick.saturating_duration_since(Instant::now()).as_nanos() as u64;
        if let Some(d) = state.views.values().filter_map(|w| w.pace.deadline_ns).min() {
            wait = wait.min(d.saturating_sub(now_ns()));
        }
        let ts = libc::timespec { tv_sec: (wait / 1_000_000_000) as libc::time_t, tv_nsec: (wait % 1_000_000_000) as libc::c_long };
        let n = unsafe { libc::ppoll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, &ts, std::ptr::null()) };
        if n < 0 && io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
            break;
        }
        if fds[3].revents != 0 {
            break;
        }
        if fds[0].revents & libc::POLLIN != 0 {
            while let Ok(Some(stream)) = socket.accept() {
                let _ = dh.insert_client(stream, Arc::new(ClientState));
            }
        }
        if fds[1].revents != 0 {
            display.dispatch_clients(&mut state)?;
        }
        if fds[2].revents & libc::POLLIN != 0 {
            let c = unsafe { libc::accept4(fds[2].fd, std::ptr::null_mut(), std::ptr::null_mut(), libc::SOCK_CLOEXEC) };
            if c >= 0 {
                state.new_view(unsafe { OwnedFd::from_raw_fd(c) });
            }
        }
        if fds[7].revents != 0 && !state.on_link() {
            break;
        }
        if fds[4].revents & libc::POLLIN != 0 {
            while let Ok((s, _)) = control_listen.accept() {
                if s.set_nonblocking(false).is_ok() {
                    state.on_control(s);
                }
            }
        }
        for (v, p) in ids.iter().zip(&fds[fixed..]) {
            if p.revents & libc::POLLOUT != 0 {
                state.views.get_mut(v).into_iter().for_each(View::flush);
            }
            if p.revents & libc::POLLIN != 0 {
                state.on_app(*v);
            } else if p.revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                state.drop_view(*v);
            }
        }
        if fds[5].fd >= 0 && fds[5].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
            state.read_control();
        }
        for i in (0..state.hellos.len()).rev() {
            let ready = fds[fixed + ids.len() + i].revents != 0;
            if (ready && !state.on_hello(i)) || state.hellos[i].since.elapsed() > HELLO_TIME {
                state.hellos.swap_remove(i);
            }
        }
        if fds[6].revents & libc::POLLIN != 0 {
            while let Ok((stream, _)) = page_listen.accept() {
                if stream.set_nonblocking(true).is_err() {
                    continue;
                }
                if state.hellos.len() >= MAX_HELLOS {
                    let old = (0..state.hellos.len()).min_by_key(|i| state.hellos[*i].since).unwrap();
                    state.hellos.swap_remove(old);
                }
                state.hellos.push(Hello { stream, token: Vec::new(), since: Instant::now() });
                let new = state.hellos.len() - 1;
                if !state.on_hello(new) {
                    state.hellos.swap_remove(new);
                }
            }
        }
        let now = now_ns();
        let due: Vec<u32> = state.views.iter().filter(|(_, w)| w.pace.deadline_ns.is_some_and(|d| now >= d)).map(|(k, _)| *k).collect();
        for v in due {
            state.fire_ready(v);
        }
        if Instant::now() >= next_tick {
            for cb in std::mem::take(&mut state.idle) {
                state.fire(cb);
            }
            state.tick();
            next_tick = (next_tick + TICK).max(Instant::now());
        }
        display.flush_clients()?;
    }
    if listen.is_some() {
        let _ = std::fs::remove_file(&args[1]);
    }
    let _ = std::fs::remove_file(&control_path);
    let _ = std::fs::remove_dir_all(&bridge);
    Ok(())
}
