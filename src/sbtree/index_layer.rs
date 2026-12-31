use std::{
    fmt::Debug,
    ops::{Add, AddAssign, Div, Shl, Sub, SubAssign},
};

use super::{link_node::NodeLink, sequence::SequenceAlignment, sequence_block::SequenceBlock};

const SIDE_SPACE_THRESHOLD: usize = 3;
const FULL_SPACE_THRESHOLD: usize = SIDE_SPACE_THRESHOLD + SIDE_SPACE_THRESHOLD;
const ENTRY_THRESHOLD: usize = FULL_SPACE_THRESHOLD + 1;
const REBALANCE_FACTOR: usize = 32;

type LinkType<T> = NodeLink<SequenceBlock<T>>;

#[derive(Debug)]
pub(super) struct IndexNodeBound<T: Ord> {
    pub index: usize,
    pub bound: (SequenceAlignment, LinkType<T>),
}

impl<T: Ord> IndexNodeBound<T> {
    #[inline(always)]
    pub fn new() -> Self {
        Self {
            index: 0,
            bound: (SequenceAlignment::None, NodeLink::new()),
        }
    }
    #[inline(always)]
    pub fn from_raw(index: usize, bound: (SequenceAlignment, LinkType<T>)) -> Self {
        Self { index, bound }
    }
    #[inline(always)]
    pub fn is_none(&self) -> bool {
        self.bound.0.is_none()
    }
    #[inline(always)]
    pub fn is_equals(&self) -> bool {
        self.bound.0.is_equals()
    }
}

pub(super) enum SequenceChangeAction<T: Ord> {
    Added(LinkType<T>),
    Removed(LinkType<T>),
}

impl<T: Ord> SequenceChangeAction<T> {
    fn to_ignore_link(&self) -> Option<&'_ LinkType<T>> {
        match self {
            SequenceChangeAction::Added(_) => None,
            SequenceChangeAction::Removed(link) => Some(link),
        }
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Side<T> {
    Left(T),
    Right(T),
}
impl<T> Side<T> {
    #[inline(always)]
    fn value(&self) -> &T {
        match self {
            Side::Left(value) | Side::Right(value) => value,
        }
    }
    #[inline(always)]
    fn value_mut(&mut self) -> &mut T {
        match self {
            Side::Left(value) | Side::Right(value) => value,
        }
    }
    #[inline(always)]
    fn take(self) -> T {
        match self {
            Side::Left(value) | Side::Right(value) => value,
        }
    }
    #[inline(always)]
    fn invert(self) -> Self {
        match self {
            Self::Left(value) => Self::Right(value),
            Self::Right(value) => Self::Left(value),
        }
    }
    #[inline(always)]
    fn map<MapFn, Output>(&self, action: MapFn) -> Side<Output>
    where
        MapFn: FnOnce(&T) -> Output,
    {
        match self {
            Self::Left(value) => Side::<Output>::Left(action(value)),
            Self::Right(value) => Side::<Output>::Right(action(value)),
        }
    }
    #[inline(always)]
    fn left_or_else<MapFn, ElseFn, Output>(&self, map: MapFn, or: ElseFn) -> Side<Output>
    where
        MapFn: FnOnce(&T) -> Output,
        ElseFn: FnOnce() -> Output,
    {
        Side::<Output>::Left(match self {
            Self::Left(value) => map(value),
            Self::Right(_) => or(),
        })
    }
    #[inline(always)]
    fn right_or_else<MapFn, ElseFn, Output>(&self, map: MapFn, or: ElseFn) -> Side<Output>
    where
        MapFn: FnOnce(&T) -> Output,
        ElseFn: FnOnce() -> Output,
    {
        Side::<Output>::Right(match self {
            Self::Right(value) => map(value),
            Self::Left(_) => or(),
        })
    }
}
impl Side<usize> {
    #[inline(always)]
    fn to_isize(self) -> Side<isize> {
        self.map(|v| *v as isize)
    }
}
impl Side<isize> {
    #[inline(always)]
    fn to_usize(self) -> Side<usize> {
        self.map(|v| *v as usize)
    }
}
impl<T: Add<T, Output = T> + Copy> Add<T> for Side<T> {
    type Output = Self;

    fn add(self, rhs: T) -> Self::Output {
        self.map(|value| value.add(rhs))
    }
}
impl<T: AddAssign> AddAssign<T> for Side<T> {
    fn add_assign(&mut self, rhs: T) {
        self.value_mut().add_assign(rhs);
    }
}
impl<T: Sub<T, Output = T> + Copy> Sub<T> for Side<T> {
    type Output = Self;

