mod index_layer;
mod link_node;
#[allow(dead_code)] // Replaces `index_layer` in the next step.
mod segment_index;
mod sequence;
mod sequence_block;
mod sequence_list;

use index_layer::{LayeredIndex, SequenceChangeAction};
pub use sequence::{
    AsSequence, AsSequenceMut, Sequence, SequenceAlignment, SequenceBound, SequenceBoundMut,
};
use sequence_block::{SequenceBlock, SequenceBlockBound, SequenceBlockIter, SequenceBlockIterMut};
use sequence_list::{SequenceList, SequenceListIntoIter, SequenceListIter, SequenceListIterMut};

use crate::sbtree::link_node::NodeLink;
use std::marker::PhantomData;

type BlockLink<T> = NodeLink<SequenceBlock<T>>;
type BlockBound<'a, T> = SequenceBlockBound<'a, &'a SequenceBlock<T>>;
type BlockBoundMut<'a, T> = SequenceBlockBound<'a, &'a mut SequenceBlock<T>>;

macro_rules! bound_impl {
    ($mode:ty) => {
        impl<'a, T: Ord> SBtreeBound<'a, T, $mode> {
            fn new(seq: $mode, current: BlockLink<T>, index: Result<usize, usize>) -> Self {
                Self {
                    seq,
                    current,
                    index,
                    _lifetime: PhantomData,
                }
            }
            fn block_bound(&self) -> Option<BlockBound<'_, T>> {
                let node = self.current.as_ref()?;
                Some(BlockBound::new(&node.value, self.index))
            }
        }
        impl<'a, T: Ord> SequenceBound<T> for SBtreeBound<'a, T, $mode> {
            type SeqType = SBtree<T>;

            fn align(&self) -> SequenceAlignment {
                let (Some(node), Some(bound)) = (self.current.as_ref(), self.block_bound()) else {
                    return SequenceAlignment::None;
                };
                // The ends of a block are only the ends of the tree if no other block follows.
                match bound.align() {
                    SequenceAlignment::LowerHead if !node.prev.is_empty() => {
                        SequenceAlignment::Lower
                    }
                    SequenceAlignment::UpperTail if !node.next.is_empty() => {
                        SequenceAlignment::Upper
                    }
                    align => align,
                }
            }
            fn as_ref(&self) -> Option<&T> {
                self.block_bound()?.to_ref()
            }
            fn next(mut self) -> Self {
                let Some(bound) = self.block_bound().map(|item| item.next()) else {
                    return self;
                };
                let (index, is_after) = (bound.raw_index(), bound.align().is_after());

                (self.current, self.index) = match self.current.get_next() {
                    Some(link) if is_after => (link, Ok(0)),
                    _ => (self.current, index),
                };
                self
            }
            fn prev(mut self) -> Self {
                let Some(bound) = self.block_bound().map(|item| item.prev()) else {
                    return self;
                };
                let (index, is_before) = (bound.raw_index(), bound.align().is_before());

                (self.current, self.index) = match self.current.get_prev() {
                    Some(link) if is_before => last_value(link),
                    _ => (self.current, index),
                };
                self
            }
        }
    };
}

/// The place of the last value in the block.
fn last_value<T: Ord>(link: BlockLink<T>) -> (BlockLink<T>, Result<usize, usize>) {
    let index = link
        .as_ref()
        .map_or(Err(0), |node| node.value.upper_bound().raw_index());
    (link, index)
}

#[derive(Debug, PartialEq, Eq)]
pub struct SBtreeBound<'a, T: Ord, Seq> {
    seq: Seq,
    current: BlockLink<T>,
    // Place of the value in the current block.
    index: Result<usize, usize>,
    _lifetime: PhantomData<&'a Seq>,
}

