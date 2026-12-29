//! Tests of the charts.

use super::*;

#[test]
fn marks_are_round_and_ranges_end_at_them() {
    assert_eq!(steps([0.0, 10.0], 5.0), (0.0, 2.0));
    assert_eq!(steps([3.0, 97.0], 5.0), (20.0, 20.0));
    assert_eq!(rounded([0.0, 9.3], 5.0), [0.0, 10.0]);
    let [a, b] = rounded([4.0, 4.0], 5.0);
    assert!(a < 4.0 && 4.0 < b, "one value has room around it");
    let texts = [0.0, 1234.6, 12.5, 0.012_345, -3.0, 1e-7].map(short);
    assert_eq!(texts, ["0", "1235", "12.5", "0.01235", "-3", "1.00e-7"]);
}

#[test]
fn an_error_says_how_many_digits_are_true() {
    assert_eq!(within(8.623, 1.846), "8.6 ± 1.8");
    assert_eq!(within(0.252_61, 0.004_463), "0.2526 ± 0.0045");
    assert_eq!(within(1204.4, 37.2), "1204 ± 37");
    assert_eq!(within(5.0, 0.0), "5");
}

#[test]
fn a_picture_has_the_values_and_their_errors() {
    let chart = Chart {
        x_name: "n".into(),
        y_name: "Queue".into(),
        lines: vec![Line {
            points: vec![[1.0, 4.0], [2.0, 2.5], [3.0, 2.0]],
            errors: vec![0.5, 0.2, 0.0],
            marks: true,
            ..Line::default()
        }],
        ..Chart::default()
    };
    let ctx = egui::Context::default();
    let mut svg = String::new();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let picture = chart.picture(ui.ctx(), "c").expect("something is drawn");
        svg = picture.svg(Some(Color32::WHITE));
    });
    out.textures_delta.clear();
    assert_eq!(svg.matches("<circle").count(), 3);
    assert!(svg.contains(">Queue<") && svg.contains(">2.5<"), "{svg}");
    let (at, told) = chart.told(2.2).expect("a point is near");
    assert_eq!((at, told), (2.0, vec!["n = 2".into(), "2.5 ± 0.2".into()]));
}
