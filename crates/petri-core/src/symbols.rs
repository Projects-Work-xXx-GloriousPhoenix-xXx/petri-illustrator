//! Symbolic parameters: named numbers of a model (an arrival rate, a number of machines) that
//! fields of places, transitions, arcs and objects are bound to. A bound field takes the symbol's value
//! whenever [`Net::apply_symbols`] runs, so changing one number changes the model everywhere it
//! is used; everything that reads the fields (simulation, files) needs nothing else.

use serde::{Deserialize, Serialize};

use crate::{Delay, Error, Net, ObjectId, ParameterValue, PlaceId, TransitionId};

/// A named number of the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    pub value: f64,
}

/// Which fields of a transition are bound to symbols, by the symbols' names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionSymbols {
    /// The delay's mean (of a constant delay, its value). Not for an empirical law.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<String>,
    /// How long each unit of a token's number takes (see [`crate::PerUnit`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_unit: Option<String>,
}

impl TransitionSymbols {
    /// Whether no field is bound.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names().next().is_none()
    }

    /// The names of the symbols bound, field by field.
    pub fn names(&self) -> impl Iterator<Item = &String> {
        [
            &self.delay,
            &self.priority,
            &self.probability,
            &self.channels,
            &self.per_unit,
        ]
        .into_iter()
        .flatten()
    }

    fn names_mut(&mut self) -> impl Iterator<Item = &mut Option<String>> {
        [
            &mut self.delay,
            &mut self.priority,
            &mut self.probability,
            &mut self.channels,
            &mut self.per_unit,
        ]
        .into_iter()
    }
}

/// A whole number, if `value` is one in the range of `T`.
fn whole<T: TryFrom<i64>>(value: f64) -> Option<T> {
    // A whole f64 this large is past every range used here, so the cast loses nothing.
    #[allow(clippy::cast_possible_truncation)]
    let whole = value as i64;
    #[allow(clippy::cast_precision_loss)]
    let exact = value.is_finite() && whole as f64 == value;
    if exact { T::try_from(whole).ok() } else { None }
}

impl Delay {
    /// The same law with mean `mean` (for a constant, its value); `None` for an empirical law,
    /// which has no mean of its own to set.
    #[must_use]
    pub fn with_mean(&self, mean: f64) -> Option<Self> {
        let mut law = self.clone();
        match &mut law {
            Self::Constant { value: m }
            | Self::Uniform { mean: m, .. }
            | Self::Exponential { mean: m }
            | Self::Normal { mean: m, .. }
            | Self::Erlang { mean: m, .. } => *m = mean,
            Self::Empirical { .. } => return None,
        }
        Some(law)
    }
}

impl ParameterValue {
    /// This value with another number in it: the mean of a delay, or the value itself. `None`
    /// if the number does not fit it.
    #[must_use]
    pub fn with_number(&self, n: f64) -> Option<Self> {
        Some(match self {
            Self::Delay(law) => Self::Delay(law.with_mean(n).filter(Delay::is_valid)?),
            Self::Number(_) => Self::Number(whole(n)?),
            Self::Tokens(_) => Self::Tokens(whole(n)?),
            Self::Channels(_) => Self::Channels(Some(whole::<u32>(n).filter(|&c| c > 0)?)),
            Self::Probability(_) => Self::Probability(Some(n).filter(|p| (0.0..=1.0).contains(p))?),
        })
    }
}

impl Net {
    /// The symbol with this name.
    #[must_use]
    pub fn symbol(&self, name: &str) -> Option<&Symbol> {
        self.symbols.iter().find(|s| s.name == name)
    }

    /// The value of the symbol `name` for a field, checked with `fits`.
    fn bound<T>(
        &self,
        name: &str,
        field: &'static str,
        fits: impl Fn(f64) -> Option<T>,
    ) -> Result<T, Error> {
        let symbol = self
            .symbol(name)
            .ok_or_else(|| Error::UnknownSymbol(name.to_owned()))?;
        fits(symbol.value).ok_or_else(|| Error::BadSymbolValue {
            symbol: name.to_owned(),
            field,
        })
    }

