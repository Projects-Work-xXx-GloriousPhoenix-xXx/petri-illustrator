use std::fmt;

/// The meaning of an input arc (place → transition).
///
/// Implement this to add a modification of the formalism, then register it in an
/// [`ArcKindRegistry`]. Output arcs are always [`Standard`].
pub trait ArcKind: fmt::Debug + Send + Sync {
    /// Stable identifier stored in files, e.g. `"inhibitor"`.
    fn id(&self) -> &'static str;

    /// Whether this arc lets its transition fire when its place holds `tokens`.
    fn enables(&self, weight: i64, tokens: u64) -> bool;

    /// How many tokens firing the transition removes from the place.
    fn consumes(&self, _weight: i64, _tokens: u64) -> u64 {
        0
    }

    /// What this arc adds to the transition's dynamic priority.
    fn priority_bonus(&self, _weight: i64, _tokens: u64) -> i64 {
        0
    }

    /// Whether the condition must hold during the whole firing of a timed transition: when it no
    /// longer does, the firing is interrupted and the taken tokens go back.
    fn holds(&self) -> bool {
        false
    }

    /// Whether more tokens never forbid a firing that fewer allow, nor are lost by it. If all arcs of a net are so, it
    /// can be told which of its places have no bounds.
    fn monotone(&self) -> bool {
        true
    }

    /// Whether the weight may be negative. Then any weight but zero is allowed; otherwise the
    /// weight is at least 1.
    fn signed_weight(&self) -> bool {
        false
    }
}

/// A weight as a number of tokens; never negative for a valid net.
fn count(weight: i64) -> u64 {
    u64::try_from(weight).unwrap_or(0)
}

/// An ordinary arc: needs `weight` tokens and takes them.
#[derive(Debug, Clone, Copy, Default)]
pub struct Standard;

impl ArcKind for Standard {
    fn id(&self) -> &'static str {
        "standard"
    }

    fn enables(&self, weight: i64, tokens: u64) -> bool {
        tokens >= count(weight)
    }

    fn consumes(&self, weight: i64, _tokens: u64) -> u64 {
        count(weight)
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

    fn enables(&self, weight: i64, tokens: u64) -> bool {
        tokens < count(weight)
    }

    fn monotone(&self) -> bool {
        false
    }
}

/// A dynamic-priority arc: never blocks, takes nothing, and adds `weight × tokens` to the
/// transition's priority. The weight may be negative, to lower the priority.
#[derive(Debug, Clone, Copy, Default)]
pub struct DynamicPriority;

impl ArcKind for DynamicPriority {
    fn id(&self) -> &'static str {
        "dynamic-priority"
    }

    fn enables(&self, _weight: i64, _tokens: u64) -> bool {
        true
    }

    fn priority_bonus(&self, weight: i64, tokens: u64) -> i64 {
        weight.saturating_mul(i64::try_from(tokens).unwrap_or(i64::MAX))
    }

    fn signed_weight(&self) -> bool {
        true
    }
}

/// An information arc: the transition may fire only while the place holds at least `weight`
/// tokens. Takes nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Information;

impl ArcKind for Information {
    fn id(&self) -> &'static str {
        "information"
    }

    fn enables(&self, weight: i64, tokens: u64) -> bool {
        tokens >= count(weight)
    }
}

/// A holding arc: like an information arc it needs `weight` tokens and takes nothing; in addition,
/// a firing in progress is interrupted when the place drops below `weight`. The interruption is
/// carried out by the timed simulation engine (see [`ArcKind::holds`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct Hold;

impl ArcKind for Hold {
    fn id(&self) -> &'static str {
        "hold"
    }

    fn enables(&self, weight: i64, tokens: u64) -> bool {
        tokens >= count(weight)
    }

    fn holds(&self) -> bool {
        true
    }
}

/// An arc of all tokens: the transition may fire while the place holds at least `weight` tokens, and
/// takes every one of them. An output arc of this kind puts as many as were taken, times its weight.
#[derive(Debug, Clone, Copy, Default)]
pub struct All;

impl All {
    /// Its id, which output arcs may have too.
    pub const ID: &'static str = "all";
}

impl ArcKind for All {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn enables(&self, weight: i64, tokens: u64) -> bool {
        tokens >= count(weight)
    }

    fn consumes(&self, _weight: i64, tokens: u64) -> u64 {
        tokens
    }

    // More tokens never forbid a firing, but they do not stay after it either.
    fn monotone(&self) -> bool {
        false
    }
}

/// Arc kinds known to a model, in the order they were registered.
#[derive(Debug, Default)]
pub struct ArcKindRegistry {
    kinds: Vec<Box<dyn ArcKind>>,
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
        registry.register(Information);
        registry.register(Hold);
        registry.register(DynamicPriority);
        registry.register(All);
        registry
    }

    /// Adds a kind, replacing any kind with the same id.
    pub fn register(&mut self, kind: impl ArcKind + 'static) {
        match self.kinds.iter_mut().find(|k| k.id() == kind.id()) {
            Some(slot) => *slot = Box::new(kind),
            None => self.kinds.push(Box::new(kind)),
        }
    }

    /// The kind with this id, if registered.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&dyn ArcKind> {
        self.kinds.iter().find(|k| k.id() == id).map(Box::as_ref)
    }

    /// Ids of all registered kinds, in the order they were registered.
    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.kinds.iter().map(|k| k.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_are_registered() {
        let registry = ArcKindRegistry::with_builtins();
        let ids: Vec<_> = registry.ids().collect();
        assert_eq!(
            ids,
            [
                "standard",
                "inhibitor",
                "information",
                "hold",
                "dynamic-priority",
                "all"
            ]
        );
    }

    #[test]
    fn information_and_hold_need_tokens_but_take_none() {
        for kind in [&Information as &dyn ArcKind, &Hold] {
            assert!(kind.enables(2, 2));
            assert!(!kind.enables(2, 1));
            assert_eq!(kind.consumes(2, 5), 0);
        }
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
        assert_eq!(DynamicPriority.priority_bonus(-2, 4), -8);
    }
}
