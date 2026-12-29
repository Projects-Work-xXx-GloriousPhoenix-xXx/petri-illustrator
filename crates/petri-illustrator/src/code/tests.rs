//! Tests of [`super`].

use super::Shown;
use super::writer::function;
use crate::app::App;
use crate::diagram::Selection;
use eframe::egui;
use petri_core::{Delay, Net, ObjectId, Parameter, ParameterTarget, Symbol, Template};

/// The code of [`model`], as it was generated: compiled here, so that it is known to be Rust.
#[allow(clippy::all, dead_code, unreachable_pub)]
mod example {
    pub(super) mod numbers {
        include!("../code_example_numbers.rs");
    }
    pub(super) mod colours {
        include!("../code_example_colours.rs");
    }
    pub(super) mod whole {
        include!("../code_example_net.rs");
    }
    pub(super) mod source {
        include!("../code_example_source.rs");
    }
    pub(super) mod desk {
        include!("../code_example_desk.rs");
    }
}

/// A source and a desk ×3 with a cashier in it; every kind of arc and field.
fn model() -> Net {
    let mut net = Net::new("Shop");
    let source = net.add_object("Source", 0);
    let desk = net.add_object("Service desk", 3);
    let cashier = net.add_object("Цех \"1\"", 1);
    net[desk].count = 3;
    net[cashier].parent = Some(desk);
    let queue = net.add_place("Queue", 4);
    net[queue].object = Some(source);
    let on = net.add_place("On", 2);
    let done = net.add_place("Оброблено", 0);
    let taken = net.add_place("", 0);
    let paid = net.add_place("in", 0);
    net[taken].reference = Some(queue);
    net[paid].reference = Some(done);
    for p in [on, done, taken] {
        net[p].object = Some(desk);
    }
    net[paid].object = Some(cashier);
    net.symbols = [("mean time", 5.0), ("n", 2.0)]
        .map(|(name, value)| Symbol {
            name: name.into(),
            value,
        })
        .into();

    let arrive = net.add_transition("Arrive", 0);
    net[arrive].object = Some(source);
    net[arrive].delay = Delay::Exponential { mean: 1.0 };
    net.add_output(arrive, queue, 1);
    let serve = net.add_transition("Serve", 1);
    net[serve].object = Some(desk);
    net[serve].delay = Delay::Uniform {
        mean: 5.0,
        spread: 1.5,
    };
    net[serve].symbols.delay = Some("mean time".into());
    net[serve].channels = Some(2);
    net[serve].symbols.channels = Some("n".into());
    net.add_input(taken, serve, 1, "standard");
    net.add_input(on, serve, 1, "hold");
    net.add_output(serve, done, 2);
    let last = net.arcs.len() - 1;
    net.arcs[last].weight_symbol = Some("n".into());
    let pay = net.add_transition("Pay", 0);
    net[pay].object = Some(cashier);
    net[pay].delay = Delay::Empirical {
        points: vec![[0.0, 0.0], [2.0, 1.0]],
    };
    net[pay].probability = 0.5;
    net.add_input(paid, pay, 1, "standard");
    net.add_input(paid, pay, 5, "inhibitor");
    net
}