    /// Gives every bound field the value of its symbol. A field whose symbol is missing or whose
    /// value does not fit it (tokens that are not a whole number, say) keeps its value; the first
    /// such problem is returned, after all the others are applied.
    ///
    /// # Errors
    /// [`Error::UnknownSymbol`] or [`Error::BadSymbolValue`], as [`Net::validate`] reports them.
    pub fn apply_symbols(&mut self) -> Result<(), Error> {
        let mut first = Ok(());
        let mut note = |result: Result<(), Error>| {
            if first.is_ok() {
                first = result;
            }
        };
        for i in 0..self.places.len() {
            if let Some(name) = self.places[i].tokens_symbol.clone() {
                match self.bound(&name, "tokens", whole::<u64>) {
                    Ok(n) => self.places[i].initial_tokens = n,
                    Err(e) => note(Err(e)),
                }
            }
        }
        for i in 0..self.transitions.len() {
            let symbols = self.transitions[i].symbols.clone();
            if let Some(name) = &symbols.delay {
                let law = &self.transitions[i].delay;
                match self.bound(name, "delay", |v| (v.is_finite() && v >= 0.0).then_some(v)) {
                    Ok(mean) => match law.with_mean(mean) {
                        Some(law) => self.transitions[i].delay = law,
                        None => note(Err(Error::BadSymbolValue {
                            symbol: name.clone(),
                            field: "delay",
                        })),
                    },
                    Err(e) => note(Err(e)),
                }
            }
            if let Some(name) = &symbols.priority {
                match self.bound(name, "priority", whole::<i64>) {
                    Ok(p) => self.transitions[i].priority = p,
                    Err(e) => note(Err(e)),
                }
            }
            if let Some(name) = &symbols.probability {
                match self.bound(name, "probability", |v| {
                    (0.0..=1.0).contains(&v).then_some(v)
                }) {
                    Ok(p) => self.transitions[i].probability = p,
                    Err(e) => note(Err(e)),
                }
            }
            if let Some(name) = &symbols.channels {
                match self.bound(name, "channels", |v| whole::<u32>(v).filter(|&c| c > 0)) {
                    Ok(c) => self.transitions[i].channels = Some(c),
                    Err(e) => note(Err(e)),
                }
            }
        }
        for i in 0..self.transitions.len() {
            let transition = &self.transitions[i];
            if let (Some(name), true) = (
                transition.symbols.per_unit.clone(),
                transition.per_unit.is_some(),
            ) {
                let fits = |v: f64| (v.is_finite() && v >= 0.0).then_some(v);
                match self.bound(&name, "delay", fits) {
                    Ok(factor) => {
                        if let Some(per_unit) = &mut self.transitions[i].per_unit {
                            per_unit.factor = factor;
                        }
                    }
                    Err(e) => note(Err(e)),
                }
            }
        }
        for i in 0..self.arcs.len() {
            if let Some(name) = self.arcs[i].weight_symbol.clone() {
                match self.bound(&name, "weight", |v| whole::<i64>(v).filter(|&w| w != 0)) {
                    Ok(w) => self.arcs[i].weight = w,
                    Err(e) => note(Err(e)),
                }
            }
        }
        for i in 0..self.objects.len() {
            if let Some(name) = self.objects[i].count_symbol.clone() {
                match self.bound(&name, "count", |v| whole::<u32>(v).filter(|&n| n > 0)) {
                    Ok(n) => self.objects[i].count = n,
                    Err(e) => note(Err(e)),
                }
            }
            for (k, bound) in self.objects[i].copy_symbols.clone().iter().enumerate() {
                for (parameter, name) in bound {
                    let object = &self.objects[i];
                    let values = match k {
                        0 => Some(&object.values),
                        k => object.copies.get(k),
                    };
                    let Some(value) = values.and_then(|v| v.get(parameter)) else {
                        continue;
                    };
                    match self.bound(name, "value", |n| value.with_number(n)) {
                        Ok(value) => {
                            let object = &mut self.objects[i];
                            let values = match k {
                                0 => &mut object.values,
                                k => &mut object.copies[k],
                            };
                            values.insert(parameter.clone(), value);
                        }
                        Err(e) => note(Err(e)),
                    }
                }
            }
        }
        first
    }

    /// Checks the symbols and the fields bound to them, as [`Net::apply_symbols`] would apply
    /// them: names not empty and not repeated, every bound symbol there, every value fitting.
    pub(crate) fn validate_symbols(&self) -> Result<(), Error> {
        for (i, symbol) in self.symbols.iter().enumerate() {
            let repeated = self.symbols[..i].iter().any(|s| s.name == symbol.name);
            if symbol.name.trim().is_empty() || repeated || !symbol.value.is_finite() {
                return Err(Error::BadSymbol(symbol.name.clone()));
            }
        }
        if !self.has_bindings() {
            return Ok(());
        }
        let mut copy = self.clone();
        copy.apply_symbols()
    }

