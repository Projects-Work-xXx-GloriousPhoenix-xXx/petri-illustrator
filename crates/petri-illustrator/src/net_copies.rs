//! The view of the net with every copy of the objects ×N drawn (see
//! [`petri_core::PetriObject::count`]): each copy leads to places of its own, so one drawn for
//! all would show arcs no copy has.
//!
//! The canvas then shows a net made from the model, and the model waits in `stash`, as it does
//! while a template is shown. What is done to the drawing of a copy (its place, name, colours,
//! bends) is kept in the model, by the number of the copy; the net itself is changed in the view
//! of the objects.

mod keep;
pub(crate) use keep::kept;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use eframe::egui::{Rect, Vec2};
use petri_core::{
    ArcBends, ArcLook, Condition, CrossingLook, Group, LineId, Measure, Net, PlaceId, Quantity,
    TransitionId, View,
};

use crate::app::{App, Mode};
use crate::diagram::{self, Node, Selection, place_id};
use crate::i18n::tr;

/// The most nodes a net may have with its copies drawn: with more, one copy stands for all.
const MOST_DRAWN: usize = 300;

/// Least space between copies that have no place of their own yet.
const GAP: f32 = 100.0;

/// Which element of the model one of the net drawn is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) index: usize,
    /// The number of the copy, from 0.
    pub(crate) copy: usize,
    /// How many copies there are.
    pub(crate) of: usize,
}

impl Origin {
    fn single(self) -> bool {
        self.of == 1
    }
}

/// Where the elements of the net drawn come from, by their indices.
#[derive(Debug, Clone, Default)]
pub(crate) struct Origins {
    pub(crate) places: Vec<Origin>,
    pub(crate) transitions: Vec<Origin>,
    pub(crate) arcs: Vec<Origin>,
}

fn transition_id(i: usize) -> TransitionId {
    TransitionId(u32::try_from(i).unwrap_or(u32::MAX))
}

fn origins(of: &[usize]) -> Vec<Origin> {
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for &i in of {
        *counts.entry(i).or_default() += 1;
    }
    let mut next: HashMap<usize, usize> = HashMap::new();
    of.iter()
        .map(|&index| {
            let copy = next.entry(index).or_default();
            *copy += 1;
            Origin {
                index,
                copy: *copy - 1,
                of: counts[&index],
            }
        })
        .collect()
}

/// What copy `copy` of something called `name` is called unless it has a name of its own.
fn usual_name(name: &str, copy: usize) -> String {
    format!("{name} {}", copy + 1)
}

/// How a copy of arc `arc` of the model is drawn unless it has a look of its own. A line to a
/// place that is one for all the copies goes another way from each.
fn usual_look(arc: &petri_core::Arc, whole: bool) -> ArcLook {
    ArcLook {
        bends: if whole {
            arc.bends.get(View::Net).to_vec()
        } else {
            Vec::new()
        },
        color: arc.color,
        order: arc.order,
    }
}

