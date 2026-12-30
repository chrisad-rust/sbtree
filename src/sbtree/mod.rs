mod index_layer;
mod link_node;
mod sequence;
mod sequence_block;
mod sequence_list;

use index_layer::{LayeredIndex, SequenceChangeAction};
pub use sequence::{AsSequence, AsSequenceMut, Sequence, SequenceBound};
use sequence_block::{SequenceBlock, SequenceBlockIter, SequenceBlockIterMut};
use sequence_list::{SequenceList, SequenceListIntoIter, SequenceListIter, SequenceListIterMut};

use crate::sbtree::link_node::NodeLink;

#[derive(Debug)]
pub struct SBtree<T: Ord> {
    data: SequenceList<SequenceBlock<T>>,
    index: LayeredIndex<T>,
    len: usize,
}

impl<T: Ord> SBtree<T> {
    pub fn new() -> Self {
        Self {
            data: SequenceList::new(),
            index: LayeredIndex::new(),
            len: 0,
        }
    }
    pub fn iter(&self) -> SBtreeIter<'_, T> {
        SBtreeIter {
            data: self.data.iter(),
            front: None,
            back: None,
            len: self.len,
        }
    }
    /// The caller must not change the order of the values, so this is not public.
    pub(crate) fn iter_mut(&mut self) -> SBtreeIterMut<'_, T> {
        SBtreeIterMut {
            data: self.data.iter_mut(),
            front: None,
            back: None,
            len: self.len,
        }
    }
    /// The caller must not change the order of the value, so this is not public.
    pub(crate) fn get_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<&mut T>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let data_bound = self.find_by(&cmp);
        let SequenceBound::Equal(mut link) = data_bound else {
            return None;
        };
        link.as_mut()?.value.get_mut_by(&cmp)
    }
    fn find_by<CompareFn>(&self, cmp: &CompareFn) -> SequenceBound<NodeLink<SequenceBlock<T>>>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let index_bounds = self.index.find_bound_by(cmp);
        self.data.find_from_bound(
            index_bounds
                .map(|item| item.bound)
                .unwrap_or(SequenceBound::None),
            |item| item.find_bound_by(cmp).to_cmp_value(),
        )
    }
}
// SAFETY: The tree owns all its nodes, the links never leave it and `&self` never changes a node.
unsafe impl<T: Ord + Send> Send for SBtree<T> {}
unsafe impl<T: Ord + Sync> Sync for SBtree<T> {}
impl<T: Ord> Sequence<T> for SBtree<T> {
    type KeyType = T;

    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    fn lower_bound(&self) -> Option<&'_ T> {
        self.data.lower_bound().and_then(|item| item.lower_bound())
    }
    fn upper_bound(&self) -> Option<&'_ T> {
        self.data.upper_bound().and_then(|item| item.upper_bound())
    }
    fn insert(&mut self, value: T) -> Option<T> {
        if self.is_empty() {
            let (insert_result, _) = self
                .data
                .insert_at_bound(SequenceBound::None, SequenceBlock::from(vec![value]));

            if let Some(block) = insert_result {
                return block.into_iter().next();
            }
            self.len = 1;
            return None;
        }
        let bound_cmp = |item: &T| item.cmp(&value);
        let mut data_bound = self.find_by(&bound_cmp);
        let insert_new_block = match &mut data_bound {
            SequenceBound::None => return Some(value),
            SequenceBound::Equal(link) => match link.as_mut() {
                Some(node) => match node.value.is_full() {
                    true => {
                        if matches!(node.value.find_bound(&value), SequenceBound::Equal(_)) {
                            return Some(value);
                        }
                        let mut new_block = node.value.split_off_upper();
                        let insert_result = match new_block.find_bound(&value) {
                            SequenceBound::None
                            | SequenceBound::Equal(_)
                            | SequenceBound::LowerHead(_) => node.value.insert(value),
                            SequenceBound::Lower(_)
                            | SequenceBound::Upper(_)
                            | SequenceBound::UpperTail(_) => new_block.insert(value),
                        };
                        debug_assert!(
                            insert_result.is_none(),
                            "Failed to insert without data loss!"
                        );
                        Some(new_block)
                    }
                    false => {
                        if let Some(value) = node.value.insert(value) {
                            return Some(value);
                        }
                        None
                    }
                },
                None => return Some(value),
            },
            SequenceBound::Upper(link) | SequenceBound::UpperTail(link) => match link.as_mut() {
                Some(node) => match (node.value.is_full(), node.next.as_mut()) {
                    (false, Some(_)) | (false, None) => {
                        if let Some(value) = node.value.insert(value) {
                            return Some(value);
                        }
                        None
                    }
                    (true, Some(next_node)) => {
                        if next_node.value.is_full() {
                            Some(SequenceBlock::from(vec![value]))
                        } else {
                            if let Some(value) = next_node.value.insert(value) {
                                return Some(value);
                            }
                            None
                        }
                    }
                    (true, None) => Some(SequenceBlock::from(vec![value])),
                },
                None => return Some(value),
            },
            SequenceBound::Lower(link) | SequenceBound::LowerHead(link) => match link.as_mut() {
                Some(node) => match (node.value.is_full(), node.prev.as_mut()) {
                    (false, Some(_)) | (false, None) => {
                        if let Some(value) = node.value.insert(value) {
                            return Some(value);
                        }
                        None
                    }
                    (true, Some(prev_node)) => {
                        if prev_node.value.is_full() {
                            Some(SequenceBlock::from(vec![value]))
                        } else {
                            if let Some(value) = prev_node.value.insert(value) {
                                return Some(value);
                            }
                            None
                        }
                    }
                    (true, None) => Some(SequenceBlock::from(vec![value])),
                },
                None => return Some(value),
            },
        };
        if let Some(new_block) = insert_new_block {
            let insert_bound = match data_bound {
                SequenceBound::Equal(link) => SequenceBound::Upper(link),
                bound => bound,
            };
            let (insert_result, new_link) = self.data.insert_at_bound(insert_bound, new_block);

            if let Some(block) = insert_result {
                return block.into_iter().next();
            }
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Added(new_link),
                self.data.len(),
            );
        }
        self.len += 1;
        None
    }

    fn remove_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let data_bound = self.find_by(&cmp);
        let SequenceBound::Equal(mut link) = data_bound else {
            return None;
        };
        let remove_block = link.as_ref().is_some_and(|item| item.value.len() == 1);

        let removed = if remove_block {
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Removed(link.clone()),
                self.data.len(),
            );
            self.data
                .remove_at_bound(SequenceBound::Equal(link))
                .and_then(|mut item| item.remove_by(&cmp))
        } else {
            link.as_mut().and_then(|item| item.value.remove_by(&cmp))
        };
        if removed.is_some() {
            self.len -= 1;
        }
        removed
    }

    fn pop_lower_bound(&mut self) -> Option<T> {
        let remove_block = self
            .data
            .lower_bound()
            .is_some_and(|block| block.len() == 1);

        if remove_block {
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Removed(self.data.head_link().clone()),
                self.data.len(),
            );
        }
        let removed = match remove_block {
            true => self
                .data
                .pop_lower_bound()
                .and_then(|mut block| block.pop_lower_bound()),
            false => self
                .data
                .head_link()
                .clone()
                .as_mut()
                .and_then(|node| node.value.pop_lower_bound()),
        };
        if removed.is_some() {
            self.len -= 1;
        }
        removed
    }

    fn pop_upper_bound(&mut self) -> Option<T> {
        let remove_block = self
            .data
            .upper_bound()
            .is_some_and(|block| block.len() == 1);

        if remove_block {
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Removed(self.data.tail_link().clone()),
                self.data.len(),
            );
        }
        let removed = match remove_block {
            true => self
                .data
                .pop_upper_bound()
                .and_then(|mut block| block.pop_upper_bound()),
            false => self
                .data
                .tail_link()
                .clone()
                .as_mut()
                .and_then(|node| node.value.pop_upper_bound()),
        };
        if removed.is_some() {
            self.len -= 1;
        }
        removed
    }

    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> SequenceBound<&T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let data_bound = self.find_by(&cmp);

        data_bound
            .value()
            .and_then(|item| item.as_ref())
            .map_or(SequenceBound::None, |item| item.value.find_bound_by(&cmp))
    }
    fn clear(&mut self) {
        self.index.clear();
        self.data.clear();
        self.len = 0;
    }
}
impl<T: Ord> Default for SBtree<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: Ord> Eq for SBtree<T> {}
impl<T: Ord> PartialEq for SBtree<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}
impl<T: Ord> Ord for SBtree<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.iter().cmp(other.iter())
    }
}
impl<T: Ord> PartialOrd for SBtree<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<T: Ord> From<Vec<T>> for SBtree<T> {
    fn from(value: Vec<T>) -> Self {
        value.into_iter().collect()
    }
}
impl<T: Ord> FromIterator<T> for SBtree<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut seq = Self::new();
        iter.into_iter().for_each(|item| _ = seq.insert(item));
        seq
    }
}
impl<T: Ord> IntoIterator for SBtree<T> {
    type Item = T;
    type IntoIter = SBtreeIntoIterator<T>;

