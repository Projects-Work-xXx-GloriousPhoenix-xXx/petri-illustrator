//! Tests of [`super`].

use super::settle::{GAP, make_room, overlaps, settle_views};
use super::{add, in_view, remove, show};
use crate::diagram;
use crate::diagram::{Node, add_place, add_reference, add_transition, connect, make_object};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, View};

/// Two objects: a source and a server sharing the queue through a reference place.
fn model() -> (Net, Node, Node, Node, ObjectId) {
    let mut net = Net::new("views");
    let queue = add_place(&mut net, Pos2::new(0.0, 0.0));
    let emit = add_transition(&mut net, Pos2::new(-100.0, 0.0));
    make_object(&mut net, &[queue, emit]);
    let serve = add_transition(&mut net, Pos2::new(200.0, 0.0));
    let server = make_object(&mut net, &[serve]);
    let Node::Place(q) = queue else {
        unreachable!()
    };
    let input = add_reference(&mut net, q, Some(server));
    connect(&mut net, emit, queue, "standard");
    connect(&mut net, Node::Place(input), serve, "standard");
    (net, queue, serve, Node::Place(input), server)
}

#[test]
fn each_view_keeps_its_own_layout() {
    let (mut net, queue, serve, input, server) = model();
    let objects: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();

    show(&mut net, View::Net);
    // The reference lies under its place.
    assert_eq!(input.position(&net), queue.position(&net));
    assert!(!input.visible(&net));
    serve.set_position(&mut net, Pos2::new(100.0, 200.0));

    show(&mut net, View::Folded);
    assert!(net.objects.iter().all(|o| o.collapsed));
    // The server's box moves: its nodes together.
    for n in diagram::nodes_within(&net, server) {
        let at = n.position(&net);
        n.set_position(&mut net, at + Vec2::new(0.0, 300.0));
    }

    show(&mut net, View::Objects);
    let back: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();
    assert_eq!(back, objects);
    assert!(net.objects.iter().all(|o| !o.collapsed));

    show(&mut net, View::Net);
    assert_eq!(serve.position(&net), Pos2::new(100.0, 200.0));
    show(&mut net, View::Folded);
    assert_eq!(serve.position(&net), Pos2::new(200.0, 300.0));
    assert_eq!(
        net.objects[server.0 as usize].folded_offset,
        Some([0.0, 300.0])
    );
}

#[test]
fn a_node_moved_apart_in_the_folded_view_moves_in_the_view_of_the_objects() {
    let (mut net, queue, _, _, _) = model();
    show(&mut net, View::Folded);
    queue.set_position(&mut net, Pos2::new(0.0, 60.0));
    show(&mut net, View::Objects);
    assert_eq!(queue.position(&net), Pos2::new(0.0, 60.0));
}

/// What is moved in the view of the objects, a whole object or a node of it, leaves the boxes of
/// the folded view where they are; put back, nothing has changed.
#[test]
fn what_moves_among_the_objects_leaves_the_folded_boxes() {
    let (mut net, queue, serve, input, server) = model();
    make_object(&mut net, &[queue]);
    show(&mut net, View::Net);
    show(&mut net, View::Folded);
    show(&mut net, View::Objects);
    let boxes = |net: &Net| -> Vec<Rect> {
        let folded = in_view(net, View::Folded);
        diagram::frames(&folded).iter().map(|f| f.rect).collect()
    };
    let (start, before) = (net.clone(), boxes(&net));
    let shift = |net: &mut Net, nodes: &[Node], by: Vec2| {
        for n in nodes {
            let at = n.position(net);
            n.set_position(net, at + by);
        }
    };
    let whole = diagram::nodes_within(&net, server);
    for (nodes, by) in [
        (whole, Vec2::new(-280.0, 140.0)),
        (vec![serve], Vec2::new(60.0, -20.0)),
        (vec![input, queue], Vec2::new(-130.0, 70.0)),
    ] {
        shift(&mut net, &nodes, by);
        assert_eq!(boxes(&net), before, "{nodes:?}");
        // Seen, and moved on.
        show(&mut net, View::Folded);
        show(&mut net, View::Net);
        show(&mut net, View::Objects);
        assert_eq!(boxes(&net), before, "{nodes:?}");
        shift(&mut net, &nodes, -by);
        assert_eq!(
            super::whichever_shown(&net),
            super::whichever_shown(&start),
            "{nodes:?} put back"
        );
    }
}

