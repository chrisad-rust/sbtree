use std::fmt::Debug;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum SequenceAlignment {
    None,
    Equal,
    Upper,
    UpperTail,
    Lower,
    LowerHead,
}
impl SequenceAlignment {
    #[inline(always)]
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
    #[inline(always)]
    pub fn is_equals(&self) -> bool {
        matches!(self, Self::Equal)
    }
    #[inline(always)]
    pub fn is_before(&self) -> bool {
        matches!(self, Self::LowerHead)
    }
    #[inline(always)]
    pub fn is_after(&self) -> bool {
        matches!(self, Self::UpperTail)
    }
    #[inline(always)]
    pub fn to_cmp_value(&self) -> std::cmp::Ordering {
        match self {
            SequenceAlignment::Lower | SequenceAlignment::Upper | SequenceAlignment::Equal => {
                std::cmp::Ordering::Equal
            }
            SequenceAlignment::None | SequenceAlignment::UpperTail => std::cmp::Ordering::Less,
            SequenceAlignment::LowerHead => std::cmp::Ordering::Greater,
        }
    }
}

pub trait SequenceBound<T> {
    type SeqType: Sequence<T>;

    fn align(&self) -> SequenceAlignment;
    fn as_ref(&self) -> Option<&T>;

    /// Moves to the next value, after the last one it stays there as `UpperTail`.
    fn next(self) -> Self;
    /// Moves to the previous value, before the first one it stays there as `LowerHead`.
    fn prev(self) -> Self;
}

pub trait SequenceBoundMut<T>: SequenceBound<T> {
    /// Inserts the value at its sorted place and moves the bound to it. Nothing is searched if this
    /// is directly before or after the current value, e.g. for ascending or descending values.
    /// Returns the value again and stays if it could not be inserted, e.g. because it already exists.
    fn insert(&mut self, value: T) -> Option<T>;
    /// Removes the current value and moves the bound to the previous one.
    /// Returns `None` and stays if the bound is not `Equal`.
    fn pop(&mut self) -> Option<T>;
}

/// A sorted sequence without duplicates.
pub trait Sequence<T>: Eq + IntoIterator<Item = T> {
    type KeyType: Ord;
    type BoundType<'a>: SequenceBound<T, SeqType = Self>
    where
        Self: 'a;
    type BoundMutType<'a>: SequenceBoundMut<T, SeqType = Self>
    where
        Self: 'a;

    fn len(&self) -> usize;
    fn is_empty(&self) -> bool;

    fn lower_bound(&self) -> Self::BoundType<'_>;
    fn lower_bound_mut(&mut self) -> Self::BoundMutType<'_>;
    fn upper_bound(&self) -> Self::BoundType<'_>;
    fn upper_bound_mut(&mut self) -> Self::BoundMutType<'_>;

    /// Returns the value again if it could not be inserted, e.g. because it already exists.
    fn insert(&mut self, value: T) -> Result<Self::BoundMutType<'_>, T>;

    fn remove(&mut self, value: &Self::KeyType) -> Option<T> {
        self.remove_by(|item| item.cmp(value))
    }
    /// Like `remove`, `cmp` tells how a stored value compares to the searched one.
    fn remove_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering;

    fn pop_lower_bound(&mut self) -> Option<T>;
    fn pop_upper_bound(&mut self) -> Option<T>;

    fn find_bound(&self, value: &Self::KeyType) -> Self::BoundType<'_> {
        self.find_bound_by(|item| item.cmp(value))
    }
    fn find_bound_mut(&mut self, value: &Self::KeyType) -> Self::BoundMutType<'_> {
        self.find_bound_mut_by(|item| item.cmp(value))
    }
    /// Like `find_bound`, `cmp` tells how a stored value compares to the searched one.
    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> Self::BoundType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering;
    fn find_bound_mut_by<CompareFn>(&mut self, cmp: CompareFn) -> Self::BoundMutType<'_>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering;

    fn clear(&mut self);
}

/// Get's a view of the data structure as a non mutal sequence.
pub trait AsSequence<T> {
    type SeqType: Sequence<T>;

    fn as_seq(&self) -> &'_ Self::SeqType;
}

/// Get's a view of the data structure as a mutal sequence.
pub trait AsSequenceMut<T>: AsSequence<T> {
    fn as_seq_mut(&mut self) -> &'_ mut Self::SeqType;
}
