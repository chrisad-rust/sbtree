mod index_layer;
mod link_node;
mod sequence;
mod sequence_block;
mod sequence_list;

use index_layer::{LayeredIndex, SequenceChangeAction};
use sequence::{Sequence, SequenceBound};
use sequence_block::SequenceBlock;
use sequence_list::{SequenceList, SequenceListIntoIter};

#[derive(Debug, PartialEq, Eq)]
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
        let index_bound = self.index.find_bound(&value);
        let mut data_bound = self.data.find_from_bound(
            index_bound
                .map(|item| item.bound)
                .unwrap_or(SequenceBound::None),
            |item| item.find_bound(&value).to_cmp_value(),
        );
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
            let (insert_result, new_block) = self
                .data
                .insert_at_bound(data_bound, SequenceBlock::from(vec![value]));

            if let Some(block) = insert_result {
                return block.into_iter().next();
            }
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Added(new_block),
                self.data.len(),
            );
        }
        self.len += 1;
        return None;
    }

    fn remove(&mut self, value: &T) -> Option<T> {
        let index_bounds = self.index.find_bound(value);
        let data_bound = self.data.find_from_bound(
            index_bounds
                .map(|item| item.bound)
                .unwrap_or(SequenceBound::None),
            |item| item.find_bound(&value).to_cmp_value(),
        );
        let SequenceBound::Equal(mut link) = data_bound else {
            return None;
        };
        let remove_block = link.as_ref().is_some_and(|item| item.value.len() == 1);

        self.len -= 1;

        if remove_block {
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Removed(link.clone()),
                self.data.len(),
            );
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
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Removed(self.data.head_link().clone()),
                self.data.len(),
            );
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
            self.index.rebalance(
                self.data.head_link(),
                &SequenceChangeAction::Removed(self.data.tail_link().clone()),
                self.data.len(),
            );
            self.data.pop_upper_bound();
        }
        if removed.is_some() {
            self.len -= 1;
        }
        return removed;
    }

    fn find_bound(&self, value: &T) -> SequenceBound<&T> {
        let index_bounds = self.index.find_bound(value);
        let data_bound = self.data.find_from_bound(
            index_bounds
                .map(|item| item.bound)
                .unwrap_or(SequenceBound::None),
            |item| item.find_bound(value).to_cmp_value(),
        );
        data_bound
            .value()
            .and_then(|item| item.as_ref())
            .map_or(SequenceBound::None, |item| item.value.find_bound(value))
    }
}
impl<T: Ord> Ord for SBtree<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.compare(other)
    }
}
impl<T: Ord> PartialOrd for SBtree<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.compare(other))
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
        return seq;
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

#[cfg(test)]
mod tests {
    use std::vec;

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
            std::cmp::Ordering::Equal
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
