use std::{fmt::Debug, marker::PhantomData};

use super::{
    link_node::{Node, NodeLink},
    sequence::{Sequence, SequenceAlignment, SequenceBound, SequenceBoundMut},
};

macro_rules! bound_impl {
    ($mode:ty) => {
        impl<'a, T: Ord> SequenceListBound<'a, T, $mode> {
            pub(super) fn new(seq: $mode, current: NodeLink<T>, align: SequenceAlignment) -> Self {
                Self {
                    seq,
                    current,
                    align,
                    _lifetime: PhantomData,
                }
            }
            pub(super) fn current_link(&self) -> NodeLink<T> {
                self.current.clone()
            }
        }
        impl<'a, T: Ord> SequenceBound<T> for SequenceListBound<'a, T, $mode> {
            type SeqType = SequenceList<T>;

            fn align(&self) -> SequenceAlignment {
                if self.seq.is_empty() || self.current.is_empty() {
                    return SequenceAlignment::None;
                }
                self.align
            }

            fn as_ref(&self) -> Option<&T> {
                self.current.as_ref().map(|item| &item.value)
            }

            fn next(mut self) -> Self {
                match self.align {
                    SequenceAlignment::None | SequenceAlignment::UpperTail => {}
                    // The bound is before the current value.
                    SequenceAlignment::Lower | SequenceAlignment::LowerHead => {
                        self.align = SequenceAlignment::Equal;
                    }
                    SequenceAlignment::Equal | SequenceAlignment::Upper => {
                        self.align = match self.current.get_next() {
                            Some(link) => {
                                self.current = link;
                                SequenceAlignment::Equal
                            }
                            None => SequenceAlignment::UpperTail,
                        };
                    }
                }
                self
            }

            fn prev(mut self) -> Self {
                match self.align {
                    SequenceAlignment::None | SequenceAlignment::LowerHead => {}
                    // The bound is after the current value.
                    SequenceAlignment::Upper | SequenceAlignment::UpperTail => {
                        self.align = SequenceAlignment::Equal;
                    }
                    SequenceAlignment::Equal | SequenceAlignment::Lower => {
                        self.align = match self.current.get_prev() {
                            Some(link) => {
                                self.current = link;
                                SequenceAlignment::Equal
                            }
                            None => SequenceAlignment::LowerHead,
                        };
                    }
                }
                self
            }
        }
    };
}

#[derive(Debug, PartialEq, Eq)]
pub struct SequenceListBound<'a, T, Seq> {
    seq: Seq,
    current: NodeLink<T>,
    align: SequenceAlignment,
    _lifetime: PhantomData<&'a Seq>,
}

