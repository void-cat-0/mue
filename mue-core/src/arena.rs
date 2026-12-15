//! A slot map that gives memory back.
//!
//! [`Arena`] has the parts of [`slotmap::SlotMap`] that mue uses and the same
//! keys, plus [`Arena::shrink`]: once most of its entries are gone (a huge
//! list was shown and closed), the vacant slots at its end are cut off and
//! its storage reallocated to fit. A `SlotMap` keeps the storage of the most
//! entries it ever held for as long as it lives.
//!
//! A key names a slot index and a version. A slot's version grows each time
//! it is filled or emptied, so a key to a removed entry never finds a later
//! one. Slots cut off by `shrink` take their versions with them; the arena
//! remembers the highest one and starts every slot it adds afterwards above
//! it, so old keys still find nothing.
//!
//! ```
//! use mue_core::arena::Arena;
//! slotmap::new_key_type! { struct Id; }
//!
//! let mut arena: Arena<Id, u32> = Arena::with_key();
//! let keys: Vec<Id> = (0..1000).map(|i| arena.insert(i)).collect();
//! let first = keys[0];
//! for key in &keys[1..] {
//!     arena.remove(*key);
//! }
//! arena.shrink();
//! assert!(arena.capacity() < 100);
//! assert_eq!(arena[first], 0);
//! assert_eq!(arena.get(keys[999]), None);
//! let again = arena.insert(7);
//! assert_eq!(arena.get(keys[1]), None);
//! assert_eq!(arena[again], 7);
//! ```

use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    marker::PhantomData,
    ops::{Index, IndexMut},
};

use slotmap::{Key, KeyData};

struct Slot<V> {
    /// Odd while filled, even while vacant.
    version: u32,
    value: Option<V>,
}

/// A slot map whose storage shrinks again; see [the module](self).
pub struct Arena<K: Key, V> {
    slots: Vec<Slot<V>>,
    /// Vacant slot indices, lowest first: new entries fill the front, so
    /// the end empties out and `shrink` can cut it off.
    free: BinaryHeap<Reverse<u32>>,
    len: usize,
    /// Above the version of every slot cut off by `shrink`.
    floor: u32,
    _key: PhantomData<fn(K) -> K>,
}

impl<K: Key, V> Default for Arena<K, V> {
    fn default() -> Self {
        Self::with_key()
    }
}

fn key<K: Key>(index: u32, version: u32) -> K {
    KeyData::from_ffi((u64::from(version) << 32) | u64::from(index)).into()
}

fn split<K: Key>(key: K) -> (usize, u32) {
    let ffi = key.data().as_ffi();
    ((ffi & 0xffff_ffff) as usize, (ffi >> 32) as u32)
}

impl<K: Key, V> Arena<K, V> {
    pub fn with_key() -> Self {
        Self {
            slots: Vec::new(),
            free: BinaryHeap::new(),
            len: 0,
            floor: 0,
            _key: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The slots allocated, filled or not.
    pub fn capacity(&self) -> usize {
        self.slots.capacity()
    }

    pub fn insert(&mut self, value: V) -> K {
        if let Some(Reverse(index)) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.version = slot.version.wrapping_add(1) | 1;
            slot.value = Some(value);
            self.len += 1;
            return key(index, slot.version);
        }
        let index = self.slots.len() as u32;
        assert!(index < u32::MAX, "arena is full");
        let version = self.floor | 1;
        self.slots.push(Slot { version, value: Some(value) });
        self.len += 1;
        key(index, version)
    }

    fn slot(&self, key: K) -> Option<&Slot<V>> {
        let (index, version) = split(key);
        self.slots.get(index).filter(|slot| slot.version == version && slot.value.is_some())
    }

    pub fn contains_key(&self, key: K) -> bool {
        self.slot(key).is_some()
    }

    pub fn get(&self, key: K) -> Option<&V> {
        self.slot(key).and_then(|slot| slot.value.as_ref())
    }

    pub fn get_mut(&mut self, key: K) -> Option<&mut V> {
        let (index, version) = split(key);
        self.slots
            .get_mut(index)
            .filter(|slot| slot.version == version)
            .and_then(|slot| slot.value.as_mut())
    }

    pub fn remove(&mut self, key: K) -> Option<V> {
        let (index, version) = split(key);
        let slot = self.slots.get_mut(index).filter(|slot| slot.version == version)?;
        let value = slot.value.take()?;
        slot.version = slot.version.wrapping_add(1);
        self.free.push(Reverse(index as u32));
        self.len -= 1;
        Some(value)
    }

    /// Keep the entries `keep` returns true for.
    pub fn retain(&mut self, mut keep: impl FnMut(K, &mut V) -> bool) {
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            let Some(value) = slot.value.as_mut() else { continue };
            if !keep(key(index as u32, slot.version), value) {
                slot.value = None;
                slot.version = slot.version.wrapping_add(1);
                self.free.push(Reverse(index as u32));
                self.len -= 1;
            }
        }
    }

    /// Remove every entry. Their keys stay invalid.
    pub fn clear(&mut self) {
        self.retain(|_, _| false);
    }

    pub fn iter(&self) -> impl Iterator<Item = (K, &V)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| Some((key(index as u32, slot.version), slot.value.as_ref()?)))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (K, &mut V)> {
        self.slots
            .iter_mut()
            .enumerate()
            .filter_map(|(index, slot)| Some((key(index as u32, slot.version), slot.value.as_mut()?)))
    }

    pub fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.slots.iter().filter_map(|slot| slot.value.as_ref())
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.slots.iter_mut().filter_map(|slot| slot.value.as_mut())
    }

    /// Whether most of the storage is vacant, so [`shrink`](Self::shrink)
    /// would give back a good part of it.
    pub fn is_sparse(&self) -> bool {
        self.slots.capacity() >= 4096 && self.len < self.slots.capacity() / 4
    }

    /// Cut off the vacant slots at the end and fit the storage to what is
    /// left. Entries and their keys are unchanged. Entries in the middle
    /// keep their slots: a sparse arena whose last slot is filled gives
    /// back only the free list's spare room.
    pub fn shrink(&mut self) {
        let mut end = self.slots.len();
        while end > 0 && self.slots[end - 1].value.is_none() {
            end -= 1;
            self.floor = self.floor.max(self.slots[end].version.wrapping_add(1));
        }
        if end < self.slots.len() {
            self.slots.truncate(end);
            self.free.retain(|&Reverse(index)| (index as usize) < end);
        }
        // Leave some room so the next few inserts do not reallocate at once.
        let room = |len: usize| len + len / 8;
        if self.slots.capacity() > room(self.slots.len()) {
            self.slots.shrink_to(room(self.slots.len()));
        }
        if self.free.capacity() > room(self.free.len()) {
            self.free.shrink_to(room(self.free.len()));
        }
    }
}

impl<K: Key, V> Index<K> for Arena<K, V> {
    type Output = V;

    #[track_caller]
    fn index(&self, key: K) -> &V {
        self.get(key).expect("invalid arena key")
    }
}

impl<K: Key, V> IndexMut<K> for Arena<K, V> {
    #[track_caller]
    fn index_mut(&mut self, key: K) -> &mut V {
        self.get_mut(key).expect("invalid arena key")
    }
}
