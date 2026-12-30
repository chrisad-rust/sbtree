use super::sequence::{Sequence, SequenceBound};
use std::{fmt::Debug, mem::MaybeUninit, ops::Div};

const BLOCK_SIZE: usize = 6;

pub struct SequenceBlock<T: Ord> {
    values: Box<[MaybeUninit<T>]>,
    len: usize,
}

impl<T: Ord> SequenceBlock<T> {
    pub fn new() -> Self {
        Self {
            values: Box::new_uninit_slice(BLOCK_SIZE),
            len: 0,
        }
    }

    pub fn is_full(&self) -> bool {
        self.len == BLOCK_SIZE
    }

    pub fn iter(&self) -> SequenceBlockIter<'_, T> {
        SequenceBlockIter {
            values: self.values[0..self.len].iter(),
        }
    }

    pub fn iter_mut(&mut self) -> SequenceBlockIterMut<'_, T> {
        SequenceBlockIterMut {
            values: self.values[0..self.len].iter_mut(),
        }
    }

    pub fn to_vec(&self) -> Vec<&'_ T> {
        self.iter().collect()
    }

    /// Moves the upper half of this block into a new block, leaving the lower half behind.
    ///
    /// Both halves stay sorted and non-full, which is what lets an insert targeting a full
    /// block proceed: the value belongs in exactly one of the two halves.
    pub fn split_off_upper(&mut self) -> Self {
        let half_size = self.len.div(2usize);
        let mut upper = Self::new();

        for i in half_size..self.len {
            std::mem::swap(&mut self.values[i], &mut upper.values[upper.len]);
            upper.len += 1;
        }
        self.len = half_size;

        upper
    }

    fn search_by<CompareFn>(&self, cmp: CompareFn) -> Result<usize, usize>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        self.values[0..self.len].binary_search_by(|item| cmp(unsafe { item.assume_init_ref() }))
    }

    /// The caller must not change the order of the value.
    pub fn get_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<&mut T>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let index = self.search_by(cmp).ok()?;
        Some(unsafe { self.values[index].assume_init_mut() })
    }

    #[inline(always)]
    fn last_index(&self) -> usize {
        self.len - 1
    }
}
impl<T: Ord> Sequence<T> for SequenceBlock<T> {
    type KeyType = T;

    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.len == 0
    }
    fn lower_bound(&self) -> Option<&'_ T> {
        if self.is_empty() {
            return None;
        }
        unsafe { Some(self.values[0].assume_init_ref()) }
    }
    fn upper_bound(&self) -> Option<&'_ T> {
        if self.is_empty() {
            return None;
        }
        unsafe { Some(self.values[self.last_index()].assume_init_ref()) }
    }
    fn insert(&mut self, value: T) -> Option<T> {
        if self.is_full() {
            return Some(value);
        }
        let _ = self.values[self.len].write(value);
        let mut start_swap = self.is_empty();

        for i in 0..self.len {
            if !start_swap {
                let cmp = unsafe {
                    self.values[i]
                        .assume_init_ref()
                        .cmp(self.values[self.len].assume_init_ref())
                };
                match cmp {
                    std::cmp::Ordering::Less => continue,
                    std::cmp::Ordering::Equal => {
                        return Some(unsafe {
                            std::mem::replace(&mut self.values[self.len], MaybeUninit::uninit())
                                .assume_init()
                        });
                    }
                    std::cmp::Ordering::Greater => {
                        self.values.swap(i, self.len);
                        start_swap = true;
                    }
                };
            } else {
                self.values.swap(i, self.len);
            }
        }
        self.len += 1;
        None
    }
    fn remove_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let index = self.search_by(cmp).ok()?;

        self.values[index..self.len].rotate_left(1);
        self.pop_upper_bound()
    }
    fn pop_lower_bound(&mut self) -> Option<T> {
        if self.is_empty() {
            return None;
        }
        let last = self.last_index();

        for i in 0..last {
            self.values.swap(i, i + 1);
        }
        let hold_value = unsafe {
            std::mem::replace(&mut self.values[last], MaybeUninit::uninit()).assume_init()
        };
        self.len = last;
        Some(hold_value)
    }
    fn pop_upper_bound(&mut self) -> Option<T> {
        if self.is_empty() {
            return None;
        }
        let last = self.last_index();
        let hold_value = unsafe {
            std::mem::replace(&mut self.values[last], MaybeUninit::uninit()).assume_init()
        };
        self.len = last;
        Some(hold_value)
    }
    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> SequenceBound<&T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        if self.is_empty() {
            return SequenceBound::None;
        }
        let stored = |index: usize| unsafe { self.values[index].assume_init_ref() };

        // Without a match, `index` is the position of the first greater value.
        match self.search_by(cmp) {
            Ok(index) => SequenceBound::Equal(stored(index)),
            Err(0) => SequenceBound::LowerHead(stored(0)),
            Err(index) if index == self.len => SequenceBound::UpperTail(stored(self.last_index())),
            Err(index) => SequenceBound::Lower(stored(index)),
        }
    }
    fn clear(&mut self) {
        // Drops the rest if the drop of a value panics.
        struct Guard<'a, T: Ord>(&'a mut SequenceBlock<T>);
        impl<T: Ord> Drop for Guard<'_, T> {
            fn drop(&mut self) {
                while self.0.pop_upper_bound().is_some() {}
            }
        }
        let guard = Guard(self);
        while guard.0.pop_upper_bound().is_some() {}
    }
}
impl<T: Ord> Drop for SequenceBlock<T> {
    fn drop(&mut self) {
        self.clear();
    }
}
impl<T: Debug + Ord> Debug for SequenceBlock<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_vec())
    }
}
impl<T: Ord> Eq for SequenceBlock<T> {}
impl<T: Ord> PartialEq for SequenceBlock<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}
impl<T: Ord> Ord for SequenceBlock<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.iter().cmp(other.iter())
    }
}
impl<T: Ord> PartialOrd for SequenceBlock<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Ord> From<[T; BLOCK_SIZE]> for SequenceBlock<T> {
    fn from(value: [T; BLOCK_SIZE]) -> Self {
        value.into_iter().collect()
    }
}
impl<T: Ord> From<Vec<T>> for SequenceBlock<T> {
    fn from(value: Vec<T>) -> Self {
        value.into_iter().collect()
    }
}
impl<T: Ord> IntoIterator for SequenceBlock<T> {
    type Item = T;
    type IntoIter = SequenceBlockIntoIter<T>;

