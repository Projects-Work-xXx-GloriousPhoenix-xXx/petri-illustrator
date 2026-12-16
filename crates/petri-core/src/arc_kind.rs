use std::collections::BTreeMap;
use std::fmt;

/// The meaning of an input arc (place → transition).
///
/// Implement this to add a modification of the formalism, then register it in an
/// [`ArcKindRegistry`]. Output arcs are always [`Standard`].
pub trait ArcKind: fmt::Debug + Send + Sync {
    /// Stable identifier stored in files, e.g. `"inhibitor"`.
    fn id(&self) -> &'static str;

    /// Whether this arc lets its transition fire when its place holds `tokens`.
    fn enables(&self, weight: u64, tokens: u64) -> bool;

    /// How many tokens firing the transition removes from the place.
    fn consumes(&self, _weight: u64, _tokens: u64) -> u64 {
        0
    }

    /// What this arc adds to the transition's dynamic priority.
    fn priority_bonus(&self, _weight: u64, _tokens: u64) -> i64 {
        0
    }
}

/// An ordinary arc: needs `weight` tokens and takes them.
#[derive(Debug, Clone, Copy, Default)]
pub struct Standard;

impl ArcKind for Standard {
    fn id(&self) -> &'static str {
        "standard"
    }

    fn enables(&self, weight: u64, tokens: u64) -> bool {
        tokens >= weight
    }

    fn consumes(&self, weight: u64, _tokens: u64) -> u64 {
        weight
    }
}

/// An inhibitor arc: the transition may fire only while the place holds fewer than `weight`
/// tokens. Takes nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Inhibitor;

impl ArcKind for Inhibitor {
    fn id(&self) -> &'static str {
        "inhibitor"
    }

    fn enables(&self, weight: u64, tokens: u64) -> bool {
        tokens < weight
    }
}

/// A dynamic-priority arc: never blocks, takes nothing, and adds `weight × tokens` to the
/// transition's priority.
#[derive(Debug, Clone, Copy, Default)]
pub struct DynamicPriority;

impl ArcKind for DynamicPriority {
    fn id(&self) -> &'static str {
        "dynamic-priority"
    }

    fn enables(&self, _weight: u64, _tokens: u64) -> bool {
        true
    }

    fn priority_bonus(&self, weight: u64, tokens: u64) -> i64 {
        i64::try_from(weight.saturating_mul(tokens)).unwrap_or(i64::MAX)
    }
}

/// Arc kinds known to a model, by id.
#[derive(Debug, Default)]
pub struct ArcKindRegistry {
    kinds: BTreeMap<&'static str, Box<dyn ArcKind>>,
}

impl ArcKindRegistry {
    /// A registry with no kinds at all.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// A registry with the built-in kinds.
    #[must_use]
    pub fn with_builtins() -> Self {
        let mut registry = Self::empty();
        registry.register(Standard);
        registry.register(Inhibitor);
        registry.register(DynamicPriority);
        registry
    }

    /// Adds a kind, replacing any kind with the same id.
    pub fn register(&mut self, kind: impl ArcKind + 'static) {
        self.kinds.insert(kind.id(), Box::new(kind));
    }

    /// The kind with this id, if registered.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&dyn ArcKind> {
        self.kinds.get(id).map(Box::as_ref)
    }

    /// Ids of all registered kinds, in order.
    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.kinds.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_are_registered() {
        let registry = ArcKindRegistry::with_builtins();
        let ids: Vec<_> = registry.ids().collect();
        assert_eq!(ids, ["dynamic-priority", "inhibitor", "standard"]);
    }

    #[test]
    fn inhibitor_blocks_at_weight() {
        assert!(Inhibitor.enables(2, 1));
        assert!(!Inhibitor.enables(2, 2));
    }

    #[test]
    fn dynamic_priority_never_blocks_and_adds_weighted_marking() {
        assert!(DynamicPriority.enables(3, 0));
        assert_eq!(DynamicPriority.priority_bonus(3, 4), 12);
        assert_eq!(DynamicPriority.consumes(3, 4), 0);
    }
}
