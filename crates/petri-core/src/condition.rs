//! Conditions on the state of a run: "Done has 3 tokens, and Queue is empty or time is over 100".

use serde::{Deserialize, Serialize};

use crate::{PlaceId, TransitionId};

/// What a [`Measure`] is of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Quantity {
    /// Nothing yet: still to be chosen, or its node was deleted.
    #[default]
    Unset,
    /// The model time.
    Time,
    /// The tokens in a place, in all copies of its object together.
    Tokens(PlaceId),
    /// How many firings of a transition have ended, in all copies of its object together.
    Ended(TransitionId),
    /// How many firings of a transition are in progress, in all copies of its object together.
    Firing(TransitionId),
}

/// Tokens of which colour a [`Measure`] counts, or firings with tokens of which colour.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OfColour {
    /// All together.
    #[default]
    All,
    /// Those without a colour.
    Plain,
    /// Those of the colour of this name.
    Colour(String),
}

impl OfColour {
    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_all(&self) -> bool {
        *self == Self::All
    }
}

/// How a [`Test`] compares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sign {
    #[default]
    AtLeast,
    AtMost,
    Equal,
    NotEqual,
    More,
    Less,
}

impl Sign {
    pub const ALL: [Self; 6] = [
        Self::AtLeast,
        Self::AtMost,
        Self::Equal,
        Self::NotEqual,
        Self::More,
        Self::Less,
    ];

    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Self::AtLeast => "≥",
            Self::AtMost => "≤",
            Self::Equal => "=",
            Self::NotEqual => "≠",
            Self::More => ">",
            Self::Less => "<",
        }
    }

    #[allow(clippy::float_cmp)] // The user asks for exactly this number.
    fn holds(self, a: f64, b: f64) -> bool {
        match self {
            Self::AtLeast => a >= b,
            Self::AtMost => a <= b,
            Self::Equal => a == b,
            Self::NotEqual => a != b,
            Self::More => a > b,
            Self::Less => a < b,
        }
    }
}

/// A number that a run has at each moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measure {
    pub what: Quantity,
    /// Of tokens and firings only; the time has no colour.
    #[serde(default, skip_serializing_if = "OfColour::is_all")]
    pub colour: OfColour,
}

impl Measure {
    /// Of all colours together.
    #[must_use]
    pub fn new(what: Quantity) -> Self {
        Self {
            what,
            colour: OfColour::All,
        }
    }
}

/// One comparison: of something in the run with a number, or with something else in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Test {
    #[serde(flatten)]
    pub left: Measure,
    pub sign: Sign,
    /// The number compared with, unless there is `than`.
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub than: Option<Measure>,
}

impl Test {
    #[must_use]
    pub fn new(what: Quantity, sign: Sign, value: f64) -> Self {
        Self {
            left: Measure::new(what),
            sign,
            value,
            than: None,
        }
    }

    fn sides(&self) -> impl Iterator<Item = &Measure> {
        std::iter::once(&self.left).chain(&self.than)
    }

    fn is_complete(&self) -> bool {
        self.sides().all(|side| side.what != Quantity::Unset)
    }
}

/// A comparison or a group of conditions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Condition {
    Test(Test),
    Group(Group),
}

impl Condition {
    /// Whether nothing in it is still to be chosen or filled.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        match self {
            Self::Test(test) => test.is_complete(),
            Self::Group(group) => group.is_complete(),
        }
    }

    /// Whether it is true where `value` gives what the comparisons look at. One not complete is not.
    pub fn holds(&self, value: &dyn Fn(&Measure) -> f64) -> bool {
        match self {
            Self::Test(test) => {
                test.is_complete() && {
                    let right = test.than.as_ref().map_or(test.value, value);
                    test.sign.holds(value(&test.left), right)
                }
            }
            Self::Group(group) => group.holds(value),
        }
    }
}