bound_impl!(&'a SBtree<T>);
bound_impl!(&'a mut SBtree<T>);

impl<'a, T: Ord> SBtreeBound<'a, T, &'a SBtree<T>> {
    /// Like `as_ref`, but the value can outlive the bound.
    pub(crate) fn to_ref(&self) -> Option<&'a T> {
        let node = self.current.as_ref()?;
        BlockBound::new(&node.value, self.index).to_ref()
    }
}
impl<'a, T: Ord> SBtreeBound<'a, T, &'a mut SBtree<T>> {
    /// The current value. The caller must not change its order, so this is not public.
    pub(crate) fn as_mut(&mut self) -> Option<&mut T> {
        let index = self.block_bound()?.value_index()?;
        self.current.as_mut()?.value.get_mut(index)
    }
    /// Like `align_at` of the block, but at its ends the value also has to fit to the next block.
    fn align_at(&self, index: usize, value: &T) -> SequenceAlignment {
        let Some(node) = self.current.as_ref() else {
            return SequenceAlignment::None;
        };
        let align = node.value.align_at(index, value);
        let neighbour = match align {
            SequenceAlignment::LowerHead => node.prev.as_ref(),
            SequenceAlignment::UpperTail => node.next.as_ref(),
            _ => None,
        };
        match neighbour.map(|item| item.value.locate_by(|item| item.cmp(value))) {
            // The neighbour is on the other side of the value.
            Some(std::cmp::Ordering::Less) if align.is_before() => align,
            Some(std::cmp::Ordering::Greater) if align.is_after() => align,
            Some(_) => SequenceAlignment::None,
            None => align,
        }
    }
}
impl<'a, T: Ord> SequenceBoundMut<T> for SBtreeBound<'a, T, &'a mut SBtree<T>> {
    fn insert(&mut self, value: T) -> Option<T> {
        let index = self.block_bound().and_then(|item| item.value_index());
        let index = index.unwrap_or_default();

        // `Equal` is a place inside of the block here, only the ends can move to another block.
        let (align, new_index) = match self.align_at(index, &value) {
            SequenceAlignment::Equal => return Some(value),
            SequenceAlignment::Lower => (SequenceAlignment::Equal, index),
            SequenceAlignment::Upper => (SequenceAlignment::Equal, index + 1),
            SequenceAlignment::LowerHead => (SequenceAlignment::Lower, index),
            SequenceAlignment::UpperTail => (SequenceAlignment::Upper, index + 1),
            SequenceAlignment::None => match self.seq.insert(value) {
                Ok(new_bound) => {
                    self.current = new_bound.current;
                    self.index = new_bound.index;
                    return None;
                }
                Err(value) => return Some(value),
            },
        };
        match self.current.as_mut() {
            Some(node) if !node.value.is_full() => {
                node.value.insert_at(new_index, value);
                self.seq.len += 1;
                self.index = Ok(new_index);
                None
            }
            _ => match self
                .seq
                .insert_at_block((align, self.current.clone()), value)
            {
                Ok((link, index)) => {
                    self.current = link;
                    self.index = Ok(index);
                    None
                }
                Err(value) => Some(value),
            },
        }
    }
    fn pop(&mut self) -> Option<T> {
        if !self.align().is_equals() {
            return None;
        }
        let prev = self.current.get_prev();
        let node = self.current.as_mut()?;

        let removed = if node.value.len() > 1 {
            let mut bound = BlockBoundMut::new(&mut node.value, self.index);
            let removed = bound.pop();
            self.index = bound.raw_index();
            removed
        } else {
            let block = self.seq.remove_block(self.current.clone());
            self.current = self.seq.data.head_link().clone();
            self.index = Err(0);
            block.and_then(|mut item| item.pop_lower_bound())
        };
        // The first value of the block is gone, so the previous one is in the block before.
        if self.index == Err(0)
            && let Some(link) = prev
        {
            (self.current, self.index) = last_value(link);
        }
        if removed.is_some() {
            self.seq.len -= 1;
        }
        removed
    }
}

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
        let (SequenceAlignment::Equal, mut link) = self.find_by(&cmp) else {
            return None;
        };
        link.as_mut()?.value.get_mut_by(&cmp)
    }
    fn find_by<CompareFn>(&self, cmp: &CompareFn) -> (SequenceAlignment, BlockLink<T>)
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let (head, tail) = (self.data.head_link(), self.data.tail_link());

        if tail.as_ref().is_some_and(|node| {
            let last = node.value.upper_bound();
            last.to_ref().is_some_and(|item| cmp(item).is_lt())
        }) {
            (SequenceAlignment::UpperTail, tail.clone())
        } else if head.as_ref().is_some_and(|node| {
            let first = node.value.lower_bound();
            first.to_ref().is_some_and(|item| cmp(item).is_gt())
        }) {
            (SequenceAlignment::LowerHead, head.clone())
        } else {
            let index_bound = self
                .index
                .find_bound_by(cmp)
                .map_or((SequenceAlignment::None, NodeLink::new()), |item| {
                    item.bound
                });
            self.data
                .find_from_bound(index_bound, |item| item.locate_by(cmp))
        }
    }
    /// Like `find_by`, but returns the place in the block.
    fn find_value_by<CompareFn>(&self, cmp: &CompareFn) -> (BlockLink<T>, Result<usize, usize>)
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let (_, link) = self.find_by(cmp);
        let index = link
            .as_ref()
            .map_or(Err(0), |node| node.value.find_bound_by(cmp).raw_index());
        (link, index)
    }
    /// Inserts the value into the found block, or into a new one if there is no space.
    fn insert_at_block(
        &mut self,
        bound: (SequenceAlignment, BlockLink<T>),
        value: T,
    ) -> Result<(BlockLink<T>, usize), T> {
        let (align, mut link) = bound;
        let Some(node) = link.as_mut() else {
            return Err(value);
        };
        // The block with space for the value.
        let mut target = if !node.value.is_full() {
            link
        } else {
            let neighbour = match align {
                SequenceAlignment::None => return Err(value),
                SequenceAlignment::Equal => {
                    if node.value.find_bound(&value).align().is_equals() {
                        return Err(value);
                    }
                    let upper = node.value.split_off_upper();
                    let upper_link =
                        self.insert_block((SequenceAlignment::Upper, link.clone()), upper);
                    let is_lower = upper_link
                        .as_ref()
                        .is_some_and(|node| node.value.locate_by(|item| item.cmp(&value)).is_gt());

                    match is_lower {
                        true => link.clone(),
                        false => upper_link,
                    }
                }
                SequenceAlignment::Upper | SequenceAlignment::UpperTail => node.next.clone(),
                SequenceAlignment::Lower | SequenceAlignment::LowerHead => node.prev.clone(),
            };
            if neighbour.as_ref().is_none_or(|node| node.value.is_full()) {
                let link = self.insert_block((align, link), SequenceBlock::from(vec![value]));
                self.len += 1;
                return Ok((link, 0));
            }
            neighbour
        };
        let Some(node) = target.as_mut() else {
            return Err(value);
        };
        let index = node
            .value
            .insert(value)?
            .raw_index()
            .clone()
            .unwrap_or_default();
        self.len += 1;
        Ok((target, index))
    }
    fn insert_block(
        &mut self,
        bound: (SequenceAlignment, BlockLink<T>),
        block: SequenceBlock<T>,
    ) -> BlockLink<T> {
        let (rejected, link) = self.data.insert_at_bound(bound, block);
        debug_assert!(rejected.is_none(), "Failed to insert without data loss!");

        self.index.rebalance(
            self.data.head_link(),
            &SequenceChangeAction::Added(link.clone()),
            self.data.len(),
        );
        link
    }
    fn remove_block(&mut self, link: BlockLink<T>) -> Option<SequenceBlock<T>> {
        self.index.rebalance(
            self.data.head_link(),
            &SequenceChangeAction::Removed(link.clone()),
            self.data.len(),
        );
        self.data.remove_at_bound((SequenceAlignment::Equal, link))
    }
}
// SAFETY: The tree owns all its nodes, the links never leave it and `&self` never changes a node.
unsafe impl<T: Ord + Send> Send for SBtree<T> {}
unsafe impl<T: Ord + Sync> Sync for SBtree<T> {}
impl<T: Ord> Sequence<T> for SBtree<T> {
    type KeyType = T;
    type BoundType<'a>
        = SBtreeBound<'a, T, &'a Self>
    where
        T: 'a;
    type BoundMutType<'a>
        = SBtreeBound<'a, T, &'a mut Self>
    where
        T: 'a;

    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    fn lower_bound(&self) -> Self::BoundType<'_> {
        Self::BoundType::new(self, self.data.head_link().clone(), Ok(0))
    }
    fn lower_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        let link = self.data.head_link().clone();
        Self::BoundMutType::new(self, link, Ok(0))
    }
    fn upper_bound(&self) -> Self::BoundType<'_> {
        let (link, index) = last_value(self.data.tail_link().clone());
        Self::BoundType::new(self, link, index)
    }
    fn upper_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        let (link, index) = last_value(self.data.tail_link().clone());
        Self::BoundMutType::new(self, link, index)
    }
    fn insert(&mut self, value: T) -> Result<Self::BoundMutType<'_>, T> {
        if self.is_empty() {
            let (_, link) = self.data.insert_at_bound(
                (SequenceAlignment::None, NodeLink::new()),
                SequenceBlock::from(vec![value]),
            );
            self.len = 1;
            return Ok(Self::BoundMutType::new(self, link, Ok(0)));
        }
        let bound = self.find_by(&|item: &T| item.cmp(&value));
        let (link, index) = self.insert_at_block(bound, value)?;
        Ok(Self::BoundMutType::new(self, link, Ok(index)))
    }

    fn remove_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let (SequenceAlignment::Equal, mut link) = self.find_by(&cmp) else {
            return None;
        };
        let remove_block = link.as_ref().is_some_and(|item| item.value.len() == 1);

        let removed = if remove_block {
            self.remove_block(link)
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
            .as_ref()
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
            .as_ref()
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

    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> Self::BoundType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let (link, index) = self.find_value_by(&cmp);
        Self::BoundType::new(self, link, index)
    }
    fn find_bound_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Self::BoundMutType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let (link, index) = self.find_value_by(&cmp);
        Self::BoundMutType::new(self, link, index)
    }
    fn clear(&mut self) {
        drop(std::mem::take(self));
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

    fn found<'a>(seq: &'a SBtree<i32>, value: &i32) -> (SequenceAlignment, Option<&'a i32>) {
        let bound = seq.find_bound(value);
        (bound.align(), bound.to_ref())
    }

    mod insert {
        use super::*;
        use crate::sbtree::sequence_block::BLOCK_SIZE;

        const SIZE: i32 = BLOCK_SIZE as i32;

        fn block_sizes(seq: &SBtree<i32>) -> Vec<i32> {
            seq.blocks().iter().map(|item| item.len() as i32).collect()
        }

        #[test]
        fn test_insert() {
            let mut seq = SBtree::new();

            assert!(seq.insert(10).is_ok());
            assert_eq!(seq.lower_bound().as_ref(), Some(&10));
            assert_eq!(seq.upper_bound().as_ref(), Some(&10));
            assert_eq!(found(&seq, &5), (SequenceAlignment::LowerHead, Some(&10)));
            assert!(seq.insert(5).is_ok());
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&10));
            assert_eq!(found(&seq, &15), (SequenceAlignment::UpperTail, Some(&10)));
            assert!(seq.insert(15).is_ok());
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&15));
            assert_eq!(found(&seq, &7), (SequenceAlignment::Lower, Some(&10)));
            assert!(seq.insert(7).is_ok());
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&15));
            assert_eq!(found(&seq, &12), (SequenceAlignment::Lower, Some(&15)));
            assert!(seq.insert(12).is_ok());
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&15));
            assert_eq!(found(&seq, &10), (SequenceAlignment::Equal, Some(&10)));
            assert_eq!(seq.insert(10).err(), Some(10));
            assert_eq!(seq.len(), 5);
            assert_eq!(seq, SBtree::from(vec![5, 7, 10, 12, 15]));
        }

        #[test]
        fn test_dublicate_insert() {
            let mut seq: SBtree<i32> = [3].into_iter().collect();

            assert_eq!(seq.len(), 1);
            assert!(!seq.is_empty());
            assert_eq!(seq.lower_bound().as_ref().cloned(), Some(3));
            assert_eq!(seq.upper_bound().as_ref().cloned(), Some(3));
            assert_eq!(seq.insert(3).err(), Some(3));
            assert_eq!(seq.into_iter().collect::<Vec<i32>>(), vec![3]);
        }

        #[test]
        fn test_insert_into_full_block_keeps_order() {
            // Two blocks where the second is full and the first has free space, then a value above
            // everything. It must never be moved backward into the lower block.
            let mut seq: SBtree<i32> = (0..2 * SIZE).collect();

            for value in 0..SIZE / 2 {
                assert_eq!(seq.remove(&value), Some(value));
            }
            assert_eq!(block_sizes(&seq), [SIZE - SIZE / 2, SIZE]);

            assert!(seq.insert(2 * SIZE).is_ok());
            assert_eq!(block_sizes(&seq), [SIZE - SIZE / 2, SIZE, 1]);
            assert!(seq.into_iter().eq(SIZE / 2..=2 * SIZE));
        }

        #[test]
        fn test_insert_duplicate_into_full_block_is_rejected() {
            let mut seq: SBtree<i32> = (0..SIZE).collect();

            for duplicate in 0..SIZE {
                assert_eq!(seq.insert(duplicate).err(), Some(duplicate));
                assert_eq!(block_sizes(&seq), [SIZE]);
            }
            assert!(seq.into_iter().eq(0..SIZE));
        }

        #[test]
        fn test_insert_lands_inside_the_block_after_a_converged_scan() {
            // Without an index the list is searched from both ends. A value which belongs inside a
            // block has to end up there and not in a new block before or after it.
            for block in 0..4 {
                let first = block * SIZE * 2;
                let mut seq: SBtree<i32> = (0..4 * SIZE).map(|i| i * 2).collect();

                // Make room for one value.
                assert_eq!(seq.remove(&(first + 2)), Some(first + 2));
                assert!(seq.insert(first + 1).is_ok());
                assert_eq!(block_sizes(&seq), [SIZE; 4]);
                assert_eq!(seq.blocks()[block as usize][1], &(first + 1));
                assert!(seq.iter().is_sorted());
            }
        }

        #[test]
        fn test_insert_inside_full_block_keeps_order() {
            // The value belongs strictly inside the full second block, so the block has to split.
            for gap in 0..SIZE - 1 {
                let value = (SIZE + gap) * 2 + 1;
                let mut seq: SBtree<i32> = (0..2 * SIZE).map(|i| i * 2).collect();

                assert!(seq.insert(value).is_ok());
                assert_eq!(seq.blocks().len(), 3);
                assert_eq!(seq.len(), 2 * BLOCK_SIZE + 1);
                assert_eq!(
                    found(&seq, &value),
                    (SequenceAlignment::Equal, Some(&value))
                );
                assert!(seq.iter().is_sorted());
            }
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

            assert_eq!(empty_block.find_bound(&0).align(), SequenceAlignment::None);

            let block: SBtree<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(found(&block, &0), (SequenceAlignment::Equal, Some(&0)));
            assert_eq!(
                found(&block, &-100),
                (SequenceAlignment::LowerHead, Some(&-50))
            );
            assert_eq!(
                found(&block, &100),
                (SequenceAlignment::UpperTail, Some(&50))
            );
            assert_eq!(found(&block, &-10), (SequenceAlignment::Lower, Some(&0)));
            assert_eq!(found(&block, &10), (SequenceAlignment::Lower, Some(&50)));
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

    mod bound {
        use super::*;
        use crate::sbtree::sequence_block::BLOCK_SIZE;

        const LEN: i32 = 3 * BLOCK_SIZE as i32;

        #[test]
        fn test_walk_over_all_blocks() {
            let seq: SBtree<i32> = (0..LEN).collect();
            assert_eq!(seq.blocks().len(), 3);

            let mut bound = seq.lower_bound();
            for value in 0..LEN {
                assert_eq!(bound.align(), SequenceAlignment::Equal);
                assert_eq!(bound.as_ref(), Some(&value));
                bound = bound.next();
            }
            assert_eq!(bound.align(), SequenceAlignment::UpperTail);
            assert_eq!(bound.as_ref(), Some(&(LEN - 1)));

            bound = bound.next().prev();
            for value in (0..LEN).rev() {
                assert_eq!(bound.align(), SequenceAlignment::Equal);
                assert_eq!(bound.as_ref(), Some(&value));
                bound = bound.prev();
            }
            assert_eq!(bound.align(), SequenceAlignment::LowerHead);
            assert_eq!(bound.as_ref(), Some(&0));

            bound = bound.prev().next();
            assert_eq!(bound.align(), SequenceAlignment::Equal);
            assert_eq!(bound.as_ref(), Some(&0));
        }

        #[test]
        fn test_walk_from_a_missing_value() {
            let seq: SBtree<i32> = (0..LEN).map(|i| i * 2).collect();

            for value in 0..LEN - 1 {
                let missing = value * 2 + 1;
                let (next, prev) = (missing + 1, missing - 1);
                assert_eq!(seq.find_bound(&missing).next().as_ref(), Some(&next));
                assert_eq!(seq.find_bound(&missing).prev().as_ref(), Some(&prev));
            }
        }

        #[test]
        fn test_only_the_ends_of_the_tree_are_head_and_tail() {
            let seq: SBtree<i32> = (0..LEN).map(|i| i * 2).collect();

            assert_eq!(found(&seq, &-1), (SequenceAlignment::LowerHead, Some(&0)));
            for value in 0..LEN - 1 {
                let next = (value + 1) * 2;
                let expected = (SequenceAlignment::Lower, Some(&next));
                assert_eq!(found(&seq, &(next - 1)), expected);
            }
            let last = (LEN - 1) * 2;
            let expected = (SequenceAlignment::UpperTail, Some(&last));
            assert_eq!(found(&seq, &(last + 1)), expected);
        }

        #[test]
        fn test_empty() {
            let mut seq = SBtree::<i32>::new();

            assert_eq!(seq.lower_bound().align(), SequenceAlignment::None);
            assert_eq!(seq.upper_bound().next().prev().as_ref(), None);
            assert_eq!(seq.lower_bound_mut().pop(), None);

            let mut bound = seq.upper_bound_mut();
            assert_eq!(bound.insert(1), None);
            assert_eq!(bound.align(), SequenceAlignment::Equal);
            assert_eq!(bound.pop(), Some(1));
            assert_eq!(bound.align(), SequenceAlignment::None);
            assert!(seq.is_empty());
        }

        #[test]
        fn test_insert_returns_the_place_of_the_value() {
            let mut rng = Rng::with_seed(3);
            let mut values: Vec<i32> = (0..if cfg!(miri) { 150 } else { 2000 }).collect();
            let mut seq = SBtree::new();

            rng.shuffle(&mut values);
            for value in &values {
                let bound = seq.insert(*value).unwrap();
                assert_eq!(bound.align(), SequenceAlignment::Equal);
                assert_eq!(bound.as_ref(), Some(value));
            }

            let mut bound = seq.lower_bound_mut();
            assert_eq!(bound.insert(5), Some(5));
            assert_eq!(bound.as_ref(), Some(&0));
            assert_eq!(bound.insert(-1), None);
            assert_eq!(bound.as_ref(), Some(&-1));
        }

        #[test]
        fn test_insert_in_place() {
            // Into the gap in the middle of a block, between two blocks and at both ends.
            const GAP: i32 = 1000;
            let ascending: Vec<i32> = (1..GAP).collect();
            let descending: Vec<i32> = (1..GAP).rev().collect();
            let step = if cfg!(miri) { 40 } else { 1 };

            for start in (0..LEN).step_by(step) {
                for values in [&ascending, &descending] {
                    let mut seq: SBtree<i32> = (0..LEN).map(|i| i * GAP).collect();
                    let mut bound = seq.find_bound_mut(&(start * GAP));

                    for value in values.iter().step_by(step) {
                        let value = start * GAP + value;
                        assert_eq!(bound.insert(value), None);
                        assert_eq!(bound.insert(value), Some(value));
                        assert_eq!(bound.align(), SequenceAlignment::Equal);
                        assert_eq!(bound.as_ref(), Some(&value));
                    }
                    assert!(seq.iter().is_sorted());
                    assert_eq!(seq.iter().count(), seq.len());
                    assert_eq!(
                        seq.len(),
                        LEN as usize + values.iter().step_by(step).count()
                    );
                    assert_eq!(seq.index.validate(seq.data.head_link(), true), Ok(()));
                }
            }
        }

        #[test]
        fn test_insert_in_place_does_not_search() {
            use std::{cell::Cell, cmp::Ordering};
            thread_local!(static COUNT: Cell<usize> = const { Cell::new(0) });

            #[derive(Debug, PartialEq, Eq)]
            struct Counted(i32);
            impl Ord for Counted {
                fn cmp(&self, other: &Self) -> Ordering {
                    COUNT.set(COUNT.get() + 1);
                    self.0.cmp(&other.0)
                }
            }
            impl PartialOrd for Counted {
                fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                    Some(self.cmp(other))
                }
            }
            let mut seq: SBtree<Counted> = (0..LEN).map(|i| Counted(i * 1000)).collect();
            let mut bound = seq.find_bound_mut(&Counted(LEN / 2 * 1000));
            COUNT.set(0);

            // The first block is full and has to split, all others only compare the neighbours.
            assert_eq!(bound.insert(Counted(LEN / 2 * 1000 + 1)), None);
            for value in 2..10 {
                COUNT.set(0);
                assert_eq!(bound.insert(Counted(LEN / 2 * 1000 + value)), None);
                assert!(COUNT.get() <= 2, "{} comparisons", COUNT.get());
            }
        }

        #[test]
        fn test_random_steps_at_bound_match_model() {
            let (seeds, steps) = if cfg!(miri) {
                (0..1, 300)
            } else {
                (0..60, 1500)
            };

            for seed in seeds {
                let mut rng = Rng::with_seed(seed);
                let mut seq = SBtree::new();
                let mut model = std::collections::BTreeSet::new();
                let mut bound = seq.lower_bound_mut();

                for _ in 0..steps {
                    let current = bound.as_ref().copied().unwrap_or(0);

                    match rng.u32(0..100) {
                        0..=59 => {
                            // Mostly close to the bound, sometimes far away.
                            let value = match rng.u32(0..5) {
                                0 => rng.i32(-2000..2000),
                                _ => current + rng.i32(-4..=4),
                            };
                            assert_eq!(bound.insert(value).is_none(), model.insert(value));
                        }
                        60..=74 => {
                            let expected = bound.align().is_equals().then_some(current);
                            assert_eq!(bound.pop(), expected, "seed {seed}");
                            expected.map(|item| model.remove(&item));
                        }
                        75..=87 => bound = bound.next(),
                        _ => bound = bound.prev(),
                    }
                    assert!(bound.seq.iter().eq(model.iter()), "seed {seed}");
                    let head = bound.seq.data.head_link();
                    assert_eq!(bound.seq.index.validate(head, true), Ok(()), "seed {seed}");
                }
                assert_eq!(seq.len(), model.len());
            }
        }

        #[test]
        fn test_pop_moves_to_the_previous_value() {
            for start in [0, 1, LEN / 2, LEN - 1] {
                let mut seq: SBtree<i32> = (0..LEN).collect();
                let mut bound = seq.find_bound_mut(&start);

                for value in (0..=start).rev() {
                    assert_eq!(bound.as_ref(), Some(&value));
                    assert_eq!(bound.pop(), Some(value));
                }
                assert!(!bound.align().is_equals());
                assert_eq!(bound.pop(), None);
                assert_eq!(seq.len() as i32, LEN - start - 1);
                assert_eq!(seq.index.validate(seq.data.head_link(), true), Ok(()));
                assert!(seq.into_iter().eq(start + 1..LEN));
            }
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
                                seq.insert(value).is_ok(),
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
                        seq.lower_bound().as_ref(),
                        model.first(),
                        "seed {seed} lower_bound diverged"
                    );
                    assert_eq!(
                        seq.upper_bound().as_ref(),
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
    }

    mod index {
        use super::*;

        /// Grows a tree and then shrinks it from the upper end, validating the index throughout.
        fn assert_index_valid_while_shrinking(check_spaces: bool) {
            let mut rng = Rng::with_seed(1);
            let mut seq = SBtree::new();

            for _ in 0..if cfg!(miri) { 150 } else { 600 } {
                _ = seq.insert(rng.i32(0..4000));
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
                    assert!(seq.insert(*value).is_ok());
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
