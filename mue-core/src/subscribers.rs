//! The set of effects subscribed to one signal.
//!
//! Most signals have one to three subscribers, a few (a theme or color-mode
//! signal) have thousands. Small sets live inline in a list; large ones keep
//! a list with holes and a hash index into it, so subscribing and
//! unsubscribing stay O(1) amortized. Either way effects stay in the order
//! they subscribed in, also after others unsubscribe, so they run in the
//! same order on every notification.

use std::hash::BuildHasher;

use hashbrown::{HashTable, hash_table::Entry};
use rustc_hash::FxBuildHasher;
use smallvec::SmallVec;

use crate::effect::EffectId;

/// Inline subscribers before switching to the indexed list.
const INLINE: usize = 8;

pub(crate) enum Subscribers {
    Few(SmallVec<[EffectId; 2]>),
    Many(Box<Many>),
}

pub(crate) struct Many {
    /// Subscribers in subscription order, `None` where one unsubscribed.
    slots: Vec<Option<EffectId>>,
    /// The slot of each subscriber, hashed by its effect.
    index: HashTable<usize>,
}

fn hash(effect: EffectId) -> u64 {
    FxBuildHasher.hash_one(effect)
}

impl Many {
    fn new(list: &[EffectId]) -> Box<Self> {
        let mut many = Box::new(Self {
            slots: list.iter().copied().map(Some).collect(),
            index: HashTable::new(),
        });
        many.reindex();
        many
    }

    fn slot_hash(slots: &[Option<EffectId>], slot: usize) -> u64 {
        hash(slots[slot].expect("indexed slots hold a subscriber"))
    }

    fn reindex(&mut self) {
        let Self { slots, index } = self;
        index.clear();
        index.reserve(slots.len(), |&slot| Self::slot_hash(slots, slot));
        for (slot, effect) in slots.iter().enumerate() {
            if let Some(effect) = effect {
                index.insert_unique(hash(*effect), slot, |&slot| Self::slot_hash(slots, slot));
            }
        }
    }

    fn insert(&mut self, effect: EffectId) {
        let Self { slots, index } = self;
        let found = index.entry(
            hash(effect),
            |&slot| slots[slot] == Some(effect),
            |&slot| Self::slot_hash(slots, slot),
        );
        if let Entry::Vacant(entry) = found {
            entry.insert(slots.len());
            slots.push(Some(effect));
        }
    }

    /// Returns false once few enough remain to go back inline.
    fn remove(&mut self, effect: EffectId) -> bool {
        let Self { slots, index } = self;
        let Ok(found) = index.find_entry(hash(effect), |&slot| slots[slot] == Some(effect)) else {
            return true;
        };
        slots[found.remove().0] = None;
        if index.len() <= INLINE / 2 {
            return false;
        }
        // Compact once holes outnumber subscribers: amortized O(1) per removal.
        if slots.len() - index.len() > index.len() {
            slots.retain(Option::is_some);
            slots.shrink_to(slots.len() * 2);
            self.reindex();
            self.index.shrink_to(self.slots.len() * 2, |&slot| {
                Self::slot_hash(&self.slots, slot)
            });
        }
        true
    }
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
                    let mut many = Many::new(list);
                    many.insert(effect);
                    *self = Self::Many(many);
                }
            }
            Self::Many(many) => many.insert(effect),
        }
    }

    pub fn remove(&mut self, effect: &EffectId) {
        match self {
            Self::Few(list) => {
                if let Some(index) = list.iter().position(|id| id == effect) {
                    list.remove(index);
                }
            }
            Self::Many(many) => {
                if !many.remove(*effect) {
                    *self = Self::Few(many.slots.iter().flatten().copied().collect());
                }
            }
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        match self {
            Self::Few(list) => list.len(),
            Self::Many(many) => many.index.len(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &EffectId> {
        let (few, many) = match self {
            Self::Few(list) => (Some(list.iter()), None),
            Self::Many(many) => (None, Some(many.slots.iter().flatten())),
        };
        few.into_iter().flatten().chain(many.into_iter().flatten())
    }

    /// Add every subscriber of `other` after this set's own.
    pub fn extend(&mut self, other: Self) {
        other.iter().for_each(|id| self.insert(*id));
    }
}
