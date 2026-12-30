use crate::{
    AsSequenceMut,
    sbtree::{AsSequence, SBtree, Sequence, SequenceBound},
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
        self.inner.insert(value).is_none()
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
        match self.inner.find_bound_by(|item| item.borrow().cmp(value)) {
            SequenceBound::Equal(found) => Some(found),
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
        self.inner.lower_bound()
    }
    pub fn last(&self) -> Option<&T> {
        self.inner.upper_bound()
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

#[cfg(test)]
mod tests {
    use super::*;
    use fastrand::Rng;
    use std::collections::BTreeSet;

    fn key(value: u32) -> String {
        format!("{value:04}")
    }

    mod api {
        use super::*;

        #[test]
        fn test_insert_keeps_the_stored_value() {
            // Equal by the first field only, so the second one shows which value was kept.
            #[derive(Debug, Clone, Copy)]
            struct Pair(i32, i32);
            impl PartialEq for Pair {
                fn eq(&self, other: &Self) -> bool {
                    self.0 == other.0
                }
            }
            impl Eq for Pair {}
            impl PartialOrd for Pair {
                fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                    Some(self.cmp(other))
                }
            }
            impl Ord for Pair {
                fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                    self.0.cmp(&other.0)
                }
            }
            let mut set = SBtreeSet::new();

            assert!(set.insert(Pair(1, 10)));
            assert!(!set.insert(Pair(1, 20)));
            assert_eq!(set.get(&Pair(1, 0)).map(|item| item.1), Some(10));
            assert_eq!(set.len(), 1);
        }

        #[test]
        fn test_strings_are_found_by_str() {
            let mut set = SBtreeSet::from(["b".to_string(), "a".to_string()]);

            assert!(set.contains("a"));
            assert_eq!(set.get("b"), Some(&"b".to_string()));
            assert_eq!(set.take("a"), Some("a".to_string()));
            assert!(!set.remove("a"));
            assert!(set.remove("b"));
            assert!(set.is_empty());
        }

        #[test]
        fn test_traits_match_btreeset() {
            use std::hash::DefaultHasher;

            fn hash<T: Hash>(value: &T) -> u64 {
                let mut hasher = DefaultHasher::new();
                value.hash(&mut hasher);
                hasher.finish()
            }
            let mut ascending: SBtreeSet<i32> = (0..50).collect();
            let descending: SBtreeSet<i32> = (0..50).rev().collect();
            let model: BTreeSet<i32> = (0..50).collect();

            assert_eq!(ascending, descending);
            assert_eq!(hash(&ascending), hash(&descending));
            assert_eq!(format!("{ascending:?}"), format!("{model:?}"));
            assert_eq!(ascending.clone(), ascending);

            ascending.extend(&[50, 51]);
            assert_eq!(ascending.len(), 52);
            assert!(ascending > descending);

            ascending.clear();
            assert_eq!(ascending, SBtreeSet::default());
            assert_eq!(ascending.iter().next(), None);
        }

        #[test]
        fn test_sequence_trait_works_on_the_set() {
            fn fill<S: Sequence<i32, KeyType = i32>>(seq: &mut S) {
                assert_eq!(seq.insert(2), None);
                assert_eq!(seq.insert(2), Some(2));
                assert_eq!(seq.insert(4), None);
                assert_eq!(seq.find_bound(&3), SequenceBound::Lower(&4));
                assert_eq!(
                    seq.find_bound_by(|item| item.cmp(&2)),
                    SequenceBound::Equal(&2)
                );
                assert_eq!(seq.remove(&3), None);
                assert_eq!(seq.remove_by(|item| item.cmp(&2)), Some(2));
            }
            let mut set = SBtreeSet::new();

            fill(set.as_seq_mut());
            assert_eq!(set, SBtreeSet::from([4]));
        }

        #[test]
        fn test_set_and_iterators_work_across_threads() {
            let set: SBtreeSet<String> = (0..50).map(key).collect();

            std::thread::scope(|scope| {
                scope.spawn(|| assert_eq!(set.iter().count(), 50));
                scope.spawn(|| assert!(set.contains("0007")));

                let iter = set.iter();
                scope.spawn(move || assert_eq!(iter.rev().count(), 50));
            });
            // Moves the values into the thread, which also frees them there.
            let mut iter = set.into_iter();
            assert_eq!(iter.next(), Some(key(0)));
            std::thread::spawn(move || assert_eq!(iter.next(), Some(key(1))))
                .join()
                .unwrap();
        }
    }

    mod iter {
        use super::*;

        #[test]
        fn test_both_ends_stop_when_they_meet() {
            let mut rng = Rng::with_seed(1);

            for len in (0..=60).step_by(if cfg!(miri) { 20 } else { 1 }) {
                let mut values: Vec<u32> = (0..len).collect();
                rng.shuffle(&mut values);

                let set: SBtreeSet<u32> = values.iter().copied().collect();
                let model: BTreeSet<u32> = values.into_iter().collect();
                let (mut iter, mut expected) = (set.iter(), model.iter());

                while expected.len() > 0 {
                    assert_eq!(iter.len(), expected.len());

                    if rng.bool() {
                        assert_eq!(iter.next(), expected.next());
                    } else {
                        assert_eq!(iter.next_back(), expected.next_back());
                    }
                }
                assert_eq!((iter.next(), iter.next_back()), (None, None));
            }
        }

        #[test]
        fn test_into_iter_knows_its_length() {
            let mut iter = (0..50).map(key).collect::<SBtreeSet<String>>().into_iter();

            for i in 0..50 {
                assert_eq!(iter.len(), 50 - i as usize);
                assert_eq!(iter.next(), Some(key(i)));
            }
            assert_eq!((iter.len(), iter.next()), (0, None));
        }
    }

    mod model {
        use super::*;

        #[test]
        fn test_random_ops_with_strings_match_btreeset() {
            let (seeds, steps) = if cfg!(miri) {
                (0..1, 150)
            } else {
                (0..40, 1500)
            };
            for seed in seeds {
                let mut rng = Rng::with_seed(seed);
                let mut set = SBtreeSet::new();
                let mut model = BTreeSet::new();

                for step in 0..steps {
                    let value = key(rng.u32(0..400));
                    let search = value.as_str();

                    match rng.u32(0..100) {
                        0..55 => assert_eq!(set.insert(value.clone()), model.insert(value)),
                        55..70 => assert_eq!(set.remove(search), model.remove(search)),
                        70..85 => assert_eq!(set.take(search), model.take(search)),
                        85..90 => assert_eq!(set.get(search), model.get(search)),
                        90..95 => assert_eq!(set.pop_first(), model.pop_first()),
                        _ => assert_eq!(set.pop_last(), model.pop_last()),
                    }
                    assert_eq!(set.len(), model.len(), "seed {seed}, step {step}");
                    assert_eq!((set.first(), set.last()), (model.first(), model.last()));

                    if step % 50 == 0 {
                        assert!(set.iter().eq(model.iter()), "seed {seed}, step {step}");
                    }
                }
                assert!(set.into_iter().eq(model), "seed {seed}");
            }
        }
    }
}
