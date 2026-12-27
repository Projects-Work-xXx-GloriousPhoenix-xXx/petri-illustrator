use petri_core::{ColourValues, Delay, Net, Rgb, TokenColour};

/// The net "Shop".
pub fn create_shop() -> Net {
    let mut net = Net::new("Shop");
    for (name, color) in [("red", [255, 0, 9])] {
        if net.colour(name).is_none() {
            let name = name.to_owned();
            net.colours.push(TokenColour { name, color: Rgb(color) });
        }
    }

    let queue = net.add_place("Queue", 0);
    net[queue].coloured = [("red".into(), 3)].into();

    let serve = net.add_transition("Serve", 0);
    net[serve].by_colour = [
        ("red".into(), ColourValues { delay: Some(Delay::Empirical { points: vec![[0.0, 0.0], [2.0, 1.0]] }), priority: Some(1) }),
    ].into();
    net.add_input(queue, serve, 1, "standard");
    if let Some(arc) = net.arcs.last_mut() {
        arc.colours.any = true;
    }
    net.add_output(serve, queue, 0);
    if let Some(arc) = net.arcs.last_mut() {
        arc.colours.of = [("red".into(), 2)].into();
    }

    net
}