    fn into_iter(self) -> Self::IntoIter {
        Self::IntoIter {
            data: self.data.into_iter(),
            data_entry: None,
            len: self.len,
        }
    }
}

pub struct SBtreeIter<'a, T: Ord> {
    data: SequenceListIter<'a, SequenceBlock<T>>,
    front: Option<SequenceBlockIter<'a, T>>,
    back: Option<SequenceBlockIter<'a, T>>,
    len: usize,
}
// SAFETY: The iterator only hands out `&T` and borrows the tree.
unsafe impl<T: Ord + Sync> Send for SBtreeIter<'_, T> {}
unsafe impl<T: Ord + Sync> Sync for SBtreeIter<'_, T> {}

impl<'a, T: Ord> Iterator for SBtreeIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let value = loop {
            if let Some(value) = self.front.as_mut().and_then(|item| item.next()) {
                break value;
            }
            match self.data.next() {
                Some(block) => self.front = Some(block.iter()),
                // No block left, the last values are in the block of the other end.
                None => break self.back.as_mut()?.next()?,
            }
        };
        self.len -= 1;
        Some(value)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}
impl<'a, T: Ord> DoubleEndedIterator for SBtreeIter<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let value = loop {
            if let Some(value) = self.back.as_mut().and_then(|item| item.next_back()) {
                break value;
            }
            match self.data.next_back() {
                Some(block) => self.back = Some(block.iter()),
                // No block left, the last values are in the block of the other end.
                None => break self.front.as_mut()?.next_back()?,
            }
        };
        self.len -= 1;
        Some(value)
    }
}
impl<T: Ord> ExactSizeIterator for SBtreeIter<'_, T> {}
impl<T: Ord> std::iter::FusedIterator for SBtreeIter<'_, T> {}

