//! Saving, with a question first when a Petri-object model is not one yet: some of its places
//! and transitions are in no Petri object.

use eframe::egui::{self, Key, RichText, Vec2};
use petri_core::{Net, View};

use crate::app::{App, Mode, Pending};
use crate::diagram::{self, Node, Selection};
use crate::i18n::{tr, trf};

/// A save waiting for an answer.
#[derive(Debug, Clone)]
pub(crate) struct Draft {
    /// Save as: ask for the file.
    pick: bool,
    /// What to do once saved.
    then: Option<Pending>,
}

/// What was pressed in the question.
enum Choice {
    Show,
    Save,
    Cancel,
}

const WIDTH: f32 = 420.0;
/// The names shown; more are counted.
const NAMES: usize = 12;

/// The places and transitions in no Petri object, in a document that is a Petri-object model.
pub(crate) fn loose(document: &Net) -> Vec<Node> {
    if !document.has_view(View::Objects) {
        return Vec::new();
    }
    diagram::nodes(document)
        .filter(|n| n.object(document).is_none())
        .collect()
}

/// The names of `nodes`, the first of them if they are many.
fn names(net: &Net, nodes: &[Node]) -> String {
    let mut names: Vec<&str> = (nodes.iter().take(NAMES)).map(|n| n.name(net)).collect();
    let more = trf!("and {n} more", n = nodes.len().saturating_sub(NAMES));
    if nodes.len() > NAMES {
        names.push(&more);
    }
    names.join(", ")
}

impl App {
    /// A warning in the bottom left corner of the canvas while something is in no Petri object:
    /// how much; a click shows what. Whether it was clicked.
    pub(crate) fn loose_sign(&mut self, ui: &mut egui::Ui, canvas: egui::Rect) -> bool {
        // A template is an object itself: its nodes need no other. A run is not to be left.
        if self.tab.is_some() || self.mode != Mode::Edit {
            return false;
        }
        let nodes = loose(&self.net);
        if nodes.is_empty() {
            return false;
        }
        let sign = crate::tools_ui::floating(
            ui,
            canvas,
            egui::Align2::LEFT_BOTTOM,
            &nodes.len().to_string(),
            crate::tools_ui::paint_warning,
        )
        .on_hover_text(trf!(
            "In no Petri object: {names}. Click to select them",
            names = names(&self.net, &nodes)
        ));
        if sign.clicked() {
            self.show_loose();
        }
        sign.clicked()
    }

    /// Saves the document (to a file to be picked if `pick`) and goes on with `then`; asks first
    /// if something is in no Petri object.
    pub(crate) fn request_save(&mut self, ctx: &egui::Context, pick: bool, then: Option<Pending>) {
        let draft = Draft { pick, then };
        if loose(&self.document()).is_empty() {
            self.finish_save(ctx, draft);
        } else {
            self.draft = Some(draft);
        }
    }

    fn finish_save(&mut self, ctx: &egui::Context, draft: Draft) {
        let saved = if draft.pick {
            self.save_as()
        } else {
            self.save()
        };
        if saved && let Some(then) = draft.then {
            self.perform(ctx, then);
        }
    }

