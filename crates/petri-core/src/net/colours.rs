//! Coloured tokens: named kinds of tokens, which arcs take and put apart from each other.
//!
//! A token without a colour is a plain one, the only kind of an ordinary net. Which tokens an arc
//! is about is said by [`ArcColours`]. A net with coloured tokens is run as an ordinary one: see
//! [`Unfolded`].

use super::arc::{Arc, Direction, SAME};
use super::marking::Marking;
use super::node::{Delay, PlaceId, TransitionId};
use super::{Net, index};
use crate::{ArcKindRegistry, Error, Rgb};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A kind of tokens of the model: what it is called and the colour of its dots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenColour {
    pub name: String,
    pub color: Rgb,
}

/// Which tokens an arc is about besides the plain ones of its weight.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArcColours {
    /// Whether its weight is of tokens of any colour. An arc that takes tokens takes all of one
    /// colour, the same through all such arcs of the transition, and those out of it put tokens
    /// of that colour. An arc that only tests a place counts all tokens in it together.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any: bool,
    /// Tokens of single colours, by name, each as a weight of its own. With them the weight of
    /// the arc may be 0: no plain tokens.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub of: BTreeMap<String, i64>,
}

impl ArcColours {
    /// Whether the arc is about plain tokens only.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.any && self.of.is_empty()
    }
}

/// What a transition that takes a token of any colour has otherwise for one colour.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ColourValues {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<Delay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
}

impl ColourValues {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.delay.is_none() && self.priority.is_none()
    }
}

impl Net {
    /// The number of the colour `name` among [`Net::colours`].
    #[must_use]
    pub fn colour(&self, name: &str) -> Option<usize> {
        self.colours.iter().position(|c| c.name == name)
    }

    /// Whether anything in it is about coloured tokens.
    #[must_use]
    pub fn has_coloured_tokens(&self) -> bool {
        self.places.iter().any(|p| !p.coloured.is_empty())
            || self.arcs.iter().any(|a| !a.colours.is_empty())
    }

    /// Whether it lists colours of tokens or has anything about them, in the templates too.
    #[must_use]
    pub fn knows_colours(&self) -> bool {
        !self.colours.is_empty()
            || self.has_coloured_tokens()
            || self.templates.iter().any(|t| t.net.knows_colours())
    }

    /// All tokens `place` starts with, of every colour.
    #[must_use]
    pub fn all_tokens(&self, place: PlaceId) -> u64 {
        let place = &self[place];
        (place.coloured.values()).fold(place.initial_tokens, |sum, &n| sum.saturating_add(n))
    }

    /// Whether `t` takes a token of any colour, so that what it does depends on the colour.
    #[must_use]
    pub fn takes_any_colour(&self, t: TransitionId, registry: &ArcKindRegistry) -> bool {
        self.inputs(t).any(|a| binds(a, registry))
    }

    /// The names of the colours used by nodes and arcs.
    #[must_use]
    pub fn colours_used(&self) -> BTreeSet<&str> {
        (self.places.iter().flat_map(|p| p.coloured.keys()))
            .chain(self.transitions.iter().flat_map(|t| t.by_colour.keys()))
            .chain(self.arcs.iter().flat_map(|a| a.colours.of.keys()))
            .map(String::as_str)
            .collect()
    }

    /// Renames a colour wherever it is used, in the templates too.
    pub fn rename_colour(&mut self, old: &str, new: &str) {
        fn moved<T>(map: &mut BTreeMap<String, T>, old: &str, new: &str) {
            if let Some(value) = map.remove(old) {
                map.insert(new.to_owned(), value);
            }
        }
        for colour in self.colours.iter_mut().filter(|c| c.name == old) {
            new.clone_into(&mut colour.name);
        }
        for place in &mut self.places {
            moved(&mut place.coloured, old, new);
        }
        for transition in &mut self.transitions {
            moved(&mut transition.by_colour, old, new);
        }
        for arc in &mut self.arcs {
            moved(&mut arc.colours.of, old, new);
        }
        self.stop_when.colour_renamed(old, new);
        for template in &mut self.templates {
            template.net.rename_colour(old, new);
        }
    }

    /// Removes a colour, its tokens and what is said of it. An arc of that colour only becomes one
    /// of plain tokens.
    pub fn remove_colour(&mut self, name: &str) {
        self.colours.retain(|c| c.name != name);
        for place in &mut self.places {
            place.coloured.remove(name);
        }
        for transition in &mut self.transitions {
            transition.by_colour.remove(name);
        }
        for arc in &mut self.arcs {
            if let Some(weight) = arc.colours.of.remove(name)
                && arc.weight == 0
                && arc.colours.is_empty()
            {
                arc.weight = weight;
            }
        }
        self.stop_when.colour_removed(name);
        for template in &mut self.templates {
            template.net.remove_colour(name);
        }
    }

