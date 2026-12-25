use petri_core::{Delay, Net, ObjectId, PlaceId, TransitionId};

/// The Petri object "Source" in a net.
#[derive(Debug, Clone, Copy)]
pub struct Source {
    pub object: ObjectId,
    pub queue: PlaceId,
    pub arrive: TransitionId,
}

/// Adds the Petri object "Source" to `net`.
pub fn create_source(net: &mut Net) -> Source {
    let object = net.add_object("Source", 0);

    let queue = net.add_place("Queue", 4);
    net[queue].object = Some(object);

    let arrive = net.add_transition("Arrive", 0);
    net[arrive].object = Some(object);
    net[arrive].delay = Delay::Exponential { mean: 1.0 };
    net.add_output(arrive, queue, 1);

    Source { object, queue, arrive }
}