pub(crate) struct SBtreeIterMut<'a, T: Ord> {
    data: SequenceListIterMut<'a, SequenceBlock<T>>,
    front: Option<SequenceBlockIterMut<'a, T>>,
    back: Option<SequenceBlockIterMut<'a, T>>,
    len: usize,
}
// SAFETY: The iterator borrows the tree exclusively and hands out each value only once.
unsafe impl<T: Ord + Send> Send for SBtreeIterMut<'_, T> {}
unsafe impl<T: Ord + Sync> Sync for SBtreeIterMut<'_, T> {}

impl<'a, T: Ord> Iterator for SBtreeIterMut<'a, T> {
    type Item = &'a mut T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let value = loop {
            if let Some(value) = self.front.as_mut().and_then(|item| item.next()) {
                break value;
            }
            match self.data.next() {
                Some(block) => self.front = Some(block.iter_mut()),
                // No block left, the last values are in the block of the other end.
                None => break self.back.as_mut()?.next()?,
            }
        };
        self.len -= 1;
        Some(value)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}
impl<'a, T: Ord> DoubleEndedIterator for SBtreeIterMut<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let value = loop {
            if let Some(value) = self.back.as_mut().and_then(|item| item.next_back()) {
                break value;
            }
            match self.data.next_back() {
                Some(block) => self.back = Some(block.iter_mut()),
                // No block left, the last values are in the block of the other end.
                None => break self.front.as_mut()?.next_back()?,
            }
        };
        self.len -= 1;
        Some(value)
    }
}
impl<T: Ord> ExactSizeIterator for SBtreeIterMut<'_, T> {}
impl<T: Ord> std::iter::FusedIterator for SBtreeIterMut<'_, T> {}

