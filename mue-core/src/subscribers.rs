//! The set of effects subscribed to one signal.
//!
//! Most signals have one to three subscribers, a few (a theme or color-mode
//! signal) have thousands. Small sets live inline in a list; large ones move
//! to an indexed set so subscribing and unsubscribing stay O(1). Both keep a
//! deterministic order, so effects run in the same order on every run.

use indexmap::IndexSet;
use rustc_hash::FxBuildHasher;
use smallvec::SmallVec;

use crate::effect::EffectId;

/// Inline subscribers before switching to the indexed set.
const INLINE: usize = 8;

pub(crate) enum Subscribers {
    Few(SmallVec<[EffectId; 2]>),
    Many(IndexSet<EffectId, FxBuildHasher>),
}

impl Default for Subscribers {
    fn default() -> Self {
        Self::Few(SmallVec::new())
    }
}

impl Subscribers {
    pub fn insert(&mut self, effect: EffectId) {
        match self {
            Self::Few(list) => {
                if list.contains(&effect) {
                    return;
                }
                if list.len() < INLINE {
                    list.push(effect);
                } else {
                    let mut set = IndexSet::with_capacity_and_hasher(INLINE * 2, FxBuildHasher);
                    set.extend(list.drain(..));
                    set.insert(effect);
                    *self = Self::Many(set);
                }
            }
            Self::Many(set) => {
                set.insert(effect);
            }
        }
    }

    pub fn remove(&mut self, effect: &EffectId) {
        match self {
            Self::Few(list) => {
                if let Some(index) = list.iter().position(|id| id == effect) {
                    list.remove(index);
                }
            }
            Self::Many(set) => {
                set.swap_remove(effect);
                // A theme signal read by a huge list keeps the room for all
                // of it after the list is gone: give most of it back.
                if set.capacity() > 64 && set.len() < set.capacity() / 4 {
                    set.shrink_to(set.len() * 2);
                }
            }
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Few(list) => list.len(),
            Self::Many(set) => set.len(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &EffectId> {
        let (few, many) = match self {
            Self::Few(list) => (Some(list.iter()), None),
            Self::Many(set) => (None, Some(set.iter())),
        };
        few.into_iter().flatten().chain(many.into_iter().flatten())
    }

    /// Add every subscriber of `other` (keeping this set's order first).
    pub fn extend(&mut self, other: Self) {
        match other {
            Self::Few(list) => list.into_iter().for_each(|id| self.insert(id)),
            Self::Many(set) => set.into_iter().for_each(|id| self.insert(id)),
        }
    }
}
