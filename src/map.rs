use crate::sbtree::{
    SBtree, SBtreeIntoIterator, SBtreeIter, SBtreeIterMut, Sequence, SequenceAlignment,
    SequenceBound,
};
use std::{
    borrow::Borrow,
    cmp::Ordering,
    fmt::Debug,
    hash::{Hash, Hasher},
    iter::FusedIterator,
    ops::Index,
};

/// Ordered and compared by the key only, because this is how the tree has to sort it.
struct MapEntry<K, V> {
    key: K,
    value: V,
}
impl<K, V> MapEntry<K, V> {
    fn as_pair(&self) -> (&K, &V) {
        (&self.key, &self.value)
    }
    fn as_pair_mut(&mut self) -> (&K, &mut V) {
        (&self.key, &mut self.value)
    }
    fn into_pair(self) -> (K, V) {
        (self.key, self.value)
    }
}
impl<K: Ord, V> Eq for MapEntry<K, V> {}
impl<K: Ord, V> PartialEq for MapEntry<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl<K: Ord, V> Ord for MapEntry<K, V> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key.cmp(&other.key)
    }
}
impl<K: Ord, V> PartialOrd for MapEntry<K, V> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A sorted map with the same functions as `std::collections::BTreeMap`.
pub struct SBtreeMap<K: Ord, V> {
    inner: SBtree<MapEntry<K, V>>,
}

impl<K: Ord, V> SBtreeMap<K, V> {
    pub fn new() -> Self {
        Self {
            inner: SBtree::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.inner.len()
    }
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
    pub fn clear(&mut self) {
        self.inner.clear();
    }
    /// Replaces the value if the key already exists and returns the old one.
    /// The stored key is kept.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let entry = self.inner.insert(MapEntry { key, value }).err()?;
        let stored = self.inner.get_mut_by(|item| item.cmp(&entry))?;

        Some(std::mem::replace(&mut stored.value, entry.value))
    }
    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.get_key_value(key).is_some()
    }
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.get_key_value(key).map(|(_, value)| value)
    }
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.inner
            .get_mut_by(|item| item.key.borrow().cmp(key))
            .map(|item| &mut item.value)
    }
    pub fn get_key_value<Q>(&self, key: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        let bound = self.inner.find_bound_by(|item| item.key.borrow().cmp(key));

        match bound.align() {
            SequenceAlignment::Equal => bound.to_ref().map(MapEntry::as_pair),
            _ => None,
        }
    }
    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.remove_entry(key).map(|(_, value)| value)
    }
    /// Like `remove`, but also returns the stored key.
    pub fn remove_entry<Q>(&mut self, key: &Q) -> Option<(K, V)>
    where
        K: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.inner
            .remove_by(|item| item.key.borrow().cmp(key))
            .map(MapEntry::into_pair)
    }
    pub fn first_key_value(&self) -> Option<(&K, &V)> {
        self.inner.lower_bound().to_ref().map(MapEntry::as_pair)
    }
    pub fn last_key_value(&self) -> Option<(&K, &V)> {
        self.inner.upper_bound().to_ref().map(MapEntry::as_pair)
    }
    pub fn pop_first(&mut self) -> Option<(K, V)> {
        self.inner.pop_lower_bound().map(MapEntry::into_pair)
    }
    pub fn pop_last(&mut self) -> Option<(K, V)> {
        self.inner.pop_upper_bound().map(MapEntry::into_pair)
    }
    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter {
            inner: self.inner.iter(),
        }
    }
    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        IterMut {
            inner: self.inner.iter_mut(),
        }
    }
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + ExactSizeIterator + FusedIterator {
        self.iter().map(|(key, _)| key)
    }
    pub fn values(
        &self,
    ) -> impl DoubleEndedIterator<Item = &V> + ExactSizeIterator + FusedIterator {
        self.iter().map(|(_, value)| value)
    }
    pub fn values_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = &mut V> + ExactSizeIterator + FusedIterator {
        self.iter_mut().map(|(_, value)| value)
    }
}
impl<K: Ord, V> Default for SBtreeMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}
impl<K: Ord + Clone, V: Clone> Clone for SBtreeMap<K, V> {
    fn clone(&self) -> Self {
        self.iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}
impl<K: Ord + Debug, V: Debug> Debug for SBtreeMap<K, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}
impl<K: Ord, V: Eq> Eq for SBtreeMap<K, V> {}
impl<K: Ord, V: PartialEq> PartialEq for SBtreeMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}
impl<K: Ord, V: Ord> Ord for SBtreeMap<K, V> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.iter().cmp(other.iter())
    }
}
impl<K: Ord, V: PartialOrd> PartialOrd for SBtreeMap<K, V> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.iter().partial_cmp(other.iter())
    }
}
impl<K: Ord + Hash, V: Hash> Hash for SBtreeMap<K, V> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_usize(self.len());
        self.iter().for_each(|item| item.hash(state));
    }
}
impl<K, Q, V> Index<&Q> for SBtreeMap<K, V>
where
    K: Borrow<Q> + Ord,
    Q: Ord + ?Sized,
{
    type Output = V;

    /// Panics if the key does not exist.
    fn index(&self, key: &Q) -> &Self::Output {
        self.get(key).expect("no entry found for key")
    }
}
impl<K: Ord, V> Extend<(K, V)> for SBtreeMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        iter.into_iter()
            .for_each(|(key, value)| _ = self.insert(key, value));
    }
}
impl<'a, K: Ord + Copy, V: Copy> Extend<(&'a K, &'a V)> for SBtreeMap<K, V> {
    fn extend<I: IntoIterator<Item = (&'a K, &'a V)>>(&mut self, iter: I) {
        self.extend(iter.into_iter().map(|(key, value)| (*key, *value)));
    }
}
impl<K: Ord, V> FromIterator<(K, V)> for SBtreeMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut map = Self::new();
        map.extend(iter);
        map
    }
}
impl<K: Ord, V, const N: usize> From<[(K, V); N]> for SBtreeMap<K, V> {
    fn from(value: [(K, V); N]) -> Self {
        value.into_iter().collect()
    }
}
impl<K: Ord, V> IntoIterator for SBtreeMap<K, V> {
    type Item = (K, V);
    type IntoIter = IntoIter<K, V>;

