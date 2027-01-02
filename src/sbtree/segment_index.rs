use std::{cmp::Ordering, ops::Range};

use super::{
    link_node::Link,
    sequence::{Sequence, SequenceAlignment, SequenceBound, SequenceBoundMut},
    sequence_block::{SequenceBlock, SequenceBlockBound},
};

/// Values per entry.
const INDEX_SIZE: usize = 11;
/// An entry with fewer values borrows from a neighbour or merges with it. Only the first and the
/// last entry of a layer can have fewer, see `split`.
const MIN_LEN: usize = (INDEX_SIZE - 1) / 2;

type Values<T, SegmentLink> = SequenceBlock<IndexValue<T, SegmentLink>, INDEX_SIZE>;
type ValuesBoundMut<'a, T, SegmentLink> = SequenceBlockBound<'a, &'a mut Values<T, SegmentLink>>;

/// A value together with the segment directly before it. Ordered by the value only.
#[derive(Debug)]
struct IndexValue<T: Ord, SegmentLink> {
    value: T,
    related_seg: SegmentLink,
    /// Everything smaller, down to the previous value. Empty in the lowest layer.
    lower_child: EntryLink<T, SegmentLink>,
}
impl<T: Ord, SegmentLink> IndexValue<T, SegmentLink> {
    /// Swaps the value with its segment, but both keep the child of their place.
    #[inline(always)]
    fn swap_value(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.value, &mut other.value);
        std::mem::swap(&mut self.related_seg, &mut other.related_seg);
    }
}
impl<T: Ord, SegmentLink> Eq for IndexValue<T, SegmentLink> {}
impl<T: Ord, SegmentLink> PartialEq for IndexValue<T, SegmentLink> {
    fn eq(&self, other: &Self) -> bool {
        self.value.eq(&other.value)
    }
}
impl<T: Ord, SegmentLink> Ord for IndexValue<T, SegmentLink> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.value.cmp(&other.value)
    }
}
impl<T: Ord, SegmentLink> PartialOrd for IndexValue<T, SegmentLink> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Points to an entry like `NodeLink` to a node. It does not free the entry.
type EntryLink<T, SegmentLink> = Link<IndexEntry<T, SegmentLink>>;

struct IndexEntry<T: Ord, SegmentLink> {
    values: Values<T, SegmentLink>,
    /// Everything greater than the last value. Empty in the lowest layer.
    last_child: EntryLink<T, SegmentLink>,
    /// Empty for the root.
    parent: EntryLink<T, SegmentLink>,
}
impl<T: Ord, SegmentLink> IndexEntry<T, SegmentLink> {
    /// Creates the entry and becomes the parent of all its children.
    fn create(
        values: Values<T, SegmentLink>,
        last_child: EntryLink<T, SegmentLink>,
    ) -> EntryLink<T, SegmentLink> {
        let link = EntryLink::from(Self {
            values,
            last_child,
            parent: EntryLink::new(),
        });
        set_parent(&link, 0..INDEX_SIZE + 1);
        link
    }
    fn with_value(
        value: IndexValue<T, SegmentLink>,
        last_child: EntryLink<T, SegmentLink>,
    ) -> EntryLink<T, SegmentLink> {
        let mut values = Values::new();
        values.insert_at(0, value);
        Self::create(values, last_child)
    }
    #[inline(always)]
    fn len(&self) -> usize {
        self.values.len()
    }
    /// The child before the value of the slot, or the last one.
    #[inline(always)]
    fn child(&self, slot: usize) -> &EntryLink<T, SegmentLink> {
        match self.values.get(slot) {
            Some(item) => &item.lower_child,
            None => &self.last_child,
        }
    }
    #[inline(always)]
    fn child_mut(&mut self, slot: usize) -> &mut EntryLink<T, SegmentLink> {
        match self.values.get_mut(slot) {
            Some(item) => &mut item.lower_child,
            None => &mut self.last_child,
        }
    }
    #[inline(always)]
    fn remove_at(&mut self, slot: usize) -> Option<IndexValue<T, SegmentLink>> {
        ValuesBoundMut::new(&mut self.values, Ok(slot)).pop()
    }
}