    fn into_iter(mut self) -> Self::IntoIter {
        SequenceBlockIntoIter {
            values: std::mem::replace(&mut self.values, Box::new_uninit_slice(0)),
            len: std::mem::replace(&mut self.len, 0),
            index: 0,
        }
    }
}
impl<T: Ord> FromIterator<T> for SequenceBlock<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut block = Self::new();

        iter.into_iter().for_each(|item| _ = block.insert(item));
        block
    }
}

pub struct SequenceBlockIter<'a, T> {
    values: std::slice::Iter<'a, MaybeUninit<T>>,
}
impl<'a, T> Iterator for SequenceBlockIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        self.values
            .next()
            .map(|item| unsafe { item.assume_init_ref() })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.values.size_hint()
    }
}
impl<'a, T> DoubleEndedIterator for SequenceBlockIter<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.values
            .next_back()
            .map(|item| unsafe { item.assume_init_ref() })
    }
}

pub struct SequenceBlockIterMut<'a, T> {
    values: std::slice::IterMut<'a, MaybeUninit<T>>,
}
impl<'a, T> Iterator for SequenceBlockIterMut<'a, T> {
    type Item = &'a mut T;

    fn next(&mut self) -> Option<Self::Item> {
        self.values
            .next()
            .map(|item| unsafe { item.assume_init_mut() })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.values.size_hint()
    }
}
impl<'a, T> DoubleEndedIterator for SequenceBlockIterMut<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.values
            .next_back()
            .map(|item| unsafe { item.assume_init_mut() })
    }
}

pub struct SequenceBlockIntoIter<T> {
    values: Box<[MaybeUninit<T>]>,
    index: usize,
    len: usize,
}
impl<T> Iterator for SequenceBlockIntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index < self.len {
            let value = std::mem::replace(&mut self.values[self.index], MaybeUninit::uninit());
            self.index += 1;
            return Some(unsafe { value.assume_init() });
        }
        None
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let bound = self.len.saturating_sub(self.index);
        (bound, Some(bound))
    }
}

