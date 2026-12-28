// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::io::Read;
use std::os::fd::IntoRawFd;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PLATFORM_GBM: c_uint = 0x31D7;
const MOST: usize = 256;
const TIME: Duration = Duration::from_secs(3);

type Handle = *mut c_void;
type Layout = (u32, u64);

unsafe fn symbol<T: Copy>(library: Handle, name: &CStr) -> Option<T> {
    let found = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!found.is_null()).then(|| unsafe { std::mem::transmute_copy(&found) })
}

fn library(name: &CStr) -> Option<Handle> {
    let opened = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    (!opened.is_null()).then_some(opened)
}

fn of_card(node: &str, formats: &[u32]) -> Option<Vec<Layout>> {
    let card = std::fs::File::options().read(true).write(true).open(node).ok()?.into_raw_fd();
    let (gbm, egl) = (library(c"libgbm.so.1")?, library(c"libEGL.so.1")?);
    unsafe {
        let device: unsafe extern "C" fn(c_int) -> Handle = symbol(gbm, c"gbm_create_device")?;
        let planes: unsafe extern "C" fn(Handle, u32, u64) -> c_int = symbol(gbm, c"gbm_device_get_format_modifier_plane_count")?;
        let start: unsafe extern "C" fn(Handle, *mut c_int, *mut c_int) -> c_uint = symbol(egl, c"eglInitialize")?;
        let find: unsafe extern "C" fn(*const c_char) -> Handle = symbol(egl, c"eglGetProcAddress")?;
        let (display, query) = (find(c"eglGetPlatformDisplayEXT".as_ptr()), find(c"eglQueryDmaBufModifiersEXT".as_ptr()));
        if display.is_null() || query.is_null() {
            return None;
        }
        let display: unsafe extern "C" fn(c_uint, Handle, *const c_int) -> Handle = std::mem::transmute(display);
        let query: unsafe extern "C" fn(Handle, c_int, c_int, *mut u64, *mut c_uint, *mut c_int) -> c_uint = std::mem::transmute(query);
        let device = device(card);
        if device.is_null() {
            return None;
        }
        let display = display(PLATFORM_GBM, device, std::ptr::null());
        if display.is_null() || start(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut all = Vec::new();
        for format in formats {
            let (mut found, mut sampled_only, mut n) = ([0u64; MOST], [0 as c_uint; MOST], 0);
            if query(display, *format as c_int, MOST as c_int, found.as_mut_ptr(), sampled_only.as_mut_ptr(), &mut n) == 0 {
                continue;
            }
            let n = usize::try_from(n).unwrap_or(0).min(MOST);
            all.extend((0..n).filter(|i| sampled_only[*i] == 0 && planes(device, *format, found[*i]) == 1).map(|i| (*format, found[i])));
        }
        Some(all)
    }
}

pub fn print(node: &str, formats: &[u32]) {
    let text: String = of_card(node, formats).unwrap_or_default().iter().map(|(f, m)| format!("{f:x} {m:x}\n")).collect();
    unsafe {
        libc::write(1, text.as_ptr().cast(), text.len());
        libc::_exit(0);
    }
}

pub fn ask() -> Option<Child> {
    let mut c = Command::new("/proc/self/exe");
    c.arg("layouts").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()
}

pub fn answer(mut child: Child) -> Vec<Layout> {
    let mut text = String::new();
    let mut out = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = out.read_to_string(&mut text);
        let _ = tx.send(text);
    });
    let text = rx.recv_timeout(TIME).unwrap_or_default();
    let _ = child.kill();
    let _ = child.wait();
    text.lines()
        .filter_map(|l| {
            let (f, m) = l.split_once(' ')?;
            Some((u32::from_str_radix(f, 16).ok()?, u64::from_str_radix(m, 16).ok()?))
        })
        .collect()
}
