//! Tests of [`super`].

use super::View;
use crate::app::App;
use crate::diagram;
use crate::diagram::{Node, Selection, add_place, add_reference, make_object};
use eframe::egui;
use eframe::egui::{Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
use petri_core::{CrossingStyle, Net, PlaceId, Side, TransitionId, View as NetView};

/// A place shared by two other objects, folded: (the app, the references in them).
fn app() -> (App, PlaceId, PlaceId) {
    let mut net = Net::new("star");
    let shared = add_place(&mut net, Pos2::new(200.0, 100.0));
    make_object(&mut net, &[shared]);
    let Node::Place(shared) = shared else {
        unreachable!()
    };
    let mut references = Vec::new();
    for (x, y) in [(600.0, 100.0), (600.0, 400.0)] {
        let seed = add_place(&mut net, Pos2::new(x, y));
        let o = make_object(&mut net, &[seed]);
        let r = add_reference(&mut net, shared, Some(o));
        Node::Place(r).set_position(&mut net, Pos2::new(x, y));
        references.push(r);
    }
    crate::views::show(&mut net, NetView::Folded);
    let mut app = App::default();
    app.net = net;
    app.view = View {
        pan: Vec2::ZERO,
        zoom: 1.0,
    };
    (app, references[0], references[1])
}

fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.canvas(ui));
    output.textures_delta.clear();
}

/// Presses at `from`, moves by steps to `to` and lets go (points of the diagram).
fn drag(app: &mut App, from: Pos2, to: Pos2) {
    let ctx = egui::Context::default();
    frame(app, &ctx, Vec::new());
    // Where the canvas begins in the window.
    let shift = app
        .canvas_center
        .map_or(Vec2::ZERO, |c| Pos2::new(500.0, 350.0) - c);
    let button = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
        pos: pos + shift,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(app, &ctx, vec![egui::Event::PointerMoved(from + shift)]);
    frame(app, &ctx, vec![button(from, true)]);
    for k in 1..=4_u8 {
        let at = from.lerp(to, f32::from(k) / 4.0);
        frame(app, &ctx, vec![egui::Event::PointerMoved(at + shift)]);
    }
    frame(app, &ctx, vec![button(to, false)]);
    frame(app, &ctx, Vec::new());
}

fn press(app: &mut App, key: Key) {
    let event = |pressed| egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let ctx = egui::Context::default();
    frame(app, &ctx, Vec::new());
    frame(app, &ctx, vec![event(true), event(false)]);
}

fn line(app: &App, r: PlaceId) -> Vec<Pos2> {
    let frames = diagram::frames(&app.net);
    let drawing = crate::links::drawing(&app.net, &frames);
    drawing.line(r).unwrap().points.clone()
}

#[test]
fn the_mouse_bends_a_link_moves_its_port_and_takes_it_to_another_place() {
    let (mut app, a, b) = app();
    let points = line(&app, a);
    let middle = points[0].lerp(points[1], 0.5);
    drag(&mut app, middle, Pos2::new(middle.x, 40.0));
    assert_eq!(app.selection, [Selection::Link(a)]);
    assert_eq!(line(&app, a).len(), 3);
    assert_eq!(line(&app, a)[1].y, 40.0);

    // Its end, along the box: an output of its own under the box.
    let end = *line(&app, a).last().unwrap();
    let bottom = Pos2::new(180.0, 140.0);
    drag(&mut app, end, bottom);
    let route = &app.net.places[a.0 as usize].line.folded;
    assert_eq!(route.to.map(|s| s.side), Some(Side::Bottom));
    // Of `b`, the port stays where it was.
    assert!(app.net.places[b.0 as usize].line.is_empty());

    // Let go over the other reference's port: the line goes there.
    let end = *line(&app, a).last().unwrap();
    let port = line(&app, b)[0];
    drag(&mut app, end, port);
    assert_eq!(app.net.link_end(a), Some(b));
    assert_eq!(app.net.resolve(a), app.net.resolve(b));
    assert!(app.drag.is_none() && app.link_drag.is_empty());
}

