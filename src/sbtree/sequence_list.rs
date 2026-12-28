use std::fmt::Debug;

use super::{
    link_node::{Node, NodeLink},
    sequence::{Sequence, SequenceBound},
};

pub struct SequenceList<T: Ord> {
    head: NodeLink<T>,
    tail: NodeLink<T>,
    len: usize,
}

impl<T: Ord> SequenceList<T> {
    pub fn new() -> Self {
        Self {
            head: NodeLink::new(),
            tail: NodeLink::new(),
            len: 0,
        }
    }
    pub fn iter(&mut self) -> SequenceListIter<'_, T> {
        SequenceListIter {
            forward: self.head.clone(),
            backward: self.tail.clone(),
            list: self,
        }
    }
    pub fn to_vec(&self) -> Vec<&'_ T> {
        let mut result = Vec::with_capacity(self.len);
        let mut link = self.head.clone();

        while let Some(node) = link.as_ref() {
            result.push(&node.value);
            link = node.next.clone();
        }
        return result;
    }
    pub(super) fn head_link(&self) -> &NodeLink<T> {
        &self.head
    }
    pub(super) fn tail_link(&self) -> &NodeLink<T> {
        &self.tail
    }
    pub(super) fn find<CompareFn>(&self, cmp: CompareFn) -> SequenceBound<NodeLink<T>>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        self.find_from_bound(SequenceBound::None, cmp)
    }
    pub(super) fn find_from_bound<CompareFn>(
        &self,
        bound: SequenceBound<NodeLink<T>>,
        cmp: CompareFn,
    ) -> SequenceBound<NodeLink<T>>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        if self.is_empty() {
            return SequenceBound::None;
        }
        let (mut begin, mut end) = match bound {
            SequenceBound::None => (self.head.clone(), self.tail.clone()),
            SequenceBound::Equal(link) => return SequenceBound::Equal(link),
            SequenceBound::Upper(link) | SequenceBound::UpperTail(link) => {
                (link, self.tail.clone())
            }
            SequenceBound::Lower(link) | SequenceBound::LowerHead(link) => {
                (self.head.clone(), link)
            }
        };
        loop {
            begin = match begin.as_ref() {
                Some(node) => match cmp(&node.value) {
                    std::cmp::Ordering::Less => node.next.clone(),
                    std::cmp::Ordering::Equal => return SequenceBound::Equal(begin),
                    std::cmp::Ordering::Greater => {
                        if begin.eq(&self.head) || node.prev.is_empty() {
                            return SequenceBound::LowerHead(self.head.clone());
                        } else {
                            return SequenceBound::Lower(begin);
                        }
                    }
                },
                None => return SequenceBound::UpperTail(self.tail.clone()),
            };
            end = match end.as_ref() {
                Some(node) => match cmp(&node.value) {
                    std::cmp::Ordering::Greater => node.prev.clone(),
                    std::cmp::Ordering::Equal => return SequenceBound::Equal(end),
                    std::cmp::Ordering::Less => {
                        if end.eq(&self.tail) || node.next.is_empty() {
                            return SequenceBound::UpperTail(self.tail.clone());
                        }
                        return SequenceBound::Lower(node.next.clone());
                    }
                },
                None => return SequenceBound::LowerHead(self.head.clone()),
            };
        }
    }
    pub(super) fn insert_at_bound(
        &mut self,
        bound: SequenceBound<NodeLink<T>>,
        value: T,
    ) -> (Option<T>, NodeLink<T>) {
        let mut new_node = Node::from(value);
        let new_link;

        match bound {
            SequenceBound::None => {
                debug_assert!(self.is_empty());
                self.head = NodeLink::from(new_node);
                self.tail = self.head.clone();
                new_link = self.head.clone();
            }
            SequenceBound::Upper(mut link) => {
                let node = link.as_mut().unwrap();
                let mut rep_link = node.next.clone();

                new_node.next = rep_link.clone();
                new_node.prev = link.clone();
                node.next = NodeLink::from(new_node);

                if let Some(rep_node) = rep_link.as_mut() {
                    rep_node.prev = node.next.clone();
                } else {
                    self.tail = node.next.clone();
                }
                new_link = node.next.clone();
            }
            SequenceBound::UpperTail(mut link) => {
                let node = link.as_mut().unwrap();
                new_node.prev = link.clone();
                node.next = NodeLink::from(new_node);
                self.tail = node.next.clone();
                new_link = node.next.clone();
            }
            SequenceBound::Equal(_) => return (Some(new_node.value), NodeLink::new()),
            SequenceBound::Lower(mut link) => {
                let node = link.as_mut().unwrap();
                let mut rep_link = node.prev.clone();

                new_node.prev = rep_link.clone();
                new_node.next = link.clone();
                node.prev = NodeLink::from(new_node);

                if let Some(rep_node) = rep_link.as_mut() {
                    rep_node.next = node.prev.clone();
                } else {
                    self.head = node.prev.clone();
                }
                new_link = node.prev.clone();
            }
            SequenceBound::LowerHead(mut link) => {
                let node = link.as_mut().unwrap();
                new_node.next = link.clone();
                node.prev = NodeLink::from(new_node);
                self.head = node.prev.clone();
                new_link = node.prev.clone();
            }
        };
        self.len += 1;
        return (None, new_link);
    }
    pub(super) fn remove_at_bound(&mut self, bound: SequenceBound<NodeLink<T>>) -> Option<T> {
        if let SequenceBound::Equal(mut link) = bound {
            let mut node = link.take().unwrap();

            match (node.prev.as_mut(), node.next.as_mut()) {
                (Some(prev_node), Some(next_node)) => {
                    prev_node.next = node.next.clone();
                    next_node.prev = node.prev.clone();
                    self.len -= 1;
                }
                (Some(prev_node), None) => {
                    prev_node.next = NodeLink::new();
                    self.tail = node.prev.clone();
                    self.len -= 1;
                }
                (None, Some(next_node)) => {
                    next_node.prev = NodeLink::new();
                    self.head = node.next.clone();
                    self.len -= 1;
                }
                (None, None) => {
                    self.head = NodeLink::new();
                    self.tail = NodeLink::new();
                    self.len = 0;
                }
            };
            return Some(node.value);
        }
        return None;
    }
}
impl<T: Ord> Sequence<T> for SequenceList<T> {
    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.len == 0
    }
    fn lower_bound(&self) -> Option<&'_ T> {
        self.head.as_ref().map(|item| &item.value)
    }
    fn lower_bound_mut(&mut self) -> Option<&'_ mut T> {
        self.head.as_mut().map(|item| &mut item.value)
    }
    fn upper_bound(&self) -> Option<&'_ T> {
        self.tail.as_ref().map(|item| &item.value)
    }
    fn upper_bound_mut(&mut self) -> Option<&'_ mut T> {
        self.tail.as_mut().map(|item| &mut item.value)
    }
    fn insert(&mut self, value: T) -> Option<T> {
        self.insert_at_bound(self.find(|item| item.cmp(&value)), value)
            .0
    }
    fn remove(&mut self, value: &T) -> Option<T> {
        self.remove_at_bound(self.find(|item| item.cmp(value)))
    }
    fn pop_lower_bound(&mut self) -> Option<T> {
        if let Some(mut node) = self.head.take() {
            if node.next.is_empty() {
                self.head = NodeLink::new();
                self.tail = NodeLink::new();
                self.len = 0;
            } else {
                if let Some(next_node) = node.next.as_mut() {
                    next_node.prev = NodeLink::new();
                }
                self.head = node.next;
                self.len -= 1;
            }
            return Some(node.value);
        }
        return None;
    }
    fn pop_upper_bound(&mut self) -> Option<T> {
        if let Some(mut node) = self.tail.take() {
            if node.prev.is_empty() {
                self.head = NodeLink::new();
                self.tail = NodeLink::new();
                self.len = 0;
            } else {
                if let Some(prev_node) = node.prev.as_mut() {
                    prev_node.next = NodeLink::new();
                }
                self.tail = node.prev;
                self.len -= 1;
            }
            return Some(node.value);
        }
        return None;
    }
    fn find_bound(&self, value: &T) -> SequenceBound<&T> {
        match self.find(|item| item.cmp(value)) {
            SequenceBound::None => SequenceBound::None,
            SequenceBound::Equal(item) => item.as_ref().map_or(SequenceBound::None, |item| {
                SequenceBound::Equal(&item.value)
            }),
            SequenceBound::Upper(item) => item.as_ref().map_or(SequenceBound::None, |item| {
                SequenceBound::Upper(&item.value)
            }),
            SequenceBound::UpperTail(item) => item.as_ref().map_or(SequenceBound::None, |item| {
                SequenceBound::UpperTail(&item.value)
            }),
            SequenceBound::Lower(item) => item.as_ref().map_or(SequenceBound::None, |item| {
                SequenceBound::Lower(&item.value)
            }),
            SequenceBound::LowerHead(item) => item.as_ref().map_or(SequenceBound::None, |item| {
                SequenceBound::LowerHead(&item.value)
            }),
        }
    }
}
impl<T: Ord + Debug> Debug for SequenceList<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_vec())
    }
}
impl<T: Ord> Eq for SequenceList<T> {}
impl<T: Ord> PartialEq for SequenceList<T> {
    fn eq(&self, other: &Self) -> bool {
        if self.len.ne(&other.len) {
            return false;
        }
        if self.lower_bound().ne(&other.lower_bound())
            || self.upper_bound().ne(&other.upper_bound())
        {
            return false;
        }
        let mut lhs = self.head.clone();
        let mut rhs = other.head.clone();

        while let Some(lhs_node) = lhs.as_ref() {
            match rhs.as_ref() {
                Some(rhs_node) => {
                    if lhs_node.value.ne(&rhs_node.value) {
                        return false;
                    }
                    lhs = lhs_node.next.clone();
                    rhs = rhs_node.next.clone();
                }
                None => return false,
            };
        }
        return true;
    }
}
impl<T: Ord> Ord for SequenceList<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.compare(other)
    }
}
impl<T: Ord> PartialOrd for SequenceList<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.compare(other))
    }
}
impl<T: Ord> Drop for SequenceList<T> {
    fn drop(&mut self) {
        while self.pop_lower_bound().is_some() {}
        self.head = NodeLink::new();
        self.tail = NodeLink::new();
        self.len = 0;
    }
}
impl<T: Ord> From<Vec<T>> for SequenceList<T> {
    fn from(value: Vec<T>) -> Self {
        value.into_iter().collect()
    }
}
impl<T: Ord> FromIterator<T> for SequenceList<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut seq = SequenceList::new();
        iter.into_iter().for_each(|item| _ = seq.insert(item));
        return seq;
    }
}

