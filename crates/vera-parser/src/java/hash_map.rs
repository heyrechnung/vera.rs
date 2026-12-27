// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

const DEFAULT_CAPACITY: u32 = 16;
/// A smaller capacity iterates in the same order.
const MIN_CAPACITY: u32 = 4;
const MAX_CAPACITY: u32 = 1 << 30;
/// Maps with more entries get an index.
const MAX_SMALL_LEN: usize = 32;

/// `hashCode()` of a map key.
pub trait JavaHash {
    fn java_hash(&self) -> i32;

    /// A total order that agrees with `Eq`. It finds keys of the same hash.
    fn java_compare(&self, other: &Self) -> Ordering;
}

impl JavaHash for i32 {
    fn java_hash(&self) -> i32 {
        *self
    }

    fn java_compare(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}

impl JavaHash for i64 {
    fn java_hash(&self) -> i32 {
        (*self ^ (*self >> 32)) as i32
    }

    fn java_compare(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}

/// A map that iterates in the order of `java.util.HashMap`: by bucket, and
/// within a bucket in the order in which the keys were added. The order can
/// differ once a bucket of at least 64 has held more than eight keys.
#[derive(Clone)]
pub struct JavaHashMap<K, V> {
    entries: Entries<K, V>,
    /// Number of buckets, 0 until it is known.
    capacity: u32,
    /// Whether an entry was ever added. Until then `put_all` picks the capacity.
    used: bool,
}

#[derive(Clone)]
struct Entry<K, V> {
    hash: i32,
    key: K,
    value: V,
}

#[derive(Clone)]
enum Entries<K, V> {
    /// In iteration order.
    Small(Vec<Entry<K, V>>),
    Large(Box<IndexedEntries<K, V>>),
}

#[derive(Clone)]
struct IndexedEntries<K, V> {
    /// Keys of a bucket are in the order in which they were added. `None` is a
    /// removed entry.
    slots: Vec<Option<Entry<K, V>>>,
    len: usize,
    /// Slots by key hash. Slots of the same hash are sorted by key.
    index: BTreeMap<i32, Slots>,
    /// Slots in iteration order, computed on demand.
    order: OnceLock<Vec<usize>>,
}

/// The slots of one hash. Mostly it is a single one.
#[derive(Clone)]
enum Slots {
    One([usize; 1]),
    Many(Vec<usize>),
}

impl Slots {
    fn as_slice(&self) -> &[usize] {
        match self {
            Slots::One(slot) => slot,
            Slots::Many(slots) => slots,
        }
    }

    fn as_mut_slice(&mut self) -> &mut [usize] {
        match self {
            Slots::One(slot) => slot,
            Slots::Many(slots) => slots,
        }
    }

    fn insert(&mut self, place: usize, slot: usize) {
        if let Slots::One(only) = self {
            *self = Slots::Many(only.to_vec());
        }
        if let Slots::Many(slots) = self {
            slots.insert(place, slot);
        }
    }
}

fn bucket(hash: i32, capacity: u32) -> u32 {
    let hash = hash as u32;
    (hash ^ (hash >> 16)) & (capacity - 1)
}

/// The capacity Java picks when it knows the number of entries in advance. It
/// is twice as large as needed if the entries fill exactly three quarters.
fn capacity_for(len: usize) -> u32 {
    let mut capacity = MIN_CAPACITY;
    while capacity < MAX_CAPACITY && len as u64 * 4 >= u64::from(capacity) * 3 {
        capacity *= 2;
    }
    capacity
}

impl<K, V> Default for JavaHashMap<K, V> {
    fn default() -> Self {
        JavaHashMap {
            entries: Entries::Small(Vec::new()),
            capacity: 0,
            used: false,
        }
    }
}

impl<K, V> JavaHashMap<K, V> {
    /// `new HashMap()`
    pub fn new() -> Self {
        Self::default()
    }

    /// `new HashMap(int)`, `new HashSet(int)`
    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.clamp(MIN_CAPACITY as usize, MAX_CAPACITY as usize);
        JavaHashMap {
            capacity: (capacity as u32).next_power_of_two(),
            ..Self::default()
        }
    }

    /// The empty map that `new HashSet(Collection)` fills with `len` elements.
    pub fn for_collection(len: usize) -> Self {
        JavaHashMap {
            capacity: capacity_for(len).max(DEFAULT_CAPACITY),
            ..Self::default()
        }
    }

