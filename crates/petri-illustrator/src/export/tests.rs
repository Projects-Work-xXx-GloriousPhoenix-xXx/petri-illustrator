//! Tests of [`super`].

use super::cards::draw_cards;
use super::files::{Settings, file_name, fused, layout};
use super::{Group, Picture};
use crate::app::App;
use crate::diagram;
use crate::diagram::{add_place, add_reference, add_transition, connect, make_object};
use crate::i18n::{Language, in_language, language};
use eframe::egui;
use eframe::egui::{Color32, Pos2, Vec2};
use petri_core::{CrossingStyle, Net};
use std::path::{Path, PathBuf};

/// Two objects sharing a place: a producer and a consumer.
fn net() -> Net {
    let mut net = Net::new("export");
    let t = add_transition(&mut net, Pos2::new(0.0, 0.0));
    let p = add_place(&mut net, Pos2::new(80.0, 0.0));
    connect(&mut net, t, p, "standard");
    make_object(&mut net, &[t, p]);
    let u = add_transition(&mut net, Pos2::new(300.0, 0.0));
    let consumer = make_object(&mut net, &[u]);
    let diagram::Node::Place(p) = p else {
        unreachable!()
    };
    let r = add_reference(&mut net, p, Some(consumer));
    connect(&mut net, diagram::Node::Place(r), u, "standard");
    net
}

/// Runs `f` inside a frame of a headless egui context, where text can be laid out.
fn in_frame<R>(f: impl FnOnce(&egui::Context) -> R) -> R {
    let ctx = egui::Context::default();
    let mut result = None;
    let mut f = Some(f);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        if let Some(f) = f.take() {
            result = Some(f(ui.ctx()));
        }
    });
    // No renderer takes the font texture here.
    output.textures_delta.clear();
    result.unwrap()
}

#[test]
fn the_net_becomes_svg_and_png() {
    let picture = in_frame(|ctx| {
        let mut app = App::default();
        app.net = net();
        app.picture(ctx, "", None, false, true).unwrap()
    });
    let svg = picture.svg(Some(Color32::WHITE));
    assert!(svg.starts_with("<svg"));
    assert!(svg.contains("<circle"));
    assert!(svg.contains("<rect"));
    assert!(svg.contains(">P1</text>"));
    // The reference place is dashed: no shaded ports in the canvas's style.
    assert!(!svg.contains("#c8c8c8"));
    // Two objects: their frames' titles.
    assert!(svg.contains(">Object1</text>") && svg.contains(">Object2</text>"));
    let png = picture.png(None, 2.0).unwrap();
    assert_eq!(&png[1..4], b"PNG");
}

/// Two arcs that cross, one of them red, in each style of crossings.
#[test]
fn crossings_and_colours_are_drawn_as_chosen() {
    let mut document = Net::new("N");
    document.views = vec![petri_core::View::Objects];
    for (y, z) in [(0.0, 100.0), (100.0, 0.0)] {
        let p = add_place(&mut document, Pos2::new(0.0, y));
        let t = add_transition(&mut document, Pos2::new(200.0, z));
        connect(&mut document, p, t, "standard");
    }
    document.arcs[0].color = Some(petri_core::Rgb([200, 16, 32]));
    let svg = |window, chosen| {
        in_frame(|ctx| {
            let mut app = App::default();
            app.crossings = window;
            app.crossing_size = 10.0;
            let settings = Settings {
                crossings: chosen,
                ..Settings::default()
            };
            let pictures = app.draw_pictures(ctx, &document, &settings, None);
            assert_eq!(app.crossings, window);
            pictures[0].svg(None)
        })
    };
    let circles = |svg: &str| svg.matches("<circle").count();
    let hops = svg(CrossingStyle::Hops, None);
    assert!(hops.contains("#c81020"));
    assert_eq!(circles(&hops), 2);
    let dots = svg(CrossingStyle::Hops, Some(CrossingStyle::Dots));
    assert_eq!(circles(&dots), 3);
    assert_eq!(svg(CrossingStyle::Dots, None), dots);
    let hollow = svg(CrossingStyle::Circles, None);
    assert_eq!(circles(&hollow), 3);
    assert_ne!(hollow, dots);
    // As large as chosen in the window: 10 across.
    assert!(dots.contains(r#"r="5.00""#), "{dots}");
    let crosses = svg(CrossingStyle::Crosses, None);
    assert_eq!(circles(&crosses), 2);
    let plain = svg(CrossingStyle::Dots, Some(CrossingStyle::Plain));
    assert_eq!(circles(&plain), 2);
    assert!(plain.len() < hops.len());
    assert!(plain.len() < crosses.len());
}

#[test]
fn a_figure_shades_shared_places_and_has_no_frames() {
    let picture = in_frame(|ctx| {
        let mut app = App::default();
        app.net = net();
        app.picture(ctx, "", None, true, false).unwrap()
    });
    let svg = picture.svg(Some(Color32::WHITE));
    assert!(svg.contains("DejaVu Sans"));
    // The place and its reference: shaded ports.
    assert_eq!(svg.matches("fill=\"#c8c8c8\"").count(), 2);
    assert!(!svg.contains(">Object1</text>"));
}

/// The words added to the pictures are in the language chosen for them, whatever the
/// interface's; the names of SVG's own values are never translated.
#[test]
fn captions_are_in_the_language_of_the_export() {
    let mut document = Net::new("N");
    let t = diagram::add_transition(&mut document, Pos2::ZERO);
    let object = diagram::make_object(&mut document, &[t]);
    crate::templates::from_object(&mut document, object).unwrap();
    let svg = |interface, captions| {
        let ctx = egui::Context::default();
        let settings = Settings {
            net: false,
            model: false,
            objects: true,
            templates: false,
            language: captions,
            ..Settings::default()
        };
        let mut pictures = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            pictures = in_language(interface, || {
                let mut app = App::default();
                let pictures = app.draw_pictures(ui.ctx(), &document, &settings, None);
                assert_eq!(language(), interface);
                pictures.iter().map(|p| p.svg(None)).collect()
            });
        });
        output.textures_delta.clear();
        pictures.remove(0)
    };
    let (en, uk) = (Language::English, Language::Ukrainian);
    for (interface, captions, words) in [
        (en, None, "an instance of"),
        (en, Some(uk), "екземпляр шаблону"),
        (uk, None, "екземпляр шаблону"),
        (uk, Some(en), "an instance of"),
    ] {
        let svg: String = svg(interface, captions);
        assert!(svg.contains(words), "{interface:?} {captions:?}: {svg}");
        assert!(!svg.contains("нормальний"), "{svg}");
    }
}

