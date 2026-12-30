//! The Help menu: keyboard shortcuts, a short guide, links to the project and About.

use crate::i18n::{tr, trf};
use eframe::egui;

use crate::app::App;

/// The repository, from the package.
pub(crate) const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// A window of the Help menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Help {
    Shortcuts,
    Guide,
    About,
}

impl Help {
    fn title(self) -> &'static str {
        match self {
            Self::Shortcuts => tr("Keyboard and mouse"),
            Self::Guide => tr("How to work"),
            Self::About => tr("About Petri Illustrator"),
        }
    }
}

/// The keys and gestures, by section: what to press, what it does.
pub(crate) const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "Modes",
        &[
            ("Shift+E", "Edit"),
            ("Shift+T", "Token game"),
            ("Shift+S", "Simulation"),
        ],
    ),
    (
        "Tools (Edit mode)",
        &[
            ("V", "Select"),
            ("P", "Place: click on empty space to add one"),
            ("T", "Transition"),
            ("A", "Arc: drag from a place to a transition or back"),
            ("Hold A", "Wheel of arc kinds: release over one to take it"),
            ("Esc", "Drop the arc being drawn and the selection"),
        ],
    ),
    (
        "Selection",
        &[
            ("Click, Ctrl+click", "Select one; add or remove one"),
            ("Drag on empty space", "Selection box (Ctrl adds)"),
            ("Ctrl+A", "Select everything"),
            ("Del, Backspace", "Delete the selection"),
            (
                "R",
                "Turn the selected transitions; reverse the arcs, if only arcs are selected",
            ),
            (
                "+, −",
                "One token more or less in the selected places; one more or less in the weight, if only arcs are selected",
            ),
            ("Alt while dragging", "Move off the grid"),
            (
                "Drag an edge or a corner",
                "Stretch the box of the selected folded object",
            ),
        ],
    ),
    (
        "Editing",
        &[
            (
                "Ctrl+C, Ctrl+X, Ctrl+V",
                "Copy, cut, paste under the pointer",
            ),
            ("Ctrl+D", "Duplicate"),
            ("Ctrl+G", "Make a Petri object of the selection"),
            ("Ctrl+L", "Arrange the net"),
            ("Ctrl+Z", "Undo"),
            ("Ctrl+Y, Ctrl+Shift+Z", "Redo"),
        ],
    ),
    (
        "View",
        &[
            ("Scroll", "Pan"),
            ("Ctrl+scroll", "Zoom"),
            ("Right or middle drag", "Pan"),
            ("F", "Fit the net to the window"),
            ("H", "The origin of the grid to the middle"),
            ("Ctrl+T", "Reachability tree"),
        ],
    ),
    (
        "Files",
        &[
            ("Ctrl+N", "New net"),
            ("Ctrl+O", "Open"),
            ("Ctrl+S", "Save"),
            ("Ctrl+Shift+S", "Save as"),
        ],
    ),
];

