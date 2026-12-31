// Miri checks the `unsafe` code but is very slow, so the big tests use smaller sizes for it:
// cargo +nightly miri test
use fastrand::Rng;
use sbtree::{
    AsSequence, AsSequenceMut, SBtreeMap, Sequence, SequenceAlignment, SequenceBound,
    SequenceBoundMut, map::MapEntry,
};
use std::{collections::BTreeMap, hash::Hash};

fn key(value: u32) -> String {
    format!("{value:04}")
}

mod api {
    use super::*;

    #[test]
    fn test_insert_replaces_the_value() {
        let mut map = SBtreeMap::new();

        assert_eq!(map.insert(1, "a"), None);
        assert_eq!(map.insert(1, "b"), Some("a"));
        assert_eq!(map.get(&1), Some(&"b"));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn test_values_need_no_ord() {
        let mut map = SBtreeMap::from([(2, 0.5), (1, 1.5), (2, 2.5)]);

        assert_eq!((map[&1], map[&2]), (1.5, 2.5));
        assert_ne!(map, SBtreeMap::from([(1, 1.5), (2, 0.5)]));

        *map.get_mut(&2).unwrap() = 0.5;
        assert_eq!(map, SBtreeMap::from([(1, 1.5), (2, 0.5)]));
    }

    #[test]
    #[should_panic(expected = "no entry found for key")]
    fn test_index_panics_without_the_key() {
        let _ = SBtreeMap::from([(1, "a")])[&2];
    }

    #[test]
    fn test_traits_match_btreemap() {
        use std::hash::{DefaultHasher, Hasher};

        fn hash<T: Hash>(value: &T) -> u64 {
            let mut hasher = DefaultHasher::new();
            value.hash(&mut hasher);
            hasher.finish()
        }
        let mut ascending: SBtreeMap<i32, i32> = (0..50).map(|i| (i, i * 2)).collect();
        let descending: SBtreeMap<i32, i32> = (0..50).rev().map(|i| (i, i * 2)).collect();
        let model: BTreeMap<i32, i32> = (0..50).map(|i| (i, i * 2)).collect();

        assert_eq!(ascending, descending);
        assert_eq!(hash(&ascending), hash(&descending));
        assert_eq!(format!("{ascending:?}"), format!("{model:?}"));
        assert_eq!(ascending.clone(), ascending);

        ascending.extend([(&0, &1), (&50, &100)]);
        assert_eq!(ascending.len(), 51);
        assert!(ascending > descending);

        ascending.clear();
        assert_eq!(ascending, SBtreeMap::default());
    }
}

mod seq {
    use super::*;

    #[test]
    fn test_sequence_is_searched_by_the_key() {
        // The values have no order, only the key is needed.
        let mut map = SBtreeMap::from([(2, 0.2), (4, 0.4)]);
        let seq = map.as_seq_mut();

        let bound = seq.find_bound(&3);
        assert_eq!(bound.align(), SequenceAlignment::Lower);
        assert_eq!(bound.as_ref().map(MapEntry::key), Some(&4));
        assert_eq!(bound.prev().as_ref().map(MapEntry::value), Some(&0.2));

        // An existing key keeps its value.
        let rejected = seq.insert(MapEntry::new(2, 9.9)).err();
        assert_eq!(rejected.map(MapEntry::into_pair), Some((2, 9.9)));
        assert_eq!(seq.remove(&4).map(MapEntry::into_pair), Some((4, 0.4)));
        assert_eq!(seq.len(), 1);
        assert_eq!(map, SBtreeMap::from([(2, 0.2)]));
        assert!(!map.as_seq().is_empty());
    }

    #[test]
    fn test_value_mut_at_bound() {
        let mut map: SBtreeMap<u32, u32> = (0..100).map(|i| (i * 2, 0)).collect();
        let mut bound = map.as_seq_mut().lower_bound_mut();

        for value in 0..100 {
            *bound.value_mut().unwrap() = value;
            bound = bound.next();
        }
        // After the last value and for a missing key there is nothing to change.
        assert_eq!(bound.value_mut(), None);
        assert_eq!(map.as_seq_mut().find_bound_mut(&3).value_mut(), None);
        assert!(map.iter().all(|(key, value)| *key == value * 2));

        let mut bound = map.as_seq_mut().find_bound_mut(&4);
        assert!(bound.insert(MapEntry::new(5, 0)).is_none());
        bound.value_mut().map(|value| *value = 50);
        assert_eq!((map[&4], map[&5], map[&6]), (2, 50, 3));
    }

