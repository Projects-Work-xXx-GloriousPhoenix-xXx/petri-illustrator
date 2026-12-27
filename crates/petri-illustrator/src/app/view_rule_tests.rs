//! Tests of what can be done to the net in each of its views.

use super::App;
use crate::diagram::{self, Node, Selection, add_place, add_transition, connect, make_object};
use eframe::egui::{self, Pos2};
use petri_core::{ObjectId, View};

/// Two rows of a place, a transition and a place, each an object if `objects`.
fn rows(objects: bool) -> App {
    let mut app = App::default();
    app.start(false);
    for y in [0.0, 200.0] {
        let p = add_place(&mut app.net, Pos2::new(0.0, y));
        let t = add_transition(&mut app.net, Pos2::new(100.0, y));
        let q = add_place(&mut app.net, Pos2::new(200.0, y));
        connect(&mut app.net, p, t, "standard");
        connect(&mut app.net, t, q, "standard");
        if objects {
            make_object(&mut app.net, &[p, t, q]);
        }
    }
    if objects {
        app.add_view(View::Objects);
        app.add_view(View::Folded);
    }
    app
}

/// Tries every way to change what the net is made of, and returns how many did.
fn changes(app: &mut App) -> usize {
    let ways: [fn(&mut App); 5] = [
        App::delete_selection,
        App::delete_key,
        App::make_object,
        App::turn_or_reverse,
        |app| {
            app.find_repeats();
            app.make_repeats();
        },
    ];
    let before = app.net.clone();
    let mut done = 0;
    for (i, way) in ways.into_iter().enumerate() {
        app.selection = if i == 3 {
            vec![Selection::Arc(0)]
        } else {
            let first = |n: &Node| n.position(&before).y < 100.0;
            (diagram::nodes(&before).filter(first))
                .map(Selection::Node)
                .collect()
        };
        app.status = None;
        way(app);
        if app.net == before {
            assert!(app.status.is_some(), "way {i} says why not");
        } else {
            done += 1;
        }
        app.net = before.clone();
        app.synced = before.clone();
    }
    done
}

#[test]
fn the_net_view_of_objects_and_the_folded_one_only_show_the_net() {
    let mut app = rows(true);
    for view in [View::Net, View::Folded] {
        app.show_view(view);
        assert!(!app.can_draw(), "{view:?}");
        assert!(app.no_objects_here().is_some(), "{view:?}");
        assert_eq!(changes(&mut app), 0, "{view:?}");
        // Neither goes an object by its box.
        app.selection = vec![Selection::Object(ObjectId(0))];
        app.delete_selection();
        assert_eq!(app.net.objects.len(), 2);
    }
    app.show_view(View::Objects);
    assert!(app.can_draw() && app.no_objects_here().is_none());
    app.selection = vec![Selection::Object(ObjectId(0))];
    app.delete_selection();
    assert_eq!(app.net.objects.len(), 1);
}

#[test]
fn a_plain_net_is_drawn_in_its_own_view() {
    let mut app = rows(false);
    assert!(app.can_draw());
    // All but an object, which has no view yet.
    assert_eq!(changes(&mut app), 4);
    // With the view of the objects and none made, objects are made there.
    app.add_view(View::Objects);
    assert!(app.no_objects_here().is_none());
    // The view of the net only shows it from then on, also before there is an object.
    app.show_view(View::Net);
    assert!(!app.can_draw() && app.no_objects_here().is_some());
    assert_eq!(changes(&mut app), 0);
}

#[test]
fn only_what_is_drawn_for_every_copy_is_a_copy() {
    let mut app = rows(true);
    app.show_view(View::Objects);
    app.net.objects[0].count = 3;
    app.synced = app.net.clone();
    app.show_view(View::Net);
    let copies = (0..app.net.places.len())
        .filter(|&i| app.is_a_copy(Selection::Node(Node::Place(diagram::place_id(i)))))
        .count();
    assert_eq!((app.net.places.len(), copies), (8, 6));
    assert_eq!(changes(&mut app), 0);
    app.show_view(View::Objects);
    assert!(!app.is_a_copy(Selection::Arc(0)));
}

#[test]
fn a_reference_is_its_place_in_the_net_view() {
    let mut app = rows(true);
    app.show_view(View::Objects);
    // The second row takes from the first place too.
    let first = diagram::place_id(0);
    let reference = diagram::add_reference(&mut app.net, first, Some(ObjectId(1)));
    let second = Node::Transition(petri_core::TransitionId(1));
    connect(&mut app.net, Node::Place(reference), second, "standard");
    app.synced = app.net.clone();
    app.show_view(View::Net);
    let places = |items: &[Selection]| {
        let place = |s: &&Selection| matches!(s, Selection::Node(Node::Place(_)));
        items.iter().filter(place).count()
    };
    let everywhere = egui::Rect::EVERYTHING;
    for all in [
        diagram::select_all(&app.net),
        diagram::select_in_rect(&app.net, everywhere),
    ] {
        assert_eq!((places(&all), all.len()), (4, 4 + 2 + 5));
        let copied = diagram::extract(&app.net, &diagram::with_references(&app.net, &all));
        assert_eq!(copied.arcs.len(), 5);
        assert_eq!(crate::export::fused(&copied).places.len(), 4);
    }
}

/// All that the panel on the right says.
fn panel(app: &mut App) -> String {
    fn read(shape: &egui::Shape, text: &mut String) {
        match shape {
            egui::Shape::Text(t) => {
                text.push_str(t.galley.text());
                text.push('\n');
            }
            egui::Shape::Vec(all) => all.iter().for_each(|s| read(s, text)),
            _ => {}
        }
    }
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            egui::Vec2::new(400.0, 3000.0),
        )),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(input, |ui| app.properties(ui));
    output.textures_delta.clear();
    let mut text = String::new();
    output.shapes.iter().for_each(|s| read(&s.shape, &mut text));
    text
}

#[test]
fn the_panel_offers_only_what_the_view_can_do() {
    let several = ["Delete selected", "Make Petri object", "Find repeats"];
    let mut app = rows(true);
    app.show_view(View::Net);
    let first = vec![
        Selection::Node(Node::Place(diagram::place_id(0))),
        Selection::Node(Node::Transition(petri_core::TransitionId(0))),
    ];
    let single = [
        (first[0], "Delete place"),
        (first[1], "Delete transition"),
        (Selection::Arc(0), "Reverse arc"),
    ];
    app.selection.clone_from(&first);
    let text = panel(&mut app);
    assert!(text.contains("Drag one of them to move all."), "{text}");
    for button in several {
        assert!(!text.contains(button), "{button}");
    }
    for view in [View::Net, View::Objects] {
        app.show_view(view);
        for (item, button) in single {
            app.selection = vec![item];
            let shown = panel(&mut app).contains(button);
            assert_eq!(shown, view == View::Objects, "{button} in {view:?}");
        }
    }
    app.show_view(View::Folded);
    app.selection = vec![Selection::Object(ObjectId(0))];
    let text = panel(&mut app);
    for button in ["Duplicate", "Ungroup", "Delete"] {
        assert!(!text.contains(button), "{button}");
    }
    // Two objects are counted as such.
    app.selection.push(Selection::Object(ObjectId(1)));
    assert!(panel(&mut app).contains("2 objects"));

    let mut app = rows(false);
    app.selection = first;
    let text = panel(&mut app);
    assert!(text.contains(several[0]) && text.contains(several[2]));
    assert!(!text.contains(several[1]));
}
