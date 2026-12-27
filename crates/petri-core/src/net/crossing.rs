//! Crossings of lines with a look of their own.

use super::Net;
use super::arc::{Arc, Direction};
use super::node::{PlaceId, TransitionId};
use super::view::View;
use serde::{Deserialize, Serialize};

/// How a crossing of two lines is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CrossingStyle {
    /// One line goes over the other in a small arc.
    #[default]
    Hops,
    /// A dot where they cross.
    Dots,
    /// A hollow dot.
    Circles,
    /// A small cross.
    Crosses,
    /// They just cross.
    Plain,
}

impl CrossingStyle {
    pub const ALL: [Self; 5] = [
        Self::Hops,
        Self::Dots,
        Self::Circles,
        Self::Crosses,
        Self::Plain,
    ];

    /// Its name in files, in the settings and for AI assistants.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Hops => "hops",
            Self::Dots => "dots",
            Self::Circles => "circles",
            Self::Crosses => "crosses",
            Self::Plain => "plain",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }
}

/// A line that may cross others: that of an arc or of a link. Arcs of different kinds between
/// the same nodes lie side by side and count as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineId {
    Arc {
        place: PlaceId,
        transition: TransitionId,
        direction: Direction,
    },
    /// The link of this reference place.
    Link(PlaceId),
}

impl From<&Arc> for LineId {
    fn from(arc: &Arc) -> Self {
        Self::Arc {
            place: arc.place,
            transition: arc.transition,
            direction: arc.direction,
        }
    }
}

impl LineId {
    /// The same line where its places and transitions have other ids; `None` if one is gone.
    #[must_use]
    pub fn moved(
        self,
        place: &impl Fn(PlaceId) -> Option<PlaceId>,
        transition: &impl Fn(TransitionId) -> Option<TransitionId>,
    ) -> Option<Self> {
        Some(match self {
            Self::Arc {
                place: p,
                transition: t,
                direction,
            } => Self::Arc {
                place: place(p)?,
                transition: transition(t)?,
                direction,
            },
            Self::Link(p) => Self::Link(place(p)?),
        })
    }
}

/// What is chosen for one crossing of two lines. The firing rules do not use it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CrossingLook {
    /// The two lines, the lesser first.
    pub lines: [LineId; 2],
    /// Which it is of the crossings of the two, along the first of them.
    #[serde(default)]
    pub nth: u32,
    /// The view it is in: in another the lines go another way.
    #[serde(default)]
    pub view: View,
    /// That of the others if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<CrossingStyle>,
    /// The size of the mark, across, in the units of the drawing; that of the others if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
    /// Which copies of the two arcs cross, from 0, in the view of the net with the copies of
    /// objects ×N drawn.
    #[serde(default, skip_serializing_if = "are_first")]
    pub copies: [u32; 2],
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn are_first(copies: &[u32; 2]) -> bool {
    *copies == [0, 0]
}

impl CrossingLook {
    /// The same crossing where the places and transitions have other ids (see
    /// [`LineId::moved`]).
    #[must_use]
    pub fn moved(
        self,
        place: &impl Fn(PlaceId) -> Option<PlaceId>,
        transition: &impl Fn(TransitionId) -> Option<TransitionId>,
    ) -> Option<Self> {
        let [a, b] = self.lines;
        let mut lines = [
            (a.moved(place, transition)?, self.copies[0]),
            (b.moved(place, transition)?, self.copies[1]),
        ];
        lines.sort_unstable();
        Some(Self {
            lines: lines.map(|(line, _)| line),
            copies: lines.map(|(_, copy)| copy),
            ..self
        })
    }
}

impl Net {
    /// Gives the lines of the crossings with a style of their own the new ids of their places and
    /// transitions; crossings of lines that are gone go too.
    pub fn move_crossings(
        &mut self,
        place: &impl Fn(PlaceId) -> Option<PlaceId>,
        transition: &impl Fn(TransitionId) -> Option<TransitionId>,
    ) {
        self.crossings = (self.crossings.iter())
            .filter_map(|c| c.moved(place, transition))
            .collect();
    }

    fn crossing_look(&self, lines: [LineId; 2], nth: u32) -> Option<&CrossingLook> {
        (self.crossings.iter()).find(|c| (c.lines, c.nth, c.view) == (lines, nth, self.view))
    }

    /// The style chosen for crossing number `nth` of two lines in the view shown, if any.
    #[must_use]
    pub fn crossing(&self, lines: [LineId; 2], nth: u32) -> Option<CrossingStyle> {
        self.crossing_look(lines, nth)?.style
    }

    /// The size chosen for the mark of a crossing in the view shown, if any.
    #[must_use]
    pub fn crossing_size(&self, lines: [LineId; 2], nth: u32) -> Option<f32> {
        self.crossing_look(lines, nth)?.size
    }

    /// Chooses the style of a crossing in the view shown; `None` for that of the others.
    pub fn set_crossing(&mut self, lines: [LineId; 2], nth: u32, style: Option<CrossingStyle>) {
        self.change_crossing(lines, nth, |look| look.style = style);
    }

    /// Chooses the size of the mark of a crossing in the view shown; `None` for that of the
    /// others.
    pub fn set_crossing_size(&mut self, lines: [LineId; 2], nth: u32, size: Option<f32>) {
        self.change_crossing(lines, nth, |look| look.size = size);
    }

    fn change_crossing(
        &mut self,
        mut lines: [LineId; 2],
        nth: u32,
        change: impl FnOnce(&mut CrossingLook),
    ) {
        lines.sort_unstable();
        let view = self.view;
        let at =
            (self.crossings.iter()).position(|c| (c.lines, c.nth, c.view) == (lines, nth, view));
        let at = at.unwrap_or_else(|| {
            self.crossings.push(CrossingLook {
                lines,
                nth,
                view,
                style: None,
                size: None,
                copies: [0, 0],
            });
            self.crossings.len() - 1
        });
        change(&mut self.crossings[at]);
        // Nothing of its own any more.
        if self.crossings[at].style.is_none() && self.crossings[at].size.is_none() {
            self.crossings.remove(at);
        }
    }

    /// Forgets the styles of crossings whose lines are no longer there.
    pub fn tidy_crossings(&mut self) {
        if self.crossings.is_empty() {
            return;
        }
        let arcs: std::collections::HashSet<LineId> = self.arcs.iter().map(LineId::from).collect();
        let places = &self.places;
        let there = |line: &LineId| match line {
            LineId::Arc { .. } => arcs.contains(line),
            LineId::Link(p) => (places.get(p.0 as usize)).is_some_and(|p| p.reference.is_some()),
        };
        self.crossings.retain(|c| c.lines.iter().all(there));
    }
}
