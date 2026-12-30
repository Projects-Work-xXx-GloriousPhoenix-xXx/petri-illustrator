//! Whether a net may run, and the firing of its transitions.

use super::arc::{Arc, Direction, SAME};
use super::marking::Marking;
use super::node::{PlaceId, TransitionId};
use super::object::{ObjectId, ParameterValue};
use super::{Net, index};
use crate::{ArcKind, ArcKindRegistry, Element, Error};

impl Net {
    /// Checks that every arc points at existing nodes and names a registered kind, and that
    /// output arcs are standard.
    ///
    /// # Errors
    /// The first problem found.
    pub fn validate(&self, registry: &ArcKindRegistry) -> Result<(), Error> {
        for (i, transition) in self.transitions.iter().enumerate() {
            if !transition.delay.is_valid() {
                return Err(Error::InvalidDelay(TransitionId(index(i))));
            }
            let factor = transition.per_unit.as_ref().map_or(0.0, |p| p.factor);
            if !(factor.is_finite() && factor >= 0.0) {
                return Err(Error::InvalidDelay(TransitionId(index(i))));
            }
            if transition.channels == Some(0) {
                return Err(Error::NoChannels(TransitionId(index(i))));
            }
            if !(0.0..=1.0).contains(&transition.probability) {
                return Err(Error::InvalidProbability(TransitionId(index(i))));
            }
        }
        self.validate_symbols()?;
        for (i, object) in self.objects.iter().enumerate() {
            if object.count == 0 {
                return Err(Error::NoObjects(ObjectId(index(i))));
            }
            let Some(parent) = object.parent else {
                continue;
            };
            if parent.0 as usize >= self.objects.len() {
                return Err(Error::UnknownObject(parent));
            }
            // Walk up at most as many steps as there are objects: more means a cycle.
            let id = ObjectId(index(i));
            let mut at = Some(parent);
            for _ in 0..=self.objects.len() {
                match at {
                    Some(o) if o == id => return Err(Error::ObjectCycle(id)),
                    Some(o) => at = self.objects.get(o.0 as usize).and_then(|o| o.parent),
                    None => break,
                }
            }
        }
        for (i, place) in self.places.iter().enumerate() {
            let id = PlaceId(index(i));
            if let Some(o) = place.object
                && o.0 as usize >= self.objects.len()
            {
                return Err(Error::UnknownObject(o));
            }
            if let Some(target) = place.reference {
                let real = self
                    .places
                    .get(target.0 as usize)
                    .is_some_and(|t| t.reference.is_none());
                if target == id || !real {
                    return Err(Error::BadReference(id));
                }
            }
            let numbers = place.numbers.iter().flat_map(|n| &n.initial);
            if numbers.into_iter().any(|n| !(n.is_finite() && *n >= 0.0)) {
                return Err(Error::BadNumbers(id));
            }
            if (place.copy_references.iter().flatten()).any(|r| r.0 as usize >= self.places.len()) {
                return Err(Error::BadReference(id));
            }
        }
        self.validate_copies(registry)?;
        for t in &self.transitions {
            if let Some(o) = t.object
                && o.0 as usize >= self.objects.len()
            {
                return Err(Error::UnknownObject(o));
            }
        }
        for arc in &self.arcs {
            if arc.place.0 as usize >= self.places.len() {
                return Err(Error::UnknownPlace(arc.place));
            }
            self.transition(arc.transition)?;
            let Some(kind) = registry.get(&arc.kind) else {
                return Err(Error::UnknownArcKind(arc.kind.clone()));
            };
            if arc.direction == Direction::Output && arc.kind != "standard" {
                if !arc.is_all() {
                    return Err(Error::NonStandardOutputArc(arc.kind.clone()));
                }
                if !self.inputs(arc.transition).any(Arc::is_all) {
                    return Err(Error::NothingTakenWhole(arc.transition));
                }
            }
            if let Some(super::NumberSource::Law(law)) = &arc.number
                && !law.is_valid()
            {
                return Err(Error::BadNumbers(arc.place));
            }
            let signed = arc.direction == Direction::Input && kind.signed_weight();
            // With tokens of single colours there may be no plain ones.
            let none = arc.weight == 0 && !arc.colours.any && !arc.colours.of.is_empty();
            for weight in (!none)
                .then_some(arc.weight)
                .into_iter()
                .chain(arc.colours.of.values().copied())
            {
                if weight == 0 || (weight < 0 && !signed) {
                    return Err(Error::InvalidWeight {
                        kind: arc.kind.clone(),
                        weight,
                    });
                }
            }
        }
        let there = |p: PlaceId| (p.0 as usize) < self.places.len();
        if let Some(time) = (self.token_times.iter())
            .find(|t| !there(t.from) || !there(t.to) || t.carries.iter().any(|&(p, _)| !there(p)))
        {
            return Err(Error::BadTokenTime(time.name.clone()));
        }
        self.validate_colours(registry)
    }

