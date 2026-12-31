//! The room labels take in a folded box.

use super::Port;
use crate::diagram::rings::{RING_SIZE, in_ring};
use crate::diagram::{COLLAPSED_SIZE, FRAME_GRID, PORT_RADIUS};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId};

/// About how wide `text` is in letters of `size`.
pub(super) fn text_width(text: &str, size: f32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let letters = text.chars().count() as f32;
    letters * size * 0.6
}

/// Sizes of an object's name and of the smaller text under it and at the ports.
pub(crate) const NAME_SIZE: f32 = 13.0;

pub(crate) const SMALL_SIZE: f32 = 10.5;

/// From a port, or the edge of the box, to a text beside it.
pub(crate) const LABEL_GAP: f32 = 4.0;

/// How much the name of a box moves away from a row of names of ports.
const NAME_SHIFT: f32 = 7.0;

/// What the names of a box's ports take of it.
#[derive(Default)]
pub(super) struct Labels {
    /// The widest ones on the left and on the right, with the port and the space around.
    pub(super) left: f32,
    pub(super) right: f32,
    /// The widest one at the top or the bottom.
    pub(super) row: f32,
    /// How many ports each side has: left, right, top, bottom.
    pub(super) count: [u8; 4],
}

pub(super) fn labels_of(ports: &[Port], object: ObjectId) -> Labels {
    let mut labels = Labels::default();
    for port in ports.iter().filter(|p| p.object == object) {
        let width = PORT_RADIUS + 2.0 * LABEL_GAP + text_width(&port.label, SMALL_SIZE);
        let side = if port.outward.x < 0.0 {
            labels.left = labels.left.max(width);
            0
        } else if port.outward.x > 0.0 {
            labels.right = labels.right.max(width);
            1
        } else {
            labels.row = labels.row.max(width);
            if port.outward.y < 0.0 { 2 } else { 3 }
        };
        labels.count[side] = labels.count[side].saturating_add(1);
    }
    labels
}

/// How wide the name of `object` and the text under it are.
pub(super) fn name_width(net: &Net, object: ObjectId) -> f32 {
    let o = &net.objects[object.0 as usize];
    // With its priority, shown or not: the box does not change with it.
    let under = format!(
        "{}, p = {}",
        o.template.as_deref().unwrap_or(""),
        o.priority
    );
    // Its count may be written by the name of its parameter.
    let by_name = o.count_symbol.as_ref().map(|s| o.label_with(s));
    let width = text_width(&o.label(), NAME_SIZE)
        .max(by_name.map_or(0.0, |name| text_width(&name, NAME_SIZE)))
        .max(text_width(&under, SMALL_SIZE));
    if in_ring(net, object) {
        width.max(RING_SIZE.x)
    } else {
        width
    }
}

/// What the ring of its copies takes of the height of the box of `object`.
fn room_for_ring(net: &Net, object: ObjectId) -> f32 {
    if in_ring(net, object) {
        RING_SIZE.y
    } else {
        0.0
    }
}

/// The size of the box of `object` with these `ports`: room for their names inside it beside its
/// own, and for the ports a grid square apart.
pub(crate) fn box_size(net: &Net, object: ObjectId, ports: &[Port]) -> Vec2 {
    let labels = labels_of(ports, object);
    let [left, right, top, bottom] = labels.count.map(f32::from);
    let beside = labels.left.max(LABEL_GAP) + name_width(net, object) + labels.right.max(LABEL_GAP);
    let rows = labels.row * (top.max(bottom) + 1.0);
    let mut height = FRAME_GRID * (left.max(right) + 1.0);
    if top > 0.0 && bottom > 0.0 {
        height = height.max(COLLAPSED_SIZE.y + FRAME_GRID);
    }
    let up = |x: f32| (x / FRAME_GRID).ceil() * FRAME_GRID;
    Vec2::new(
        up(beside.max(rows)).max(COLLAPSED_SIZE.x),
        height.max(COLLAPSED_SIZE.y + room_for_ring(net, object)),
    )
}

/// The middle of the name in the box `rect` of `object`: that of the box, or as near to it as the
/// names of the ports leave free.
pub(crate) fn name_center(net: &Net, object: ObjectId, rect: Rect, ports: &[Port]) -> Pos2 {
    let labels = labels_of(ports, object);
    let half = name_width(net, object) / 2.0;
    let least = rect.min.x + labels.left + half;
    let most = rect.max.x - labels.right - half;
    let x = if least <= most {
        rect.center().x.clamp(least, most)
    } else {
        f32::midpoint(least, most)
    };
    let shift = |count: u8| if count > 0 { NAME_SHIFT } else { 0.0 };
    let ring = room_for_ring(net, object) / 2.0;
    let y = rect.center().y - ring + shift(labels.count[2]) - shift(labels.count[3]);
    Pos2::new(x, y)
}