pub struct SBtreeIntoIterator<T: Ord> {
    data: SequenceListIntoIter<SequenceBlock<T>>,
    data_entry: Option<<SequenceBlock<T> as IntoIterator>::IntoIter>,
    len: usize,
}
// SAFETY: The iterator owns all nodes that are left.
unsafe impl<T: Ord + Send> Send for SBtreeIntoIterator<T> {}
unsafe impl<T: Ord + Sync> Sync for SBtreeIntoIterator<T> {}

impl<T: Ord> Iterator for SBtreeIntoIterator<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        loop {
            if self.data_entry.is_none() {
                self.data_entry = Some(self.data.next()?.into_iter());
            }
            match self.data_entry.as_mut().and_then(|item| item.next()) {
                Some(value) => {
                    self.len -= 1;
                    return Some(value);
                }
                None => {
                    self.data_entry = None;
                }
            }
        }
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}
impl<T: Ord> ExactSizeIterator for SBtreeIntoIterator<T> {}
impl<T: Ord> std::iter::FusedIterator for SBtreeIntoIterator<T> {}

#[cfg(test)]
mod tests {
    // Miri checks the `unsafe` code but is very slow, so the big tests use smaller sizes for it:
    // cargo +nightly miri test
    use super::*;
    use fastrand::Rng;
    use std::vec;

    impl<T: Ord + std::fmt::Debug> SBtree<T> {
        /// Block-by-block view of the data list, for diagnosing ordering faults.
        fn blocks(&self) -> Vec<Vec<&T>> {
            self.data
                .to_vec()
                .into_iter()
                .map(|block| block.to_vec())
                .collect()
        }
    }

    mod insert {
        use super::*;

        #[test]
        fn test_insert() {
            let mut seq = SBtree::new();

            assert_eq!(seq.insert(10), None);
            assert_eq!(seq.lower_bound(), Some(&10));
            assert_eq!(seq.upper_bound(), Some(&10));
            assert_eq!(seq.find_bound(&5), SequenceBound::LowerHead(&10));
            assert_eq!(seq.insert(5), None);
            assert_eq!(seq.lower_bound(), Some(&5));
            assert_eq!(seq.upper_bound(), Some(&10));
            assert_eq!(seq.find_bound(&15), SequenceBound::UpperTail(&10));
            assert_eq!(seq.insert(15), None);
            assert_eq!(seq.lower_bound(), Some(&5));
            assert_eq!(seq.upper_bound(), Some(&15));
            assert_eq!(seq.find_bound(&7), SequenceBound::Lower(&10));
            assert_eq!(seq.insert(7), None);
            assert_eq!(seq.lower_bound(), Some(&5));
            assert_eq!(seq.upper_bound(), Some(&15));
            assert_eq!(seq.find_bound(&12), SequenceBound::Lower(&15));
            assert_eq!(seq.insert(12), None);
            assert_eq!(seq.lower_bound(), Some(&5));
            assert_eq!(seq.upper_bound(), Some(&15));
            assert_eq!(seq.find_bound(&10), SequenceBound::Equal(&10));
            assert_eq!(seq.insert(10), Some(10));
            assert_eq!(seq.len(), 5);
            assert_eq!(seq, SBtree::from(vec![5, 7, 10, 12, 15]));
        }

