//! Tests of [`super`].

use super::crossings::{HOP, Track, crossings, hopping};
use super::editing::{drag, reset_size, resize, tidy_bend};
use super::labels::{labels_of, name_center, name_width};
use super::ports::in_order;
use super::{Drawing, Handle, drawing};
use crate::diagram;
use crate::diagram::{COLLAPSED_SIZE, Node, add_place, add_reference, make_object};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{CrossingStyle, LineId, Net, PlaceId, View};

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

#[test]
fn a_port_dragged_leaves_the_others_where_they_are() {
    // Three links between two boxes.
    let mut net = Net::new("pair");
    let places: Vec<Node> = [0.0, 60.0, 120.0]
        .map(|y| add_place(&mut net, Pos2::new(0.0, y)))
        .to_vec();
    make_object(&mut net, &places);
    let seed = add_place(&mut net, Pos2::new(400.0, 60.0));
    let user = make_object(&mut net, &[seed]);
    let references: Vec<PlaceId> = (places.iter())
        .map(|&p| {
            let Node::Place(of) = p else { unreachable!() };
            let r = add_reference(&mut net, of, Some(user));
            let at = p.position(&net) + Vec2::new(400.0, 0.0);
            Node::Place(r).set_position(&mut net, at);
            r
        })
        .collect();
    crate::views::show(&mut net, View::Folded);
    let lines = |net: &Net| -> Vec<Vec<Pos2>> {
        let drawn = draw(net);
        let of = |&r: &PlaceId| drawn.line(r).unwrap().points.clone();
        references.iter().map(of).collect()
    };
    let before = lines(&net);
    let (start, frames) = (before[0][1], diagram::frames(&net));
    let rect = frames.iter().find(|f| f.object != user).unwrap().rect;
    // Along the side, over the ports of the others, and to the top of the box.
    let along = (-4_i8..=8).map(|k| start + Vec2::new(0.0, 10.0 * f32::from(k)));
    for p in along.chain([rect.center_top()]) {
        drag(&mut net, &frames, references[0], Handle::To, p);
        let now = lines(&net);
        assert_eq!(now[1..], before[1..], "at {p:?}");
        assert!(now[0][0].distance(before[0][0]) < 6.0, "{now:?}");
        // Never on another port.
        let ports = draw(&net).ports;
        let near = |a: &super::Port| ports.iter().filter(|b| a.at.distance(b.at) < 5.0).count();
        assert!(ports.iter().all(|a| near(a) == 1), "at {p:?}");
    }
    // Left to the program again, it goes back.
    net.places[references[0].0 as usize].line.folded = petri_core::Route::default();
    assert_eq!(lines(&net), before);
}
