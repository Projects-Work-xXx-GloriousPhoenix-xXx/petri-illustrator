//! Lists of languages, each with its flag: that of the interface in the menu View, and that of the
//! words added to exported pictures.

use eframe::egui;

use crate::app::App;
use crate::i18n::{Language, fonts, language, tr};
use crate::icons::flags;

/// The languages, each with its flag, the `shown` one ticked. Returns the one clicked.
fn list(ui: &mut egui::Ui, shown: Language) -> Option<Language> {
    fonts::look_for(ui.ctx());
    let mut chosen = None;
    for language in Language::ALL {
        let readable = fonts::readable(language);
        ui.horizontal(|ui| {
            flags::show(ui, language.flag());
            // Until there is a font for its own characters, its name in English.
            let name = if readable == Some(true) {
                language.name()
            } else {
                language.english_name()
            };
            let row = ui.add_enabled(
                readable != Some(false),
                egui::RadioButton::new(shown == language, name),
            );
            let row = row.on_disabled_hover_text(tr(
                "This computer has no font with the characters of this language",
            ));
            if row.clicked() {
                chosen = Some(language);
            }
        });
    }
    chosen
}

impl App {
    /// The submenu Language, findable in every language: under its flag, and in English too.
    pub(crate) fn language_menu(ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            flags::show(ui, language().flag());
            let title = match language() {
                Language::English => "Language".to_owned(),
                _ => format!("{} / Language", tr("Language")),
            };
            ui.menu_button(title, |ui| {
                if let Some(language) = list(ui, language()) {
                    fonts::speak(ui.ctx(), language);
                }
            });
        });
    }
}

/// A box with the language `shown`, which opens the list. Returns the one clicked.
pub(crate) fn language_box(ui: &mut egui::Ui, id: &str, shown: Language) -> Option<Language> {
    let readable = fonts::readable(shown) == Some(true);
    if !readable {
        fonts::look_for(ui.ctx());
    }
    flags::show(ui, shown.flag());
    let mut chosen = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(if readable {
            shown.name()
        } else {
            shown.english_name()
        })
        .height(400.0)
        .show_ui(ui, |ui| chosen = list(ui, shown));
    chosen
}
