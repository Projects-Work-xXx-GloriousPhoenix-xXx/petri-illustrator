//! Charts of results: bars and lines with their errors, in a window and as a picture.

mod cells;
mod palette;
mod view;

pub(crate) use cells::Cell;
pub(crate) use palette::Colouring;
pub(crate) use view::View;

use crate::export::Picture;
use crate::i18n::tr;
use eframe::egui;
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// A bar from one value to another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bar {
    pub(crate) from: f64,
    pub(crate) to: f64,
    pub(crate) height: f64,
}

/// A line through points, with the half width of the error of each if there are any.
#[derive(Debug, Clone, Default)]
pub(crate) struct Line {
    pub(crate) name: String,
    pub(crate) points: Vec<[f64; 2]>,
    pub(crate) errors: Vec<f64>,
    /// Whether the points themselves are drawn: values, not a curve.
    pub(crate) marks: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Chart {
    pub(crate) x_name: String,
    pub(crate) y_name: String,
    /// What it is of, if `y_name` does not say it.
    pub(crate) title: String,
    /// What the bars are, for the legend.
    pub(crate) bars_name: String,
    pub(crate) bars: Vec<Bar>,
    pub(crate) lines: Vec<Line>,
    /// Values over two others: a map, with nothing else in the chart.
    pub(crate) cells: Vec<Cell>,
    /// Whether a click on a point of it shows the distribution there.
    pub(crate) picks: bool,
    /// The point whose distribution is shown.
    pub(crate) picked: Option<[f64; 2]>,
    /// The part of a map that is shown, if not the whole; a wheel and a drag change it.
    pub(crate) view: Option<View>,
    /// A value of x to point at.
    pub(crate) mark: Option<f64>,
}

/// The colours a chart is drawn in.
#[derive(Debug, Clone, Copy)]
struct Look {
    ink: Color32,
    weak: Color32,
    grid: Color32,
    dark: bool,
    surface: Color32,
    /// Of the bars or the first line, and then of the others: told apart with poor colour vision
    /// too.
    series: [Color32; 4],
}

impl Look {
    fn of(dark: bool, surface: Color32) -> Self {
        let rgb = |v: u32| {
            let [_, r, g, b] = v.to_be_bytes();
            Color32::from_rgb(r, g, b)
        };
        if dark {
            Self {
                ink: rgb(0x00ef_efef),
                weak: rgb(0x009c_9c9c),
                grid: rgb(0x003a_3a3a),
                dark,
                surface,
                series: [0x0033_8ced, 0x00e7_6624, 0x0000_a888, 0x00d2_8e05].map(rgb),
            }
        } else {
            Self {
                ink: rgb(0x0019_1919),
                weak: rgb(0x0066_6666),
                grid: rgb(0x00e2_e2e2),
                dark,
                surface,
                series: [0x0025_7de0, 0x00f4_7230, 0x0000_b894, 0x00f2_a600].map(rgb),
            }
        }
    }
}

/// Where values are on the screen.
#[derive(Debug, Clone, Copy)]
struct Plot {
    area: Rect,
    x: [f64; 2],
    y: [f64; 2],
}

impl Plot {
    #[allow(clippy::cast_possible_truncation)]
    fn at(&self, [x, y]: [f64; 2]) -> Pos2 {
        let part = |v: f64, [a, b]: [f64; 2]| ((v - a) / (b - a)).clamp(-1.0, 2.0) as f32;
        Pos2::new(
            self.area.left() + part(x, self.x) * self.area.width(),
            self.area.bottom() - part(y, self.y) * self.area.height(),
        )
    }
}

/// Round steps that cut `range` into about `about` parts: the first mark and the step.
fn steps([from, to]: [f64; 2], about: f64) -> (f64, f64) {
    let rough = (to - from) / about.max(1.0);
    let power = 10_f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|k| k * power)
        .find(|s| *s >= rough * 0.999)
        .unwrap_or(rough);
    ((from / step - 1e-9).ceil() * step, step)
}

/// `range` made wider to end at round values, and never empty.
fn rounded([from, to]: [f64; 2], about: f64) -> [f64; 2] {
    let [from, to] = if to - from > 1e-12 * (from.abs() + to.abs()) {
        [from, to]
    } else {
        [
            from - 0.5_f64.max(from.abs() / 10.0),
            to + 0.5_f64.max(to.abs() / 10.0),
        ]
    };
    let (_, step) = steps([from, to], about);
    [
        (from / step + 1e-9).floor() * step,
        (to / step - 1e-9).ceil() * step,
    ]
}

