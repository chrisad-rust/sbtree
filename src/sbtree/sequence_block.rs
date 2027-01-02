use super::sequence::{Sequence, SequenceAlignment, SequenceBound, SequenceBoundMut};
use std::{fmt::Debug, marker::PhantomData, mem::MaybeUninit, ops::Div};

/// Size of the blocks in the list of the tree.
pub(super) const BLOCK_SIZE: usize = 32;

macro_rules! bound_impl {
    ($mode:ty) => {
        impl<'a, T: Ord, const SIZE: usize> SequenceBlockBound<'a, $mode> {
            pub(super) fn new(seq: $mode, index: Result<usize, usize>) -> Self {
                Self {
                    seq,
                    index,
                    _lifetime: PhantomData,
                }
            }
            pub(super) fn raw_index(&self) -> Result<usize, usize> {
                self.index.clone()
            }
            pub(super) fn value_index(&self) -> Option<usize> {
                if self.seq.is_empty() {
                    return None;
                }
                match self.index {
                    Ok(i) => Some(i),
                    Err(i) if i == self.seq.len() => Some(i - 1),
                    Err(i) => Some(i),
                }
            }
        }
        impl<'a, T: Ord, const SIZE: usize> SequenceBound<T> for SequenceBlockBound<'a, $mode> {
            type SeqType = SequenceBlock<T, SIZE>;

            fn align(&self) -> SequenceAlignment {
                if self.seq.is_empty() {
                    return SequenceAlignment::None;
                }
                match self.index {
                    Ok(_) => SequenceAlignment::Equal,
                    Err(0) => SequenceAlignment::LowerHead,
                    Err(i) if i == self.seq.len => SequenceAlignment::UpperTail,
                    Err(_) => SequenceAlignment::Lower,
                }
            }
            fn as_ref(&self) -> Option<&T> {
                let index = self.value_index()?;
                let value = unsafe { self.seq.values[index].assume_init_ref() };
                Some(value)
            }
            fn next(mut self) -> Self {
                self.index = match self.index {
                    Ok(i) if i + 1 < self.seq.len => Ok(i + 1),
                    Err(i) if i < self.seq.len => Ok(i),
                    _ => Err(self.seq.len),
                };
                self
            }
            fn prev(mut self) -> Self {
                self.index = match self.index {
                    Ok(0) | Err(0) => Err(0),
                    Ok(i) | Err(i) => Ok(i - 1),
                };
                self
            }
        }
    };
}

#[derive(Debug, PartialEq, Eq)]
pub struct SequenceBlockBound<'a, Seq> {
    seq: Seq,
    index: Result<usize, usize>,
    _lifetime: PhantomData<&'a Seq>,
}

bound_impl!(&'a SequenceBlock<T, SIZE>);
bound_impl!(&'a mut SequenceBlock<T, SIZE>);

impl<'a, T: Ord, const SIZE: usize> SequenceBlockBound<'a, &'a SequenceBlock<T, SIZE>> {
    /// Like `as_ref`, but the value can outlive the bound.
    pub(super) fn to_ref(&self) -> Option<&'a T> {
        let index = self.value_index()?;
        let value = unsafe { self.seq.values[index].assume_init_ref() };
        Some(value)
    }
}
impl<'a, T: Ord, const SIZE: usize> SequenceBlockBound<'a, &'a mut SequenceBlock<T, SIZE>> {
    pub(super) fn as_mut(&mut self) -> Option<&mut T> {
        let index = self.value_index()?;
        let value = unsafe { self.seq.values[index].assume_init_mut() };
        Some(value)
    }
}
impl<'a, T: Ord, const SIZE: usize> SequenceBoundMut<T>
    for SequenceBlockBound<'a, &'a mut SequenceBlock<T, SIZE>>
{
    fn insert(&mut self, value: T) -> Option<T> {
        if self.seq.is_full() {
            return Some(value);
        }
        if let Some(index) = self.value_index() {
            let new_index = match self.seq.align_at(index, &value) {
                SequenceAlignment::None => None,
                SequenceAlignment::Equal => return Some(value),
                SequenceAlignment::Lower | SequenceAlignment::LowerHead => Some(index),
                SequenceAlignment::Upper | SequenceAlignment::UpperTail => Some(index + 1),
            };
            if let Some(new_index) = new_index {
                self.seq.insert_at(new_index, value);
                self.index = Ok(new_index);
                return None;
            }
        }
        match self.seq.insert(value) {
            Ok(new_bound) => {
                self.index = new_bound.index;
                None
            }
            Err(value) => Some(value),
        }
    }
    fn pop(&mut self) -> Option<T> {
        if !self.align().is_equals() {
            return None;
        }
        let index = self.index.ok()?;

        self.seq.values[index..self.seq.len].rotate_left(1);
        self.index = match index {
            0 => Err(0),
            _ => Ok(index - 1),
        };
        self.seq.pop_upper_bound()
    }
}

