//! Where links meet the boxes of objects, and the names of these ports.

use super::labels::{LABEL_GAP, SMALL_SIZE, text_width};
use super::{Port, across, pos};
use crate::diagram::{COLLAPSED_SIZE, FRAME_GRID, Node};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, PlaceId, PortSpot, Side};
use std::collections::HashMap;

/// Ports a user places lie on multiples of this from the middle of the side.
const PORT_STEP: f32 = 10.0;

/// Least distance between two ports on one side, and from a port to the box's corner.
const PORT_GAP: f32 = 10.0;

/// A side of an object's box.
pub(super) type BoxSide = (ObjectId, Side);

/// One end of a line, before the ports are placed.
pub(super) struct End {
    pub(super) line: usize,
    pub(super) place: PlaceId,
    pub(super) object: ObjectId,
    /// Where the line comes from, to choose the side by.
    pub(super) toward: Pos2,
    /// Whether that is a bend of the line.
    pub(super) bent: bool,
    pub(super) spot: Option<PortSpot>,
    /// Whether the others stay as if it had none.
    pub(super) beside: bool,
}

/// The ends of the lines `drawn` that lie on boxes. Those from `usual` on are of copies: they
/// leave where the line of the reference does, and have no other spots or bends.
pub(super) fn box_ends(
    net: &Net,
    drawn: &[(PlaceId, PlaceId)],
    usual: usize,
    boxes: &HashMap<ObjectId, Rect>,
) -> Vec<End> {
    let seen = |p: PlaceId| {
        let node = Node::Place(p);
        node.folded_into(net)
            .and_then(|o| boxes.get(&o))
            .map_or(node.position(net), |r| r.center())
    };
    let mut ends = Vec::new();
    for (line, &(a, b)) in drawn.iter().enumerate() {
        let route = net.places[a.0 as usize].line.route(net.view);
        let sides = [
            (a, b, route.bends.first(), route.from, route.beside[0]),
            (b, a, route.bends.last(), route.to, route.beside[1]),
        ]
        .map(|(place, other, bend, spot, beside)| {
            let own = line < usual;
            let spot = spot.filter(|_| own || place == a);
            (place, other, bend.filter(|_| own), spot, beside)
        });
        for (place, other, bend, spot, beside) in sides {
            let object = Node::Place(place)
                .folded_into(net)
                .filter(|o| boxes.contains_key(o));
            if let Some(object) = object {
                ends.push(End {
                    line,
                    place,
                    object,
                    toward: bend.map_or_else(|| seen(other), |&p| pos(p)),
                    bent: bend.is_some(),
                    beside: beside && spot.is_some(),
                    spot,
                });
            }
        }
    }
    ends
}

/// The side of `rect` facing `p`: the left or the right unless it is well above or below.
/// By the box's least size, for the side not to depend on how the box grew for its ports.
pub(super) fn side_facing(rect: Rect, p: Pos2) -> Side {
    let d = p - rect.center();
    let half = COLLAPSED_SIZE / 2.0;
    if d.y.abs() - half.y <= 2.0 * (d.x.abs() - half.x).max(0.0) {
        if d.x > 0.0 { Side::Right } else { Side::Left }
    } else if d.y > 0.0 {
        Side::Bottom
    } else {
        Side::Top
    }
}

pub(super) fn outward(side: Side) -> Vec2 {
    match side {
        Side::Left => -Vec2::X,
        Side::Right => Vec2::X,
        Side::Top => -Vec2::Y,
        Side::Bottom => Vec2::Y,
    }
}

/// How far from the middle of `side` a port may lie.
pub(super) fn reach(rect: Rect, side: Side) -> f32 {
    let length = match side {
        Side::Left | Side::Right => rect.height(),
        Side::Top | Side::Bottom => rect.width(),
    };
    (length / 2.0 - PORT_GAP).max(0.0)
}

pub(super) fn spot_at(rect: Rect, spot: PortSpot) -> Pos2 {
    let reach = reach(rect, spot.side);
    let along = spot.along.clamp(-reach, reach);
    let c = rect.center();
    match spot.side {
        Side::Left => Pos2::new(rect.min.x, c.y + along),
        Side::Right => Pos2::new(rect.max.x, c.y + along),
        Side::Top => Pos2::new(c.x + along, rect.min.y),
        Side::Bottom => Pos2::new(c.x + along, rect.max.y),
    }
}