/// A value and its error, both to the second digit of the error: 8.6 ± 1.8.
pub(crate) fn within(value: f64, error: f64) -> String {
    if !(error > 0.0 && error.is_finite()) {
        return short(value);
    }
    #[allow(clippy::cast_possible_truncation)]
    let place = 1 - error.log10().floor() as i32;
    if place > 9 {
        return format!("{} ± {}", short(value), short(error));
    }
    let decimals = usize::try_from(place).unwrap_or(0);
    format!("{value:.decimals$} ± {error:.decimals$}")
}

/// A number with about four digits that tell something.
pub(crate) fn short(value: f64) -> String {
    let size = value.abs();
    let decimals = if size >= 1000.0 || value == 0.0 {
        0
    } else if size >= 100.0 {
        1
    } else if size >= 10.0 {
        2
    } else if size >= 1.0 {
        3
    } else if size >= 1e-4 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let zeros = (-size.log10()).floor() as usize;
        zeros + 4
    } else {
        return format!("{value:.2e}");
    };
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

impl Chart {
    fn ranges(&self) -> Option<([f64; 2], [f64; 2])> {
        let wider = |range: &mut [f64; 2], v: f64| {
            if v.is_finite() {
                *range = [range[0].min(v), range[1].max(v)];
            }
        };
        let empty = [f64::INFINITY, f64::NEG_INFINITY];
        let (mut x, mut y) = (empty, empty);
        for bar in &self.bars {
            wider(&mut x, bar.from);
            wider(&mut x, bar.to);
            wider(&mut y, 0.0);
            wider(&mut y, bar.height);
        }
        for cell in &self.cells {
            for (range, k) in [(&mut x, 0), (&mut y, 1)] {
                wider(range, cell.at[k] - cell.half[k]);
                wider(range, cell.at[k] + cell.half[k]);
            }
        }
        for line in &self.lines {
            for (i, &[px, py]) in line.points.iter().enumerate() {
                let error = line.errors.get(i).copied().unwrap_or(0.0);
                wider(&mut x, px);
                wider(&mut y, py - error);
                wider(&mut y, py + error);
            }
        }
        (x[0] <= x[1] && y[0] <= y[1]).then_some((x, y))
    }

    /// What is in the legend: nothing for a single series.
    fn legend(&self) -> Vec<(&str, usize)> {
        let bars = (!self.bars.is_empty()).then_some((self.bars_name.as_str(), 0));
        let first = usize::from(bars.is_some());
        let lines = (self.lines.iter().enumerate()).map(|(i, l)| (l.name.as_str(), i + first));
        let all: Vec<_> = bars.into_iter().chain(lines).collect();
        if all.len() < 2 { Vec::new() } else { all }
    }

