use petri_core::{Delay, Net};

/// The net "Shop".
pub fn create_shop(mean_time: f64, n: f64) -> Net {
    let mut net = Net::new("Shop");
    let source = net.add_object("Source", 0);
    let service_desk = net.add_object("Service desk", 3);
    net[service_desk].count = 3;
    let цех_1 = net.add_object("Цех \"1\"", 1);
    net[цех_1].parent = Some(service_desk);

    let queue = net.add_place("Queue", 4);
    let on = net.add_place("On", 2);
    let оброблено = net.add_place("Оброблено", 0);
    let queue_ref = net.add_place("", 0);
    let in_ref = net.add_place("in", 0);
    net[queue].object = Some(source);
    for p in [on, оброблено, queue_ref] {
        net[p].object = Some(service_desk);
    }
    net[in_ref].object = Some(цех_1);
    net[queue_ref].reference = Some(queue);
    net[in_ref].reference = Some(оброблено);

    let arrive = net.add_transition("Arrive", 0);
    net[arrive].object = Some(source);
    net[arrive].delay = Delay::Exponential { mean: 1.0 };
    net.add_output(arrive, queue, 1);

    let serve = net.add_transition("Serve", 1);
    net[serve].object = Some(service_desk);
    net[serve].delay = Delay::Uniform { mean: mean_time, spread: 1.5 };
    net[serve].channels = Some(n as u32);
    net.add_input(queue_ref, serve, 1, "standard");
    net.add_input(on, serve, 1, "hold");
    net.add_output(serve, оброблено, n as i64);

    let pay = net.add_transition("Pay", 0);
    net[pay].object = Some(цех_1);
    net[pay].delay = Delay::Empirical { points: vec![[0.0, 0.0], [2.0, 1.0]] };
    net[pay].probability = 0.5;
    net.add_input(in_ref, pay, 1, "standard");
    net.add_input(in_ref, pay, 5, "inhibitor");

    net
}