/// The spot on the edge of `rect` nearest to `p`.
pub(super) fn nearest_spot(rect: Rect, p: Pos2) -> PortSpot {
    let d = p - rect.center();
    [Side::Left, Side::Right, Side::Top, Side::Bottom]
        .into_iter()
        .map(|side| {
            let along = match side {
                Side::Left | Side::Right => d.y,
                Side::Top | Side::Bottom => d.x,
            };
            let reach = reach(rect, side);
            let along = ((along / PORT_STEP).round() * PORT_STEP).clamp(-reach, reach);
            PortSpot { side, along }
        })
        .min_by(|&a, &b| {
            let far = |s| spot_at(rect, s).distance_sq(p);
            far(a).total_cmp(&far(b))
        })
        .unwrap_or(PortSpot {
            side: Side::Left,
            along: 0.0,
        })
}

/// The ports of one side of a box whose spots the program chooses, in their order along it.
pub(super) struct Row<'a> {
    pub(super) object: ObjectId,
    pub(super) side: Side,
    pub(super) places: Vec<(PlaceId, Vec<&'a End>)>,
    /// Where they are along the side, and where they are when spread evenly.
    pub(super) at: Vec<f32>,
    even: Vec<f32>,
    /// Least distance between two of them, and the part of the side they may take.
    gap: f32,
    pub(super) least: f32,
    pub(super) most: f32,
}

