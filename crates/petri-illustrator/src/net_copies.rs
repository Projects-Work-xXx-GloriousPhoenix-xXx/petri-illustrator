//! The view of the net with every copy of the objects ×N drawn (see
//! [`petri_core::PetriObject::count`]): each copy leads to places of its own, so one drawn for
//! all would show arcs no copy has.
//!
//! The canvas then shows a net made from the model, and the model waits in `stash`, as it does
//! while a template is shown. What is done to the drawing of a copy (its place, name, colours,
//! bends) is kept in the model, by the number of the copy; the net itself is changed in the view
//! of the objects.

mod keep;
mod spots;
mod way_back;
pub(crate) use keep::kept;
pub(crate) use spots::Gap;
use spots::{gaps, spots};
pub(crate) use way_back::edge;
use way_back::ways_back;
#[cfg(test)]
mod tests;

use petri_core::{
    ArcBends, ArcEnds, ArcLook, Condition, CrossingLook, Group, LineId, Measure, Net, PlaceId,
    Quantity, TransitionId, View,
};

use crate::app::{App, Mode};
use crate::diagram::{Node, Selection, place_id};
use crate::i18n::tr;

/// The most nodes a net may have with its copies drawn: with more, one copy stands for all.
const MOST_DRAWN: usize = 300;

/// Which element of the model one of the net drawn is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) index: usize,
    /// The number of the copy, from 0.
    pub(crate) copy: usize,
    /// How many copies there are.
    pub(crate) of: usize,
    /// Drawn the other way round: on its way back in a ring.
    pub(crate) mirrored: bool,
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
    /// Whether only the first and the last copies of some objects are drawn.
    pub(crate) sampled: bool,
    /// Where copies are left out.
    pub(crate) gaps: Vec<Gap>,
    /// How each arc is drawn unless it has a look of its own.
    usual: Vec<ArcLook>,
}

fn transition_id(i: usize) -> TransitionId {
    TransitionId(u32::try_from(i).unwrap_or(u32::MAX))
}

fn origins(of: &[usize], copies: &[(usize, usize)]) -> Vec<Origin> {
    (of.iter().zip(copies))
        .map(|(&index, &(copy, of))| Origin {
            index,
            copy,
            of,
            mirrored: false,
        })
        .collect()
}

/// What copy `copy` of something called `name` is called unless it has a name of its own.
fn usual_name(name: &str, copy: usize) -> String {
    format!("{name} {}", copy + 1)
}

/// How copy `o` of an arc of the model is drawn unless it has a look of its own. A line to a
/// place that is one for all the copies, or to one of the next copy, goes another way from each:
/// then `place`, where it goes, is not copied as the arc is.
fn usual_look(model: &Net, o: Origin, place: Origin) -> ArcLook {
    let arc = &model.arcs[o.index];
    let whole = !place.single() && model.next_copy_of(arc.place).is_none();
    ArcLook {
        bends: if whole {
            let side = if o.mirrored { -1.0 } else { 1.0 };
            let bends = arc.bends.get(View::Net).iter();
            bends.map(|&[x, y]| [side * x, y]).collect()
        } else {
            Vec::new()
        },
        ends: if whole {
            let side = if o.mirrored { -1.0 } else { 1.0 };
            arc.bends.ends(View::Net).map(|[x, y]| [side * x, y])
        } else {
            ArcEnds::default()
        },
        color: arc.color,
        order: arc.order,
    }
}

/// The net that `model`, shown in the view of the net, stands for with the copies of its objects
/// drawn; `None` if it has none or too many. With `ends`, of objects with too many the first and
/// the last copies: a drawing to look at, not to run.
pub(crate) fn drawn(model: &Net, ends: bool) -> Option<(Net, Origins)> {
    if model.view != View::Net || model.objects.iter().all(|o| o.count < 2) {
        return None;
    }
    let all = petri_sim::write_out(model, MOST_DRAWN);
    let sampled = all.is_none();
    let written = match all {
        Some(all) => all,
        None if ends => petri_sim::write_out_ends(model, MOST_DRAWN)?,
        None => return None,
    };
    let mut net = written.net;
    let mut from = Origins {
        places: origins(&written.places, &written.place_copies),
        transitions: origins(&written.transitions, &written.transition_copies),
        arcs: Vec::new(),
        sampled,
        gaps: Vec::new(),
        usual: Vec::new(),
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

    let spots = spots(model, &mut from);
    from.arcs = (written.arcs.iter().zip(&net.arcs))
        .map(|(&index, a)| Origin {
            index,
            ..from.transitions[a.transition.0 as usize]
        })
        .collect();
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
    from.usual = (net.arcs.iter().zip(&from.arcs))
        .map(|(arc, &o)| usual_look(model, o, from.places[arc.place.0 as usize]))
        .collect();
    for (i, bends) in ways_back(model, &net, &from) {
        from.usual[i].bends = bends;
    }
    for (i, o) in from.arcs.iter().enumerate() {
        if o.single() {
            continue;
        }
        let arc = &mut net.arcs[i];
        let own = arc.bends.copies.get(o.copy).cloned().flatten();
        let look = own.unwrap_or_else(|| from.usual[i].clone());
        arc.bends = ArcBends {
            net: Some(look.bends),
            net_ends: Some(look.ends),
            ..ArcBends::default()
        };
        arc.color = look.color;
        arc.order = look.order;
    }
    from.gaps = gaps(model, &net, &from);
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
    net.token_times = (model.token_times.iter())
        .filter_map(|time| time.moved(&place))
        .collect();
    Some((net, from))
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
        if let Some((net, from)) = drawn(&self.net, self.mode == Mode::Edit) {
            self.stash = Some(std::mem::replace(&mut self.net, net));
            self.copies_from = Some(from);
        }
        self.synced = self.net.clone();
    }

    /// The model is run whole: before it, takes away a drawing of only some of the copies.
    pub(crate) fn leave_sample(&mut self) {
        if (self.copies_from.as_ref()).is_some_and(|from| from.sampled)
            && let Some(mut model) = self.model_of_copies()
        {
            crate::views::follow_references(&mut model);
            self.stash = None;
            self.copies_from = None;
            self.synced = model.clone();
            self.net = model;
            self.selection.clear();
            self.fit_requested = true;
        }
    }

    /// After a run, shows some of the copies again where they are too many to draw all.
    pub(crate) fn show_sample(&mut self) {
        if self.stash.is_none() {
            self.draw_copies();
            if self.copies_drawn() {
                self.selection.clear();
                self.fit_requested = true;
            }
        }
    }

    /// Says in the panel that not all copies are drawn, if so.
    pub(crate) fn sample_note(&self, ui: &mut eframe::egui::Ui) {
        let sampled = (self.copies_from.as_ref()).is_some_and(|from| from.sampled);
        if sampled && self.copies_drawn() {
            let note = tr(
                "There are too many copies to draw them all: these are the first two and the \
                 last. A run has all of them.",
            );
            ui.label(eframe::egui::RichText::new(note).weak().small());
        }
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
        let times = std::mem::take(&mut self.net.token_times);
        let shown = std::mem::replace(&mut self.net, model);
        self.stash = None;
        self.draw_copies();
        self.net.stop_when.clone_from(&shown.stop_when);
        self.net.token_times.clone_from(&shown.token_times);
        let undone = self.net != shown;
        self.net.stop_when = condition;
        self.net.token_times = times;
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
