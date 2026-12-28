//! Tests of [`super`].

use super::chooser::{GREYS, from_hsl, to_hsl};
use super::{arcs_at, common, links_at};
use crate::diagram::Node;
use eframe::egui;
use petri_core::{Net, Rgb, View};

#[test]
fn hsl_goes_to_rgb_and_back() {
    for (rgb, hsl) in [
        ([255, 0, 0], [0.0, 1.0, 0.5]),
        ([0, 128, 0], [120.0, 1.0, 0.251]),
        ([0, 0, 255], [240.0, 1.0, 0.5]),
        ([128, 128, 128], [0.0, 0.0, 0.502]),
        ([255, 255, 255], [0.0, 0.0, 1.0]),
    ] {
        let found = to_hsl(Rgb(rgb));
        for (a, b) in found.into_iter().zip(hsl) {
            assert!((a - b).abs() < 0.01, "{rgb:?}: {found:?}");
        }
        assert_eq!(from_hsl(hsl), Rgb(rgb));
    }
    for r in (0..=255).step_by(15) {
        for g in (0..=255).step_by(17) {
            for b in (0..=255).step_by(51) {
                let color = Rgb([r, g, b]);
                assert_eq!(from_hsl(to_hsl(color)), color);
            }
        }
    }
}

#[test]
fn a_node_has_arcs_in_and_out_and_in_the_net_those_of_its_references() {
    let mut net = Net::new("arcs");
    let p = net.add_place("P", 1);
    let (t, u) = (net.add_transition("T", 0), net.add_transition("U", 0));
    net.add_input(p, t, 1, "standard");
    net.add_output(t, p, 1);
    let r = net.add_place("", 0);
    net.places[r.0 as usize].reference = Some(p);
    net.add_input(r, u, 1, "standard");
    assert_eq!(arcs_at(&net, Node::Place(p), true), [1]);
    assert_eq!(arcs_at(&net, Node::Place(p), false), [0]);
    assert_eq!(arcs_at(&net, Node::Transition(t), true), [0]);
    assert_eq!(arcs_at(&net, Node::Transition(t), false), [1]);
    net.view = petri_core::View::Net;
    assert_eq!(arcs_at(&net, Node::Place(p), false), [0, 2]);

    assert_eq!(
        common([0, 2].into_iter().map(|i: usize| net.arcs[i].color)),
        Some(None)
    );
    net.arcs[2].color = Some(GREYS[0]);
    assert_eq!(
        common([0, 2].into_iter().map(|i: usize| net.arcs[i].color)),
        None
    );
    assert_eq!(
        common(std::iter::once(net.arcs[2].color)),
        Some(Some(GREYS[0]))
    );
}
#[test]
fn links_keep_their_colour_when_they_lead_elsewhere() {
    use crate::diagram;
    let mut net = Net::new("N");
    for x in [0.0, 100.0, 200.0] {
        diagram::add_place(&mut net, egui::Pos2::new(x, 0.0));
    }
    let p = [0, 1, 2].map(diagram::place_id);
    diagram::connect_reference(&mut net, p[0], p[1]);
    net.view = View::Objects;
    assert_eq!(links_at(&net, p[0]), [p[0]]);
    assert_eq!(links_at(&net, p[1]), [p[0]]);
    assert!(links_at(&net, p[2]).is_empty());
    net.places[p[0].0 as usize].line.color = Some(GREYS[1]);
    net.places[p[0].0 as usize].line.objects.bends = vec![[50.0, 50.0]];
    diagram::connect_reference(&mut net, p[0], p[2]);
    let line = &net.places[p[0].0 as usize].line;
    assert_eq!(
        (line.color, line.objects.is_empty()),
        (Some(GREYS[1]), true)
    );
    // As a copy's link leads there.
    net.places[p[0].0 as usize].copy_references = vec![None, Some(p[1])];
    assert_eq!(links_at(&net, p[1]), [p[0]]);
    net.view = View::Net;
    assert!(links_at(&net, p[0]).is_empty());
}

#[test]
fn the_nodes_selected_are_painted_together() {
    use crate::diagram;
    let mut app = crate::app::App::default();
    let p = diagram::add_place(&mut app.net, egui::Pos2::ZERO);
    let t = diagram::add_transition(&mut app.net, egui::Pos2::new(100.0, 0.0));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.node_color(ui, &[p, t]));
        output.textures_delta.clear();
        output
    };
    // The button of the colour, then a colour of its window.
    let grey = GREYS[1].to_string();
    for name in ["Default", grey.as_str()] {
        frame(Vec::new());
        let output = frame(Vec::new());
        let update = output.platform_output.accesskit_update.unwrap();
        // The topmost of that name.
        let r = (update.nodes.iter())
            .filter(|(_, node)| node.label() == Some(name))
            .filter_map(|(_, node)| node.bounds())
            .min_by(|a, b| a.y0.total_cmp(&b.y0))
            .unwrap();
        #[expect(clippy::cast_possible_truncation, reason = "a place in the window")]
        let pos = egui::Pos2::new(((r.x0 + r.x1) / 2.0) as f32, ((r.y0 + r.y1) / 2.0) as f32);
        frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }
    // The first button is that of the outline: the fill stays.
    let painted = petri_core::NodeColors {
        outline: Some(GREYS[1]),
        fill: None,
    };
    assert_eq!([p.color(&app.net), t.color(&app.net)], [painted; 2]);
}