/// Conditions joined by "and" (`any` is false) or by "or".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Group {
    #[serde(default)]
    pub any: bool,
    pub of: Vec<Condition>,
}

impl Group {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.of.is_empty()
    }

    /// See [`Condition::is_complete`]; an empty group is not complete.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.of.is_empty() && self.of.iter().all(Condition::is_complete)
    }

    /// See [`Condition::holds`]; an empty group does not hold.
    pub fn holds(&self, value: &dyn Fn(&Measure) -> f64) -> bool {
        if self.any {
            self.of.iter().any(|c| c.holds(value))
        } else {
            !self.of.is_empty() && self.of.iter().all(|c| c.holds(value))
        }
    }

    /// Calls `f` with every comparison in it.
    pub fn each(&self, f: &mut dyn FnMut(&Test)) {
        for condition in &self.of {
            match condition {
                Condition::Test(test) => f(test),
                Condition::Group(group) => group.each(f),
            }
        }
    }

    /// Changes what its comparisons look at (the ids of nodes moved).
    pub fn change(&mut self, f: &mut dyn FnMut(Quantity) -> Quantity) {
        self.each_mut(&mut |side| side.what = f(side.what));
    }

    /// Calls `f` with all that its comparisons look at, to change it.
    fn each_mut(&mut self, f: &mut dyn FnMut(&mut Measure)) {
        for condition in &mut self.of {
            match condition {
                Condition::Test(test) => {
                    f(&mut test.left);
                    test.than.iter_mut().for_each(&mut *f);
                }
                Condition::Group(group) => group.each_mut(f),
            }
        }
    }

    pub(crate) fn colour_renamed(&mut self, old: &str, new: &str) {
        self.each_mut(&mut |side| {
            if matches!(&side.colour, OfColour::Colour(name) if name == old) {
                side.colour = OfColour::Colour(new.to_owned());
            }
        });
    }

    /// What was looked at is gone with the colour, so it is to be chosen again.
    pub(crate) fn colour_removed(&mut self, name: &str) {
        self.each_mut(&mut |side| {
            if matches!(&side.colour, OfColour::Colour(own) if own == name) {
                *side = Measure::default();
            }
        });
    }

    /// All tokens are plain now: each side counts them all.
    pub(crate) fn colours_given_up(&mut self) {
        self.each_mut(&mut |side| side.colour = OfColour::All);
    }

    pub(crate) fn place_removed(&mut self, id: PlaceId) {
        self.change(&mut |what| match what {
            Quantity::Tokens(p) if p == id => Quantity::Unset,
            Quantity::Tokens(p) if p > id => Quantity::Tokens(PlaceId(p.0 - 1)),
            other => other,
        });
    }

    pub(crate) fn transition_removed(&mut self, id: TransitionId) {
        self.change(&mut |what| match what {
            Quantity::Ended(t) | Quantity::Firing(t) if t == id => Quantity::Unset,
            Quantity::Ended(t) if t > id => Quantity::Ended(TransitionId(t.0 - 1)),
            Quantity::Firing(t) if t > id => Quantity::Firing(TransitionId(t.0 - 1)),
            other => other,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Net;

    fn test(what: Quantity, sign: Sign, value: f64) -> Condition {
        Condition::Test(Test::new(what, sign, value))
    }

    #[test]
    fn groups_join_by_and_and_or() {
        let (done, queue) = (Quantity::Tokens(PlaceId(0)), Quantity::Tokens(PlaceId(1)));
        let either = Group {
            any: true,
            of: vec![
                test(queue, Sign::Equal, 0.0),
                test(Quantity::Time, Sign::More, 100.0),
            ],
        };
        let all = Group {
            any: false,
            of: vec![test(done, Sign::AtLeast, 3.0), Condition::Group(either)],
        };
        let holds = |tokens: [f64; 2], time: f64| {
            all.holds(&|side| match side.what {
                Quantity::Tokens(p) => tokens[p.0 as usize],
                _ => time,
            })
        };
        assert!(holds([3.0, 0.0], 5.0));
        assert!(!holds([3.0, 1.0], 100.0));
        assert!(holds([4.0, 1.0], 100.5));
        assert!(!holds([2.0, 0.0], 100.5));
        assert!(!Group::default().holds(&|_| 0.0));
    }

    #[test]
    fn two_quantities_are_compared() {
        let of = |colour: &str| Measure {
            what: Quantity::Tokens(PlaceId(0)),
            colour: OfColour::Colour(colour.to_owned()),
        };
        let mut test = Test {
            left: of("red"),
            than: Some(of("blue")),
            ..Test::default()
        };
        let holds = |test: &Test, red: f64, blue: f64| {
            Condition::Test(test.clone()).holds(&|side| {
                if side.colour == OfColour::Colour("red".into()) {
                    red
                } else {
                    blue
                }
            })
        };
        assert!(holds(&test, 2.0, 2.0) && !holds(&test, 1.0, 2.0));
        // Both sides are to be chosen.
        test.than = Some(Measure::default());
        assert!(!holds(&test, 2.0, 0.0));
        let json = serde_json::to_value(&test).unwrap();
        assert_eq!(json["what"], serde_json::json!({ "tokens": 0 }));
        assert_eq!(serde_json::from_value::<Test>(json).unwrap(), test);
        // As written before there were two sides.
        let old = r#"{"what":{"ended":2},"sign":"equal","value":3.0}"#;
        let old: Test = serde_json::from_str(old).unwrap();
        let new = Test::new(Quantity::Ended(TransitionId(2)), Sign::Equal, 3.0);
        assert_eq!(old, new);
    }

    #[test]
    fn conditions_follow_their_colour() {
        let mut net = Net::new("n");
        net.add_place("a", 0);
        for name in ["red", "blue"] {
            net.colours.push(crate::TokenColour {
                name: name.to_owned(),
                color: crate::Rgb([200, 0, 0]),
            });
        }
        let of = |name: &str| {
            Condition::Test(Test {
                left: Measure {
                    what: Quantity::Tokens(PlaceId(0)),
                    colour: OfColour::Colour(name.to_owned()),
                },
                ..Test::default()
            })
        };
        let inner = Group {
            any: true,
            of: vec![of("red")],
        };
        net.stop_when.of = vec![of("blue"), Condition::Group(inner)];
        net.rename_colour("red", "ruby");
        net.remove_colour("blue");
        let mut left = Vec::new();
        net.stop_when
            .each(&mut |t| left.push((t.left.what, t.left.colour.clone())));
        assert_eq!(
            left,
            [
                (Quantity::Unset, OfColour::All),
                (
                    Quantity::Tokens(PlaceId(0)),
                    OfColour::Colour("ruby".into())
                )
            ]
        );
    }

    #[test]
    fn conditions_follow_their_nodes() {
        let mut net = Net::new("n");
        for name in ["a", "b", "c"] {
            net.add_place(name, 0);
            net.add_transition(name, 0);
        }
        net.stop_when.of = vec![
            test(Quantity::Tokens(PlaceId(1)), Sign::AtLeast, 1.0),
            test(Quantity::Tokens(PlaceId(2)), Sign::AtLeast, 1.0),
            test(Quantity::Ended(TransitionId(2)), Sign::AtLeast, 1.0),
        ];
        assert!(net.stop_when.is_complete());
        net.remove_place(PlaceId(1)).unwrap();
        net.remove_transition(TransitionId(0)).unwrap();
        let mut left = Vec::new();
        net.stop_when.each(&mut |t| left.push(t.left.what));
        assert_eq!(
            left,
            [
                Quantity::Unset,
                Quantity::Tokens(PlaceId(1)),
                Quantity::Ended(TransitionId(1))
            ]
        );
        assert!(!net.stop_when.is_complete());
    }
}