pub struct SequenceBlock<T: Ord, const SIZE: usize = BLOCK_SIZE> {
    values: [MaybeUninit<T>; SIZE],
    len: usize,
}

impl<T: Ord, const SIZE: usize> SequenceBlock<T, SIZE> {
    pub fn new() -> Self {
        Self {
            values: [const { MaybeUninit::uninit() }; SIZE],
            len: 0,
        }
    }

    pub fn is_full(&self) -> bool {
        self.len == SIZE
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

    /// Tells where the block is compared to the searched value, `Equal` if it is in its range.
    #[inline]
    pub fn locate_by<CompareFn>(&self, cmp: CompareFn) -> std::cmp::Ordering
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        match (self.lower_bound().as_ref(), self.upper_bound().as_ref()) {
            (Some(first), _) if cmp(first) == std::cmp::Ordering::Greater => {
                std::cmp::Ordering::Greater
            }
            (_, Some(last)) if cmp(last) == std::cmp::Ordering::Less => std::cmp::Ordering::Less,
            _ => std::cmp::Ordering::Equal,
        }
    }

    /// The caller must not change the order of the value.
    pub fn get_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<&mut T>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let index = self.search_by(cmp).ok()?;
        Some(unsafe { self.values[index].assume_init_mut() })
    }

    pub(super) fn get(&self, index: usize) -> Option<&T> {
        self.values[0..self.len]
            .get(index)
            .map(|item| unsafe { item.assume_init_ref() })
    }

    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.values[0..self.len]
            .get_mut(index)
            .map(|item| unsafe { item.assume_init_mut() })
    }

    /// Tells whether the value belongs directly before (`Lower`) or after (`Upper`) the index.
    /// It is `LowerHead` or `UpperTail` at the ends of the block, and `None` if it is further away.
    pub(super) fn align_at(&self, index: usize, value: &T) -> SequenceAlignment {
        let Some(current) = self.get(index) else {
            return SequenceAlignment::None;
        };
        match value.cmp(current) {
            std::cmp::Ordering::Equal => SequenceAlignment::Equal,
            std::cmp::Ordering::Less if index == 0 => SequenceAlignment::LowerHead,
            std::cmp::Ordering::Less => match self.get(index - 1) {
                Some(prev) if value > prev => SequenceAlignment::Lower,
                _ => SequenceAlignment::None,
            },
            std::cmp::Ordering::Greater => match self.get(index + 1) {
                None => SequenceAlignment::UpperTail,
                Some(next) if value < next => SequenceAlignment::Upper,
                _ => SequenceAlignment::None,
            },
        }
    }

    /// The caller must ensure that the block is not full and the order stays the same.
    pub(super) fn insert_at(&mut self, index: usize, value: T) {
        self.values[self.len].write(value);
        self.len += 1;
        self.values[index..self.len].rotate_right(1);
    }

    #[inline(always)]
    fn last_index(&self) -> usize {
        self.len - 1
    }
}
impl<T: Ord, const SIZE: usize> Sequence<T> for SequenceBlock<T, SIZE> {
    type KeyType = T;
    type BoundType<'a>
        = SequenceBlockBound<'a, &'a SequenceBlock<T, SIZE>>
    where
        T: 'a;
    type BoundMutType<'a>
        = SequenceBlockBound<'a, &'a mut SequenceBlock<T, SIZE>>
    where
        T: 'a;

    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.len == 0
    }
    fn lower_bound(&self) -> Self::BoundType<'_> {
        Self::BoundType::new(
            self,
            match self.is_empty() {
                true => Err(0),
                false => Ok(0),
            },
        )
    }
    fn lower_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        Self::BoundMutType::new(
            self,
            match self.is_empty() {
                true => Err(0),
                false => Ok(0),
            },
        )
    }
    fn upper_bound(&self) -> Self::BoundType<'_> {
        Self::BoundType::new(
            self,
            match self.is_empty() {
                true => Err(0),
                false => Ok(self.last_index()),
            },
        )
    }
    fn upper_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        Self::BoundMutType::new(
            self,
            match self.is_empty() {
                true => Err(0),
                false => Ok(self.last_index()),
            },
        )
    }
    fn insert(&mut self, value: T) -> Result<Self::BoundMutType<'_>, T> {
        if self.is_full() {
            return Err(value);
        }
        let Err(index) = self.search_by(|item| item.cmp(&value)) else {
            return Err(value);
        };
        self.insert_at(index, value);
        Ok(Self::BoundMutType::new(self, Ok(index)))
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
    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> Self::BoundType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        if self.is_empty() {
            return Self::BoundType::new(self, Err(0));
        }
        let found = self.search_by(cmp);
        Self::BoundType::new(self, found)
    }
    fn find_bound_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Self::BoundMutType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        if self.is_empty() {
            return Self::BoundMutType::new(self, Err(0));
        }
        let found = self.search_by(cmp);
        Self::BoundMutType::new(self, found)
    }
    fn clear(&mut self) {
        // Drops the rest if the drop of a value panics.
        struct Guard<'a, T: Ord, const SIZE: usize>(&'a mut SequenceBlock<T, SIZE>);
        impl<T: Ord, const SIZE: usize> Drop for Guard<'_, T, SIZE> {
            fn drop(&mut self) {
                while self.0.pop_upper_bound().is_some() {}
            }
        }
        let guard = Guard(self);
        while guard.0.pop_upper_bound().is_some() {}
    }
}
impl<T: Ord, const SIZE: usize> Drop for SequenceBlock<T, SIZE> {
    fn drop(&mut self) {
        self.clear();
    }
}
impl<T: Debug + Ord, const SIZE: usize> Debug for SequenceBlock<T, SIZE> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_vec())
    }
}
impl<T: Ord, const SIZE: usize> Eq for SequenceBlock<T, SIZE> {}
impl<T: Ord, const SIZE: usize> PartialEq for SequenceBlock<T, SIZE> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}
impl<T: Ord, const SIZE: usize> Ord for SequenceBlock<T, SIZE> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.iter().cmp(other.iter())
    }
}
impl<T: Ord, const SIZE: usize> PartialOrd for SequenceBlock<T, SIZE> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Ord, const SIZE: usize> From<[T; SIZE]> for SequenceBlock<T, SIZE> {
    fn from(value: [T; SIZE]) -> Self {
        value.into_iter().collect()
    }
}
impl<T: Ord, const SIZE: usize> From<Vec<T>> for SequenceBlock<T, SIZE> {
    fn from(value: Vec<T>) -> Self {
        value.into_iter().collect()
    }
}
impl<T: Ord, const SIZE: usize> IntoIterator for SequenceBlock<T, SIZE> {
    type Item = T;
    type IntoIter = SequenceBlockIntoIter<T, SIZE>;

