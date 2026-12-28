// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_uint};
use std::ptr::null_mut;
use std::sync::OnceLock;

use gtk::glib::translate::*;
use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use webkit6::prelude::*;

use glib::gobject_ffi as gobj;
use webkit6::ffi as wk;

#[repr(C)]
struct Instance {
    parent: wk::WebKitInputMethodContext,
    state: *mut State,
}

#[derive(Default, Clone, PartialEq)]
struct Surrounding {
    text: String,
    cursor: usize,
    anchor: usize,
}

struct State {
    im: gtk::IMMulticontext,
    latest: RefCell<Surrounding>,
    given: RefCell<Surrounding>,
    win: glib::WeakRef<gtk::Window>,
    wants: Cell<bool>,
    holds: Cell<bool>,
}

thread_local! {
    static HOLDER: Cell<usize> = const { Cell::new(0) };
}

fn sync(s: &State) {
    let me = s as *const State as usize;
    let want = s.wants.get() && s.win.upgrade().is_some_and(|w| w.is_active());
    if want && !s.holds.get() {
        s.holds.set(true);
        HOLDER.set(me);
        s.im.focus_in();
    } else if !want && s.holds.get() {
        s.holds.set(false);
        if HOLDER.get() == me {
            HOLDER.set(0);
            s.im.focus_out();
        }
    }
}

static PARENT: OnceLock<usize> = OnceLock::new();

fn context_type() -> glib::Type {
    static TYPE: OnceLock<glib::ffi::GType> = OnceLock::new();
    let t = *TYPE.get_or_init(|| unsafe {
        gobj::g_type_register_static_simple(
            wk::webkit_input_method_context_get_type(),
            c"NepantlaInputMethodContext".as_ptr(),
            std::mem::size_of::<wk::WebKitInputMethodContextClass>() as c_uint,
            Some(class_init),
            std::mem::size_of::<Instance>() as c_uint,
            None,
            0,
        )
    });
    unsafe { from_glib(t) }
}

unsafe fn state<'a>(c: *mut wk::WebKitInputMethodContext) -> Option<&'a State> {
    unsafe { (*(c as *mut Instance)).state.as_ref() }
}

fn state_of(c: &webkit6::InputMethodContext) -> Option<&State> {
    unsafe { state(c.as_ptr()) }
}

unsafe fn im_ptr(s: &State) -> *mut gtk::ffi::GtkIMContext {
    s.im.upcast_ref::<gtk::IMContext>().to_glib_none().0
}

pub fn new(view: &webkit6::WebView, win: &gtk::Window) -> webkit6::InputMethodContext {
    let ctx = glib::Object::with_type(context_type()).downcast::<webkit6::InputMethodContext>().expect("context type");
    let im = gtk::IMMulticontext::new();
    let s = Box::new(State {
        im: im.clone(),
        latest: RefCell::default(),
        given: RefCell::default(),
        win: win.downgrade(),
        wants: Cell::new(false),
        holds: Cell::new(false),
    });
    unsafe { (*(ctx.as_ptr() as *mut Instance)).state = Box::into_raw(s) };
    let weak = ctx.downgrade();
    win.connect_is_active_notify({
        let weak = weak.clone();
        move |_| {
            if let Some(s) = weak.upgrade().as_ref().and_then(state_of) {
                sync(s);
            }
        }
    });
    im.connect_preedit_start({
        let weak = weak.clone();
        move |_| {
        if let Some(c) = weak.upgrade() {
            c.emit_by_name::<()>("preedit-started", &[]);
        }
    }});
    im.connect_preedit_changed({
        let weak = weak.clone();
        move |_| {
        if let Some(c) = weak.upgrade() {
            c.emit_by_name::<()>("preedit-changed", &[]);
        }
    }});
    im.connect_preedit_end({
        let weak = weak.clone();
        move |_| {
        if let Some(c) = weak.upgrade() {
            c.emit_by_name::<()>("preedit-finished", &[]);
        }
    }});
    im.connect_commit({
        let weak = weak.clone();
        move |_, text| {
        if let Some(c) = weak.upgrade() {
            c.emit_by_name::<()>("committed", &[&text]);
        }
    }});
    im.connect_retrieve_surrounding({
        let weak = weak.clone();
        move |im| {
        let Some(c) = weak.upgrade() else { return false };
        let Some(s) = state_of(&c) else { return false };
        let now = s.latest.borrow().clone();
        *s.given.borrow_mut() = now.clone();
        im.set_surrounding_with_selection(&now.text, now.cursor as i32, now.anchor as i32);
        true
    }});
    im.connect_delete_surrounding({
        let weak = weak.clone();
        move |_, offset, count| {
        let Some(c) = weak.upgrade() else { return false };
        let Some(s) = state_of(&c) else { return false };
        let (from, units) = utf16_range(&s.given.borrow(), offset, count);
        c.emit_by_name::<()>("delete-surrounding", &[&from, &units]);
        true
    }});
    {
        let im = im.clone();
        ctx.connect_input_purpose_notify(move |c| im.set_input_purpose(purpose(c.input_purpose())));
    }
    {
        let im = im.clone();
        ctx.connect_input_hints_notify(move |c| im.set_input_hints(hints(c.input_hints())));
    }
    im.set_input_purpose(purpose(ctx.input_purpose()));
    im.set_input_hints(hints(ctx.input_hints()));
    im.set_client_widget(Some(view));
    ctx
}