/// The place of a value in the index. It is valid until the index sets a new one.
#[derive(Debug)]
pub(super) struct IndexPosition<T: Ord, SegmentLink> {
    entry: EntryLink<T, SegmentLink>,
    slot: usize,
}
impl<T: Ord, SegmentLink> Clone for IndexPosition<T, SegmentLink> {
    fn clone(&self) -> Self {
        Self::new(self.entry.clone(), self.slot)
    }
}
impl<T: Ord, SegmentLink> Eq for IndexPosition<T, SegmentLink> {}
impl<T: Ord, SegmentLink> PartialEq for IndexPosition<T, SegmentLink> {
    fn eq(&self, other: &Self) -> bool {
        self.entry == other.entry && self.slot == other.slot
    }
}
impl<T: Ord, SegmentLink> IndexPosition<T, SegmentLink> {
    #[inline(always)]
    fn new(entry: EntryLink<T, SegmentLink>, slot: usize) -> Self {
        Self { entry, slot }
    }
    #[inline(always)]
    fn lowest_slot(entry_link: EntryLink<T, SegmentLink>) -> Option<Self> {
        let entry = entry_link.as_ref()?;

        if 0 == entry.len() {
            return None;
        }
        Some(Self::new(entry_link, 0))
    }
    #[inline(always)]
    fn highest_slot(entry_link: EntryLink<T, SegmentLink>) -> Option<Self> {
        let entry = entry_link.as_ref()?;

        if 0 == entry.len() {
            return None;
        }
        Some(Self::new(entry_link, entry.len() - 1))
    }
    /// The place of the entry in its parent, `None` for the root.
    #[inline(always)]
    fn parent_position(link: &EntryLink<T, SegmentLink>) -> Option<Self> {
        let parent = link.as_ref()?.parent.clone();
        let entry = parent.as_ref()?;
        let slot = (0..=entry.len()).find(|slot| entry.child(*slot) == link)?;
        Some(Self::new(parent, slot))
    }
    #[inline(always)]
    fn next_slot(&self) -> Option<Self> {
        let entry = self.entry.as_ref()?;

        if self.slot >= entry.len() {
            return None;
        }
        Some(Self::new(self.entry.clone(), self.slot + 1))
    }
    /// The next place in the lowest layer, or the very first one.
    fn lowest_begin(self) -> Self {
        let mut child = match self.entry.as_ref() {
            Some(entry) => entry.child(self.slot),
            None => return self,
        };
        let mut pos = self;

        while let Some(new_pos) = Self::lowest_slot(child.clone()) {
            child = &new_pos.entry_ref().child(new_pos.slot);
            pos = new_pos;
        }
        pos
    }
    /// The last value before this one which is below of it, or itself in the lowest layer.
    fn lowest_end(self) -> Self {
        let mut child = match self.entry.as_ref() {
            Some(entry) => entry.child(self.slot),
            None => return self,
        };
        let mut pos = self;

        while let Some(new_pos) = Self::highest_slot(child.clone()) {
            child = &new_pos.entry_ref().last_child;
            pos = new_pos;
        }
        pos
    }
    fn is_lowest_begin_branch(&self) -> bool {
        self.slot == 0
            && Self::parent_position(&self.entry).is_none_or(|pos| pos.is_lowest_begin_branch())
    }
    /// Behind the last value, so at the last child.
    fn is_lowest_end_branch(&self) -> bool {
        self.entry
            .as_ref()
            .is_some_and(|item| self.slot == item.len())
            && Self::parent_position(&self.entry).is_none_or(|pos| pos.is_lowest_end_branch())
    }
    #[inline(always)]
    fn entry_ref<'a>(&self) -> &'a IndexEntry<T, SegmentLink> {
        self.entry.as_ref().expect("position without an entry")
    }
    #[inline(always)]
    fn entry_mut<'a>(&mut self) -> &'a mut IndexEntry<T, SegmentLink> {
        self.entry.as_mut().expect("position without an entry")
    }
    #[inline(always)]
    fn item<'a>(&self) -> &'a IndexValue<T, SegmentLink>
    where
        T: 'a,
        SegmentLink: 'a,
    {
        let entry = self.entry_ref();
        entry.values.get(self.slot).expect("outdated position")
    }
    #[inline(always)]
    fn item_mut<'a>(&mut self) -> &'a mut IndexValue<T, SegmentLink>
    where
        T: 'a,
        SegmentLink: 'a,
    {
        let entry = self.entry_mut();
        entry.values.get_mut(self.slot).expect("outdated position")
    }
}