        #[test]
        fn test_dublicate_insert() {
            let mut seq: SBtree<i32> = [3].into_iter().collect();

            assert_eq!(seq.len(), 1);
            assert!(!seq.is_empty());
            assert_eq!(seq.lower_bound().cloned(), Some(3));
            assert_eq!(seq.upper_bound().cloned(), Some(3));
            assert_eq!(seq.insert(3), Some(3));
            assert_eq!(seq.into_iter().collect::<Vec<i32>>(), vec![3]);
        }

        #[test]
        fn test_insert_into_full_block_keeps_order() {
            // Build two blocks where the *second* is full and the *first* has free space,
            // then append a value above everything. The overflow path must spill forward
            // (or allocate a new block) -- never backward into the lower block.
            let mut seq = SBtree::new();

            for value in 1..=6 {
                assert_eq!(seq.insert(value), None);
            }
            // Block 1 is now full, so this opens block 2.
            for value in 7..=12 {
                assert_eq!(seq.insert(value), None);
            }
            // Free up space in block 1 while block 2 stays full.
            for value in 1..=3 {
                assert_eq!(seq.remove(&value), Some(value));
            }

            assert_eq!(seq.insert(13), None);
            assert_eq!(seq.len(), 10);
            assert_eq!(
                seq.into_iter().collect::<Vec<i32>>(),
                vec![4, 5, 6, 7, 8, 9, 10, 11, 12, 13]
            );
        }

        #[test]
        fn test_insert_duplicate_into_full_block_is_rejected() {
            for duplicate in 1..=6 {
                let mut seq = SBtree::from((1..=6).collect::<Vec<i32>>());

                assert_eq!(seq.insert(duplicate), Some(duplicate));
                assert_eq!(seq.len(), 6);
                assert_eq!(seq.blocks(), vec![vec![&1, &2, &3, &4, &5, &6]]);
            }
        }

        #[test]
        fn test_insert_lands_inside_the_block_after_a_converged_scan() {
            // The backward half of the convergent scan stops on a block that sorts below the
            // value and must not conclude the value belongs in the gap right after it: the
            // value can still belong *inside* the following block. Here 40 belongs inside
            // [37, 39, 41], not between [24, 27, 30, 32] and it.
            let mut seq = SBtree::new();

            for value in [39, 24, 30, 10, 18, 15, 17, 0, 37, 32, 41, 23, 27, 40] {
                seq.insert(value);
            }
            assert_eq!(
                seq.blocks()
                    .into_iter()
                    .flatten()
                    .copied()
                    .collect::<Vec<i32>>(),
                vec![0, 10, 15, 17, 18, 23, 24, 27, 30, 32, 37, 39, 40, 41]
            );
        }

        #[test]
        fn test_insert_inside_full_block_keeps_order() {
            // Minimal shrink of the randomized stress failure. After the first seven
            // inserts the layout is [[7], [14, 20, 25, 28, 29, 30]]; 27 then belongs
            // *strictly inside* the full second block, which no spill direction can
            // satisfy -- the block has to give up a slot.
            let mut seq = SBtree::new();

            for value in [29, 14, 30, 20, 28, 25, 7, 10, 27] {
                seq.insert(value);
            }
            assert_eq!(
                seq.blocks()
                    .into_iter()
                    .flatten()
                    .copied()
                    .collect::<Vec<i32>>(),
                vec![7, 10, 14, 20, 25, 27, 28, 29, 30]
            );
        }
    }

    mod remove {
        use super::*;

        #[test]
        fn test_remove_mid() {
            let mut seq: SBtree<i32> = [0, 50, -50, 100, -100, 3].into_iter().collect();

            assert_eq!(seq.remove(&3), Some(3));
            assert_eq!(seq.len(), 5);
            assert!(!seq.is_empty());
            assert_eq!(
                seq.into_iter().collect::<Vec<i32>>(),
                vec![-100, -50, 0, 50, 100]
            );
        }

        #[test]
        fn test_pop_lower_bound() {
            let mut seq: SBtree<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(seq.pop_lower_bound(), Some(-50));
            assert_eq!(seq.pop_lower_bound(), Some(0));
            assert_eq!(seq.pop_lower_bound(), Some(50));
            assert!(seq.is_empty());
            assert_eq!(seq.into_iter().collect::<Vec<i32>>(), vec![]);
        }