    fn into_iter(mut self) -> Self::IntoIter {
        SequenceBlockIntoIter {
            values: std::mem::replace(&mut self.values, [const { MaybeUninit::uninit() }; SIZE]),
            len: std::mem::replace(&mut self.len, 0),
            index: 0,
        }
    }
}
impl<T: Ord, const SIZE: usize> FromIterator<T> for SequenceBlock<T, SIZE> {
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

pub struct SequenceBlockIntoIter<T, const SIZE: usize = BLOCK_SIZE> {
    values: [MaybeUninit<T>; SIZE],
    index: usize,
    len: usize,
}
impl<T, const SIZE: usize> Iterator for SequenceBlockIntoIter<T, SIZE> {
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

impl<T, const SIZE: usize> Drop for SequenceBlockIntoIter<T, SIZE> {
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
            let mut values: Vec<usize> = (0..BLOCK_SIZE).collect();
            fastrand::Rng::with_seed(1).shuffle(&mut values);
            let mut block: SequenceBlock<usize> = values.into_iter().collect();

            assert_eq!(block.len, BLOCK_SIZE);
            assert!(!block.is_empty());
            assert!(block.is_full());
            assert_eq!(block.lower_bound().as_ref().cloned(), Some(0));
            assert_eq!(block.upper_bound().as_ref().cloned(), Some(BLOCK_SIZE - 1));
            assert_eq!(block.insert(500), Err(500));
            assert!(block.into_iter().eq(0..BLOCK_SIZE));
        }