/// The box of the selected object goes with the mouse: only the edge dragged moves, and a port
/// put somewhere stays there.
#[test]
fn the_mouse_stretches_a_folded_box() {
    let (mut app, a, _) = app();
    app.net.places[a.0 as usize].line.folded.to = Some(petri_core::PortSpot {
        side: Side::Bottom,
        along: 20.0,
    });
    let shared = petri_core::ObjectId(0);
    let rect = |app: &App| diagram::frames(&app.net)[0].rect;
    let least = rect(&app);
    let port = *line(&app, a).last().unwrap();
    let size = |app: &App| app.net.objects[0].folded_size;

    // Not selected, it moves.
    let right = Pos2::new(least.max.x, least.min.y + 10.0);
    drag(&mut app, right, right + Vec2::new(40.0, 0.0));
    assert_eq!(rect(&app), least.translate(Vec2::new(40.0, 0.0)));
    assert_eq!(size(&app), None);
    app.selection = vec![Selection::Object(shared)];
    let start = rect(&app);
    let port = port + Vec2::new(40.0, 0.0);

    // Each edge and corner, there and by an odd number of squares.
    for (from, by) in [
        (
            Pos2::new(start.max.x, start.min.y + 10.0),
            Vec2::new(100.0, 0.0),
        ),
        (
            Pos2::new(start.min.x, start.min.y + 10.0),
            Vec2::new(-60.0, 0.0),
        ),
    ] {
        let before = rect(&app);
        drag(&mut app, from, from + by);
        let after = rect(&app);
        let mut want = before;
        if by.x > 0.0 {
            want.max.x += by.x;
        } else {
            want.min.x += by.x;
        }
        assert_eq!(after, want);
        let at = *line(&app, a).last().unwrap();
        assert!((at.x - port.x).abs() < 3.0, "{at:?} {port:?}");
    }
    let before = rect(&app);
    drag(
        &mut app,
        before.left_top(),
        before.left_top() - Vec2::new(20.0, 40.0),
    );
    let after = rect(&app);
    assert_eq!(after.max, before.max);
    assert_eq!(after.min, before.min - Vec2::new(20.0, 40.0));

    // As far as it goes back: the size is the program's again, the other corner stays.
    drag(&mut app, after.left_top(), after.right_bottom());
    assert_eq!(rect(&app).size(), least.size());
    assert_eq!(rect(&app).max, after.max);
    assert_eq!(size(&app), None);
    assert!(app.drag.is_none());
}

#[test]
fn a_click_on_a_crossing_selects_it_for_a_style_of_its_own() {
    let mut app = App::default();
    app.crossings = CrossingStyle::Dots;
    for (y, z) in [(200.0, 400.0), (400.0, 200.0)] {
        let p = add_place(&mut app.net, Pos2::new(200.0, y));
        let t = diagram::add_transition(&mut app.net, Pos2::new(500.0, z));
        diagram::connect(&mut app.net, p, t, "standard");
    }
    app.view = View {
        pan: Vec2::ZERO,
        zoom: 1.0,
    };
    let at = app.crossings_shown()[0].at;
    // One arc selected first: the crossing takes its place.
    app.selection = vec![Selection::Arc(1)];
    drag(&mut app, at, at);
    let (lines, nth) = app.selected_crossing().unwrap();
    assert!(app.selection.is_empty());
    let style = |app: &App| app.crossings_shown()[0].style;
    assert_eq!(style(&app), CrossingStyle::Dots);
    app.net.set_crossing(lines, nth, Some(CrossingStyle::Plain));
    assert_eq!(style(&app), CrossingStyle::Plain);
    // In that view only.
    app.net.view = NetView::Net;
    assert_eq!(style(&app), CrossingStyle::Dots);
    app.net.view = NetView::Objects;

    // It goes along with a copy of its arcs, and stays theirs when others are deleted.
    let all = diagram::select_all(&app.net);
    let copy = diagram::extract(&app.net, &all);
    diagram::merge(&mut app.net, &copy, Vec2::new(0.0, 500.0));
    assert_eq!(app.net.crossings.len(), 2);
    let first = [
        Selection::Node(Node::Place(PlaceId(0))),
        Selection::Node(Node::Transition(TransitionId(0))),
    ];
    diagram::delete_all(&mut app.net, &first);
    assert_eq!(app.net.crossings.len(), 1);
    let left = app.crossings_shown();
    assert_eq!((left.len(), left[0].style), (1, CrossingStyle::Plain));
    press(&mut app, Key::Escape);
    assert_eq!(app.selected_crossing(), None);
    app.net.arcs.clear();
    app.net.tidy_crossings();
    assert!(app.net.crossings.is_empty());
}