fn check(name: &str, code: &str, kept: &str) {
    if std::env::var_os("UPDATE_CODE_EXAMPLES").is_some() {
        let path = format!("{}/src/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(path, code).unwrap();
        return;
    }
    assert_eq!(code, kept.replace("\r\n", "\n"), "{name}");
}

/// The files are what is generated; to write them anew after a change of the generator, run
/// the test with `UPDATE_CODE_EXAMPLES=1`.
#[test]
fn the_examples_are_the_code_of_the_model() {
    let net = model();
    let of = |o| function(&net, o);
    check(
        "code_example_net.rs",
        &of(None),
        include_str!("../code_example_net.rs"),
    );
    check(
        "code_example_source.rs",
        &of(Some(ObjectId(0))),
        include_str!("../code_example_source.rs"),
    );
    check(
        "code_example_desk.rs",
        &of(Some(ObjectId(1))),
        include_str!("../code_example_desk.rs"),
    );
}

/// The net without its symbols, whose values are in it.
fn plain() -> Net {
    let mut net = model();
    net.symbols.clear();
    for t in &mut net.transitions {
        t.symbols = petri_core::TransitionSymbols::default();
    }
    for a in &mut net.arcs {
        a.weight_symbol = None;
    }
    net
}

#[test]
fn the_code_builds_the_same_net() {
    assert_eq!(example::whole::create_shop(5.0, 2.0), plain());
    // The objects one by one, joined by the place the one gives to the other.
    let mut net = Net::new("Shop");
    let source = example::source::create_source(&mut net);
    let desk = example::desk::create_service_desk(&mut net, source.queue, 5.0, 2.0);
    assert_eq!(net[desk.serve].channels, Some(2));
    assert_eq!(net[desk.цех_1].parent, Some(desk.object));
    assert_eq!(net, plain());
}

#[test]
fn parameters_of_the_template_are_arguments() {
    let mut net = Net::new("n");
    let desk = net.add_object("Net", 0);
    let on = net.add_place("type", 1);
    let serve = net.add_transition("2 go", 0);
    net[on].object = Some(desk);
    net[on].role = Some(4);
    net[serve].object = Some(desk);
    net[serve].role = Some(7);
    net.templates.push(Template {
        name: "Desk".into(),
        net: Net::new("Desk"),
        inputs: Vec::new(),
        parameters: [
            ("Mean", ParameterTarget::Delay { transition: 7 }),
            ("On", ParameterTarget::Tokens { place: 4 }),
        ]
        .map(|(name, target)| Parameter {
            name: name.into(),
            target,
            objects: Vec::new(),
        })
        .into(),
    });
    net[desk].template = Some("Desk".into());
    let code = function(&net, Some(desk));
    // Names that Rust or the imports have are changed.
    for part in [
        "-> ObjectNet {",
        "on: u64",
        "mean: f64",
        "let type_2 = net.add_place(\"type\", on);",
        "let transition_2_go = ",
        ".delay = Delay::Constant { value: mean };",
    ] {
        assert!(code.contains(part), "{part} in {code}");
    }
}

#[test]
fn the_window_opens_for_the_object_selected() {
    let mut app = App::default();
    app.net = model();
    let object = Some(ObjectId(1));
    app.selection = [Selection::Object(ObjectId(1))].into();
    app.open_code();
    assert_eq!(app.code, Some(Shown { object }));
    app.selection.clear();
    app.open_code();
    assert_eq!(app.code, Some(Shown { object: None }));
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.code_window(ui.ctx()));
    output.textures_delta.clear();
    assert!(app.code.is_some(), "it stays open");
}

#[test]
fn coloured_tokens_are_in_the_code() {
    use petri_core::{ColourValues, Rgb, TokenColour};
    let mut net = Net::new("Shop");
    net.colours.push(TokenColour {
        name: "red".into(),
        color: Rgb([255, 0, 9]),
    });
    let queue = net.add_place("Queue", 0);
    let serve = net.add_transition("Serve", 0);
    net[queue].coloured = [("red".into(), 3)].into();
    net[serve].by_colour = [(
        "red".into(),
        ColourValues {
            delay: Some(Delay::Empirical {
                points: vec![[0.0, 0.0], [2.0, 1.0]],
            }),
            priority: Some(1),
        },
    )]
    .into();
    net.add_input(queue, serve, 1, "standard");
    net.arcs[0].colours.any = true;
    net.add_output(serve, queue, 0);
    net.arcs[1].colours.of = [("red".into(), 2)].into();
    check(
        "code_example_colours.rs",
        &function(&net, None),
        include_str!("../code_example_colours.rs"),
    );
    if std::env::var_os("UPDATE_CODE_EXAMPLES").is_none() {
        assert_eq!(example::colours::create_shop(), net);
    }
}

#[test]
fn numbers_of_tokens_are_in_the_code() {
    use petri_core::{NumberSource, Numbers, PerUnit, TakenFirst};
    let mut net = Net::new("Mail");
    let queue = net.add_place("Queue", 2);
    let sent = net.add_place("Sent", 0);
    let send = net.add_transition("Send", 0);
    net[queue].numbers = Some(Numbers {
        first: TakenFirst::Smallest,
        initial: vec![500.0, 0.5],
    });
    net[sent].numbers = Some(Numbers::default());
    net[send].per_unit = Some(PerUnit {
        factor: 2.0,
        of: Some(queue),
    });
    net.add_input(queue, send, 1, "standard");
    net.add_output(send, sent, 1);
    net.arcs[1].number = Some(NumberSource::Of(queue));
    net.add_output(send, queue, 1);
    net.arcs[2].number = Some(NumberSource::Law(Delay::Exponential { mean: 9.0 }));
    check(
        "code_example_numbers.rs",
        &function(&net, None),
        include_str!("../code_example_numbers.rs"),
    );
    if std::env::var_os("UPDATE_CODE_EXAMPLES").is_none() {
        assert_eq!(example::numbers::create_mail(), net);
    }
}