    #[test]
    fn test_insert_and_pop_at_bound() {
        let mut map: SBtreeMap<String, u32> = (0..100).map(|i| (key(i * 10), i * 10)).collect();
        let mut bound = map.as_seq_mut().find_bound_mut(&key(500));

        for value in 501..510 {
            assert!(bound.insert(MapEntry::new(key(value), value)).is_none());
        }
        assert!(bound.insert(MapEntry::new(key(505), 0)).is_some());
        assert_eq!(bound.pop().map(MapEntry::into_pair), Some((key(509), 509)));
        assert_eq!(bound.as_ref().map(MapEntry::value), Some(&508));

        assert_eq!(map.len(), 108);
        assert!(map.iter().all(|(name, value)| *name == key(*value)));
        assert!(map.keys().is_sorted());
    }
}

mod iter {
    use super::*;

    #[test]
    fn test_for_loops_return_pairs() {
        let mut map: SBtreeMap<String, u32> = (0..50).map(|i| (key(i), i)).collect();

        for (name, value) in &mut map {
            assert_eq!(*name, key(*value));
            *value += 1;
        }
        for (name, value) in &map {
            assert_eq!(*name, key(*value - 1));
        }
        map.values_mut().for_each(|value| *value -= 1);
        assert!(map.keys().cloned().eq((0..50).map(key)));
        assert!(map.values().copied().eq(0..50));

        for (name, value) in map {
            assert_eq!(name, key(value));
        }
    }

    #[test]
    fn test_iter_mut_hands_out_each_value_once() {
        let mut rng = Rng::with_seed(1);

        for len in (0..=60).step_by(if cfg!(miri) { 20 } else { 1 }) {
            let mut keys: Vec<u32> = (0..len).collect();
            rng.shuffle(&mut keys);

            let mut map: SBtreeMap<u32, String> = keys.into_iter().map(|i| (i, key(i))).collect();
            let mut iter = map.iter_mut();
            let mut found = Vec::new();

            while iter.len() > 0 {
                found.push(match rng.bool() {
                    true => iter.next().unwrap(),
                    false => iter.next_back().unwrap(),
                });
            }
            assert!(iter.next().is_none() && iter.next_back().is_none());

            // All references are still alive here, so none of them may overlap.
            for (_, value) in &mut found {
                value.push('!');
            }
            assert_eq!(found.len(), len as usize);
            assert!(map.iter().all(|(i, value)| *value == key(*i) + "!"));
        }
    }

    #[test]
    fn test_iterators_work_across_threads() {
        let mut map: SBtreeMap<u32, String> = (0..50).map(|i| (i, key(i))).collect();

        std::thread::scope(|scope| {
            let iter = map.iter_mut();
            scope.spawn(move || iter.for_each(|(_, value)| value.push('!')));
        });
        std::thread::spawn(move || assert!(map.values().all(|value| value.ends_with('!'))))
            .join()
            .unwrap();
    }
}

mod model {
    use super::*;

    #[test]
    fn test_random_ops_with_strings_match_btreemap() {
        let (seeds, steps) = if cfg!(miri) {
            (0..1, 150)
        } else {
            (0..40, 1500)
        };
        for seed in seeds {
            let mut rng = Rng::with_seed(seed);
            let mut map = SBtreeMap::new();
            let mut model = BTreeMap::new();

            for step in 0..steps {
                let name = key(rng.u32(0..250));
                let search = name.as_str();
                let value = step.to_string();

                match rng.u32(0..100) {
                    0..55 => assert_eq!(
                        map.insert(name.clone(), value.clone()),
                        model.insert(name, value)
                    ),
                    55..65 => assert_eq!(map.remove(search), model.remove(search)),
                    65..75 => assert_eq!(map.remove_entry(search), model.remove_entry(search)),
                    75..85 => {
                        let (found, expected) = (map.get_mut(search), model.get_mut(search));

                        assert_eq!(found, expected);
                        if let (Some(found), Some(expected)) = (found, expected) {
                            found.push('!');
                            expected.push('!');
                        }
                    }
                    85..90 => {
                        assert_eq!(map.get_key_value(search), model.get_key_value(search));
                        assert_eq!(map.contains_key(search), model.contains_key(search));
                    }
                    90..95 => assert_eq!(map.pop_first(), model.pop_first()),
                    _ => assert_eq!(map.pop_last(), model.pop_last()),
                }
                assert_eq!(map.len(), model.len(), "seed {seed}, step {step}");
                assert_eq!(map.first_key_value(), model.first_key_value());
                assert_eq!(map.last_key_value(), model.last_key_value());

                if step % 50 == 0 {
                    assert!(map.iter().eq(model.iter()), "seed {seed}, step {step}");
                    assert!(map.iter_mut().rev().eq(model.iter_mut().rev()));
                }
            }
            assert!(map.into_iter().eq(model), "seed {seed}");
        }
    }
}