/// B-tree which owns the values between the segments of a list.
///
/// ```text
///               [ 30 | 60 ]
///             /      |      \
///   [ 10 | 20 ]  [ 40 | 50 ]  [ 70 | 80 ]
///    A   B    C   D   E    F   G   H    I
/// ```
///
/// Each value is stored together with the segment directly before it, both always move together.
/// Only the last segment has no value.
///
/// The index never looks into a `SegmentLink`. If a pair moves to another place, `set_index_pos`
/// is called with its segment and the new position. The positions given to the functions have to
/// be the current ones.
#[derive(Debug)]
pub(super) struct SegmentIndex<T: Ord, SegmentLink> {
    root: EntryLink<T, SegmentLink>,
    len: usize,
}

impl<T: Ord, SegmentLink> SegmentIndex<T, SegmentLink> {
    pub fn new() -> Self {
        Self {
            root: EntryLink::new(),
            len: 0,
        }
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn get(&self, pos: &IndexPosition<T, SegmentLink>) -> &T {
        &pos.item().value
    }
    /// The caller must not change the order of the value.
    pub fn get_mut(&mut self, pos: &IndexPosition<T, SegmentLink>) -> &mut T {
        &mut pos.clone().item_mut().value
    }
    /// The segment directly before the value.
    pub fn related_seg(&self, pos: &IndexPosition<T, SegmentLink>) -> &SegmentLink {
        &pos.item().related_seg
    }
    /// Finds the value or the segment where it belongs to:
    /// - `Equal`: it is at the position.
    /// - `Lower`: it belongs to the related segment of the position.
    /// - `Upper`: it belongs to the segment after the related one.
    /// - `None`: the index is empty.
    pub fn find_by<CompareFn>(
        &self,
        cmp: CompareFn,
    ) -> (SequenceAlignment, Option<IndexPosition<T, SegmentLink>>)
    where
        CompareFn: Fn(&T) -> Ordering,
    {
        let mut found = (SequenceAlignment::None, None);
        let mut link = &self.root;

        while let Some(entry) = link.as_ref() {
            let bound = entry.values.find_bound_by(|item| cmp(&item.value));
            let (Ok(slot) | Err(slot)) = bound.raw_index();

            found = match bound.align() {
                SequenceAlignment::None => return (SequenceAlignment::None, None),
                SequenceAlignment::Equal => {
                    let pos = IndexPosition::new(link.clone(), slot);
                    return (SequenceAlignment::Equal, Some(pos));
                }
                SequenceAlignment::Lower | SequenceAlignment::LowerHead => {
                    let pos = IndexPosition::new(link.clone(), slot);
                    (SequenceAlignment::Lower, Some(pos))
                }
                SequenceAlignment::UpperTail => {
                    let pos = IndexPosition::new(link.clone(), slot - 1);
                    (SequenceAlignment::Upper, Some(pos))
                }
                SequenceAlignment::Upper => {
                    let pos = IndexPosition::new(link.clone(), slot);
                    (SequenceAlignment::Upper, Some(pos))
                }
            };
            link = entry.child(slot);
        }
        found
    }
    /// Exchanges the value and returns the old one. The segment stays the same.
    pub fn replace(&mut self, pos: &IndexPosition<T, SegmentLink>, value: T) -> T {
        std::mem::replace(self.get_mut(pos), value)
    }
    /// Inserts the value with the segment before it and returns their position. `prev` is the
    /// position of the previous segment in the list, or `None` if there is no one.
    ///
    /// `set_index_pos` is only called for the other segments.
    pub fn insert<SetFn>(
        &mut self,
        prev: Option<&IndexPosition<T, SegmentLink>>,
        value: T,
        related_seg: SegmentLink,
        mut set_index_pos: SetFn,
    ) -> IndexPosition<T, SegmentLink>
    where
        SetFn: FnMut(&SegmentLink, IndexPosition<T, SegmentLink>),
    {
        let mut pos = prev
            .as_ref()
            .and_then(|item| item.next_slot())
            .unwrap_or_else(|| IndexPosition::new(self.root.clone(), 0))
            .lowest_begin();
        let mut item = IndexValue {
            value,
            related_seg,
            lower_child: EntryLink::new(),
        };
        // The child after the item, the one before is its `lower_child`.
        let mut upper_child = EntryLink::new();
        let mut new_pos = None;
        self.len += 1;

        loop {
            let mut middle = None;

            let item_pos = if pos.entry.is_empty() {
                self.root = IndexEntry::with_value(item, upper_child);
                IndexPosition::new(self.root.clone(), 0)
            } else {
                let entry = pos.entry_mut();
                *entry.child_mut(pos.slot) = upper_child;

                if entry.values.is_full() {
                    let parent = IndexPosition::parent_position(&pos.entry);
                    let (item_pos, split_item, upper) = split(pos, item, &mut set_index_pos);

                    middle = Some((parent, split_item, upper));
                    item_pos
                } else {
                    entry.values.insert_at(pos.slot, item);
                    set_parent(&pos.entry, pos.slot..pos.slot + 2);
                    update_positions(&pos.entry, pos.slot + 1..INDEX_SIZE, &mut set_index_pos);
                    pos
                }
            };
            // Only the first item is the new one, all others were moved up by a split.
            match new_pos {
                None => new_pos = Some(item_pos),
                Some(_) => set_index_pos(&item_pos.item().related_seg, item_pos),
            }
            let Some((parent, split_item, upper)) = middle else {
                break;
            };
            pos = parent.unwrap_or(IndexPosition::new(EntryLink::new(), 0));
            item = split_item;
            upper_child = upper;
        }
        new_pos.expect("the first item is always inserted")
    }
    /// Removes the value together with its segment.
    pub fn remove<SetFn>(
        &mut self,
        pos: &IndexPosition<T, SegmentLink>,
        mut set_index_pos: SetFn,
    ) -> T
    where
        SetFn: FnMut(&SegmentLink, IndexPosition<T, SegmentLink>),
    {
        // Only the lowest layer can lose a value, so the previous one takes the place above.
        let mut lowest = pos.clone().lowest_end();
        let mut removed = lowest
            .entry_mut()
            .remove_at(lowest.slot)
            .expect("outdated position");

        if lowest.entry != pos.entry {
            pos.clone().item_mut().swap_value(&mut removed);
            update_positions(&pos.entry, pos.slot..pos.slot + 1, &mut set_index_pos);
        }
        update_positions(&lowest.entry, lowest.slot..INDEX_SIZE, &mut set_index_pos);
        self.len -= 1;

        let mut link = lowest.entry;
        while link.as_ref().is_some_and(|entry| entry.len() < MIN_LEN)
            && let Some(parent) = IndexPosition::parent_position(&link)
        {
            link = parent.entry.clone();
            refill_child(parent, &mut set_index_pos);
        }
        if self.root.as_ref().is_some_and(|entry| entry.len() == 0) {
            // All segments move up one layer.
            self.root = self.root.take().map(|e| e.last_child).unwrap_or_default();

            if let Some(root) = self.root.as_mut() {
                root.parent = EntryLink::new();
            }
        }
        removed.value
    }
}
impl<T: Ord, SegmentLink> Drop for SegmentIndex<T, SegmentLink> {
    fn drop(&mut self) {
        // Drops the rest if the drop of a value panics.
        struct Guard<'a, T: Ord, SegmentLink>(&'a mut SegmentIndex<T, SegmentLink>);
        impl<T: Ord, SegmentLink> Guard<'_, T, SegmentLink> {
            fn drop_values(&mut self) {
                while !self.0.is_empty() {
                    let first = IndexPosition::new(self.0.root.clone(), 0).lowest_begin();
                    self.0.remove(&first, |_, _| {});
                }
            }
        }
        impl<T: Ord, SegmentLink> Drop for Guard<'_, T, SegmentLink> {
            fn drop(&mut self) {
                self.drop_values();
            }
        }
        Guard(self).drop_values();
    }
}

