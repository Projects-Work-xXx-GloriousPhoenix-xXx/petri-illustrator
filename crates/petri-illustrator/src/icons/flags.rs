//! The flags beside the languages of the interface, from `assets/flags`: painted untinted, as
//! they have colours of their own.

use eframe::egui::{self, Color32};

use super::{Icon, paint};

macro_rules! flag {
    ($name:ident, $code:literal) => {
        pub(crate) const $name: Icon = Icon {
            name: concat!("flag-", $code),
            svg: include_str!(concat!("../../assets/flags/", $code, ".svg")),
        };
    };
}

flag!(ENGLISH, "en");
flag!(UKRAINIAN, "uk");
flag!(GERMAN, "de");
flag!(SPANISH, "es");
flag!(FRENCH, "fr");
flag!(ITALIAN, "it");
flag!(POLISH, "pl");
flag!(CZECH, "cs");
flag!(RUSSIAN, "ru");
flag!(JAPANESE, "ja");
flag!(CHINESE, "zh");

/// Shows `flag` as an item of `ui`, as high as its text.
pub(crate) fn show(ui: &mut egui::Ui, flag: Icon) {
    let side = 20.0;
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
    paint(ui.painter(), flag, rect, Color32::WHITE);
}
