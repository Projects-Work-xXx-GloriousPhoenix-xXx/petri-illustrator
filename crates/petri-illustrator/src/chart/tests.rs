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

/// Clicks in the middle of `chart`, 400 by 300, after `move_by`; what it says.
fn click(chart: &Chart, move_by: Vec2) -> Option<[f64; 2]> {
    let ctx = egui::Context::default();
    let mut found = None;
    let mut at = Pos2::ZERO;
    for step in 0..4 {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let events = match step {
            0 => vec![],
            1 => vec![egui::Event::PointerMoved(at)],
            2 => vec![button(true)],
            _ => vec![button(false)],
        };
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            at = ui.cursor().min + Vec2::new(200.0, 150.0) + move_by;
            found = found.or(chart.ui(ui, Vec2::new(400.0, 300.0)));
        });
        out.textures_delta.clear();
    }
    found
}

#[test]
fn a_click_tells_the_point_under_it() {
    let cell = |x: f64, half: f64| Cell {
        at: [x, 1.0],
        half: [half, half],
        value: x,
        error: 0.0,
        best: false,
    };
    // The small one lies over the edge of the first large one.
    let mut map = Chart {
        cells: vec![cell(1.0, 0.5), cell(2.0, 0.5), cell(1.25, 0.125)],
        picks: true,
        picked: Some([2.0, 1.0]),
        ..Chart::default()
    };
    assert_eq!(click(&map, Vec2::new(60.0, 0.0)), Some([2.0, 1.0]));
    assert_eq!(click(&map, Vec2::new(-35.0, 0.0)), Some([1.25, 1.0]));
    map.picks = false;
    assert_eq!(click(&map, Vec2::new(60.0, 0.0)), None);

    let lines = Chart {
        lines: vec![Line {
            marks: true,
            points: vec![[1.0, 5.0], [2.0, 6.0], [3.0, 7.0]],
            ..Line::default()
        }],
        picks: true,
        picked: Some([1.0, 0.0]),
        ..Chart::default()
    };
    assert_eq!(click(&lines, Vec2::new(150.0, 0.0)), Some([3.0, 0.0]));
}