        #[test]
        fn test_dublicate_insert() {
            let mut block: SequenceBlock<i32> = [3].into_iter().collect();

            assert_eq!(block.len, 1);
            assert!(!block.is_empty());
            assert!(!block.is_full());
            assert_eq!(block.lower_bound().as_ref().cloned(), Some(3));
            assert_eq!(block.upper_bound().as_ref().cloned(), Some(3));
            assert_eq!(block.insert(3), Err(3));
            assert_eq!(block.into_iter().collect::<Vec<i32>>(), vec![3]);
        }
    }

    mod remove {
        use super::*;

        #[test]
        fn test_remove_mid() {
            let middle = BLOCK_SIZE / 2;
            let mut block: SequenceBlock<usize> = (0..BLOCK_SIZE).collect();

            assert_eq!(block.remove(&middle), Some(middle));
            assert_eq!(block.len, BLOCK_SIZE - 1);
            assert!(!block.is_full());
            assert!(!block.is_empty());
            assert!(
                block
                    .into_iter()
                    .eq((0..BLOCK_SIZE).filter(|item| *item != middle))
            );
        }

        #[test]
        fn test_pop_at_bound() {
            let mut block: SequenceBlock<i32> = [1, 2, 3].into_iter().collect();
            let mut bound = block.find_bound_mut(&2);

            assert_eq!(bound.pop(), Some(2));
            assert_eq!(bound.as_ref(), Some(&1));
            assert_eq!(bound.pop(), Some(1));
            assert_eq!(bound.align(), SequenceAlignment::LowerHead);
            assert_eq!(bound.as_ref(), Some(&3));
            assert_eq!(bound.pop(), None);

            let mut bound = bound.next();
            assert_eq!(bound.pop(), Some(3));
            assert_eq!(bound.align(), SequenceAlignment::None);
            assert!(block.is_empty());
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
        fn test_walk_and_turn_at_the_ends() {
            let block: SequenceBlock<i32> = [1, 2, 3].into_iter().collect();
            let place = |bound: &SequenceBlockBound<'_, &SequenceBlock<i32>>| {
                (bound.align(), bound.as_ref().copied())
            };
            let mut bound = block.lower_bound();

            for value in 1..=3 {
                assert_eq!(place(&bound), (SequenceAlignment::Equal, Some(value)));
                bound = bound.next();
            }
            assert_eq!(place(&bound), (SequenceAlignment::UpperTail, Some(3)));
            bound = bound.next().prev();

            for value in (1..=3).rev() {
                assert_eq!(place(&bound), (SequenceAlignment::Equal, Some(value)));
                bound = bound.prev();
            }
            assert_eq!(place(&bound), (SequenceAlignment::LowerHead, Some(1)));
            bound = bound.prev().next();
            assert_eq!(place(&bound), (SequenceAlignment::Equal, Some(1)));
        }

