use petri_core::{Delay, Net, ObjectId, PlaceId, TransitionId};

/// The Petri object "Service desk" in a net.
#[derive(Debug, Clone, Copy)]
pub struct ServiceDesk {
    pub object: ObjectId,
    pub цех_1: ObjectId,
    pub on: PlaceId,
    pub оброблено: PlaceId,
    pub queue_ref: PlaceId,
    pub in_ref: PlaceId,
    pub serve: TransitionId,
    pub pay: TransitionId,
}

/// Adds the Petri object "Service desk" to `net`.
pub fn create_service_desk(net: &mut Net, queue: PlaceId, mean_time: f64, n: f64) -> ServiceDesk {
    let object = net.add_object("Service desk", 3);
    net[object].count = 3;
    let цех_1 = net.add_object("Цех \"1\"", 1);
    net[цех_1].parent = Some(object);

    let on = net.add_place("On", 2);
    let оброблено = net.add_place("Оброблено", 0);
    let queue_ref = net.add_place("", 0);
    let in_ref = net.add_place("in", 0);
    for p in [on, оброблено, queue_ref] {
        net[p].object = Some(object);
    }
    net[in_ref].object = Some(цех_1);
    net[queue_ref].reference = Some(queue);
    net[in_ref].reference = Some(оброблено);

    let serve = net.add_transition("Serve", 1);
    net[serve].object = Some(object);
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

    ServiceDesk {
        object,
        цех_1,
        on,
        оброблено,
        queue_ref,
        in_ref,
        serve,
        pay,
    }
}
