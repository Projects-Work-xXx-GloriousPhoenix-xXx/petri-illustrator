//! Tests of the library's files and of templates coming into it.

use super::arrivals::{Arrivals, Choice, Done};
use super::{file, online, picture};
use crate::app::App;
use crate::diagram::{add_place, add_transition, connect, make_object};
use eframe::egui::{self, Color32, ColorImage, Pos2};
use petri_core::{ArcKindRegistry, Net, Template};
use std::collections::BTreeMap;

/// A template "place → transition → place", its first place with `tokens`.
fn template(name: &str, tokens: u64) -> Template {
    let mut net = Net::new(name);
    let p = add_place(&mut net, Pos2::new(0.0, 0.0));
    let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
    let q = add_place(&mut net, Pos2::new(200.0, 0.0));
    connect(&mut net, p, t, "standard");
    connect(&mut net, t, q, "standard");
    net.places[0].initial_tokens = tokens;
    Template {
        name: name.to_owned(),
        net,
        ..Template::default()
    }
}

/// A template holding an instance of `inner`.
fn hall(name: &str, inner: &str) -> Template {
    let mut t = template(name, 1);
    let nodes = crate::diagram::all_nodes(&t.net);
    make_object(&mut t.net, &nodes);
    t.net.objects[0].template = Some(inner.to_owned());
    t
}

fn names(templates: &[Template]) -> Vec<&str> {
    templates.iter().map(|t| t.name.as_str()).collect()
}

fn read(text: &str) -> Result<Vec<Template>, String> {
    file::read(text, &ArcKindRegistry::with_builtins())
}

#[test]
fn a_library_file_comes_back_the_same_with_pictures_and_inner_templates_first() {
    let folder = std::env::temp_dir().join(format!("petri-library-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("hall.json");
    let mut app = App::default();
    let (before, library) = (
        app.net.clone(),
        vec![
            hall("Hall", "Cashier"),
            template("Other", 0),
            template("Cashier", 2),
        ],
    );
    app.library = library.clone();
    let ctx = egui::Context::default();
    let mut count = None;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        count = Some(app.export_library(ui.ctx(), Some("Hall"), &path));
    });
    output.textures_delta.clear();
    assert_eq!(count, Some(Ok(2)));
    assert_eq!(app.net, before, "the net shown stays");
    assert!(app.stash.is_none() && app.tab.is_none());
    let text = std::fs::read_to_string(&path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let svg = json["pictures"]["Cashier"].as_str().unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    assert_eq!(
        app.read_library(&path).unwrap(),
        [library[2].clone(), library[0].clone()]
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_file_that_is_not_whole_is_refused() {
    let written = |templates| file::write(templates, BTreeMap::new()).unwrap();
    assert!(read("{}").is_err());
    assert!(read("[1]").is_err());
    assert!(read(&petri_io::to_json(&Net::new("net")).unwrap()).is_err());
    let newer = written(vec![]).replace("\"version\": 1", "\"version\": 2");
    assert!(read(&newer).unwrap_err().contains("newer version"));
    let twice = written(vec![template("A", 0), template("A", 1)]);
    assert!(read(&twice).unwrap_err().contains("repeated name"));
    let lacks = written(vec![hall("Hall", "Cashier")]);
    assert!(read(&lacks).unwrap_err().contains("lacks"));
    let inside = written(vec![hall("A", "B"), hall("B", "A")]);
    assert!(read(&inside).unwrap_err().contains("inside itself"));
    let mut broken = template("A", 0);
    broken.net.transitions[0].channels = Some(0);
    assert!(read(&written(vec![broken])).is_err());
}

#[test]
fn templates_with_new_names_or_the_same_content_need_no_question() {
    let mut library = vec![template("A", 0)];
    let arrivals = Arrivals::new(&library, vec![template("A", 0), template("B", 0)]);
    assert!(arrivals.clashes.is_empty());
    let done = arrivals.settle(&mut library);
    let expected = Done {
        added: 1,
        replaced: 0,
        left: 1,
    };
    assert_eq!(done, expected);
    assert_eq!(names(&library), ["A", "B"]);
}

#[test]
fn another_template_of_the_same_name_is_replaced_kept_beside_or_skipped() {
    let arriving = || vec![template("Cashier", 5), hall("Hall", "Cashier")];
    let settle = |choice| {
        let mut library = vec![template("Cashier", 1), template("Cashier 2", 1)];
        let mut arrivals = Arrivals::new(&library, arriving());
        assert_eq!(arrivals.clashes.len(), 1);
        arrivals.choose(choice);
        arrivals.settle(&mut library);
        library
    };

    let replaced = settle(Choice::Replace);
    assert_eq!(names(&replaced), ["Cashier", "Cashier 2", "Hall"]);
    assert_eq!(replaced[0].net.places[0].initial_tokens, 5);

    let both = settle(Choice::KeepBoth);
    assert_eq!(names(&both), ["Cashier", "Cashier 2", "Cashier 3", "Hall"]);
    assert_eq!(both[0].net.places[0].initial_tokens, 1);
    assert_eq!(both[2].net.places[0].initial_tokens, 5);
    let inner = both[3].net.objects[0].template.as_deref();
    assert_eq!(inner, Some("Cashier 3"), "made of the one it came with");

    let skipped = settle(Choice::Skip);
    assert_eq!(names(&skipped), ["Cashier", "Cashier 2", "Hall"]);
    assert_eq!(skipped[0].net.places[0].initial_tokens, 1);
}

#[test]
fn an_offer_that_cannot_be_read_does_not_hide_the_others() {
    let file = |t| {
        let text = file::write(vec![t], BTreeMap::new()).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    let rows = serde_json::json!([
        { "name": "A", "description": "first", "file": file(template("A", 0)) },
        { "name": "B", "description": "", "file": {} },
        { "name": "C", "description": "", "file": file(template("D", 0)) },
    ]);
    let offers = online::offers(&rows.to_string(), &ArcKindRegistry::with_builtins()).unwrap();
    let readable: Vec<bool> = offers.iter().map(|o| o.templates.is_ok()).collect();
    assert_eq!(readable, [true, false, false]);
}

#[test]
fn for_a_dark_window_black_becomes_white_and_a_hue_stays() {
    let red = Color32::from_rgb(100, 0, 0);
    let image = ColorImage::new([3, 1], vec![Color32::BLACK, red, Color32::TRANSPARENT]);
    let light = Color32::from_rgb(255, 155, 155);
    assert_eq!(
        picture::for_dark(&image).pixels(),
        [Color32::WHITE, light, Color32::TRANSPARENT]
    );
}
