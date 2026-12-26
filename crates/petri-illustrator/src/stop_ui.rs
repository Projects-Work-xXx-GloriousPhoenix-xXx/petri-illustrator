//! The condition a run is wound on to: its editor in the panel of the Simulation mode.

use crate::i18n::{tr, trf};
use eframe::egui::{self, Stroke, Vec2};
use petri_core::{
    Condition, Direction, Group, Net, OfColour, PlaceId, Quantity, Sign, Test, TokenColour,
    TransitionId,
};

use crate::token_colours::choose_of_colour;

use crate::tools_ui::{
    action_button, dropdown, field, number, paint_cross, paint_step, quiet_button, quiet_icon,
    section_heading,
};
use crate::tree_ui::names;

/// What can be chosen in a comparison, with what it is called.
struct Choices {
    places: Vec<(PlaceId, String)>,
    transitions: Vec<(TransitionId, String)>,
    colours: Vec<TokenColour>,
    /// The transitions that fire with tokens of one colour or another.
    of_colours: Vec<TransitionId>,
}

fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

impl Choices {
    fn new(net: &Net) -> Self {
        let places: Vec<PlaceId> = (0..net.places.len())
            .filter(|&i| net.places[i].reference.is_none())
            .map(|i| PlaceId(id(i)))
            .collect();
        let place_names = names(
            places
                .iter()
                .map(|&p| net.place_name(p).to_owned())
                .collect(),
            places
                .iter()
                .map(|&p| net.qualified_place_name(p))
                .collect(),
        );
        let transitions: Vec<TransitionId> = (0..net.transitions.len())
            .map(|i| TransitionId(id(i)))
            .collect();
        let transition_names = names(
            net.transitions.iter().map(|t| t.name.clone()).collect(),
            transitions
                .iter()
                .map(|&t| net.qualified_transition_name(t))
                .collect(),
        );
        let of_colours = (net.arcs.iter())
            .filter(|a| a.direction == Direction::Input && a.colours.any)
            .map(|a| a.transition)
            .collect();
        Self {
            colours: net.colours.clone(),
            of_colours,
            places: places.into_iter().zip(place_names).collect(),
            transitions: transitions.into_iter().zip(transition_names).collect(),
        }
    }

    fn name(&self, what: Quantity) -> String {
        let found = match what {
            Quantity::Unset => None,
            Quantity::Time => return tr("Time").to_owned(),
            Quantity::Tokens(p) => (self.places.iter())
                .find(|(id, _)| *id == p)
                .map(|(_, name)| name.clone()),
            Quantity::Ended(t) => (self.transitions.iter())
                .find(|(id, _)| *id == t)
                .map(|(_, name)| trf!("{name}: ended", name)),
        };
        found.unwrap_or_else(|| tr("Choose…").to_owned())
    }

    /// Whether `what` may be asked of one colour.
    fn by_colour(&self, what: Quantity) -> bool {
        !self.colours.is_empty()
            && match what {
                Quantity::Tokens(_) => true,
                Quantity::Ended(t) => self.of_colours.contains(&t),
                Quantity::Unset | Quantity::Time => false,
            }
    }

    fn pick(&self, ui: &mut egui::Ui, salt: egui::Id, what: &mut Quantity) {
        field(ui, |ui| {
            dropdown(salt)
                .width(112.0)
                .truncate()
                .selected_text(self.name(*what))
                .show_ui(ui, |ui| {
                    ui.selectable_value(what, Quantity::Time, tr("Time"));
                    ui.weak(tr("Tokens in a place"));
                    for (p, name) in &self.places {
                        ui.selectable_value(what, Quantity::Tokens(*p), name);
                    }
                    ui.weak(tr("Ended firings of a transition"));
                    for (t, name) in &self.transitions {
                        let text = trf!("{name}: ended", name);
                        ui.selectable_value(what, Quantity::Ended(*t), text);
                    }
                })
                .response
                .on_hover_text(self.name(*what));
        });
    }
}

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

/// The rows of `group`; `value` gives the quantities in a run.
fn rows(
    ui: &mut egui::Ui,
    salt: egui::Id,
    group: &mut Group,
    choices: &Choices,
    value: Option<&dyn Fn(&Test) -> f64>,
) {
    let mut gone = None;
    for (i, condition) in group.of.iter_mut().enumerate() {
        let salt = salt.with(i);
        let on = value.map(|value| condition.holds(value));
        match condition {
            Condition::Test(test) => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    lamp(ui, on);
                    choices.pick(ui, salt.with("what"), &mut test.what);
                    if choices.by_colour(test.what) {
                        let salt = salt.with("colour");
                        choose_of_colour(ui, salt, &mut test.colour, &choices.colours);
                    } else {
                        test.colour = OfColour::All;
                    }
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
                    let whole = test.what != Quantity::Time;
                    if whole && test.what != Quantity::Unset {
                        test.value = test.value.round();
                    }
                    let mut value = egui::DragValue::new(&mut test.value).range(0.0..=f64::MAX);
                    value = if whole {
                        value.speed(0.1).max_decimals(0)
                    } else {
                        value.speed(1.0)
                    };
                    number(ui, value);
                    if quiet_icon(ui, paint_cross, tr("Remove")).clicked() {
                        gone = Some(i);
                    }
                });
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
    value: Option<&dyn Fn(&Test) -> f64>,
    running: bool,
) -> bool {
    section_heading(
        ui,
        tr("Wind to a condition"),
        tr(
            "Runs at full speed and stops as soon as the condition comes true: tokens in places, \
             ended firings of transitions, the time. States that last no time count too. Wind \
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
        let row = |what, sign, value| {
            Condition::Test(Test {
                what,
                sign,
                value,
                ..Test::default()
            })
        };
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
        let inner = Group {
            any: true,
            of: vec![Condition::Test(Test::default())],
        };
        net.stop_when.of = vec![
            Condition::Test(Test {
                what: Quantity::Tokens(PlaceId(0)),
                sign: Sign::Equal,
                value: 2.0,
                ..Test::default()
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
