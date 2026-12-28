// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::io;
use std::mem::{transmute_copy, zeroed};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::{BLOCK, ECHO, GAIN, NOISE, RATE};

type Any = *mut c_void;
type Chain = unsafe extern "C" fn(Any, Any, Any) -> c_int;

const PAD_SRC: c_int = 1;
const PAD_SINK: c_int = 2;
const PLAYING: c_int = 4;
const NULL: c_int = 1;
const TIME: c_int = 3;
const SEGMENT: usize = 120;
const BUFFER_PTS: usize = 72;
const PERIOD: u64 = 10_000_000;

macro_rules! library {
    ($($lib:literal { $($name:ident($($arg:ty),*) $(-> $out:ty)?;)* })*) => {
        #[derive(Clone, Copy)]
        #[allow(non_snake_case)]
        struct Library { $($($name: unsafe extern "C" fn($($arg),*) $(-> $out)?,)*)* }
        impl Library {
            fn open() -> Option<Library> {
                Some(Library { $($($name: symbol($lib, concat!(stringify!($name), "\0"))?,)*)* })
            }
        }
    };
}

library! {
    c"libgstreamer-1.0.so.0" {
        gst_init_check(Any, Any, Any) -> c_int;
        gst_element_factory_make(*const c_char, *const c_char) -> Any;
        gst_element_get_static_pad(Any, *const c_char) -> Any;
        gst_element_set_state(Any, c_int) -> c_int;
        gst_object_ref_sink(Any) -> Any;
        gst_object_unref(Any);
        gst_pad_new(*const c_char, c_int) -> Any;
        gst_pad_set_active(Any, c_int) -> c_int;
        gst_pad_set_chain_function_full(Any, Chain, Any, Any);
        gst_pad_set_element_private(Any, Any);
        gst_pad_get_element_private(Any) -> Any;
        gst_pad_link(Any, Any) -> c_int;
        gst_pad_push(Any, Any) -> c_int;
        gst_pad_push_event(Any, Any) -> c_int;
        gst_event_new_stream_start(*const c_char) -> Any;
        gst_event_new_caps(Any) -> Any;
        gst_event_new_segment(Any) -> Any;
        gst_event_new_latency(u64) -> Any;
        gst_segment_init(Any, c_int);
        gst_caps_from_string(*const c_char) -> Any;
        gst_buffer_new_memdup(*const c_void, usize) -> Any;
        gst_buffer_extract(Any, usize, Any, usize) -> usize;
        gst_buffer_get_size(Any) -> usize;
        gst_mini_object_unref(Any);
        gst_util_set_object_arg(Any, *const c_char, *const c_char);
    }
}

fn symbol<F: Copy>(library: &CStr, name: &str) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<Any>()) };
    let name = CStr::from_bytes_with_nul(name.as_bytes()).ok()?;
    unsafe {
        let l = libc::dlopen(library.as_ptr(), libc::RTLD_NOW);
        let p = if l.is_null() { l } else { libc::dlsym(l, name.as_ptr()) };
        (!p.is_null()).then(|| transmute_copy(&p))
    }
}

fn library() -> Option<&'static Library> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    LIBRARY.get_or_init(Library::open).as_ref()
}

pub fn place() -> Option<PathBuf> {
    let l = library()?;
    unsafe {
        let mut found: libc::Dl_info = zeroed();
        let known = libc::dladdr(l.gst_init_check as *const c_void, &mut found) != 0 && !found.dli_fname.is_null();
        known.then(|| std::ffi::OsStr::from_bytes(CStr::from_ptr(found.dli_fname).to_bytes()).into())
    }
}

/// Scan plugins once and store the registry where page processes can find it.
pub fn list_plugins() -> bool {
    library().is_some_and(|l| unsafe { (l.gst_init_check)(null_mut(), null_mut(), null_mut()) } != 0)
}

struct Way {
    into: Any,
    out: Any,
    element: Any,
    library: &'static Library,
    heard: Box<Vec<i16>>,
}

pub struct Echo {
    far: Option<Way>,
    near: Way,
    blocks: u64,
}

// Transfer ownership to the processing thread after construction. Only one thread uses the pipeline at a time.
unsafe impl Send for Echo {}

unsafe extern "C" fn take(pad: Any, _parent: Any, buffer: Any) -> c_int {
    let Some(l) = library() else { return -5 };
    // SAFETY: the pad carries the samples of its Way, which outlives it, and comes here only from inside push().
    unsafe {
        let heard = &mut *(l.gst_pad_get_element_private)(pad).cast::<Vec<i16>>();
        let (old, n) = (heard.len(), (l.gst_buffer_get_size)(buffer) / 2);
        if old + n <= BLOCK * 8 {
            heard.resize(old + n, 0);
            (l.gst_buffer_extract)(buffer, 0, heard.as_mut_ptr().add(old).cast(), n * 2);
        }
        (l.gst_mini_object_unref)(buffer);
    }
    0
}

