//! The lines of links between Petri objects: which places they join, where they leave the boxes
//! of folded objects (their ports) and the points they bend at. Pure functions, in diagram units.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{CrossingStyle, LineId, Net, ObjectId, PlaceId, PortSpot, Side, View};

use crate::diagram::{self, ArcPath, COLLAPSED_SIZE, FRAME_GRID, Frame, Node, PORT_RADIUS};
use crate::geometry::{self, PLACE_RADIUS};
use crate::i18n::tr;

/// Ports a user places lie on multiples of this from the middle of the side.
const PORT_STEP: f32 = 10.0;
/// Least distance between two ports on one side, and from a port to the box's corner.
const PORT_GAP: f32 = 10.0;

/// A place of a collapsed object that is linked to a place outside it, on the edge of the box. A
/// place has a port for every side its lines leave on, and every spot chosen for one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Port {
    pub(crate) object: ObjectId,
    pub(crate) place: PlaceId,
    /// The place's name; with its object's when another port of the box has the same name.
    pub(crate) label: String,
    pub(crate) at: Pos2,
    /// Out of the box, across its edge.
    pub(crate) outward: Vec2,
}

/// The line of a reference place's link.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) reference: PlaceId,
    /// The place at its other end.
    pub(crate) to: PlaceId,
    /// From the reference's end to the other.
    pub(crate) points: Vec<Pos2>,
    /// Whether it goes to a place that only some copies of the object use: a straight line the
    /// program draws, with nothing in it to drag.
    pub(crate) of_copies: bool,
}

/// A part of a line that can be dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Handle {
    /// Its end at the reference place.
    From,
    /// Its other end.
    To,
    /// The bend with this index.
    Bend(usize),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Drawing {
    pub(crate) ports: Vec<Port>,
    pub(crate) lines: Vec<Line>,
}

/// A side of an object's box.
type BoxSide = (ObjectId, Side);

/// One end of a line, before the ports are placed.
struct End {
    line: usize,
    place: PlaceId,
    object: ObjectId,
    /// Where the line comes from, to choose the side by.
    toward: Pos2,
    /// Whether that is a bend of the line.
    bent: bool,
    spot: Option<PortSpot>,
}

/// The lines with a drawing between two things: (the reference, the place its line goes to).
fn drawn(net: &Net) -> Vec<(PlaceId, PlaceId)> {
    diagram::links(net)
        .filter(|&(a, b)| {
            let (oa, ob) = (
                Node::Place(a).folded_into(net),
                Node::Place(b).folded_into(net),
            );
            oa.is_none() || oa != ob
        })
        .collect()
}

fn pos(p: [f32; 2]) -> Pos2 {
    Pos2::new(p[0], p[1])
}

/// The ends of the lines `drawn` that lie on boxes. Those from `usual` on are of copies: they
/// leave where the line of the reference does, and have no other spots or bends.
fn box_ends(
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
            (a, b, route.bends.first(), route.from),
            (b, a, route.bends.last(), route.to),
        ]
        .map(|(place, other, bend, spot)| {
            let own = line < usual;
            let spot = spot.filter(|_| own || place == a);
            (place, other, bend.filter(|_| own), spot)
        });
        for (place, other, bend, spot) in sides {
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
                    spot,
                });
            }
        }
    }
    ends
}

