// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use crate::{EV_ICON, EV_TOUCH_ICON, emit, emit_bytes, source};
use gtk::glib::{self, translate::ToGlibPtr};
use std::ffi::{CStr, c_void};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::OnceLock;
use webkit6::prelude::*;

const MAX_SIDE: i32 = 1024;
const MAX_ICONS: u32 = 16;
const MAX_TOUCH: usize = 16;
const MAX_TOUCH_URL: usize = 4096;

type Object = *mut c_void;

struct Api {
    icons: unsafe extern "C" fn(Object) -> Object,
    length: unsafe extern "C" fn(Object) -> u32,
    get: unsafe extern "C" fn(Object, u32) -> Object,
    width: unsafe extern "C" fn(Object) -> i32,
    height: unsafe extern "C" fn(Object) -> i32,
    stride: unsafe extern "C" fn(Object) -> u32,
    bytes: unsafe extern "C" fn(Object) -> *mut glib::ffi::GBytes,
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let find = |name: &CStr| NonNull::new(libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr())).map(NonNull::as_ptr);
        Some(Api {
            icons: std::mem::transmute::<Object, unsafe extern "C" fn(Object) -> Object>(find(c"webkit_web_view_get_page_icons")?),
            length: std::mem::transmute::<Object, unsafe extern "C" fn(Object) -> u32>(find(c"webkit_image_list_get_length")?),
            get: std::mem::transmute::<Object, unsafe extern "C" fn(Object, u32) -> Object>(find(c"webkit_image_list_get")?),
            width: std::mem::transmute::<Object, unsafe extern "C" fn(Object) -> i32>(find(c"webkit_image_get_width")?),
            height: std::mem::transmute::<Object, unsafe extern "C" fn(Object) -> i32>(find(c"webkit_image_get_height")?),
            stride: std::mem::transmute::<Object, unsafe extern "C" fn(Object) -> u32>(find(c"webkit_image_get_stride")?),
            bytes: std::mem::transmute::<Object, unsafe extern "C" fn(Object) -> *mut glib::ffi::GBytes>(find(c"webkit_image_as_bytes")?),
        })
    })
    .as_ref()
}

fn in_memory(data: &webkit6::WebsiteDataManager) -> bool {
    let name = glib::prgname().unwrap_or_else(|| "webkitgtk".into());
    let base = data.base_cache_directory().map_or_else(|| glib::user_cache_dir().join(name.as_str()), PathBuf::from);
    let (at, ram) = (base.join("icondatabase"), glib::user_runtime_dir().join("nepantla-icons"));
    if fs::create_dir_all(&base).is_err() || fs::create_dir_all(&ram).is_err() {
        return false;
    }
    if fs::read_link(&at).is_ok_and(|to| to == ram) {
        return true;
    }
    let _ = if at.is_symlink() { fs::remove_file(&at) } else { fs::remove_dir_all(&at) };
    symlink(&ram, &at).is_ok()
}

pub fn watch(id: u32, view: &webkit6::WebView) {
    let Some(data) = view.network_session().and_then(|s| s.website_data_manager()) else { return };
    if api().is_none() || !in_memory(&data) {
        return;
    }
    data.set_favicons_enabled(true);
    view.connect_load_changed(|v, event| {
        if event != webkit6::LoadEvent::Started {
            return;
        }
        if let Some(icons) = v.network_session().and_then(|s| s.website_data_manager()).and_then(|m| m.favicon_database()) {
            icons.clear();
        }
    });
    view.connect_notify_local(Some("page-icons"), move |v, _| {
        if source(id, v).is_none() {
            return;
        }
        for (w, h, pixels) in read(v) {
            emit_bytes(EV_ICON, id, w, h, &pixels);
        }
    });
}

fn read(view: &webkit6::WebView) -> Vec<(u32, u32, Vec<u8>)> {
    let raw: *mut webkit6::ffi::WebKitWebView = view.to_glib_none().0;
    let mut icons = Vec::new();
    let Some(api) = api() else { return icons };
    unsafe {
        let list = (api.icons)(raw.cast());
        if list.is_null() {
            return icons;
        }
        for i in 0..(api.length)(list).min(MAX_ICONS) {
            let image = (api.get)(list, i);
            if image.is_null() {
                continue;
            }
            let (w, h) = ((api.width)(image), (api.height)(image));
            let bytes = (api.bytes)(image);
            if w <= 0 || h <= 0 || w > MAX_SIDE || h > MAX_SIDE || bytes.is_null() {
                continue;
            }
            let (row, stride) = (w as usize * 4, (api.stride)(image) as usize);
            let mut length = 0;
            let data = glib::ffi::g_bytes_get_data(bytes, &mut length).cast::<u8>();
            if data.is_null() || stride < row || length < stride * (h as usize - 1) + row {
                continue;
            }
            let all = std::slice::from_raw_parts(data, length);
            let mut pixels = Vec::with_capacity(row * h as usize);
            for y in 0..h as usize {
                for p in all[y * stride..y * stride + row].chunks_exact(4) {
                    pixels.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
                }
            }
            icons.push((w as u32, h as u32, pixels));
        }
    }
    icons.sort_by_key(|(w, h, _)| w * h);
    icons
}

pub fn touched(view: u32, list: &str) {
    for line in list.lines().take(MAX_TOUCH) {
        let Some((flag, url)) = line.split_at_checked(1) else { continue };
        if !url.is_empty() && url.len() <= MAX_TOUCH_URL {
            emit(EV_TOUCH_ICON, view, (flag == "1") as u32, 0, url);
        }
    }
}
