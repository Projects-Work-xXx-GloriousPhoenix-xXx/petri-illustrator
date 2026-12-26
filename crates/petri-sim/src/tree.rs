//! The reachability tree of a net: which markings it can come to, and by which transitions.
//!
//! Time, channels and probabilities do not count: a transition fires at once, taking and putting
//! its tokens, and every enabled one is a branch. The tree is made node by node, as far as it is
//! asked for (see [`ReachabilityTree::open`]), since it may have no end.
//!
//! - A marking that is in the tree already is not followed again: its node says which one it is.
//! - Without inhibitor arcs and priorities, a place that can get any number of tokens gets
//!   [`OMEGA`] of them (Karp and Miller), and the tree is finite. With them that rule does not
//!   hold, so the markings are written out one by one.
//! - The copies of a counted object are alike unless they have values or links of their own: markings that differ only in which copy is which
//!   are one, and so are the firings of copies in the same state.
//! - With priorities, a transition does not fire where the more preferred ones, which start
//!   before it, take the tokens it needs.

use std::collections::HashMap;

use petri_core::{
    ArcKindRegistry, Direction, Error, Marking, Net, ObjectId, PlaceId, TransitionId,
};

use crate::copies::{Expanded, Origins, expand};
use crate::{SimError, id};

/// The tokens of a place that can get any number of them (ω).
pub const OMEGA: u64 = u64::MAX;
/// What stands for [`OMEGA`] while a transition fires: enough for any arc, with room for more.
const PLENTY: u64 = u64::MAX / 2;

/// How the tree goes on after a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// Something can fire, but what comes of it is not in the tree yet.
    More,
    /// The nodes after it are in the tree.
    Children,
    /// Nothing can fire.
    Dead,
    /// The marking of this other node again.
    Again(usize),
}

/// A marking in the tree.
#[derive(Debug, Clone)]
pub struct TreeNode {
    pub parent: Option<usize>,
    /// The transition that led here, and in how many copies of its object it could be.
    pub by: Option<(TransitionId, usize)>,
    pub children: Vec<usize>,
    /// How many firings it is from the initial marking.
    pub level: usize,
    pub after: After,
    tokens: Vec<u64>,
}

/// The copies of a counted object in one copy of what is around it: the places of each.
type Copies = Vec<Vec<usize>>;

/// The reachability tree of a net, as far as it was opened. The nodes are in the order they were
/// made, so a node comes after its parent.
#[derive(Debug, Clone)]
pub struct ReachabilityTree {
    net: Net,
    places: Origins,
    transitions: Origins,
    /// The arcs of each transition: inputs, outputs.
    arcs: Vec<(Vec<usize>, Vec<usize>)>,
    /// The copies of each counted object, inner objects first.
    copies: Vec<(ObjectId, Vec<Copies>)>,
    priorities: bool,
    omega: bool,
    nodes: Vec<TreeNode>,
    /// The first node of each marking.
    first: HashMap<Vec<u64>, usize>,
}

impl ReachabilityTree {
    /// The tree of `net` with its initial marking only. With `priorities`, they decide what fires.
    ///
    /// # Errors
    /// [`SimError::Net`] if the net is not valid, or [`SimError::TooManyCopies`].
    pub fn new(net: &Net, registry: &ArcKindRegistry, priorities: bool) -> Result<Self, SimError> {
        net.validate(registry)?;
        let given = net;
        let Expanded {
            net,
            places,
            transitions,
        } = expand(given).ok_or(SimError::TooManyCopies)?;
        let mut arcs = vec![(Vec::new(), Vec::new()); net.transitions.len()];
        let mut monotone = true;
        for (i, arc) in net.arcs.iter().enumerate() {
            let (inputs, outputs) = &mut arcs[arc.transition.0 as usize];
            if arc.direction == Direction::Output {
                outputs.push(i);
            } else {
                inputs.push(i);
                monotone &= registry.get(&arc.kind).is_some_and(|k| k.monotone());
            }
        }
        let mut tree = Self {
            copies: copies_of(given, &places),
            net,
            places,
            transitions,
            arcs,
            priorities,
            omega: monotone && !priorities,
            nodes: Vec::new(),
            first: HashMap::new(),
        };
        let mut start = tree.net.initial_marking().as_slice().to_vec();
        tree.sort_copies(&mut start);
        tree.add(None, None, start, registry)?;
        Ok(tree)
    }

    /// The nodes; the first is the initial marking.
    #[must_use]
    pub fn nodes(&self) -> &[TreeNode] {
        &self.nodes
    }

