use std::{cmp::Ordering, fmt::Debug};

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
    pub fn value_mut(&mut self) -> Option<&'_ mut T> {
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
            SequenceBound::Equal(_) => std::cmp::Ordering::Equal,
            SequenceBound::None | SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => {
                std::cmp::Ordering::Less
            }
            SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => std::cmp::Ordering::Greater,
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
            (Self::None, Self::None) => return true,
            (Self::Equal(lhs), Self::Equal(rhs))
            | (Self::Upper(lhs), Self::Upper(rhs))
            | (Self::UpperTail(lhs), Self::UpperTail(rhs))
            | (Self::Lower(lhs), Self::Lower(rhs))
            | (Self::LowerHead(lhs), Self::LowerHead(rhs)) => lhs.eq(rhs),
            (_, _) => return false,
        }
    }
}

pub trait Sequence<T: Ord>: Eq + IntoIterator<Item = T> {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool;

    fn lower_bound(&self) -> Option<&'_ T>;
    fn lower_bound_mut(&mut self) -> Option<&'_ mut T>;

    fn upper_bound(&self) -> Option<&'_ T>;
    fn upper_bound_mut(&mut self) -> Option<&'_ mut T>;

    fn insert(&mut self, value: T) -> Option<T>;
    fn remove(&mut self, value: &T) -> Option<T>;

    fn pop_lower_bound(&mut self) -> Option<T>;
    fn pop_upper_bound(&mut self) -> Option<T>;

    fn find_bound(&self, value: &T) -> SequenceBound<&T>;

    fn compare(&self, other: &Self) -> std::cmp::Ordering {
        if self.is_empty() && other.is_empty() {
            return std::cmp::Ordering::Equal;
        }
        if self.len() == other.len() && self.eq(other) {
            return std::cmp::Ordering::Equal;
        }
        let lower_cmp = self.lower_bound().cmp(&other.lower_bound());
        let upper_cmp = self.upper_bound().cmp(&other.upper_bound());

        match (lower_cmp, upper_cmp) {
            (std::cmp::Ordering::Less, std::cmp::Ordering::Less)
            | (std::cmp::Ordering::Less, std::cmp::Ordering::Equal)
            | (std::cmp::Ordering::Greater, std::cmp::Ordering::Less)
            | (std::cmp::Ordering::Equal, std::cmp::Ordering::Less) => std::cmp::Ordering::Less,
            (std::cmp::Ordering::Equal, std::cmp::Ordering::Greater)
            | (std::cmp::Ordering::Greater, std::cmp::Ordering::Equal)
            | (std::cmp::Ordering::Greater, std::cmp::Ordering::Greater)
            | (std::cmp::Ordering::Less, std::cmp::Ordering::Greater) => {
                std::cmp::Ordering::Greater
            }
            (std::cmp::Ordering::Equal, std::cmp::Ordering::Equal) => std::cmp::Ordering::Equal,
        }
    }
}