        #[test]
        fn test_pop_upper_bound() {
            let mut seq: SBtree<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(seq.pop_upper_bound(), Some(50));
            assert_eq!(seq.pop_upper_bound(), Some(0));
            assert_eq!(seq.pop_upper_bound(), Some(-50));
            assert!(seq.is_empty());
            assert_eq!(seq.into_iter().collect::<Vec<i32>>(), vec![]);
        }

        #[test]
        fn test_remove_absent_value_inside_block_range_keeps_len() {
            let mut seq = SBtree::from(vec![1, 3]);

            assert_eq!(seq.remove(&2), None);
            assert_eq!(seq.len(), 2);
        }
    }

    mod lookup {
        use super::*;

        #[test]
        fn test_find_bound() {
            let empty_block = SBtree::<i32>::new();

            assert_eq!(empty_block.find_bound(&0), SequenceBound::None);

            let block: SBtree<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(block.find_bound(&0), SequenceBound::Equal(&0));
            assert_eq!(block.find_bound(&-100), SequenceBound::LowerHead(&-50));
            assert_eq!(block.find_bound(&100), SequenceBound::UpperTail(&50));
            assert_eq!(block.find_bound(&-10), SequenceBound::Lower(&0));
            assert_eq!(block.find_bound(&10), SequenceBound::Lower(&50));
        }

        #[test]
        fn test_equality_ignores_insert_order_and_index() {
            // The insert order decides the block layout, and from about 40 values on there is an
            // index too. Neither may influence whether two trees are equal.
            for len in (0..=300).step_by(if cfg!(miri) { 150 } else { 1 }) {
                let mut values: Vec<i32> = (0..len).collect();
                let ascending = SBtree::from(values.clone());
                let descending: SBtree<i32> = values.iter().rev().copied().collect();

                Rng::with_seed(len as u64).shuffle(&mut values);
                let shuffled = SBtree::from(values);

                for other in [&descending, &shuffled] {
                    assert!(ascending == *other, "len {len}");
                    assert!(ascending.cmp(other).is_eq(), "len {len}");
                }
            }
        }

        #[test]
        fn test_compare_is_lexicographic_like_btreeset() {
            use std::collections::BTreeSet;

            let mut rng = Rng::with_seed(1);

            for _ in 0..if cfg!(miri) { 30 } else { 5000 } {
                // Few distinct values, so equal sets and common prefixes come up often.
                let lhs: Vec<i32> = (0..rng.usize(0..12)).map(|_| rng.i32(0..8)).collect();
                let rhs: Vec<i32> = (0..rng.usize(0..12)).map(|_| rng.i32(0..8)).collect();
                let lhs_model: BTreeSet<i32> = lhs.iter().copied().collect();
                let rhs_model: BTreeSet<i32> = rhs.iter().copied().collect();
                let (lhs, rhs) = (SBtree::from(lhs), SBtree::from(rhs));

                assert_eq!(lhs.cmp(&rhs), lhs_model.cmp(&rhs_model), "{lhs:?} {rhs:?}");
                assert_eq!(lhs == rhs, lhs_model == rhs_model, "{lhs:?} {rhs:?}");
            }
        }

