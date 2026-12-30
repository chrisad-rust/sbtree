// Every value has to be dropped exactly once, no matter how it leaves the collection.
use fastrand::Rng;
use sbtree::{SBtreeMap, SBtreeSet};
use std::{
    borrow::Borrow,
    cell::{Cell, RefCell},
    cmp::Ordering,
    panic::{AssertUnwindSafe, catch_unwind},
};

/// Creates the values and counts how often each of them is dropped.
#[derive(Default)]
struct Log {
    drops: RefCell<Vec<u32>>,
    panic_at: Cell<Option<u32>>,
}
impl Log {
    fn value(&self, key: u32) -> Tracked<'_> {
        let mut drops = self.drops.borrow_mut();
        drops.push(0);
        Tracked {
            key,
            id: drops.len() - 1,
            log: self,
        }
    }
    fn count(&self, times: u32) -> usize {
        let drops = self.drops.borrow();
        drops.iter().filter(|item| **item == times).count()
    }
    /// Values which are not dropped yet. Panics if one was dropped twice.
    fn alive(&self) -> usize {
        let alive = self.count(0);
        assert_eq!(alive + self.count(1), self.drops.borrow().len());
        alive
    }
}

struct Tracked<'a> {
    key: u32,
    id: usize,
    log: &'a Log,
}
impl Drop for Tracked<'_> {
    fn drop(&mut self) {
        self.log.drops.borrow_mut()[self.id] += 1;

        if self.log.panic_at.get() == Some(self.key) {
            self.log.panic_at.set(None);
            panic!("drop of {} failed", self.key);
        }
    }
}
impl Borrow<u32> for Tracked<'_> {
    fn borrow(&self) -> &u32 {
        &self.key
    }
}
impl Eq for Tracked<'_> {}
impl PartialEq for Tracked<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}
impl Ord for Tracked<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key.cmp(&other.key)
    }
}
impl PartialOrd for Tracked<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Number of random operations, small enough for Miri.
const STEPS: u32 = if cfg!(miri) { 150 } else { 3000 };

mod set {
    use super::*;

    fn filled<'a>(log: &'a Log, rng: &mut Rng) -> SBtreeSet<Tracked<'a>> {
        let mut set = SBtreeSet::new();

        for _ in 0..STEPS {
            let key = rng.u32(0..200);

            match rng.u32(0..100) {
                0..70 => _ = set.insert(log.value(key)),
                70..80 => _ = set.remove(&key),
                80..90 => _ = set.take(&key),
                90..95 => _ = set.pop_first(),
                _ => _ = set.pop_last(),
            }
            assert_eq!(log.alive(), set.len());
        }
        assert!(set.len() > 20);
        set
    }

    #[test]
    fn test_changes_and_drop() {
        let log = Log::default();

        drop(filled(&log, &mut Rng::with_seed(1)));
        assert_eq!(log.alive(), 0);
    }

    #[test]
    fn test_clear() {
        let log = Log::default();
        let mut set = filled(&log, &mut Rng::with_seed(2));

        set.clear();
        assert_eq!((log.alive(), set.len()), (0, 0));
        assert!(set.insert(log.value(1)));
        assert_eq!((log.alive(), set.len()), (1, 1));
    }

    #[test]
    fn test_half_used_into_iter() {
        let log = Log::default();
        let set = filled(&log, &mut Rng::with_seed(3));
        let half = set.len() / 2;
        let mut iter = set.into_iter();

        iter.by_ref().take(half).for_each(drop);
        assert_eq!(log.alive(), iter.len());
        drop(iter);
        assert_eq!(log.alive(), 0);
    }

    #[test]
    fn test_clear_survives_a_panicking_drop() {
        let log = Log::default();
        let mut set: SBtreeSet<Tracked> = (0..60).map(|key| log.value(key)).collect();

        log.panic_at.set(Some(27));
        assert!(catch_unwind(AssertUnwindSafe(|| set.clear())).is_err());
        assert_eq!(set.len(), set.iter().count());
        for key in 0..60 {
            set.insert(log.value(key));
        }
        assert!(set.iter().map(|item| item.key).eq(0..60));
        drop(set);
        assert_eq!(log.alive(), 0);
    }
}

mod map {
    use super::*;

    fn filled<'a>(log: &'a Log, rng: &mut Rng) -> SBtreeMap<Tracked<'a>, Tracked<'a>> {
        let mut map = SBtreeMap::new();

        for step in 0..STEPS {
            let key = rng.u32(0..200);

            match rng.u32(0..100) {
                // An existing key drops the new key and the old value.
                0..70 => _ = map.insert(log.value(key), log.value(step)),
                70..80 => _ = map.remove(&key),
                80..90 => _ = map.remove_entry(&key),
                90..95 => _ = map.pop_first(),
                _ => _ = map.pop_last(),
            }
            assert_eq!(log.alive(), map.len() * 2);
        }
        assert!(map.len() > 20);
        map
    }

    #[test]
    fn test_changes_and_drop() {
        let log = Log::default();

        drop(filled(&log, &mut Rng::with_seed(1)));
        assert_eq!(log.alive(), 0);
    }

    #[test]
    fn test_clear() {
        let log = Log::default();
        let mut map = filled(&log, &mut Rng::with_seed(2));

        map.clear();
        assert_eq!((log.alive(), map.len()), (0, 0));
        assert!(map.insert(log.value(1), log.value(1)).is_none());
        assert_eq!((log.alive(), map.len()), (2, 1));
    }

    #[test]
    fn test_half_used_into_iter() {
        let log = Log::default();
        let map = filled(&log, &mut Rng::with_seed(3));
        let half = map.len() / 2;
        let mut iter = map.into_iter();

        iter.by_ref().take(half).for_each(drop);
        assert_eq!(log.alive(), iter.len() * 2);
        drop(iter);
        assert_eq!(log.alive(), 0);
    }
}
