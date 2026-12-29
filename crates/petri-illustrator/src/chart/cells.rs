//! A map: a value over two others, as cells of a colour.

use super::{Chart, Look, Plot, short, within};
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};

/// A value over the piece of the two others around a point; later cells cover earlier ones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cell {
    pub(crate) at: [f64; 2],
    /// Half its width and height.
    pub(crate) half: [f64; 2],
    pub(crate) value: f64,
    pub(crate) error: f64,
    /// The one looked for.
    pub(crate) best: bool,
}

impl Cell {
    fn rect(&self, plot: &Plot) -> Rect {
        let corner =
            |k: f64| plot.at([self.at[0] + k * self.half[0], self.at[1] + k * self.half[1]]);
        Rect::from_two_pos(corner(-1.0), corner(1.0))
    }
}

impl Look {
    /// The colour of a value at this part of the way from the least to the greatest.
    fn of_part(&self, part: f64) -> Color32 {
        let part = part.clamp(0.0, 1.0) * 2.0;
        let (from, part) = if part < 1.0 {
            (0, part)
        } else {
            (1, part - 1.0)
        };
        #[allow(clippy::cast_possible_truncation)]
        self.ramp[from].lerp_to_gamma(self.ramp[from + 1], part as f32)
    }
}

/// Black or white, whichever is read better on `color`.
fn ink_on(color: Color32) -> Color32 {
    let [r, g, b, _] = color.to_array().map(f32::from);
    if 0.299 * r + 0.587 * g + 0.114 * b > 140.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

impl Chart {
    /// The least and the greatest of the values of the cells.
    fn extent(&self) -> [f64; 2] {
        (self.cells.iter()).fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], c| {
            [a.min(c.value), b.max(c.value)]
        })
    }

    pub(super) fn draw_cells(&self, painter: &Painter, plot: &Plot, look: &Look) {
        let [least, most] = self.extent();
        for cell in &self.cells {
            let part = if most > least {
                (cell.value - least) / (most - least)
            } else {
                0.5
            };
            let color = look.of_part(part);
            let rect = cell.rect(plot);
            painter.rect_filled(rect, 0.0, color);
            let gap = Stroke::new(1.0, look.surface);
            painter.rect_stroke(rect, 0.0, gap, StrokeKind::Inside);
            // Whether what covers it later leaves room for its text.
            let covered = (self.cells.iter())
                .any(|c| c.half[0] < cell.half[0] && c.rect(plot).shrink(1.0).intersects(rect));
            if rect.width() > 44.0 && rect.height() > 16.0 && !covered {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    short(cell.value),
                    FontId::proportional(11.0),
                    ink_on(color),
                );
            }
        }
        for cell in self.cells.iter().filter(|c| c.best) {
            let rect = cell.rect(plot);
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(4.0, look.surface),
                StrokeKind::Middle,
            );
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(2.0, look.series[1]),
                StrokeKind::Middle,
            );
        }
    }

    /// What the colours mean, from `at` on, in one line; returns where it ends.
    pub(super) fn draw_scale(&self, painter: &Painter, at: Pos2, look: &Look) -> f32 {
        const PIECES: u8 = 24;
        const PIECE: Vec2 = Vec2::new(5.0, 9.0);
        let [least, most] = self.extent();
        let font = FontId::proportional(12.0);
        let write = |at: Pos2, value: f64| {
            let text = short(value);
            painter.text(at, Align2::LEFT_CENTER, text, font.clone(), look.weak)
        };
        let mut left = write(at, least).right() + 6.0;
        for k in 0..PIECES {
            let corner = Pos2::new(left, at.y - PIECE.y / 2.0);
            // A little wider, not to leave gaps.
            let rect = Rect::from_min_size(corner, PIECE + Vec2::new(0.5, 0.0));
            let color = look.of_part(f64::from(k) / f64::from(PIECES - 1));
            painter.rect_filled(rect, 0.0, color);
            left += PIECE.x;
        }
        write(Pos2::new(left + 6.0, at.y), most).right()
    }

    /// Tells of the cell under the pointer.
    pub(super) fn cell_told(
        &self,
        ui: &egui::Ui,
        response: &egui::Response,
        plot: &Plot,
        pointer: Pos2,
        look: &Look,
    ) {
        let under = |c: &&Cell| c.rect(plot).contains(pointer);
        let Some(cell) = self.cells.iter().rev().find(under) else {
            return;
        };
        let line = Stroke::new(1.5, look.ink);
        ui.painter()
            .rect_stroke(cell.rect(plot), 0.0, line, StrokeKind::Inside);
        let of = [&self.x_name, &self.y_name];
        response.clone().on_hover_ui_at_pointer(|ui| {
            for (name, value) in of.into_iter().zip(cell.at) {
                ui.label(format!("{name} = {value}"));
            }
            ui.strong(within(cell.value, cell.error));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_has_its_values_and_marks_the_best() {
        let cell = |x: f64, y: f64, best| Cell {
            at: [x, y],
            half: [0.5, 0.5],
            value: x * 10.0 + y,
            error: 0.1,
            best,
        };
        let chart = Chart {
            title: "Queue".into(),
            x_name: "servers".into(),
            y_name: "load".into(),
            cells: vec![
                cell(1.0, 1.0, true),
                cell(2.0, 1.0, false),
                cell(1.0, 2.0, false),
            ],
            ..Chart::default()
        };
        let mut svg = String::new();
        let mut out = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            let picture = chart.picture(ui.ctx(), "c").expect("something is drawn");
            svg = picture.svg(Some(Color32::WHITE));
        });
        out.textures_delta.clear();
        for text in [">Queue<", ">servers<", "load<", ">11<", ">21<", ">12<"] {
            assert!(svg.contains(text), "{text} in {svg}");
        }
        assert_eq!(ink_on(Color32::from_rgb(196, 224, 255)), Color32::BLACK);
        assert_eq!(ink_on(Color32::from_rgb(20, 48, 79)), Color32::WHITE);
    }
}