fn purpose(p: webkit6::InputPurpose) -> gtk::InputPurpose {
    match p {
        webkit6::InputPurpose::Digits => gtk::InputPurpose::Digits,
        webkit6::InputPurpose::Number => gtk::InputPurpose::Number,
        webkit6::InputPurpose::Phone => gtk::InputPurpose::Phone,
        webkit6::InputPurpose::Url => gtk::InputPurpose::Url,
        webkit6::InputPurpose::Email => gtk::InputPurpose::Email,
        webkit6::InputPurpose::Password => gtk::InputPurpose::Password,
        _ => gtk::InputPurpose::FreeForm,
    }
}

fn hints(h: webkit6::InputHints) -> gtk::InputHints {
    let mut g = gtk::InputHints::NONE;
    for (w, k) in [
        (webkit6::InputHints::SPELLCHECK, gtk::InputHints::SPELLCHECK),
        (webkit6::InputHints::LOWERCASE, gtk::InputHints::LOWERCASE),
        (webkit6::InputHints::UPPERCASE_CHARS, gtk::InputHints::UPPERCASE_CHARS),
        (webkit6::InputHints::UPPERCASE_WORDS, gtk::InputHints::UPPERCASE_WORDS),
        (webkit6::InputHints::UPPERCASE_SENTENCES, gtk::InputHints::UPPERCASE_SENTENCES),
        (webkit6::InputHints::INHIBIT_OSK, gtk::InputHints::INHIBIT_OSK),
    ] {
        if h.contains(w) {
            g |= k;
        }
    }
    g
}

fn utf16_range(a: &Surrounding, offset: i32, count: i32) -> (i32, u32) {
    let mut starts = Vec::new();
    let mut prefix = vec![0i64];
    for (b, ch) in a.text.char_indices() {
        starts.push(b);
        prefix.push(prefix[prefix.len() - 1] + ch.len_utf16() as i64);
    }
    let n = starts.len() as i64;
    let at = |byte: usize| starts.iter().take_while(|&&b| b < byte).count() as i64;
    let unit = |p: i64| {
        if p <= 0 {
            p
        } else if p >= n {
            prefix[n as usize] + (p - n)
        } else {
            prefix[p as usize]
        }
    };
    let start = at(a.cursor) + offset as i64;
    let end = start + count.max(0) as i64;
    let sel = at(a.cursor.min(a.anchor));
    ((unit(start) - unit(sel)) as i32, (unit(end) - unit(start)).max(0) as u32)
}

unsafe extern "C" fn class_init(klass: glib::ffi::gpointer, _: glib::ffi::gpointer) {
    unsafe {
        PARENT.get_or_init(|| gobj::g_type_class_peek_parent(klass) as usize);
        (*(klass as *mut gobj::GObjectClass)).finalize = Some(finalize);
        let c = klass as *mut wk::WebKitInputMethodContextClass;
        (*c).set_enable_preedit = Some(set_enable_preedit);
        (*c).get_preedit = Some(get_preedit);
        (*c).filter_key_event = Some(filter_key_event);
        (*c).notify_focus_in = Some(focus_in);
        (*c).notify_focus_out = Some(focus_out);
        (*c).notify_cursor_area = Some(cursor_area);
        (*c).notify_surrounding = Some(surrounding);
        (*c).reset = Some(reset);
    }
}

unsafe extern "C" fn finalize(o: *mut gobj::GObject) {
    unsafe {
        let i = o as *mut Instance;
        if !(*i).state.is_null() {
            let s = Box::from_raw((*i).state);
            (*i).state = null_mut();
            s.wants.set(false);
            sync(&s);
            s.im.set_client_widget(None::<&gtk::Widget>);
            drop(s);
        }
        let parent = *PARENT.get().expect("parent class") as *mut gobj::GObjectClass;
        if let Some(f) = (*parent).finalize {
            f(o);
        }
    }
}

unsafe extern "C" fn set_enable_preedit(c: *mut wk::WebKitInputMethodContext, on: glib::ffi::gboolean) {
    if let Some(s) = unsafe { state(c) } {
        s.im.set_use_preedit(on != 0);
    }
}

