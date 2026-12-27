//! The condition a run is wound on to: its editor in the panel of the Simulation mode.

use crate::i18n::{tr, trf};
use eframe::egui::{self, Stroke, Vec2};
use petri_core::{Condition, Group, Measure, Net, Quantity, Sign, Test};

mod choices;
use choices::Choices;

use crate::tools_ui::{
    action_button, dropdown, field, number, paint_cross, paint_step, paint_swap, quiet_button,
    quiet_icon, section_heading,
};

/// `condition` with reference places replaced by the places they stand for.
pub(crate) fn resolved(net: &Net) -> Group {
    let mut condition = net.stop_when.clone();
    condition.change(&mut |what| match what {
        Quantity::Tokens(p) => Quantity::Tokens(net.resolve(p)),
        other => other,
    });
    condition
}

/// A dot: filled where the condition is true now. Only in a run.
fn lamp(ui: &mut egui::Ui, on: Option<bool>) {
    let Some(on) = on else {
        return;
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
    let green = egui::Color32::from_rgb(60, 170, 100);
    if on {
        ui.painter().circle_filled(rect.center(), 4.0, green);
    } else {
        let line = Stroke::new(1.0, ui.visuals().weak_text_color());
        ui.painter().circle_stroke(rect.center(), 4.0, line);
    }
    response.on_hover_text(if on {
        tr("True now")
    } else {
        tr("Not true now")
    });
}

/// The number a comparison is with.
fn amount(ui: &mut egui::Ui, test: &mut Test) {
    let whole = test.left.what != Quantity::Time;
    if whole && test.left.what != Quantity::Unset {
        test.value = test.value.round();
    }
    let value = egui::DragValue::new(&mut test.value).range(0.0..=f64::MAX);
    let value = if whole {
        (value.speed(0.1).max_decimals(0)).custom_parser(crate::numbers::parse_count)
    } else {
        value.speed(1.0)
    };
    number(ui, value);
}

/// The button that puts another place or transition in place of the number, or a number back.
fn swap(ui: &mut egui::Ui, two: bool) -> bool {
    let hint = if two {
        tr("Compare with a number")
    } else {
        tr("Compare with another place or transition, not with a number")
    };
    let button = quiet_icon(ui, paint_swap, hint);
    button.on_hover_text(hint).clicked()
}

/// Which comparison is open to be changed; the others are lines of text.
fn opened() -> egui::Id {
    egui::Id::unique("stop-when-open")
}

fn open(ui: &egui::Ui, row: Option<egui::Id>) {
    ui.data_mut(|d| match row {
        Some(row) => {
            d.insert_temp(opened(), row);
        }
        None => d.remove::<egui::Id>(opened()),
    });
}

/// A comparison as a line of text. Returns whether it was clicked, to be changed.
fn line(ui: &mut egui::Ui, test: &Test, choices: &Choices) -> bool {
    let right = match &test.than {
        Some(side) => choices.text(side),
        None => test.value.to_string(),
    };
    let text = format!(
        "{} {} {right}",
        choices.text(&test.left),
        test.sign.symbol()
    );
    // Room for the cross after it.
    let room = ui.available_width() - ui.spacing().interact_size.y - ui.spacing().item_spacing.x;
    let label = egui::Button::selectable(false, text.as_str()).truncate();
    ui.scope(|ui| {
        ui.set_max_width(room.max(60.0));
        ui.add(label)
    })
    .inner
    .on_hover_text(trf!("{text}. Click to change it.", text))
    .clicked()
}

/// The fields of a comparison, to change it.
fn fields(ui: &mut egui::Ui, salt: egui::Id, test: &mut Test, choices: &Choices) {
    let two = test.than.is_some();
    let left = two.then(|| choices.width(ui, &test.left));
    let right = test.than.as_ref().map(|side| choices.width(ui, side));
    choices.pick(ui, salt.with("what"), &mut test.left, left, true);
    field(ui, |ui| {
        dropdown(salt.with("sign"))
            .width(40.0)
            .selected_text(test.sign.symbol())
            .show_ui(ui, |ui| {
                for sign in Sign::ALL {
                    ui.selectable_value(&mut test.sign, sign, sign.symbol());
                }
            });
    });
    if let Some(side) = &mut test.than {
        choices.pick(ui, salt.with("than"), side, right, false);
    } else {
        amount(ui, test);
    }
    if test.left.what == Quantity::Time {
        // The time is compared with a number only.
        test.than = None;
    } else if swap(ui, two) {
        test.than = (!two).then(Measure::default);
    }
}

/// The rows of `group`; `value` gives the quantities in a run.
fn rows(
    ui: &mut egui::Ui,
    salt: egui::Id,
    group: &mut Group,
    choices: &Choices,
    value: Option<&dyn Fn(&Measure) -> f64>,
) {
    let mut gone = None;
    for (i, condition) in group.of.iter_mut().enumerate() {
        let salt = salt.with(i);
        let on = value.map(|value| condition.holds(value));
        match condition {
            Condition::Test(test) => {
                // One with nothing chosen yet is open anyway.
                let is_open = !choices.chosen(test)
                    || ui.data(|d| d.get_temp::<egui::Id>(opened())) == Some(salt);
                // Lists that drop down are outside the row, and a click there is not elsewhere.
                let lists = egui::Popup::is_any_open(ui.ctx());
                let row = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    lamp(ui, on);
                    if is_open {
                        let before = test.clone();
                        fields(ui, salt, test, choices);
                        if *test != before {
                            open(ui, Some(salt));
                        }
                    } else if line(ui, test, choices) {
                        open(ui, Some(salt));
                    }
                    if quiet_icon(ui, paint_cross, tr("Remove")).clicked() {
                        gone = Some(i);
                    }
                });
                if is_open && !lists && row.response.clicked_elsewhere() {
                    let ours = ui.data(|d| d.get_temp::<egui::Id>(opened())) == Some(salt);
                    if ours {
                        open(ui, None);
                    }
                }
            }
            Condition::Group(inner) => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    lamp(ui, on);
                    joined(ui, salt.with("any"), &mut inner.any);
                    if quiet_icon(ui, paint_cross, tr("Remove")).clicked() {
                        gone = Some(i);
                    }
                });
                ui.indent(salt, |ui| rows(ui, salt, inner, choices, value));
            }
        }
    }
    if let Some(i) = gone {
        group.of.remove(i);
        // The rows after it have moved up.
        open(ui, None);
    }
    ui.horizontal(|ui| {
        if quiet_button(ui, true, tr("+ Condition")).clicked() {
            group.of.push(Condition::Test(Test {
                value: 1.0,
                ..Test::default()
            }));
        }
        if quiet_button(ui, true, tr("+ Group"))
            .on_hover_text(tr(
                "Conditions in brackets, joined in the other way: A and (B or C)",
            ))
            .clicked()
        {
            group.of.push(Condition::Group(Group {
                any: !group.any,
                of: vec![Condition::Test(Test {
                    value: 1.0,
                    ..Test::default()
                })],
            }));
        }
    });
}

