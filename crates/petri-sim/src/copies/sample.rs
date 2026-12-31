//! A few of the copies of objects there are too many of to draw.

use super::{Origins, WrittenOut, expand};
use petri_core::{Net, ObjectId, PlaceId, TransitionId};

/// Of an object with more copies than this, only the first two and the last are written out, and
/// of the third the places the second leads to.
const SHOWN: u32 = 4;

/// Which copy, from 0, of `count` the one numbered `k` of those written out is.
fn full(k: usize, count: u32) -> usize {
    if count > SHOWN && k + 1 == SHOWN as usize {
        count as usize - 1
    } else {
        k
    }
}

/// As [`write_out`](super::write_out), but of an object with many copies only the first two and
/// the last. Not for a run: the rest are missing.
#[must_use]
pub fn write_out_ends(net: &Net, most: usize) -> Option<WrittenOut> {
    let mut small = net.clone();
    let many = |o: ObjectId| net.objects[o.0 as usize].count > SHOWN;
    let last = |count: u32| count as usize - 1;
    for object in small.objects.iter_mut().filter(|o| o.count > SHOWN) {
        pick(&mut object.copies, last(object.count));
        pick(&mut object.copy_symbols, last(object.count));
        object.count = SHOWN;
        object.count_symbol = None;
    }
    for place in &mut small.places {
        if let Some(o) = net.counted_around(place.object).filter(|&o| many(o)) {
            pick(
                &mut place.copy_references,
                last(net.objects[o.0 as usize].count),
            );
        }
    }
    let all = expand(&small)?;
    // Of node `i` of `origins`, copy `k`: whether it is in a third copy, its number among all, and
    // how many there are.
    let number = |origins: &Origins, copy: usize| -> (bool, usize, usize) {
        let i = origins.of(copy);
        let k = copy - origins.copies(i).start;
        origins
            .around(i)
            .iter()
            .fold((false, 0, 1), |(third, n, of), &(o, _)| {
                let count = net.objects[o.0 as usize].count;
                let digit = origins.copy_in(i, k, o).unwrap_or(0);
                let third = third || (many(o) && digit == 2);
                (
                    third,
                    n * count as usize + full(digit, count),
                    of * count as usize,
                )
            })
    };
    let mut written = WrittenOut {
        places: (0..all.net.places.len())
            .map(|i| all.places.of(i))
            .collect(),
        transitions: (0..all.net.transitions.len())
            .map(|i| all.transitions.of(i))
            .collect(),
        place_copies: Vec::new(),
        transition_copies: Vec::new(),
        arcs: all.arcs,
        net: all.net,
    };
    let places: Vec<_> = (0..written.places.len())
        .map(|i| number(&all.places, i))
        .collect();
    let transitions: Vec<_> = (0..written.transitions.len())
        .map(|i| number(&all.transitions, i))
        .collect();
    let (kept, arcs) = (written.net.arcs.iter().zip(&written.arcs))
        .filter(|(a, _)| !transitions[a.transition.0 as usize].0)
        .map(|(a, &i)| (a.clone(), i))
        .unzip();
    (written.net.arcs, written.arcs) = (kept, arcs);
    let used: std::collections::HashSet<PlaceId> =
        written.net.arcs.iter().map(|a| a.place).collect();
    for i in (0..transitions.len()).rev() {
        if transitions[i].0 {
            let _ = written.net.remove_transition(TransitionId(crate::id(i)));
            written.transitions.remove(i);
        } else {
            written
                .transition_copies
                .push((transitions[i].1, transitions[i].2));
        }
    }
    written.transition_copies.reverse();
    let mut gone = Vec::new();
    for (i, &(third, copy, of)) in places.iter().enumerate() {
        let id = PlaceId(crate::id(i));
        if third && !used.contains(&id) {
            gone.push(id);
        } else {
            written.place_copies.push((copy, of));
        }
    }
    for id in gone.iter().rev() {
        written.places.remove(id.0 as usize);
    }
    written.net.remove_places(&gone);
    (written.net.places.len() + written.net.transitions.len() <= most).then_some(written)
}

/// Leaves the values of the first three copies and of the one numbered `last`.
fn pick<T: Default + Clone>(values: &mut Vec<T>, last: usize) {
    if values.is_empty() {
        return;
    }
    let end = values.get(last).cloned().unwrap_or_default();
    values.resize_with(SHOWN as usize - 1, T::default);
    values.push(end);
}
