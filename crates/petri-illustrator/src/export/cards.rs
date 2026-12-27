//! The previews in the export window.

use super::{Anchor, Text};
use eframe::egui;
use eframe::egui::{Color32, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

/// The scheme of the objects, as in the coursework: a card per object (a small picture of its
/// net, its name, its template, and its ports: the places it shares), in columns as the objects
/// stand on the net, and right-angled lines between the ports of a shared place. Returns the
/// texts, which the painter does not hold.
pub(crate) fn draw_cards(painter: &egui::Painter, net: &petri_core::Net) -> Vec<Text> {
    use std::collections::BTreeMap;

    use petri_core::PlaceId;

    use crate::diagram::{self, Node};

    const HEAD: f32 = 58.0;
    const ROW: f32 = 17.0;
    const PAD: f32 = 10.0;
    const GAP_X: f32 = 190.0;
    const GAP_Y: f32 = 40.0;
    const SOCKET: f32 = 4.5;
    let ink = Color32::BLACK;
    let mut texts = Vec::new();

    let frames = diagram::frames(net);
    let objects: Vec<u32> = frames.iter().map(|f| f.object.0).collect();
    if objects.is_empty() {
        return texts;
    }
    let frame = |o: u32| frames.iter().find(|f| f.object.0 == o).map(|f| f.rect);
    let name = |p: PlaceId| net.place_name(p).to_owned();

    // Links: (object, port name) – (object, port name), one per reference place.
    let mut pairs: Vec<((u32, String), (u32, String))> = Vec::new();
    let mut ports: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for (i, place) in net.places.iter().enumerate() {
        let (Some(target), Some(owner)) = (place.reference, place.object) else {
            continue;
        };
        let Some(other) = Node::Place(target).object(net) else {
            continue;
        };
        if other == owner {
            continue;
        }
        let reference = diagram::place_id(i);
        // References of one object to places of the same name: by the place's object.
        let clash = net.places.iter().enumerate().any(|(j, q)| {
            j != i
                && q.object == Some(owner)
                && q.reference
                    .is_some_and(|t| t != target && name(t) == name(target))
        });
        let mine = (
            owner.0,
            if clash {
                net.qualified_place_name(target)
            } else {
                name(reference)
            },
        );
        let theirs = (other.0, name(target));
        for (o, n) in [&mine, &theirs] {
            let list = ports.entry(*o).or_default();
            if !list.contains(n) {
                list.push(n.clone());
            }
        }
        pairs.push((mine, theirs));
    }
    for list in ports.values_mut() {
        list.sort();
    }

    // Columns by the centres of the frames, top to bottom.
    let mut order = objects.clone();
    order.sort_by(|a, b| {
        let x = |o: u32| frame(o).map_or(0.0, |r| r.center().x);
        x(*a).total_cmp(&x(*b))
    });
    let mut columns: Vec<(f32, Vec<u32>)> = Vec::new();
    for o in order {
        let cx = frame(o).map_or(0.0, |r| r.center().x);
        match columns.last_mut() {
            Some((x, items)) if (cx - *x).abs() < 120.0 => items.push(o),
            _ => columns.push((cx, vec![o])),
        }
    }
    for (_, items) in &mut columns {
        items.sort_by(|a, b| {
            let y = |o: u32| frame(o).map_or(0.0, |r| r.center().y);
            y(*a).total_cmp(&y(*b))
        });
    }
    let width_of = |o: u32| {
        let object = &net.objects[o as usize];
        let mut w = Text::new(Pos2::ZERO, object.label(), 11.0, Anchor::Middle).width() + 40.0;
        for p in ports.get(&o).into_iter().flatten() {
            w = w.max(Text::new(Pos2::ZERO, p, 10.0, Anchor::Start).width() + 30.0);
        }
        w.max(150.0)
    };
    let mut cards: BTreeMap<u32, Rect> = BTreeMap::new();
    let mut column_of: BTreeMap<u32, usize> = BTreeMap::new();
    let mut x = 0.0;
    for (c, (_, items)) in columns.iter().enumerate() {
        let w = items.iter().map(|&o| width_of(o)).fold(0.0, f32::max);
        let heights: Vec<f32> = items
            .iter()
            .map(|o| HEAD + ROW * ports.get(o).map_or(0, Vec::len) as f32 + PAD)
            .collect();
        let total = heights.iter().sum::<f32>() + GAP_Y * (items.len() as f32 - 1.0);
        let mut y = -total / 2.0;
        for (&o, h) in items.iter().zip(heights) {
            cards.insert(o, Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)));
            column_of.insert(o, c);
            y += h + GAP_Y;
        }
        x += w + GAP_X;
    }
    let last_x = cards.values().map(|r| r.min.x).fold(f32::MIN, f32::max);

    // Which side of its card each linked port is on.
    let mut side: BTreeMap<(u32, String), bool> = BTreeMap::new(); // true: right
    for ((a, na), (b, nb)) in &pairs {
        let (ra, rb) = (cards[a], cards[b]);
        if ra.min.x == rb.min.x {
            let right = ra.min.x != last_x;
            side.insert((*a, na.clone()), right);
            side.insert((*b, nb.clone()), right);
        } else {
            let left_to_right = ra.min.x < rb.min.x;
            side.insert((*a, na.clone()), left_to_right);
            side.insert((*b, nb.clone()), !left_to_right);
        }
    }
    let port_y = |ports: &BTreeMap<u32, Vec<String>>, o: u32, p: &str| {
        let k = ports[&o].iter().position(|n| n == p).unwrap_or(0);
        cards[&o].min.y + HEAD + ROW * k as f32 + ROW / 2.0
    };
    // Ports in order: left side, right side, unlinked; on a side by the height of the partner.
    let mut partners: BTreeMap<(u32, String), Vec<(u32, String)>> = BTreeMap::new();
    for (a, b) in &pairs {
        partners.entry(a.clone()).or_default().push(b.clone());
        partners.entry(b.clone()).or_default().push(a.clone());
    }
    for _ in 0..3 {
        let snapshot = ports.clone();
        for (&o, list) in &mut ports {
            list.sort_by(|p, q| {
                let key = |n: &String| {
                    let s = match side.get(&(o, n.clone())) {
                        Some(false) => 0,
                        Some(true) => 1,
                        None => 2,
                    };
                    let ys: Vec<f32> = partners
                        .get(&(o, n.clone()))
                        .into_iter()
                        .flatten()
                        .map(|(j, m)| port_y(&snapshot, *j, m))
                        .collect();
                    let y = if ys.is_empty() {
                        0.0
                    } else {
                        ys.iter().sum::<f32>() / ys.len() as f32
                    };
                    (s, y)
                };
                let (a, b) = (key(p), key(q));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(p.cmp(q))
            });
        }
    }

    // The cards.
    for (&o, &rect) in &cards {
        let object = &net.objects[o as usize];
        for behind in crate::diagram::stacked(rect, object.count) {
            painter.rect(
                behind,
                9.0,
                Color32::WHITE,
                Stroke::new(1.0, ink),
                StrokeKind::Inside,
            );
        }
        painter.rect(
            rect,
            9.0,
            Color32::WHITE,
            Stroke::new(1.5, ink),
            StrokeKind::Inside,
        );
        mini_net(
            painter,
            net,
            o,
            &ports,
            Rect::from_min_max(
                rect.min + Vec2::new(30.0, 6.0),
                Pos2::new(rect.max.x - 30.0, rect.min.y + 25.0),
            ),
        );
        let mut title = Text::new(
            Pos2::new(rect.center().x, rect.min.y + 41.0),
            object.label(),
            11.0,
            Anchor::Middle,
        );
        title.bold = true;
        texts.push(title);
        if let Some(t) = &object.template
            && *t != object.name
        {
            let mut kind = Text::new(
                Pos2::new(rect.center().x, rect.min.y + 53.0),
                format!(": {t}"),
                9.5,
                Anchor::Middle,
            );
            kind.italic = true;
            kind.color = Color32::from_gray(0x44);
            texts.push(kind);
        }
        for p in ports.get(&o).into_iter().flatten() {
            let y = port_y(&ports, o, p);
            let s = side.get(&(o, p.clone())).copied();
            let (anchor, x) = match s {
                Some(true) => (Anchor::End, rect.max.x - 12.0),
                Some(false) => (Anchor::Start, rect.min.x + 12.0),
                None => (Anchor::Middle, rect.center().x),
            };
            let mut text = Text::new(Pos2::new(x, y + 3.6), p, 10.0, anchor);
            if s.is_none() {
                text.color = Color32::from_gray(0x88);
            }
            texts.push(text);
            if let Some(right) = s {
                // A half disc on the edge of the card.
                let (edge, from) = if right {
                    (rect.max.x, -90.0_f32)
                } else {
                    (rect.min.x, 90.0)
                };
                let points: Vec<Pos2> = (0..=12)
                    .map(|k| {
                        let a = (from + 15.0 * k as f32).to_radians();
                        Pos2::new(edge + SOCKET * a.cos(), y - SOCKET * a.sin())
                    })
                    .collect();
                painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
            }
        }
    }

    // Right-angled lines. Every source port has a lane of its own in the gap after its column;
    // a line that skips columns runs past them at a height free of cards.
    struct Line {
        xa: f32,
        xb: f32,
        ya: f32,
        yb: f32,
        /// (gap, trunk, from y, to y)
        segments: Vec<(usize, String, f32, f32)>,
    }
    let mut lines = Vec::new();
    let mut loops: BTreeMap<(usize, String), bool> = BTreeMap::new();
    let mut used = Vec::new();
    for ((a, na), (b, nb)) in &pairs {
        let ((a, na), (b, nb)) = if cards[a].min.x > cards[b].min.x {
            ((*b, nb.clone()), (*a, na.clone()))
        } else {
            ((*a, na.clone()), (*b, nb.clone()))
        };
        let (ya, yb) = (port_y(&ports, a, &na), port_y(&ports, b, &nb));
        let trunk = format!("{a}:{na}");
        let (ca, cb) = (column_of[&a], column_of[&b]);
        if ca == cb {
            let right = ca + 1 < columns.len();
            let edge = if right {
                cards[&a].max.x
            } else {
                cards[&a].min.x
            };
            let gap = if right { ca } else { ca.saturating_sub(1) };
            loops.insert((gap, trunk.clone()), right);
            lines.push(Line {
                xa: edge,
                xb: edge,
                ya,
                yb,
                segments: vec![(gap, trunk, ya, yb)],
            });
            continue;
        }
        let mut segments = Vec::new();
        if cb == ca + 1 {
            segments.push((ca, trunk, ya, yb));
        } else {
            // A height clear of the cards in the columns between.
            let blocks: Vec<(f32, f32)> = (ca + 1..cb)
                .flat_map(|c| {
                    columns[c]
                        .1
                        .iter()
                        .map(|o| (cards[o].min.y - 10.0, cards[o].max.y + 10.0))
                })
                .collect();
            let top = blocks.iter().map(|b| b.0).fold(f32::MAX, f32::min) - 8.0;
            let bottom = blocks.iter().map(|b| b.1).fold(f32::MIN, f32::max) + 8.0;
            let mut candidates = vec![ya, yb, top, bottom];
            for (_, items) in &columns[ca + 1..cb] {
                let mut ys: Vec<(f32, f32)> = items
                    .iter()
                    .map(|o| (cards[o].min.y, cards[o].max.y))
                    .collect();
                ys.sort_by(|p, q| p.0.total_cmp(&q.0));
                candidates.extend(ys.windows(2).map(|w| (w[0].1 + w[1].0) / 2.0));
            }
            let clear = |y: f32| blocks.iter().all(|&(lo, hi)| !(lo < y && y < hi));
            let cost = |y: f32| {
                let moves = u8::from(y != ya) + u8::from(y != yb);
                (moves, (y - ya).abs() + (y - yb).abs())
            };
            let mut best = candidates
                .into_iter()
                .filter(|&y| clear(y))
                .min_by(|p, q| {
                    let (a, b) = (cost(*p), cost(*q));
                    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
                })
                .unwrap_or(top);
            let step = if best <= top { -8.0 } else { 8.0 };
            while used.iter().any(|u: &f32| (best - u).abs() < 6.0) && best != ya && best != yb {
                best += step;
            }
            used.push(best);
            if best != ya {
                segments.push((ca, trunk, ya, best));
            }
            if best != yb {
                segments.push((cb - 1, format!("in:{b}:{nb}:{a}"), best, yb));
            }
        }
        lines.push(Line {
            xa: cards[&a].max.x,
            xb: cards[&b].min.x,
            ya,
            yb,
            segments,
        });
    }
    // Lanes in each gap: lines going down take the left lanes, the lower the start the further
    // left; lines going up the reverse; loops of a column the lane nearest to it.
    let mut lanes: BTreeMap<(usize, String), f32> = BTreeMap::new();
    let gaps: std::collections::BTreeSet<usize> = lines
        .iter()
        .flat_map(|l| l.segments.iter().map(|s| s.0))
        .collect();
    let column_x: Vec<(f32, f32)> = columns
        .iter()
        .map(|(_, items)| (cards[&items[0]].min.x, cards[&items[0]].max.x))
        .collect();
    for gap in gaps {
        let mut trunks: BTreeMap<String, (f32, Vec<f32>)> = BTreeMap::new();
        for line in &lines {
            for (g, trunk, y0, y1) in &line.segments {
                if *g == gap {
                    trunks
                        .entry(trunk.clone())
                        .or_insert((*y0, Vec::new()))
                        .1
                        .push(*y1);
                }
            }
        }
        let key = |trunk: &String, (ya, ybs): &(f32, Vec<f32>)| -> (i32, f32) {
            if let Some(&right) = loops.get(&(gap, trunk.clone())) {
                return (if right { -1 } else { 2 }, *ya);
            }
            let down = ybs.iter().sum::<f32>() / ybs.len() as f32 >= *ya;
            if down { (0, -ya) } else { (1, *ya) }
        };
        let mut order: Vec<(&String, (i32, f32))> =
            trunks.iter().map(|(t, v)| (t, key(t, v))).collect();
        order.sort_by(|a, b| a.1.0.cmp(&b.1.0).then(a.1.1.total_cmp(&b.1.1)));
        let (from, to) = (
            column_x[gap].1,
            column_x
                .get(gap + 1)
                .map_or(column_x[gap].1 + GAP_X, |c| c.0),
        );
        let n = order.len() as f32;
        for (k, (trunk, _)) in order.into_iter().enumerate() {
            lanes.insert(
                (gap, trunk.clone()),
                from + (to - from) * (k as f32 + 1.0) / (n + 1.0),
            );
        }
    }
    for line in &lines {
        let mut points = vec![Pos2::new(line.xa, line.ya)];
        for (g, trunk, y0, y1) in &line.segments {
            let x = lanes[&(*g, trunk.clone())];
            points.push(Pos2::new(x, *y0));
            points.push(Pos2::new(x, *y1));
        }
        points.push(Pos2::new(line.xb, line.yb));
        painter.add(Shape::line(points, Stroke::new(1.4, ink)));
    }
    texts
}