    fn sub(self, rhs: T) -> Self::Output {
        self.map(|value| value.sub(rhs))
    }
}
impl<T: SubAssign> SubAssign<T> for Side<T> {
    fn sub_assign(&mut self, rhs: T) {
        self.value_mut().sub_assign(rhs);
    }
}
impl<T: Div<T, Output = T> + Copy> Div<T> for Side<T> {
    type Output = Self;

    fn div(self, rhs: T) -> Self::Output {
        self.map(|value| value.div(rhs))
    }
}
impl<T: PartialEq> PartialEq<T> for Side<T> {
    fn eq(&self, other: &T) -> bool {
        self.value().eq(other)
    }
}
impl<T: PartialOrd> PartialOrd<T> for Side<T> {
    fn partial_cmp(&self, other: &T) -> Option<std::cmp::Ordering> {
        self.value().partial_cmp(other)
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
struct Balance<T> {
    offset: Side<T>,
    rest: T,
}
impl<T> Balance<T> {
    #[inline(always)]
    fn new(offset: Side<T>, rest: T) -> Self {
        Self { offset, rest }
    }
    #[inline(always)]
    fn left_and_right<LeftFn, RightFn>(&mut self, mut left: LeftFn, mut right: RightFn)
    where
        LeftFn: FnMut(&mut T),
        RightFn: FnMut(&mut T),
    {
        match &mut self.offset {
            Side::Left(value) => {
                left(value);
                right(&mut self.rest);
            }
            Side::Right(value) => {
                right(value);
                left(&mut self.rest);
            }
        }
    }
    #[inline(always)]
    fn left_or_rest<ActionFn, Output>(&mut self, mut action: ActionFn) -> Output
    where
        ActionFn: FnMut(&mut T) -> Output,
    {
        match &mut self.offset {
            Side::Left(value) => action(value),
            Side::Right(_) => action(&mut self.rest),
        }
    }
    #[inline(always)]
    fn right_or_rest<ActionFn, Output>(&mut self, mut action: ActionFn) -> Output
    where
        ActionFn: FnMut(&mut T) -> Output,
    {
        match &mut self.offset {
            Side::Right(value) => action(value),
            Side::Left(_) => action(&mut self.rest),
        }
    }
}
impl<T: Copy> Balance<T> {
    #[inline(always)]
    fn to_left(&self) -> Side<T> {
        self.offset.left_or_else(|value| *value, || self.rest)
    }
    #[inline(always)]
    fn to_right(&self) -> Side<T> {
        self.offset.right_or_else(|value| *value, || self.rest)
    }
}
impl<T: Add<T, Output = T> + Copy> Balance<T> {
    fn sum(&self) -> T {
        self.offset.value().add(self.rest)
    }
}
impl<T: Default> Balance<T> {
    fn with_offset(offset: Side<T>) -> Self {
        Self {
            offset,
            rest: T::default(),
        }
    }
}
impl Balance<usize> {
    #[inline(always)]
    fn half_with_rest(full_size: Side<usize>) -> Self {
        if full_size <= 0 {
            return Self::default();
        }
        let half = full_size.value().div(2usize);
        let rest = full_size.sub(half);

        Self {
            offset: rest,
            rest: half,
        }
    }
    #[inline(always)]
    fn inbalance(&self) -> usize {
        self.offset.value().abs_diff(self.rest)
    }
    #[inline(always)]
    fn to_isize(&self) -> Balance<isize> {
        Balance {
            offset: self.offset.to_isize(),
            rest: self.rest as isize,
        }
    }
}
impl Balance<isize> {
    #[inline(always)]
    fn inbalance(&self) -> usize {
        self.offset.value().abs_diff(self.rest)
    }
    #[inline(always)]
    fn to_usize(&self) -> Balance<usize> {
        Balance {
            offset: self.offset.to_usize(),
            rest: self.rest as usize,
        }
    }
}
impl<T: AddAssign + SubAssign + Copy> Balance<T> {
    #[inline(always)]
    fn step_by(&mut self, offset: Side<T>) {
        self.left_and_right(
            |lhs| match offset {
                Side::Left(v) => lhs.sub_assign(v),
                Side::Right(v) => lhs.add_assign(v),
            },
            |rhs| match offset {
                Side::Left(v) => rhs.add_assign(v),
                Side::Right(v) => rhs.sub_assign(v),
            },
        );
    }
}
impl<T: AddAssign + Copy> AddAssign for Balance<T> {
    fn add_assign(&mut self, rhs: Self) {
        self.left_and_right(
            |left| left.add_assign(rhs.to_left().take()),
            |right| right.add_assign(rhs.to_right().take()),
        );
    }
}
impl<T: SubAssign + Copy> SubAssign for Balance<T> {
    fn sub_assign(&mut self, rhs: Self) {
        self.left_and_right(
            |left| left.sub_assign(rhs.to_left().take()),
            |right| right.sub_assign(rhs.to_right().take()),
        );
    }
}
impl<T: Default> Default for Balance<T> {
    fn default() -> Self {
        Self {
            offset: Side::Left(T::default()),
            rest: T::default(),
        }
    }
}
impl<T: PartialEq> PartialEq<T> for Balance<T> {
    fn eq(&self, other: &T) -> bool {
        self.offset.eq(other) && self.rest.eq(other)
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
struct IndexLayerEntry<T: Ord> {
    link: LinkType<T>,
    space: Balance<usize>,
}
impl<T: Ord> IndexLayerEntry<T> {
    fn move_center(link: LinkType<T>, full_size: Side<usize>) -> Option<Self> {
        if link.is_empty() || full_size == 0 {
            return None;
        }
        let len_without_me = full_size.sub(1);
        let space = Balance::half_with_rest(len_without_me.invert());

        if space.offset < SIDE_SPACE_THRESHOLD || space.rest < SIDE_SPACE_THRESHOLD {
            return None;
        }
        let mut new_entry = Self { link, space };

        if !new_entry.move_link_by(None, new_entry.space.offset.invert()) {
            return None;
        }
        Some(new_entry)
    }
    fn len(&self) -> usize {
        self.space.sum() + 1
    }
    fn get_bound_by<CompareFn>(&self, cmp: CompareFn) -> (SequenceAlignment, LinkType<T>)
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let Some(node) = self.link.as_ref() else {
            return (SequenceAlignment::None, NodeLink::new());
        };
        let align = match node.value.locate_by(cmp) {
            std::cmp::Ordering::Equal => SequenceAlignment::Equal,
            std::cmp::Ordering::Greater => SequenceAlignment::Lower,
            std::cmp::Ordering::Less => SequenceAlignment::Upper,
        };
        (align, self.link.clone())
    }
    fn get_childs(&self) -> Option<(IndexLayerEntry<T>, IndexLayerEntry<T>)> {
        // The cursor block belongs to neither child, so each side starts at its neighbour.
        let left_child = IndexLayerEntry::move_center(self.link.get_prev()?, self.space.to_left())?;
        let right_child =
            IndexLayerEntry::move_center(self.link.get_next()?, self.space.to_right())?;

        Some((left_child, right_child))
    }
    fn move_link_by(&mut self, ignore_link: Option<&LinkType<T>>, offset: Side<usize>) -> bool {
        let offset_len = offset.take();

        for _ in 0..offset_len {
            let link_opt = match offset {
                Side::Left(_) => self.link.get_prev(),
                Side::Right(_) => self.link.get_next(),
            };
            let Some(mut link) = link_opt else {
                return false;
            };
            if ignore_link.is_some_and(|item| link.eq(item)) {
                let next_link_opt = match offset {
                    Side::Left(_) => link.get_prev(),
                    Side::Right(_) => link.get_next(),
                };
                let Some(next_link) = next_link_opt else {
                    return false;
                };
                link = next_link;
            }
            self.link = link;
        }
        true
    }
    // Applies only the change of adding or removing an entry in the store.
    fn apply_change(&mut self, change_action: &SequenceChangeAction<T>) -> Option<Side<bool>> {
        match change_action {
            SequenceChangeAction::Added(added_link) => {
                match (self.link.as_ref(), added_link.as_ref()) {
                    (Some(node), Some(added_node)) => match node.value.cmp(&added_node.value) {
                        std::cmp::Ordering::Less => {
                            self.space.right_or_rest(|value| value.add_assign(1));
                            Some(Side::Right(true))
                        }
                        std::cmp::Ordering::Equal => None,
                        std::cmp::Ordering::Greater => {
                            self.space.left_or_rest(|value| value.add_assign(1));
                            Some(Side::Left(true))
                        }
                    },
                    (_, _) => None,
                }
            }
            SequenceChangeAction::Removed(removed_link) => {
                match (self.link.as_ref(), removed_link.as_ref()) {
                    (Some(node), Some(removed_node)) => match node.value.cmp(&removed_node.value) {
                        std::cmp::Ordering::Less => {
                            self.space.right_or_rest(|value| value.sub_assign(1));
                            Some(Side::Right(true))
                        }
                        std::cmp::Ordering::Equal => {
                            let mut shift = self.space.offset.map(|_| 1);

                            if self.space.offset < self.space.rest {
                                shift = shift.invert();
                            }
                            if !self.move_link_by(change_action.to_ignore_link(), shift) {
                                return None;
                            };
                            match shift {
                                Side::Left(v) => {
                                    self.space.left_or_rest(|value| value.sub_assign(v))
                                }
                                Side::Right(v) => {
                                    self.space.right_or_rest(|value| value.sub_assign(v))
                                }
                            }
                            Some(shift.map(|_| true))
                        }
                        std::cmp::Ordering::Greater => {
                            self.space.left_or_rest(|value| value.sub_assign(1));
                            Some(Side::Left(true))
                        }
                    },
                    (_, _) => None,
                }
            }
        }
    }
    // Increase or descrease the space when upper structure is moving.
    fn apply_tree_change(
        &mut self,
        change: Balance<isize>,
        ignore_link: Option<&LinkType<T>>,
    ) -> Option<Balance<isize>> {
        let mut moved = Balance::with_offset(self.space.offset.map(|_| 0isize));
        let mut new_balance = self.space.to_isize();
        new_balance += change;

        if new_balance.sum() < FULL_SPACE_THRESHOLD as isize {
            return None;
        }
        if new_balance.offset < 0 || new_balance.rest < 0 {
            let mut offset = new_balance
                .offset
                .map(|_| new_balance.inbalance().div_ceil(2usize));

            if new_balance.offset < new_balance.rest {
                offset = offset.invert();
            }

            if !self.move_link_by(ignore_link, offset) {
                return None;
            }
            new_balance.step_by(offset.to_isize());
            moved.step_by(offset.to_isize());
        }
        self.space = new_balance.to_usize();
        Some(moved)
    }
    // Rebalanced and fixed min threshold by moving the cursor.
    fn rebalance(&mut self, ignore_link: Option<&LinkType<T>>) -> Option<Balance<isize>> {
        if self.len() < ENTRY_THRESHOLD {
            return None;
        }
        let inbalance = self.space.inbalance();
        let mut moved = Balance::with_offset(self.space.offset.map(|_| 0isize));
        let mut shift = 0;

        if inbalance > SIDE_SPACE_THRESHOLD.max(self.len().div_ceil(REBALANCE_FACTOR))
            || self.space.offset < SIDE_SPACE_THRESHOLD
            || self.space.rest < SIDE_SPACE_THRESHOLD
        {
            shift = inbalance;
        }
        if shift > 0 {
            let mut offset = self.space.offset.map(|_| shift.div_ceil(2usize));

            if self.space.offset < self.space.rest {
                offset = offset.invert();
            }

            if !self.move_link_by(ignore_link, offset) {
                return None;
            }
            self.space.step_by(offset);
            moved.step_by(offset.to_isize());
        }
        Some(moved)
    }
}

#[derive(Debug)]
struct RebalanceEntry {
    index: usize,
    apply_change: Side<bool>,
    apply_left_tree_change: Balance<isize>,
    apply_right_tree_change: Balance<isize>,
}
impl RebalanceEntry {
    #[must_use]
    #[inline(always)]
    fn from_data(
        index: usize,
        apply_change: Side<bool>,
        tree_change: Balance<isize>,
        prev_tree_change: Balance<isize>,
    ) -> Option<Self> {
        if apply_change.take() || tree_change != 0 || prev_tree_change != 0 {
            Some(RebalanceEntry {
                index,
                apply_change,
                apply_left_tree_change: Balance::new(
                    prev_tree_change.to_left(),
                    tree_change.to_left().take(),
                ),
                apply_right_tree_change: Balance::new(
                    prev_tree_change.to_right(),
                    tree_change.to_right().take(),
                ),
            })
        } else {
            None
        }
    }
}

type RebalanceVec = Vec<RebalanceEntry>;

#[derive(Debug, PartialEq, Eq)]
struct IndexLayer<T: Ord> {
    indices: Vec<IndexLayerEntry<T>>,
    layer: usize,
}

impl<T: Ord> IndexLayer<T> {
    fn first_layer(root: &IndexLayerEntry<T>, len: usize) -> Option<Self> {
        let total_space_len = len - 2;

        if total_space_len < (FULL_SPACE_THRESHOLD + FULL_SPACE_THRESHOLD) {
            return None;
        }
        let mut index = Self {
            indices: Vec::with_capacity(2),
            layer: 1,
        };
        let (left, right) = root.get_childs()?;

        index.indices.push(left);
        index.indices.push(right);
        Some(index)
    }
    fn next_layer(prev_layer: &IndexLayer<T>, len: usize) -> Option<Self> {
        let layer = prev_layer.layer + 1;

        if layer > (usize::BITS as usize) {
            return None;
        }
        let mut index = Self {
            indices: Vec::with_capacity(1usize.shl(layer)),
            layer,
        };
        if !index.balance_by_previous_layer(prev_layer, len) {
            return None;
        }
        Some(index)
    }
    fn spaces(&self) -> usize {
        self.indices.capacity() * 2usize
    }
    fn find_bound_by<CompareFn>(
        &self,
        prev_bound: &IndexNodeBound<T>,
        cmp: CompareFn,
    ) -> IndexNodeBound<T>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let index = match prev_bound.bound.0 {
            SequenceAlignment::None | SequenceAlignment::Equal => return IndexNodeBound::new(),
            SequenceAlignment::Upper | SequenceAlignment::UpperTail => (prev_bound.index * 2) + 1,
            SequenceAlignment::Lower | SequenceAlignment::LowerHead => prev_bound.index * 2,
        };
        IndexNodeBound::from_raw(index, self.indices[index].get_bound_by(cmp))
    }
    #[must_use]
    fn balance_by_previous_layer(&mut self, prev_layer: &IndexLayer<T>, len: usize) -> bool {
        let total_space_len = len - self.indices.len();

        if total_space_len < (self.spaces() * SIDE_SPACE_THRESHOLD) {
            return false;
        }
        self.indices.clear();

        for entry in prev_layer.indices.iter() {
            let Some((left_entry, right_entry)) = entry.get_childs() else {
                return false;
            };
            self.indices.push(left_entry);
            self.indices.push(right_entry);
        }
        true
    }
    #[must_use]
    fn rebalance<'a>(
        &'a mut self,
        prev_layer_result: RebalanceVec,
        change_action: &'a SequenceChangeAction<T>,
    ) -> Option<RebalanceVec> {
        let mut my_result = RebalanceVec::with_capacity(self.indices.len());

        for prev_entry in prev_layer_result {
            let left_child_index = prev_entry.index * 2;
            let right_child_index = left_child_index + 1;
            let childs = self.indices.get_mut(left_child_index..=right_child_index)?;
            let (left_apply_change, right_apply_change) = match prev_entry.apply_change {
                Side::Left(true) => (childs[0].apply_change(change_action)?, Side::Left(false)),
                Side::Right(true) => (Side::Right(false), childs[1].apply_change(change_action)?),
                _ => (Side::Left(false), Side::Right(false)),
            };
            let ignore_link = change_action.to_ignore_link();
            let mut left_tree_change = match prev_entry.apply_left_tree_change != 0 {
                true => childs[0]
                    .apply_tree_change(prev_entry.apply_left_tree_change.clone(), ignore_link)?,
                false => Balance::default(),
            };
            let mut right_tree_change = match prev_entry.apply_right_tree_change != 0 {
                true => childs[1]
                    .apply_tree_change(prev_entry.apply_right_tree_change.clone(), ignore_link)?,
                false => Balance::default(),
            };
            left_tree_change += childs[0].rebalance(ignore_link)?;
            right_tree_change += childs[1].rebalance(ignore_link)?;

            if let Some(left_entry) = RebalanceEntry::from_data(
                left_child_index,
                left_apply_change,
                left_tree_change,
                prev_entry.apply_left_tree_change,
            ) {
                my_result.push(left_entry);
            }
            if let Some(right_entry) = RebalanceEntry::from_data(
                right_child_index,
                right_apply_change,
                right_tree_change,
                prev_entry.apply_right_tree_change,
            ) {
                my_result.push(right_entry);
            }
        }
        Some(my_result)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct LayeredIndex<T: Ord> {
    root: Option<IndexLayerEntry<T>>,
    layers: Vec<IndexLayer<T>>,
}
impl<T: Ord> LayeredIndex<T> {
    pub fn new() -> Self {
        Self {
            root: None,
            layers: Vec::with_capacity(2),
        }
    }
    pub fn find_bound_by<CompareFn>(&self, cmp: CompareFn) -> Option<IndexNodeBound<T>>
    where
        CompareFn: Fn(&T) -> std::cmp::Ordering,
    {
        let root = self.root.as_ref()?;
        let mut found = IndexNodeBound::from_raw(0, root.get_bound_by(&cmp));

        if found.is_none() {
            return None;
        } else if found.is_equals() {
            return Some(found);
        }
        for layer in self.layers.iter() {
            let next_found = layer.find_bound_by(&found, &cmp);

            if next_found.is_none() {
                break;
            }
            found = next_found;

            if found.is_equals() {
                break;
            }
        }
        Some(found)
    }
    pub fn rebalance(
        &mut self,
        head: &LinkType<T>,
        change_action: &SequenceChangeAction<T>,
        len: usize,
    ) {
        if head.is_empty() || len == 0 {
            self.root = None;
            self.layers.clear();
            return;
        }
        if let Some(root) = self.root.as_mut() {
            let mut prev_layer_result = RebalanceVec::new();

            let Some(apply_change) = root.apply_change(change_action) else {
                self.clear();
                return;
            };
            let Some(rebalance) = root.rebalance(change_action.to_ignore_link()) else {
                self.clear();
                return;
            };
            if true.eq(apply_change.value()) || rebalance != 0 {
                prev_layer_result.push(RebalanceEntry {
                    index: 0,
                    apply_change,
                    apply_left_tree_change: Balance::new(Side::Left(0), rebalance.to_left().take()),
                    apply_right_tree_change: Balance::new(
                        Side::Right(0),
                        rebalance.to_right().take(),
                    ),
                });
            }

            for i in 0..self.layers.len() {
                if prev_layer_result.is_empty() {
                    break;
                }
                let layer = self.layers.get_mut(i).unwrap();
                let Some(layer_result) = layer.rebalance(prev_layer_result, change_action) else {
                    self.layers.splice(i.., []);
                    break;
                };
                prev_layer_result = layer_result;
            }
        }
        if matches!(change_action, SequenceChangeAction::Removed(_)) {
            return;
        }
        match self.root.as_ref() {
            Some(root) => {
                let new_layer = match self.layers.is_empty() {
                    true => IndexLayer::first_layer(root, len),
                    false => IndexLayer::next_layer(self.layers.last().unwrap(), len),
                };
                if let Some(layer) = new_layer {
                    self.layers.push(layer);
                }
            }
            None => self.root = IndexLayerEntry::move_center(head.clone(), Side::Right(len)),
        };
    }
    pub fn clear(&mut self) {
        self.root = None;
        self.layers.clear();
    }
}

#[cfg(test)]
impl<T: Ord> LayeredIndex<T> {
    pub(super) fn find_bound(&self, value: &T) -> Option<IndexNodeBound<T>> {
        self.find_bound_by(|item| item.cmp(value))
    }
    pub(super) fn from_head(head: LinkType<T>, len: usize) -> Self {
        if head.is_empty() || len == 0 {
            return Self::new();
        }
        let Some(root) = IndexLayerEntry::move_center(head.clone(), Side::Right(len)) else {
            return Self::new();
        };
        let layer_count = len.div(ENTRY_THRESHOLD).next_power_of_two().isqrt();
        let mut layers = Vec::with_capacity(layer_count);

        if let Some(first_layer) = IndexLayer::first_layer(&root, len) {
            layers.push(first_layer);

            while let Some(layer) = IndexLayer::next_layer(layers.last().unwrap(), len) {
                layers.push(layer);
            }
        }
        Self {
            root: Some(root),
            layers,
        }
    }
    /// Checks every index link against the real list. Links are compared by address only and
    /// never dereferenced, so a link to a freed block is reported instead of being read.
    pub(super) fn validate(&self, head: &LinkType<T>, check_spaces: bool) -> Result<(), String> {
        let mut nodes = Vec::new();
        let mut current = (!head.is_empty()).then(|| head.clone());

        while let Some(link) = current {
            current = link.get_next();
            nodes.push(link);
        }
        let Some(root) = self.root.as_ref() else {
            return match self.layers.is_empty() {
                true => Ok(()),
                false => Err(format!("{} layers without a root", self.layers.len())),
            };
        };
        // The blocks covered by each entry of the current layer, as `begin..end` positions.
        let mut ranges = vec![0..nodes.len()];
        let root_layer = std::slice::from_ref(root);
        let layers = self.layers.iter().map(|layer| layer.indices.as_slice());

        for (depth, entries) in std::iter::once(root_layer).chain(layers).enumerate() {
            if entries.len() != ranges.len() {
                return Err(format!("layer {depth} has {} entries", entries.len()));
            }
            let mut child_ranges = Vec::with_capacity(ranges.len() * 2);

            for (i, (entry, range)) in entries.iter().zip(ranges).enumerate() {
                let Some(position) = nodes.iter().position(|node| node.eq(&entry.link)) else {
                    return Err(format!(
                        "layer {depth} entry {i} links a block not in the list"
                    ));
                };
                if !check_spaces {
                    continue;
                }
                if !range.contains(&position) {
                    return Err(format!(
                        "layer {depth} entry {i} at {position} is outside {range:?}"
                    ));
                }
                let mut space = entry.space.clone();
                space.left_and_right(
                    |v| *v = position - range.start,
                    |v| *v = range.end - position - 1,
                );
                if entry.space != space {
                    return Err(format!(
                        "layer {depth} entry {i} records {:?}, real is {space:?}",
                        entry.space
                    ));
                }
                child_ranges.push(range.start..position);
                child_ranges.push(position + 1..range.end);
            }
            ranges = match check_spaces {
                true => child_ranges,
                false => vec![0..nodes.len(); entries.len() * 2],
            };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sbtree::SequenceList;
    use crate::sbtree::sequence::{Sequence, SequenceBound};
    use std::vec;

    fn block<T: Ord>(value: T) -> SequenceBlock<T> {
        [value].into_iter().collect()
    }

    fn create_store<T: Ord>(
        data: impl Iterator<Item = T>,
    ) -> (SequenceList<SequenceBlock<T>>, LayeredIndex<T>) {
        let mut store = SequenceList::new();

        for item in data {
            _ = store.insert(block(item));
        }
        let index = LayeredIndex::from_head(store.head_link().clone(), store.len());

        return (store, index);
    }

    fn index_to_vec<'a, T: Ord>(index: &'a LayeredIndex<T>) -> Vec<Vec<&'a T>> {
        let mut result = Vec::with_capacity(index.layers.len());

        if let Some(root) = index.root.as_ref() {
            result.push(entry_to_vec(root));
        }
        index.layers.iter().fold(result, |mut result, layer| {
            result.push(layer_to_vec(layer));
            result
        })
    }

    fn root_to_vec<'a, T: Ord>(root: Option<&'a IndexLayerEntry<T>>) -> Vec<&'a T> {
        if let Some(root) = root {
            return entry_to_vec(root);
        }
        return Vec::new();
    }

    fn layer_to_vec<'a, T: Ord>(layer: &'a IndexLayer<T>) -> Vec<&'a T> {
        layer.indices.iter().fold(
            Vec::with_capacity(layer.indices.len()),
            |mut result, item| {
                let mut items = entry_to_vec(item).clone();
                result.append(&mut items);
                return result;
            },
        )
    }