    fn into_iter(self) -> Self::IntoIter {
        IntoIter {
            inner: self.inner.into_iter(),
        }
    }
}
impl<'a, K: Ord, V> IntoIterator for &'a SBtreeMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a, K: Ord, V> IntoIterator for &'a mut SBtreeMap<K, V> {
    type Item = (&'a K, &'a mut V);
    type IntoIter = IterMut<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

pub struct Iter<'a, K: Ord, V> {
    inner: SBtreeIter<'a, MapEntry<K, V>>,
}
impl<'a, K: Ord, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(MapEntry::as_pair)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<K: Ord, V> DoubleEndedIterator for Iter<'_, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(MapEntry::as_pair)
    }
}
impl<K: Ord, V> ExactSizeIterator for Iter<'_, K, V> {}
impl<K: Ord, V> FusedIterator for Iter<'_, K, V> {}

pub struct IterMut<'a, K: Ord, V> {
    inner: SBtreeIterMut<'a, MapEntry<K, V>>,
}
impl<'a, K: Ord, V> Iterator for IterMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(MapEntry::as_pair_mut)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<K: Ord, V> DoubleEndedIterator for IterMut<'_, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(MapEntry::as_pair_mut)
    }
}
impl<K: Ord, V> ExactSizeIterator for IterMut<'_, K, V> {}
impl<K: Ord, V> FusedIterator for IterMut<'_, K, V> {}

pub struct IntoIter<K: Ord, V> {
    inner: SBtreeIntoIterator<MapEntry<K, V>>,
}
impl<K: Ord, V> Iterator for IntoIter<K, V> {
    type Item = (K, V);

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(MapEntry::into_pair)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<K: Ord, V> ExactSizeIterator for IntoIter<K, V> {}
impl<K: Ord, V> FusedIterator for IntoIter<K, V> {}