#[test]
fn the_scheme_has_a_card_per_object_and_a_line_between_ports() {
    let net = net();
    let picture = in_frame(|ctx| {
        let mut texts = Vec::new();
        let picture = Picture::capture(ctx, "objects", None, |p| texts = draw_cards(p, &net));
        picture.unwrap().with_texts(texts, true)
    });
    let svg = picture.svg(None);
    assert_eq!(svg.matches("font-weight=\"bold\"").count(), 2);
    assert!(svg.contains(">Object1</text>") && svg.contains(">Object2</text>"));
    // The shared place is a port of both cards, linked by one line.
    assert_eq!(svg.matches(">P1</text>").count(), 2);
    assert_eq!(svg.matches("<polyline").count(), 1);
}

#[test]
fn labels_above_the_nodes_and_titles_stay_inside_the_picture() {
    let picture = in_frame(|ctx| {
        let mut app = App::default();
        app.net = net();
        app.picture(ctx, "", None, true, true)
            .unwrap()
            .with_header(&["Title".into(), "a line".into()])
    });
    for text in &picture.texts {
        let b = text.bounds();
        assert!(b.min.x >= 0.0 && b.min.y >= 0.0, "{} at {:?}", text.text, b);
        assert!(b.max.x <= picture.size.x && b.max.y <= picture.size.y);
    }
    // The header is above every other text.
    let header = picture
        .texts
        .iter()
        .find(|t| t.text == "a line")
        .unwrap()
        .at
        .y;
    assert!(
        picture
            .texts
            .iter()
            .filter(|t| t.text != "Title" && t.text != "a line")
            .all(|t| t.bounds().min.y > header)
    );
    // An object's template follows its name in one line.
    assert!(
        picture.svg(None).contains("<tspan") || picture.texts.iter().all(|t| t.suffix.is_none())
    );
}

#[test]
fn several_pictures_go_into_folders_by_kind() {
    let picture = |name: &str, group| Picture {
        name: name.into(),
        size: Vec2::splat(10.0),
        shapes: Vec::new(),
        texts: Vec::new(),
        textbook: true,
        offset: Vec2::ZERO,
        group,
    };
    let root = Path::new("out");
    let paths: Vec<PathBuf> = layout(
        root,
        vec![
            picture("", Group::Net),
            picture("model", Group::Model),
            picture("objects", Group::Scheme),
            picture("Queue 1", Group::Object),
            picture("Queue", Group::Template),
        ],
        "png",
    )
    .into_iter()
    .map(|(p, _)| p)
    .collect();
    assert_eq!(
        paths,
        [
            root.join("petri-net.png"),
            root.join("petri-object-model.png"),
            root.join("object-links.png"),
            root.join("objects").join("Queue 1.png"),
            root.join("templates").join("Queue.png"),
        ]
    );
}