impl Way {
    unsafe fn new(l: &'static Library, name: &CStr, called: &CStr, set: &[(&CStr, &CStr)]) -> Option<Way> {
        unsafe {
            let element = (l.gst_element_factory_make)(name.as_ptr(), called.as_ptr());
            if element.is_null() {
                return None;
            }
            (l.gst_object_ref_sink)(element);
            let pad = |side| (l.gst_object_ref_sink)((l.gst_pad_new)(c"a".as_ptr(), side));
            let mut w = Way { into: pad(PAD_SRC), out: pad(PAD_SINK), element, library: l, heard: Box::default() };
            for (key, value) in set {
                (l.gst_util_set_object_arg)(element, key.as_ptr(), value.as_ptr());
            }
            (l.gst_pad_set_element_private)(w.out, (&raw mut *w.heard).cast());
            (l.gst_pad_set_chain_function_full)(w.out, take, null_mut(), null_mut());
            let (sink, src) = ((l.gst_element_get_static_pad)(element, c"sink".as_ptr()), (l.gst_element_get_static_pad)(element, c"src".as_ptr()));
            let good = !sink.is_null() && !src.is_null() && (l.gst_pad_link)(w.into, sink) == 0 && (l.gst_pad_link)(src, w.out) == 0;
            [sink, src].into_iter().filter(|p| !p.is_null()).for_each(|p| (l.gst_object_unref)(p));
            good.then_some(w)
        }
    }

    unsafe fn start(&self) -> bool {
        let l = self.library;
        unsafe {
            (l.gst_pad_set_active)(self.out, 1);
            (l.gst_pad_set_active)(self.into, 1);
            if (l.gst_element_set_state)(self.element, PLAYING) == 0 {
                return false;
            }
            let mut segment = [0u64; SEGMENT / 8];
            (l.gst_segment_init)(segment.as_mut_ptr().cast(), TIME);
            let caps = (l.gst_caps_from_string)(c"audio/x-raw, format=S16LE, layout=interleaved, rate=48000, channels=1".as_ptr());
            let good = (l.gst_pad_push_event)(self.into, (l.gst_event_new_stream_start)(c"a".as_ptr())) != 0
                && (l.gst_pad_push_event)(self.into, (l.gst_event_new_caps)(caps)) != 0
                && (l.gst_pad_push_event)(self.into, (l.gst_event_new_segment)(segment.as_mut_ptr().cast())) != 0;
            (l.gst_mini_object_unref)(caps);
            good
        }
    }

    unsafe fn push(&self, samples: &[i16; BLOCK], at: u64) -> bool {
        let l = self.library;
        unsafe {
            let b = (l.gst_buffer_new_memdup)(samples.as_ptr().cast(), BLOCK * 2);
            b.cast::<u8>().add(BUFFER_PTS).cast::<u64>().write(at);
            b.cast::<u8>().add(BUFFER_PTS + 16).cast::<u64>().write(PERIOD);
            (l.gst_pad_push)(self.into, b) == 0
        }
    }
}

impl Drop for Way {
    fn drop(&mut self) {
        let l = self.library;
        unsafe {
            (l.gst_element_set_state)(self.element, NULL);
            (l.gst_pad_set_active)(self.into, 0);
            (l.gst_pad_set_active)(self.out, 0);
            [self.into, self.element, self.out].into_iter().for_each(|o| (l.gst_object_unref)(o));
        }
    }
}

impl Echo {
    /// Initialize GStreamer on a separate thread because plugin startup can block.
    pub fn new(effects: u32) -> io::Result<Echo> {
        const { assert!(RATE == 48000 && BLOCK == 480) };
        let l = library().ok_or_else(|| io::Error::other("no GStreamer"))?;
        if unsafe { (l.gst_init_check)(null_mut(), null_mut(), null_mut()) } == 0 {
            return Err(io::Error::other("GStreamer does not start"));
        }
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("nepantla-far-{}\0", NEXT.fetch_add(1, Ordering::Relaxed));
        let name = CStr::from_bytes_with_nul(name.as_bytes()).map_err(io::Error::other)?;
        let is = |bit: c_uint| if effects & bit != 0 { c"true" } else { c"false" };
        unsafe {
            let far = Way::new(l, c"webrtcechoprobe", name, &[]);
            let far = far.filter(|_| effects & ECHO != 0);
            if effects & ECHO != 0 && far.is_none() {
                return Err(io::Error::other("no webrtcechoprobe"));
            }
            let set = [(c"echo-cancel", is(ECHO)), (c"noise-suppression", is(NOISE)), (c"gain-control", is(GAIN)), (c"probe", name)];
            let near = Way::new(l, c"webrtcdsp", c"nepantla-near", &set).ok_or_else(|| io::Error::other("no webrtcdsp"))?;
            let good = far.as_ref().is_none_or(|f| f.start() && (l.gst_pad_push_event)(f.out, (l.gst_event_new_latency)(0)) != 0);
            if !good || !near.start() {
                return Err(io::Error::other("the effect does not start"));
            }
            Ok(Echo { far, near, blocks: 0 })
        }
    }

    /// Pair the microphone block with the corresponding playback reference, or None when the output is silent.
    pub fn clean(&mut self, near: &[i16; BLOCK], far: &[i16; BLOCK]) -> Option<[i16; BLOCK]> {
        let at = self.blocks * PERIOD;
        self.blocks += 1;
        if let Some(f) = &mut self.far {
            unsafe { f.push(far, at) };
            f.heard.clear();
        }
        let good = unsafe { self.near.push(near, at) };
        let out = &mut self.near.heard;
        if !good || out.len() < BLOCK {
            return None;
        }
        let first = out[..BLOCK].try_into().ok();
        out.drain(..BLOCK);
        first
    }
}