    /// Gives up the colours, in the templates too: every token becomes a plain one, and an arc is
    /// of as many plain tokens as it was of all colours together. A number bound to a symbol that
    /// is more than the symbol now is not bound any more.
    pub fn make_plain(&mut self) {
        self.colours.clear();
        for place in &mut self.places {
            let more = (place.coloured.values()).fold(0_u64, |sum, &n| sum.saturating_add(n));
            place.coloured.clear();
            if more > 0 {
                place.initial_tokens = place.initial_tokens.saturating_add(more);
                place.tokens_symbol = None;
            }
        }
        for transition in &mut self.transitions {
            transition.by_colour.clear();
        }
        for arc in &mut self.arcs {
            let of = std::mem::take(&mut arc.colours).of;
            if !of.is_empty() {
                arc.weight = (of.values()).fold(arc.weight, |sum, &n| sum.saturating_add(n));
                arc.weight_symbol = None;
            }
        }
        self.stop_when.colours_given_up();
        for template in &mut self.templates {
            template.net.make_plain();
        }
    }

    /// Adds the colours of `known` that are used here, or in the templates, and missing.
    pub fn add_missing_colours(&mut self, known: &[TokenColour]) {
        let mut used: BTreeSet<String> = (self.colours_used().into_iter())
            .map(str::to_owned)
            .collect();
        for template in &self.templates {
            used.extend(template.net.colours_used().into_iter().map(str::to_owned));
        }
        for colour in known {
            if used.contains(&colour.name) && self.colour(&colour.name).is_none() {
                self.colours.push(colour.clone());
            }
        }
    }

    /// Checks the colours and what is said of them.
    pub(super) fn validate_colours(&self, registry: &ArcKindRegistry) -> Result<(), Error> {
        for (i, colour) in self.colours.iter().enumerate() {
            let repeated = self.colours[..i].iter().any(|c| c.name == colour.name);
            if colour.name.trim().is_empty() || repeated {
                return Err(Error::BadColour(colour.name.clone()));
            }
        }
        if let Some(name) = (self.colours_used().into_iter()).find(|n| self.colour(n).is_none()) {
            return Err(Error::UnknownColour(name.to_owned()));
        }
        let mut puts = vec![false; self.transitions.len()];
        let mut takes = puts.clone();
        for arc in self.arcs.iter().filter(|a| a.colours.any) {
            let t = arc.transition.0 as usize;
            puts[t] |= arc.direction == Direction::Output;
            takes[t] |= binds(arc, registry);
        }
        for (i, transition) in self.transitions.iter().enumerate() {
            let id = TransitionId(index(i));
            if puts[i] && !takes[i] {
                return Err(Error::NoColourTaken(id));
            }
            let mut delays = transition
                .by_colour
                .values()
                .filter_map(|v| v.delay.as_ref());
            if !delays.all(Delay::is_valid) {
                return Err(Error::InvalidDelay(id));
            }
        }
        Ok(())
    }
}

/// Whether the arc takes tokens of any colour, and so settles the colour of the firing.
fn binds(arc: &Arc, registry: &ArcKindRegistry) -> bool {
    arc.direction == Direction::Input
        && arc.colours.any
        && (registry.get(&arc.kind)).is_some_and(|k| k.consumes(arc.weight.max(1), u64::MAX) > 0)
}

/// A net with coloured tokens written out as an ordinary one, by the same rules of firing.
///
/// Its first places are those of the net and hold the tokens of all colours together. After them
/// come the same places once for the plain tokens and once for each colour. A transition that
/// takes a token of any colour is there once for each: its own place in the list is of plain
/// tokens, the others come after all transitions of the net. The arcs to a reference place go to
/// the place it stands for.
///
/// A net without coloured tokens stays as it is.
#[derive(Debug, Clone)]
pub struct Unfolded {
    pub net: Net,
    places: usize,
    transitions: usize,
    /// How many kinds of tokens are apart, the plain ones among them; 0 if none are.
    kinds: usize,
    /// For the transitions after those of the net: which of them it is, and of which kind.
    of: Vec<(u32, usize)>,
    /// For each transition of the net, those it is written out as.
    variants: Vec<Vec<usize>>,
    /// For each transition here that takes tokens of any colour, the place of its colour.
    source: Vec<Option<PlaceId>>,
}