/// Makes the entry the parent of its children.
fn set_parent<T: Ord, SegmentLink>(link: &EntryLink<T, SegmentLink>, childs: Range<usize>) {
    let Some(entry) = link.as_ref() else {
        return;
    };
    for slot in childs.start..childs.end.min(entry.len() + 1) {
        if let Some(child) = entry.child(slot).clone().as_mut() {
            child.parent = link.clone();
        }
    }
}

/// Tells the segments of the slots the current position of their value.
fn update_positions<T: Ord, SegmentLink>(
    link: &EntryLink<T, SegmentLink>,
    slots: Range<usize>,
    set_index_pos: &mut impl FnMut(&SegmentLink, IndexPosition<T, SegmentLink>),
) {
    let Some(entry) = link.as_ref() else {
        return;
    };
    for slot in slots.start..slots.end.min(entry.len()) {
        let pos = IndexPosition::new(link.clone(), slot);
        set_index_pos(&pos.item().related_seg, pos);
    }
}

/// Splits the full entry and inserts the item into one of both parts. Returns its position, the
/// item between both parts with the lower part as its child, and the upper part.
///
/// Usually both parts get the same number of values. At the start and at the end of the layer the
/// new item gets its own entry and the other one stays almost full, so ascending and descending
/// inserts do not leave half empty entries behind.
fn split<T: Ord, SegmentLink>(
    mut pos: IndexPosition<T, SegmentLink>,
    item: IndexValue<T, SegmentLink>,
    set_index_pos: &mut impl FnMut(&SegmentLink, IndexPosition<T, SegmentLink>),
) -> (
    IndexPosition<T, SegmentLink>,
    IndexValue<T, SegmentLink>,
    EntryLink<T, SegmentLink>,
) {
    let entry = pos.entry_mut();

    if pos.is_lowest_begin_branch() {
        let mut middle = entry.values.pop_lower_bound().expect("entry is full");
        let last_child = std::mem::take(&mut middle.lower_child);
        let lower = IndexEntry::with_value(item, last_child);

        middle.lower_child = lower.clone();
        update_positions(&pos.entry, 0..INDEX_SIZE, set_index_pos);
        return (IndexPosition::new(lower, 0), middle, pos.entry);
    }
    let (mut upper_values, mut middle) = if pos.is_lowest_end_branch() {
        (Values::new(), entry.values.pop_upper_bound())
    } else {
        let mut upper_values = entry.values.split_off_upper();
        let middle = upper_values.pop_lower_bound();
        (upper_values, middle)
    };
    let mut middle = middle.take().expect("entry is full");
    let lower_last_child = std::mem::replace(&mut middle.lower_child, pos.entry.clone());
    let upper_last_child = std::mem::replace(&mut entry.last_child, lower_last_child);
    let lower_len = entry.len();

    if pos.slot <= lower_len {
        entry.values.insert_at(pos.slot, item);
        set_parent(&pos.entry, pos.slot..pos.slot + 2);
        update_positions(&pos.entry, pos.slot + 1..INDEX_SIZE, set_index_pos);

        let upper = IndexEntry::create(upper_values, upper_last_child);
        update_positions(&upper, 0..INDEX_SIZE, set_index_pos);
        (pos, middle, upper)
    } else {
        let slot = pos.slot - lower_len - 1;
        upper_values.insert_at(slot, item);

        let upper = IndexEntry::create(upper_values, upper_last_child);
        update_positions(&upper, 0..slot, set_index_pos);
        update_positions(&upper, slot + 1..INDEX_SIZE, set_index_pos);
        (IndexPosition::new(upper.clone(), slot), middle, upper)
    }
}