    fn draw(&self, painter: &Painter, rect: Rect, look: &Look) -> Option<Plot> {
        let (x, y) = self
            .view
            .map_or_else(|| self.ranges(), |v| Some((v.x, v.y)))?;
        let font = FontId::proportional(12.0);
        let write = |at: Pos2, align: Align2, text: &str, ink: Color32| {
            painter.text(at, align, text, font.clone(), ink)
        };
        let legend = self.legend();
        let top = rect.top()
            + if legend.is_empty() && self.cells.is_empty() {
                22.0
            } else {
                40.0
            };
        let (rows, columns) = (
            f64::from((rect.bottom() - top) / 45.0),
            f64::from(rect.width() / 80.0),
        );
        let y = if self.cells.is_empty() {
            rounded(y, rows)
        } else {
            y
        };
        // Bars go from edge to edge; a line does not start on the axis.
        let x = if self.bars.is_empty() && self.cells.is_empty() {
            let edge = (x[1] - x[0]) * 0.03;
            rounded([x[0] - edge, x[1] + edge], 1e3)
        } else {
            x
        };
        let told = |v: f64, range: [f64; 2], about: f64| view::fine(v, steps(range, about).1);
        let marks = |range: [f64; 2], about: f64| {
            let (first, step) = steps(range, about);
            (0..200)
                .map(move |k| first + f64::from(k) * step)
                .take_while(move |v| *v <= range[1] + step * 1e-6)
                // Not −0.
                .map(move |v| if v.abs() < step * 1e-6 { 0.0 } else { v })
        };
        let widest = (marks(y, rows))
            .map(|v| {
                painter
                    .layout_no_wrap(told(v, y, rows), font.clone(), look.weak)
                    .size()
                    .x
            })
            .fold(0.0, f32::max);
        let area = Rect::from_min_max(
            Pos2::new(rect.left() + widest + 8.0, top),
            Pos2::new(rect.right() - 12.0, rect.bottom() - 36.0),
        );
        if area.width() < 40.0 || area.height() < 40.0 {
            return None;
        }
        let plot = Plot { area, x, y };
        for v in marks(y, rows) {
            let at = plot.at([x[0], v]);
            let line = [at, Pos2::new(area.right(), at.y)];
            painter.line_segment(line, Stroke::new(1.0, look.grid));
            write(
                at - Vec2::new(6.0, 0.0),
                Align2::RIGHT_CENTER,
                &told(v, y, rows),
                look.weak,
            );
        }
        let axis = Stroke::new(1.0, look.weak);
        painter.line_segment([area.left_bottom(), area.right_bottom()], axis);
        for v in marks(x, columns) {
            let at = Pos2::new(plot.at([v, y[0]]).x, area.bottom());
            painter.line_segment([at, at + Vec2::new(0.0, 4.0)], axis);
            write(
                at + Vec2::new(0.0, 6.0),
                Align2::CENTER_TOP,
                &told(v, x, columns),
                look.weak,
            );
        }
        if self.cells.is_empty() {
            write(rect.left_top(), Align2::LEFT_TOP, &self.y_name, look.ink);
        } else {
            write(rect.left_top(), Align2::LEFT_TOP, &self.title, look.ink);
            let scale = self.draw_scale(painter, rect.left_top() + Vec2::new(0.0, 26.0), look);
            // What the values of the other axis are, over it.
            write(
                Pos2::new(scale + 24.0, rect.top() + 26.0),
                Align2::LEFT_CENTER,
                &format!("↑ {}", self.y_name),
                look.ink,
            );
        }
        let below = Pos2::new(area.center().x, rect.bottom());
        write(below, Align2::CENTER_BOTTOM, &self.x_name, look.ink);
        let mut left = rect.left();
        for (name, series) in legend {
            let at = Pos2::new(left, rect.top() + 26.0);
            let key = Rect::from_center_size(at + Vec2::new(6.0, 0.0), Vec2::new(12.0, 3.0));
            painter.rect_filled(key, 0.0, look.series[series % 4]);
            left = write(
                at + Vec2::new(17.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                look.ink,
            )
            .right();
            left += 16.0;
        }
        self.draw_cells(painter, &plot, look);
        self.draw_series(painter, &plot, look);
        if let Some(mark) = self.mark.filter(|m| (x[0]..=x[1]).contains(m)) {
            let at = plot.at([mark, y[0]]).x;
            let line = [Pos2::new(at, area.top()), Pos2::new(at, area.bottom())];
            painter.extend(Shape::dashed_line(
                &line,
                Stroke::new(1.3, look.ink),
                5.0,
                4.0,
            ));
        }
        Some(plot)
    }

    fn draw_series(&self, painter: &Painter, plot: &Plot, look: &Look) {
        for bar in self.bars.iter().filter(|b| b.height > 0.0) {
            let (a, b) = (
                plot.at([bar.from, bar.height]),
                plot.at([bar.to, plot.y[0]]),
            );
            // A gap between bars, if they are not too thin for it.
            let gap = if b.x - a.x > 4.0 { 0.75 } else { 0.0 };
            let rect = Rect::from_min_max(a + Vec2::new(gap, 0.0), b - Vec2::new(gap, 0.0));
            painter.rect_filled(rect, 0.0, look.series[0]);
        }
        let first = usize::from(!self.bars.is_empty());
        for (i, line) in self.lines.iter().enumerate() {
            let color = look.series[(i + first) % 4];
            let points: Vec<Pos2> = line.points.iter().map(|&p| plot.at(p)).collect();
            for (k, error) in line.errors.iter().enumerate().filter(|(_, e)| **e > 0.0) {
                let [x, y] = line.points[k];
                let (low, high) = (plot.at([x, y - error]), plot.at([x, y + error]));
                let thin = Stroke::new(1.3, color);
                painter.line_segment([low, high], thin);
                for end in [low, high] {
                    let half = Vec2::new(4.0, 0.0);
                    painter.line_segment([end - half, end + half], thin);
                }
            }
            painter.add(Shape::line(points.clone(), Stroke::new(2.0, color)));
            if line.marks {
                for at in points {
                    painter.circle(at, 4.0, color, Stroke::new(1.5, look.surface));
                }
            }
        }
    }

    /// The values nearest to `x`, a text line for each.
    fn told(&self, x: f64) -> Option<(f64, Vec<String>)> {
        if let Some(bar) = self.bars.iter().find(|b| (b.from..=b.to).contains(&x)) {
            let range = format!("{}–{}", short(bar.from), short(bar.to));
            let middle = f64::midpoint(bar.from, bar.to);
            return Some((middle, vec![range, short(bar.height)]));
        }
        let near = |line: &Line| {
            let order =
                |a: &&[f64; 2], b: &&[f64; 2]| (a[0] - x).abs().total_cmp(&(b[0] - x).abs());
            line.points.iter().min_by(order).copied()
        };
        let at = near(self.lines.iter().find(|l| l.marks)?)?[0];
        let mut told = vec![format!("{} = {}", self.x_name, short(at))];
        for line in self.lines.iter().filter(|l| l.marks) {
            #[allow(clippy::float_cmp)] // the very point found above
            let Some(k) = line.points.iter().position(|p| p[0] == at) else {
                continue;
            };
            let mut text = short(line.points[k][1]);
            if let Some(error) = line.errors.get(k).filter(|e| **e > 0.0) {
                text = format!("{text} ± {}", short(*error));
            }
            told.push(if line.name.is_empty() {
                text
            } else {
                format!("{}: {text}", line.name)
            });
        }
        Some((at, told))
    }

    /// The chart in a window, with the values under the pointer; the point clicked, if it `picks`.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, size: Vec2) -> Option<[f64; 2]> {
        let mut sense = egui::Sense::hover();
        if self.picks {
            sense |= egui::Sense::click();
        }
        if self.view.is_some() {
            sense |= egui::Sense::drag();
        }
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let visuals = ui.visuals();
        let look = Look::of(visuals.dark_mode, visuals.window_fill);
        let plot = self.draw(ui.painter(), rect, &look)?;
        self.draw_picked(ui.painter(), &plot, &look);
        let pointer = response.hover_pos().filter(|p| plot.area.contains(*p))?;
        let clicked = self.picks && response.clicked();
        if !self.cells.is_empty() {
            self.turn(ui, &response, &plot, pointer);
            let at = self.cell_told(ui, &response, &plot, pointer, &look)?;
            return clicked.then_some(at);
        }
        let part = f64::from((pointer.x - plot.area.left()) / plot.area.width());
        let (x, told) = self.told(plot.x[0] + part * (plot.x[1] - plot.x[0]))?;
        let at = plot.at([x, plot.y[0]]).x;
        let line = [
            Pos2::new(at, plot.area.top()),
            Pos2::new(at, plot.area.bottom()),
        ];
        ui.painter().line_segment(line, Stroke::new(1.0, look.weak));
        response.on_hover_ui_at_pointer(|ui| {
            for line in told {
                ui.label(line);
            }
            self.pick_hint(ui);
        });
        clicked.then_some([x, 0.0])
    }

    /// The chart as a picture for a report: on white, whatever the theme.
    pub(crate) fn picture(&self, ctx: &egui::Context, name: &str) -> Option<Picture> {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 420.0));
        let look = Look::of(false, Color32::WHITE);
        Picture::capture(ctx, name, Some(rect), |painter| {
            self.draw(painter, rect, &look);
        })
    }

    /// Asks for a file and writes the picture there; `None` if the user changed their mind.
    pub(crate) fn save(
        &self,
        ctx: &egui::Context,
        name: &str,
    ) -> Option<Result<std::path::PathBuf, String>> {
        let path = rfd::FileDialog::new()
            .add_filter("SVG", &["svg"])
            .add_filter("PNG", &["png"])
            .set_file_name(crate::export::file_name(&[name], "svg"))
            .save_file()?;
        let Some(picture) = self.picture(ctx, name) else {
            return Some(Err(tr("There is nothing to draw").to_owned()));
        };
        let white = Some(Color32::WHITE);
        let png = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        let bytes = if png {
            picture.png(white, 2.0)
        } else {
            Ok(picture.svg(white).into_bytes())
        };
        Some(
            bytes
                .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()))
                .map(|()| path),
        )
    }
}

#[cfg(test)]
mod tests;