unsafe extern "C" fn get_preedit(
    c: *mut wk::WebKitInputMethodContext,
    text: *mut *mut c_char,
    underlines: *mut *mut glib::ffi::GList,
    cursor: *mut c_uint,
) {
    unsafe {
        if !underlines.is_null() {
            *underlines = null_mut();
        }
        if !cursor.is_null() {
            *cursor = 0;
        }
        let Some(s) = state(c) else {
            if !text.is_null() {
                *text = glib::ffi::g_strdup(c"".as_ptr());
            }
            return;
        };
        let mut local: *mut c_char = null_mut();
        let mut attrs: *mut pango::ffi::PangoAttrList = null_mut();
        let mut offset: c_int = 0;
        gtk::ffi::gtk_im_context_get_preedit_string(
            im_ptr(s),
            if text.is_null() { &mut local } else { text },
            if underlines.is_null() { null_mut() } else { &mut attrs },
            &mut offset,
        );
        glib::ffi::g_free(local as glib::ffi::gpointer);
        if !attrs.is_null() {
            let it = pango::ffi::pango_attr_list_get_iterator(attrs);
            loop {
                if !pango::ffi::pango_attr_iterator_get(it, pango::ffi::PANGO_ATTR_UNDERLINE).is_null() {
                    let (mut a, mut b): (c_int, c_int) = (0, 0);
                    pango::ffi::pango_attr_iterator_range(it, &mut a, &mut b);
                    let u = wk::webkit_input_method_underline_new(a.max(0) as c_uint, b.max(0) as c_uint);
                    let color = pango::ffi::pango_attr_iterator_get(it, pango::ffi::PANGO_ATTR_UNDERLINE_COLOR);
                    if !color.is_null() {
                        let p = &(*(color as *mut pango::ffi::PangoAttrColor)).color;
                        let rgba = gdk::ffi::GdkRGBA {
                            red: p.red as f32 / 65535.0,
                            green: p.green as f32 / 65535.0,
                            blue: p.blue as f32 / 65535.0,
                            alpha: 1.0,
                        };
                        wk::webkit_input_method_underline_set_color(u, &rgba);
                    }
                    *underlines = glib::ffi::g_list_prepend(*underlines, u as glib::ffi::gpointer);
                }
                if pango::ffi::pango_attr_iterator_next(it) == glib::ffi::GFALSE {
                    break;
                }
            }
            pango::ffi::pango_attr_iterator_destroy(it);
            pango::ffi::pango_attr_list_unref(attrs);
        }
        if !cursor.is_null() {
            *cursor = offset.max(0) as c_uint;
        }
    }
}

unsafe extern "C" fn filter_key_event(c: *mut wk::WebKitInputMethodContext, e: *mut gdk::ffi::GdkEvent) -> glib::ffi::gboolean {
    unsafe {
        match state(c) {
            Some(s) => gtk::ffi::gtk_im_context_filter_keypress(im_ptr(s), e),
            None => glib::ffi::GFALSE,
        }
    }
}

unsafe extern "C" fn focus_in(c: *mut wk::WebKitInputMethodContext) {
    if let Some(s) = unsafe { state(c) } {
        s.wants.set(true);
        sync(s);
    }
}

unsafe extern "C" fn focus_out(c: *mut wk::WebKitInputMethodContext) {
    if let Some(s) = unsafe { state(c) } {
        s.wants.set(false);
        sync(s);
    }
}

unsafe extern "C" fn cursor_area(c: *mut wk::WebKitInputMethodContext, x: c_int, y: c_int, w: c_int, h: c_int) {
    if let Some(s) = unsafe { state(c) } {
        s.im.set_cursor_location(&gdk::Rectangle::new(x, y, w, h));
    }
}

unsafe extern "C" fn surrounding(
    c: *mut wk::WebKitInputMethodContext,
    text: *const c_char,
    length: c_uint,
    cursor: c_uint,
    anchor: c_uint,
) {
    unsafe {
        let Some(s) = state(c) else { return };
        let bytes = if text.is_null() { &[][..] } else { std::slice::from_raw_parts(text as *const u8, length as usize) };
        let text = String::from_utf8_lossy(bytes).into_owned();
        let clamp = |i: c_uint| (i as usize).min(text.len());
        let (cursor, anchor) = (clamp(cursor), clamp(anchor));
        let now = Surrounding { text, cursor, anchor };
        let stale = *s.given.borrow() != now;
        *s.latest.borrow_mut() = now;
        if stale && s.im.context_id().as_str() == "wayland" {
            s.im.reset();
        }
    }
}

unsafe extern "C" fn reset(c: *mut wk::WebKitInputMethodContext) {
    if let Some(s) = unsafe { state(c) } {
        s.im.reset();
    }
}