/// The guide: a title and a paragraph per topic.
pub(crate) const GUIDE: &[(&str, &str)] = &[
    (
        "Modes",
        "The switch at the top (or Shift+E, Shift+T, Shift+S): Edit builds the net, Token game \
         fires transitions by hand (enabled ones are green; click one, or Forward), Simulation runs \
         the net in time and gathers statistics.",
    ),
    (
        "Documents and views",
        "A new document is a Petri net or a Petri-object model and starts with that one view. ＋ \
         beside the views at the top adds another: Petri net, Objects or, for objects, Folded. \
         It starts from what is shown and then keeps its own layout. \
         Right click on a view → Take layout from… lays it out from another one: the folded boxes \
         as the objects lie, the objects as their boxes lie, the net as the objects lie. \
         The same menu removes it. Pictures are exported only of the views a document has.",
    ),
    (
        "Places, transitions, arcs",
        "Pick a tool on the rail left of the canvas (or press its key) and click on empty space. \
         An arc goes from a place to a transition or back. The selected item's properties are \
         in the panel on the right: name, tokens, delay, priority, probability, channels, weight.",
    ),
    (
        "Arc kinds",
        "Standard arcs take tokens; information arcs only read a place. The special kinds: \
         inhibitor (fires only below the weight), hold (interrupts a firing when the place \
         drops), dynamic priority (adds weight × tokens to the priority). Choose the kind in the \
         Arc tool's corner or by holding A. An arc of all tokens takes every token of its place; \
         an output arc of that kind puts as many as were taken. Other output arcs are standard.",
    ),
    (
        "Tokens with a number",
        "Turn on Numbers of a place, and each of its tokens has one: the length of a message, the urgency of an order. The place says which is taken first; a transition may take longer for a larger number (Per unit of number); an output arc to such a place says where the number comes from: the token taken, or a law.",
    ),
    (
        "Petri objects",
        "Select a finished net (every transition takes and puts tokens, every place has an arc) \
         and press Ctrl+G. Objects share only places: Use in adds a reference place, drawn \
         dashed, that stands for a place of another object, and so does a line (Arc tool) drawn \
         from a place of one object to a place of another; give it a Name of its own to call \
         it otherwise in its object. Many equal objects, say 200 cameras, are one object with \
         that Count in its panel: it is drawn ×200, and a run has 200 copies of it, each with \
         its own tokens and delays, sharing the places outside it. Copies may differ in \
         parameters of a template and in the places they are connected to: Differences \
         between copies in the panel is a table with a row for each. A place of the object marked \
         Shared is one for all the copies, not one in each. A net drawn whole becomes \
         objects by its repeats: select one part, Find repeats, and choose which of the same \
         parts to make; they become instances of one template.",
    ),
    (
        "Templates",
        "The Templates panel makes a template of an object; its instances follow it, and \
         parameters marked Per instance take values of each instance. The Library keeps \
         templates for every net.",
    ),
    (
        "Simulation",
        "Set the end time, warm-up and seed, then Run. Statistics show per place and \
         transition; the Speed slider shows the run in model time, or Max for at once. Wind goes \
         at full speed until a condition comes true, say Done ≥ 3; conditions are joined by all \
         or any, in groups if need be, and are saved with the net.",
    ),
    (
        "Measurements and series",
        "In the panel of the simulation: Time of tokens measures how long tokens take from one place to another and fits a law to it; Series of runs goes through the values of a model parameter, runs the net several times with each and shows the means with their errors in a table and a chart, which can be saved.",
    ),
    (
        "Best values and the warm-up",
        "In a series several parameters, up to three, give a grid of their values, shown as a map; Look for finds where a quantity is the least or the greatest, with finer steps and more runs near it; Find the warm-up tells from when on the net no longer depends on how it began.",
    ),
    (
        "Reachability tree",
        "View → Reachability tree (Ctrl+T) shows, over the whole window, the markings the net can \
         come to and the transitions between them. A plus opens the states after one, a click on \
         an open one folds them. A dashed state was seen before (a click goes there), a red one \
         is a dead end, ω is any number of tokens. Time does not count; With priorities lets \
         only the most preferred of competing transitions fire.",
    ),
    (
        "Code",
        "File → Code (also in the menu of the canvas) shows the function in Rust that builds the selected Petri object with petri-core, the library of this program: its places, transitions, input and output arcs. Places it shares with other objects and the parameters are its arguments. With nothing selected it is the function of the whole net.",
    ),
    (
        "AI assistants",
        "The MCP menu shows whether the window serves MCP and how to connect Claude or another \
         client, which can then read, edit and simulate the net you see.",
    ),
];

impl App {
    /// The Help menu of the menu bar.
    pub(crate) fn help_menu(&mut self, ui: &mut egui::Ui) {
        for help in [Help::Shortcuts, Help::Guide] {
            if ui.button(help.title()).clicked() {
                self.help = Some(help);
            }
        }
        ui.separator();
        self.update_menu(ui);
        ui.separator();
        for (text, path) in [
            (tr("Documentation on GitHub"), "#readme"),
            (tr("Report a problem"), "/issues/new"),
        ] {
            if ui
                .button(text)
                .on_hover_text(format!("{REPOSITORY}{path}"))
                .clicked()
            {
                ui.ctx()
                    .open_url(egui::OpenUrl::new_tab(format!("{REPOSITORY}{path}")));
            }
        }
        ui.separator();
        if ui.button(format!("{}…", Help::About.title())).clicked() {
            self.help = Some(Help::About);
        }
    }

