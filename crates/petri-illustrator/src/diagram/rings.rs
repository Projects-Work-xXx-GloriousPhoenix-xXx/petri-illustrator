//! How it is shown that the copies of an object follow each other in a ring.

use super::Frame;
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, PlaceId};

/// Whether the copies of `o` follow each other in a ring.
pub(crate) fn in_ring(net: &Net, o: ObjectId) -> bool {
    net.ring_places(o).next().is_some()
}

/// Around the box of an object ×N in a ring: the cards of the other copies, each with its number,
/// and the dots between them. Of two copies the other one lies below, of more the second and the
/// last do.
pub(crate) struct Cards {
    pub(crate) cards: Vec<(Rect, u32)>,
    pub(crate) dots: Vec<Pos2>,
}

/// The cards around the box `front` of an object in a ring of `count` copies.
pub(crate) fn cards(front: Rect, count: u32) -> Cards {
    const GAP: f32 = 44.0;
    let size = Vec2::new((front.width() * 0.55).min(110.0), 36.0);
    let y = front.bottom() + GAP + size.y / 2.0;
    let middle = front.center().x;
    if count < 3 {
        let below = Rect::from_center_size(Pos2::new(middle, y), size);
        let side = |x: f32, out: f32| {
            [(0.2, 0.0), (0.5, 4.0), (0.8, 0.0)]
                .map(|(t, bow)| Pos2::new(x + out * bow, front.bottom() + GAP * t))
        };
        let half = size.x / 2.0 - 8.0;
        let dots = [side(middle - half, -1.0), side(middle + half, 1.0)].concat();
        return Cards {
            cards: vec![(below, 2)],
            dots,
        };
    }
    // Clear of each other, however small the box is.
    let off = (front.width() / 2.0).max(size.x / 2.0 + 28.0);
    let at = |x: f32| Rect::from_center_size(Pos2::new(x, y), size);
    let (second, last) = (at(middle + off), at(middle - off));
    let bow = |a: Pos2, b: Pos2, out: Vec2| {
        [(0.2, 0.64), (0.5, 1.0), (0.8, 0.64)].map(|(t, k)| a.lerp(b, t) + out * k)
    };
    let side = |card: Rect, x: f32, out: f32| {
        let a = Pos2::new(x, front.bottom());
        bow(a, card.center_top(), Vec2::new(out, 0.0))
    };
    let inset = (front.width() / 2.0 - 14.0).max(0.0);
    let under = bow(
        second.left_center(),
        last.right_center(),
        Vec2::new(0.0, 8.0),
    );
    Cards {
        cards: vec![(second, 2), (last, count)],
        dots: [
            side(second, middle + inset, 5.0),
            under,
            side(last, middle - inset, -5.0),
        ]
        .concat(),
    }
}

/// The way of the line from `reference`, which stands for a place of the next copy, to that
/// place: out of the frame of the object, under it and back into it. Without its ends; `None` if
/// it is drawn otherwise.
pub(crate) fn way_round(net: &Net, frames: &[Frame], reference: PlaceId) -> Option<Vec<Pos2>> {
    const OUT: f32 = 26.0;
    let object = net.next_copy_of(reference)?;
    let rect = frames
        .iter()
        .find(|f| f.object == object && !f.collapsed)?
        .rect;
    let at = |p: PlaceId| Pos2::from(net.places[p.0 as usize].position);
    let (a, b) = (at(reference), at(net.resolve(reference)));
    // Out on the side the place is nearer to than the other end.
    let (from, to) = if a.x >= b.x {
        (rect.right() + OUT, rect.left() - OUT)
    } else {
        (rect.left() - OUT, rect.right() + OUT)
    };
    let nth = net.ring_places(object).position(|p| p == reference)?;
    let under = rect.bottom() + OUT + 14.0 * nth as f32;
    Some(vec![
        Pos2::new(from, a.y),
        Pos2::new(from, under),
        Pos2::new(to, under),
        Pos2::new(to, b.y),
    ])
}

/// The numbers of the copies in the order they follow each other, for the line under the frame.
pub(crate) fn order(net: &Net, reference: PlaceId) -> Option<String> {
    let object = net.next_copy_of(reference)?;
    let count = net.objects[object.0 as usize].count;
    let mut order = match count {
        2 => "1 → 2".to_owned(),
        3 => "1 → 2 → 3".to_owned(),
        _ => format!("1 → 2 → … → {count}"),
    };
    let own = &net.places[reference.0 as usize].copy_references;
    // The last copy may lead out: then it is a chain.
    if own.get(count as usize - 1).is_none_or(Option::is_none) {
        order += " → 1";
    }
    Some(order)
}
