//! The part of a map that is shown.

use super::{Cell, Chart, Plot, short};
use eframe::egui::{self, Pos2};

/// From where to where the two others go in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    pub(crate) x: [f64; 2],
    pub(crate) y: [f64; 2],
}

/// A value among others that are `step` apart: with the digits that tell them apart.
pub(super) fn fine(value: f64, step: f64) -> String {
    let usual = short(value);
    if !(step > 0.0 && step.is_finite()) || usual.contains('e') {
        return usual;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let decimals = (-step.log10()).ceil().clamp(0.0, 12.0) as usize;
    if usual.split_once('.').map_or(0, |(_, d)| d.len()) >= decimals {
        return usual;
    }
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// `range` made `size` long around the same place, `part` of the way along it, inside `whole`.
fn resized(range: [f64; 2], size: f64, part: f64, whole: [f64; 2]) -> [f64; 2] {
    let fixed = range[0] + part * (range[1] - range[0]);
    inside(fixed - part * size, size, whole)
}

/// A range `size` long from about `from` on, all in `whole`.
fn inside(from: f64, size: f64, whole: [f64; 2]) -> [f64; 2] {
    let size = size.min(whole[1] - whole[0]);
    let from = from.clamp(whole[0], (whole[1] - size).max(whole[0]));
    [from, from + size]
}

impl Chart {
    /// The cells that are seen: in the part shown, and not all under others.
    pub(super) fn seen(&self) -> Vec<&Cell> {
        const ACROSS: u32 = 24;
        let Some(view) = self.view else {
            return self.cells.iter().collect();
        };
        let top = |at: [f64; 2]| {
            (self.cells.iter())
                .rposition(|c| (0..2).all(|k| (c.at[k] - at[k]).abs() <= c.half[k] * (1.0 + 1e-9)))
        };
        let mut seen = vec![false; self.cells.len()];
        let place =
            |[a, b]: [f64; 2], k: u32| a + (b - a) * (f64::from(k) + 0.5) / f64::from(ACROSS);
        for i in 0..ACROSS {
            for j in 0..ACROSS {
                if let Some(k) = top([place(view.x, i), place(view.y, j)]) {
                    seen[k] = true;
                }
            }
        }
        // Those too small to be met so.
        let within = |c: &Cell| {
            (view.x[0]..=view.x[1]).contains(&c.at[0]) && (view.y[0]..=view.y[1]).contains(&c.at[1])
        };
        for (i, cell) in self.cells.iter().enumerate() {
            seen[i] |= within(cell) && top(cell.at) == Some(i);
        }
        (self.cells.iter().zip(seen))
            .filter_map(|(c, seen)| seen.then_some(c))
            .collect()
    }

    /// The part with the finest cells around the best one, if they are finer than others.
    pub(crate) fn around_the_best(&self) -> Option<View> {
        let best = self.cells.iter().find(|c| c.best)?;
        let coarse = self.cells.first()?;
        if best.half[0] >= coarse.half[0] && best.half[1] >= coarse.half[1] {
            return None;
        }
        let (x, y) = self.ranges()?;
        // The two cells to each side of it of the last look, and what is next to them.
        let near = |k: usize, whole| {
            let size = 7.0 * 2.0 * best.half[k];
            inside(best.at[k] - size / 2.0, size, whole)
        };
        Some(View {
            x: near(0, x),
            y: near(1, y),
        })
    }

    /// The wheel over the map zooms it, a drag moves the part shown.
    pub(super) fn turn(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        plot: &Plot,
        pointer: Pos2,
    ) {
        let Some((x, y)) = self.ranges() else {
            return;
        };
        let now = self.view.unwrap_or(View { x, y });
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let by = f64::from((scroll / 200.0).exp() * pinch);
        // At the whole map the wheel back moves the window, as elsewhere in it.
        if (by - 1.0).abs() > 1e-6 && (by > 1.0 || self.view.is_some()) {
            ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
            let least = |k: usize| {
                let finest = self.cells.iter().map(|c| c.half[k]);
                2.0 * finest.fold(f64::INFINITY, f64::min)
            };
            let part = |a: f32, b: f32| f64::from(a / b);
            let along = part(pointer.x - plot.area.left(), plot.area.width());
            let up = part(plot.area.bottom() - pointer.y, plot.area.height());
            let size = |[a, b]: [f64; 2], k| ((b - a) / by).max(least(k).min(b - a));
            let next = View {
                x: resized(now.x, size(now.x, 0), along, x),
                y: resized(now.y, size(now.y, 1), up, y),
            };
            let all = |[a, b]: [f64; 2], [c, d]: [f64; 2]| b - a >= (d - c) * 0.999;
            self.view = (!(all(next.x, x) && all(next.y, y))).then_some(next);
        } else if response.dragged() && self.view.is_some() {
            let by = response.drag_delta();
            let moved = |[a, b]: [f64; 2], by: f32, long: f32, whole| {
                inside(a + f64::from(by / long) * (b - a), b - a, whole)
            };
            self.view = Some(View {
                x: moved(now.x, -by.x, plot.area.width(), x),
                y: moved(now.y, by.y, plot.area.height(), y),
            });
        }
        if self.view != Some(now) {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(at: [f64; 2], half: f64, value: f64, best: bool) -> Cell {
        Cell {
            at,
            half: [half, half],
            value,
            error: 0.0,
            best,
        }
    }

    #[test]
    fn numbers_near_one_another_are_told_apart() {
        assert_eq!(fine(1.2644, f64::INFINITY), "1.264");
        assert_eq!(fine(1.264_43, 0.0001), "1.2644");
        assert_eq!(fine(5.996_093_75, 0.002), "5.996");
        assert_eq!(fine(1234.5, 0.5), "1234.5");
        assert_eq!(fine(2.0, 1.0), "2");
    }

    #[test]
    fn the_part_around_the_best_has_its_own_colours() {
        let mut map = Chart {
            cells: vec![
                cell([1.0, 1.0], 0.5, 900.0, false),
                cell([2.0, 1.0], 0.5, 2.0, false),
                cell([1.0, 2.0], 0.5, 800.0, false),
                cell([2.0, 2.0], 0.5, 3.0, false),
                cell([2.0, 1.0], 0.05, 2.0, false),
                cell([2.1, 1.0], 0.05, 1.5, true),
            ],
            ..Chart::default()
        };
        assert_eq!(map.extent(), [1.5, 900.0]);
        let view = map.around_the_best().unwrap();
        assert!((view.x[0] - 1.75).abs() < 1e-9 && (view.x[1] - 2.45).abs() < 1e-9);
        // Moved to be inside.
        assert!((view.y[0] - 0.65).abs() < 1e-9);
        map.view = Some(view);
        assert_eq!(map.extent(), [1.5, 2.0]);
        map.cells.truncate(4);
        assert_eq!(map.around_the_best(), None);
    }

    #[test]
    fn a_range_keeps_what_is_under_the_pointer_and_stays_inside() {
        assert_eq!(resized([0.0, 10.0], 5.0, 0.4, [0.0, 10.0]), [2.0, 7.0]);
        assert_eq!(resized([2.0, 7.0], 10.0, 0.0, [0.0, 10.0]), [0.0, 10.0]);
        assert_eq!(inside(9.0, 5.0, [0.0, 10.0]), [5.0, 10.0]);
    }
}
