mod index_layer;
mod link_node;
mod sequence;
mod sequence_block;
mod sequence_list;

use index_layer::{IndexLayer, IndexNodeBound, IndexRebalanceFrom};
use sequence::{Sequence, SequenceBound};
use sequence_block::SequenceBlock;
use sequence_list::{SequenceList, SequenceListIntoIter};

#[derive(Debug, PartialEq, Eq)]
pub struct SBtree<T: Ord> {
    data: SequenceList<SequenceBlock<T>>,
    index: Vec<IndexLayer<T>>,
    len: usize,
}

impl<T: Ord> SBtree<T> {
    const EMPTY_BOUND: IndexNodeBound<T> = IndexNodeBound::new();

    pub fn new() -> Self {
        Self {
            data: SequenceList::new(),
            index: Vec::new(),
            len: 0,
        }
    }
    fn find_index_bound(&self, value: &T) -> Vec<IndexNodeBound<T>> {
        let mut index_bounds = Vec::with_capacity(self.index.len());

        for layer in self.index.iter() {
            let next_index_bound =
                layer.find_bound(index_bounds.last().unwrap_or(&Self::EMPTY_BOUND), value);

            if next_index_bound.is_none() {
                break;
            }
            index_bounds.push(next_index_bound);
        }
        return index_bounds;
    }
}
impl<T: Ord> Sequence<T> for SBtree<T> {
    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    fn lower_bound(&self) -> Option<&'_ T> {
        self.data.lower_bound().and_then(|item| item.lower_bound())
    }
    fn lower_bound_mut(&mut self) -> Option<&'_ mut T> {
        self.data
            .lower_bound_mut()
            .and_then(|item| item.lower_bound_mut())
    }
    fn upper_bound(&self) -> Option<&'_ T> {
        self.data.upper_bound().and_then(|item| item.upper_bound())
    }
    fn upper_bound_mut(&mut self) -> Option<&'_ mut T> {
        self.data
            .upper_bound_mut()
            .and_then(|item| item.upper_bound_mut())
    }
    fn insert(&mut self, value: T) -> Option<T> {
        let mut index_bounds = self.find_index_bound(&value);
        let lookup_bound = match index_bounds.last() {
            Some(value) => value.bound.clone(),
            None => SequenceBound::None,
        };
        let mut data_bound =
            self.data
                .find_from_bound(lookup_bound, |item| match item.find_bound(&value) {
                    SequenceBound::None => std::cmp::Ordering::Less,
                    SequenceBound::Equal(_) => std::cmp::Ordering::Equal,
                    SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => {
                        std::cmp::Ordering::Less
                    }
                    SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => {
                        std::cmp::Ordering::Greater
                    }
                });
        let create_new_block = match &mut data_bound {
            SequenceBound::None | SequenceBound::Equal(_) => return Some(value),
            SequenceBound::Upper(link) | SequenceBound::UpperTail(link) => match link.as_mut() {
                Some(node) => match (node.value.is_full(), node.prev.as_mut()) {
                    (false, Some(_)) | (false, None) => node.value.insert(value),
                    (true, Some(prev_node)) => {
                        if prev_node.value.is_full() {
                            Some(value)
                        } else {
                            prev_node.value.insert(value)
                        }
                    }
                    (true, None) => Some(value),
                },
                None => return Some(value),
            },
            SequenceBound::Lower(link) | SequenceBound::LowerHead(link) => match link.as_mut() {
                Some(node) => match (node.value.is_full(), node.next.as_mut()) {
                    (false, Some(_)) | (false, None) => node.value.insert(value),
                    (true, Some(next_node)) => {
                        if next_node.value.is_full() {
                            Some(value)
                        } else {
                            next_node.value.insert(value)
                        }
                    }
                    (true, None) => Some(value),
                },
                None => return Some(value),
            },
        };
        if let Some(value) = create_new_block {
            let link = self
                .data
                .insert_at_bound(data_bound, SequenceBlock::from(vec![value]))
                .1;

            for i in 0..index_bounds.len() {
                if !self.index[i].rebalance(
                    IndexRebalanceFrom::Bound(index_bounds.remove(i)),
                    |_| false,
                    self.data.len() - 1,
                    self.data.len(),
                ) {
                    self.index.remove(i);
                }
            }
            let new_layer = match self.index.last() {
                Some(prev_index) => IndexLayer::next_layer(prev_index, self.data.len()),
                None => Some(IndexLayer::first_layer(link)),
            };
            if let Some(layer) = new_layer {
                self.index.push(layer);
            }
        }
        self.len += 1;
        return None;
    }

    fn remove(&mut self, value: &T) -> Option<T> {
        let mut index_bounds = self.find_index_bound(&value);
        let lookup_bound = match index_bounds.last() {
            Some(value) => value.bound.clone(),
            None => SequenceBound::None,
        };
        let data_bound =
            self.data
                .find_from_bound(lookup_bound, |item| match item.find_bound(&value) {
                    SequenceBound::None => std::cmp::Ordering::Less,
                    SequenceBound::Equal(_) => std::cmp::Ordering::Equal,
                    SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => {
                        std::cmp::Ordering::Less
                    }
                    SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => {
                        std::cmp::Ordering::Greater
                    }
                });
        let SequenceBound::Equal(mut link) = data_bound else {
            return None;
        };
        let remove_block = link.as_ref().is_some_and(|item| item.value.len() == 1);

        self.len -= 1;

        if remove_block {
            for i in 0..index_bounds.len() {
                if !self.index[i].rebalance(
                    IndexRebalanceFrom::Bound(index_bounds.remove(i)),
                    |item| link.eq(item),
                    self.data.len(),
                    self.data.len() - 1,
                ) {
                    self.index.remove(i);
                }
            }
            return self
                .data
                .remove_at_bound(SequenceBound::Equal(link))
                .and_then(|mut item| item.remove(value));
        } else {
            return link.as_mut().and_then(|item| item.value.remove(value));
        }
    }

    fn pop_lower_bound(&mut self) -> Option<T> {
        let (removed, block_empty) = match self.data.lower_bound_mut() {
            Some(block) => (block.pop_lower_bound(), block.is_empty()),
            None => (None, false),
        };
        if block_empty {
            self.data.pop_lower_bound();
        }
        if removed.is_some() {
            self.len -= 1;
        }
        return removed;
    }

    fn pop_upper_bound(&mut self) -> Option<T> {
        let (removed, block_empty) = match self.data.upper_bound_mut() {
            Some(block) => (block.pop_upper_bound(), block.is_empty()),
            None => (None, false),
        };
        if block_empty {
            self.data.pop_upper_bound();
        }
        if removed.is_some() {
            self.len -= 1;
        }
        return removed;
    }

    fn find_bound(&self, value: &T) -> SequenceBound<&T> {
        let mut index_bounds = self.find_index_bound(value);
        let lookup_bound = match index_bounds.pop() {
            Some(value) => value.bound,
            None => SequenceBound::None,
        };
        let data_bound =
            self.data
                .find_from_bound(lookup_bound, |item| match item.find_bound(value) {
                    SequenceBound::None => std::cmp::Ordering::Less,
                    SequenceBound::Equal(_) => std::cmp::Ordering::Equal,
                    SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => {
                        std::cmp::Ordering::Less
                    }
                    SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => {
                        std::cmp::Ordering::Greater
                    }
                });
        data_bound
            .value()
            .and_then(|item| item.as_ref())
            .map_or(SequenceBound::None, |item| item.value.find_bound(value))
    }
}
impl<T: Ord> IntoIterator for SBtree<T> {
    type Item = T;
    type IntoIter = SBtreeIntoIterator<T>;

    fn into_iter(self) -> Self::IntoIter {
        Self::IntoIter {
            data: self.data.into_iter(),
            data_entry: None,
        }
    }
}

pub struct SBtreeIntoIterator<T: Ord> {
    data: SequenceListIntoIter<SequenceBlock<T>>,
    data_entry: Option<<SequenceBlock<T> as IntoIterator>::IntoIter>,
}

impl<T: Ord> Iterator for SBtreeIntoIterator<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.data_entry.is_none() {
                self.data_entry = self.data.next().map(|item| item.into_iter());

                if self.data_entry.is_none() {
                    return None;
                }
            }
            match self.data_entry.as_mut().and_then(|item| item.next()) {
                Some(value) => return Some(value),
                None => {
                    self.data_entry = None;
                }
            }
        }
    }
}