pub struct SequenceListIter<'a, T: Ord> {
    list: &'a mut SequenceList<T>,
    forward: NodeLink<T>,
    backward: NodeLink<T>,
}

impl<'a, T: Ord> Iterator for SequenceListIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(node) = self.forward.as_ref() {
            self.forward = node.next.clone();
            return Some(&node.value);
        }
        return None;
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.list.len))
    }
}
impl<'a, T: Ord> DoubleEndedIterator for SequenceListIter<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if let Some(node) = self.backward.as_ref() {
            self.backward = node.prev.clone();
            return Some(&node.value);
        }
        return None;
    }
}

pub struct SequenceListIntoIter<T> {
    node: NodeLink<T>,
    len: usize,
}
impl<T> Iterator for SequenceListIntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(node) = self.node.take() {
            self.node = node.next;
            return Some(node.value);
        }
        return None;
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.len))
    }
}
impl<T> Drop for SequenceListIntoIter<T> {
    fn drop(&mut self) {
        while let Some(_) = self.next() {}
    }
}
impl<T: Ord> IntoIterator for SequenceList<T> {
    type Item = T;
    type IntoIter = SequenceListIntoIter<T>;

    fn into_iter(mut self) -> Self::IntoIter {
        let node = std::mem::replace(&mut self.head, NodeLink::new());
        let len = std::mem::replace(&mut self.len, 0);
        self.tail = NodeLink::new();
        SequenceListIntoIter { node, len }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    mod insert {
        use super::*;

        #[test]
        fn test_insert() {
            let mut seq = SequenceList::new();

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
            assert_eq!(seq, SequenceList::from(vec![5, 7, 10, 12, 15]));
        }

        #[test]
        fn test_dublicate_insert() {
            let mut seq: SequenceList<i32> = [3].into_iter().collect();

            assert_eq!(seq.len(), 1);
            assert!(!seq.is_empty());
            assert_eq!(seq.lower_bound().cloned(), Some(3));
            assert_eq!(seq.upper_bound().cloned(), Some(3));
            assert_eq!(seq.insert(3), Some(3));
            assert_eq!(seq.into_iter().collect::<Vec<i32>>(), vec![3]);
        }
    }

    mod remove {
        use super::*;

        #[test]
        fn test_remove_mid() {
            let mut seq: SequenceList<i32> = [0, 50, -50, 100, -100, 3].into_iter().collect();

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
            let mut seq: SequenceList<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(seq.pop_lower_bound(), Some(-50));
            assert_eq!(seq.pop_lower_bound(), Some(0));
            assert_eq!(seq.pop_lower_bound(), Some(50));
            assert!(seq.is_empty());
            assert_eq!(seq.into_iter().collect::<Vec<i32>>(), vec![]);
        }

        #[test]
        fn test_pop_upper_bound() {
            let mut seq: SequenceList<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(seq.pop_upper_bound(), Some(50));
            assert_eq!(seq.pop_upper_bound(), Some(0));
            assert_eq!(seq.pop_upper_bound(), Some(-50));
            assert!(seq.is_empty());
            assert_eq!(seq.into_iter().collect::<Vec<i32>>(), vec![]);
        }
    }

    mod lookup {
        use super::*;

        #[test]
        fn test_find_bound() {
            let empty_block = SequenceList::<i32>::new();

            assert_eq!(empty_block.find_bound(&0), SequenceBound::None);

            let block: SequenceList<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(block.find_bound(&0), SequenceBound::Equal(&0));
            assert_eq!(block.find_bound(&-100), SequenceBound::LowerHead(&-50));
            assert_eq!(block.find_bound(&100), SequenceBound::UpperTail(&50));
            assert_eq!(block.find_bound(&-10), SequenceBound::Lower(&0));
            // Names the entry the value sorts at-or-inside, so the slot is before 50 --
            // the same slot the old `Upper(&0)` label described.
            assert_eq!(block.find_bound(&10), SequenceBound::Lower(&50));
        }

        #[test]
        fn test_compare() {
            assert_ne!(
                SequenceList::<i32>::from(vec![1, 2, 3]),
                SequenceList::<i32>::from(vec![1, 3]),
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![7, 6, 9]),
                SequenceList::<i32>::from(vec![9, 7, 6]),
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![1, 2, 3]).cmp(&SequenceList::<i32>::from(vec![])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![1, 3])
                    .cmp(&SequenceList::<i32>::from(vec![1, 2, 3])),
                std::cmp::Ordering::Equal
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![5, 15]).cmp(&SequenceList::<i32>::from(vec![0, 10])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![5, 15])
                    .cmp(&SequenceList::<i32>::from(vec![10, 20])),
                std::cmp::Ordering::Less
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![3, 6, 9]),
                SequenceList::<i32>::from(vec![9, 3, 6])
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![3, 6, 9])
                    .cmp(&SequenceList::<i32>::from(vec![9, 3, 6])),
                std::cmp::Ordering::Equal
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![10, 15, 20])
                    .cmp(&SequenceList::<i32>::from(vec![-5, 0, 5])),
                std::cmp::Ordering::Greater
            );
            assert_eq!(
                SequenceList::<i32>::from(vec![10, 15, 20])
                    .cmp(&SequenceList::<i32>::from(vec![21, 25, 30])),
                std::cmp::Ordering::Less
            );
        }
    }
}