        #[test]
        fn test_compare() {
            assert_ne!(
                SBtree::<i32>::from(vec![1, 2, 3]),
                SBtree::<i32>::from(vec![1, 3]),
            );
            assert_eq!(
                SBtree::<i32>::from(vec![7, 6, 9]),
                SBtree::<i32>::from(vec![9, 7, 6]),
            );
            assert_eq!(
                SBtree::<i32>::from(vec![1, 2, 3]).cmp(&SBtree::<i32>::from(vec![])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SBtree::<i32>::from(vec![1, 3]).cmp(&SBtree::<i32>::from(vec![1, 2, 3])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SBtree::<i32>::from(vec![5, 15]).cmp(&SBtree::<i32>::from(vec![0, 10])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SBtree::<i32>::from(vec![5, 15]).cmp(&SBtree::<i32>::from(vec![10, 20])),
                std::cmp::Ordering::Less
            );
            assert_eq!(
                SBtree::<i32>::from(vec![3, 6, 9]),
                SBtree::<i32>::from(vec![9, 3, 6])
            );
            assert_eq!(
                SBtree::<i32>::from(vec![3, 6, 9]).cmp(&SBtree::<i32>::from(vec![9, 3, 6])),
                std::cmp::Ordering::Equal
            );
            assert_eq!(
                SBtree::<i32>::from(vec![10, 15, 20]).cmp(&SBtree::<i32>::from(vec![-5, 0, 5])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SBtree::<i32>::from(vec![10, 15, 20]).cmp(&SBtree::<i32>::from(vec![21, 25, 30])),
                std::cmp::Ordering::Less
            );
        }
    }

    mod model {
        use super::*;

        /// Only ever read through `Debug` in failure messages, which dead-code analysis ignores.
        #[derive(Debug)]
        #[allow(dead_code)]
        enum Op {
            Insert(i32),
            Remove(i32),
            PopLower,
            PopUpper,
        }

        /// Drives random operation sequences against a `BTreeSet` model, checking the full
        /// block layout after every single step so a divergence names the operation that
        /// caused it rather than surfacing thousands of operations later.
        fn assert_matches_model_under_random_ops(
            seeds: std::ops::Range<u64>,
            steps: usize,
            domain: i32,
        ) {
            for seed in seeds {
                let mut rng = Rng::with_seed(seed);
                let mut seq = SBtree::new();
                let mut model = std::collections::BTreeSet::new();
                let mut log: Vec<Op> = Vec::new();

                for _ in 0..steps {
                    let value = rng.i32(0..domain);

                    match rng.u32(0..100) {
                        0..=54 => {
                            log.push(Op::Insert(value));
                            assert_eq!(
                                seq.insert(value).is_none(),
                                model.insert(value),
                                "seed {seed} insert({value}) disagreed\nops: {log:?}"
                            );
                        }
                        55..=89 => {
                            log.push(Op::Remove(value));
                            assert_eq!(
                                seq.remove(&value),
                                model.take(&value),
                                "seed {seed} remove({value}) disagreed\nops: {log:?}"
                            );
                        }
                        90..=94 => {
                            log.push(Op::PopLower);
                            let expected = model.iter().next().copied();
                            expected.map(|item| model.remove(&item));
                            assert_eq!(
                                seq.pop_lower_bound(),
                                expected,
                                "seed {seed} pop_lower_bound disagreed\nops: {log:?}"
                            );
                        }
                        _ => {
                            log.push(Op::PopUpper);
                            let expected = model.iter().next_back().copied();
                            expected.map(|item| model.remove(&item));
                            assert_eq!(
                                seq.pop_upper_bound(),
                                expected,
                                "seed {seed} pop_upper_bound disagreed\nops: {log:?}"
                            );
                        }
                    }

                    let flat: Vec<i32> = seq.blocks().into_iter().flatten().copied().collect();
                    let expected: Vec<i32> = model.iter().copied().collect();

                    assert_eq!(
                        flat,
                        expected,
                        "seed {seed} diverged after {:?}\nblocks: {:?}\nops: {log:?}",
                        log.last().unwrap(),
                        seq.blocks()
                    );
                    if let Err(problem) = seq.index.validate(seq.data.head_link(), true) {
                        panic!(
                            "seed {seed} index invalid: {problem}\nafter {} ops, last {:?}",
                            log.len(),
                            log.last()
                        );
                    }
                    assert_eq!(
                        seq.len(),
                        model.len(),
                        "seed {seed} length diverged\nops: {log:?}"
                    );
                    assert_eq!(
                        seq.lower_bound(),
                        model.first(),
                        "seed {seed} lower_bound diverged"
                    );
                    assert_eq!(
                        seq.upper_bound(),
                        model.last(),
                        "seed {seed} upper_bound diverged"
                    );
                }
            }
        }

        #[test]
        fn test_random_ops_small_domain_match_model() {
            // A tight value domain forces duplicate rejection and repeated block churn.
            let seeds = if cfg!(miri) { 1..2 } else { 1..150 };
            assert_matches_model_under_random_ops(seeds, 120, 25);
        }

        #[test]
        fn test_random_ops_wide_domain_match_model() {
            // A wide domain builds many blocks and exercises deeper index layers.
            let (seeds, steps) = if cfg!(miri) {
                (1..2, 150)
            } else {
                (1..40, 400)
            };
            assert_matches_model_under_random_ops(seeds, steps, 5000);
        }

        #[test]
        fn test_stress_insert_only_matches_btreeset() {
            let mut seq = SBtree::new();
            let mut model = std::collections::BTreeSet::new();
            let mut rng = Rng::with_seed(1);

            for _ in 0..if cfg!(miri) { 250 } else { 2000 } {
                let value = rng.i32(0..500);

                assert_eq!(seq.insert(value).is_none(), model.insert(value));
                assert_eq!(seq.len(), model.len());
                assert_eq!(seq.lower_bound(), model.first());
                assert_eq!(seq.upper_bound(), model.last());
            }
            assert_eq!(
                seq.into_iter().collect::<Vec<i32>>(),
                model.into_iter().collect::<Vec<i32>>()
            );
        }

        #[test]
        fn test_stress_insert_remove_matches_btreeset() {
            let mut seq = SBtree::new();
            let mut model = std::collections::BTreeSet::new();
            let mut rng = Rng::with_seed(1);

            for _ in 0..if cfg!(miri) { 300 } else { 4000 } {
                let value = rng.i32(0..300);

                if rng.u32(0..100) < 60 {
                    assert_eq!(seq.insert(value).is_none(), model.insert(value));
                } else {
                    assert_eq!(seq.remove(&value), model.take(&value));
                }
                assert_eq!(seq.len(), model.len());
                assert_eq!(seq.lower_bound(), model.first());
                assert_eq!(seq.upper_bound(), model.last());
            }
            assert_eq!(
                seq.into_iter().collect::<Vec<i32>>(),
                model.into_iter().collect::<Vec<i32>>()
            );
        }
    }

    mod index {
        use super::*;

        /// Grows a tree and then shrinks it from the upper end, validating the index throughout.
        fn assert_index_valid_while_shrinking(check_spaces: bool) {
            let mut rng = Rng::with_seed(1);
            let mut seq = SBtree::new();

            for _ in 0..if cfg!(miri) { 150 } else { 600 } {
                seq.insert(rng.i32(0..4000));
            }
            while seq.pop_upper_bound().is_some() {
                if let Err(problem) = seq.index.validate(seq.data.head_link(), check_spaces) {
                    panic!("{problem} with {} values left", seq.len());
                }
            }
        }

        #[test]
        fn test_index_has_no_dangling_links_while_shrinking() {
            assert_index_valid_while_shrinking(false);
        }

        #[test]
        fn test_index_space_counts_match_the_list() {
            assert_index_valid_while_shrinking(true);
        }

        #[test]
        fn test_index_stays_valid_while_removing_in_random_order() {
            // During a removal the block is still in the list, so nothing new may be built from it.
            // Only a few seeds hit that case, which is why this runs many of them.
            let (seeds, len) = if cfg!(miri) {
                (0..1, 150)
            } else {
                (0..40, 600)
            };

            for seed in seeds {
                let mut rng = Rng::with_seed(seed);
                let mut values: Vec<i32> = (0..len).collect();
                let mut seq = SBtree::new();

                rng.shuffle(&mut values);
                for value in &values {
                    assert_eq!(seq.insert(*value), None);
                }
                rng.shuffle(&mut values);
                for value in &values {
                    assert_eq!(seq.remove(value), Some(*value));

                    if let Err(problem) = seq.index.validate(seq.data.head_link(), true) {
                        panic!("seed {seed}: {problem} with {} values left", seq.len());
                    }
                }
                assert!(seq.is_empty());
            }
        }
    }
}