#[test]
fn the_mouse_bends_an_arc_in_each_view_and_a_flat_bend_goes() {
    let mut net = Net::new("arc");
    let p = add_place(&mut net, Pos2::new(200.0, 200.0));
    let t = diagram::add_transition(&mut net, Pos2::new(500.0, 200.0));
    diagram::connect(&mut net, p, t, "standard");
    make_object(&mut net, &[p, t]);
    crate::views::show(&mut net, NetView::Net);
    let mut app = App::default();
    app.net = net;
    app.view = View {
        pan: Vec2::ZERO,
        zoom: 1.0,
    };
    drag(&mut app, Pos2::new(350.0, 200.0), Pos2::new(350.0, 100.0));
    assert_eq!(app.selection, [Selection::Arc(0)]);
    let bends = |app: &App| diagram::bends(&app.net, &app.net.arcs[0]);
    assert_eq!(bends(&app), [Pos2::new(350.0, 100.0)]);
    // The transition alone: the bend stays. With its place: it goes along.
    drag(&mut app, Pos2::new(500.0, 200.0), Pos2::new(500.0, 260.0));
    assert_eq!(bends(&app), [Pos2::new(350.0, 100.0)]);
    app.selection = vec![Selection::Node(p), Selection::Node(t)];
    drag(&mut app, Pos2::new(200.0, 200.0), Pos2::new(240.0, 200.0));
    assert_eq!(bends(&app), [Pos2::new(390.0, 100.0)]);
    // The views of the objects have bends of their own.
    crate::views::show(&mut app.net, NetView::Objects);
    assert!(bends(&app).is_empty());
    crate::views::show(&mut app.net, NetView::Net);
    // Dragged back onto the line, it goes.
    app.selection = vec![Selection::Arc(0)];
    drag(&mut app, Pos2::new(390.0, 100.0), Pos2::new(390.0, 230.0));
    assert!(bends(&app).is_empty(), "{:?}", bends(&app));
}

#[test]
fn a_bend_clicked_is_selected_and_the_key_takes_out_only_it() {
    let mut net = Net::new("arc");
    let p = add_place(&mut net, Pos2::new(200.0, 200.0));
    let t = diagram::add_transition(&mut net, Pos2::new(500.0, 200.0));
    diagram::connect(&mut net, p, t, "standard");
    let bends = [Pos2::new(300.0, 100.0), Pos2::new(400.0, 100.0)];
    diagram::set_bends(&mut net, 0, &bends);
    let mut app = App::default();
    app.net = net;
    app.view = View {
        pan: Vec2::ZERO,
        zoom: 1.0,
    };
    let arc = Selection::Arc(0);
    let click = |app: &mut App, at: Pos2| drag(app, at, at);
    // The first click selects the arc with the bend it is on.
    click(&mut app, bends[1]);
    assert_eq!(app.single(), Some(arc));
    assert_eq!(app.selected_bend(), Some((arc, 1)));
    assert_eq!(diagram::bends(&app.net, &app.net.arcs[0]), bends);
    // Elsewhere on the arc: the arc again. Escape: the same.
    click(&mut app, Pos2::new(350.0, 100.0));
    assert_eq!((app.single(), app.selected_bend()), (Some(arc), None));
    click(&mut app, bends[0]);
    press(&mut app, Key::Escape);
    assert_eq!((app.single(), app.selected_bend()), (Some(arc), None));

    click(&mut app, bends[0]);
    press(&mut app, Key::Delete);
    assert_eq!(diagram::bends(&app.net, &app.net.arcs[0]), [bends[1]]);
    assert_eq!((app.single(), app.selected_bend()), (Some(arc), None));
    // With no bend selected, the arc.
    press(&mut app, Key::Delete);
    assert!(app.net.arcs.is_empty());
}

#[test]
fn a_bend_of_a_link_is_selected_too() {
    let (mut app, a, _) = app();
    let points = line(&app, a);
    let middle = points[0].lerp(points[1], 0.5);
    let bend = Pos2::new(middle.x, 40.0);
    drag(&mut app, middle, bend);
    // Just dragged, it is the one selected.
    let link = Selection::Link(a);
    assert_eq!(app.selected_bend(), Some((link, 0)));
    press(&mut app, Key::Escape);
    assert_eq!((app.single(), app.selected_bend()), (Some(link), None));
    let at = line(&app, a)[1];
    drag(&mut app, at, at);
    assert_eq!(app.selected_bend(), Some((link, 0)));
    press(&mut app, Key::Delete);
    assert_eq!(line(&app, a).len(), 2);
    assert_eq!(app.single(), Some(link));
}

#[test]
fn a_shared_place_is_marked_only_where_objects_are_shown() {
    let (mut app, ..) = app();
    for (view, marked) in [
        (NetView::Objects, 1),
        (NetView::Net, 0),
        (NetView::Folded, 1),
    ] {
        crate::views::show(&mut app.net, view);
        assert_eq!(diagram::shared_places(&app.net).len(), marked, "{view:?}");
    }
}

/// An arc from a place on the left to a transition on the right, selected.
fn one_arc() -> App {
    let mut net = Net::new("bare");
    let p = add_place(&mut net, Pos2::new(200.0, 200.0));
    let t = diagram::add_transition(&mut net, Pos2::new(500.0, 200.0));
    diagram::connect(&mut net, p, t, "standard");
    let mut app = App::default();
    app.net = net;
    app.view = View {
        pan: Vec2::ZERO,
        zoom: 1.0,
    };
    app.selection = vec![Selection::Arc(0)];
    app
}

