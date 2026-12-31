// Miri checks the `unsafe` code but is very slow, so the big tests use smaller sizes for it:
// cargo +nightly miri test
use fastrand::Rng;
use sbtree::{AsSequenceMut, SBtreeSet, Sequence, SequenceAlignment, SequenceBound};
use std::{collections::BTreeSet, hash::Hash};

fn key(value: u32) -> String {
    format!("{value:04}")
}

mod api {
    use super::*;

    #[test]
    fn test_insert_keeps_the_stored_value() {
        // Equal by the first field only, so the second one shows which value was kept.
        #[derive(Debug, Clone, Copy)]
        struct Pair(i32, i32);
        impl PartialEq for Pair {
            fn eq(&self, other: &Self) -> bool {
                self.0 == other.0
            }
        }
        impl Eq for Pair {}
        impl PartialOrd for Pair {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for Pair {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.0.cmp(&other.0)
            }
        }
        let mut set = SBtreeSet::new();

        assert!(set.insert(Pair(1, 10)));
        assert!(!set.insert(Pair(1, 20)));
        assert_eq!(set.get(&Pair(1, 0)).map(|item| item.1), Some(10));
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn test_strings_are_found_by_str() {
        let mut set = SBtreeSet::from(["b".to_string(), "a".to_string()]);

        assert!(set.contains("a"));
        assert_eq!(set.get("b"), Some(&"b".to_string()));
        assert_eq!(set.take("a"), Some("a".to_string()));
        assert!(!set.remove("a"));
        assert!(set.remove("b"));
        assert!(set.is_empty());
    }

    #[test]
    fn test_traits_match_btreeset() {
        use std::hash::{DefaultHasher, Hasher};

        fn hash<T: Hash>(value: &T) -> u64 {
            let mut hasher = DefaultHasher::new();
            value.hash(&mut hasher);
            hasher.finish()
        }
        let mut ascending: SBtreeSet<i32> = (0..50).collect();
        let descending: SBtreeSet<i32> = (0..50).rev().collect();
        let model: BTreeSet<i32> = (0..50).collect();

        assert_eq!(ascending, descending);
        assert_eq!(hash(&ascending), hash(&descending));
        assert_eq!(format!("{ascending:?}"), format!("{model:?}"));
        assert_eq!(ascending.clone(), ascending);

        ascending.extend(&[50, 51]);
        assert_eq!(ascending.len(), 52);
        assert!(ascending > descending);

        ascending.clear();
        assert_eq!(ascending, SBtreeSet::default());
        assert_eq!(ascending.iter().next(), None);
    }

    #[test]
    fn test_sequence_trait_works_on_the_set() {
        fn fill<S: Sequence<i32, KeyType = i32>>(seq: &mut S) {
            assert!(seq.insert(2).is_ok());
            assert_eq!(seq.insert(2).err(), Some(2));
            assert!(seq.insert(4).is_ok());

            {
                let bound = seq.find_bound(&3);
                assert_eq!(bound.align(), SequenceAlignment::Lower);
                assert_eq!(bound.as_ref(), Some(&4));

                let bound = seq.find_bound_by(|item| item.cmp(&2));
                assert_eq!(bound.align(), SequenceAlignment::Equal);
                assert_eq!(bound.as_ref(), Some(&2));
            }
            assert_eq!(seq.remove(&3), None);
            assert_eq!(seq.remove_by(|item| item.cmp(&2)), Some(2));
        }
        let mut set = SBtreeSet::new();

        fill(set.as_seq_mut());
        assert_eq!(set, SBtreeSet::from([4]));
    }

    #[test]
    fn test_set_and_iterators_work_across_threads() {
        let set: SBtreeSet<String> = (0..50).map(key).collect();

        std::thread::scope(|scope| {
            scope.spawn(|| assert_eq!(set.iter().count(), 50));
            scope.spawn(|| assert!(set.contains("0007")));

            let iter = set.iter();
            scope.spawn(move || assert_eq!(iter.rev().count(), 50));
        });
        // Moves the values into the thread, which also frees them there.
        let mut iter = set.into_iter();
        assert_eq!(iter.next(), Some(key(0)));
        std::thread::spawn(move || assert_eq!(iter.next(), Some(key(1))))
            .join()
            .unwrap();
    }
}

mod iter {
    use super::*;

    #[test]
    fn test_both_ends_stop_when_they_meet() {
        let mut rng = Rng::with_seed(1);

        for len in (0..=60).step_by(if cfg!(miri) { 20 } else { 1 }) {
            let mut values: Vec<u32> = (0..len).collect();
            rng.shuffle(&mut values);

            let set: SBtreeSet<u32> = values.iter().copied().collect();
            let model: BTreeSet<u32> = values.into_iter().collect();
            let (mut iter, mut expected) = (set.iter(), model.iter());

            while expected.len() > 0 {
                assert_eq!(iter.len(), expected.len());

                if rng.bool() {
                    assert_eq!(iter.next(), expected.next());
                } else {
                    assert_eq!(iter.next_back(), expected.next_back());
                }
            }
            assert_eq!((iter.next(), iter.next_back()), (None, None));
        }
    }

