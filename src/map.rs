use crate::sbtree::{
    AsSequence, AsSequenceMut, SBtree, SBtreeBound, SBtreeIntoIterator, SBtreeIter, SBtreeIterMut,
    Sequence, SequenceAlignment, SequenceBound, SequenceBoundMut,
};
use std::{
    borrow::Borrow,
    cmp::Ordering,
    fmt::Debug,
    hash::{Hash, Hasher},
    iter::FusedIterator,
    ops::Index,
};

/// One entry of the map. Ordered and compared by the key only, because this is how the tree has to
/// sort it, so entries with the same key but different values are equal.
///
/// The map never hands out a `&mut MapEntry`, it would allow to change the key.
#[derive(Debug, Clone)]
pub struct MapEntry<K, V> {
    key: K,
    value: V,
}
impl<K, V> MapEntry<K, V> {
    pub fn new(key: K, value: V) -> Self {
        Self { key, value }
    }
    pub fn key(&self) -> &K {
        &self.key
    }
    pub fn value(&self) -> &V {
        &self.value
    }
    fn as_pair(&self) -> (&K, &V) {
        (&self.key, &self.value)
    }
    fn as_pair_mut(&mut self) -> (&K, &mut V) {
        (&self.key, &mut self.value)
    }
    pub fn into_pair(self) -> (K, V) {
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

/// The entries of the map as a sequence, which is searched by the key.
///
/// It is compared by the keys only, compare the maps to include the values.
pub struct Seq<K: Ord, V> {
    tree: SBtree<MapEntry<K, V>>,
}
impl<K: Ord, V> Eq for Seq<K, V> {}
impl<K: Ord, V> PartialEq for Seq<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.tree == other.tree
    }
}
impl<K: Ord, V> Sequence<MapEntry<K, V>> for Seq<K, V> {
    type KeyType = K;
    type BoundType<'a>
        = SeqBound<<SBtree<MapEntry<K, V>> as Sequence<MapEntry<K, V>>>::BoundType<'a>>
    where
        Self: 'a;
    type BoundMutType<'a>
        = SeqBound<<SBtree<MapEntry<K, V>> as Sequence<MapEntry<K, V>>>::BoundMutType<'a>>
    where
        Self: 'a;

    fn len(&self) -> usize {
        self.tree.len()
    }
    fn is_empty(&self) -> bool {
        self.tree.is_empty()
    }
    fn lower_bound(&self) -> Self::BoundType<'_> {
        SeqBound(self.tree.lower_bound())
    }
    fn lower_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        SeqBound(self.tree.lower_bound_mut())
    }
    fn upper_bound(&self) -> Self::BoundType<'_> {
        SeqBound(self.tree.upper_bound())
    }
    fn upper_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        SeqBound(self.tree.upper_bound_mut())
    }
    /// Unlike `SBtreeMap::insert`, this keeps the stored value if the key already exists.
    fn insert(&mut self, value: MapEntry<K, V>) -> Result<Self::BoundMutType<'_>, MapEntry<K, V>> {
        self.tree.insert(value).map(SeqBound)
    }
    fn remove_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<MapEntry<K, V>>
    where
        CompareFn: Fn(&K) -> Ordering,
    {
        self.tree.remove_by(|item| cmp(&item.key))
    }
    fn pop_lower_bound(&mut self) -> Option<MapEntry<K, V>> {
        self.tree.pop_lower_bound()
    }
    fn pop_upper_bound(&mut self) -> Option<MapEntry<K, V>> {
        self.tree.pop_upper_bound()
    }
    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> Self::BoundType<'_>
    where
        CompareFn: Fn(&K) -> Ordering,
    {
        SeqBound(self.tree.find_bound_by(|item| cmp(&item.key)))
    }
    fn find_bound_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Self::BoundMutType<'_>
    where
        CompareFn: Fn(&K) -> Ordering,
    {
        SeqBound(self.tree.find_bound_mut_by(|item| cmp(&item.key)))
    }
    fn clear(&mut self) {
        self.tree.clear();
    }
}
impl<K: Ord, V> IntoIterator for Seq<K, V> {
    type Item = MapEntry<K, V>;
    type IntoIter = SBtreeIntoIterator<MapEntry<K, V>>;

    fn into_iter(self) -> Self::IntoIter {
        self.tree.into_iter()
    }
}