    /// Whether any field is bound to a symbol.
    #[must_use]
    pub fn has_bindings(&self) -> bool {
        self.places.iter().any(|p| p.tokens_symbol.is_some())
            || self.transitions.iter().any(|t| !t.symbols.is_empty())
            || self.arcs.iter().any(|a| a.weight_symbol.is_some())
            || (self.objects.iter())
                .any(|o| o.count_symbol.is_some() || o.copy_symbols.iter().any(|c| !c.is_empty()))
    }

    /// The fields bound to the symbol `name`, for showing where it is used.
    #[must_use]
    pub fn uses_of_symbol(&self, name: &str) -> SymbolUses {
        let is = |s: &Option<String>| s.as_deref() == Some(name);
        SymbolUses {
            places: (0..self.places.len())
                .filter(|&i| is(&self.places[i].tokens_symbol))
                .map(|i| PlaceId(crate::net::index(i)))
                .collect(),
            transitions: (0..self.transitions.len())
                .filter(|&i| self.transitions[i].symbols.names().any(|n| n == name))
                .map(|i| TransitionId(crate::net::index(i)))
                .collect(),
            arcs: (0..self.arcs.len())
                .filter(|&i| is(&self.arcs[i].weight_symbol))
                .collect(),
            objects: (0..self.objects.len())
                .filter(|&i| {
                    let mut bound = self.objects[i].copy_symbols.iter();
                    is(&self.objects[i].count_symbol)
                        || bound.any(|c| c.values().any(|n| n == name))
                })
                .map(|i| ObjectId(crate::net::index(i)))
                .collect(),
        }
    }

    /// Renames a symbol, and the bindings to it. Returns whether there was one to rename.
    pub fn rename_symbol(&mut self, old: &str, new: &str) -> bool {
        let Some(symbol) = self.symbols.iter_mut().find(|s| s.name == old) else {
            return false;
        };
        new.clone_into(&mut symbol.name);
        self.each_binding(&mut |b| {
            if b.as_deref() == Some(old) {
                *b = Some(new.to_owned());
            }
        });
        true
    }

    /// Removes a symbol; the fields bound to it keep its value and are no longer bound.
    pub fn remove_symbol(&mut self, name: &str) -> Option<Symbol> {
        let i = self.symbols.iter().position(|s| s.name == name)?;
        self.each_binding(&mut |b| {
            if b.as_deref() == Some(name) {
                *b = None;
            }
        });
        Some(self.symbols.remove(i))
    }

    fn each_binding(&mut self, f: &mut dyn FnMut(&mut Option<String>)) {
        for place in &mut self.places {
            f(&mut place.tokens_symbol);
        }
        for transition in &mut self.transitions {
            for b in transition.symbols.names_mut() {
                f(b);
            }
        }
        for arc in &mut self.arcs {
            f(&mut arc.weight_symbol);
        }
        for object in &mut self.objects {
            f(&mut object.count_symbol);
        }
        for bound in self.objects.iter_mut().flat_map(|o| &mut o.copy_symbols) {
            for (parameter, name) in std::mem::take(bound) {
                let mut name = Some(name);
                f(&mut name);
                if let Some(name) = name {
                    bound.insert(parameter, name);
                }
            }
        }
        for template in &mut self.templates {
            template.net.each_binding(f);
        }
    }
}

/// Where a symbol is used: see [`Net::uses_of_symbol`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SymbolUses {
    pub places: Vec<PlaceId>,
    pub transitions: Vec<TransitionId>,
    /// Indices into [`Net::arcs`].
    pub arcs: Vec<usize>,
    /// Objects whose count, or a value of whose copies, is bound to it.
    pub objects: Vec<ObjectId>,
}

impl SymbolUses {
    /// How many fields use the symbol, counting a node once.
    #[must_use]
    pub fn count(&self) -> usize {
        self.places.len() + self.transitions.len() + self.arcs.len() + self.objects.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Net, PlaceId, TransitionId) {
        let mut net = Net::new("n");
        let p = net.add_place("queue", 0);
        let t = net.add_transition("serve", 0);
        net.add_input(p, t, 1, "standard");
        net.transitions[t.0 as usize].delay = Delay::Exponential { mean: 1.0 };
        (net, p, t)
    }

    fn symbol(net: &mut Net, name: &str, value: f64) {
        net.symbols.push(Symbol {
            name: name.into(),
            value,
        });
    }