/// The net that `model`, shown in the view of the net, stands for with the copies of its objects
/// drawn; `None` if it has none or too many.
pub(crate) fn drawn(model: &Net) -> Option<(Net, Origins)> {
    if model.view != View::Net || model.objects.iter().all(|o| o.count < 2) {
        return None;
    }
    let written = petri_sim::write_out(model, MOST_DRAWN)?;
    let mut net = written.net;
    let mut from = Origins {
        places: origins(&written.places),
        transitions: origins(&written.transitions),
        arcs: origins(&written.arcs),
    };
    net.view = View::Net;
    net.views = model.views_made();
    net.symbols.clone_from(&model.symbols);
    for object in &mut net.objects {
        object.count = 1;
        object.template = None;
        object.values.clear();
        object.copies.clear();
    }
    // A reference is its place here.
    let references: Vec<PlaceId> = (0..net.places.len())
        .filter(|&i| model.places[from.places[i].index].reference.is_some())
        .map(place_id)
        .collect();
    from.places
        .retain(|o| model.places[o.index].reference.is_none());
    net.remove_places(&references);

    let spots = spots(model, &from);
    for (i, o) in from.places.iter().enumerate() {
        let place = &mut net.places[i];
        place.shared = false;
        if o.single() {
            continue;
        }
        let look = place.layouts.copies.get(o.copy).cloned();
        let look = look.unwrap_or_default();
        place.layouts.copies.clear();
        place.name = (look.name).unwrap_or_else(|| usual_name(&place.name, o.copy));
        place.position = look.at.unwrap_or(spots.0[i]);
        place.layouts.net_label = look.label.or(place.layouts.net_label);
        place.color = look.color.or(place.color);
    }
    for (i, o) in from.transitions.iter().enumerate() {
        if o.single() {
            continue;
        }
        let transition = &mut net.transitions[i];
        let look = transition.layouts.copies.get(o.copy).cloned();
        let look = look.unwrap_or_default();
        transition.layouts.copies.clear();
        transition.name = (look.name).unwrap_or_else(|| usual_name(&transition.name, o.copy));
        transition.position = look.at.unwrap_or(spots.1[i]);
        transition.layouts.net_label = look.label.or(transition.layouts.net_label);
        transition.color = look.color.or(transition.color);
        let usual = transition.orientation;
        transition.layouts.net_turn =
            (look.turn.or(transition.layouts.net_turn)).filter(|turn| *turn != usual);
    }
    for (i, o) in from.arcs.iter().enumerate() {
        if o.single() {
            continue;
        }
        let whole = !from.places[net.arcs[i].place.0 as usize].single()
            && model.next_copy_of(model.arcs[o.index].place).is_none();
        let arc = &mut net.arcs[i];
        let own = arc.bends.copies.get(o.copy).cloned().flatten();
        let look = own.unwrap_or_else(|| usual_look(&model.arcs[o.index], whole));
        arc.bends = ArcBends {
            net: Some(look.bends),
            ..ArcBends::default()
        };
        arc.color = look.color;
        arc.order = look.order;
    }
    net.crossings = crossings_drawn(model, &net, &from);
    let place = |p: PlaceId| {
        let p = model.resolve(p);
        let at = (from.places.iter()).position(|o| o.index == p.0 as usize)?;
        from.places[at].single().then(|| place_id(at))
    };
    let transition = |t: TransitionId| {
        let at = (from.transitions.iter()).position(|o| o.index == t.0 as usize)?;
        from.transitions[at].single().then(|| transition_id(at))
    };
    net.stop_when = condition(&model.stop_when, &place, &transition).unwrap_or_default();
    Some((net, from))
}

/// Where the copies go that were not placed yet: the first where the model has it, each other
/// beside all that is there, as a whole.
fn spots(model: &Net, from: &Origins) -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    let mut right = f32::NEG_INFINITY;
    for n in diagram::nodes(model) {
        right = right.max(n.position(model).x);
    }
    // The nodes copied together: those with as many copies of the same object at the top.
    let group = |n: Node, of: usize| {
        let o = n.object(model);
        let top = o.map(|o| model.ancestors(o).last().copied().unwrap_or(o));
        (top, of)
    };
    let all: Vec<(Node, Origin)> = (from.places.iter())
        .map(|&o| (Node::Place(place_id(o.index)), o))
        .chain((from.transitions.iter()).map(|&o| (Node::Transition(transition_id(o.index)), o)))
        .collect();
    let mut groups: Vec<((Option<petri_core::ObjectId>, usize), Rect)> = Vec::new();
    for &(n, o) in all.iter().filter(|(_, o)| !o.single()) {
        let key = group(n, o.of);
        let at = n.position(model);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, rect)) => rect.extend_with(at),
            None => groups.push((key, Rect::from_min_max(at, at))),
        }
    }
    let mut shifts = HashMap::new();
    for (key, rect) in groups {
        for copy in 1..key.1 {
            shifts.insert((key, copy), Vec2::new(right + GAP - rect.left(), 0.0));
            right += GAP + rect.width();
        }
    }
    let mut at = all.into_iter().map(|(n, o)| {
        let shift = shifts.get(&(group(n, o.of), o.copy));
        <[f32; 2]>::from(n.position(model) + shift.copied().unwrap_or(Vec2::ZERO))
    });
    let places = at.by_ref().take(from.places.len()).collect();
    (places, at.collect())
}

/// The looks of single crossings, which the model keeps by its own arcs and the numbers of their
/// copies, for the net drawn.
fn crossings_drawn(model: &Net, net: &Net, from: &Origins) -> Vec<CrossingLook> {
    let line = |line: LineId, copy: u32| {
        (from.arcs.iter())
            .position(|o| o.copy == copy as usize && LineId::from(&model.arcs[o.index]) == line)
            .map(|i| LineId::from(&net.arcs[i]))
    };
    (model.crossings.iter())
        .filter(|c| c.view == View::Net)
        .filter_map(|c| {
            let mut lines = [
                line(c.lines[0], c.copies[0])?,
                line(c.lines[1], c.copies[1])?,
            ];
            lines.sort_unstable();
            Some(CrossingLook {
                lines,
                copies: [0, 0],
                ..*c
            })
        })
        .collect()
}