    #[test]
    fn test_into_iter_knows_its_length() {
        let mut iter = (0..50).map(key).collect::<SBtreeSet<String>>().into_iter();

        for i in 0..50 {
            assert_eq!(iter.len(), 50 - i as usize);
            assert_eq!(iter.next(), Some(key(i)));
        }
        assert_eq!((iter.len(), iter.next()), (0, None));
    }
}

mod model {
    use super::*;

    #[test]
    fn test_random_ops_with_strings_match_btreeset() {
        let (seeds, steps) = if cfg!(miri) {
            (0..1, 150)
        } else {
            (0..40, 1500)
        };
        for seed in seeds {
            let mut rng = Rng::with_seed(seed);
            let mut set = SBtreeSet::new();
            let mut model = BTreeSet::new();

            for step in 0..steps {
                let value = key(rng.u32(0..400));
                let search = value.as_str();

                match rng.u32(0..100) {
                    0..55 => assert_eq!(set.insert(value.clone()), model.insert(value)),
                    55..70 => assert_eq!(set.remove(search), model.remove(search)),
                    70..85 => assert_eq!(set.take(search), model.take(search)),
                    85..90 => assert_eq!(set.get(search), model.get(search)),
                    90..95 => assert_eq!(set.pop_first(), model.pop_first()),
                    _ => assert_eq!(set.pop_last(), model.pop_last()),
                }
                assert_eq!(set.len(), model.len(), "seed {seed}, step {step}");
                assert_eq!((set.first(), set.last()), (model.first(), model.last()));

                if step % 50 == 0 {
                    assert!(set.iter().eq(model.iter()), "seed {seed}, step {step}");
                }
            }
            assert!(set.into_iter().eq(model), "seed {seed}");
        }
    }

    #[test]
    fn test_stress_insert_only_matches_btreeset() {
        let mut set = SBtreeSet::new();
        let mut model = BTreeSet::new();
        let mut rng = Rng::with_seed(1);

        for _ in 0..if cfg!(miri) { 250 } else { 2000 } {
            let value = rng.i32(0..500);

            assert_eq!(set.insert(value), model.insert(value));
            assert_eq!(set.len(), model.len());
            assert_eq!(set.first(), model.first());
            assert_eq!(set.last(), model.last());
        }
        assert_eq!(
            set.into_iter().collect::<Vec<i32>>(),
            model.into_iter().collect::<Vec<i32>>()
        );
    }

    #[test]
    fn test_stress_insert_remove_matches_btreeset() {
        let mut set = SBtreeSet::new();
        let mut model = BTreeSet::new();
        let mut rng = Rng::with_seed(1);

        for _ in 0..if cfg!(miri) { 300 } else { 4000 } {
            let value = rng.i32(0..300);

            if rng.u32(0..100) < 60 {
                assert_eq!(set.insert(value), model.insert(value));
            } else {
                assert_eq!(set.take(&value), model.take(&value));
            }
            assert_eq!(set.len(), model.len());
            assert_eq!(set.first(), model.first());
            assert_eq!(set.last(), model.last());
        }
        assert_eq!(
            set.into_iter().collect::<Vec<i32>>(),
            model.into_iter().collect::<Vec<i32>>()
        );
    }
}

mod compare {
    use super::*;

    #[test]
    fn test_equality_ignores_insert_order_and_index() {
        // The insert order decides the block layout, and from about 40 values on there is an
        // index too. Neither may influence whether two trees are equal.
        for len in (0..=300).step_by(if cfg!(miri) { 150 } else { 1 }) {
            let mut values: Vec<i32> = (0..len).collect();
            let ascending: SBtreeSet<i32> = values.iter().copied().collect();
            let descending: SBtreeSet<i32> = values.iter().rev().copied().collect();

            Rng::with_seed(len as u64).shuffle(&mut values);
            let shuffled: SBtreeSet<i32> = values.into_iter().collect();

            for other in [&descending, &shuffled] {
                assert!(ascending == *other, "len {len}");
                assert!(ascending.cmp(other).is_eq(), "len {len}");
            }
        }
    }

    #[test]
    fn test_compare_is_lexicographic_like_btreeset() {
        let mut rng = Rng::with_seed(1);

        for _ in 0..if cfg!(miri) { 30 } else { 5000 } {
            // Few distinct values, so equal sets and common prefixes come up often.
            let lhs: Vec<i32> = (0..rng.usize(0..12)).map(|_| rng.i32(0..8)).collect();
            let rhs: Vec<i32> = (0..rng.usize(0..12)).map(|_| rng.i32(0..8)).collect();
            let lhs_model: BTreeSet<i32> = lhs.iter().copied().collect();
            let rhs_model: BTreeSet<i32> = rhs.iter().copied().collect();
            let lhs: SBtreeSet<i32> = lhs.into_iter().collect();
            let rhs: SBtreeSet<i32> = rhs.into_iter().collect();

            assert_eq!(lhs.cmp(&rhs), lhs_model.cmp(&rhs_model), "{lhs:?} {rhs:?}");
            assert_eq!(lhs == rhs, lhs_model == rhs_model, "{lhs:?} {rhs:?}");
        }
    }
}