    #[test]
    fn bound_fields_take_the_values_of_their_symbols() {
        let (mut net, p, t) = sample();
        symbol(&mut net, "N", 3.0);
        symbol(&mut net, "service", 2.5);
        symbol(&mut net, "share", 0.25);
        net.places[p.0 as usize].tokens_symbol = Some("N".into());
        let tr = &mut net.transitions[t.0 as usize];
        tr.symbols.delay = Some("service".into());
        tr.symbols.probability = Some("share".into());
        tr.symbols.channels = Some("N".into());
        net.arcs[0].weight_symbol = Some("N".into());

        assert_eq!(
            net.validate(&crate::ArcKindRegistry::with_builtins()),
            Ok(())
        );
        net.apply_symbols().unwrap();
        assert_eq!(net.places[0].initial_tokens, 3);
        let tr = &net.transitions[0];
        assert_eq!(tr.delay, Delay::Exponential { mean: 2.5 });
        assert!((tr.probability - 0.25).abs() < 1e-12);
        assert_eq!(tr.channels, Some(3));
        assert_eq!(net.arcs[0].weight, 3);
    }

    #[test]
    fn values_that_do_not_fit_and_missing_symbols_are_reported() {
        let registry = crate::ArcKindRegistry::with_builtins();
        let (mut net, p, t) = sample();
        symbol(&mut net, "half", 0.5);
        net.places[p.0 as usize].tokens_symbol = Some("half".into());
        assert_eq!(
            net.validate(&registry),
            Err(Error::BadSymbolValue {
                symbol: "half".into(),
                field: "tokens"
            })
        );
        // The other bound fields are still applied.
        net.transitions[t.0 as usize].symbols.probability = Some("half".into());
        assert!(net.apply_symbols().is_err());
        assert!((net.transitions[0].probability - 0.5).abs() < 1e-12);

        net.places[0].tokens_symbol = Some("missing".into());
        assert_eq!(
            net.validate(&registry),
            Err(Error::UnknownSymbol("missing".into()))
        );

        let (mut net, _, t) = sample();
        symbol(&mut net, "d", 2.0);
        net.transitions[t.0 as usize].delay = Delay::Empirical {
            points: vec![[0.0, 0.0], [1.0, 1.0]],
        };
        net.transitions[t.0 as usize].symbols.delay = Some("d".into());
        assert!(net.validate(&registry).is_err());

        let (mut net, ..) = sample();
        symbol(&mut net, "a", 1.0);
        symbol(&mut net, "a", 2.0);
        assert_eq!(net.validate(&registry), Err(Error::BadSymbol("a".into())));
    }

    #[test]
    fn renaming_and_removing_follow_the_bindings() {
        let (mut net, p, t) = sample();
        symbol(&mut net, "N", 4.0);
        net.places[p.0 as usize].tokens_symbol = Some("N".into());
        net.transitions[t.0 as usize].symbols.priority = Some("N".into());
        assert_eq!(net.uses_of_symbol("N").count(), 2);

        assert!(net.rename_symbol("N", "machines"));
        assert_eq!(net.places[0].tokens_symbol.as_deref(), Some("machines"));
        assert_eq!(
            net.transitions[0].symbols.priority.as_deref(),
            Some("machines")
        );

        net.apply_symbols().unwrap();
        assert!(net.remove_symbol("machines").is_some());
        assert!(!net.has_bindings());
        // The fields keep the last value.
        assert_eq!(net.places[0].initial_tokens, 4);
        assert_eq!(net.transitions[0].priority, 4);
    }

    #[test]
    fn a_count_follows_its_symbol() {
        let (mut net, ..) = sample();
        let o = net.add_object("Desk", 0);
        symbol(&mut net, "n", 5.0);
        net[o].count_symbol = Some("n".into());
        net.apply_symbols().unwrap();
        assert_eq!(net[o].count, 5);
        assert_eq!(net.uses_of_symbol("n").objects, [o]);
        assert!(net.rename_symbol("n", "desks"));
        assert_eq!(net[o].count_symbol.as_deref(), Some("desks"));
        for bad in [0.0, 2.5, -1.0] {
            net.symbols[0].value = bad;
            assert!(net.apply_symbols().is_err(), "{bad}");
        }
        net.remove_symbol("desks");
        assert_eq!((net[o].count, net.has_bindings()), (5, false));
    }

    #[test]
    fn bindings_are_written_only_when_there_are_some() {
        let (mut net, ..) = sample();
        let plain = serde_json::to_string(&net).unwrap();
        assert!(!plain.contains("symbol") && !plain.contains("probability"));

        symbol(&mut net, "N", 2.0);
        net.places[0].tokens_symbol = Some("N".into());
        net.transitions[0].probability = 0.5;
        let text = serde_json::to_string(&net).unwrap();
        let back: Net = serde_json::from_str(&text).unwrap();
        assert_eq!(back, net);
    }
}