/// The side of `rect` facing `p`: the left or the right unless it is well above or below.
/// By the box's least size, for the side not to depend on how the box grew for its ports.
fn side_facing(rect: Rect, p: Pos2) -> Side {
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

fn outward(side: Side) -> Vec2 {
    match side {
        Side::Left => -Vec2::X,
        Side::Right => Vec2::X,
        Side::Top => -Vec2::Y,
        Side::Bottom => Vec2::Y,
    }
}

/// How far from the middle of `side` a port may lie.
fn reach(rect: Rect, side: Side) -> f32 {
    let length = match side {
        Side::Left | Side::Right => rect.height(),
        Side::Top | Side::Bottom => rect.width(),
    };
    (length / 2.0 - PORT_GAP).max(0.0)
}

fn spot_at(rect: Rect, spot: PortSpot) -> Pos2 {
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
fn nearest_spot(rect: Rect, p: Pos2) -> PortSpot {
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

/// About how wide `text` is in letters of `size`.
fn text_width(text: &str, size: f32) -> f32 {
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
struct Labels {
    /// The widest ones on the left and on the right, with the port and the space around.
    left: f32,
    right: f32,
    /// The widest one at the top or the bottom.
    row: f32,
    /// How many ports each side has: left, right, top, bottom.
    count: [u8; 4],
}

fn labels_of(ports: &[Port], object: ObjectId) -> Labels {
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
fn name_width(net: &Net, object: ObjectId) -> f32 {
    let o = &net.objects[object.0 as usize];
    // With its priority, shown or not: the box does not change with it.
    let under = format!(
        "{}, p = {}",
        o.template.as_deref().unwrap_or(""),
        o.priority
    );
    text_width(&o.label(), NAME_SIZE).max(text_width(&under, SMALL_SIZE))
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
        height.max(COLLAPSED_SIZE.y),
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
    let y = rect.center().y + shift(labels.count[2]) - shift(labels.count[3]);
    Pos2::new(x, y)
}

/// The ports of the collapsed objects among `frames`, and the lines of all links.
pub(crate) fn drawing(net: &Net, frames: &[Frame]) -> Drawing {
    // In the view of the net a reference lies under its place.
    if net.view == View::Net {
        return Drawing::default();
    }
    let boxes: HashMap<ObjectId, Rect> = frames
        .iter()
        .filter(|f| f.collapsed)
        .map(|f| (f.object, f.rect))
        .collect();
    let mut drawn = drawn(net);
    // Then the lines to the places only some copies use.
    let usual = drawn.len();
    for p in (0..net.places.len()).map(diagram::place_id) {
        let from = Node::Place(p).folded_into(net);
        for to in net.other_references(p) {
            if from.is_none() || from != Node::Place(to).folded_into(net) {
                drawn.push((p, to));
            }
        }
    }
    let ends = box_ends(net, &drawn, usual, &boxes);

    // The ports: those with a chosen spot, then the others spread along the side they face.
    let mut ports: Vec<Port> = Vec::new();
    let mut port_of: HashMap<(usize, PlaceId), Pos2> = HashMap::new();
    let mut taken: HashMap<BoxSide, Vec<f32>> = HashMap::new();
    let mut free: HashMap<BoxSide, Vec<(PlaceId, Vec<&End>)>> = HashMap::new();
    let mut add = |object: ObjectId, place: PlaceId, side: Side, at: Pos2| {
        if !ports.iter().any(|p| p.place == place && p.at == at) {
            ports.push(Port {
                object,
                place,
                label: net.place_name(place).to_owned(),
                at,
                outward: outward(side),
            });
        }
    };
    for end in &ends {
        let rect = boxes[&end.object];
        if let Some(spot) = end.spot {
            let at = spot_at(rect, spot);
            add(end.object, end.place, spot.side, at);
            port_of.insert((end.line, end.place), at);
            let reach = reach(rect, spot.side);
            taken
                .entry((end.object, spot.side))
                .or_default()
                .push(spot.along.clamp(-reach, reach));
        } else {
            let places = free
                .entry((end.object, side_facing(rect, end.toward)))
                .or_default();
            match places.iter_mut().find(|(p, _)| *p == end.place) {
                Some((_, ends)) => ends.push(end),
                None => places.push((end.place, vec![end])),
            }
        }
    }
    let mut rows: Vec<Row> = (free.into_iter())
        .map(|((object, side), places)| Row::new(net, object, side, boxes[&object], places))
        .collect();
    rows.sort_by_key(|r| (r.object.0, r.side as u8));
    face(&mut rows, &drawn, &ends, &boxes);
    for row in rows {
        let (object, side) = (row.object, row.side);
        let rect = boxes[&object];
        let used = taken.entry((object, side)).or_default();
        let reach = reach(rect, side);
        for ((place, ends), at) in row.places.into_iter().zip(row.at) {
            let along = clear_spot(at - across(side, rect.center()), reach, used);
            used.push(along);
            let at = spot_at(rect, PortSpot { side, along });
            add(object, place, side, at);
            for end in ends {
                port_of.insert((end.line, place), at);
            }
        }
    }
    ports.sort_by(|a, b| {
        (a.place.0.cmp(&b.place.0))
            .then(a.at.x.total_cmp(&b.at.x))
            .then(a.at.y.total_cmp(&b.at.y))
    });
    name_ports(net, &mut ports);

    let lines = drawn
        .iter()
        .enumerate()
        .map(|(i, &(a, b))| {
            // Each end's middle, and the space to leave round it.
            let end = |p: PlaceId| match port_of.get(&(i, p)) {
                Some(&at) => (at, PORT_RADIUS + 2.0),
                None => (Node::Place(p).position(net), PLACE_RADIUS + 3.0),
            };
            let ((from, from_gap), (to, to_gap)) = (end(a), end(b));
            let mut points = vec![from];
            if i < usual {
                let bends = &net.places[a.0 as usize].line.route(net.view).bends;
                points.extend(bends.iter().copied().map(pos));
            }
            points.push(to);
            let last = points.len() - 1;
            points[0] = from + (points[1] - from).normalized() * from_gap;
            points[last] = to + (points[last - 1] - to).normalized() * to_gap;
            Line {
                reference: a,
                to: b,
                points,
                of_copies: i >= usual,
            }
        })
        .collect();
    Drawing { ports, lines }
}

/// The coordinate of `p` that changes along `side`.
fn across(side: Side, p: Pos2) -> f32 {
    match side {
        Side::Left | Side::Right => p.y,
        Side::Top | Side::Bottom => p.x,
    }
}

/// The ports of one side of a box whose spots the program chooses, in their order along it.
struct Row<'a> {
    object: ObjectId,
    side: Side,
    places: Vec<(PlaceId, Vec<&'a End>)>,
    /// Where they are along the side, and where they are when spread evenly.
    at: Vec<f32>,
    even: Vec<f32>,
    /// Least distance between two of them, and the part of the side they may take.
    gap: f32,
    least: f32,
    most: f32,
}

impl<'a> Row<'a> {
    fn new(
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
fn face(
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
            let spot = e.spot?;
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
fn in_order(wishes: &[(f32, f32)], gap: f32, least: f32, most: f32) -> Vec<f32> {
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
fn clear_spot(along: f32, reach: f32, used: &[f32]) -> f32 {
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
fn name_ports(net: &Net, ports: &mut [Port]) {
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

impl Drawing {
    /// The line passing within `tolerance` of `p`, of those `shown`.
    pub(crate) fn line_at(
        &self,
        p: Pos2,
        tolerance: f32,
        shown: impl Fn(&Line) -> bool,
    ) -> Option<PlaceId> {
        self.lines
            .iter()
            .filter(|l| shown(l))
            .map(|l| (l.reference, geometry::distance_to_polyline(p, &l.points)))
            .filter(|&(_, d)| d <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(r, _)| r)
    }

    pub(crate) fn port_at(&self, p: Pos2, tolerance: f32) -> Option<PlaceId> {
        self.ports
            .iter()
            .filter(|port| port.at.distance(p) <= PORT_RADIUS + tolerance)
            .min_by(|a, b| a.at.distance_sq(p).total_cmp(&b.at.distance_sq(p)))
            .map(|port| port.place)
    }

    /// The ends of the lines at the port under `p`.
    pub(crate) fn ends_at_port(&self, p: Pos2, tolerance: f32) -> Vec<(PlaceId, Handle)> {
        let Some(port) = (self.ports.iter())
            .filter(|port| port.at.distance(p) <= PORT_RADIUS + tolerance)
            .min_by(|a, b| a.at.distance_sq(p).total_cmp(&b.at.distance_sq(p)))
        else {
            return Vec::new();
        };
        let here = |end: Pos2| end.distance(port.at) <= PORT_RADIUS + 3.0;
        (self.lines.iter())
            .filter(|l| !l.of_copies)
            .filter_map(|l| {
                let (&first, &last) = (l.points.first()?, l.points.last()?);
                if l.reference == port.place && here(first) {
                    Some((l.reference, Handle::From))
                } else if l.to == port.place && here(last) {
                    Some((l.reference, Handle::To))
                } else {
                    None
                }
            })
            .collect()
    }

    pub(crate) fn line(&self, reference: PlaceId) -> Option<&Line> {
        self.lines.iter().find(|l| l.reference == reference)
    }

    /// The handle of `reference`'s line within `tolerance` of `p`.
    pub(crate) fn handle_at(&self, reference: PlaceId, p: Pos2, tolerance: f32) -> Option<Handle> {
        let points = &self.line(reference)?.points;
        (0..points.len())
            .map(|i| (i, points[i].distance(p)))
            .filter(|&(_, d)| d <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| match i {
                0 => Handle::From,
                i if i + 1 == points.len() => Handle::To,
                i => Handle::Bend(i - 1),
            })
    }

    /// Adds a bend at `p` to `reference`'s line, in its part nearest to `p`.
    pub(crate) fn bend(&self, net: &mut Net, reference: PlaceId, p: Pos2) -> Option<Handle> {
        let points = &self.line(reference)?.points;
        let (part, _) = points
            .windows(2)
            .map(|w| geometry::distance_to_segment(p, w[0], w[1]))
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let view = net.view;
        let bends = &mut net.places[reference.0 as usize].line.route_mut(view).bends;
        bends.insert(part.min(bends.len()), [p.x, p.y]);
        Some(Handle::Bend(part))
    }
}

/// Moves a handle of `reference`'s line to `p`: a bend anywhere, an end along the edge of the box
/// it is on. An end at a place stays there.
pub(crate) fn drag(net: &mut Net, frames: &[Frame], reference: PlaceId, handle: Handle, p: Pos2) {
    let view = net.view;
    let spot = |net: &Net, place: PlaceId| {
        let object = Node::Place(place).folded_into(net)?;
        let frame = frames.iter().find(|f| f.object == object && f.collapsed)?;
        Some(nearest_spot(frame.rect, p))
    };
    match handle {
        Handle::Bend(i) => {
            let route = net.places[reference.0 as usize].line.route_mut(view);
            if let Some(bend) = route.bends.get_mut(i) {
                *bend = [p.x, p.y];
            }
        }
        Handle::From => {
            if let Some(spot) = spot(net, reference) {
                net.places[reference.0 as usize].line.route_mut(view).from = Some(spot);
            }
        }
        Handle::To => {
            if let Some(spot) = net.link_end(reference).and_then(|to| spot(net, to)) {
                net.places[reference.0 as usize].line.route_mut(view).to = Some(spot);
            }
        }
    }
}

/// Which edges of a box a drag moves: to the side (-1 left, 1 right) and down (-1 top, 1 bottom).
pub(crate) type Edges = [i8; 2];

/// The edges of `rect` at `p`: one, or two at a corner.
pub(crate) fn edges_at(rect: Rect, p: Pos2, tolerance: f32) -> Option<Edges> {
    if !rect.expand(tolerance).contains(p) {
        return None;
    }
    let near = |min: f32, max: f32, x: f32| {
        if (x - max).abs() <= tolerance {
            1
        } else {
            -i8::from((x - min).abs() <= tolerance)
        }
    };
    let edges = [
        near(rect.min.x, rect.max.x, p.x),
        near(rect.min.y, rect.max.y, p.y),
    ];
    (edges != [0, 0]).then_some(edges)
}

/// Moves `edges` of the box of `object` to `p`; the others, and the ports with a chosen spot, stay
/// where they are. The box gets no smaller than its ports and names need; at that size it is the
/// program's to choose again.
pub(crate) fn resize(net: &mut Net, object: ObjectId, edges: Edges, p: Pos2) {
    let i = object.0 as usize;
    let area = |net: &Net| {
        (diagram::frames(net).iter())
            .find(|f| f.object == object && f.collapsed)
            .map(|f| f.rect)
    };
    let Some(before) = area(net) else {
        return;
    };
    let p = geometry::snap(p, FRAME_GRID);
    let mut size = before.size();
    for axis in 0..2 {
        match edges[axis] {
            1 => size[axis] = p[axis] - before.min[axis],
            -1 => size[axis] = before.max[axis] - p[axis],
            _ => {}
        }
    }
    let old = net.objects[i].folded_size.take();
    let Some(least) = area(net).map(|r| r.size()) else {
        net.objects[i].folded_size = old;
        return;
    };
    let size = size.max(least);
    if size != least {
        net.objects[i].folded_size = Some(size.into());
    }
    let Some(after) = area(net) else {
        return;
    };
    let mut corner = before.min;
    for axis in 0..2 {
        if edges[axis] == -1 {
            corner[axis] = before.max[axis] - after.size()[axis];
        }
    }
    keep_corner(net, object, before, after, corner);
}

/// Gives the size of the box of `object` back to the program; its top left corner stays.
pub(crate) fn reset_size(net: &mut Net, object: ObjectId) {
    let area = |net: &Net| {
        (diagram::frames(net).iter())
            .find(|f| f.object == object && f.collapsed)
            .map(|f| f.rect)
    };
    let before = area(net);
    net.objects[object.0 as usize].folded_size = None;
    if let (Some(before), Some(after)) = (before, area(net)) {
        keep_corner(net, object, before, after, before.min);
    }
}

/// After the box of `object` changed from `before` to `after`: moves it to have its top left corner
/// at `corner`, and its ports with a chosen spot back to where they were.
fn keep_corner(net: &mut Net, object: ObjectId, before: Rect, after: Rect, corner: Pos2) {
    let shift = |net: &mut Net, by: Vec2| {
        for n in diagram::nodes_within(net, object) {
            let at = n.position(net) + by;
            n.set_position(net, at);
        }
    };
    let by = corner - after.min;
    if by != Vec2::ZERO {
        shift(net, by);
        // Halves of the grid round away from zero, so past it a box may land a square off: then
        // its middle goes just off the half.
        let now = (diagram::frames(net).iter())
            .find(|f| f.object == object && f.collapsed)
            .map_or(corner, |f| f.rect.min);
        let off = corner - now;
        if off != Vec2::ZERO {
            shift(
                net,
                Vec2::new(off.x.clamp(-1.0, 1.0), off.y.clamp(-1.0, 1.0)),
            );
        }
    }
    let moved = after.center() + by - before.center();
    if moved == Vec2::ZERO {
        return;
    }
    let view = net.view;
    let back = |spot: &mut Option<PortSpot>| {
        if let Some(spot) = spot {
            spot.along -= match spot.side {
                Side::Left | Side::Right => moved.y,
                Side::Top | Side::Bottom => moved.x,
            };
        }
    };
    for k in 0..net.places.len() {
        let reference = diagram::place_id(k);
        let Some(to) = net.link_end(reference) else {
            continue;
        };
        let here = |p: PlaceId| Node::Place(p).folded_into(net) == Some(object);
        let (from, to) = (here(reference), here(to));
        let route = net.places[k].line.route_mut(view);
        if from {
            back(&mut route.from);
        }
        if to {
            back(&mut route.to);
        }
    }
}

/// Drops the bend with index `i` where it hardly bends the line.
pub(crate) fn tidy_bend(net: &mut Net, frames: &[Frame], reference: PlaceId, i: usize) {
    let points = match drawing(net, frames).line(reference) {
        Some(line) => line.points.clone(),
        None => return,
    };
    if let Some(&[before, at, after]) = points.get(i..i + 3).and_then(|w| w.first_chunk())
        && geometry::distance_to_segment(at, before, after) < 4.0
    {
        remove_bend(net, reference, i);
    }
}

pub(crate) fn remove_bend(net: &mut Net, reference: PlaceId, i: usize) {
    let view = net.view;
    let bends = &mut net.places[reference.0 as usize].line.route_mut(view).bends;
    if i < bends.len() {
        bends.remove(i);
    }
}

/// Moves the bends of the lines between `nodes` along with them.
pub(crate) fn move_bends(net: &mut Net, nodes: &[Node], by: Vec2) {
    if by == Vec2::ZERO {
        return;
    }
    let view = net.view;
    for (a, b) in drawn(net) {
        if nodes.contains(&Node::Place(a)) && nodes.contains(&Node::Place(b)) {
            for p in &mut net.places[a.0 as usize].line.route_mut(view).bends {
                *p = [p[0] + by.x, p[1] + by.y];
            }
        }
    }
}

/// Forgets the bends of the lines that end at one of `nodes`, which were laid out anew.
pub(crate) fn straighten(net: &mut Net, nodes: &[Node]) {
    let view = net.view;
    if view == View::Net {
        return;
    }
    let ends: Vec<(PlaceId, PlaceId)> = diagram::links(net).collect();
    for (a, b) in ends {
        if nodes.contains(&Node::Place(a)) || nodes.contains(&Node::Place(b)) {
            net.places[a.0 as usize].line.route_mut(view).bends.clear();
        }
    }
}

// ---- arcs over crossing lines ----------------------------------------------------------------

/// How high a line rises over a line it crosses.
const HOP: f32 = 6.0;
/// No hop this near the ends of a line, room for its arrowhead.
const HOP_END: f32 = 16.0;
/// Above this many pieces of lines the hops are left out: they could not be told apart.
const MOST_PIECES: usize = 4000;

/// A line with arcs over the lines it crosses.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Hopped {
    pub(crate) points: Vec<Pos2>,
    /// Which of its points make each arc.
    pub(crate) arcs: Vec<Range<usize>>,
}

pub(crate) fn crossing_name(style: CrossingStyle) -> &'static str {
    match style {
        CrossingStyle::Hops => tr("Hop over"),
        CrossingStyle::Dots => tr("Dot"),
        CrossingStyle::Circles => tr("Hollow dot"),
        CrossingStyle::Crosses => tr("Cross"),
        CrossingStyle::Plain => tr("Plain"),
    }
}

pub(crate) fn crossing_hint(style: CrossingStyle) -> &'static str {
    match style {
        CrossingStyle::Hops => tr("One line goes over the other in a small arc"),
        CrossingStyle::Dots => tr("A dot where the lines cross"),
        CrossingStyle::Circles => tr("A hollow dot where the lines cross"),
        CrossingStyle::Crosses => tr("A small cross where the lines cross"),
        CrossingStyle::Plain => tr("The lines just cross"),
    }
}

/// A line that may cross others.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Track<'a> {
    pub(crate) id: LineId,
    pub(crate) points: &'a [Pos2],
    /// The line of the higher one is the upper.
    pub(crate) order: i32,
}

/// The size of the marks of crossings, across: as long as none is chosen, and the least and the
/// greatest to choose.
pub(crate) const MARK_SIZE: f32 = 8.0;
pub(crate) const MARK_SIZES: std::ops::RangeInclusive<f32> = 2.0..=30.0;

/// Points this near to each other are one to the eye.
pub(crate) const SAME_POINT: f32 = 1.0;

/// The style and the size of the crossings that have none of their own: of arcs, and of those
/// where a link is one of the lines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct UsualCrossings {
    pub(crate) arcs: (CrossingStyle, f32),
    pub(crate) links: (CrossingStyle, f32),
}

impl Default for UsualCrossings {
    fn default() -> Self {
        let look = (CrossingStyle::default(), MARK_SIZE);
        Self {
            arcs: look,
            links: look,
        }
    }
}

impl UsualCrossings {
    fn of(self, ids: [LineId; 2]) -> (CrossingStyle, f32) {
        if ids.iter().any(|id| matches!(id, LineId::Link(_))) {
            self.links
        } else {
            self.arcs
        }
    }
}

/// Where two lines cross.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Crossing {
    pub(crate) at: Pos2,
    /// The indices of the lines, the one with the lesser id first.
    pub(crate) lines: [usize; 2],
    /// Which piece of each line it is on.
    pieces: [usize; 2],
    pub(crate) ids: [LineId; 2],
    /// Which it is of all the crossings of the two, along the first of them.
    pub(crate) nth: u32,
    /// Halfway between the directions of the two lines.
    pub(crate) axis: Vec2,
    pub(crate) style: CrossingStyle,
    /// How large its mark is, across.
    pub(crate) size: f32,
}

impl Crossing {
    /// The index of the line whose colour a mark here has: the upper one, or of two in the same
    /// layer the earlier.
    pub(crate) fn marked(&self, tracks: &[Track<'_>]) -> usize {
        let [a, b] = self.lines;
        match tracks[a].order.cmp(&tracks[b].order) {
            Ordering::Less => b,
            Ordering::Greater => a,
            Ordering::Equal => a.min(b),
        }
    }
}

/// The lines of the arcs of `net` and of those of its links that are `shown`.
pub(crate) fn tracks<'a>(net: &Net, paths: &'a [ArcPath], shown: &[&'a Line]) -> Vec<Track<'a>> {
    (net.arcs.iter().zip(paths))
        .map(|(arc, path)| Track {
            id: arc.into(),
            points: &path.points,
            order: arc.order,
        })
        .chain(shown.iter().map(|l| Track {
            id: LineId::Link(l.reference),
            points: &l.points,
            order: 0,
        }))
        .collect()
}

/// The crossings of `tracks`, the lines of `net`: each with the style and the size chosen for it,
/// or with the `usual` ones.
pub(crate) fn styled_crossings(
    net: &Net,
    tracks: &[Track<'_>],
    usual: UsualCrossings,
) -> Vec<Crossing> {
    let mut found = crossings(tracks, usual.arcs.0);
    for c in &mut found {
        let (style, size) = usual_crossing(net, c.ids, c.nth, usual);
        c.style = net.crossing(c.ids, c.nth).unwrap_or(style);
        c.size = (net.crossing_size(c.ids, c.nth).unwrap_or(size))
            .clamp(*MARK_SIZES.start(), *MARK_SIZES.end());
    }
    found
}

/// The style and the size a crossing has if nothing is chosen for it: those its template gives
/// it, or else the `usual` ones.
pub(crate) fn usual_crossing(
    net: &Net,
    ids: [LineId; 2],
    nth: u32,
    usual: UsualCrossings,
) -> (CrossingStyle, f32) {
    let look = crate::templates::crossing_look(net, ids, nth);
    let (style, size) = usual.of(ids);
    (
        look.and_then(|l| l.style).unwrap_or(style),
        look.and_then(|l| l.size).unwrap_or(size),
    )
}

/// The crossings of the lines of `net` in the view shown, with those of the links that are
/// `shown`.
pub(crate) fn crossings_of(
    net: &Net,
    shown: impl Fn(&Line) -> bool,
    usual: UsualCrossings,
) -> Vec<Crossing> {
    let paths = diagram::arc_paths(net);
    let links = drawing(net, &diagram::frames(net));
    let shown: Vec<&Line> = links.lines.iter().filter(|l| shown(l)).collect();
    styled_crossings(net, &tracks(net, &paths, &shown), usual)
}

/// The ways `points` go from `at`, which is on piece `index` of the line: back and forth, along
/// the next piece where the line bends there. `None` at an end of the line.
fn ways(points: &[Pos2], index: usize, at: Pos2) -> Option<[Vec2; 2]> {
    let near = |p: Pos2| p.distance(at) <= SAME_POINT;
    let back = points[..=index].iter().rev().find(|&&p| !near(p))?;
    let forth = points[index + 1..].iter().find(|&&p| !near(p))?;
    Some([(*back - at).normalized(), (*forth - at).normalized()])
}

/// Whether two lines that go these ways from a point pass through each other there. They do not
/// where they only touch, nor where one joins the other to go along with it.
fn pass_through(a: [Vec2; 2], b: [Vec2; 2]) -> bool {
    let along = |v: Vec2, w: Vec2| v.dot(w) > 0.9999;
    if a.iter().any(|&v| b.iter().any(|&w| along(v, w))) {
        return false;
    }
    // Of the two ways of `b` one is within the turn from the one way of `a` to the other.
    let turn = |v: Vec2| (v.angle() - a[0].angle()).rem_euclid(std::f32::consts::TAU);
    let within = |v: Vec2| turn(v) < turn(a[1]);
    within(b[0]) != within(b[1])
}

/// All the crossings of `tracks`, each drawn as `style` says.
pub(crate) fn crossings(tracks: &[Track<'_>], style: CrossingStyle) -> Vec<Crossing> {
    struct Piece {
        line: usize,
        /// Its index in the line.
        index: usize,
        a: Pos2,
        b: Pos2,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (line, track) in tracks.iter().enumerate() {
        for (index, w) in track.points.windows(2).enumerate() {
            pieces.push(Piece {
                line,
                index,
                a: w[0],
                b: w[1],
            });
        }
    }
    if pieces.len() > MOST_PIECES {
        return Vec::new();
    }
    // By their left ends: only pieces overlapping from left to right are compared.
    pieces.sort_by(|p, q| p.a.x.min(p.b.x).total_cmp(&q.a.x.min(q.b.x)));
    let mut found: Vec<(Crossing, f32)> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let right = p.a.x.max(p.b.x);
        for q in &pieces[i + 1..] {
            if q.a.x.min(q.b.x) > right {
                break;
            }
            if p.line == q.line {
                continue;
            }
            let Some(at) = geometry::crossing(p.a, p.b, q.a, q.b) else {
                continue;
            };
            let ways = |s: &Piece| ways(tracks[s.line].points, s.index, at);
            if !matches!((ways(p), ways(q)), (Some(p), Some(q)) if pass_through(p, q)) {
                continue;
            }
            let key = |s: &Piece| (tracks[s.line].id, s.line);
            let (p, q) = if key(p) <= key(q) { (p, q) } else { (q, p) };
            let before = &tracks[p.line].points[..=p.index];
            let along: f32 = (before.windows(2)).map(|w| w[0].distance(w[1])).sum();
            let crossing = Crossing {
                at,
                lines: [p.line, q.line],
                pieces: [p.index, q.index],
                ids: [tracks[p.line].id, tracks[q.line].id],
                nth: 0,
                axis: ((p.b - p.a).normalized() + (q.b - q.a).normalized()).normalized(),
                style,
                size: MARK_SIZE,
            };
            found.push((crossing, along + at.distance(p.a)));
        }
    }
    found.sort_by(|(a, x), (b, y)| {
        (a.ids.cmp(&b.ids))
            .then(x.total_cmp(y))
            .then(a.lines.cmp(&b.lines))
    });
    let mut found: Vec<Crossing> = found.into_iter().map(|(c, _)| c).collect();
    // At a bend both of its pieces may cross the other line.
    found.dedup_by(|b, a| a.lines == b.lines && a.at.distance(b.at) <= SAME_POINT);
    for i in 1..found.len() {
        if found[i].ids == found[i - 1].ids {
            found[i].nth = found[i - 1].nth + 1;
        }
    }
    found
}

/// `tracks` with small arcs over those of their crossings that are drawn so. The line of the
/// higher layer rises over the other; in one layer the flatter does, or the later one where they
/// are alike.
pub(crate) fn hopping(tracks: &[Track<'_>], crossings: &[Crossing]) -> Vec<Hopped> {
    let mut hops: HashMap<(usize, usize), Vec<f32>> = HashMap::new();
    for crossing in crossings {
        if crossing.style != CrossingStyle::Hops {
            continue;
        }
        let ends = |k: usize| {
            let (line, index) = (crossing.lines[k], crossing.pieces[k]);
            let points = tracks[line].points;
            (line, index, points[index], points[index + 1])
        };
        let steep = |k: usize| {
            let (_, _, a, b) = ends(k);
            ((b.y - a.y) / (b - a).length()).abs()
        };
        let layer = |k: usize| tracks[crossing.lines[k]].order;
        let first_rises = if layer(0) != layer(1) {
            layer(0) > layer(1)
        } else if (steep(0) - steep(1)).abs() < 0.05 {
            crossing.lines[0] > crossing.lines[1]
        } else {
            steep(0) < steep(1)
        };
        // The other one, where the first has no room for it.
        for k in if first_rises { [0, 1] } else { [1, 0] } {
            let (line, index, a, b) = ends(k);
            let last = index + 2 == tracks[line].points.len();
            let before = if index == 0 { HOP_END } else { HOP };
            let after = if last { HOP_END } else { HOP };
            let at = crossing.at;
            if at.distance(a) >= before && at.distance(b) >= after {
                (hops.entry((line, index)).or_default()).push(at.distance(a));
                break;
            }
        }
    }
    tracks
        .iter()
        .enumerate()
        .map(|(line, track)| {
            let mut out = Hopped::default();
            for (index, &p) in track.points.iter().enumerate() {
                out.points.push(p);
                let (Some(&next), Some(at)) =
                    (track.points.get(index + 1), hops.get_mut(&(line, index)))
                else {
                    continue;
                };
                hop_over(&mut out, p, next, at);
            }
            out
        })
        .collect()
}

/// Adds to `out` the arcs of the piece `a`–`b` over the points at distances `at` from `a`. Arcs
/// that would touch become one.
fn hop_over(out: &mut Hopped, a: Pos2, b: Pos2, at: &mut [f32]) {
    const STEPS: u8 = 12;
    at.sort_by(f32::total_cmp);
    let dir = (b - a).normalized();
    // Up, or to the right for a standing line.
    let mut up = dir.rot90();
    if up.y > 0.01 || (up.y.abs() <= 0.01 && up.x < 0.0) {
        up = -up;
    }
    let mut spans: Vec<(f32, f32)> = Vec::new();
    for &d in at.iter() {
        match spans.last_mut() {
            Some(last) if d - HOP < last.1 + 1.0 => last.1 = d + HOP,
            _ => spans.push((d - HOP, d + HOP)),
        }
    }
    for (from, to) in spans {
        let first = out.points.len();
        let (middle, half) = (f32::midpoint(from, to), (to - from) / 2.0);
        for k in 0..=STEPS {
            let angle = std::f32::consts::PI * f32::from(k) / f32::from(STEPS);
            out.points
                .push(a + dir * (middle - half * angle.cos()) + up * (HOP * angle.sin()));
        }
        out.arcs.push(first..out.points.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{add_place, add_reference, make_object};

    /// A place of the first object used by three others, all folded: (net, the place, its
    /// references).
    fn star() -> (Net, PlaceId, Vec<PlaceId>) {
        let mut net = Net::new("star");
        let shared = add_place(&mut net, Pos2::ZERO);
        make_object(&mut net, &[shared]);
        let Node::Place(shared) = shared else {
            unreachable!()
        };
        let mut references = Vec::new();
        for (x, y) in [(400.0, 0.0), (-400.0, 0.0), (0.0, 400.0)] {
            let seed = add_place(&mut net, Pos2::new(x, y));
            let o = make_object(&mut net, &[seed]);
            let r = add_reference(&mut net, shared, Some(o));
            Node::Place(r).set_position(&mut net, Pos2::new(x, y));
            references.push(r);
        }
        crate::views::show(&mut net, View::Folded);
        (net, shared, references)
    }

    fn draw(net: &Net) -> Drawing {
        drawing(net, &diagram::frames(net))
    }

    #[test]
    fn a_place_has_a_port_on_every_side_its_lines_leave_on() {
        let (net, shared, _) = star();
        let ports = draw(&net).ports;
        let sides: Vec<Vec2> = (ports.iter())
            .filter(|p| p.place == shared)
            .map(|p| p.outward)
            .collect();
        assert_eq!(sides.len(), 3);
        for side in [Vec2::X, -Vec2::X, Vec2::Y] {
            assert!(sides.contains(&side), "{sides:?}");
        }
    }

    #[test]
    fn ports_face_each_other_where_the_boxes_let_them() {
        let (mut net, shared, r) = star();
        // The box on the right a little lower, that below a little to the side.
        for (p, by) in [(r[0], Vec2::new(0.0, 20.0)), (r[2], Vec2::new(40.0, 0.0))] {
            let o = Node::Place(p).object(&net).unwrap();
            for n in diagram::nodes_within(&net, o) {
                let at = n.position(&net) + by;
                n.set_position(&mut net, at);
            }
        }
        let ends = |net: &Net, r: PlaceId| {
            let line = draw(net).line(r).unwrap().points.clone();
            (line[0], line[1])
        };
        let (a, b) = ends(&net, r[0]);
        assert!((a.y - b.y).abs() < 0.1, "{a:?} {b:?}");
        let (a, b) = ends(&net, r[1]);
        assert!((a.y - b.y).abs() < 0.1, "{a:?} {b:?}");
        let (a, b) = ends(&net, r[2]);
        assert!((a.x - b.x).abs() < 0.1, "{a:?} {b:?}");
        // One end put by hand: the other faces it.
        let frames = diagram::frames(&net);
        let rect = frames[0].rect;
        let low = Pos2::new(rect.max.x, rect.center().y + 10.0);
        drag(&mut net, &frames, r[0], Handle::To, low);
        let (a, b) = ends(&net, r[0]);
        assert!((a.y - b.y).abs() < 0.1 && (b.y - low.y).abs() < 0.1);
        // Far below, no line across can be straight: the ports are in the middle.
        let o = Node::Place(r[1]).object(&net).unwrap();
        for n in diagram::nodes_within(&net, o) {
            let at = n.position(&net) + Vec2::new(-200.0, 200.0);
            n.set_position(&mut net, at);
        }
        let frames = diagram::frames(&net);
        let port = |p: PlaceId| {
            let ports = drawing(&net, &frames).ports;
            ports.into_iter().find(|q| q.place == p).unwrap()
        };
        let rect = frames.iter().find(|f| f.object == o).unwrap().rect;
        assert_eq!(port(r[1]).at, Pos2::new(rect.max.x, rect.center().y));
        assert_eq!(net.resolve(r[1]), shared);
    }

    #[test]
    fn ports_keep_their_order_and_distance() {
        let at = in_order(&[(50.0, 1.0), (40.0, 1.0), (90.0, 1.0)], 20.0, 0.0, 100.0);
        assert_eq!(at, [35.0, 55.0, 90.0]);
        assert_eq!(
            in_order(&[(5.0, 1.0), (300.0, 9.0)], 20.0, 10.0, 100.0),
            [10.0, 100.0]
        );
        assert!(in_order(&[], 20.0, 0.0, 1.0).is_empty());
    }

    #[test]
    fn the_names_of_ports_have_room_in_the_box_beside_its_own() {
        let (mut net, shared, _) = star();
        net.places[shared.0 as usize].name = "A rather long name".into();
        let frames = diagram::frames(&net);
        let ports = drawing(&net, &frames).ports;
        for frame in &frames {
            let labels = labels_of(&ports, frame.object);
            let half = name_width(&net, frame.object) / 2.0;
            let name = name_center(&net, frame.object, frame.rect, &ports);
            assert!(frame.rect.min.x + labels.left <= name.x - half + 0.01);
            assert!(name.x + half <= frame.rect.max.x - labels.right + 0.01);
        }
        // Two of them, on the left and on the right: wider than a box without ports.
        assert!(frames[0].rect.width() > COLLAPSED_SIZE.x);
    }

    #[test]
    fn the_line_goes_to_the_place_chosen_and_never_in_a_ring() {
        let (mut net, shared, r) = star();
        assert_eq!(net.draw_link(r[0], r[1]), Some(r[0]));
        assert_eq!(net.link_end(r[0]), Some(r[1]));
        // One place still, with the same tokens.
        assert_eq!(net.resolve(r[0]), shared);
        // Joined by a line already.
        assert_eq!(net.draw_link(r[1], r[0]), None);
        // The line of r1 may not go to r0, whose line leads to it: r2's does, then r1's.
        assert_eq!(net.draw_link(r[2], r[0]), Some(r[2]));
        assert_eq!(net.draw_link(r[1], r[2]), Some(r[2]));
        assert_eq!(net.link_end(r[2]), Some(r[1]));
        for &p in &r {
            let mut at = p;
            for _ in 0..4 {
                at = net.link_end(at).unwrap_or(at);
            }
            assert_eq!(at, shared);
        }
        // Without the place its line went to, it goes to the place itself.
        net.remove_places(&[r[1]]);
        assert_eq!(net.link_end(r[0]), Some(shared));
    }

    #[test]
    fn an_end_dragged_along_the_box_becomes_a_port_of_its_own() {
        let (mut net, shared, r) = star();
        // Both on the left: one port.
        net.draw_link(r[1], shared);
        let frames = diagram::frames(&net);
        let before = draw(&net).ports.len();
        let rect = frames[0].rect;
        let top = Pos2::new(rect.center().x + 42.0, rect.min.y - 5.0);
        drag(&mut net, &frames, r[0], Handle::To, top);
        let drawing = draw(&net);
        assert_eq!(drawing.ports.len(), before);
        let end = drawing.ports.iter().find(|p| p.outward == -Vec2::Y);
        assert_eq!(
            end.map(|p| (p.place, p.at)),
            Some((shared, Pos2::new(rect.center().x + 40.0, rect.min.y)))
        );
        assert_eq!(drawing.ends_at_port(top, 6.0), vec![(r[0], Handle::To)]);
    }

    #[test]
    fn a_line_bends_where_dragged_and_straightens_when_flat() {
        let (mut net, _, r) = star();
        let drawing = draw(&net);
        let straight = drawing.line(r[0]).unwrap().points.clone();
        let handle = drawing.bend(&mut net, r[0], Pos2::new(200.0, 0.0));
        assert_eq!(handle, Some(Handle::Bend(0)));
        let frames = diagram::frames(&net);
        drag(
            &mut net,
            &frames,
            r[0],
            Handle::Bend(0),
            Pos2::new(200.0, 90.0),
        );
        let line = |net: &Net| draw(net).line(r[0]).unwrap().points.clone();
        assert_eq!(line(&net)[1], Pos2::new(200.0, 90.0));
        tidy_bend(&mut net, &frames, r[0], 0);
        assert_eq!(line(&net).len(), 3);
        // Another view has a way of its own.
        crate::views::show(&mut net, View::Objects);
        assert_eq!(line(&net).len(), 2);
        crate::views::show(&mut net, View::Folded);
        let middle = straight[0].lerp(straight[1], 0.5);
        drag(&mut net, &frames, r[0], Handle::Bend(0), middle);
        tidy_bend(&mut net, &frames, r[0], 0);
        assert_eq!(line(&net).len(), 2);
    }

    /// `lines` in one layer.
    fn in_a_layer<'a>(lines: &[&'a [Pos2]]) -> Vec<Track<'a>> {
        (lines.iter().enumerate())
            .map(|(i, &points)| Track {
                id: LineId::Link(diagram::place_id(i)),
                points,
                order: 0,
            })
            .collect()
    }

    #[test]
    fn crossings_are_found_along_the_first_line() {
        let zigzag = [(0.0, 0.0), (100.0, 100.0), (200.0, 0.0)].map(|(x, y)| Pos2::new(x, y));
        let flat = [Pos2::new(200.0, 50.0), Pos2::new(0.0, 50.0)];
        let mut tracks = in_a_layer(&[&zigzag, &flat]);
        let found = crossings(&tracks, CrossingStyle::Circles);
        let at: Vec<_> = found.iter().map(|c| (c.at.x, c.nth)).collect();
        assert_eq!(at, [(50.0, 0), (150.0, 1)]);
        assert!(found.iter().all(|c| c.style == CrossingStyle::Circles));
        // A mark is of the earlier line, or of the one in the higher layer.
        assert_eq!(found[0].marked(&tracks), 0);
        tracks[1].order = 1;
        assert_eq!(found[0].marked(&tracks), 1);
        // Nothing rises where the crossings are marked.
        assert!(hopping(&tracks, &found).iter().all(|l| l.arcs.is_empty()));
    }

    #[test]
    fn lines_that_join_or_touch_do_not_cross() {
        let line = |points: &[(f32, f32)]| -> Vec<Pos2> {
            points.iter().map(|&(x, y)| Pos2::new(x, y)).collect()
        };
        let count = |a: &[(f32, f32)], b: &[(f32, f32)]| {
            let (a, b) = (line(a), line(b));
            crossings(&in_a_layer(&[&a, &b]), CrossingStyle::Dots).len()
        };
        // From three sides into one trunk.
        let left = [(-100.0, 0.0), (0.0, 0.0), (0.0, 50.0), (10.0, 90.0)];
        let right = [(100.0, 0.0), (0.0, 0.0), (0.0, 50.0), (10.0, 90.0)];
        let above = [(-10.0, -90.0), (0.0, 0.0), (0.0, 50.0), (10.0, 90.0)];
        let straight = [(0.0, -90.0), (0.0, 50.0), (10.0, 90.0)];
        for (a, b) in [
            (&left[..], &right[..]),
            (&left, &above),
            (&above, &right),
            (&straight, &left),
            (&right, &straight),
        ] {
            assert_eq!(count(a, b), 0, "{a:?} {b:?}");
        }
        // Two corners at one point, back to back.
        let below = [(-100.0, 80.0), (0.0, 0.0), (100.0, 80.0)];
        let over = [(-100.0, -80.0), (0.0, 0.0), (100.0, -80.0)];
        assert_eq!(count(&below, &over), 0);
        // Through each other, at a bend of one or of both: once.
        let level = [(-100.0, 0.0), (100.0, 0.0)];
        let bent = [(-20.0, -90.0), (0.0, 0.0), (10.0, 90.0)];
        let across = [(-100.0, 10.0), (0.0, 0.0), (100.0, 10.0)];
        for (a, b) in [(&level[..], &bent[..]), (&across, &bent), (&bent, &level)] {
            assert_eq!(count(a, b), 1, "{a:?} {b:?}");
        }
    }

    #[test]
    fn the_flatter_of_two_crossing_lines_rises_over_the_other() {
        let hops = |tracks: &[Track<'_>]| hopping(tracks, &crossings(tracks, CrossingStyle::Hops));
        let with_hops = |lines: &[&[Pos2]]| hops(&in_a_layer(lines));
        let flat = [Pos2::new(0.0, 0.0), Pos2::new(100.0, 0.0)];
        let steep = [Pos2::new(50.0, -50.0), Pos2::new(50.0, 50.0)];
        let out = with_hops(&[&steep, &flat]);
        assert_eq!(out[0].points, steep);
        assert_eq!(out[1].arcs.len(), 1);
        let top = (out[1].points.iter()).fold(0.0_f32, |y, p| y.min(p.y));
        assert!((top + HOP).abs() < 0.01, "{top}");
        assert_eq!(out[1].points.last(), Some(&flat[1]));
        // Two lines close together: one arc over both.
        let near = [Pos2::new(56.0, -50.0), Pos2::new(56.0, 50.0)];
        assert_eq!(with_hops(&[&steep, &near, &flat])[2].arcs.len(), 1);
        // Lines meeting at an end do not cross.
        let from_end = [Pos2::new(100.0, 0.0), Pos2::new(50.0, 80.0)];
        let out = with_hops(&[&flat, &from_end]);
        assert!(out.iter().all(|l| l.arcs.is_empty()));
        // The steep one, put over the other.
        let mut layers = in_a_layer(&[&steep, &flat]);
        layers[0].order = 1;
        let out = hops(&layers);
        assert_eq!((out[0].arcs.len(), out[1].arcs.len()), (1, 0));
    }

    #[test]
    fn a_stretched_box_keeps_its_corner_on_either_side_of_zero() {
        for k in -8_i16..8 {
            let mut net = Net::new("corner");
            let at = 10.0 * f32::from(k);
            let t = diagram::add_transition(&mut net, Pos2::new(at, at));
            let o = diagram::make_object(&mut net, &[t]);
            net.objects[o.0 as usize].collapsed = true;
            net.view = View::Folded;
            let area = |net: &Net| diagram::frames(net)[0].rect;
            let before = area(&net);
            let size = Vec2::new(300.0, 160.0);
            resize(&mut net, o, [1, 1], before.min + size);
            assert_eq!(area(&net), Rect::from_min_size(before.min, size), "{at}");
            reset_size(&mut net, o);
            assert_eq!(area(&net), before, "{at}");
        }
    }
}