    /// The tokens of `place` in `node`, in each of its copies; none for a reference place's id.
    #[must_use]
    pub fn tokens(&self, node: usize, place: PlaceId) -> &[u64] {
        &self.nodes[node].tokens[self.places.copies(place.0 as usize)]
    }

    /// Whether a place without bounds shows as [`OMEGA`]. If not, such a tree has no end.
    #[must_use]
    pub fn finds_unbounded(&self) -> bool {
        self.omega
    }

    /// Whether nothing is left to open.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.nodes.iter().all(|n| n.after != After::More)
    }

    /// Adds the nodes after `node`, if they are not there yet.
    ///
    /// # Errors
    /// More tokens in a place than can be counted.
    pub fn open(&mut self, node: usize, registry: &ArcKindRegistry) -> Result<(), SimError> {
        if self.nodes.get(node).is_none_or(|n| n.after != After::More) {
            return Ok(());
        }
        let tokens = self.nodes[node].tokens.clone();
        let marking = Marking::new(tokens.clone());
        let mut found: Vec<(TransitionId, usize, Vec<u64>)> = Vec::new();
        // The copy fired last and where in `found` what came of it is.
        let mut last: Option<(usize, usize)> = None;
        for t in self.firing(&marking, registry)? {
            if let Some((copy, at)) = last
                && copy + 1 == t
                && self.alike(copy, t, &tokens)
            {
                found[at].1 += 1;
                last = Some((t, at));
                continue;
            }
            let mut after = self.fire(t, &tokens, registry)?;
            self.sort_copies(&mut after);
            if self.omega {
                self.widen(node, &mut after);
            }
            let by = TransitionId(id(self.transitions.of(t)));
            let at = if let Some(at) = found.iter().position(|(b, _, m)| *b == by && *m == after) {
                found[at].1 += 1;
                at
            } else {
                found.push((by, 1, after));
                found.len() - 1
            };
            last = Some((t, at));
        }
        self.nodes[node].after = After::Children;
        for (by, copies, after) in found {
            let child = self.add(Some(node), Some((by, copies)), after, registry)?;
            self.nodes[node].children.push(child);
        }
        Ok(())
    }

    /// Opens whole levels, one after another, while the tree has no more than `most` nodes. The
    /// first level is opened in any case.
    ///
    /// # Errors
    /// As [`ReachabilityTree::open`].
    pub fn open_levels(&mut self, most: usize, registry: &ArcKindRegistry) -> Result<(), SimError> {
        loop {
            let open: Vec<usize> = (0..self.nodes.len())
                .filter(|&i| self.nodes[i].after == After::More)
                .collect();
            if open.is_empty() {
                return Ok(());
            }
            let before = (self.nodes.len() > 1).then(|| (self.nodes.clone(), self.first.clone()));
            for node in open {
                self.open(node, registry)?;
                if self.nodes.len() > most
                    && let Some((nodes, first)) = before
                {
                    (self.nodes, self.first) = (nodes, first);
                    return Ok(());
                }
            }
            if self.nodes.len() > most {
                return Ok(());
            }
        }
    }

    fn add(
        &mut self,
        parent: Option<usize>,
        by: Option<(TransitionId, usize)>,
        tokens: Vec<u64>,
        registry: &ArcKindRegistry,
    ) -> Result<usize, SimError> {
        let node = self.nodes.len();
        let after = if let Some(&first) = self.first.get(&tokens) {
            After::Again(first)
        } else {
            let marking = Marking::new(tokens.clone());
            self.first.insert(tokens.clone(), node);
            let mut dead = true;
            for t in 0..self.arcs.len() {
                if self.allows(t, &marking, registry)? {
                    dead = false;
                    break;
                }
            }
            if dead { After::Dead } else { After::More }
        };
        self.nodes.push(TreeNode {
            parent,
            by,
            children: Vec::new(),
            level: parent.map_or(0, |p| self.nodes[p].level + 1),
            after,
            tokens,
        });
        Ok(node)
    }

    fn inputs(&self, t: usize) -> impl Iterator<Item = &petri_core::Arc> {
        self.arcs[t].0.iter().map(|&i| &self.net.arcs[i])
    }

    fn allows(&self, t: usize, marking: &Marking, r: &ArcKindRegistry) -> Result<bool, Error> {
        self.net.allow(self.inputs(t), marking, r)
    }

    /// The transitions (copies) that may fire in `marking`, in order.
    fn firing(&self, marking: &Marking, r: &ArcKindRegistry) -> Result<Vec<usize>, Error> {
        let mut enabled = Vec::new();
        for t in 0..self.arcs.len() {
            if self.allows(t, marking, r)? {
                enabled.push(t);
            }
        }
        if !self.priorities {
            return Ok(enabled);
        }
        let mut ranked = Vec::new();
        for t in enabled {
            let object = self.net.object_priority(TransitionId(id(t)));
            let dynamic = self.net.bonus(self.inputs(t), marking, r)?;
            ranked.push(((object, dynamic, self.net.transitions[t].priority), t));
        }
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        // What the more preferred ones leave.
        let mut left = marking.clone();
        let mut firing = Vec::new();
        for equals in ranked.chunk_by(|a, b| a.0 == b.0) {
            let from = firing.len();
            for &(_, t) in equals {
                if self.allows(t, &left, r)? {
                    firing.push(t);
                }
            }
            for &t in &firing[from..] {
                self.start_all(t, &mut left, r)?;
            }
        }
        firing.sort_unstable();
        Ok(firing)
    }

    /// Takes the tokens of as many firings of `t` as can start in `left`.
    fn start_all(&self, t: usize, left: &mut Marking, r: &ArcKindRegistry) -> Result<(), Error> {
        if !self.allows(t, left, r)? {
            return Ok(());
        }
        let mut once: HashMap<usize, u64> = HashMap::new();
        for (place, n) in self.net.take(self.inputs(t), &mut left.clone(), r)? {
            *once.entry(place.0 as usize).or_default() += n;
        }
        let without = |times: u64| {
            let mut tokens = left.as_slice().to_vec();
            for (&place, &n) in &once {
                tokens[place] = tokens[place].saturating_sub(n.saturating_mul(times));
            }
            Marking::new(tokens)
        };
        let most = once.iter().map(|(&p, &n)| left.as_slice()[p] / n).min();
        let Some(most) = most else {
            return Ok(()); // It takes nothing.
        };
        let channels = self.net.transitions[t].channels.map_or(u64::MAX, u64::from);
        // It can start one more time after `some` starts, not after `none`: tokens only go.
        let (mut some, mut none) = (0, most.min(channels).max(1));
        while none - some > 1 {
            let middle = some + (none - some) / 2;
            if self.allows(t, &without(middle), r)? {
                some = middle;
            } else {
                none = middle;
            }
        }
        *left = without(some + 1);
        Ok(())
    }

    fn fire(&self, t: usize, tokens: &[u64], r: &ArcKindRegistry) -> Result<Vec<u64>, Error> {
        let plenty = |&n: &u64| if n == OMEGA { PLENTY } else { n };
        let mut marking = Marking::new(tokens.iter().map(plenty).collect());
        self.net.take(self.inputs(t), &mut marking, r)?;
        let outputs = self.arcs[t].1.iter().map(|&i| &self.net.arcs[i]);
        self.net.put(outputs, &mut marking)?;
        let after = marking.as_slice().iter().zip(tokens);
        Ok(after
            .map(|(&n, &before)| if before == OMEGA { OMEGA } else { n })
            .collect())
    }

    /// The places that got more tokens than in a marking on the way to `parent`, with no place
    /// having fewer: the way there can be gone again and again, so they can get any number.
    fn widen(&self, parent: usize, tokens: &mut [u64]) {
        let mut at = Some(parent);
        while let Some(node) = at {
            let node = &self.nodes[node];
            if (node.tokens.iter().zip(&*tokens)).all(|(a, b)| a <= b) {
                for (a, b) in node.tokens.iter().zip(&mut *tokens) {
                    if a < b {
                        *b = OMEGA;
                    }
                }
            }
            at = node.parent;
        }
        self.sort_copies(tokens);
    }

    /// Puts the copies of each counted object in order of their tokens, the most first.
    fn sort_copies(&self, tokens: &mut [u64]) {
        for copies in self.copies.iter().flat_map(|(_, all)| all) {
            let of = |places: &Vec<usize>| places.iter().map(|&p| tokens[p]).collect::<Vec<_>>();
            let mut states: Vec<Vec<u64>> = copies.iter().map(of).collect();
            if states.is_sorted_by(|a, b| a >= b) {
                continue;
            }
            states.sort_unstable_by(|a, b| b.cmp(a));
            for (places, state) in copies.iter().zip(states) {
                for (&place, n) in places.iter().zip(state) {
                    tokens[place] = n;
                }
            }
        }
    }

    /// Whether the copies `a` and `b` = `a` + 1 of a transition are in copies of its object that
    /// lie in the same one of what is around it and have the same tokens.
    fn alike(&self, a: usize, b: usize, tokens: &[u64]) -> bool {
        let t = self.transitions.of(a);
        let Some(&(object, count)) = self.transitions.around(t).last() else {
            return false;
        };
        let (first, count) = (self.transitions.copies(t).start, count as usize);
        if self.transitions.of(b) != t || (a - first) / count != (b - first) / count {
            return false;
        }
        let Some((_, all)) = self.copies.iter().find(|(o, _)| *o == object) else {
            return false;
        };
        let copies = &all[(a - first) / count];
        let [a, b] = [a, b].map(|copy| &copies[(copy - first) % count]);
        a.iter().zip(b).all(|(&p, &q)| tokens[p] == tokens[q])
    }
}