    pub fn len(&self) -> usize {
        match &self.entries {
            Entries::Small(entries) => entries.len(),
            Entries::Large(entries) => entries.len,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Keeps the capacity.
    pub fn clear(&mut self) {
        self.entries = Entries::Small(Vec::new());
    }

    /// Returns the room for further entries of a map that is complete.
    pub fn shrink_to_fit(&mut self) {
        match &mut self.entries {
            Entries::Small(entries) => entries.shrink_to_fit(),
            Entries::Large(entries) => entries.slots.shrink_to_fit(),
        }
    }

    /// Whether a new map has the same order after the entries were inserted
    /// one after the other. Can be false for a map where it would be true.
    pub fn is_rebuilt_in_order(&self) -> bool {
        self.capacity <= DEFAULT_CAPACITY && self.len() <= 8
    }

    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter(match &self.entries {
            Entries::Small(entries) => IterState::Small(entries.iter()),
            Entries::Large(entries) => IterState::Large {
                slots: &entries.slots,
                order: entries.order(self.capacity).iter(),
            },
        })
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, value)| value)
    }
}

impl<K: JavaHash + Eq, V> JavaHashMap<K, V> {
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        let hash = key.java_hash();
        let entry = match &self.entries {
            Entries::Small(entries) => entries.iter().find(|entry| entry.is(hash, key)),
            Entries::Large(entries) => entries.slots.get(entries.find(hash, key)?)?.as_ref(),
        };
        entry.map(|entry| &entry.value)
    }

    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        let hash = key.java_hash();
        let entry = match &mut self.entries {
            Entries::Small(entries) => entries.iter_mut().find(|entry| entry.is(hash, key)),
            Entries::Large(entries) => {
                let slot = entries.find(hash, key)?;
                entries.slots.get_mut(slot)?.as_mut()
            }
        };
        entry.map(|entry| &mut entry.value)
    }

    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        self.get(key).is_some()
    }

    /// Returns the previous value. A key that is already present keeps its
    /// position.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(present) = self.get_mut(&key) {
            return Some(std::mem::replace(present, value));
        }
        if self.capacity == 0 {
            self.capacity = DEFAULT_CAPACITY;
        }
        self.used = true;

        let hash = key.java_hash();
        let bucket_len = self.bucket_len(bucket(hash, self.capacity));
        let entry = Entry { hash, key, value };
        match &mut self.entries {
            Entries::Small(entries) if entries.len() < MAX_SMALL_LEN => {
                let target = bucket(hash, self.capacity);
                let position =
                    entries.partition_point(|entry| bucket(entry.hash, self.capacity) <= target);
                entries.insert(position, entry);
            }
            Entries::Small(entries) => {
                let mut indexed = IndexedEntries::new(std::mem::take(entries));
                indexed.push(entry);
                self.entries = Entries::Large(Box::new(indexed));
            }
            Entries::Large(entries) => entries.push(entry),
        }

        if bucket_len >= 8 && self.capacity < 64 {
            self.double_capacity();
        }
        if self.len() as u64 * 4 > u64::from(self.capacity) * 3 {
            self.double_capacity();
        }
        None
    }

    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: JavaHash + Eq + ?Sized,
    {
        let hash = key.java_hash();
        match &mut self.entries {
            Entries::Small(entries) => {
                let position = entries.iter().position(|entry| entry.is(hash, key))?;
                Some(entries.remove(position).value)
            }
            Entries::Large(entries) => entries.remove(hash, key),
        }
    }

    /// `putAll` with a map of `len` entries, also `new HashMap(Map)` if called
    /// on a new map.
    pub fn put_all(&mut self, len: usize, entries: impl IntoIterator<Item = (K, V)>) {
        if !self.used && len > 0 {
            self.capacity = self.capacity.max(capacity_for(len));
        }
        for (key, value) in entries {
            self.insert(key, value);
        }
    }

    /// Only counts while the length matters, which is below 64 buckets.
    fn bucket_len(&self, target: u32) -> usize {
        if self.capacity >= 64 {
            return 0;
        }
        self.iter_hashes()
            .filter(|&hash| bucket(hash, self.capacity) == target)
            .count()
    }

    fn iter_hashes(&self) -> impl Iterator<Item = i32> {
        let (small, large) = match &self.entries {
            Entries::Small(entries) => (Some(entries), None),
            Entries::Large(entries) => (None, Some(&entries.slots)),
        };
        let large = large.into_iter().flatten().flatten();
        small.into_iter().flatten().chain(large).map(|e| e.hash)
    }

    fn double_capacity(&mut self) {
        if self.capacity >= MAX_CAPACITY {
            return;
        }
        self.capacity *= 2;
        match &mut self.entries {
            // the sort is stable, so keys that stay together keep their order
            Entries::Small(entries) => {
                entries.sort_by_key(|entry| bucket(entry.hash, self.capacity))
            }
            Entries::Large(entries) => entries.order = OnceLock::new(),
        }
    }
}

