use petri_core::{Delay, Net, NumberSource, Numbers, PerUnit, TakenFirst};

/// The net "Mail".
pub fn create_mail() -> Net {
    let mut net = Net::new("Mail");
    let queue = net.add_place("Queue", 2);
    net[queue].numbers = Some(Numbers {
        first: TakenFirst::Smallest,
        initial: vec![500.0, 0.5],
    });
    let sent = net.add_place("Sent", 0);
    net[sent].numbers = Some(Numbers {
        first: TakenFirst::Arrival,
        initial: vec![],
    });

    let send = net.add_transition("Send", 0);
    net[send].per_unit = Some(PerUnit { factor: 2.0, of: Some(queue) });
    net.add_input(queue, send, 1, "standard");
    net.add_output(send, sent, 1);
    if let Some(arc) = net.arcs.last_mut() {
        arc.number = Some(NumberSource::Of(queue));
    }
    net.add_output(send, queue, 1);
    if let Some(arc) = net.arcs.last_mut() {
        arc.number = Some(NumberSource::Law(Delay::Exponential { mean: 9.0 }));
    }

    net
}
