//! Tokens in places.

use super::node::PlaceId;
use super::{Net, index};
use crate::Error;
use serde::{Deserialize, Serialize};

/// Number of tokens in each place, indexed by [`PlaceId`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marking(Vec<u64>);

impl Marking {
    /// A marking of these tokens, in id order of the places.
    #[must_use]
    pub fn new(tokens: Vec<u64>) -> Self {
        Self(tokens)
    }

    /// Tokens in `place`, or `None` if the place does not exist.
    #[must_use]
    pub fn get(&self, place: PlaceId) -> Option<u64> {
        self.0.get(place.0 as usize).copied()
    }

    /// Tokens of `kind` (0: plain, then the net's colours) in `place` of a net of `places` places,
    /// in a marking of a net written out by colours (see [`Unfolded`](crate::Unfolded)). `None` if
    /// this is not such a marking: then all tokens are plain.
    #[must_use]
    pub fn of_kind(&self, place: PlaceId, kind: usize, places: usize) -> Option<u64> {
        let i = places * (kind + 1) + place.0 as usize;
        self.0.get(i).copied()
    }

    /// Tokens in every place, in id order.
    #[must_use]
    pub fn as_slice(&self) -> &[u64] {
        &self.0
    }

    /// Puts `tokens` back into `place` (for a firing that was interrupted).
    ///
    /// # Errors
    /// [`Error::UnknownPlace`] if there is none.
    pub fn give(&mut self, place: PlaceId, tokens: u64) -> Result<(), Error> {
        let slot = self.slot(place)?;
        *slot = slot.saturating_add(tokens);
        Ok(())
    }

    /// Takes `tokens` out of `place`, or as many as there are.
    ///
    /// # Errors
    /// [`Error::UnknownPlace`] if there is none.
    pub fn take(&mut self, place: PlaceId, tokens: u64) -> Result<(), Error> {
        let slot = self.slot(place)?;
        *slot = slot.saturating_sub(tokens);
        Ok(())
    }

    pub(super) fn slot(&mut self, place: PlaceId) -> Result<&mut u64, Error> {
        self.0
            .get_mut(place.0 as usize)
            .ok_or(Error::UnknownPlace(place))
    }
}

impl Net {
    /// The marking the net starts in, tokens of all colours together.
    #[must_use]
    pub fn initial_marking(&self) -> Marking {
        Marking(
            self.places
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    if p.reference.is_some() {
                        0
                    } else {
                        self.all_tokens(PlaceId(index(i)))
                    }
                })
                .collect(),
        )
    }
}
