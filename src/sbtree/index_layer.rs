use std::{
    fmt::Debug,
    ops::{Div, Shl},
};

use super::{
    link_node::NodeLink,
    sequence::{Sequence, SequenceBound},
    sequence_block::SequenceBlock,
};

const SPACE_THRESHOLD: usize = 3;
const ENTRY_THRESHOLD: usize = SPACE_THRESHOLD + SPACE_THRESHOLD + 1;

type LinkType<T> = NodeLink<SequenceBlock<T>>;

#[derive(Debug)]
pub(super) struct IndexNodeBound<T: Ord> {
    pub index: usize,
    pub bound: SequenceBound<LinkType<T>>,
}

impl<T: Ord> IndexNodeBound<T> {
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            index: 0,
            bound: SequenceBound::None,
        }
    }
    #[inline(always)]
    pub fn from_raw(index: usize, bound: SequenceBound<LinkType<T>>) -> Self {
        Self { index, bound }
    }
    #[inline(always)]
    pub fn is_none(&self) -> bool {
        self.bound.is_none()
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

#[derive(Debug, PartialEq, Eq, Clone, Default)]
struct Balance<T> {
    left: T,
    right: T,
}
impl<T: Copy> Balance<T> {
    fn new(value: T) -> Self {
        Self {
            left: value,
            right: value,
        }
    }
}
impl<T: Default> Balance<T> {
    fn new_right(value: T) -> Self {
        Self {
            left: T::default(),
            right: value,
        }
    }
    fn new_left(value: T) -> Self {
        Self {
            left: value,
            right: T::default(),
        }
    }
}
impl Balance<usize> {
    #[inline(always)]
    fn half_with_rest(value: usize, align_left: bool) -> Self {
        if value == 0 {
            return Self::default();
        }
        let half = value.div(2usize);

        if align_left {
            Self {
                left: half,
                right: value - half,
            }
        } else {
            Self {
                left: value - half,
                right: half,
            }
        }
    }
    #[inline(always)]
    fn inbalance(&self) -> usize {
        self.left.abs_diff(self.right)
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
struct IndexLayerEntry<T: Ord> {
    link: LinkType<T>,
    space: Balance<usize>,
}
impl<T: Ord> IndexLayerEntry<T> {
    fn without_shift(link: LinkType<T>, len: usize, align_left: bool) -> Option<Self> {
        if link.is_empty() && len <= 0 {
            return None;
        }
        let len_without_me = len - 1;
        let space = Balance::half_with_rest(len_without_me, align_left);

        if space.left < SPACE_THRESHOLD || space.right < SPACE_THRESHOLD {
            return None;
        }
        Some(Self { link, space })
    }
    fn left_shift(link: LinkType<T>, len: usize) -> Option<Self> {
        let Some(mut entry) = Self::without_shift(link, len, true) else {
            return None;
        };
        for _ in 0..entry.space.right {
            let Some(prev_link) = entry.link.get_prev() else {
                return None;
            };
            entry.link = prev_link;
        }
        return Some(entry);
    }
    fn right_shift(link: LinkType<T>, len: usize) -> Option<Self> {
        let Some(mut entry) = Self::without_shift(link, len, false) else {
            return None;
        };
        for _ in 0..entry.space.left {
            let Some(next_link) = entry.link.get_next() else {
                return None;
            };
            entry.link = next_link;
        }
        return Some(entry);
    }
    fn len(&self) -> usize {
        self.space.right + self.space.left + 1
    }
    fn get_bound(&self, value: &T) -> SequenceBound<LinkType<T>> {
        let Some(node) = self.link.as_ref() else {
            return SequenceBound::None;
        };
        match node.value.find_bound(value) {
            SequenceBound::None => SequenceBound::None,
            SequenceBound::Equal(_) => SequenceBound::Equal(self.link.clone()),
            SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => {
                SequenceBound::Lower(self.link.clone())
            }
            SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => {
                SequenceBound::Upper(self.link.clone())
            }
        }
    }
    fn get_childs(&self) -> Option<(IndexLayerEntry<T>, IndexLayerEntry<T>)> {
        let Some(left_child) = IndexLayerEntry::left_shift(self.link.clone(), self.space.left)
        else {
            return None;
        };
        let Some(right_child) = IndexLayerEntry::right_shift(self.link.clone(), self.space.right)
        else {
            return None;
        };
        Some((left_child, right_child))
    }
    fn move_link(&mut self, ignore_link: Option<&LinkType<T>>, left_side: bool) -> bool {
        let link_opt = match left_side {
            true => self.link.get_prev(),
            false => self.link.get_next(),
        };
        let Some(mut link) = link_opt else {
            return false;
        };
        if ignore_link.is_some_and(|item| link.eq(item)) {
            let next_link_opt = match left_side {
                true => link.get_prev(),
                false => link.get_next(),
            };
            let Some(next_link) = next_link_opt else {
                return false;
            };
            link = next_link;
        }
        self.link = link;
        return true;
    }
    fn apply_change(&mut self, change_action: &SequenceChangeAction<T>) -> Option<Balance<bool>> {
        match change_action {
            SequenceChangeAction::Added(added_link) => {
                match (self.link.as_ref(), added_link.as_ref()) {
                    (Some(node), Some(added_node)) => match node.value.cmp(&added_node.value) {
                        std::cmp::Ordering::Less => {
                            self.space.right += 1;
                            Some(Balance::new_right(true))
                        }
                        std::cmp::Ordering::Equal => return None,
                        std::cmp::Ordering::Greater => {
                            self.space.left += 1;
                            Some(Balance::new_left(true))
                        }
                    },
                    (_, _) => None,
                }
            }
            SequenceChangeAction::Removed(removed_link) => {
                let (fix_balance, left_side, or_result) =
                    match (self.link.as_ref(), removed_link.as_ref()) {
                        (Some(node), Some(removed_node)) => {
                            match node.value.cmp(&removed_node.value) {
                                std::cmp::Ordering::Less => {
                                    self.space.right -= 1;
                                    (
                                        self.space.right < SPACE_THRESHOLD,
                                        true,
                                        Balance::new_right(true),
                                    )
                                }
                                std::cmp::Ordering::Equal => {
                                    if !self.move_link(change_action.to_ignore_link(), true) {
                                        return None;
                                    };
                                    self.space.left -= 1;
                                    (
                                        self.space.left < SPACE_THRESHOLD,
                                        false,
                                        Balance::new_left(true),
                                    )
                                }
                                std::cmp::Ordering::Greater => {
                                    self.space.left -= 1;
                                    (
                                        self.space.left < SPACE_THRESHOLD,
                                        false,
                                        Balance::new_left(true),
                                    )
                                }
                            }
                        }
                        (_, _) => return None,
                    };
                if fix_balance {
                    if self.len() < ENTRY_THRESHOLD {
                        return None;
                    }
                    if !self.move_link(change_action.to_ignore_link(), left_side) {
                        return None;
                    }
                    self.space.left -= 1;
                    self.space.right += 1;
                    return Some(Balance::new(true));
                }
                return Some(or_result);
            }
        }
    }
    fn apply_new_space(
        &mut self,
        new_space: usize,
        left_side: bool,
        ignore_link: Option<&LinkType<T>>,
    ) -> Option<Balance<bool>> {
        if new_space < ENTRY_THRESHOLD {
            return None;
        }
        if left_side {
            let new_right_space = new_space - self.space.left - 1;

            if new_right_space >= SPACE_THRESHOLD {
                self.space.right = new_right_space;
                return Some(Balance::new_right(true));
            }
            let new_space = Balance::half_with_rest(new_space - 1, left_side);

            if new_space.left < SPACE_THRESHOLD || new_space.right < SPACE_THRESHOLD {
                return None;
            }
            let shift = self.space.left.abs_diff(new_space.left);

            for _ in 0..shift {
                if !self.move_link(ignore_link, left_side) {
                    return None;
                }
            }
            self.space = new_space;
            return Some(Balance::new(true));
        } else {
            let new_left_space = new_space - self.space.right - 1;

            if new_left_space >= SPACE_THRESHOLD {
                self.space.left = new_left_space;
                return Some(Balance::new_left(true));
            }
            let new_space = Balance::half_with_rest(new_space - 1, left_side);

            if new_space.left < SPACE_THRESHOLD || new_space.right < SPACE_THRESHOLD {
                return None;
            }
            let shift = self.space.right.abs_diff(new_space.right);

            for _ in 0..shift {
                if !self.move_link(ignore_link, left_side) {
                    return None;
                }
            }
            self.space = new_space;
            return Some(Balance::new(true));
        }
    }
    fn rebalance(&mut self, ignore_link: Option<&LinkType<T>>) -> Option<bool> {
        let mut moved = false;

        if self.space.inbalance() > SPACE_THRESHOLD {
            while self.space.inbalance() > 1 {
                match self.space.left.cmp(&self.space.right) {
                    std::cmp::Ordering::Less => {
                        if !self.move_link(ignore_link, false) {
                            return None;
                        }
                        self.space.left += 1;
                        self.space.right -= 1;
                        moved = true;
                    }
                    std::cmp::Ordering::Equal => break,
                    std::cmp::Ordering::Greater => {
                        if !self.move_link(ignore_link, true) {
                            return None;
                        }
                        self.space.left -= 1;
                        self.space.right += 1;
                        moved = true;
                    }
                };
            }
        }
        return Some(moved);
    }
}

#[derive(Debug)]
struct RebalanceEntry {
    index: usize,
    space: Balance<usize>,
    apply_change: Balance<bool>,
    apply_new_space: Balance<bool>,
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

        if total_space_len < (4 * SPACE_THRESHOLD) {
            return None;
        }
        let mut index = Self {
            indices: Vec::with_capacity(2),
            layer: 1,
        };
        let Some((left, right)) = root.get_childs() else {
            return None;
        };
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

    fn len(&self) -> usize {
        self.indices.len()
    }
    fn spaces(&self) -> usize {
        self.indices.capacity() * 2usize
    }
    fn find_bound(&self, prev_bound: &IndexNodeBound<T>, value: &T) -> IndexNodeBound<T> {
        let index = match &prev_bound.bound {
            SequenceBound::None | SequenceBound::Equal(_) => return IndexNodeBound::new(),
            SequenceBound::Upper(_) | SequenceBound::UpperTail(_) => (prev_bound.index * 2) + 1,
            SequenceBound::Lower(_) | SequenceBound::LowerHead(_) => prev_bound.index * 2,
        };
        IndexNodeBound::from_raw(index, self.indices[index].get_bound(value))
    }
    #[must_use]
    fn balance_by_previous_layer(&mut self, prev_layer: &IndexLayer<T>, len: usize) -> bool {
        let total_space_len = len - self.indices.len();

        if total_space_len < (self.spaces() * SPACE_THRESHOLD) {
            return false;
        }
        self.indices.clear();

        for i in 0..prev_layer.indices.len() {
            let Some((left_entry, right_entry)) = prev_layer.indices[i].get_childs() else {
                return false;
            };
            self.indices.push(left_entry);
            self.indices.push(right_entry);
        }
        return true;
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
            let Some(childs) = self.indices.get_mut(left_child_index..=right_child_index) else {
                return None;
            };
            let left_apply_change = match prev_entry.apply_change.left {
                true => {
                    let Some(apply_change) = childs[0].apply_change(change_action) else {
                        return None;
                    };
                    apply_change
                }
                false => Balance::default(),
            };
            let right_apply_change = match prev_entry.apply_change.right {
                true => {
                    let Some(apply_change) = childs[1].apply_change(change_action) else {
                        return None;
                    };
                    apply_change
                }
                false => Balance::default(),
            };
            let ignore_link = change_action.to_ignore_link();
            let mut left_new_space = match prev_entry.apply_new_space.left {
                true => {
                    let Some(new_space) =
                        childs[0].apply_new_space(prev_entry.space.left, true, ignore_link.clone())
                    else {
                        return None;
                    };
                    new_space
                }
                false => Balance::default(),
            };
            let mut right_new_space = match prev_entry.apply_new_space.right {
                true => {
                    let Some(new_space) = childs[1].apply_new_space(
                        prev_entry.space.right,
                        false,
                        ignore_link.clone(),
                    ) else {
                        return None;
                    };
                    new_space
                }
                false => Balance::default(),
            };
            let Some(left_rebalance) = childs[0].rebalance(ignore_link.clone()) else {
                return None;
            };
            let Some(right_rebalance) = childs[1].rebalance(ignore_link) else {
                return None;
            };
            if left_rebalance {
                left_new_space = Balance::new(true);
            }
            if right_rebalance {
                right_new_space = Balance::new(true);
            }

            if left_apply_change.left
                || left_apply_change.right
                || left_new_space.left
                || left_new_space.right
            {
                my_result.push(RebalanceEntry {
                    index: left_child_index,
                    space: childs[0].space.clone(),
                    apply_change: left_apply_change,
                    apply_new_space: left_new_space,
                });
            }
            if right_apply_change.left
                || right_apply_change.right
                || right_new_space.left
                || right_new_space.right
            {
                my_result.push(RebalanceEntry {
                    index: right_child_index,
                    space: childs[1].space.clone(),
                    apply_change: right_apply_change,
                    apply_new_space: right_new_space,
                });
            }
        }
        return Some(my_result);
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
    pub fn from_head(head: LinkType<T>, len: usize) -> Self {
        if head.is_empty() || len <= 0 {
            return Self::new();
        }
        let Some(root) = IndexLayerEntry::right_shift(head.clone(), len) else {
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
        return Self {
            root: Some(root),
            layers,
        };
    }
    pub fn find_bound(&self, value: &T) -> Option<IndexNodeBound<T>> {
        let Some(root) = self.root.as_ref() else {
            return None;
        };
        let mut found = IndexNodeBound::from_raw(0, root.get_bound(value));

        if found.is_none() {
            return None;
        }

        for layer in self.layers.iter() {
            let next_found = layer.find_bound(&found, value);

            if next_found.is_none() {
                break;
            }
            found = next_found;
        }
        return Some(found);
    }
    pub fn rebalance(
        &mut self,
        head: &LinkType<T>,
        change_action: &SequenceChangeAction<T>,
        len: usize,
    ) {
        if head.is_empty() || len <= 0 {
            self.root = None;
            self.layers.clear();
            return;
        }
        if let Some(root) = self.root.as_mut() {
            let mut prev_layer_result = RebalanceVec::new();

            let Some(apply_change) = root.apply_change(change_action) else {
                self.root = None;
                return;
            };
            let Some(rebalance) = root.rebalance(change_action.to_ignore_link()) else {
                self.root = None;
                return;
            };
            if apply_change.left || apply_change.right || rebalance {
                prev_layer_result.push(RebalanceEntry {
                    index: 0,
                    space: root.space.clone(),
                    apply_change,
                    apply_new_space: Balance::new(rebalance),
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
            None => self.root = IndexLayerEntry::right_shift(head.clone(), len),
        };
    }
}

#[cfg(test)]
mod tests {
    use std::vec;

    use super::*;
    use crate::sbtree::SequenceList;

    fn block<T: Ord>(value: T) -> SequenceBlock<T> {
        [value].into_iter().collect()
    }
    fn create_store<T: Ord>(
        data: impl Iterator<Item = T>,
    ) -> (SequenceList<SequenceBlock<T>>, LayeredIndex<T>) {
        let mut store = SequenceList::new();

        for item in data {
            store.insert(block(item));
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
                    .unwrap_or(SequenceBound::None),
                |item| item.find_bound(&value).to_cmp_value(),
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
                    .unwrap_or(SequenceBound::None),
                |item| item.find_bound(&value).to_cmp_value(),
            );
            let SequenceBound::Equal(remove_link) = remove_bound else {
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
            store.remove_at_bound(SequenceBound::Equal(remove_link));
        }
        return result;
    }

    #[test]
    fn test_inital_balance() {
        let (_store, index) = create_store(-100..=100);
        assert_eq!(root_to_vec(index.root.as_ref()), vec![&0]);
        assert_eq!(index.layers.len(), 4);

        assert_eq!(index.layers[0].indices.len(), 2);
        assert_eq!(index.layers[0].spaces(), 4);
        assert_eq!(layer_to_vec(&index.layers[0]), vec![&-50, &50]);

        assert_eq!(index.layers[1].indices.len(), 4);
        assert_eq!(index.layers[1].spaces(), 8);
        assert_eq!(layer_to_vec(&index.layers[1]), vec![&-74, &-25, &25, &74]);

        assert_eq!(index.layers[2].indices.len(), 8);
        assert_eq!(index.layers[2].spaces(), 16);
        assert_eq!(
            layer_to_vec(&index.layers[2]),
            vec![&-86, &-62, &-37, &-13, &13, &37, &62, &86]
        );

        assert_eq!(index.layers[3].indices.len(), 16);
        assert_eq!(index.layers[3].spaces(), 32);
        assert_eq!(
            layer_to_vec(&index.layers[3]),
            vec![
                &-91, &-80, &-68, &-57, &-43, &-31, &-19, &-8, &8, &19, &31, &43, &57, &68, &80,
                &91
            ]
        );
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
        assert_eq!(layer_to_vec(&index.layers[0]), vec![&-44, &42]);
    }

    #[test]
    fn test_rebalance_remove() {
        let (mut store, mut index) =
            create_store((-50..=-40).into_iter().chain(-1..=1).chain(40..=50));

        assert_eq!(index.layers.len(), 1);
        assert_eq!(root_to_vec(index.root.as_ref()), vec![&0]);
        assert_eq!(layer_to_vec(&index.layers[0]), vec![&-44, &44]);

        assert_eq!(remove(&mut store, &mut index, 40..=50), vec![]);
        assert_eq!(index.layers.len(), 0);
        assert_eq!(root_to_vec(index.root.as_ref()), vec![&-42]);

        assert_eq!(remove(&mut store, &mut index, -50..=-40), vec![]);
        assert!(index.root.is_none());
        assert_eq!(index.layers.len(), 0);
    }
}