/// Whether all or any of a group's conditions must be true.
fn joined(ui: &mut egui::Ui, salt: egui::Id, any: &mut bool) {
    let text = |any| {
        if any {
            tr("any is true")
        } else {
            tr("all are true")
        }
    };
    field(ui, |ui| {
        dropdown(salt).selected_text(text(*any)).show_ui(ui, |ui| {
            for choice in [false, true] {
                ui.selectable_value(any, choice, text(choice));
            }
        });
    });
}

/// The editor of the net's condition. Returns whether to wind the run on to it.
pub(crate) fn editor(
    ui: &mut egui::Ui,
    net: &mut Net,
    value: Option<&dyn Fn(&Measure) -> f64>,
    running: bool,
) -> bool {
    section_heading(
        ui,
        tr("Wind to a condition"),
        tr(
            "Runs at full speed and stops as soon as the condition comes true: tokens in places, \
             firings of transitions ended or in progress, the time. States that last no time count too. Wind \
             again to go to the next time it comes true",
        ),
    );
    let choices = Choices::new(net);
    let salt = egui::Id::unique("stop-when");
    let mut condition = std::mem::take(&mut net.stop_when);
    if condition.of.len() > 1 {
        ui.horizontal(|ui| {
            ui.label(tr("Stop when"));
            joined(ui, salt.with("any"), &mut condition.any);
        });
    }
    rows(ui, salt, &mut condition, &choices, value);
    let mut wind = false;
    if !condition.is_empty() {
        let ready = condition.is_complete();
        let button = action_button(ui, ready && !running, true, tr("Wind"), paint_step);
        let button = if ready {
            button.on_hover_text(tr("On from here until the condition comes true"))
        } else {
            button.on_hover_text(tr("Choose what to compare in every row first"))
        };
        wind = button.clicked();
    }
    net.stop_when = condition;
    ui.separator();
    wind
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Mode};
    use petri_core::{PlaceId, TransitionId};

    /// A generator with a counter: a token more in `done` every time unit.
    #[test]
    fn the_run_is_wound_to_the_condition_and_on_to_the_next() {
        let mut app = App::default();
        let done = app.net.add_place("done", 0);
        let make = app.net.add_transition("make", 0);
        app.net.transitions[0].delay = petri_core::Delay::Constant { value: 1.0 };
        app.net.transitions[0].channels = Some(1);
        app.net.add_output(make, done, 1);
        app.set_mode(Mode::Simulate);
        app.sim.end = 10.0;
        let row = |what, sign, value| Condition::Test(Test::new(what, sign, value));
        app.net.stop_when.of = vec![row(Quantity::Tokens(done), Sign::AtLeast, 3.0)];
        let registry = petri_core::ArcKindRegistry::with_builtins();
        let wind = |app: &mut App| {
            app.sim.wind(&app.net, &registry).unwrap();
            while !app.sim.tick(&app.net, &registry, 0.0).unwrap() {}
            assert!(!app.sim.is_running());
            let tokens = app.sim.marking().unwrap().as_slice()[0];
            (tokens, app.sim.take_outcome().unwrap())
        };
        let (tokens, said) = wind(&mut app);
        assert_eq!(tokens, 3);
        assert!(said.contains("3.000"), "{said}");
        app.net.stop_when = Group {
            any: true,
            of: vec![
                row(Quantity::Ended(make), Sign::Equal, 5.0),
                row(Quantity::Tokens(done), Sign::Equal, 8.0),
            ],
        };
        assert_eq!(wind(&mut app).0, 5);
        assert_eq!(wind(&mut app).0, 8);
        let (tokens, said) = wind(&mut app);
        assert_eq!(tokens, 10);
        assert!(said.contains("did not"), "{said}");
    }

    #[test]
    fn the_editor_shows_groups_and_waits_for_a_choice() {
        let ctx = egui::Context::default();
        let mut net = Net::new("n");
        net.add_place("P", 0);
        net.add_transition("T", 0);
        let inner = Group {
            any: true,
            of: vec![Condition::Test(Test::default())],
        };
        net.stop_when.of = vec![
            Condition::Test(Test::new(Quantity::Tokens(PlaceId(0)), Sign::Equal, 2.0)),
            Condition::Test(Test {
                than: Some(Measure::new(Quantity::Firing(TransitionId(0)))),
                ..Test::new(Quantity::Tokens(PlaceId(0)), Sign::Less, 0.0)
            }),
            Condition::Group(inner),
        ];
        let before = net.clone();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(!editor(ui, &mut net, Some(&|_| 2.0), false));
        });
        output.textures_delta.clear();
        assert_eq!(net, before, "looking changes nothing");
        assert!(!net.stop_when.is_complete());
        // A choice whose place is gone is to be made again.
        assert_eq!(Choices::new(&net).name(Quantity::Tokens(PlaceId(0))), "P");
        assert_eq!(
            Choices::new(&net).name(Quantity::Tokens(PlaceId(7))),
            "Choose…"
        );
    }

    /// The texts of a frame, with where they are.
    fn texts(shape: &egui::Shape, into: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(t) => {
                into.push((
                    t.galley.text().to_owned(),
                    t.visual_bounding_rect().center(),
                ));
            }
            egui::Shape::Vec(all) => all.iter().for_each(|s| texts(s, into)),
            // A box round a widget that took the place of another.
            egui::Shape::Rect(r) if r.stroke.color == egui::Color32::RED => {
                into.push(("red box".to_owned(), r.rect.center()));
            }
            _ => {}
        }
    }

    #[test]
    fn a_number_is_changed_for_another_place_with_no_list_drawn_twice() {
        let ctx = egui::Context::default();
        let mut net = Net::new("n");
        net.add_place("P", 0);
        let test = Test::new(Quantity::Tokens(PlaceId(0)), Sign::Equal, 77.0);
        net.stop_when.of = vec![Condition::Test(test)];
        let frame = |net: &mut Net, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                editor(ui, net, None, false);
            });
            output.textures_delta.clear();
            let mut seen = Vec::new();
            for clipped in &output.shapes {
                texts(&clipped.shape, &mut seen);
            }
            // What egui warns of in red over the widgets, in a debug build.
            let warned = |text: &str| text.contains("use of") || text == "red box";
            let clash = seen.iter().find(|(text, _)| warned(text));
            assert_eq!(clash, None);
            seen
        };
        let click = |net: &mut Net, at: egui::Pos2| {
            frame(net, vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false] {
                let button = egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(net, vec![button]);
            }
            frame(net, Vec::new());
            frame(net, Vec::new())
        };
        let far = egui::pos2(900.0, 900.0);
        let shown = click(&mut net, far);
        // A line of text until it is clicked.
        let line = shown.iter().find(|(text, _)| text == "P = 77").unwrap().1;
        let opened = click(&mut net, line);
        let number = opened.iter().find(|(text, _)| text == "77").unwrap().1;
        // The button has no text: it is to the right of the number.
        let row = click(&mut net, number + Vec2::new(38.0, 0.0));
        assert!(row.iter().all(|(text, _)| text != "77"), "{row:?}");
        let side = row.iter().find(|(text, _)| text == "Choose…").unwrap().1;
        let list = click(&mut net, side);
        let place = list.iter().rfind(|(text, _)| text == "P").unwrap().1;
        click(&mut net, place);
        let Condition::Test(test) = &net.stop_when.of[0] else {
            panic!("a comparison");
        };
        assert_eq!(test.than, Some(Measure::new(Quantity::Tokens(PlaceId(0)))));
        let closed = click(&mut net, far);
        assert!(closed.iter().any(|(text, _)| text == "P = P"), "{closed:?}");
    }
}
