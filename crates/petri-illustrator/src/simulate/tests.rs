//! Tests of [`super`].

use super::SimPanel;
use super::fields::{add_point, delay_editor};
use eframe::egui;
use petri_core::{ArcKindRegistry, Delay, Net, TransitionId};

fn frame(ctx: &egui::Context, events: Vec<egui::Event>, delay: &mut Delay) -> egui::FullOutput {
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| delay_editor(ui, delay));
    out.textures_delta.clear();
    out
}

/// Clicks the button labelled `label`, as the user would.
fn click(ctx: &egui::Context, label: &str, nth: usize, delay: &mut Delay) {
    let out = frame(ctx, Vec::new(), delay);
    let update = out
        .platform_output
        .accesskit_update
        .expect("accesskit is on");
    let mut buttons: Vec<egui::Pos2> = update
        .nodes
        .iter()
        .filter(|(_, n)| n.label() == Some(label))
        .filter_map(|(_, n)| n.bounds())
        .map(|b| {
            #[allow(clippy::cast_possible_truncation)]
            egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
        })
        .collect();
    buttons.sort_by(|a, b| a.y.total_cmp(&b.y));
    let at = buttons[nth];
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    frame(ctx, vec![egui::Event::PointerMoved(at)], delay);
    frame(ctx, vec![press(true)], delay);
    frame(ctx, vec![press(false)], delay);
}

/// The net in the picture: T1 takes P2's token for 0.25, then puts it back and one in P1.
fn loop_net() -> Net {
    let mut net = Net::new("loop");
    let p2 = net.add_place("P2", 1);
    let p1 = net.add_place("P1", 0);
    let t1 = net.add_transition("T1", 0);
    net.add_input(p2, t1, 1, "standard");
    net.add_output(t1, p2, 1);
    net.add_output(t1, p1, 1);
    net.transitions[t1.0 as usize].delay = Delay::Constant { value: 0.25 };
    net
}

#[test]
fn a_run_at_a_set_speed_shows_the_tokens_put_out_before_they_are_taken_again() {
    let registry = ArcKindRegistry::with_builtins();
    let net = loop_net();
    let mut sim = SimPanel::default(); // 1×
    sim.run(&net, &registry).unwrap();
    let frame = 0.05;
    let mut seen = None;
    for _ in 0..40 {
        sim.tick(&net, &registry, frame).unwrap();
        if sim.firing_count(TransitionId(0)) == 0 {
            seen = Some(sim.marking().unwrap().as_slice().to_vec());
            break;
        }
    }
    // The token went back to P2 and one is in P1; T1 has not taken it yet.
    assert_eq!(seen, Some(vec![1, 1]));
    // The model clock keeps its pace: after a second of real time, 4 firings have ended.
    for _ in 0..20 {
        sim.tick(&net, &registry, frame).unwrap();
    }
    let p1 = sim.marking().unwrap().as_slice()[1];
    assert!((4..=5).contains(&p1), "{p1} tokens in P1");
}

#[test]
fn without_exact_moves_a_run_does_not_stop_between_firings() {
    let registry = ArcKindRegistry::with_builtins();
    let net = loop_net();
    let mut sim = SimPanel {
        exact_moves: false,
        ..SimPanel::default()
    };
    sim.run(&net, &registry).unwrap();
    for _ in 0..40 {
        sim.tick(&net, &registry, 0.05).unwrap();
        assert_eq!(sim.firing_count(TransitionId(0)), 1);
    }
}

#[test]
fn the_buttons_of_an_empirical_law_add_and_remove_points() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut delay = Delay::Empirical {
        points: vec![[1.0, 0.0], [2.0, 0.5], [6.0, 1.0]],
    };
    frame(&ctx, Vec::new(), &mut delay);
    click(&ctx, "＋ point", 0, &mut delay);
    assert_eq!(
        delay,
        Delay::Empirical {
            points: vec![[1.0, 0.0], [2.0, 0.5], [4.0, 0.75], [6.0, 1.0]],
        }
    );
    click(&ctx, "Remove", 1, &mut delay);
    assert_eq!(
        delay,
        Delay::Empirical {
            points: vec![[1.0, 0.0], [4.0, 0.75], [6.0, 1.0]],
        }
    );
}

#[test]
fn a_new_point_puts_back_a_missing_end_and_then_splits_the_widest_step() {
    // The point with probability 1 was removed: it comes back first.
    let mut points = vec![[1.0, 0.0], [2.0, 0.5]];
    add_point(&mut points);
    assert_eq!(points, vec![[1.0, 0.0], [2.0, 0.5], [3.0, 1.0]]);
    // The one with probability 0 too.
    let mut points = vec![[2.0, 0.5], [3.0, 1.0]];
    add_point(&mut points);
    assert_eq!(points, vec![[2.0, 0.0], [2.0, 0.5], [3.0, 1.0]]);
    // Then the widest step is split, so repeated points spread out.
    let mut points = vec![[0.0, 0.0], [4.0, 1.0]];
    for _ in 0..3 {
        add_point(&mut points);
    }
    let probabilities: Vec<f64> = points.iter().map(|p| p[1]).collect();
    assert_eq!(probabilities, vec![0.0, 0.25, 0.5, 0.75, 1.0]);
    assert!(
        Delay::Empirical {
            points: points.clone()
        }
        .is_valid()
    );
}

/// 200 of the loop: the canvas shows one of them, the first unless another is chosen.
#[test]
fn the_canvas_shows_one_copy_of_a_counted_object() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = loop_net();
    let o = net.add_object("Camera", 0);
    net.objects[o.0 as usize].count = 200;
    for place in &mut net.places {
        place.object = Some(o);
    }
    net.transitions[0].object = Some(o);
    let mut sim = SimPanel::default();
    let started = |sim: &mut SimPanel, copy: u32| {
        sim.copies.insert(o, copy);
        let firing = sim.firing_count(TransitionId(0));
        let tokens = sim.marking().unwrap().as_slice()[0];
        assert_eq!(tokens, u64::from(firing == 0));
        firing
    };
    for steps in 1..=3 {
        sim.step(&net, &registry).unwrap();
        let all: usize = (1..=200).map(|copy| started(&mut sim, copy)).sum();
        assert_eq!(all, steps);
    }
    sim.copies.clear();
    assert_eq!(sim.copy(&net, o), 1);
    sim.copies.insert(o, 500);
    assert_eq!(sim.copy(&net, o), 200, "fewer since it was chosen");
}
