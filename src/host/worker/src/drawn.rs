// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::widget::WidgetImpl;
use gtk::{gdk, glib, gsk};

#[derive(Default)]
pub struct Holding {
    color: Cell<u32>,
    height: Cell<Option<i32>>,
    turns: Cell<u32>,
    looks: Cell<u32>,
    last: glib::WeakRef<gdk::Texture>,
}

#[glib::object_subclass]
impl ObjectSubclass for Holding {
    const NAME: &'static str = "NepantlaHolder";
    type Type = Holder;
    type ParentType = gtk::Widget;
}

impl ObjectImpl for Holding {
    fn dispose(&self) {
        while let Some(child) = self.obj().first_child() {
            child.unparent();
        }
    }
}

impl WidgetImpl for Holding {
    fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
        self.obj().first_child().map_or((0, 0, -1, -1), |c| c.measure(orientation, for_size))
    }

    fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
        if let Some(c) = self.obj().first_child() {
            c.allocate(width, height, baseline, None);
        }
    }

    fn snapshot(&self, snapshot: &gtk::Snapshot) {
        let Some(child) = self.obj().first_child() else { return };
        self.looks.set(self.looks.get().wrapping_add(1));
        let own = gtk::Snapshot::new();
        self.obj().snapshot_child(&child, &own);
        let Some(node) = own.to_node() else {
            // Nothing of the page yet.
            let [a, r, g, b] = self.color.get().to_be_bytes().map(|c| f32::from(c) / 255.0);
            let bounds = gtk::graphene::Rect::new(0.0, 0.0, child.width() as f32, child.height() as f32);
            snapshot.append_color(&gdk::RGBA::new(r, g, b, a), &bounds);
            self.height.set(None);
            return;
        };
        let picture = tallest(&node);
        if let Some(t) = picture.as_ref().filter(|t| self.last.upgrade().as_ref() != Some(*t)) {
            self.turns.set(self.turns.get().wrapping_add(1));
            self.last.set(Some(t));
        }
        self.height.set(picture.map(|t| t.height()));
        snapshot.append_node(&node);
    }
}

glib::wrapper! {
    pub struct Holder(ObjectSubclass<Holding>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

pub(crate) fn hold(web: &impl IsA<gtk::Widget>) -> Holder {
    let holder: Holder = glib::Object::new();
    web.set_parent(&holder);
    holder.imp().color.set(u32::MAX);
    holder
}

pub(crate) fn background(web: &impl IsA<gtk::Widget>, color: u32) {
    if let Some(h) = web.parent().and_then(|h| h.downcast::<Holder>().ok()) {
        h.imp().color.set(color);
        h.queue_draw();
    }
}

pub(crate) fn height(web: &impl IsA<gtk::Widget>) -> Option<i32> {
    web.parent()?.downcast::<Holder>().ok()?.imp().height.get()
}

pub(crate) fn turns(web: &impl IsA<gtk::Widget>) -> u32 {
    web.parent().and_then(|h| h.downcast::<Holder>().ok()).map_or(0, |h| h.imp().turns.get())
}

/// Counts what GTK draws of the page, a new picture or not.
pub(crate) fn looks(web: &impl IsA<gtk::Widget>) -> u32 {
    web.parent().and_then(|h| h.downcast::<Holder>().ok()).map_or(0, |h| h.imp().looks.get())
}

fn tallest(node: &gsk::RenderNode) -> Option<gdk::Texture> {
    if let Some(n) = node.downcast_ref::<gsk::TextureNode>() {
        return Some(n.texture());
    }
    if let Some(n) = node.downcast_ref::<gsk::TextureScaleNode>() {
        return Some(n.texture());
    }
    if let Some(n) = node.downcast_ref::<gsk::ContainerNode>() {
        return (0..n.n_children()).filter_map(|i| tallest(&n.child(i))).max_by_key(|t| t.height());
    }
    let inner = if let Some(n) = node.downcast_ref::<gsk::TransformNode>() {
        n.child()
    } else if let Some(n) = node.downcast_ref::<gsk::ClipNode>() {
        n.child()
    } else if let Some(n) = node.downcast_ref::<gsk::RoundedClipNode>() {
        n.child()
    } else if let Some(n) = node.downcast_ref::<gsk::OpacityNode>() {
        n.child()
    } else if let Some(n) = node.downcast_ref::<gsk::DebugNode>() {
        n.child()
    } else {
        return None;
    };
    tallest(&inner)
}