/// A small grey picture of object `o`'s net inside `area`; its ports shaded.
fn mini_net(
    painter: &egui::Painter,
    net: &petri_core::Net,
    o: u32,
    ports: &std::collections::BTreeMap<u32, Vec<String>>,
    area: Rect,
) {
    use crate::diagram::{self, Node};

    let members = diagram::members(net, petri_core::ObjectId(o));
    let mut bounds = Rect::NOTHING;
    for n in &members {
        bounds.extend_with(n.position(net));
    }
    if !bounds.is_finite() {
        return;
    }
    let k = (area.width() / bounds.width().max(1.0)).min(area.height() / bounds.height().max(1.0));
    let origin = area.center() - bounds.size() * k / 2.0;
    let at = |n: Node| origin + (n.position(net) - bounds.min) * k;
    let grey = Color32::from_gray(0x8a);
    for arc in &net.arcs {
        let (p, t) = (Node::Place(arc.place), Node::Transition(arc.transition));
        if members.contains(&p) && members.contains(&t) {
            painter.line_segment([at(p), at(t)], Stroke::new(0.6, Color32::from_gray(0x9a)));
        }
    }
    let names = ports.get(&o);
    for &n in &members {
        match n {
            Node::Place(p) => {
                let port = names.is_some_and(|list| list.iter().any(|m| m == net.place_name(p)));
                let fill = if port {
                    Color32::from_gray(0xc8)
                } else {
                    Color32::WHITE
                };
                painter.circle(at(n), 2.6, fill, Stroke::new(0.6, grey));
            }
            Node::Transition(_) => {
                painter.rect_filled(
                    Rect::from_center_size(at(n), Vec2::new(2.0, 6.4)),
                    0.0,
                    grey,
                );
            }
        }
    }
}
