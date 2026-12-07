pub trait Sequence<T: Ord>: Eq + IntoIterator<Item = T> {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool;

    fn lower_bound(&self) -> Option<&'_ T>;
    fn upper_bound(&self) -> Option<&'_ T>;

    fn insert(&mut self, value: T) -> Option<T>;
    fn remove(&mut self, value: &T) -> Option<T>;

    fn pop_lower_bound(&mut self) -> Option<T>;
    fn pop_upper_bound(&mut self) -> Option<T>;

    fn compare(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if self.is_empty() || other.is_empty() {
            return None;
        }
        match (
            self.lower_bound(),
            self.upper_bound(),
            other.lower_bound(),
            other.upper_bound(),
        ) {
            (Some(lhs_lower), Some(lhs_upper), Some(rhs_lower), Some(rhs_upper))
                if lhs_lower.eq(rhs_lower) && lhs_upper.eq(rhs_upper) && self.eq(other) =>
            {
                Some(std::cmp::Ordering::Equal)
            }
            (Some(lhs_lower), Some(lhs_upper), Some(_), Some(rhs_upper))
                if lhs_lower.gt(rhs_upper) && lhs_upper.gt(lhs_lower) =>
            {
                Some(std::cmp::Ordering::Greater)
            }
            (Some(lhs_lower), Some(lhs_upper), Some(rhs_lower), Some(_))
                if lhs_upper.lt(rhs_lower) && lhs_lower.lt(lhs_upper) =>
            {
                Some(std::cmp::Ordering::Less)
            }
            (_, _, _, _) => None,
        }
    }
}