    /// The help window open, if any.
    pub(crate) fn help_window(&mut self, ctx: &egui::Context) {
        let Some(help) = self.help else {
            return;
        };
        let mut open = true;
        egui::Window::new(help.title())
            .id(egui::Id::unique("help-window"))
            .open(&mut open)
            .collapsible(false)
            .default_width(600.0)
            .max_height(ctx.content_rect().height() * 0.8)
            .show(ctx, |ui| {
                // The scroll area fills the window, so its bar sits at the window's edge.
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match help {
                        Help::Shortcuts => shortcuts(ui),
                        Help::Guide => guide(ui),
                        Help::About => about(ui),
                    });
            });
        if !open {
            self.help = None;
        }
    }
}

/// The texts above, for the test of the translations.
#[cfg(test)]
pub(crate) fn texts() -> impl Iterator<Item = &'static str> {
    let shortcuts = SHORTCUTS.iter().flat_map(|(title, rows)| {
        std::iter::once(*title).chain(rows.iter().flat_map(|(key, what)| [*key, *what]))
    });
    shortcuts.chain(GUIDE.iter().flat_map(|(title, text)| [*title, *text]))
}

/// A section's title: a gap, the title a little larger, and a line under it.
fn section(ui: &mut egui::Ui, first: bool, title: &str) {
    if !first {
        ui.add_space(14.0);
    }
    ui.label(egui::RichText::new(title).strong().size(15.0));
    ui.separator();
}

fn shortcuts(ui: &mut egui::Ui) {
    // One width for the keys of every section, so the descriptions line up all the way down.
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let keys = SHORTCUTS
        .iter()
        .flat_map(|(_, rows)| rows.iter())
        .map(|(key, _)| {
            ui.painter()
                .layout_no_wrap(tr(key).to_owned(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max)
        .ceil();
    for (i, (title, rows)) in SHORTCUTS.iter().enumerate() {
        section(ui, i == 0, tr(title));
        for (key, what) in *rows {
            ui.horizontal(|ui| {
                // The key at the left of its column.
                ui.allocate_ui_with_layout(
                    egui::vec2(keys, ui.spacing().interact_size.y),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(keys);
                        ui.label(egui::RichText::new(tr(key)).monospace());
                    },
                );
                ui.add_space(16.0);
                ui.add(egui::Label::new(tr(what)).wrap());
            });
        }
    }
}

fn guide(ui: &mut egui::Ui) {
    for (i, (title, text)) in GUIDE.iter().enumerate() {
        section(ui, i == 0, tr(title));
        ui.label(tr(text));
    }
    ui.add_space(14.0);
    ui.hyperlink_to(
        tr("More in the README on GitHub"),
        format!("{REPOSITORY}#readme"),
    );
}

fn about(ui: &mut egui::Ui) {
    ui.heading("Petri Illustrator");
    ui.label(trf!("Version {a}", a = env!("CARGO_PKG_VERSION")));
    ui.add_space(4.0);
    ui.label(tr(
        "An editor and simulator of Petri nets and Petri-object models.",
    ));
    ui.add_space(4.0);
    ui.label(trf!("License: {a}", a = env!("CARGO_PKG_LICENSE")));
    ui.hyperlink_to(REPOSITORY, REPOSITORY);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_help_window_opens_and_closes() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        for help in [Help::Shortcuts, Help::Guide, Help::About] {
            app.help = Some(help);
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.help_window(ui.ctx());
            });
            output.textures_delta.clear();
            assert_eq!(app.help, Some(help));
        }
    }

    #[test]
    fn the_shortcuts_name_every_tool_key() {
        let keys: Vec<&str> = SHORTCUTS
            .iter()
            .flat_map(|(_, rows)| rows.iter().map(|(k, _)| *k))
            .collect();
        for tool in crate::app::Tool::ALL {
            let name = format!("{:?}", tool.key());
            assert!(keys.contains(&name.as_str()), "{name} is missing");
        }
        assert!(REPOSITORY.starts_with("https://github.com/"));
    }
}
