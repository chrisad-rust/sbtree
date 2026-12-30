use std::fmt::Debug;

pub enum SequenceBound<T> {
    None,
    Equal(T),
    Upper(T),
    UpperTail(T),
    Lower(T),
    LowerHead(T),
}
impl<T> SequenceBound<T> {
    pub fn value(&self) -> Option<&'_ T> {
        match self {
            Self::None => None,
            Self::Equal(value)
            | Self::Upper(value)
            | Self::UpperTail(value)
            | Self::Lower(value)
            | Self::LowerHead(value) => Some(value),
        }
    }
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
    pub fn to_cmp_value(&self) -> std::cmp::Ordering {
        match self {
            SequenceBound::Lower(_) | SequenceBound::Upper(_) | SequenceBound::Equal(_) => {
                std::cmp::Ordering::Equal
            }
            SequenceBound::None | SequenceBound::UpperTail(_) => std::cmp::Ordering::Less,
            SequenceBound::LowerHead(_) => std::cmp::Ordering::Greater,
        }
    }
}
impl<T: Clone> Clone for SequenceBound<T> {
    fn clone(&self) -> Self {
        match self {
            SequenceBound::None => SequenceBound::None,
            SequenceBound::Equal(value) => SequenceBound::Equal(value.clone()),
            SequenceBound::Upper(value) => SequenceBound::Upper(value.clone()),
            SequenceBound::UpperTail(value) => SequenceBound::UpperTail(value.clone()),
            SequenceBound::Lower(value) => SequenceBound::Lower(value.clone()),
            SequenceBound::LowerHead(value) => SequenceBound::LowerHead(value.clone()),
        }
    }
}
impl<T: Debug> Debug for SequenceBound<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SequenceBound::None => write!(f, "SequenceBound::None"),
            SequenceBound::Equal(value) => write!(f, "SequenceBound::Equal({:?})", value),
            SequenceBound::Upper(value) => write!(f, "SequenceBound::Upper({:?})", value),
            SequenceBound::UpperTail(value) => write!(f, "SequenceBound::UpperTail({:?})", value),
            SequenceBound::Lower(value) => write!(f, "SequenceBound::Lower({:?})", value),
            SequenceBound::LowerHead(value) => write!(f, "SequenceBound::LowerHead({:?})", value),
        }
    }
}
impl<T: Eq> Eq for SequenceBound<T> {}
impl<T: PartialEq> PartialEq for SequenceBound<T> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (Self::Equal(lhs), Self::Equal(rhs))
            | (Self::Upper(lhs), Self::Upper(rhs))
            | (Self::UpperTail(lhs), Self::UpperTail(rhs))
            | (Self::Lower(lhs), Self::Lower(rhs))
            | (Self::LowerHead(lhs), Self::LowerHead(rhs)) => lhs.eq(rhs),
            (_, _) => false,
        }
    }
}

/// A sorted sequence without duplicates.
pub trait Sequence<T>: Eq + IntoIterator<Item = T> {
    type KeyType: Ord;

    fn len(&self) -> usize;
    fn is_empty(&self) -> bool;

    fn lower_bound(&self) -> Option<&'_ T>;

    fn upper_bound(&self) -> Option<&'_ T>;

    /// Returns the value again if it could not be inserted, e.g. because it already exists.
    fn insert(&mut self, value: T) -> Option<T>;
    fn remove(&mut self, value: &Self::KeyType) -> Option<T> {
        self.remove_by(|item| item.cmp(value))
    }
    /// Like `remove`, `cmp` tells how a stored value compares to the searched one.
    fn remove_by<CompareFn>(&mut self, cmp: CompareFn) -> Option<T>
    where
        CompareFn: Fn(&Self::KeyType) -> std::cmp::Ordering;

    fn pop_lower_bound(&mut self) -> Option<T>;
    fn pop_upper_bound(&mut self) -> Option<T>;

    fn find_bound(&self, value: &Self::KeyType) -> SequenceBound<&T> {
        self.find_bound_by(|item| item.cmp(value))
    }
    /// Like `find_bound`, `cmp` tells how a stored value compares to the searched one.
    fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> SequenceBound<&T>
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