impl<T> Drop for SequenceBlockIntoIter<T> {
    fn drop(&mut self) {
        while self.next().is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    mod insert {
        use super::*;

        #[test]
        fn test_full_insert() {
            let mut block: SequenceBlock<i32> = [0, 50, -50, 100, -100, 3].into_iter().collect();

            assert_eq!(block.len, BLOCK_SIZE);
            assert!(!block.is_empty());
            assert!(block.is_full());
            assert_eq!(block.lower_bound().cloned(), Some(-100));
            assert_eq!(block.upper_bound().cloned(), Some(100));
            assert_eq!(block.insert(500), Some(500));
            assert_eq!(
                block.into_iter().collect::<Vec<i32>>(),
                vec![-100, -50, 0, 3, 50, 100]
            );
        }

        #[test]
        fn test_dublicate_insert() {
            let mut block: SequenceBlock<i32> = [3].into_iter().collect();

            assert_eq!(block.len, 1);
            assert!(!block.is_empty());
            assert!(!block.is_full());
            assert_eq!(block.lower_bound().cloned(), Some(3));
            assert_eq!(block.upper_bound().cloned(), Some(3));
            assert_eq!(block.insert(3), Some(3));
            assert_eq!(block.into_iter().collect::<Vec<i32>>(), vec![3]);
        }
    }

    mod remove {
        use super::*;

        #[test]
        fn test_remove_mid() {
            let mut block: SequenceBlock<i32> = [0, 50, -50, 100, -100, 3].into_iter().collect();

            assert_eq!(block.remove(&3), Some(3));
            assert_eq!(block.len, BLOCK_SIZE - 1);
            assert!(!block.is_full());
            assert!(!block.is_empty());
            assert_eq!(
                block.into_iter().collect::<Vec<i32>>(),
                vec![-100, -50, 0, 50, 100]
            );
        }

        #[test]
        fn test_pop_lower_bound() {
            let mut block: SequenceBlock<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(block.pop_lower_bound(), Some(-50));
            assert_eq!(block.pop_lower_bound(), Some(0));
            assert_eq!(block.pop_lower_bound(), Some(50));
            assert!(block.is_empty());
            assert!(!block.is_full());
            assert_eq!(block.into_iter().collect::<Vec<i32>>(), vec![]);
        }

        #[test]
        fn test_pop_upper_bound() {
            let mut block: SequenceBlock<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(block.pop_upper_bound(), Some(50));
            assert_eq!(block.pop_upper_bound(), Some(0));
            assert_eq!(block.pop_upper_bound(), Some(-50));
            assert!(block.is_empty());
            assert!(!block.is_full());
            assert_eq!(block.into_iter().collect::<Vec<i32>>(), vec![]);
        }
    }

    mod lookup {
        use super::*;

        #[test]
        fn test_find_bound() {
            let empty_block = SequenceBlock::<i32>::new();

            assert_eq!(empty_block.find_bound(&0), SequenceBound::None);

            let block: SequenceBlock<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(block.find_bound(&0), SequenceBound::Equal(&0));
            assert_eq!(block.find_bound(&-100), SequenceBound::LowerHead(&-50));
            assert_eq!(block.find_bound(&100), SequenceBound::UpperTail(&50));
            assert_eq!(block.find_bound(&-10), SequenceBound::Lower(&0));
            assert_eq!(block.find_bound(&10), SequenceBound::Lower(&50));
        }

        #[test]
        fn test_equals() {
            assert_ne!(
                SequenceBlock::<i32>::from(vec![1, 2, 3]),
                SequenceBlock::<i32>::from(vec![1, 3]),
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![7, 6, 9]),
                SequenceBlock::<i32>::from(vec![9, 7, 6]),
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![1, 2, 3]).cmp(&SequenceBlock::<i32>::from(vec![])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![1, 3])
                    .cmp(&SequenceBlock::<i32>::from(vec![1, 2, 3])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![5, 15])
                    .cmp(&SequenceBlock::<i32>::from(vec![0, 10])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![5, 15])
                    .cmp(&SequenceBlock::<i32>::from(vec![10, 20])),
                std::cmp::Ordering::Less
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![3, 6, 9])
                    .cmp(&SequenceBlock::<i32>::from(vec![9, 3, 6])),
                std::cmp::Ordering::Equal
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![10, 15, 20])
                    .cmp(&SequenceBlock::<i32>::from(vec![-5, 0, 5])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SequenceBlock::<i32>::from(vec![10, 15, 20])
                    .cmp(&SequenceBlock::<i32>::from(vec![21, 25, 30])),
                std::cmp::Ordering::Less
            );
        }
    }

    mod split {
        use super::*;

        #[test]
        fn test_split_off_upper_divides_a_full_block() {
            let mut lower = SequenceBlock::from(vec![14, 20, 25, 28, 29, 30]);
            let upper = lower.split_off_upper();

            assert_eq!(lower.to_vec(), vec![&14, &20, &25]);
            assert_eq!(upper.to_vec(), vec![&28, &29, &30]);
            assert!(!lower.is_full());
            assert!(!upper.is_full());
        }

        #[test]
        fn test_split_off_upper_keeps_the_extra_element_low_when_odd() {
            let mut lower = SequenceBlock::from(vec![1, 2, 3, 4, 5]);
            let upper = lower.split_off_upper();

            assert_eq!(lower.to_vec(), vec![&1, &2]);
            assert_eq!(upper.to_vec(), vec![&3, &4, &5]);
        }

        #[test]
        fn test_split_off_upper_moves_values_without_dropping_them() {
            let mut lower = SequenceBlock::from(vec![
                String::from("a"),
                String::from("b"),
                String::from("c"),
                String::from("d"),
            ]);
            let upper = lower.split_off_upper();

            assert_eq!(lower.to_vec(), vec!["a", "b"]);
            assert_eq!(upper.to_vec(), vec!["c", "d"]);
        }
    }

    mod drop {
        use super::*;
        use std::{
            cell::Cell,
            panic::{AssertUnwindSafe, catch_unwind},
            sync::atomic::{AtomicUsize, Ordering as AtomicOrdering},
        };

        static DROPS: AtomicUsize = AtomicUsize::new(0);

        #[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
        struct Tracked(i32);

        impl Drop for Tracked {
            fn drop(&mut self) {
                DROPS.fetch_add(1, AtomicOrdering::SeqCst);
            }
        }

        #[test]
        fn test_into_iter_drops_each_value_exactly_once() {
            DROPS.store(0, AtomicOrdering::SeqCst);

            let collected: Vec<Tracked> =
                SequenceBlock::from(vec![Tracked(1), Tracked(2), Tracked(3)])
                    .into_iter()
                    .collect();

            assert_eq!(collected.len(), 3);
            assert_eq!(
                DROPS.load(AtomicOrdering::SeqCst),
                0,
                "values were dropped while still owned by the iterator"
            );

            drop(collected);
            assert_eq!(DROPS.load(AtomicOrdering::SeqCst), 3);
        }

        #[test]
        fn test_into_iter_drops_the_rest_when_stopped_early() {
            // Every value holds a clone of `alive`, so its count shows how many values still exist.
            let alive = std::rc::Rc::new(());
            let values: Vec<_> = (0..5).map(|i| (i, alive.clone())).collect();
            let mut iter = SequenceBlock::from(values).into_iter();

            assert_eq!(iter.next().map(|item| item.0), Some(0));
            assert_eq!(std::rc::Rc::strong_count(&alive), 5);

            drop(iter);
            assert_eq!(std::rc::Rc::strong_count(&alive), 1);
        }

        #[test]
        fn test_clear_drops_the_rest_after_a_panicking_drop() {
            thread_local!(static DROPS: Cell<u32> = const { Cell::new(0) });

            #[derive(PartialEq, Eq, PartialOrd, Ord)]
            struct Bomb(u32);
            impl Drop for Bomb {
                fn drop(&mut self) {
                    DROPS.set(DROPS.get() + 1);
                    if self.0 == 3 {
                        panic!("drop of 3 failed");
                    }
                }
            }
            let mut seq = SequenceBlock::new();

            for value in 0..6 {
                assert!(seq.insert(Bomb(value)).is_none());
            }
            assert!(catch_unwind(AssertUnwindSafe(|| seq.clear())).is_err());
            assert_eq!((DROPS.get(), seq.len(), seq.is_empty()), (6, 0, true));

            assert!(seq.insert(Bomb(1)).is_none());
            assert_eq!(seq.len(), 1);
        }
    }
}