#[test]
fn an_object_made_after_folding_goes_beside_its_like_and_boxes_stay_apart() {
    let mut net = Net::new("late");
    let mut objects = Vec::new();
    for k in 0..3_u8 {
        let y = 300.0 * f32::from(k);
        let p = add_place(&mut net, Pos2::new(0.0, y));
        objects.push((make_object(&mut net, &[p]), p));
    }
    show(&mut net, View::Folded);
    // Stacked closer, and away from where they are in the view of the objects.
    for (k, &(_, p)) in (0_u8..).zip(&objects) {
        p.set_position(&mut net, Pos2::new(400.0, 100.0 * f32::from(k)));
    }
    show(&mut net, View::Objects);
    // A new object there: no place of its own in the folded view.
    let late = add_place(&mut net, Pos2::new(0.0, 900.0));
    make_object(&mut net, &[late]);
    let before: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();
    show(&mut net, View::Folded);
    for (k, &(_, p)) in (0_u8..).zip(&objects) {
        let at = Pos2::new(400.0, 100.0 * f32::from(k));
        assert_eq!(p.position(&net), at);
    }
    assert!((late.position(&net).x - 400.0).abs() < 100.0);
    let frames = diagram::frames(&net);
    for a in &frames {
        for b in &frames {
            assert!(a == b || !a.rect.expand(GAP / 2.0).intersects(b.rect));
        }
    }
    // And back again: nothing moved.
    show(&mut net, View::Objects);
    let after: Vec<Pos2> = diagram::nodes(&net).map(|n| n.position(&net)).collect();
    assert_eq!(before, after);
}

/// Instances in a column, one of another template beside each, that grew down with their
/// template: they come apart, those beside go down with them, and the boxes stay.
#[test]
fn frames_that_grew_make_room_and_rows_stay_in_line() {
    let build = |tall: f32| {
        let mut net = Net::new("grown");
        for k in 0..3_u8 {
            let y = 300.0 * f32::from(k);
            let a = add_place(&mut net, Pos2::new(0.0, y));
            let b = add_place(&mut net, Pos2::new(0.0, y + tall));
            make_object(&mut net, &[a, b]);
            let beside = add_place(&mut net, Pos2::new(300.0, y));
            make_object(&mut net, &[beside]);
        }
        net
    };
    let before = build(60.0);
    for view in [View::Objects, View::Folded, View::Net] {
        let mut net = in_view(&build(400.0), view);
        let boxes = |net: &Net| -> Vec<Rect> {
            let folded = in_view(net, View::Folded);
            diagram::frames(&folded).iter().map(|f| f.rect).collect()
        };
        let folded = boxes(&net);
        assert!(!overlaps(&net).is_empty());
        let moved = make_room(&mut net, &before);
        assert_eq!(moved.len(), 4, "{view:?}: the first row stays");
        assert_eq!(net.view, view);
        assert!(overlaps(&net).is_empty(), "{view:?}");
        if view == View::Folded {
            assert_eq!(boxes(&net), folded);
        }
        let open = in_view(&net, View::Objects);
        for row in open.places.chunks(3) {
            assert_eq!(row[0].position[1], row[2].position[1], "{view:?}");
        }
        let again = net.clone();
        assert!(make_room(&mut net, &before).is_empty());
        assert_eq!(net, again);
    }
    // Frames put over each other by the user stay so.
    let mut net = build(400.0);
    let same = net.clone();
    assert!(make_room(&mut net, &same).is_empty());
    assert_eq!(net, same);
}

#[test]
fn an_object_made_in_the_folded_view_is_not_put_over_others_in_the_objects() {
    let mut net = Net::new("late");
    let a = add_place(&mut net, Pos2::new(0.0, 0.0));
    make_object(&mut net, &[a]);
    let b = add_place(&mut net, Pos2::new(0.0, 300.0));
    make_object(&mut net, &[b]);
    show(&mut net, View::Folded);
    b.set_position(&mut net, Pos2::new(600.0, 0.0));
    let late = add_place(&mut net, Pos2::new(0.0, 300.0));
    make_object(&mut net, &[late]);
    show(&mut net, View::Objects);
    let rects: Vec<Rect> = (diagram::frames(&net).iter())
        .map(|f| f.rect.union(f.title))
        .collect();
    assert!(!rects[1].intersects(rects[2]), "{rects:?}");
    show(&mut net, View::Folded);
    assert_eq!(b.position(&net), Pos2::new(600.0, 0.0));
    assert_eq!(late.position(&net), Pos2::new(0.0, 300.0));
}