#[test]
fn the_petri_net_fuses_references_and_has_no_objects() {
    let model = net();
    let net = fused(&model);
    assert!(net.objects.is_empty());
    assert!(
        net.places
            .iter()
            .all(|p| p.reference.is_none() && p.object.is_none())
    );
    assert_eq!(net.places.len(), model.places.len() - 1);
    assert_eq!(net.arcs.len(), model.arcs.len());
    // The producer's and the consumer's arcs meet at the one place.
    let shared = model.resolve(petri_core::PlaceId(0));
    assert_eq!(net.arcs.iter().filter(|a| a.place == shared).count(), 2);
}

#[test]
fn the_model_shows_links_between_objects() {
    let svg = |frames| {
        in_frame(|ctx| {
            let mut app = App::default();
            app.net = net();
            app.picture(ctx, "", None, true, frames).unwrap()
        })
        .svg(None)
    };
    // A dashed link line: many short segments.
    assert!(svg(true).matches("<line").count() > svg(false).matches("<line").count() + 3);
}

#[test]
fn file_names_lose_characters_windows_refuses() {
    assert_eq!(
        file_name(&["bank", "Cashier: 1"], "svg"),
        "bank - Cashier_ 1.svg"
    );
    assert_eq!(file_name(&["bank", ""], "png"), "bank.png");
    assert_eq!(file_name(&["", ""], "png"), "net.png");
}

#[test]
fn the_picture_of_the_net_has_the_bends_of_its_view() {
    let mut net = petri_core::Net::new("bends");
    let p = net.add_place("P", 1);
    let t = net.add_transition("T", 0);
    net.add_input(p, t, 1, "standard");
    net.arcs[0].bends.net = Some(vec![[-50.0, 40.0]]);
    assert!(fused(&net).arcs[0].bends.objects.is_empty());
    net.view = petri_core::View::Net;
    assert_eq!(fused(&net).arcs[0].bends.objects, [[-50.0, 40.0]]);
}

/// A viewer's font may be wider than the one measured: a number is held by its middle.
#[test]
fn the_number_of_a_dynamic_priority_is_in_the_middle_of_its_circle() {
    let svg = in_frame(|ctx| {
        let mut document = Net::new("N");
        let p = add_place(&mut document, Pos2::new(0.0, 0.0));
        let t = add_transition(&mut document, Pos2::new(200.0, 0.0));
        connect(&mut document, p, t, "dynamic-priority");
        document.arcs[0].weight = -5;
        let pictures = App::default().draw_pictures(ctx, &document, &Settings::default(), None);
        pictures[0].svg(None)
    });
    let of = |line: &str, field: &str| -> f32 {
        let from = line.split_once(&format!(" {field}=\"")).unwrap().1;
        from.split_once('"').unwrap().0.parse().unwrap()
    };
    let lines: Vec<&str> = svg.lines().collect();
    let at = (lines.iter().position(|l| l.contains("−5</text>"))).unwrap();
    assert!(lines[at].contains("text-anchor=\"middle\""));
    assert!((of(lines[at], "x") - of(lines[at - 1], "cx")).abs() < 0.5);
}

/// The style of a single crossing is of its view: the picture of the net has that of the net.
#[test]
fn single_crossings_are_exported_as_chosen_unless_told_otherwise() {
    use petri_core::{CrossingStyle, View};
    let mut net = Net::new("crossing");
    for (y, z) in [(0.0, 100.0), (100.0, 0.0)] {
        let p = add_place(&mut net, Pos2::new(0.0, y));
        let t = add_transition(&mut net, Pos2::new(200.0, z));
        connect(&mut net, p, t, "standard");
    }
    let mut lines = [0, 1].map(|i| petri_core::LineId::from(&net.arcs[i]));
    lines.sort_unstable();
    let picture = |net: &Net, crossings, all_crossings| {
        let settings = Settings {
            crossings: Some(crossings),
            all_crossings,
            ..Settings::default()
        };
        in_frame(|ctx| App::default().draw_pictures(ctx, net, &settings, None)[0].svg(None))
    };
    let hops = picture(&net, CrossingStyle::Hops, false);
    let plain = picture(&net, CrossingStyle::Plain, false);
    assert_ne!(hops, plain);
    net.view = View::Net;
    net.set_crossing(lines, 0, Some(CrossingStyle::Hops));
    net.view = View::Objects;
    assert_eq!(picture(&net, CrossingStyle::Plain, false), hops);
    assert_eq!(picture(&net, CrossingStyle::Plain, true), plain);
    // That of another view is not of this one.
    net.crossings[0].view = View::Objects;
    assert_eq!(picture(&net, CrossingStyle::Plain, false), plain);
}