/// `group` with the ids that `place` and `transition` give; `None` if one of its nodes has none.
fn condition(
    group: &Group,
    place: &impl Fn(PlaceId) -> Option<PlaceId>,
    transition: &impl Fn(TransitionId) -> Option<TransitionId>,
) -> Option<Group> {
    let measure = |m: &Measure| {
        Some(Measure {
            what: match m.what {
                Quantity::Tokens(p) => Quantity::Tokens(place(p)?),
                Quantity::Ended(t) => Quantity::Ended(transition(t)?),
                Quantity::Firing(t) => Quantity::Firing(transition(t)?),
                other => other,
            },
            colour: m.colour.clone(),
        })
    };
    let mut moved = group.clone();
    for part in &mut moved.of {
        match part {
            Condition::Test(test) => {
                test.left = measure(&test.left)?;
                if let Some(than) = &test.than {
                    test.than = Some(measure(than)?);
                }
            }
            Condition::Group(inner) => *inner = condition(inner, place, transition)?,
        }
    }
    Some(moved)
}

impl App {
    /// Whether the canvas shows the copies of objects ×N in the view of the net.
    pub(crate) fn copies_drawn(&self) -> bool {
        self.copies_from.is_some() && self.tab.is_none() && self.stash.is_some()
    }

    /// Whether `item` is drawn once for every copy of an object ×N: only its look is its own.
    pub(crate) fn is_a_copy(&self, item: Selection) -> bool {
        let Some(from) = self.copies_from.as_ref().filter(|_| self.copies_drawn()) else {
            return false;
        };
        let origin = match item {
            Selection::Node(Node::Place(p)) => from.places.get(p.0 as usize),
            Selection::Node(Node::Transition(t)) => from.transitions.get(t.0 as usize),
            Selection::Arc(i) => from.arcs.get(i),
            Selection::Object(_) | Selection::Link(_) => None,
        };
        origin.is_some_and(|o| !o.single())
    }

    /// Shows the copies where the net shown is a model in the view of the net.
    pub(crate) fn draw_copies(&mut self) {
        self.copies_from = None;
        if self.tab.is_some() || self.stash.is_some() {
            return;
        }
        if let Some((net, from)) = drawn(&self.net) {
            self.stash = Some(std::mem::replace(&mut self.net, net));
            self.copies_from = Some(from);
        }
        self.synced = self.net.clone();
    }

    /// The model behind the copies drawn, with what was done to them.
    pub(crate) fn model_of_copies(&self) -> Option<Net> {
        let (model, from) = (self.stash.as_ref()?, self.copies_from.as_ref()?);
        if self.tab.is_some() {
            return None;
        }
        // Looking at it changes nothing.
        Some(if self.net == self.synced {
            model.clone()
        } else {
            kept(model, &self.net, from)
        })
    }

    /// Takes over what was done to the copies drawn, and undoes what cannot be done there.
    pub(crate) fn keep_copies(&mut self) {
        let Some(mut model) = self.model_of_copies() else {
            return;
        };
        crate::templates::derive_all(&mut model);
        let condition = std::mem::take(&mut self.net.stop_when);
        let shown = std::mem::replace(&mut self.net, model);
        self.stash = None;
        self.draw_copies();
        self.net.stop_when.clone_from(&shown.stop_when);
        let undone = self.net != shown;
        self.net.stop_when = condition;
        self.synced = self.net.clone();
        if undone {
            let net = &self.net;
            self.selection.retain(|s| s.exists(net));
            self.moving.clear();
            self.drag = None;
            self.say_copies();
        }
    }

    /// Says what can be done to the copies drawn.
    pub(crate) fn say_copies(&mut self) {
        self.info(tr(
            "Here the copies of objects ×N can be moved, renamed and coloured. The net itself \
             is changed in the Objects view.",
        ));
    }

    /// After another drawing of the net is shown: a run goes on only in the same nodes.
    pub(crate) fn restart_for_copies(&mut self, before: bool) {
        if self.mode == Mode::Edit || before == self.copies_drawn() {
            return;
        }
        self.sim.reset();
        self.marking = petri_sim::initial_marking(&self.net, &self.registry);
        self.fired = 0;
        self.info(tr(
            "Started anew: the Petri net view runs every copy as nodes of its own.",
        ));
    }
}