#[test]
fn views_are_only_those_added_and_each_keeps_its_layout() {
    let mut net = Net::new("views");
    let p = add_place(&mut net, Pos2::new(0.0, 0.0));
    let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
    connect(&mut net, p, t, "standard");
    connect(&mut net, t, p, "standard");
    net.places[0].label = petri_core::LabelPosition::East;
    // A plain net of an older version, shown as objects: its only view is that of the net.
    settle_views(&mut net);
    assert_eq!(
        (net.view, net.views.as_slice()),
        (View::Net, &[View::Net][..])
    );
    assert!(!remove(&mut net, View::Net), "the last one stays");
    net.places[0].layouts.net_label = Some(petri_core::LabelPosition::West);
    net.arcs[0].bends.net = Some(vec![[-50.0, 40.0]]);

    // The view of the objects starts as the net was, names and bends too.
    add(&mut net, View::Objects);
    assert_eq!(net.views, [View::Net, View::Objects]);
    assert_eq!(p.position(&net), Pos2::new(0.0, 0.0));
    assert_eq!(net.places[0].label, petri_core::LabelPosition::West);
    assert_eq!(net.arcs[0].bends.objects, [[-50.0, 40.0]]);
    p.set_position(&mut net, Pos2::new(0.0, 60.0));
    make_object(&mut net, &[p, t]);
    assert!(!net.has_view(View::Folded), "not made by itself");
    show(&mut net, View::Net);
    assert_eq!(p.position(&net), Pos2::new(0.0, 0.0));

    add(&mut net, View::Folded);
    assert_eq!(net.views, View::ALL);
    assert!(
        !remove(&mut net, View::Objects),
        "objects are never without theirs"
    );
    assert!(remove(&mut net, View::Folded));
    assert_eq!(net.view, View::Objects);
    assert!(net.objects[0].folded_offset.is_none());
    assert!(remove(&mut net, View::Net));
    assert_eq!(net.views, [View::Objects]);
    assert!(net.places[0].layouts.net.is_none());
    // Read again, a file says the same.
    let again = net.clone();
    settle_views(&mut net);
    assert_eq!(net, again);
}

#[test]
fn a_net_opens_in_its_most_general_view() {
    for (views, shown) in [
        (vec![View::Net, View::Objects], View::Objects),
        (vec![View::Objects, View::Folded], View::Folded),
        (View::ALL.to_vec(), View::Folded),
        (vec![View::Objects], View::Objects),
    ] {
        for left in views.clone() {
            let (mut net, ..) = model();
            net.views.clone_from(&views);
            show(&mut net, left);
            settle_views(&mut net);
            assert_eq!(net.view, shown, "{views:?} left in {left:?}");
        }
    }
    let mut plain = Net::new("plain");
    add_place(&mut plain, Pos2::ZERO);
    settle_views(&mut plain);
    assert_eq!(plain.view, View::Net);
}

#[test]
fn only_looking_at_the_views_is_no_change() {
    let (mut net, queue, serve, _, _) = model();
    // A node in no object has a place of its own in each view.
    add_place(&mut net, Pos2::new(0.0, 300.0));
    net.views = View::ALL.to_vec();
    let mut app = crate::app::App::default();
    app.load_new(net);
    assert!(!app.unsaved());
    for view in [View::Net, View::Objects, View::Folded, View::Net] {
        app.show_view(view);
        assert!(!app.unsaved(), "{view:?}");
    }
    for (view, node) in [
        (View::Net, queue),
        (View::Objects, serve),
        (View::Folded, Node::Place(petri_core::PlaceId(2))),
    ] {
        app.show_view(view);
        let at = node.position(&app.net);
        node.set_position(&mut app.net, at + Vec2::new(0.0, 40.0));
        assert!(app.unsaved(), "{view:?}");
        app.show_view(View::Objects);
        assert!(app.unsaved(), "seen from another view too");
        app.show_view(view);
        node.set_position(&mut app.net, at);
        assert!(!app.unsaved(), "{view:?} put back");
    }
    app.net.token_times = vec![petri_core::TokenTime::new(
        petri_core::PlaceId(0),
        petri_core::PlaceId(1),
    )];
    assert!(!app.unsaved(), "what is measured is not a change either");
    app.net.places[0].initial_tokens += 1;
    assert!(app.unsaved());
}