        #[test]
        fn test_other_size() {
            let mut lower: SequenceBlock<i32, 11> = (0..20).collect();

            assert!(lower.is_full());
            assert_eq!(lower.insert(20).err(), Some(20));

            // The value in the middle is the first of the upper half.
            let mut upper = lower.split_off_upper();
            assert_eq!(upper.lower_bound_mut().pop(), Some(5));
            assert!(lower.iter().eq(&[0, 1, 2, 3, 4]));
            assert!(upper.iter().eq(&[6, 7, 8, 9, 10]));

            lower.insert_at(5, 5);
            for value in upper {
                lower.insert_at(lower.len(), value);
            }
            assert!(lower.is_full());
            assert!(lower.into_iter().eq(0..11));
        }

        #[test]
        fn test_insert_at_bound_stops_if_full() {
            let mut block: SequenceBlock<usize> = (1..BLOCK_SIZE).collect();
            let mut bound = block.lower_bound_mut();

            assert_eq!(bound.insert(1), Some(1));
            assert_eq!(bound.insert(BLOCK_SIZE), None);
            assert_eq!(bound.as_ref(), Some(&BLOCK_SIZE));
            assert_eq!(bound.insert(0), Some(0));
            assert_eq!(bound.as_ref(), Some(&BLOCK_SIZE));
        }

        #[test]
        fn test_find_bound() {
            let empty_block = SequenceBlock::<i32>::new();

            assert_eq!(empty_block.find_bound(&0).align(), SequenceAlignment::None);

            let block: SequenceBlock<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(block.find_bound(&0).as_ref(), Some(&0));
            assert_eq!(block.find_bound(&-100).as_ref(), Some(&-50));
            assert_eq!(block.find_bound(&100).as_ref(), Some(&50));
            assert_eq!(block.find_bound(&-10).as_ref(), Some(&0));
            assert_eq!(block.find_bound(&10).as_ref(), Some(&50));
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
            let mut lower = SequenceBlock::<_>::from(vec![14, 20, 25, 28, 29, 30]);
            let upper = lower.split_off_upper();

            assert_eq!(lower.to_vec(), vec![&14, &20, &25]);
            assert_eq!(upper.to_vec(), vec![&28, &29, &30]);
            assert!(!lower.is_full());
            assert!(!upper.is_full());
        }

        #[test]
        fn test_split_off_upper_keeps_the_extra_element_low_when_odd() {
            let mut lower = SequenceBlock::<_>::from(vec![1, 2, 3, 4, 5]);
            let upper = lower.split_off_upper();

            assert_eq!(lower.to_vec(), vec![&1, &2]);
            assert_eq!(upper.to_vec(), vec![&3, &4, &5]);
        }

        #[test]
        fn test_split_off_upper_moves_values_without_dropping_them() {
            let mut lower = SequenceBlock::<_>::from(vec![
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
                SequenceBlock::<_>::from(vec![Tracked(1), Tracked(2), Tracked(3)])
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
            let mut iter = SequenceBlock::<_>::from(values).into_iter();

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
            let mut seq = SequenceBlock::<_>::new();

            for value in 0..6 {
                assert!(seq.insert(Bomb(value)).is_ok());
            }
            assert!(catch_unwind(AssertUnwindSafe(|| seq.clear())).is_err());
            assert_eq!((DROPS.get(), seq.len(), seq.is_empty()), (6, 0, true));

            assert!(seq.insert(Bomb(1)).is_ok());
            assert_eq!(seq.len(), 1);
        }
    }
}