impl<'a> Row<'a> {
    pub(super) fn new(
        net: &Net,
        object: ObjectId,
        side: Side,
        rect: Rect,
        mut places: Vec<(PlaceId, Vec<&'a End>)>,
    ) -> Self {
        // By the way their lines go, so that these do not cross; two to the same box as there.
        let key = |ends: &[&End]| {
            let steep = |e: &&End| {
                let d = e.toward - rect.center();
                match side {
                    Side::Left | Side::Right => d.y / d.x.abs().max(1.0),
                    Side::Top | Side::Bottom => d.x / d.y.abs().max(1.0),
                }
            };
            #[allow(clippy::cast_precision_loss)]
            let n = ends.len() as f32;
            let line = ends.iter().map(|e| e.line).min();
            (ends.iter().map(steep).sum::<f32>() / n, line)
        };
        places.sort_by(|a, b| {
            let (a, b) = (key(&a.1), key(&b.1));
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        });
        let (middle, reach) = (across(side, rect.center()), reach(rect, side));
        #[allow(clippy::cast_precision_loss)]
        let step = 2.0 * (reach + PORT_GAP) / (places.len() as f32 + 1.0);
        #[allow(clippy::cast_precision_loss)]
        let even: Vec<f32> = (1..=places.len())
            .map(|k| middle - reach - PORT_GAP + step * k as f32)
            .collect();
        // Away from the corners, for the names to have room.
        let (gap, corner) = match side {
            Side::Left | Side::Right => (step.min(FRAME_GRID), PORT_GAP),
            Side::Top | Side::Bottom => {
                let widest = (places.iter())
                    .map(|(p, _)| text_width(net.place_name(*p), SMALL_SIZE))
                    .fold(0.0, f32::max);
                (step, widest + LABEL_GAP)
            }
        };
        let far = (reach - corner).max(step * 0.5 * steps_between(places.len()));
        Self {
            object,
            side,
            places,
            at: even.clone(),
            even,
            gap,
            least: middle - far,
            most: middle + far,
        }
    }
}

/// How many steps lie between the first and the last of `n` ports.
fn steps_between(n: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let steps = n.saturating_sub(1) as f32;
    steps
}

/// Moves the ports along their sides so that the lines which can be straight across, or straight
/// down, are. The others stay about evenly spread.
pub(super) fn face(
    rows: &mut [Row],
    drawn: &[(PlaceId, PlaceId)],
    ends: &[End],
    boxes: &HashMap<ObjectId, Rect>,
) {
    let mut found: HashMap<(usize, PlaceId), (usize, usize)> = HashMap::new();
    for (r, row) in rows.iter().enumerate() {
        for (k, (place, ends)) in row.places.iter().enumerate() {
            for end in ends {
                found.insert((end.line, *place), (r, k));
            }
        }
    }
    let chosen: HashMap<(usize, PlaceId), (Side, Pos2)> = (ends.iter())
        .filter_map(|e| {
            let spot = e.spot.filter(|_| !e.beside)?;
            Some((
                (e.line, e.place),
                (spot.side, spot_at(boxes[&e.object], spot)),
            ))
        })
        .collect();
    // What the end `e` of row `r` is to face: where that is, and the part of a side it may take.
    let other = |rows: &[Row], r: usize, e: &End| -> Option<(f32, f32, f32)> {
        let side = rows[r].side;
        let (a, b) = drawn[e.line];
        let key = (e.line, if a == e.place { b } else { a });
        let facing = |s: Side| outward(s) + outward(side) == Vec2::ZERO;
        let point = |p: Pos2| (across(side, p), across(side, p), across(side, p));
        if e.bent {
            return Some(point(e.toward));
        }
        if let Some(&(q, k)) = found.get(&key) {
            let row = &rows[q];
            return facing(row.side).then_some((row.at[k], row.least, row.most));
        }
        if let Some(&(s, p)) = chosen.get(&key) {
            return facing(s).then_some(point(p));
        }
        Some(point(e.toward))
    };
    // First both ends come nearer, then each goes to where the other is.
    for round in 0..8 {
        for r in 0..rows.len() {
            let row = &rows[r];
            let wishes: Vec<(f32, f32)> = (row.places.iter().enumerate())
                .map(|(k, (_, ends))| {
                    let (now, even) = (row.at[k], row.even[k]);
                    (ends.iter())
                        .filter_map(|e| other(rows, r, e))
                        .filter_map(|(at, least, most)| {
                            let (least, most) = (least.max(row.least), most.min(row.most));
                            let at = if round < 3 {
                                f32::midpoint(now, at)
                            } else {
                                at
                            };
                            (least <= most).then(|| at.clamp(least, most))
                        })
                        .min_by(|a, b| (a - even).abs().total_cmp(&(b - even).abs()))
                        .map_or((even, 1.0), |at| (at, 1000.0))
                })
                .collect();
            rows[r].at = in_order(&wishes, row.gap, row.least, row.most);
        }
    }
}

/// The places nearest to those wished for (each with its weight) that keep their order, at least
/// `gap` apart, from `least` to `most`.
pub(super) fn in_order(wishes: &[(f32, f32)], gap: f32, least: f32, most: f32) -> Vec<f32> {
    #[allow(clippy::cast_precision_loss)]
    let before = |k: usize| gap * k as f32;
    // Without the gaps they only must not go back: those that would go together, to their mean.
    let mut groups: Vec<(f32, f32, usize)> = Vec::new();
    for (k, &(at, weight)) in wishes.iter().enumerate() {
        let mut group = (at - before(k), weight, 1);
        while let Some(&(mean, w, n)) = groups.last()
            && mean > group.0
        {
            groups.pop();
            group = (
                (mean * w + group.0 * group.1) / (w + group.1),
                w + group.1,
                n + group.2,
            );
        }
        groups.push(group);
    }
    let end = (most - before(wishes.len().saturating_sub(1))).max(least);
    (groups.iter())
        .flat_map(|&(mean, _, n)| std::iter::repeat_n(mean.clamp(least, end), n))
        .enumerate()
        .map(|(k, at)| at + before(k))
        .collect()
}

/// `along`, or the nearest spot to it clear of those `used`.
pub(super) fn clear_spot(along: f32, reach: f32, used: &[f32]) -> f32 {
    let clear = |x: f32| used.iter().all(|u| (u - x).abs() >= PORT_GAP - 0.01);
    if clear(along) {
        return along;
    }
    (1_u8..80)
        .flat_map(|k| {
            let d = f32::from(k) * PORT_STEP / 2.0;
            [along - d, along + d]
        })
        .find(|&x| x.abs() <= reach && clear(x))
        .unwrap_or(along)
}

/// Ports of one box for different places of one name are called by the object of their place too.
pub(super) fn name_ports(net: &Net, ports: &mut [Port]) {
    let clash: Vec<bool> = ports
        .iter()
        .map(|p| {
            ports
                .iter()
                .any(|q| q.place != p.place && q.object == p.object && q.label == p.label)
        })
        .collect();
    for (port, clash) in ports.iter_mut().zip(clash) {
        if clash {
            port.label = net.qualified_place_name(port.place);
        }
    }
}