    /// Checks the values that copies have of their own.
    fn validate_copies(&self, registry: &ArcKindRegistry) -> Result<(), Error> {
        for i in 0..self.objects.len() {
            for (_, own) in self.copy_values(ObjectId(index(i))) {
                for value in own.values.into_iter().flatten() {
                    match (own.element, value) {
                        (Element::Transition(t), ParameterValue::Delay(d)) if !d.is_valid() => {
                            return Err(Error::InvalidDelay(t));
                        }
                        (Element::Transition(t), ParameterValue::Channels(Some(0))) => {
                            return Err(Error::NoChannels(t));
                        }
                        (Element::Transition(t), ParameterValue::Probability(p))
                            if !(0.0..=1.0).contains(p) =>
                        {
                            return Err(Error::InvalidProbability(t));
                        }
                        (Element::Arc(a), &ParameterValue::Number(weight)) => {
                            let arc = &self.arcs[a];
                            let signed = arc.direction == Direction::Input
                                && (registry.get(&arc.kind)).is_some_and(|k| k.signed_weight());
                            if weight == 0 || (weight < 0 && !signed) {
                                return Err(Error::InvalidWeight {
                                    kind: arc.kind.clone(),
                                    weight,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether `t` may fire in `marking`.
    ///
    /// # Errors
    /// An unknown transition, place or arc kind.
    pub fn is_enabled(
        &self,
        t: TransitionId,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<bool, Error> {
        self.transition(t)?;
        self.allow(self.inputs(t), marking, registry)
    }

    /// Whether all these input arcs of a transition allow it to fire in `marking`. For a caller
    /// that keeps the arcs of each transition: finding them goes through all arcs of the net.
    /// Arcs that take tokens of one place need as many as they take together.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn allow<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<bool, Error> {
        let mut needed = Needed::default();
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            let place = self.resolve(arc.place);
            let tokens = marking.get(place).ok_or(Error::UnknownPlace(place))?;
            if !kind.enables(arc.weight, tokens) {
                return Ok(false);
            }
            let taken = kind.consumes(arc.weight, tokens);
            if taken > 0 && needed.add(place, taken) > tokens {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Sum of the priority bonuses of the input arcs of `t` in `marking`. Conflicts are resolved
    /// by this first, then by the static [`Transition::priority`](crate::Transition::priority), then at random.
    ///
    /// # Errors
    /// An unknown transition, place or arc kind.
    pub fn dynamic_priority(
        &self,
        t: TransitionId,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<i64, Error> {
        self.bonus(self.inputs(t), marking, registry)
    }

    /// Like [`Net::dynamic_priority`], of a transition with these input arcs.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn bonus<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<i64, Error> {
        let mut bonus: i64 = 0;
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            let place = self.resolve(arc.place);
            let tokens = marking.get(place).ok_or(Error::UnknownPlace(place))?;
            bonus = bonus.saturating_add(kind.priority_bonus(arc.weight, tokens));
        }
        Ok(bonus)
    }

    /// Fires `t`: takes tokens through its input arcs and puts tokens through its output arcs.
    ///
    /// # Errors
    /// [`Error::NotEnabled`] if `t` may not fire, or an unknown transition, place or arc kind.
    pub fn fire(
        &self,
        t: TransitionId,
        marking: &mut Marking,
        registry: &ArcKindRegistry,
    ) -> Result<(), Error> {
        if !self.is_enabled(t, marking, registry)? {
            return Err(Error::NotEnabled(t));
        }
        let taken = self.take(self.inputs(t), marking, registry)?;
        self.put(self.outputs(t), marking, taken.all)
    }

    /// The first half of a timed firing: takes the tokens of the input arcs of a transition that
    /// they allow to fire. Returns what was taken from which place, to give it back if the firing
    /// is interrupted.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn take<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &mut Marking,
        registry: &ArcKindRegistry,
    ) -> Result<Taken, Error> {
        let mut taken = Taken::default();
        let mut before = 0;
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            let place = self.resolve(arc.place);
            let slot = marking.slot(place)?;
            let n = if arc.kind == SAME {
                before
            } else {
                kind.consumes(arc.weight, *slot)
            }
            .min(*slot);
            before = n;
            if arc.is_all() {
                taken.all = taken.all.saturating_add(n);
            }
            if n > 0 {
                *slot -= n;
                taken.tokens.push((place, n));
            }
        }
        Ok(taken)
    }

    /// The second half of a timed firing: puts the tokens of the output arcs; `all` is
    /// [`Taken::all`] of the first half.
    ///
    /// # Errors
    /// An unknown place.
    pub fn put<'a>(
        &self,
        outputs: impl Iterator<Item = &'a Arc>,
        marking: &mut Marking,
        all: u64,
    ) -> Result<(), Error> {
        for arc in outputs {
            marking.give(self.resolve(arc.place), arc.puts(all))?;
        }
        Ok(())
    }

    /// Whether a firing in progress of a transition with these input arcs has to stop: one whose
    /// condition must hold during the whole firing (a hold arc) no longer allows it in `marking`.
    ///
    /// # Errors
    /// An unknown place or arc kind.
    pub fn interrupt<'a>(
        &self,
        inputs: impl Iterator<Item = &'a Arc>,
        marking: &Marking,
        registry: &ArcKindRegistry,
    ) -> Result<bool, Error> {
        for arc in inputs {
            let kind = kind_of(registry, arc)?;
            if !kind.holds() {
                continue;
            }
            let place = self.resolve(arc.place);
            let tokens = marking.get(place).ok_or(Error::UnknownPlace(place))?;
            if !kind.enables(arc.weight, tokens) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The tokens a firing took.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taken {
    /// How many from which place, by the arcs that took any, in their order.
    pub tokens: Vec<(PlaceId, u64)>,
    /// How many of them were taken by the arcs that take all tokens of a place.
    pub all: u64,
}

/// How many tokens of each place the arcs of one transition take. Asked at every step of a run:
/// up to a few places it takes no memory of its own.
#[derive(Default)]
struct Needed {
    few: [Option<(PlaceId, u64)>; 6],
    more: Vec<(PlaceId, u64)>,
}

impl Needed {
    /// Counts `tokens` more of `place`; how many there are of it now.
    fn add(&mut self, place: PlaceId, tokens: u64) -> u64 {
        for slot in &mut self.few {
            let (known, sum) = slot.get_or_insert((place, 0));
            if *known == place {
                *sum = sum.saturating_add(tokens);
                return *sum;
            }
        }
        if let Some((_, sum)) = self.more.iter_mut().find(|(known, _)| *known == place) {
            *sum = sum.saturating_add(tokens);
            return *sum;
        }
        self.more.push((place, tokens));
        tokens
    }
}

/// The kind [`SAME`]: how many tokens it takes is known where they are taken.
#[derive(Debug)]
struct Same;

impl ArcKind for Same {
    fn id(&self) -> &'static str {
        SAME
    }

    fn enables(&self, _weight: i64, _tokens: u64) -> bool {
        true
    }
}

fn kind_of<'r>(registry: &'r ArcKindRegistry, arc: &Arc) -> Result<&'r dyn ArcKind, Error> {
    if arc.kind == SAME {
        return Ok(&Same);
    }
    registry
        .get(&arc.kind)
        .ok_or_else(|| Error::UnknownArcKind(arc.kind.clone()))
}
