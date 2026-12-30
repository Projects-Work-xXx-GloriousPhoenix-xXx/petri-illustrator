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
    let mut out = ctx.run_ui(input, |ui| delay_editor(ui, delay, &Delay::default()));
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

/// A queue with one server.
fn queue() -> Net {
    let mut net = Net::new("queue");
    let [ready, line, free, done] = [1, 0, 1, 0].map(|n| net.add_place("", n));
    let (come, serve) = (net.add_transition("", 0), net.add_transition("", 0));
    net[come].delay = petri_core::Delay::Exponential { mean: 1.0 };
    net[serve].delay = petri_core::Delay::Exponential { mean: 0.7 };
    for (p, t) in [(ready, come), (line, serve), (free, serve)] {
        net.add_input(p, t, 1, "standard");
    }
    for (t, p) in [(come, ready), (come, line), (serve, free), (serve, done)] {
        net.add_output(t, p, 1);
    }
    net
}

#[test]
fn a_run_goes_back_step_by_step_and_on_again_as_before() {
    let (net, registry) = (queue(), ArcKindRegistry::with_builtins());
    let mut panel = SimPanel {
        warmup: 3.0,
        ..SimPanel::default()
    };
    let state = |panel: &SimPanel| {
        let run = panel.run.as_ref().unwrap();
        (
            run.time(),
            run.marking().clone(),
            run.statistics(),
            panel.trace.clone(),
        )
    };
    assert!(!panel.can_step_back());
    let mut before = Vec::new();
    for _ in 0..60 {
        panel.step(&net, &registry).unwrap();
        before.push(state(&panel));
    }
    while let Some(known) = before.pop() {
        assert_eq!(state(&panel), known);
        assert!(panel.can_step_back());
        panel.step_back(&net, &registry).unwrap().unwrap();
    }
    // At the start there is nothing before.
    assert!(!panel.can_step_back());
    assert_eq!(panel.step_back(&net, &registry), Ok(None));
    assert_eq!(state(&panel).0, 0.0);
}

#[test]
fn from_the_end_of_a_long_run_one_goes_back_to_its_last_step() {
    let (net, registry) = (queue(), ArcKindRegistry::with_builtins());
    let mut panel = SimPanel {
        end: 20_000.0,
        ..SimPanel::default()
    };
    panel.exact_moves = false;
    panel.run(&net, &registry).unwrap();
    while !panel.tick(&net, &registry, 1e9).unwrap() {}
    let steps = |panel: &SimPanel| panel.run.as_ref().unwrap().steps();
    let (all, end) = (steps(&panel), panel.run.as_ref().unwrap().statistics());
    let back = panel.step_back(&net, &registry).unwrap().unwrap();
    assert!(back < 20_000.0 && steps(&panel) == all);
    for k in 1..=200 {
        panel.step_back(&net, &registry).unwrap().unwrap();
        assert_eq!(steps(&panel), all - k);
    }
    // And the run comes to the same end.
    panel.run(&net, &registry).unwrap();
    while !panel.tick(&net, &registry, 1e9).unwrap() {}
    let again = panel.run.as_ref().unwrap().statistics();
    assert_eq!(steps(&panel), all);
    assert_eq!(again.transitions[1].ends, end.transitions[1].ends);
}
