use crate::{
    AsSequenceMut,
    sbtree::{AsSequence, SBtree, Sequence, SequenceAlignment, SequenceBound},
};
use std::{
    borrow::Borrow,
    fmt::Debug,
    hash::{Hash, Hasher},
};

pub use crate::sbtree::{SBtree as Seq, SBtreeIntoIterator as IntoIter, SBtreeIter as Iter};

/// A sorted set with the same functions as `std::collections::BTreeSet`.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub struct SBtreeSet<T: Ord> {
    inner: SBtree<T>,
}

impl<T: Ord> SBtreeSet<T> {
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
    /// Returns `false` and keeps the stored value if the set already contains an equal one.
    pub fn insert(&mut self, value: T) -> bool {
        self.inner.insert(value).is_ok()
    }
    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        T: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.get(value).is_some()
    }
    pub fn get<Q>(&self, value: &Q) -> Option<&T>
    where
        T: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        let bound = self.inner.find_bound_by(|item| item.borrow().cmp(value));

        match bound.align() {
            SequenceAlignment::Equal => bound.to_ref(),
            _ => None,
        }
    }
    /// Returns whether the value was in the set.
    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.take(value).is_some()
    }
    /// Like `remove`, but returns the removed value.
    pub fn take<Q>(&mut self, value: &Q) -> Option<T>
    where
        T: Borrow<Q> + Ord,
        Q: Ord + ?Sized,
    {
        self.inner.remove_by(|item| item.borrow().cmp(value))
    }
    pub fn first(&self) -> Option<&T> {
        self.inner.lower_bound().to_ref()
    }
    pub fn last(&self) -> Option<&T> {
        self.inner.upper_bound().to_ref()
    }
    pub fn pop_first(&mut self) -> Option<T> {
        self.inner.pop_lower_bound()
    }
    pub fn pop_last(&mut self) -> Option<T> {
        self.inner.pop_upper_bound()
    }
    pub fn iter(&self) -> Iter<'_, T> {
        self.inner.iter()
    }
}
impl<T: Ord> AsSequence<T> for SBtreeSet<T> {
    type SeqType = Seq<T>;

    fn as_seq(&self) -> &'_ Self::SeqType {
        &self.inner
    }
}
impl<T: Ord> AsSequenceMut<T> for SBtreeSet<T> {
    fn as_seq_mut(&mut self) -> &'_ mut Self::SeqType {
        &mut self.inner
    }
}
impl<T: Ord> Default for SBtreeSet<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: Ord + Clone> Clone for SBtreeSet<T> {
    fn clone(&self) -> Self {
        self.iter().cloned().collect()
    }
}
impl<T: Ord + Debug> Debug for SBtreeSet<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}
impl<T: Ord + Hash> Hash for SBtreeSet<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_usize(self.len());
        self.iter().for_each(|item| item.hash(state));
    }
}
impl<T: Ord> Extend<T> for SBtreeSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        iter.into_iter().for_each(|item| _ = self.insert(item));
    }
}
impl<'a, T: Ord + Copy> Extend<&'a T> for SBtreeSet<T> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) {
        self.extend(iter.into_iter().copied());
    }
}
impl<T: Ord> FromIterator<T> for SBtreeSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self {
            inner: iter.into_iter().collect(),
        }
    }
}
impl<T: Ord, const N: usize> From<[T; N]> for SBtreeSet<T> {
    fn from(value: [T; N]) -> Self {
        value.into_iter().collect()
    }
}
impl<T: Ord> IntoIterator for SBtreeSet<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}
impl<'a, T: Ord> IntoIterator for &'a SBtreeSet<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
