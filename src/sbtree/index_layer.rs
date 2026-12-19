use std::ops::{Div, Rem, Shl};

use crate::sbtree::sequence::Sequence;

use super::{link_node::NodeLink, sequence::SequenceBound, sequence_block::SequenceBlock};

pub const SPACE_THRESHOLD: usize = 3;

type LinkType<T> = NodeLink<SequenceBlock<T>>;

pub(super) struct IndexNodeBound<T: Ord> {
    pub index: usize,
    pub bound: SequenceBound<LinkType<T>>,
}

impl<T: Ord> IndexNodeBound<T> {
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            index: 0,
            bound: SequenceBound::None,
        }
    }
    #[inline(always)]
    pub fn from_raw(index: usize, bound: SequenceBound<LinkType<T>>) -> Self {
        Self { index, bound }
    }
    #[inline(always)]
    pub fn is_none(&self) -> bool {
        self.bound.is_none()
    }
}

pub(super) enum IndexRebalanceFrom<'a, T: Ord> {
    PrevLayer(&'a IndexLayer<T>),
    Bound(IndexNodeBound<T>),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct IndexLayer<T: Ord> {
    indices: Vec<LinkType<T>>,
    layer: usize,
}

impl<T: Ord> IndexLayer<T> {
    pub fn first_layer(link: LinkType<T>) -> Self {
        Self {
            indices: vec![link],
            layer: 0,
        }
    }
    pub fn next_layer(prev_layer: &IndexLayer<T>, len: usize) -> Option<Self> {
        let layer = prev_layer.layer + 1;

        if layer > (usize::BITS as usize) {
            return None;
        }
        let mut index = Self {
            indices: Vec::with_capacity(1usize.shl(layer)),
            layer,
        };
        if !index.rebalance(
            IndexRebalanceFrom::PrevLayer(prev_layer),
            |_| false,
            len,
            len,
        ) {
            return None;
        }
        Some(index)
    }

    pub fn layer(&self) -> usize {
        self.layer
    }
    pub fn spaces(&self) -> usize {
        self.indices.len().div_ceil(2usize) + 2usize
    }
    pub fn find_bound(&self, prev_bound: &IndexNodeBound<T>, value: &T) -> IndexNodeBound<T> {
        let index = match &prev_bound.bound {
            SequenceBound::None => {
                let mut index = None;

                for i in 0..self.indices.len() {
                    if let Some(node) = self.indices[i].as_ref() {
                        match node.value.find_bound(value) {
                            SequenceBound::None => continue,
                            SequenceBound::Equal(_)
                            | SequenceBound::Upper(_)
                            | SequenceBound::UpperTail(_) => {
                                index = Some(i);
                                break;
                            }
                            SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => {
                                index = Some(i);
                                continue;
                            }
                        }
                    }
                }
                match index {
                    Some(value) => value,
                    None => return IndexNodeBound::new(),
                }
            }
            SequenceBound::Equal(_) => return IndexNodeBound::new(),
            SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => (prev_bound.index * 2) + 1,
            SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => prev_bound.index * 2,
        };
        if let Some(node) = self.indices[index].as_ref() {
            let link = self.indices[index].clone();

            match node.value.find_bound(value) {
                SequenceBound::None => IndexNodeBound::from_raw(index, SequenceBound::None),
                SequenceBound::Equal(_) => {
                    IndexNodeBound::from_raw(index, SequenceBound::Equal(link))
                }
                SequenceBound::Lower(_) => {
                    IndexNodeBound::from_raw(index, SequenceBound::Lower(link))
                }
                SequenceBound::LowerHead(_) => {
                    IndexNodeBound::from_raw(index, SequenceBound::LowerHead(link))
                }
                SequenceBound::Upper(_) => {
                    IndexNodeBound::from_raw(index, SequenceBound::Upper(link))
                }
                SequenceBound::UpperTail(_) => {
                    IndexNodeBound::from_raw(index, SequenceBound::UpperTail(link))
                }
            }
        } else {
            IndexNodeBound::new()
        }
    }
    #[must_use]
    pub fn rebalance<IgnoreFn>(
        &mut self,
        from: IndexRebalanceFrom<'_, T>,
        ignore_link: IgnoreFn,
        old_len: usize,
        new_len: usize,
    ) -> bool
    where
        IgnoreFn: Fn(&LinkType<T>) -> bool,
    {
        if new_len < (self.spaces() * SPACE_THRESHOLD) {
            return false;
        }
        match from {
            IndexRebalanceFrom::PrevLayer(prev_layer) => {
                let link_shift = new_len.div_ceil(self.spaces()).div_ceil(2usize);

                self.indices.clear();

                for i in 0..prev_layer.indices.len() {
                    let Some((mut prev_link, mut next_link)) = prev_layer.indices[i]
                        .as_ref()
                        .map(|item| (item.prev.clone(), item.next.clone()))
                    else {
                        return false;
                    };
                    let mut prev_link_shift_iter = 1;

                    loop {
                        if !ignore_link(&prev_link) {
                            if prev_link_shift_iter == link_shift {
                                break;
                            }
                            prev_link_shift_iter += 1;
                        }
                        prev_link = prev_link
                            .as_ref()
                            .map(|item| item.prev.clone())
                            .unwrap_or(NodeLink::new());
                    }
                    let mut next_link_shift_iter = 1;

                    loop {
                        if !ignore_link(&next_link) {
                            if next_link_shift_iter == link_shift {
                                break;
                            }
                            next_link_shift_iter += 1;
                        }
                        next_link = next_link
                            .as_ref()
                            .map(|item| item.next.clone())
                            .unwrap_or(NodeLink::new());
                    }
                    if prev_link.is_empty() || next_link.is_empty() {
                        return false;
                    }
                    self.indices.push(prev_link);
                    self.indices.push(next_link);
                }
                return true;
            }
            IndexRebalanceFrom::Bound(index_bound) => {
                if self.indices.len() != self.indices.capacity() {
                    return false;
                }
                let center_index = match self.indices.len() {
                    1 => 0,
                    val if val.rem(2usize) == 0 => val.div(2usize),
                    _ => return false,
                };
                let mut shift_range = match (center_index, index_bound.index) {
                    (0, _) => 0..1,
                    (center, bound) => match center.cmp(&bound) {
                        std::cmp::Ordering::Less => center..self.indices.len(),
                        std::cmp::Ordering::Equal => match index_bound.bound {
                            SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => {
                                center..self.indices.len()
                            }
                            _ => 0..center,
                        },
                        std::cmp::Ordering::Greater => 0..center,
                    },
                };
                let (shift_up, shift_count) = match new_len.cmp(&old_len) {
                    std::cmp::Ordering::Less => (false, old_len - new_len),
                    std::cmp::Ordering::Equal => (false, 0),
                    std::cmp::Ordering::Greater => (true, new_len - old_len),
                };
                if shift_count > SPACE_THRESHOLD {
                    shift_range = 0..self.indices.len();
                }
                for i in shift_range {
                    let Some(mut link) = self.indices[i].as_ref().map(|item| match shift_up {
                        true => item.next.clone(),
                        false => item.prev.clone(),
                    }) else {
                        return false;
                    };
                    let mut link_shift_iter = 1;

                    loop {
                        if !ignore_link(&link) {
                            if link_shift_iter == shift_count {
                                break;
                            }
                            link_shift_iter += 1;
                        }
                        link = link
                            .as_ref()
                            .map(|item| match shift_up {
                                true => item.next.clone(),
                                false => item.prev.clone(),
                            })
                            .unwrap_or(NodeLink::new());
                    }
                    if link.is_empty() {
                        return false;
                    }
                    self.indices[i] = link;
                }
                return true;
            }
        };
    }
}