/// The places of each copy of each counted object of `net`, inner objects first.
fn copies_of(net: &Net, places: &Origins) -> Vec<(ObjectId, Vec<Copies>)> {
    let count = |o: ObjectId| net.objects[o.0 as usize].count as usize;
    let mut objects: Vec<(usize, ObjectId)> = (0..net.objects.len())
        .map(|i| ObjectId(id(i)))
        // Copies that differ do not stand for each other.
        .filter(|&o| count(o) > 1 && !net.copies_differ(o))
        .map(|o| (net.ancestors(o).len(), o))
        .collect();
    objects.sort_by_key(|&(depth, _)| std::cmp::Reverse(depth));
    objects
        .into_iter()
        .map(|(_, object)| {
            let around: usize = net.ancestors(object).into_iter().map(count).product();
            let mut all = vec![vec![Vec::new(); count(object)]; around];
            for i in 0..places.len() {
                let with = places.around(i);
                let Some(at) = with.iter().position(|&(o, _)| o == object) else {
                    continue;
                };
                // The copies lie by the outermost object first, by the innermost last.
                let inner: usize = with[at + 1..].iter().map(|&(_, n)| n as usize).product();
                for (k, place) in places.copies(i).enumerate() {
                    let copy = k / inner;
                    all[copy / count(object)][copy % count(object)].push(place);
                }
            }
            (object, all)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(net: &Net, priorities: bool, most: usize) -> ReachabilityTree {
        let registry = ArcKindRegistry::with_builtins();
        let mut tree = ReachabilityTree::new(net, &registry, priorities).unwrap();
        tree.open_levels(most, &registry).unwrap();
        tree
    }

    fn markings(tree: &ReachabilityTree) -> Vec<&[u64]> {
        tree.nodes.iter().map(|n| n.tokens.as_slice()).collect()
    }

    fn states(tree: &ReachabilityTree) -> usize {
        tree.first.len()
    }

    /// Adds to `net` a machine of two states, on and off, of `object`.
    fn machine(net: &mut Net, object: Option<ObjectId>) {
        let (on, off) = (net.add_place("on", 1), net.add_place("off", 0));
        for (from, to) in [(on, off), (off, on)] {
            let t = net.add_transition("t", 0);
            net.add_input(from, t, 1, "standard");
            net.add_output(t, to, 1);
            net.transitions[t.0 as usize].object = object;
            net.places[from.0 as usize].object = object;
        }
    }

    #[test]
    fn a_marking_seen_before_ends_its_branch() {
        let mut net = Net::new("n");
        machine(&mut net, None);
        let tree = tree(&net, false, 100);
        assert_eq!(markings(&tree), [[1, 0], [0, 1], [1, 0]]);
        assert_eq!(tree.nodes[2].after, After::Again(0));
        assert_eq!(tree.nodes[2].by, Some((TransitionId(1), 1)));
        assert!(tree.is_whole());
    }

    /// The net of the textbooks: a source of tokens, and one that needs three of them.
    #[test]
    fn a_place_without_bounds_gets_omega() {
        let mut net = Net::new("n");
        let p = net.add_place("p", 0);
        let done = net.add_place("done", 0);
        let source = net.add_transition("source", 0);
        let sink = net.add_transition("sink", 0);
        net.add_output(source, p, 1);
        net.add_input(p, sink, 3, "standard");
        net.add_output(sink, done, 1);
        let whole = tree(&net, false, 100);
        assert!(whole.is_whole() && whole.finds_unbounded());
        assert_eq!(whole.nodes[1].tokens, [OMEGA, 0]);
        assert_eq!(
            markings(&whole)[2..],
            [[OMEGA, 0], [OMEGA, OMEGA], [OMEGA, OMEGA], [OMEGA, OMEGA]]
        );

        // Nothing is said of a net with an inhibitor arc: its markings go on.
        net.add_input(done, source, 5, "inhibitor");
        let part = tree(&net, false, 10);
        assert!(!part.is_whole() && !part.finds_unbounded());
        assert!(part.nodes.len() <= 10);
        let level = part.nodes.last().unwrap().level;
        for node in &part.nodes {
            assert!(node.after != After::More || node.level == level);
        }
        assert!(!tree(&net, true, 10).finds_unbounded());
    }

    #[test]
    fn with_priorities_the_preferred_ones_take_first() {
        let mut net = Net::new("n");
        let p = net.add_place("p", 3);
        let out = net.add_place("out", 0);
        let first = net.add_transition("first", 1);
        let second = net.add_transition("second", 0);
        for t in [first, second] {
            net.add_input(p, t, 1, "standard");
            net.add_output(t, out, 1);
        }
        let firing = |net: &Net, priorities| -> Vec<u32> {
            let tree = tree(net, priorities, 1);
            let by = |&c: &usize| tree.nodes[c].by.unwrap().0.0;
            tree.nodes[0].children.iter().map(by).collect()
        };
        assert_eq!(firing(&net, false), [0, 1]);
        assert_eq!(firing(&net, true), [0], "it takes all three");
        net.transitions[first.0 as usize].channels = Some(2);
        assert_eq!(firing(&net, true), [0, 1], "one is left");
        net.transitions[first.0 as usize].channels = None;
        net.arcs[0].weight = 2;
        assert_eq!(firing(&net, true), [0, 1], "one is left");
        net.add_input(p, second, 1, "dynamic-priority");
        assert_eq!(firing(&net, true), [1], "3 beats 1");
    }

    #[test]
    fn a_dead_marking_is_told() {
        let mut net = Net::new("n");
        let p = net.add_place("p", 1);
        let t = net.add_transition("t", 0);
        net.add_input(p, t, 1, "standard");
        let tree = tree(&net, false, 100);
        assert_eq!(tree.nodes[1].after, After::Dead);
        assert!(tree.is_whole());
    }

    /// Of 200 machines only how many are on matters.
    #[test]
    fn copies_in_the_same_state_are_one_branch() {
        let mut net = Net::new("n");
        let o = net.add_object("Machine", 0);
        net.objects[0].count = 200;
        machine(&mut net, Some(o));
        let whole = tree(&net, false, 10_000);
        assert_eq!(states(&whole), 201);
        assert!(whole.is_whole());
        assert_eq!(whole.nodes[1].by, Some((TransitionId(0), 200)));
        let on = whole.tokens(1, PlaceId(0));
        assert_eq!((on.len(), on.iter().sum::<u64>()), (200, 199));
    }

    /// Two machines, the second with another place to go to: which one went matters.
    #[test]
    fn copies_that_differ_are_told_apart() {
        let mut net = Net::new("n");
        let o = net.add_object("Machine", 0);
        net.objects[0].count = 2;
        let [a, b] = ["A", "B"].map(|n| net.add_place(n, 0));
        let ready = net.add_place("ready", 1);
        let done = net.add_place("", 0);
        let t = net.add_transition("t", 0);
        for p in [ready, done] {
            net.places[p.0 as usize].object = Some(o);
        }
        net.transitions[t.0 as usize].object = Some(o);
        net.places[done.0 as usize].reference = Some(a);
        net.add_input(ready, t, 1, "standard");
        net.add_output(t, done, 1);
        assert_eq!(states(&tree(&net, false, 100)), 3);
        net.places[done.0 as usize].copy_references = vec![None, Some(b)];
        assert_eq!(states(&tree(&net, false, 100)), 4);
    }

    /// Two halls of two machines: a hall has 0, 1 or 2 on, and the halls are alike.
    #[test]
    fn copies_inside_copies_are_alike_too() {
        let mut net = Net::new("n");
        let hall = net.add_object("Hall", 0);
        let o = net.add_object("Machine", 0);
        net.objects[1].parent = Some(hall);
        net.objects[0].count = 2;
        net.objects[1].count = 2;
        machine(&mut net, Some(o));
        assert_eq!(states(&tree(&net, false, 1000)), 6);
        assert_eq!(states(&tree(&net, true, 1000)), 6);
        // Four machines each drawn are all told apart.
        let mut drawn = Net::new("n");
        for _ in 0..4 {
            machine(&mut drawn, None);
        }
        assert_eq!(states(&tree(&drawn, false, 1000)), 16);
    }
}
