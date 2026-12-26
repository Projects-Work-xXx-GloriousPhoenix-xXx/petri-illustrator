//! The condition a run is wound on to: its editor in the panel of the Simulation mode.

use crate::i18n::tr;
use eframe::egui::{self, Stroke, Vec2};
use petri_core::{Condition, Group, Measure, Net, Quantity, Sign, Test};

mod choices;
use choices::Choices;

use crate::tools_ui::{
    action_button, dropdown, field, number, paint_cross, paint_step, quiet_button, quiet_icon,
    section_heading,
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
                // As the row was when it began: a choice made in it shows from the next frame on,
                // so that no list is drawn twice.
                let two = test.than.is_some();
                let mut below = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    lamp(ui, on);
                    let widths = choices.widths(ui, test);
                    below = two && widths.is_none();
                    let [left, right] = widths.map_or([None; 2], |w| w.map(Some));
                    choices.pick(ui, salt.with("what"), &mut test.left, left);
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
                    if test.left.what == Quantity::Time {
                        test.than = None;
                    }
                    if !two {
                        amount(ui, test);
                    }
                    if !below && test.left.what != Quantity::Time {
                        choices.pick_other(ui, salt.with("than"), &mut test.than, right);
                    }
                    if quiet_icon(ui, paint_cross, tr("Remove")).clicked() {
                        gone = Some(i);
                    }
                });
                if below && test.left.what != Quantity::Time {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.add_space(24.0);
                        choices.pick_other(ui, salt.with("than"), &mut test.than, None);
                    });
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
}
