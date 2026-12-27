//! Tests of [`super`].

use super::*;
use crate::diagram::{self, add_place, add_transition, connect};

fn frame(app: &mut App, ctx: &egui::Context, key: Option<Key>) {
    let input = egui::RawInput {
        events: key
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .into_iter()
            .collect(),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.new_window(ui.ctx()));
    output.textures_delta.clear();
}

#[test]
fn a_new_document_has_the_name_and_the_one_view_of_its_kind() {
    let ctx = egui::Context::default();
    let mut app = App::default();
    app.start(true);
    assert_eq!(app.net.views, [View::Net]);
    frame(&mut app, &ctx, None);
    let new = app.new_document.as_mut().unwrap();
    new.name = " Bank ".into();
    new.kind = Kind::Objects;
    frame(&mut app, &ctx, Some(Key::Enter));
    assert!(app.new_document.is_none());
    assert_eq!(app.net.name, "Bank");
    assert_eq!(
        (app.net.view, app.net.views.as_slice()),
        (View::Objects, &[View::Objects][..])
    );
    assert!(!app.unsaved());

    // Cancelled, the document stays; so it does with no name to give.
    app.ask_new();
    frame(&mut app, &ctx, Some(Key::Escape));
    assert!(app.new_document.is_none());
    app.ask_new();
    app.new_document.as_mut().unwrap().name = "  ".into();
    frame(&mut app, &ctx, Some(Key::Enter));
    assert!(app.new_document.is_some());
    assert_eq!(app.net.name, "Bank");
}

#[test]
fn a_recent_file_is_told_by_its_name_and_folder() {
    let path: PathBuf = ["work", "library", "bank", "model.pnml"].iter().collect();
    let (name, folder) = named(&path);
    assert_eq!(
        (name.as_str(), folder.as_str()),
        ("model.pnml", "library / bank")
    );
    assert_eq!(named(Path::new("a.pnml")), ("a.pnml".into(), String::new()));
}

#[test]
fn unsaved_changes_are_asked_about_before_a_new_document() {
    let ctx = egui::Context::default();
    let mut app = App::default();
    app.start(false);
    assert!(app.new_document.is_none());
    add_place(&mut app.net, Pos2::ZERO);
    app.ask_new();
    frame(&mut app, &ctx, Some(Key::Enter));
    assert!(app.asks_to_save());
    assert_eq!(app.net.places.len(), 1);
}

#[test]
fn a_petri_net_gets_objects_only_with_their_view() {
    let mut app = App::default();
    app.start(false);
    let p = add_place(&mut app.net, Pos2::ZERO);
    let t = add_transition(&mut app.net, Pos2::new(100.0, 0.0));
    connect(&mut app.net, p, t, "standard");
    connect(&mut app.net, t, p, "standard");
    app.selection = diagram::select_all(&app.net);
    app.make_object();
    assert!(app.net.objects.is_empty());
    assert!(!app.shows_objects());
    app.add_view(View::Objects);
    assert!(app.shows_objects());
    app.selection = diagram::select_all(&app.net);
    app.make_object();
    assert_eq!(app.net.objects.len(), 1);
    assert_eq!(app.net.views, [View::Net, View::Objects]);
}
