//! The light theme, made stronger than egui's: its supporting text, borders and accent are pale on
//! white, so they are darkened here to read at small sizes (at least 4.5:1 for text, as WCAG asks).

use eframe::egui::{self, Color32, Stroke};

/// Applies the stronger colours to the light style.
pub(crate) fn strengthen_light(style: &mut egui::Style) {
    let visuals = &mut style.visuals;
    let widgets = &mut visuals.widgets;
    // Text: body and button text darker, supporting text an opaque grey instead of a faded one.
    widgets.noninteractive.fg_stroke.color = Color32::from_gray(40);
    widgets.inactive.fg_stroke.color = Color32::from_gray(30);
    visuals.weak_text_color = Some(Color32::from_gray(100));
    // Scroll bars drawn in the (now dark) text colour: faded, so they do not read as black bars.
    style.spacing.scroll.active_handle_opacity = 0.35;
    style.spacing.scroll.interact_handle_opacity = 0.55;
    // Borders: separators, frames and buttons get a visible edge.
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_gray(175));
    visuals.window_stroke = Stroke::new(1.0, Color32::from_gray(175));
    widgets.inactive.weak_bg_fill = Color32::from_gray(226);
    widgets.inactive.bg_fill = Color32::from_gray(226);
    widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(200));
    widgets.hovered.weak_bg_fill = Color32::from_gray(214);
    widgets.hovered.bg_fill = Color32::from_gray(214);
    // The accent: a stronger blue for selections, links and the chosen mode.
    visuals.selection.bg_fill = Color32::from_rgb(155, 198, 240);
    visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(0, 60, 125));
    visuals.hyperlink_color = Color32::from_rgb(0, 95, 180);
}

/// Gives egui's buttons the look of the bar's Step and Reset, in both themes: no grey fill, a
/// thin border, rounded 8, and a light accent fill under the pointer.
pub(crate) fn outline_buttons(style: &mut egui::Style) {
    let visuals = &mut style.visuals;
    let border = visuals.widgets.noninteractive.bg_stroke;
    let accent = visuals.hyperlink_color;
    let widgets = &mut visuals.widgets;
    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    widgets.inactive.bg_stroke = border;
    widgets.hovered.weak_bg_fill = accent.gamma_multiply(0.12);
    widgets.active.weak_bg_fill = accent.gamma_multiply(0.22);
    widgets.open.weak_bg_fill = accent.gamma_multiply(0.12);
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = egui::CornerRadius::same(8);
        state.expansion = 0.0;
    }
}

/// The contrast ratio of colour `a`, drawn over the opaque `b`, against `b`: from 1 (the same) to
/// 21 (black on white), as WCAG defines it.
#[cfg(test)]
fn contrast(a: Color32, b: Color32) -> f32 {
    // Colours are premultiplied: a faded one shows the background through.
    let keep = 1.0 - f32::from(a.a()) / 255.0;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0..=255"
    )]
    let over = |x: u8, y: u8| (f32::from(x) + f32::from(y) * keep).round().min(255.0) as u8;
    let a = Color32::from_rgb(over(a.r(), b.r()), over(a.g(), b.g()), over(a.b(), b.b()));
    let luminance = |c: Color32| {
        let channel = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    };
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_text_reads_on_its_panels() {
        let mut style = egui::Style {
            visuals: egui::Visuals::light(),
            ..Default::default()
        };
        // egui's own supporting text is too pale: this is what the change is for.
        assert!(contrast(style.visuals.weak_text_color(), style.visuals.panel_fill) < 4.5);
        strengthen_light(&mut style);
        let v = &style.visuals;
        for background in [
            v.panel_fill,
            v.extreme_bg_color,
            v.widgets.inactive.weak_bg_fill,
        ] {
            for (what, text) in [
                ("text", v.text_color()),
                ("supporting text", v.weak_text_color()),
                ("link", v.hyperlink_color),
                ("accent", v.selection.stroke.color),
            ] {
                let ratio = contrast(text, background);
                assert!(ratio >= 4.5, "{what} on {background:?}: {ratio:.2}");
            }
        }
        // A selected item: its text in the accent on the selection's fill.
        let ratio = contrast(v.selection.stroke.color, v.selection.bg_fill);
        assert!(ratio >= 4.5, "selected: {ratio:.2}");
    }

    #[test]
    fn buttons_have_a_border_and_no_fill_in_both_themes() {
        for visuals in [egui::Visuals::light(), egui::Visuals::dark()] {
            let mut style = egui::Style {
                visuals,
                ..Default::default()
            };
            outline_buttons(&mut style);
            let w = &style.visuals.widgets;
            assert_eq!(w.inactive.weak_bg_fill, Color32::TRANSPARENT);
            assert!(w.inactive.bg_stroke.width > 0.0);
            assert_ne!(w.hovered.weak_bg_fill, Color32::TRANSPARENT);
        }
    }
}
