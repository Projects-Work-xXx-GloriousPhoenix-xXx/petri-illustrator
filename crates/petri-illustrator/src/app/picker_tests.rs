//! Tests of [`super`].

use super::pickers::picker_arrow;
use crate::labels;
use petri_core::LabelPosition;

#[test]
fn the_view_of_the_net_has_no_tabs_of_templates() {
    use petri_core::View;
    let mut app = super::App::default();
    app.net.views = vec![View::Net, View::Objects];
    app.net.view = View::Objects;
    app.net.templates.push(petri_core::Template {
        name: "T".to_owned(),
        ..petri_core::Template::default()
    });
    assert!(app.shows_objects() && app.shows_tabs());
    app.show_view(View::Net);
    assert!(!app.shows_objects() && !app.shows_tabs());
    // A template opened from there: it is drawn as the objects, and so is the net after it.
    app.open_tab(Some(0));
    assert!(app.shows_objects() && app.shows_tabs());
    app.open_tab(None);
    assert_eq!(app.net.view, View::Objects);
    app.show_view(View::Net);
    app.show_view(View::Objects);
    assert!(app.shows_tabs());
    app.add_view(View::Folded);
    assert!(!app.shows_tabs(), "no templates beside the boxes");
}

#[test]
fn templates_are_listed_beside_the_objects_only() {
    use petri_core::View;
    let mut app = super::App::default();
    app.net.views = vec![View::Net, View::Objects, View::Folded];
    for (view, shown) in [
        (View::Net, false),
        (View::Objects, true),
        (View::Folded, false),
    ] {
        app.net.view = view;
        assert_eq!(app.shows_templates_panel(), shown, "{view:?}");
    }
}

#[test]
fn every_label_direction_gets_its_arrow_turned_its_way() {
    use LabelPosition as L;
    let expected = [
        (L::North, false, 0),
        (L::NorthEast, true, 0),
        (L::East, false, 1),
        (L::SouthEast, true, 1),
        (L::South, false, 2),
        (L::SouthWest, true, 2),
        (L::West, false, 3),
        (L::NorthWest, true, 3),
    ];
    for (position, diagonal, quarters) in expected {
        let dir = labels::direction(position).unwrap();
        let (icon, turns) = picker_arrow(dir);
        let wanted = if diagonal {
            crate::icons::ARROW_DIAGONAL
        } else {
            crate::icons::ARROW
        };
        assert!(icon == wanted, "{position:?}");
        assert_eq!(turns, quarters, "{position:?}");
    }
}