/// A bound of the tree as a bound of the map's sequence.
#[derive(Debug, PartialEq, Eq)]
pub struct SeqBound<Bound>(Bound);

impl<'a, K: Ord, V> SeqBound<SBtreeBound<'a, MapEntry<K, V>, &'a mut SBtree<MapEntry<K, V>>>> {
    /// Returns `None` if the bound is not `Equal`, so a missing key never changes its neighbour.
    pub fn value_mut(&mut self) -> Option<&mut V> {
        if !self.align().is_equals() {
            return None;
        }
        self.0.as_mut().map(|item| &mut item.value)
    }
}
impl<K: Ord, V, Bound: SequenceBound<MapEntry<K, V>>> SequenceBound<MapEntry<K, V>>
    for SeqBound<Bound>
{
    type SeqType = Seq<K, V>;

    fn align(&self) -> SequenceAlignment {
        self.0.align()
    }
    fn as_ref(&self) -> Option<&MapEntry<K, V>> {
        self.0.as_ref()
    }
    fn next(self) -> Self {
        Self(self.0.next())
    }
    fn prev(self) -> Self {
        Self(self.0.prev())
    }
}
impl<K: Ord, V, Bound: SequenceBoundMut<MapEntry<K, V>>> SequenceBoundMut<MapEntry<K, V>>
    for SeqBound<Bound>
{
    fn insert(&mut self, value: MapEntry<K, V>) -> Option<MapEntry<K, V>> {
        self.0.insert(value)
    }
    fn pop(&mut self) -> Option<MapEntry<K, V>> {
        self.0.pop()
    }
}

/// A sorted map with the same functions as `std::collections::BTreeMap`.
pub struct SBtreeMap<K: Ord, V> {
    inner: Seq<K, V>,
}

impl<K: Ord, V> SBtreeMap<K, V> {
    pub fn new() -> Self {
        Self {
            inner: Seq {
                tree: SBtree::new(),
            },
        }
    }
    pub fn len(&self) -> usize {
        self.inner.tree.len()
    }
    pub fn is_empty(&self) -> bool {
        self.inner.tree.is_empty()
    }
    pub fn clear(&mut self) {
        self.inner.tree.clear();
    }
    /// Replaces the value if the key already exists and returns the old one.
    /// The stored key is kept.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let entry = self.inner.tree.insert(MapEntry { key, value }).err()?;
        let stored = self.inner.tree.get_mut_by(|item| item.cmp(&entry))?;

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
            .tree
            .get_mut_by(|item| item.key.borrow().cmp(key))
            .map(|item| &mut item.value)
    }
    pub fn get_key_value<Q>(&self, key: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        let bound = self
            .inner
            .tree
            .find_bound_by(|item| item.key.borrow().cmp(key));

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
            .tree
            .remove_by(|item| item.key.borrow().cmp(key))
            .map(MapEntry::into_pair)
    }
    pub fn first_key_value(&self) -> Option<(&K, &V)> {
        self.inner
            .tree
            .lower_bound()
            .to_ref()
            .map(MapEntry::as_pair)
    }
    pub fn last_key_value(&self) -> Option<(&K, &V)> {
        self.inner
            .tree
            .upper_bound()
            .to_ref()
            .map(MapEntry::as_pair)
    }
    pub fn pop_first(&mut self) -> Option<(K, V)> {
        self.inner.tree.pop_lower_bound().map(MapEntry::into_pair)
    }
    pub fn pop_last(&mut self) -> Option<(K, V)> {
        self.inner.tree.pop_upper_bound().map(MapEntry::into_pair)
    }
    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter {
            inner: self.inner.tree.iter(),
        }
    }
    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        IterMut {
            inner: self.inner.tree.iter_mut(),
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
impl<K: Ord, V> AsSequence<MapEntry<K, V>> for SBtreeMap<K, V> {
    type SeqType = Seq<K, V>;

    fn as_seq(&self) -> &'_ Self::SeqType {
        &self.inner
    }
}
impl<K: Ord, V> AsSequenceMut<MapEntry<K, V>> for SBtreeMap<K, V> {
    fn as_seq_mut(&mut self) -> &'_ mut Self::SeqType {
        &mut self.inner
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
            inner: self.inner.tree.into_iter(),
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