    fn entry_to_vec<'a, T: Ord>(entry: &'a IndexLayerEntry<T>) -> Vec<&'a T> {
        entry.link.as_ref().unwrap().value.to_vec()
    }

    fn add<T: Ord + Debug>(
        store: &mut SequenceList<SequenceBlock<T>>,
        index: &mut LayeredIndex<T>,
        data: impl Iterator<Item = T>,
    ) -> Vec<T> {
        let mut result = match data.size_hint().1 {
            Some(size) => Vec::with_capacity(size),
            None => Vec::new(),
        };

        for value in data {
            println!("ADD: {:?}", value);
            let layer_bound = index.find_bound(&value);
            let insert_bound = store.find_from_bound(
                layer_bound
                    .as_ref()
                    .map(|item| item.bound.clone())
                    .unwrap_or((SequenceAlignment::None, NodeLink::new())),
                |item| item.find_bound(&value).align().to_cmp_value(),
            );
            let (insert_result, new_block) = store.insert_at_bound(insert_bound, block(value));

            if let Some(block) = insert_result {
                result.push(block.into_iter().next().unwrap());
            } else {
                println!("Layer bounds {:?}", layer_bound);
                index.rebalance(
                    store.head_link(),
                    &SequenceChangeAction::Added(new_block.clone()),
                    store.len(),
                );
                println!("Index {:?} has {:?}", index, index_to_vec(index));
            }
        }
        return result;
    }

    fn remove<T: Ord + Debug>(
        store: &mut SequenceList<SequenceBlock<T>>,
        index: &mut LayeredIndex<T>,
        data: impl Iterator<Item = T>,
    ) -> Vec<T> {
        let mut result = match data.size_hint().1 {
            Some(size) => Vec::with_capacity(size),
            None => Vec::new(),
        };
        for value in data {
            println!("REMOVE: {:?}", value);
            let layer_bound = index.find_bound(&value);
            let remove_bound = store.find_from_bound(
                layer_bound
                    .as_ref()
                    .map(|item| item.bound.clone())
                    .unwrap_or((SequenceAlignment::None, NodeLink::new())),
                |item| item.find_bound(&value).align().to_cmp_value(),
            );
            let (SequenceAlignment::Equal, remove_link) = remove_bound else {
                result.push(value);
                continue;
            };
            println!("Layer bounds {:?}", layer_bound);
            index.rebalance(
                store.head_link(),
                &SequenceChangeAction::Removed(remove_link.clone()),
                store.len() - 1,
            );
            println!("Index {:?} has {:?}", index, index_to_vec(index));
            store.remove_at_bound((SequenceAlignment::Equal, remove_link));
        }
        return result;
    }

    mod build {
        use super::*;

        #[test]
        fn test_inital_balance() {
            let (_store, index) = create_store(-100..=100);
            assert_eq!(root_to_vec(index.root.as_ref()), vec![&0]);
            assert_eq!(index.layers.len(), 4);

            assert_eq!(index.layers[0].indices.len(), 2);
            assert_eq!(index.layers[0].spaces(), 4);
            assert_eq!(layer_to_vec(&index.layers[0]), vec![&-51, &51]);

            assert_eq!(index.layers[1].indices.len(), 4);
            assert_eq!(index.layers[1].spaces(), 8);
            assert_eq!(layer_to_vec(&index.layers[1]), vec![&-76, &-25, &25, &76]);

            assert_eq!(index.layers[2].indices.len(), 8);
            assert_eq!(index.layers[2].spaces(), 16);
            assert_eq!(
                layer_to_vec(&index.layers[2]),
                vec![&-89, &-63, &-38, &-12, &12, &38, &63, &89]
            );

            assert_eq!(index.layers[3].indices.len(), 16);
            assert_eq!(index.layers[3].spaces(), 32);
            assert_eq!(
                layer_to_vec(&index.layers[3]),
                vec![
                    &-95, &-82, &-70, &-57, &-45, &-31, &-19, &-6, &6, &19, &31, &45, &57, &70,
                    &82, &95
                ]
            );
        }

        #[test]
        fn test_fresh_index_counts_match_the_list() {
            for len in (0..=300).step_by(if cfg!(miri) { 100 } else { 1 }) {
                let (store, index) = create_store(0..len);
                assert_eq!(index.validate(store.head_link(), true), Ok(()), "len {len}");
            }
        }
    }

    mod rebalance {
        use super::*;

        #[test]
        fn test_fix_balance_counts_both_directions() {
            // Removing from one end makes that side too small, so the cursor steps to the other.
            for (removed, expected) in [(1, 5), (8, 4)] {
                let (mut store, mut index) = create_store(1..=8);
                // Seven blocks remain, which is exactly enough for three on each side.
                let root = index.root.as_mut().unwrap();
                root.link = store
                    .find(|item| item.find_bound(&4).align().to_cmp_value())
                    .1;
                root.space = Balance {
                    offset: Side::Right(4),
                    rest: 3,
                };
                if removed == 8 {
                    root.link = root.link.get_next().unwrap();
                    root.space = Balance {
                        offset: Side::Right(3),
                        rest: 4,
                    };
                }
                assert_eq!(remove(&mut store, &mut index, removed..=removed), vec![]);
                assert_eq!(root_to_vec(index.root.as_ref()), vec![&expected]);
                assert_eq!(index.validate(store.head_link(), true), Ok(()));
            }
        }

        #[test]
        fn test_rebalance_add() {
            let (mut store, mut index) = create_store(-1..=1);
            assert!(index.root.is_none());
            assert_eq!(index.layers.len(), 0);

            assert_eq!(add(&mut store, &mut index, -50..=-40), Vec::new());
            assert_eq!(index.layers.len(), 0);
            assert_eq!(root_to_vec(index.root.as_ref()), vec![&-45]);

            assert_eq!(add(&mut store, &mut index, 40..=50), Vec::new());
            assert_eq!(index.layers.len(), 1);

            assert_eq!(root_to_vec(index.root.as_ref()), vec![&-1]);
            assert_eq!(layer_to_vec(&index.layers[0]), vec![&-45, &43]);
        }

        #[test]
        fn test_rebalance_remove() {
            let (mut store, mut index) =
                create_store((-50..=-40).into_iter().chain(-1..=1).chain(40..=50));

            assert_eq!(index.layers.len(), 1);
            assert_eq!(root_to_vec(index.root.as_ref()), vec![&0]);
            assert_eq!(layer_to_vec(&index.layers[0]), vec![&-45, &45]);

            assert_eq!(remove(&mut store, &mut index, 40..=50), vec![]);
            assert_eq!(index.layers.len(), 0);
            assert_eq!(root_to_vec(index.root.as_ref()), vec![&-42]);

            assert_eq!(remove(&mut store, &mut index, -50..=-40), vec![]);
            assert!(index.root.is_none());
            assert_eq!(index.layers.len(), 0);
        }
    }
}
