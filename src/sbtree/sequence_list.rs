use std::{fmt::Debug, marker::PhantomData};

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
    pub fn iter(&self) -> SequenceListIter<'_, T> {
        SequenceListIter {
            forward: self.head.clone(),
            backward: self.tail.clone(),
            len: self.len,
            _list: PhantomData,
        }
    }
    pub fn iter_mut(&mut self) -> SequenceListIterMut<'_, T> {
        SequenceListIterMut {
            forward: self.head.clone(),
            backward: self.tail.clone(),
            len: self.len,
            _list: PhantomData,
        }
    }
    pub fn to_vec(&self) -> Vec<&'_ T> {
        self.iter().collect()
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
            SequenceBound::Upper(mut link) | SequenceBound::UpperTail(mut link) => {
                while let Some(node) = link.as_ref() {
                    match cmp(&node.value) {
                        std::cmp::Ordering::Less => link = node.next.clone(),
                        std::cmp::Ordering::Equal => return SequenceBound::Equal(link),
                        std::cmp::Ordering::Greater => return SequenceBound::Lower(link),
                    }
                }
                return SequenceBound::UpperTail(self.tail.clone());
            }
            SequenceBound::Lower(mut link) | SequenceBound::LowerHead(mut link) => {
                while let Some(node) = link.as_ref() {
                    match cmp(&node.value) {
                        std::cmp::Ordering::Greater => link = node.prev.clone(),
                        std::cmp::Ordering::Equal => return SequenceBound::Equal(link),
                        std::cmp::Ordering::Less => {
                            return SequenceBound::Lower(node.next.clone());
                        }
                    }
                }
                return SequenceBound::LowerHead(self.head.clone());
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
        let new_link = match bound {
            SequenceBound::None => {
                debug_assert!(self.is_empty());
                self.head = NodeLink::from(new_node);
                self.tail = self.head.clone();
                self.head.clone()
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
                node.next.clone()
            }
            SequenceBound::UpperTail(mut link) => {
                let node = link.as_mut().unwrap();
                new_node.prev = link.clone();
                node.next = NodeLink::from(new_node);
                self.tail = node.next.clone();
                node.next.clone()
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
                node.prev.clone()
            }
            SequenceBound::LowerHead(mut link) => {
                let node = link.as_mut().unwrap();
                new_node.next = link.clone();
                node.prev = NodeLink::from(new_node);
                self.head = node.prev.clone();
                node.prev.clone()
            }
        };
        self.len += 1;
        (None, new_link)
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
        None
    }
}
impl<T: Ord> Sequence<T> for SequenceList<T> {
    type KeyType = T;

    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.len == 0
    }
    fn lower_bound(&self) -> Option<&'_ T> {
        self.head.as_ref().map(|item| &item.value)
    }
    fn upper_bound(&self) -> Option<&'_ T> {
        self.tail.as_ref().map(|item| &item.value)
    }
    fn insert(&mut self, value: T) -> Option<T> {
        self.insert_at_bound(self.find(|item| item.cmp(&value)), value)
            .0
    }
    fn remove_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        self.remove_at_bound(self.find(cmp))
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
        None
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
        None
    }
    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> SequenceBound<&T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        match self.find(cmp) {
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
    fn clear(&mut self) {
        // Drops the rest if the drop of a value panics.
        struct Guard<'a, T: Ord>(&'a mut SequenceList<T>);
        impl<T: Ord> Drop for Guard<'_, T> {
            fn drop(&mut self) {
                while self.0.pop_lower_bound().is_some() {}
            }
        }
        let guard = Guard(self);
        while guard.0.pop_lower_bound().is_some() {}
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
        self.len == other.len && self.iter().eq(other.iter())
    }
}
impl<T: Ord> Ord for SequenceList<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.iter().cmp(other.iter())
    }
}
impl<T: Ord> PartialOrd for SequenceList<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<T: Ord> Drop for SequenceList<T> {
    fn drop(&mut self) {
        self.clear();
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
        seq
    }
}

pub struct SequenceListIter<'a, T: Ord> {
    forward: NodeLink<T>,
    backward: NodeLink<T>,
    // Nodes left between both ends, they must not cross.
    len: usize,
    _list: PhantomData<&'a SequenceList<T>>,
}

impl<'a, T: Ord> Iterator for SequenceListIter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let node = self.forward.as_ref()?;
        self.forward = node.next.clone();
        self.len -= 1;
        Some(&node.value)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}
impl<'a, T: Ord> DoubleEndedIterator for SequenceListIter<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let node = self.backward.as_ref()?;
        self.backward = node.prev.clone();
        self.len -= 1;
        Some(&node.value)
    }
}

pub struct SequenceListIterMut<'a, T: Ord> {
    forward: NodeLink<T>,
    backward: NodeLink<T>,
    // Nodes left between both ends, so each node is handed out only once.
    len: usize,
    _list: PhantomData<&'a mut SequenceList<T>>,
}

impl<'a, T: Ord> Iterator for SequenceListIterMut<'a, T> {
    type Item = &'a mut T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let node = self.forward.as_mut()?;
        self.forward = node.next.clone();
        self.len -= 1;
        Some(&mut node.value)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}
impl<'a, T: Ord> DoubleEndedIterator for SequenceListIterMut<'a, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        let node = self.backward.as_mut()?;
        self.backward = node.prev.clone();
        self.len -= 1;
        Some(&mut node.value)
    }
}

pub struct SequenceListIntoIter<T> {
    node: NodeLink<T>,
    len: usize,
}
impl<T> Iterator for SequenceListIntoIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        if self.len == 0 {
            return None;
        }
        if let Some(node) = self.node.take() {
            self.node = node.next;
            self.len -= 1;
            return Some(node.value);
        }
        None
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len, Some(self.len))
    }
}
impl<T> Drop for SequenceListIntoIter<T> {
    fn drop(&mut self) {
        for _ in self.by_ref() {}
    }
}
impl<T: Ord> IntoIterator for SequenceList<T> {
    type Item = T;
    type IntoIter = SequenceListIntoIter<T>;

    fn into_iter(mut self) -> Self::IntoIter {
        let node = std::mem::take(&mut self.head);
        let len = std::mem::take(&mut self.len);
        self.tail = NodeLink::new();
        SequenceListIntoIter { node, len }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    mod iter {
        use super::*;

        #[test]
        fn test_both_ends_stop_when_they_meet() {
            for len in 0..=5 {
                let list: SequenceList<i32> = (0..len).collect();

                // `front` values are taken from the front, the rest from the back.
                for front in 0..=len {
                    let mut iter = list.iter();

                    for value in 0..front {
                        assert_eq!(iter.next(), Some(&value));
                    }
                    for value in (front..len).rev() {
                        assert_eq!(iter.next_back(), Some(&value));
                    }
                    assert_eq!((iter.next(), iter.next_back()), (None, None));
                }
            }
        }
    }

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
                std::cmp::Ordering::Greater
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

    mod drop {
        use super::*;
        use std::{
            cell::Cell,
            panic::{AssertUnwindSafe, catch_unwind},
        };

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
            let mut seq = SequenceList::new();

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