bound_impl!(&'a SequenceList<T>);
bound_impl!(&'a mut SequenceList<T>);

impl<'a, T: Ord> SequenceListBound<'a, T, &'a mut SequenceList<T>> {
    pub(super) fn as_mut(&mut self) -> Option<&mut T> {
        self.current.as_mut().map(|item| &mut item.value)
    }
}
impl<'a, T: Ord> SequenceBoundMut<T> for SequenceListBound<'a, T, &'a mut SequenceList<T>> {
    fn insert(&mut self, value: T) -> Option<T> {
        if let Some(node) = self.current.as_ref() {
            let (prev, next) = (node.prev.as_ref(), node.next.as_ref());

            let align = match value.cmp(&node.value) {
                std::cmp::Ordering::Equal => return Some(value),
                std::cmp::Ordering::Less if prev.is_none_or(|item| value > item.value) => {
                    SequenceAlignment::Lower
                }
                std::cmp::Ordering::Greater if next.is_none_or(|item| value < item.value) => {
                    SequenceAlignment::Upper
                }
                _ => SequenceAlignment::None,
            };
            if !align.is_none() {
                let place = (align, self.current.clone());
                let (rejected, link) = self.seq.insert_at_bound(place, value);

                if rejected.is_none() {
                    self.align = SequenceAlignment::Equal;
                    self.current = link;
                }
                return rejected;
            }
        }
        match self.seq.insert(value) {
            Ok(new_bound) => {
                self.align = new_bound.align;
                self.current = new_bound.current;
                None
            }
            Err(value) => Some(value),
        }
    }

    fn pop(&mut self) -> Option<T> {
        if !self.align().is_equals() {
            return None;
        }
        let prev = self.current.get_prev();
        let removed = self
            .seq
            .remove_at_bound((SequenceAlignment::Equal, self.current.clone()));

        (self.align, self.current) = match prev {
            Some(link) => (SequenceAlignment::Equal, link),
            None => (SequenceAlignment::LowerHead, self.seq.head.clone()),
        };
        removed
    }
}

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
    pub(super) fn find<CompareFn>(&self, cmp: CompareFn) -> (SequenceAlignment, NodeLink<T>)
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        self.find_from_bound((SequenceAlignment::None, NodeLink::new()), cmp)
    }
    pub(super) fn find_from_bound<CompareFn>(
        &self,
        bound: (SequenceAlignment, NodeLink<T>),
        cmp: CompareFn,
    ) -> (SequenceAlignment, NodeLink<T>)
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        if self.is_empty() {
            return (SequenceAlignment::None, NodeLink::new());
        }
        let (mut begin, mut end) = match bound.0 {
            SequenceAlignment::None => (self.head.clone(), self.tail.clone()),
            SequenceAlignment::Equal => return bound,
            SequenceAlignment::Upper | SequenceAlignment::UpperTail => {
                let mut link = bound.1;

                while let Some(node) = link.as_ref() {
                    match cmp(&node.value) {
                        std::cmp::Ordering::Less => link = node.next.clone(),
                        std::cmp::Ordering::Equal => return (SequenceAlignment::Equal, link),
                        std::cmp::Ordering::Greater => return (SequenceAlignment::Lower, link),
                    }
                }
                return (SequenceAlignment::UpperTail, self.tail.clone());
            }
            SequenceAlignment::Lower | SequenceAlignment::LowerHead => {
                let mut link = bound.1;

                while let Some(node) = link.as_ref() {
                    match cmp(&node.value) {
                        std::cmp::Ordering::Greater => link = node.prev.clone(),
                        std::cmp::Ordering::Equal => return (SequenceAlignment::Equal, link),
                        std::cmp::Ordering::Less => {
                            return (SequenceAlignment::Lower, node.next.clone());
                        }
                    }
                }
                return (SequenceAlignment::LowerHead, self.head.clone());
            }
        };
        loop {
            begin = match begin.as_ref() {
                Some(node) => match cmp(&node.value) {
                    std::cmp::Ordering::Less => node.next.clone(),
                    std::cmp::Ordering::Equal => return (SequenceAlignment::Equal, begin),
                    std::cmp::Ordering::Greater => {
                        if begin.eq(&self.head) || node.prev.is_empty() {
                            return (SequenceAlignment::LowerHead, self.head.clone());
                        } else {
                            return (SequenceAlignment::Lower, begin);
                        }
                    }
                },
                None => return (SequenceAlignment::UpperTail, self.tail.clone()),
            };
            end = match end.as_ref() {
                Some(node) => match cmp(&node.value) {
                    std::cmp::Ordering::Greater => node.prev.clone(),
                    std::cmp::Ordering::Equal => return (SequenceAlignment::Equal, end),
                    std::cmp::Ordering::Less => {
                        if end.eq(&self.tail) || node.next.is_empty() {
                            return (SequenceAlignment::UpperTail, self.tail.clone());
                        }
                        return (SequenceAlignment::Lower, node.next.clone());
                    }
                },
                None => return (SequenceAlignment::LowerHead, self.head.clone()),
            };
        }
    }
    pub(super) fn insert_at_bound(
        &mut self,
        bound: (SequenceAlignment, NodeLink<T>),
        value: T,
    ) -> (Option<T>, NodeLink<T>) {
        let mut link = bound.1;
        let mut new_node = Node::from(value);
        let new_link = match bound.0 {
            SequenceAlignment::None => {
                debug_assert!(self.is_empty());
                self.head = NodeLink::from(new_node);
                self.tail = self.head.clone();
                self.head.clone()
            }
            SequenceAlignment::Upper => {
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
            SequenceAlignment::UpperTail => {
                let node = link.as_mut().unwrap();
                new_node.prev = link.clone();
                node.next = NodeLink::from(new_node);
                self.tail = node.next.clone();
                node.next.clone()
            }
            SequenceAlignment::Equal => return (Some(new_node.value), NodeLink::new()),
            SequenceAlignment::Lower => {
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
            SequenceAlignment::LowerHead => {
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
    pub(super) fn remove_at_bound(&mut self, bound: (SequenceAlignment, NodeLink<T>)) -> Option<T> {
        if SequenceAlignment::Equal != bound.0 || bound.1.is_empty() {
            return None;
        }
        let mut link = bound.1;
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
}
impl<T: Ord> Sequence<T> for SequenceList<T> {
    type KeyType = T;
    type BoundType<'a>
        = SequenceListBound<'a, T, &'a Self>
    where
        T: 'a;
    type BoundMutType<'a>
        = SequenceListBound<'a, T, &'a mut Self>
    where
        T: 'a;

    fn len(&self) -> usize {
        self.len
    }
    fn is_empty(&self) -> bool {
        self.len == 0
    }
    fn lower_bound(&self) -> Self::BoundType<'_> {
        Self::BoundType::new(self, self.head.clone(), SequenceAlignment::Equal)
    }
    fn lower_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        Self::BoundMutType::new(self, self.head.clone(), SequenceAlignment::Equal)
    }
    fn upper_bound(&self) -> Self::BoundType<'_> {
        Self::BoundType::new(self, self.tail.clone(), SequenceAlignment::Equal)
    }
    fn upper_bound_mut(&mut self) -> Self::BoundMutType<'_> {
        Self::BoundMutType::new(self, self.tail.clone(), SequenceAlignment::Equal)
    }
    fn insert(&mut self, value: T) -> Result<Self::BoundMutType<'_>, T> {
        let (insert_result, new_node) =
            self.insert_at_bound(self.find(|item| item.cmp(&value)), value);

        if let Some(value) = insert_result {
            return Err(value);
        }
        Ok(Self::BoundMutType::new(
            self,
            new_node,
            SequenceAlignment::Equal,
        ))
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
    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> Self::BoundType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let (align, link) = self.find(cmp);
        Self::BoundType::new(self, link, align)
    }
    fn find_bound_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Self::BoundMutType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering,
    {
        let (align, link) = self.find(cmp);
        Self::BoundMutType::new(self, link, align)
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

            assert_eq!(seq.insert(10).is_ok(), true);
            assert_eq!(seq.lower_bound().as_ref(), Some(&10));
            assert_eq!(seq.upper_bound().as_ref(), Some(&10));
            assert_eq!(seq.find_bound(&5).as_ref(), Some(&10));
            assert_eq!(seq.insert(5).is_ok(), true);
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&10));
            assert_eq!(seq.find_bound(&15).as_ref(), Some(&10));
            assert_eq!(seq.insert(15).is_ok(), true);
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&15));
            assert_eq!(seq.find_bound(&7).as_ref(), Some(&10));
            assert_eq!(seq.insert(7).is_ok(), true);
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&15));
            assert_eq!(seq.find_bound(&12).as_ref(), Some(&15));
            assert_eq!(seq.insert(12).is_ok(), true);
            assert_eq!(seq.lower_bound().as_ref(), Some(&5));
            assert_eq!(seq.upper_bound().as_ref(), Some(&15));
            assert_eq!(seq.find_bound(&10).as_ref(), Some(&10));
            assert_eq!(seq.insert(10).err(), Some(10));
            assert_eq!(seq.len(), 5);
            assert_eq!(seq, SequenceList::from(vec![5, 7, 10, 12, 15]));
        }

        #[test]
        fn test_dublicate_insert() {
            let mut seq: SequenceList<i32> = [3].into_iter().collect();

            assert_eq!(seq.len(), 1);
            assert!(!seq.is_empty());
            assert_eq!(seq.lower_bound().as_ref().cloned(), Some(3));
            assert_eq!(seq.upper_bound().as_ref().cloned(), Some(3));
            assert_eq!(seq.insert(3).err(), Some(3));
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
        fn test_pop_at_bound() {
            let mut seq: SequenceList<i32> = [1, 2, 3].into_iter().collect();

            let mut bound = seq.find_bound_mut(&2);

            assert_eq!(bound.pop(), Some(2));
            assert_eq!(bound.as_ref(), Some(&1));
            assert_eq!(bound.pop(), Some(1));
            assert_eq!(bound.align(), SequenceAlignment::LowerHead);
            assert_eq!(bound.as_ref(), Some(&3));
            assert_eq!(bound.pop(), None);

            let mut bound = bound.next();
            assert_eq!(bound.pop(), Some(3));
            assert_eq!(bound.align(), SequenceAlignment::None);
            assert!(seq.is_empty());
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
        fn test_walk_and_turn_at_the_ends() {
            let seq: SequenceList<i32> = [1, 2, 3].into_iter().collect();
            let place = |bound: &SequenceListBound<'_, i32, &SequenceList<i32>>| {
                (bound.align(), bound.as_ref().copied())
            };
            let mut bound = seq.lower_bound();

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
        fn test_insert_at_bound() {
            let mut seq: SequenceList<i32> = [1, 3].into_iter().collect();
            let mut bound = seq.lower_bound_mut();

            assert_eq!(bound.insert(3), Some(3));
            assert_eq!(bound.as_ref(), Some(&1));
            assert_eq!(bound.insert(2), None);
            assert_eq!(bound.as_ref(), Some(&2));
            assert_eq!(bound.next().as_ref(), Some(&3));
        }

        #[test]
        fn test_find_bound() {
            let empty_block = SequenceList::<i32>::new();

            assert_eq!(empty_block.find_bound(&0).align(), SequenceAlignment::None);

            let block: SequenceList<i32> = [0, 50, -50].into_iter().collect();

            assert_eq!(block.find_bound(&0).as_ref(), Some(&0));
            assert_eq!(block.find_bound(&-100).as_ref(), Some(&-50));
            assert_eq!(block.find_bound(&100).as_ref(), Some(&50));
            assert_eq!(block.find_bound(&-10).as_ref(), Some(&0));
            assert_eq!(block.find_bound(&10).as_ref(), Some(&50));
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
                assert!(seq.insert(Bomb(value)).is_ok());
            }
            assert!(catch_unwind(AssertUnwindSafe(|| seq.clear())).is_err());
            assert_eq!((DROPS.get(), seq.len(), seq.is_empty()), (6, 0, true));

            assert!(seq.insert(Bomb(1)).is_ok());
            assert_eq!(seq.len(), 1);
        }
    }
}
