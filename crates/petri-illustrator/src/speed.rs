//! How fast a run goes: model time per real second, chosen on a slider with sticky stops.

use crate::i18n::tr;
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};

/// The stops on the slider, as model time units per second; the last place is Max.
const STOPS: [f64; 8] = [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 100.0];
/// How close (as a share of the gap between two stops) the handle has to come to stick.
const STICK: f32 = 0.18;
/// Width of the slider.
const WIDTH: f32 = 170.0;

/// A place on the slider: `0..=STOPS.len()`; whole numbers are stops, the last one is Max.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Speed(f32);

impl Default for Speed {
    fn default() -> Self {
        Self::at_stop(2) // 1×
    }
}

impl Speed {
    fn last() -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let last = STOPS.len() as f32;
        last
    }

    fn at_stop(i: usize) -> Self {
        #[allow(clippy::cast_precision_loss)]
        Self(i as f32)
    }

    /// Model time per real second, or `None` for as fast as possible.
    pub(crate) fn rate(self) -> Option<f64> {
        if self.0 >= Self::last() - 0.5 {
            return None;
        }
        let place = self.0.clamp(0.0, Self::last() - 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let i = (place.floor() as usize).min(STOPS.len() - 1);
        let Some(&next) = STOPS.get(i + 1) else {
            return Some(STOPS[i]);
        };
        // Between two stops the rate changes geometrically, like a log scale.
        let t = f64::from(place - place.floor());
        Some(STOPS[i] * (next / STOPS[i]).powf(t))
    }

    /// Sticks to the nearest stop when close to it.
    fn stick(self) -> Self {
        // Past the last stop there is only Max.
        if self.0 > Self::last() - 0.5 {
            return Self(Self::last());
        }
        let nearest = self.0.round();
        if (self.0 - nearest).abs() < STICK {
            Self(nearest)
        } else {
            self
        }
    }

    /// Text for the speed: `0.5×`, `2×`, `Max`.
    pub(crate) fn label(self) -> String {
        match self.rate() {
            None => tr("Max").to_owned(),
            Some(rate) if rate >= 10.0 => format!("{rate:.0}×"),
            Some(rate) => {
                let text = format!("{rate:.2}");
                let text = text.trim_end_matches('0').trim_end_matches('.');
                format!("{text}×")
            }
        }
    }

    /// The slider with tick marks at the stops, and the speed next to it.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui) {
        ui.label(tr("Speed"));
        let response = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = WIDTH;
                ui.add(
                    egui::Slider::new(&mut self.0, 0.0..=Self::last())
                        .show_value(false)
                        .trailing_fill(true),
                )
            })
            .inner
            .on_hover_text(tr(
                "Model time per real second: 1× is one time unit a second. \
                 At Max the run goes as fast as it can.",
            ));
        if response.changed() {
            *self = self.stick();
        }
        // Tick marks under the rail at the stops.
        let rect = response.rect;
        let inset = rect.height() / 2.0;
        let color = ui.visuals().weak_text_color();
        let painter = ui.painter();
        for i in 0..=STOPS.len() {
            #[allow(clippy::cast_precision_loss)]
            let x = rect.left() + inset + (rect.width() - 2.0 * inset) * i as f32 / Self::last();
            let bottom = Pos2::new(x, rect.bottom());
            painter.line_segment(
                [bottom - Vec2::new(0.0, 3.0), bottom],
                Stroke::new(1.0, tick_color(color, i == STOPS.len())),
            );
        }
        ui.label(egui::RichText::new(self.label()).monospace())
            .on_hover_text(tr("Stops: 0.25× 0.5× 1× 2× 3× 5× 10× 100× Max"));
    }
}

fn tick_color(color: Color32, max: bool) -> Color32 {
    if max {
        color.gamma_multiply(1.6)
    } else {
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_give_their_rates() {
        assert_eq!(Speed::at_stop(0).rate(), Some(0.25));
        assert_eq!(Speed::default().rate(), Some(1.0));
        assert_eq!(Speed::at_stop(4).rate(), Some(3.0));
        assert_eq!(Speed::at_stop(7).rate(), Some(100.0));
        assert_eq!(Speed::at_stop(8).rate(), None);
    }

    #[test]
    fn between_stops_the_rate_is_geometric() {
        let rate = Speed(2.5).rate().unwrap();
        assert!((rate - 2f64.sqrt()).abs() < 1e-6, "{rate}");
    }

    #[test]
    fn the_handle_sticks_near_a_stop_only() {
        assert_eq!(Speed(3.1).stick(), Speed(3.0));
        assert_eq!(Speed(2.9).stick(), Speed(3.0));
        assert_eq!(Speed(3.5).stick(), Speed(3.5));
        assert_eq!(Speed(7.6).stick(), Speed(8.0));
    }

    #[test]
    fn labels() {
        assert_eq!(Speed::at_stop(0).label(), "0.25×");
        assert_eq!(Speed::at_stop(1).label(), "0.5×");
        assert_eq!(Speed::default().label(), "1×");
        assert_eq!(Speed::at_stop(7).label(), "100×");
        assert_eq!(Speed::at_stop(8).label(), "Max");
    }
}
