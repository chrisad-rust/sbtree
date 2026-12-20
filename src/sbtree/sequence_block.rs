use super::sequence::{Sequence, SequenceBound};
use std::{fmt::Debug, mem::MaybeUninit};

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

    pub fn to_vec(&self) -> Vec<&'_ T> {
        self.values.get(0..self.len).map_or(Vec::new(), |item| {
            item.iter()
                .map(|item| unsafe { item.assume_init_ref() })
                .collect()
        })
    }

    #[inline(always)]
    fn last_index(&self) -> usize {
        self.len - 1
    }
}
impl<T: Ord> Sequence<T> for SequenceBlock<T> {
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
    fn lower_bound_mut(&mut self) -> Option<&'_ mut T> {
        if self.is_empty() {
            return None;
        }
        unsafe { Some(self.values[0].assume_init_mut()) }
    }
    fn upper_bound(&self) -> Option<&'_ T> {
        if self.is_empty() {
            return None;
        }
        unsafe { Some(self.values[self.last_index()].assume_init_ref()) }
    }
    fn upper_bound_mut(&mut self) -> Option<&'_ mut T> {
        if self.is_empty() {
            return None;
        }
        unsafe { Some(self.values[self.last_index()].assume_init_mut()) }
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
        return None;
    }
    fn remove(&mut self, value: &T) -> Option<T> {
        if self.is_empty() {
            return None;
        }
        let last = self.last_index();
        let mut start_swap = false;

        for i in 0..last {
            if !start_swap {
                start_swap = unsafe { self.values[i].assume_init_ref().eq(value) };
            }
            if start_swap {
                self.values.swap(i, i + 1);
            }
        }
        if start_swap || unsafe { self.values[last].assume_init_ref().eq(value) } {
            let hold_value = unsafe {
                std::mem::replace(&mut self.values[last], MaybeUninit::uninit()).assume_init()
            };
            self.len = last;
            return Some(hold_value);
        }
        return None;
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
        return Some(hold_value);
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
        return Some(hold_value);
    }
    fn find_bound(&self, value: &T) -> SequenceBound<&T> {
        if self.is_empty() {
            return SequenceBound::None;
        }
        let values = self.to_vec();

        match values.binary_search(&value) {
            Ok(index) => SequenceBound::Equal(values[index]),
            Err(index) => {
                if index >= self.len {
                    SequenceBound::UpperTail(values.last().unwrap())
                } else {
                    let stored_value = values[index];

                    match stored_value.cmp(value) {
                        std::cmp::Ordering::Equal => SequenceBound::Equal(stored_value),
                        std::cmp::Ordering::Greater => {
                            if index == 0 {
                                SequenceBound::LowerHead(stored_value)
                            } else {
                                SequenceBound::Lower(stored_value)
                            }
                        }
                        std::cmp::Ordering::Less => SequenceBound::Upper(stored_value),
                    }
                }
            }
        }
    }
}
impl<T: Ord> Drop for SequenceBlock<T> {
    fn drop(&mut self) {
        while self.pop_upper_bound().is_some() {}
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
        if self.len.ne(&other.len) {
            return false;
        }
        for i in 0..self.len {
            let is_ne = unsafe {
                self.values[i]
                    .assume_init_ref()
                    .ne(other.values[i].assume_init_ref())
            };
            if is_ne {
                return false;
            }
        }
        return true;
    }
}
impl<T: Ord> Ord for SequenceBlock<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.compare(other)
    }
}
impl<T: Ord> PartialOrd for SequenceBlock<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.compare(other))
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
    type IntoIter = std::iter::Map<
        std::iter::Take<std::vec::IntoIter<MaybeUninit<T>>>,
        fn(MaybeUninit<T>) -> T,
    >;

    fn into_iter(mut self) -> Self::IntoIter {
        std::mem::replace(&mut self.values, Box::new_uninit_slice(BLOCK_SIZE))
            .into_iter()
            .take(self.len)
            .map(|item| unsafe { item.assume_init() })
    }
}
impl<T: Ord> FromIterator<T> for SequenceBlock<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut block = Self::new();

        iter.into_iter().for_each(|item| _ = block.insert(item));
        return block;
    }
}

#[cfg(test)]
mod tests {
    use std::vec;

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
            SequenceBlock::<i32>::from(vec![1, 3]).cmp(&SequenceBlock::<i32>::from(vec![1, 2, 3])),
            std::cmp::Ordering::Equal
        );
        assert_eq!(
            SequenceBlock::<i32>::from(vec![5, 15]).cmp(&SequenceBlock::<i32>::from(vec![0, 10])),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            SequenceBlock::<i32>::from(vec![5, 15]).cmp(&SequenceBlock::<i32>::from(vec![10, 20])),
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