impl Unfolded {
    #[must_use]
    pub fn new(net: &Net, registry: &ArcKindRegistry) -> Self {
        let (places, transitions) = (net.places.len(), net.transitions.len());
        let mut done = Self {
            net: net.clone(),
            places,
            transitions,
            kinds: 0,
            of: Vec::new(),
            variants: (0..transitions).map(|t| vec![t]).collect(),
            source: vec![None; transitions],
        };
        if !net.has_coloured_tokens() {
            return done;
        }
        done.kinds = net.colours.len() + 1;
        for place in &mut done.net.places {
            place.coloured.clear();
        }
        for kind in 0..done.kinds {
            for (i, place) in net.places.iter().enumerate() {
                let mut own = done.net.places[i].clone();
                own.reference = None;
                own.copy_references.clear();
                own.initial_tokens = match kind {
                    _ if place.reference.is_some() => 0,
                    0 => place.initial_tokens,
                    k => (place.coloured.get(&net.colours[k - 1].name).copied()).unwrap_or(0),
                };
                done.net.places.push(own);
            }
        }
        for (i, place) in done.net.places[..places].iter_mut().enumerate() {
            place.initial_tokens = net.all_tokens(PlaceId(index(i)));
        }
        // The kinds of firings of each transition, by its place in the list.
        let mut kind_of = vec![0; transitions];
        for t in 0..transitions {
            if !net.takes_any_colour(TransitionId(index(t)), registry) {
                continue;
            }
            for (k, colour) in net.colours.iter().enumerate() {
                let mut own = net.transitions[t].clone();
                if let Some(values) = own.by_colour.get(&colour.name).cloned() {
                    own.delay = values.delay.unwrap_or(own.delay);
                    own.priority = values.priority.unwrap_or(own.priority);
                }
                done.variants[t].push(done.net.transitions.len());
                done.net.transitions.push(own);
                done.of.push((index(t), k + 1));
                done.source.push(None);
                kind_of.push(k + 1);
            }
        }
        done.net.arcs.clear();
        for arc in &net.arcs {
            let total = net.resolve(arc.place);
            for &t in &done.variants[arc.transition.0 as usize] {
                let mut add = |place, weight, kind: &str| {
                    done.net.arcs.push(Arc {
                        kind: kind.to_owned(),
                        place,
                        transition: TransitionId(index(t)),
                        weight,
                        colours: ArcColours::default(),
                        ..arc.clone()
                    });
                };
                let place = |kind: usize| PlaceId(index(places * (kind + 1)) + total.0);
                let moves = arc.direction == Direction::Output
                    || (registry.get(&arc.kind))
                        .is_some_and(|k| k.consumes(arc.weight.max(1), u64::MAX) > 0);
                let mut parts = Vec::new();
                if arc.colours.any && !moves {
                    add(total, arc.weight, &arc.kind);
                } else if arc.weight != 0 {
                    let kind = if arc.colours.any { kind_of[t] } else { 0 };
                    parts.push((kind, arc.weight));
                }
                for (name, &weight) in &arc.colours.of {
                    if let Some(k) = net.colour(name) {
                        parts.push((k + 1, weight));
                    }
                }
                for (kind, weight) in parts {
                    add(place(kind), weight, &arc.kind);
                    if moves {
                        let takes_all = arc.is_all() && arc.direction == Direction::Input;
                        add(total, weight, if takes_all { SAME } else { &arc.kind });
                    }
                }
                if arc.colours.any && moves && arc.direction == Direction::Input {
                    done.source[t].get_or_insert(place(kind_of[t]));
                }
            }
        }
        done
    }

    /// Whether anything is written out, that is, the net has coloured tokens.
    #[must_use]
    pub fn is_coloured(&self) -> bool {
        self.kinds > 0
    }

    /// The number of places of the net.
    #[must_use]
    pub fn places(&self) -> usize {
        self.places
    }

    /// The number of transitions of the net.
    #[must_use]
    pub fn transitions(&self) -> usize {
        self.transitions
    }

    /// How many kinds of tokens there are, the plain ones first; 0 in a net without colours.
    #[must_use]
    pub fn kinds(&self) -> usize {
        self.kinds
    }

    /// The place here of the tokens of `kind` (0: plain) in place `place` of the net.
    #[must_use]
    pub fn place(&self, place: usize, kind: usize) -> usize {
        self.places * (kind + 1) + place
    }

    /// The transition of the net that transition `t` here is of.
    #[must_use]
    pub fn base(&self, t: usize) -> usize {
        t.checked_sub(self.transitions)
            .map_or(t, |k| self.of[k].0 as usize)
    }

    /// The kind of tokens transition `t` here fires with, if it takes tokens of any colour.
    #[must_use]
    pub fn kind(&self, t: usize) -> Option<usize> {
        self.source[t].map(|_| t.checked_sub(self.transitions).map_or(0, |k| self.of[k].1))
    }

    /// What transition `t` of the net is written out as.
    #[must_use]
    pub fn variants(&self, t: usize) -> &[usize] {
        &self.variants[t]
    }

    /// How likely transition `t` here is among those of the same one of the net: as many tokens as
    /// it could take, so that every token has the same chance.
    #[must_use]
    pub fn share(&self, t: usize, marking: &Marking) -> u64 {
        self.source[t].map_or(1, |p| marking.get(p).unwrap_or(0))
    }
}