    pub(crate) fn draft_window(&mut self, ctx: &egui::Context) {
        let Some(draft) = self.draft.clone() else {
            return;
        };
        let document = self.document();
        let nodes = loose(&document);
        let names = names(&document, &nodes);
        let mut choice = None;
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(20)
            .corner_radius(12);
        egui::Modal::new(egui::Id::unique("draft"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.label(
                    RichText::new(tr("Not everything is in Petri objects"))
                        .size(18.0)
                        .strong(),
                );
                ui.add_space(8.0);
                ui.label(tr(
                    "In a Petri-object model every place and transition belongs to an object. \
                     In none are:",
                ));
                ui.add_space(4.0);
                ui.label(RichText::new(names).strong());
                ui.add_space(16.0);
                let layout = egui::Layout::right_to_left(egui::Align::Center);
                let row = Vec2::new(WIDTH, crate::new_ui::BUTTON);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    if ui
                        .add(crate::new_ui::main_button(ui, tr("Show them")))
                        .on_hover_text(tr("Select them, to put them into objects (Ctrl+G)"))
                        .clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        choice = Some(Choice::Show);
                    }
                    let button =
                        |text| egui::Button::new(text).min_size(crate::new_ui::BUTTON_SIZE);
                    if ui
                        .add(button(tr("Save as a draft")))
                        .on_hover_text(tr("Save it as it is, to finish it later"))
                        .clicked()
                    {
                        choice = Some(Choice::Save);
                    }
                    if ui.add(button(tr("Cancel"))).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        choice = Some(Choice::Cancel);
                    }
                });
            });
        let Some(choice) = choice else {
            return;
        };
        self.draft = None;
        match choice {
            Choice::Show => self.show_loose(),
            Choice::Save => self.finish_save(ctx, draft),
            Choice::Cancel => {}
        }
    }

    /// Selects what is in no Petri object, in the view of the objects.
    fn show_loose(&mut self) {
        self.set_mode(Mode::Edit);
        self.open_tab(None);
        self.show_view(View::Objects);
        self.selection = (loose(&self.net).into_iter())
            .map(Selection::Node)
            .collect();
        self.fit_requested = true;
        self.info(tr(
            "Selected: what is in no Petri object. Ctrl+G puts it into a new one.",
        ));
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Pos2;

    use super::*;
    use crate::diagram::{add_place, add_transition, connect};

    fn frame(app: &mut App, ctx: &egui::Context, key: Key) {
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.draft_window(ui.ctx()));
        output.textures_delta.clear();
    }

    /// A place and a transition with arcs both ways, saved in `file`, as a document of `view`.
    fn app(view: View, file: &std::path::Path) -> App {
        let mut app = App::default();
        app.net.views = vec![view];
        app.net.view = view;
        let p = add_place(&mut app.net, Pos2::ZERO);
        let t = add_transition(&mut app.net, Pos2::new(100.0, 0.0));
        connect(&mut app.net, p, t, "standard");
        connect(&mut app.net, t, p, "standard");
        app.save_file(file.to_owned()).unwrap();
        app.net.name = "Changed".into();
        app
    }

    #[test]
    fn a_model_with_nodes_in_no_object_is_asked_about_before_saving() {
        let file = std::env::temp_dir().join(format!("petri-draft-{}.pnml", std::process::id()));
        let ctx = egui::Context::default();
        let mut model = app(View::Objects, &file);
        model.request_save(&ctx, false, None);
        assert!(model.draft.is_some() && model.unsaved());
        frame(&mut model, &ctx, Key::Escape);
        assert!(model.draft.is_none() && model.unsaved());

        // Shown, they are selected, ready to be put into an object; then it saves at once.
        model.request_save(&ctx, false, None);
        frame(&mut model, &ctx, Key::Enter);
        assert!(model.draft.is_none() && model.unsaved());
        assert_eq!(model.selection.len(), 2);
        model.make_object();
        model.request_save(&ctx, false, None);
        assert!(model.draft.is_none() && !model.unsaved());

        // A plain Petri net has no objects to ask about.
        let mut plain = app(View::Net, &file);
        plain.request_save(&ctx, false, None);
        assert!(plain.draft.is_none() && !plain.unsaved());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn saved_as_a_draft_it_goes_on_with_what_was_asked() {
        let file = std::env::temp_dir().join(format!("petri-draft2-{}.pnml", std::process::id()));
        let ctx = egui::Context::default();
        let mut model = app(View::Objects, &file);
        let new = Pending::OpenPath(file.clone());
        model.request_save(&ctx, false, Some(new));
        let draft = model.draft.take().unwrap();
        model.finish_save(&ctx, draft);
        assert!(!model.unsaved());
        assert_eq!(model.net.name, "Changed");
        std::fs::remove_file(file).unwrap();
    }
}
