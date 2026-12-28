//! How it is shown that the copies of an object follow each other in a ring.

use super::Frame;
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, PlaceId};

/// Whether the copies of `o` follow each other in a ring.
pub(crate) fn in_ring(net: &Net, o: ObjectId) -> bool {
    net.ring_places(o).next().is_some()
}

/// The room under the name in the box of a folded object in a ring, for its copies.
pub(crate) const RING_SIZE: Vec2 = Vec2::new(140.0, 80.0);

/// The copies of an object in a ring, in its box: the first two and the last, or all if there are
/// at most three, each a card of the same size with its number; the ways from one to the next, and
/// dots for those left out.
pub(crate) struct Cards {
    pub(crate) cards: Vec<(Rect, u32)>,
    pub(crate) arrows: Vec<Vec<Pos2>>,
    pub(crate) dots: Vec<Pos2>,
}

/// The cards in the box of `object`, whose name is at `name`; `None` if it is no ring.
pub(crate) fn cards(net: &Net, object: ObjectId, name: Pos2) -> Option<Cards> {
    const HEIGHT: f32 = 20.0;
    let end = net.ring_places(object).next()?;
    let count = net.objects[object.0 as usize].count;
    let closed = closed(net, object, end);
    let width = (12.0 + 7.0 * count.to_string().len() as f32).clamp(34.0, 58.0);
    let card = |x: f32, y: f32, number: u32| {
        let at = name + Vec2::new(x, y);
        (Rect::from_center_size(at, Vec2::new(width, HEIGHT)), number)
    };
    // A quarter of an oval, or a half of one, round the outside.
    let bent = |a: Pos2, corner: Pos2, b: Pos2| -> Vec<Pos2> {
        (0..=10)
            .map(|i| i as f32 / 10.0)
            .map(|t| a.lerp(corner, t).lerp(corner.lerp(b, t), t))
            .collect()
    };
    if count < 3 {
        let cards = vec![card(-40.0, 58.0, 1), card(40.0, 58.0, 2)];
        let (a, b) = (cards[0].0, cards[1].0);
        let over = |a: Pos2, b: Pos2, y: f32| bent(a, a.lerp(b, 0.5) + Vec2::new(0.0, y), b);
        let mut arrows = vec![over(a.center_top(), b.center_top(), -28.0)];
        if closed {
            arrows.push(over(b.center_bottom(), a.center_bottom(), 28.0));
        }
        return Some(Cards {
            cards,
            arrows,
            dots: Vec::new(),
        });
    }
    let off = RING_SIZE.x / 2.0 - width / 2.0;
    let cards = vec![
        card(0.0, 38.0, 1),
        card(off, 80.0, 2),
        card(-off, 80.0, count),
    ];
    let (first, second, last) = (cards[0].0, cards[1].0, cards[2].0);
    let corner = |card: Rect| Pos2::new(card.center().x, first.center().y);
    let mut arrows = vec![bent(
        first.right_center(),
        corner(second),
        second.center_top(),
    )];
    if closed {
        arrows.push(bent(last.center_top(), corner(last), first.left_center()));
    }
    let (from, to) = (second.left_center(), last.right_center());
    let dots = if count == 3 {
        arrows.push(vec![from, to]);
        Vec::new()
    } else {
        [0.3, 0.5, 0.7].map(|t| from.lerp(to, t)).to_vec()
    };
    Some(Cards {
        cards,
        arrows,
        dots,
    })
}

/// Whether the last copy leads to the first: at `end`, a place of the next copy. If it leads out,
/// the copies are a chain.
fn closed(net: &Net, object: ObjectId, end: PlaceId) -> bool {
    let last = net.objects[object.0 as usize].count as usize - 1;
    let own = &net.places[end.0 as usize].copy_references;
    own.get(last).is_none_or(Option::is_none)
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
    if closed(net, object, reference) {
        order += " → 1";
    }
    Some(order)
}
