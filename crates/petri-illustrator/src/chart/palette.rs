//! The colours of a map, from the least value to the greatest.

use crate::i18n::tr;
use eframe::egui::{self, Color32, Rect, Vec2};
use std::cell::Cell;

/// Which colours; the same for all maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Palette {
    /// One hue, the values nearer to the background being the less.
    #[default]
    Blue,
    /// From cold to hot.
    Temperature,
    /// As the usual one of matplotlib: read well by the colour-blind, and in black and white.
    Viridis,
    /// From black through red to yellow.
    Fire,
    /// For print.
    Grey,
}

/// The palette, and whether colours go by the logarithm of the values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Colouring {
    pub(crate) palette: Palette,
    pub(crate) logarithm: bool,
}

thread_local! {
    static CHOSEN: Cell<Colouring> = const {
        Cell::new(Colouring { palette: Palette::Blue, logarithm: false })
    };
}

impl Palette {
    pub(crate) const ALL: [Self; 5] = [
        Self::Blue,
        Self::Temperature,
        Self::Viridis,
        Self::Fire,
        Self::Grey,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Blue => tr("Blue"),
            Self::Temperature => tr("Temperature"),
            Self::Viridis => "Viridis",
            Self::Fire => tr("Fire"),
            Self::Grey => tr("Grey"),
        }
    }

    /// For the settings.
    fn id(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Temperature => "temperature",
            Self::Viridis => "viridis",
            Self::Fire => "fire",
            Self::Grey => "grey",
        }
    }

    /// The colours at equal distances, on a dark background or a light one.
    fn stops(self, dark: bool) -> &'static [u32] {
        match (self, dark) {
            (Self::Blue, true) => &[0x0014_304f, 0x002a_78c8, 0x00c4_e0ff],
            (Self::Blue, false) => &[0x00dc_ebfb, 0x0042_8fde, 0x000a_3568],
            (Self::Temperature, _) => &[
                0x0031_3695,
                0x0045_75b4,
                0x0091_bfdb,
                0x00ff_ffbf,
                0x00fd_ae61,
                0x00d7_3027,
                0x00a5_0026,
            ],
            (Self::Viridis, _) => &[
                0x0044_0154,
                0x003b_528b,
                0x0021_918c,
                0x005e_c962,
                0x00fd_e725,
            ],
            (Self::Fire, _) => &[
                0x0016_0b39,
                0x0057_106e,
                0x00bc_3754,
                0x00f9_8e09,
                0x00fc_ffa4,
            ],
            (Self::Grey, true) => &[0x0030_3030, 0x00f0_f0f0],
            (Self::Grey, false) => &[0x00f0_f0f0, 0x0020_2020],
        }
    }

    /// The colour of a value at this part of the way from the least to the greatest.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub(super) fn at(self, dark: bool, part: f64) -> Color32 {
        let stops = self.stops(dark);
        let at = part.clamp(0.0, 1.0) * (stops.len() - 1) as f64;
        let from = (at as usize).min(stops.len() - 2);
        let color = |v: u32| {
            let [_, r, g, b] = v.to_be_bytes();
            Color32::from_rgb(r, g, b)
        };
        color(stops[from]).lerp_to_gamma(color(stops[from + 1]), (at - from as f64) as f32)
    }
}

impl Colouring {
    /// The one chosen.
    pub(crate) fn chosen() -> Self {
        CHOSEN.get()
    }

    pub(crate) fn choose(self) {
        CHOSEN.set(self);
    }

    /// For the settings.
    pub(crate) fn id(self) -> String {
        let by = if self.logarithm { " log" } else { "" };
        format!("{}{by}", self.palette.id())
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        let (name, logarithm) = match id.strip_suffix(" log") {
            Some(name) => (name, true),
            None => (id, false),
        };
        let palette = Palette::ALL.into_iter().find(|p| p.id() == name)?;
        Some(Self { palette, logarithm })
    }

    /// The choice of it, for a map whose least value is `least`.
    pub(crate) fn ui(ui: &mut egui::Ui, least: f64) {
        let mut chosen = Self::chosen();
        let dark = ui.visuals().dark_mode;
        crate::tools_ui::field(ui, |ui| {
            crate::tools_ui::dropdown("map-colours")
                .selected_text(chosen.palette.name())
                .show_ui(ui, |ui| {
                    for palette in Palette::ALL {
                        let now = chosen.palette == palette;
                        ui.horizontal(|ui| {
                            strip(ui, palette, dark);
                            if ui.selectable_label(now, palette.name()).clicked() {
                                chosen.palette = palette;
                                ui.close();
                            }
                        });
                    }
                })
                .response
                .on_hover_text(tr("The colours of the map"));
        });
        if least > 0.0 {
            crate::tools_ui::check(ui, &mut chosen.logarithm, tr("Logarithmic colours"))
                .on_hover_text(tr(
                    "Equal ratios of the values, not equal differences, get equal steps of \
                     colour: a few very large values do not make all the others alike",
                ));
        }
        chosen.choose();
    }
}

/// A sample of a palette.
fn strip(ui: &mut egui::Ui, palette: Palette, dark: bool) {
    const PIECES: u8 = 16;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 12.0), egui::Sense::hover());
    let width = rect.width() / f32::from(PIECES);
    for k in 0..PIECES {
        let corner = rect.min + Vec2::new(f32::from(k) * width, 0.0);
        let piece = Rect::from_min_size(corner, Vec2::new(width + 0.5, rect.height()));
        let color = palette.at(dark, f64::from(k) / f64::from(PIECES - 1));
        ui.painter().rect_filled(piece, 0.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colouring_is_found_by_its_id() {
        for palette in Palette::ALL {
            for logarithm in [false, true] {
                let of = Colouring { palette, logarithm };
                assert_eq!(Colouring::from_id(&of.id()), Some(of));
            }
        }
        assert_eq!(Colouring::from_id("pink"), None);
    }

    #[test]
    fn a_palette_goes_through_its_colours() {
        let of = |part| Palette::Temperature.at(false, part);
        assert_eq!(of(0.0), Color32::from_rgb(0x31, 0x36, 0x95));
        assert_eq!(of(0.5), Color32::from_rgb(0xff, 0xff, 0xbf));
        assert_eq!(of(1.0), Color32::from_rgb(0xa5, 0x00, 0x26));
        assert_eq!(of(7.0), of(1.0));
    }
}