impl<K, V> Entry<K, V> {
    fn is<Q>(&self, hash: i32, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Eq + ?Sized,
    {
        self.hash == hash && self.key.borrow() == key
    }
}

impl<K, V> IndexedEntries<K, V> {
    fn order(&self, capacity: u32) -> &[usize] {
        self.order.get_or_init(|| {
            let slots = self.slots.iter().enumerate();
            let mut order: Vec<(u32, usize)> = slots
                .filter_map(|(slot, entry)| Some((bucket(entry.as_ref()?.hash, capacity), slot)))
                .collect();
            order.sort_unstable();
            order.into_iter().map(|(_, slot)| slot).collect()
        })
    }
}

impl<K: JavaHash, V> IndexedEntries<K, V> {
    fn new(entries: Vec<Entry<K, V>>) -> Self {
        let mut result = IndexedEntries {
            slots: Vec::with_capacity(2 * entries.len()),
            len: 0,
            index: BTreeMap::new(),
            order: OnceLock::new(),
        };
        for entry in entries {
            result.push(entry);
        }
        result
    }

    /// The place of a key among the slots of its hash, or where to add it.
    fn search<Q>(&self, same_hash: &[usize], key: &Q) -> Result<usize, usize>
    where
        K: Borrow<Q>,
        Q: JavaHash + ?Sized,
    {
        same_hash.binary_search_by(|&slot| match self.slots.get(slot) {
            Some(Some(entry)) => entry.key.borrow().java_compare(key),
            _ => Ordering::Less,
        })
    }

    fn find<Q>(&self, hash: i32, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
        Q: JavaHash + ?Sized,
    {
        let same_hash = self.index.get(&hash)?.as_slice();
        let place = self.search(same_hash, key).ok()?;
        same_hash.get(place).copied()
    }

    /// Adds an entry whose key is not present.
    fn push(&mut self, entry: Entry<K, V>) {
        let place = self.index.get(&entry.hash).map_or(0, |same_hash| {
            self.search(same_hash.as_slice(), &entry.key)
                .unwrap_or_else(|place| place)
        });
        let slot = self.slots.len();
        self.index
            .entry(entry.hash)
            .and_modify(|same_hash| same_hash.insert(place, slot))
            .or_insert(Slots::One([slot]));
        self.slots.push(Some(entry));
        self.len += 1;
        self.order = OnceLock::new();
    }

    fn remove<Q>(&mut self, hash: i32, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: JavaHash + ?Sized,
    {
        let same_hash = self.index.get(&hash)?.as_slice();
        let place = self.search(same_hash, key).ok()?;
        let slot = same_hash.get(place).copied()?;
        match self.index.get_mut(&hash)? {
            Slots::Many(slots) if slots.len() > 1 => {
                slots.remove(place);
            }
            _ => {
                self.index.remove(&hash);
            }
        }
        let entry = self.slots.get_mut(slot)?.take()?;
        self.len -= 1;
        self.order = OnceLock::new();
        if self.slots.len() > 2 * self.len + MAX_SMALL_LEN {
            self.drop_removed();
        }
        Some(entry.value)
    }

    fn drop_removed(&mut self) {
        let mut next = 0;
        let moved: Vec<usize> = self
            .slots
            .iter()
            .map(|entry| {
                let slot = next;
                next += usize::from(entry.is_some());
                slot
            })
            .collect();
        self.slots.retain(Option::is_some);
        for slot in self.index.values_mut().flat_map(Slots::as_mut_slice) {
            *slot = moved.get(*slot).copied().unwrap_or(*slot);
        }
    }
}

pub struct Iter<'a, K, V>(IterState<'a, K, V>);

enum IterState<'a, K, V> {
    Small(std::slice::Iter<'a, Entry<K, V>>),
    Large {
        slots: &'a [Option<Entry<K, V>>],
        order: std::slice::Iter<'a, usize>,
    },
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        let entry = match &mut self.0 {
            IterState::Small(entries) => entries.next()?,
            IterState::Large { slots, order } => slots.get(*order.next()?)?.as_ref()?,
        };
        Some((&entry.key, &entry.value))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.0 {
            IterState::Small(entries) => entries.size_hint(),
            IterState::Large { order, .. } => order.size_hint(),
        }
    }
}

impl<'a, K, V> IntoIterator for &'a JavaHashMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K: JavaHash + Eq, V> FromIterator<(K, V)> for JavaHashMap<K, V> {
    /// Puts the entries one by one into a new map.
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut map = Self::new();
        for (key, value) in entries {
            map.insert(key, value);
        }
        map
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for JavaHashMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self).finish()
    }
}