/// The child at the position has too few values. It gets one from a neighbour, or both merge.
fn refill_child<T: Ord, SegmentLink>(
    mut pos: IndexPosition<T, SegmentLink>,
    set_index_pos: &mut impl FnMut(&SegmentLink, IndexPosition<T, SegmentLink>),
) {
    let parent = pos.entry_ref();
    let has_spare = |slot| {
        let child: &EntryLink<_, _> = parent.child(slot);
        child.as_ref().is_some_and(|entry| entry.len() > MIN_LEN)
    };
    let from_lower = pos.slot > 0 && has_spare(pos.slot - 1);
    let from_upper = pos.slot < parent.len() && has_spare(pos.slot + 1);

    // The value between the child and its neighbour.
    if pos.slot > 0 && (from_lower || !from_upper) {
        pos.slot -= 1;
    }
    let mut lower_link = parent.child(pos.slot).clone();
    let mut upper_link = parent.child(pos.slot + 1).clone();
    let (Some(lower), Some(upper)) = (lower_link.as_mut(), upper_link.as_mut()) else {
        unreachable!("every value is between two children");
    };
    let lower_len = lower.len();

    if from_lower || from_upper {
        let mut item = match from_lower {
            true => lower.values.pop_upper_bound(),
            false => upper.values.pop_lower_bound(),
        }
        .expect("neighbour has values");

        // The borrowed value goes up and the one from there goes down to the child.
        pos.item_mut().swap_value(&mut item);
        std::mem::swap(&mut lower.last_child, &mut item.lower_child);

        if from_lower {
            upper.values.insert_at(0, item);
            set_parent(&upper_link, 0..1);
        } else {
            lower.values.insert_at(lower_len, item);
            set_parent(&lower_link, lower_len + 1..lower_len + 2);
            update_positions(&lower_link, lower_len..INDEX_SIZE, set_index_pos);
        }
        update_positions(&upper_link, 0..INDEX_SIZE, set_index_pos);
        update_positions(&pos.entry, pos.slot..pos.slot + 1, set_index_pos);
    } else if let Some(upper) = upper_link.take() {
        // The lower one gets everything, the upper one is freed.
        let parent = pos.entry_mut();
        let mut item = parent.remove_at(pos.slot).expect("outdated position");
        *parent.child_mut(pos.slot) = lower_link.clone();

        item.lower_child = std::mem::replace(&mut lower.last_child, upper.last_child);
        for item in std::iter::once(item).chain(upper.values) {
            lower.values.insert_at(lower.len(), item);
        }
        set_parent(&lower_link, lower_len + 1..INDEX_SIZE + 1);
        update_positions(&lower_link, lower_len..INDEX_SIZE, set_index_pos);
        update_positions(&pos.entry, pos.slot..INDEX_SIZE, set_index_pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fastrand::Rng;
    use std::{collections::BTreeMap, fmt::Debug, rc::Rc};

    type Position = IndexPosition<i32, usize>;

    impl<T: Ord + Debug, SegmentLink> SegmentIndex<T, SegmentLink> {
        /// Number of entries in each layer.
        fn layers(&self) -> Vec<usize> {
            let mut result = Vec::new();
            let mut layer = vec![self.root.clone()];
            layer.retain(|link| !link.is_empty());

            while !layer.is_empty() {
                result.push(layer.len());
                layer = layer
                    .iter()
                    .filter_map(EntryLink::as_ref)
                    .flat_map(|entry| (0..=entry.len()).map(|slot| entry.child(slot).clone()))
                    .filter(|link| !link.is_empty())
                    .collect();
            }
            result
        }
        fn validate(&self) -> Result<(), String> {
            fn check<'a, T: Ord + Debug, SegmentLink: 'a>(
                link: &EntryLink<T, SegmentLink>,
                parent: &EntryLink<T, SegmentLink>,
                outer: (bool, bool),
                values: &mut Vec<&'a T>,
            ) -> Result<usize, String> {
                let Some(entry) = link.as_ref() else {
                    return Ok(0);
                };
                if entry.parent != *parent {
                    return Err("wrong parent".into());
                }
                let min = if outer.0 || outer.1 { 1 } else { MIN_LEN };
                if entry.len() < min {
                    return Err(format!("{} values instead of {min}", entry.len()));
                }
                let mut depth = None;
                for slot in 0..=entry.len() {
                    let outer = (outer.0 && slot == 0, outer.1 && slot == entry.len());
                    let child_depth = check(entry.child(slot), link, outer, values)?;

                    if *depth.get_or_insert(child_depth) != child_depth {
                        return Err(format!("different depth at slot {slot}"));
                    }
                    values.extend(entry.values.get(slot).map(|item| &item.value));
                }
                Ok(depth.unwrap_or(0) + 1)
            }
            let mut values = Vec::new();
            check(&self.root, &EntryLink::new(), (true, true), &mut values)?;

            if values.len() != self.len {
                return Err(format!("len {} but {} values", self.len, values.len()));
            }
            match values.is_sorted_by(|a, b| a < b) {
                true => Ok(()),
                false => Err(format!("wrong order {values:?}")),
            }
        }
    }

    /// Plays the list: numbered segments, the value after each one and the position of this value.
    struct Model {
        index: SegmentIndex<i32, usize>,
        segments: Vec<usize>,
        values: Vec<i32>,
        positions: BTreeMap<usize, Position>,
        next_segment: usize,
    }
    impl Model {
        fn new() -> Self {
            Self {
                index: SegmentIndex::new(),
                segments: vec![0],
                values: Vec::new(),
                positions: BTreeMap::new(),
                next_segment: 1,
            }
        }
        /// Splits the segment of the value. The new segment is the lower or the upper part.
        fn insert(&mut self, value: i32, new_is_lower: bool) {
            let at = self.values.partition_point(|item| *item < value);
            if self.values.get(at) == Some(&value) {
                return;
            }
            let new_segment = self.next_segment;
            self.next_segment += 1;

            let current = self.segments[at];
            let current_pos = self.positions.get(&current).cloned();
            let prev = at.checked_sub(1).map(|at| &self.segments[at]);
            let prev = prev.map(|segment| self.positions[segment].clone());

            let (prev, index_value, segment) = match current_pos {
                _ if new_is_lower => (prev, value, new_segment),
                Some(pos) => {
                    let old = self.index.replace(&pos, value);
                    assert_eq!(old, self.values[at]);
                    (Some(pos), old, new_segment)
                }
                None => (prev, value, current),
            };
            let pos = self
                .index
                .insert(prev.as_ref(), index_value, segment, |other, pos| {
                    assert_ne!(*other, segment);
                    self.positions.insert(*other, pos);
                });
            self.positions.insert(segment, pos);
            self.values.insert(at, value);
            self.segments
                .insert(at + usize::from(!new_is_lower), new_segment);
        }
        /// Removes the value and one of the segments around it.
        fn remove(&mut self, at: usize) {
            let pos = self.positions.remove(&self.segments[at]).unwrap();
            let value = self.index.remove(&pos, |segment, pos| {
                self.positions.insert(*segment, pos);
            });
            assert_eq!(value, self.values.remove(at));
            self.segments.remove(at);
        }
        fn check(&self) {
            assert_eq!(self.index.validate(), Ok(()));
            assert_eq!(self.index.len(), self.values.len());
            assert_eq!(self.positions.len(), self.values.len());
            assert!(!self.positions.contains_key(self.segments.last().unwrap()));

            for (segment, value) in self.segments.iter().zip(&self.values) {
                let pos = &self.positions[segment];
                assert_eq!(self.index.get(pos), value);
                assert_eq!(self.index.related_seg(pos), segment);
            }
        }
        fn check_find(&self, value: i32) {
            let at = self.values.partition_point(|item| *item < value);
            let (align, pos) = self.index.find_by(|item| item.cmp(&value));

            let Some(pos) = pos else {
                assert!(self.values.is_empty() && align.is_none());
                return;
            };
            let related = *self.index.related_seg(&pos);
            if self.values.get(at) == Some(&value) {
                assert!(align.is_equals());
                assert_eq!(related, self.segments[at]);
                return;
            }
            match align {
                SequenceAlignment::Lower => assert_eq!(related, self.segments[at]),
                SequenceAlignment::Upper => assert_eq!(related, self.segments[at - 1]),
                _ => panic!("{align:?} for {value}"),
            }
        }
    }

    const LEN: i32 = if cfg!(miri) { 150 } else { 3000 };

    fn build(values: impl Iterator<Item = i32>, new_is_lower: bool) -> Model {
        let mut model = Model::new();
        for (step, value) in values.enumerate() {
            model.insert(value, new_is_lower);
            if step % 50 == 0 {
                model.check();
            }
        }
        model.check();
        model
    }
    /// Only the outer entries of each layer can have fewer values.
    fn assert_filled(model: &Model, values_per_entry: usize) {
        let layers = model.index.layers();
        let max = model.index.len() / values_per_entry + 2 * layers.len();
        assert!(layers.iter().sum::<usize>() <= max, "{layers:?}");
    }

    #[test]
    fn test_ascending_and_descending_leave_full_entries() {
        assert_filled(&build(0..LEN, false), INDEX_SIZE - 1);
        assert_filled(&build((0..LEN).rev(), true), INDEX_SIZE - 1);
    }

    #[test]
    fn test_from_both_ends_leaves_full_entries() {
        let outwards = (0..LEN).map(|i| if i % 2 == 0 { i } else { -i });
        assert_filled(&build(outwards, true), INDEX_SIZE - 1);
    }

    #[test]
    fn test_always_into_the_same_gap() {
        // Alternating towards the middle, and behind each other in front of a greater value.
        let inwards = (0..LEN).map(|i| if i % 2 == 0 { i } else { 2 * LEN - i });
        let behind = std::iter::once(LEN).chain(0..LEN);

        assert_filled(&build(inwards, false), MIN_LEN);
        assert_filled(&build(behind, false), MIN_LEN);
    }

    #[test]
    fn test_random_steps_match_the_list() {
        let (seeds, steps) = if cfg!(miri) {
            (0..1, 120)
        } else {
            (0..8, 1500)
        };

        for seed in seeds {
            let mut rng = Rng::with_seed(seed);
            let mut model = Model::new();

            // Grows first and then shrinks until nothing is left.
            for step in 0.. {
                let inserts = if step < steps { 65 } else { 30 };

                if rng.u32(0..100) < inserts {
                    model.insert(rng.i32(0..5000), rng.bool());
                } else if !model.values.is_empty() {
                    model.remove(rng.usize(0..model.values.len()));
                } else if step >= steps {
                    break;
                }
                model.check();
                model.check_find(rng.i32(-1..5001));
            }
            assert!(model.index.is_empty());
            assert!(model.index.layers().is_empty());
        }
    }

    #[test]
    fn test_remove_from_one_side() {
        for from_start in [true, false] {
            let mut model = build(0..LEN, false);

            while !model.values.is_empty() {
                model.remove(if from_start {
                    0
                } else {
                    model.values.len() - 1
                });
                if model.values.len() % 20 == 0 {
                    model.check();
                }
            }
            assert!(model.index.is_empty());
        }
    }

    #[test]
    fn test_change_a_value() {
        let mut model = build((0..50).map(|i| i * 10), false);

        for at in 0..50 {
            let pos = &model.positions[&model.segments[at]];
            let value = at as i32 * 10;

            assert_eq!(model.index.replace(pos, value + 1), value);
            *model.index.get_mut(pos) += 1;
            model.values[at] = value + 2;
        }
        model.check();
    }

    #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Tracked {
        value: i32,
        panics: bool,
        counter: Rc<()>,
    }
    impl Drop for Tracked {
        fn drop(&mut self) {
            assert!(!self.panics, "boom");
        }
    }
    /// Ascending values, the drop of one of them can panic.
    fn tracked(len: i32, panics: i32, counter: &Rc<()>) -> SegmentIndex<Tracked, ()> {
        let mut index = SegmentIndex::new();
        for value in (0..len).rev() {
            let value = Tracked {
                value,
                panics: value == panics,
                counter: counter.clone(),
            };
            index.insert(None, value, (), |_, _| {});
        }
        index
    }

    #[test]
    fn test_each_value_is_freed_once() {
        let counter = Rc::new(());

        let mut index = tracked(200, -1, &counter);
        for value in (0..200).step_by(3) {
            let (_, pos) = index.find_by(|item| item.value.cmp(&value));
            assert_eq!(index.remove(&pos.unwrap(), |_, _| {}).value, value);
        }
        assert_eq!(Rc::strong_count(&counter), index.len() + 1);
        drop(index);
        assert_eq!(Rc::strong_count(&counter), 1);
    }

    #[test]
    fn test_panicking_drop_frees_the_rest() {
        let counter = Rc::new(());

        for panics in [0, 40, 99] {
            let index = tracked(100, panics, &counter);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(index)));
            assert!(result.is_err());
            assert_eq!(Rc::strong_count(&counter), 1);
        }
    }
}
