//! Taking what was done to the copies drawn back to the model.

use std::collections::HashMap;

use petri_core::{
    ArcLook, CopyLook, CrossingLook, Direction, Group, LineId, Net, PlaceId, TransitionId, View,
};

use super::{Origin, Origins, condition, transition_id, usual_name};
use crate::diagram::place_id;

/// `model` with what was done to `net`, which was [`drawn`](super::drawn) from it: everything done to nodes and
/// arcs there is one of, and the looks of the copies of the others.
pub(crate) fn kept(model: &Net, net: &Net, from: &Origins) -> Net {
    let mut kept = model.clone();
    if (net.places.len(), net.transitions.len(), net.arcs.len())
        != (from.places.len(), from.transitions.len(), from.arcs.len())
    {
        // Nodes or arcs were added or removed: those of the model stay.
        return kept;
    }
    kept.name.clone_from(&net.name);
    // Parameters and colours may get other values here, not other names.
    if kept.symbols != net.symbols
        && kept.symbols.len() <= net.symbols.len()
        && (kept.symbols.iter().zip(&net.symbols)).all(|(a, b)| a.name == b.name)
    {
        kept.symbols.clone_from(&net.symbols);
        // A value that does not fit is reported in the view of the objects too.
        let _ = kept.apply_symbols();
    }
    if kept.colours.len() <= net.colours.len()
        && (kept.colours.iter().zip(&net.colours)).all(|(a, b)| a.name == b.name)
    {
        kept.colours.clone_from(&net.colours);
    }
    for (own, object) in kept.objects.iter_mut().zip(&net.objects) {
        own.priority = object.priority;
    }
    for (place, o) in net.places.iter().zip(&from.places) {
        let own = &mut kept.places[o.index];
        if o.single() {
            *own = petri_core::Place {
                object: own.object,
                role: own.role,
                shared: own.shared,
                reference: own.reference,
                copy_references: std::mem::take(&mut own.copy_references),
                ..place.clone()
            };
            continue;
        }
        let name = usual_name(&own.name, o.copy);
        own.layouts.copies.resize_with(o.of, CopyLook::default);
        own.layouts.copies[o.copy] = CopyLook {
            at: Some(place.position),
            label: place.layouts.net_label,
            turn: None,
            name: (place.name != name).then(|| place.name.clone()),
            color: place.color.unlike(own.color),
        };
    }
    // The place a number is from, whichever of its copies is drawn there.
    let whole = |p: PlaceId| (from.places.get(p.0 as usize)).map(|o| place_id(o.index));
    for (transition, o) in net.transitions.iter().zip(&from.transitions) {
        let own = &mut kept.transitions[o.index];
        if o.single() {
            *own = petri_core::Transition {
                object: own.object,
                role: own.role,
                ..transition.clone()
            };
            own.move_number_source(&whole);
            continue;
        }
        let name = usual_name(&own.name, o.copy);
        own.layouts.copies.resize_with(o.of, CopyLook::default);
        own.layouts.copies[o.copy] = CopyLook {
            at: Some(transition.position),
            label: transition.layouts.net_label,
            turn: Some(transition.turn(View::Net)),
            name: (transition.name != name).then(|| transition.name.clone()),
            color: transition.color.unlike(own.color),
        };
    }
    for ((arc, o), usual) in net.arcs.iter().zip(&from.arcs).zip(&from.usual) {
        let own = &mut kept.arcs[o.index];
        if o.single() {
            *own = petri_core::Arc {
                place: own.place,
                transition: own.transition,
                ..arc.clone()
            };
            own.move_number_source(&whole);
            continue;
        }
        let look = ArcLook {
            bends: arc.bends.get(View::Net).to_vec(),
            ends: arc.bends.ends(View::Net),
            color: arc.color,
            order: arc.order,
        };
        own.bends.copies.resize(o.of, None);
        own.bends.copies[o.copy] = (look != *usual).then_some(look);
    }
    for arc in &mut kept.arcs {
        if arc.bends.copies.iter().all(Option::is_none) {
            arc.bends.copies.clear();
        }
    }
    kept.crossings.retain(|c| c.view != View::Net);
    kept.crossings.extend(crossings_kept(model, net, from));
    let place = |p: PlaceId| {
        let o = from.places.get(p.0 as usize)?;
        o.single().then(|| place_id(o.index))
    };
    let transition = |t: TransitionId| {
        let o = from.transitions.get(t.0 as usize)?;
        o.single().then(|| transition_id(o.index))
    };
    // A condition on single copies is of this drawing only.
    let had = condition_drawn(model, from).is_some();
    if (had || !net.stop_when.is_empty())
        && let Some(condition) = condition(&net.stop_when, &place, &transition)
    {
        kept.stop_when = condition;
    }
    // Neither is a time from or to a single copy.
    let shown = |t: &petri_core::TokenTime| times_drawn(model, t, from).is_some();
    let mut times: Vec<_> = (model.token_times.iter())
        .filter(|t| !shown(t))
        .cloned()
        .collect();
    times.extend(net.token_times.iter().filter_map(|t| t.moved(&place)));
    if times.len() != model.token_times.len()
        || !times.iter().all(|t| model.token_times.contains(t))
    {
        kept.token_times = times;
    }
    kept
}

/// `time` of the model in the net drawn, if both its places are there once.
fn times_drawn(
    model: &Net,
    time: &petri_core::TokenTime,
    from: &Origins,
) -> Option<petri_core::TokenTime> {
    time.moved(&|p| {
        let p = model.resolve(p);
        let at = (from.places.iter()).position(|o| o.index == p.0 as usize)?;
        from.places[at].single().then(|| place_id(at))
    })
}

/// Whether the condition of the model can be shown in the net drawn.
fn condition_drawn(model: &Net, from: &Origins) -> Option<Group> {
    let place = |p: PlaceId| {
        let p = model.resolve(p);
        let o = (from.places.iter()).find(|o| o.index == p.0 as usize)?;
        o.single().then_some(p)
    };
    let transition = |t: TransitionId| {
        let o = (from.transitions.iter()).find(|o| o.index == t.0 as usize)?;
        o.single().then_some(t)
    };
    condition(&model.stop_when, &place, &transition)
}

fn crossings_kept<'a>(
    model: &'a Net,
    net: &'a Net,
    from: &'a Origins,
) -> impl Iterator<Item = CrossingLook> + 'a {
    let lines: HashMap<(PlaceId, TransitionId, Direction), Origin> = (net.arcs.iter())
        .zip(&from.arcs)
        .map(|(a, &o)| ((a.place, a.transition, a.direction), o))
        .collect();
    let line = move |line: LineId| match line {
        LineId::Arc {
            place,
            transition,
            direction,
        } => {
            let o = lines.get(&(place, transition, direction))?;
            let copy = u32::try_from(o.copy).unwrap_or(u32::MAX);
            Some((LineId::from(&model.arcs[o.index]), copy))
        }
        LineId::Link(_) => None,
    };
    net.crossings.iter().filter_map(move |c| {
        let mut both = [line(c.lines[0])?, line(c.lines[1])?];
        both.sort_unstable();
        Some(CrossingLook {
            lines: both.map(|(line, _)| line),
            copies: both.map(|(_, copy)| copy),
            ..*c
        })
    })
}