#[test]
fn an_end_of_the_selected_arc_goes_along_the_edge_of_its_node() {
    let mut app = one_arc();
    let line = |app: &App| diagram::arc_paths(&app.net)[0].points.clone();
    assert_eq!(
        line(&app),
        [Pos2::new(218.0, 200.0), Pos2::new(494.0, 200.0)]
    );
    // Let go beside the transition: the nearest point of its edge, by steps of 5.
    drag(&mut app, Pos2::new(494.0, 200.0), Pos2::new(480.0, 214.0));
    assert_eq!(line(&app)[1], Pos2::new(494.0, 215.0));
    assert_eq!(app.selection, [Selection::Arc(0)]);
    assert!(diagram::bends(&app.net, &app.net.arcs[0]).is_empty());
    // The top of the place; the other end stays.
    let start = line(&app)[0];
    drag(&mut app, start, Pos2::new(201.0, 150.0));
    assert!(line(&app)[0].distance(Pos2::new(200.0, 182.0)) < 0.01);
    assert_eq!(line(&app)[1], Pos2::new(494.0, 215.0));
    // The nodes take their ends along.
    let t = Node::Transition(TransitionId(0));
    t.set_position(&mut app.net, Pos2::new(500.0, 400.0));
    assert_eq!(line(&app)[1], Pos2::new(494.0, 415.0));
    // And back to the program.
    for target in [false, true] {
        diagram::set_end(&mut app.net, 0, target, None, false);
    }
    t.set_position(&mut app.net, Pos2::new(500.0, 200.0));
    assert_eq!(
        line(&app),
        [Pos2::new(218.0, 200.0), Pos2::new(494.0, 200.0)]
    );
}

#[test]
fn an_arc_not_selected_has_no_handles_at_its_ends() {
    let mut app = one_arc();
    app.selection.clear();
    drag(&mut app, Pos2::new(503.0, 200.0), Pos2::new(503.0, 260.0));
    assert!(app.net.arcs[0].bends.is_empty());
    assert_eq!(app.net.transitions[0].position, [500.0, 260.0]);
}

#[test]
fn the_arc_beside_one_moved_stays_where_it_was() {
    let mut app = one_arc();
    let (p, t) = (Node::Place(PlaceId(0)), Node::Transition(TransitionId(0)));
    diagram::connect(&mut app.net, t, p, "standard");
    let line = |app: &App, i: usize| diagram::arc_paths(&app.net)[i].points.clone();
    let (own, other) = (line(&app, 0), line(&app, 1));
    // An end of the first: neither the other arc nor its own other end moves.
    let end = own[1];
    drag(
        &mut app,
        end,
        end + Vec2::new(0.0, if end.y < 200.0 { -10.0 } else { 10.0 }),
    );
    assert_ne!(line(&app, 0)[1], end);
    assert_eq!(line(&app, 1), other);
    assert!(
        (line(&app, 0)[0].y - own[0].y).abs() < 2.0,
        "{:?} {own:?}",
        line(&app, 0)
    );
    // Given back, all is as it was.
    diagram::set_end(&mut app.net, 0, true, None, false);
    assert_eq!((line(&app, 0), line(&app, 1)), (own.clone(), other.clone()));
    assert!(app.net.arcs[0].bends.objects_ends.is_empty());
    // A bend too.
    diagram::set_bends(&mut app.net, 0, &[Pos2::new(350.0, 100.0)]);
    assert_eq!(line(&app, 1), other);
    diagram::set_bends(&mut app.net, 0, &[]);
    assert_eq!((line(&app, 0), line(&app, 1)), (own, other));
}

#[test]
fn a_crossing_under_the_circle_of_a_weight_has_no_mark() {
    let mut net = Net::new("bare");
    let mut add = |x: f32, y: f32| {
        let p = add_place(&mut net, Pos2::new(x, y));
        let t = diagram::add_transition(&mut net, Pos2::new(x + 300.0, 400.0 - y));
        (p, t)
    };
    let (a, b) = (add(0.0, 100.0), add(0.0, 300.0));
    diagram::connect(&mut net, a.0, a.1, "standard");
    diagram::connect(&mut net, b.0, b.1, "standard");
    let mut app = App::default();
    app.net = net;
    assert_eq!(app.crossings_shown().len(), 1);
    app.net.arcs[1].kind = "dynamic-priority".to_owned();
    app.net.arcs[1].weight = -5;
    assert!(app.crossings_shown().is_empty());
}
