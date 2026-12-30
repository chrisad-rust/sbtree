//! Measures `SBtreeSet<u64>` and std's `BTreeSet<u64>` and prints a markdown table for each:
//! cargo bench --bench measure
//!
//! To compare a change, save the tables before and after it:
//! cargo bench --bench measure > before.md
use fastrand::Rng;
use sbtree::SBtreeSet;
use std::{
    collections::BTreeSet,
    hint::black_box,
    time::{Duration, Instant},
};

/// Number of values and how often each measurement is repeated with them.
const SIZES: [(usize, usize); 3] = [(1_000, 300), (10_000, 40), (100_000, 10)];

/// What is measured, so that both sets run the same code.
trait Set: Default + FromIterator<u64> {
    fn len(&self) -> usize;
    fn insert(&mut self, value: u64) -> bool;
    fn remove(&mut self, value: &u64) -> bool;
    fn contains(&self, value: &u64) -> bool;
    fn iter(&self) -> impl Iterator<Item = &u64>;
}
macro_rules! impl_set {
    ($set:ident) => {
        impl Set for $set<u64> {
            fn len(&self) -> usize {
                self.len()
            }
            fn insert(&mut self, value: u64) -> bool {
                self.insert(value)
            }
            fn remove(&mut self, value: &u64) -> bool {
                self.remove(value)
            }
            fn contains(&self, value: &u64) -> bool {
                self.contains(value)
            }
            fn iter(&self) -> impl Iterator<Item = &u64> {
                self.iter()
            }
        }
    };
}
impl_set!(SBtreeSet);
impl_set!(BTreeSet);

/// The values are always the same, so two runs measure the same work.
struct Input {
    ascending: Vec<u64>,
    /// In the set.
    shuffled: Vec<u64>,
    /// Between the values of the set, but not in it.
    missing: Vec<u64>,
}
impl Input {
    fn new(len: usize) -> Self {
        let mut rng = Rng::with_seed(1);
        let ascending: Vec<u64> = (0..len as u64).map(|i| i * 2).collect();
        let mut shuffled = ascending.clone();
        let mut missing: Vec<u64> = ascending.iter().map(|i| i + 1).collect();

        rng.shuffle(&mut shuffled);
        rng.shuffle(&mut missing);
        Self {
            ascending,
            shuffled,
            missing,
        }
    }
    /// Built by random inserts, like a set in real use.
    fn set<S: Set>(&self) -> S {
        self.shuffled.iter().copied().collect()
    }
}

/// Each one returns the time and the number of operations.
type Measurement = fn(&Input) -> (Duration, usize);

fn measurements<S: Set>() -> [(&'static str, Measurement); 8] {
    [
        ("insert ascending", |input| {
            insert::<S>(input.ascending.iter())
        }),
        ("insert descending", |input| {
            insert::<S>(input.ascending.iter().rev())
        }),
        ("insert random", |input| insert::<S>(input.shuffled.iter())),
        ("remove random", |input| {
            let mut set: S = input.set();
            let mut order = input.shuffled.clone();
            Rng::with_seed(2).shuffle(&mut order);

            let start = Instant::now();
            for value in &order {
                black_box(set.remove(value));
            }
            let time = start.elapsed();

            assert_eq!(set.len(), 0);
            (time, order.len())
        }),
        // Removes the oldest value and inserts a new one, so the size stays the same.
        ("remove + insert", |input| {
            let mut set: S = input.set();

            let start = Instant::now();
            for (old, new) in input.shuffled.iter().zip(&input.missing) {
                black_box(set.remove(old));
                black_box(set.insert(*new));
            }
            let time = start.elapsed();

            assert_eq!(set.len(), input.missing.len());
            (time, input.missing.len() * 2)
        }),
        ("find existing", |input| {
            find::<S>(input, &input.shuffled, true)
        }),
        ("find missing", |input| {
            find::<S>(input, &input.missing, false)
        }),
        ("iterate", |input| {
            let set: S = input.set();

            let start = Instant::now();
            for value in set.iter() {
                black_box(value);
            }
            (start.elapsed(), set.len())
        }),
    ]
}

fn insert<'a, S: Set>(values: impl ExactSizeIterator<Item = &'a u64>) -> (Duration, usize) {
    let len = values.len();
    let mut set = S::default();

    let start = Instant::now();
    for value in values {
        black_box(set.insert(*value));
    }
    let time = start.elapsed();

    assert_eq!(set.len(), len);
    (time, len)
}

fn find<S: Set>(input: &Input, values: &[u64], expected: bool) -> (Duration, usize) {
    let set: S = input.set();
    let mut order = values.to_vec();
    Rng::with_seed(3).shuffle(&mut order);

    let start = Instant::now();
    let found = order.iter().filter(|value| set.contains(value)).count();
    let time = start.elapsed();

    assert_eq!(found, if expected { order.len() } else { 0 });
    (time, order.len())
}

/// The fastest run is the one which was disturbed the least by other programs.
fn fastest(measurement: Measurement, input: &Input, repeats: usize) -> f64 {
    (0..repeats)
        .map(|_| {
            let (time, operations) = measurement(input);
            time.as_nanos() as f64 / operations as f64
        })
        .fold(f64::INFINITY, f64::min)
}

fn print_table<S: Set>(title: &str, inputs: &[(Input, usize)]) {
    println!("Nanoseconds per operation, fastest run, `{title}`:\n");
    print!("| {:<17} |", "values");
    SIZES.iter().for_each(|(len, _)| print!(" {len:>8} |"));
    print!("\n| :{} |", "-".repeat(16));
    SIZES.iter().for_each(|_| print!(" {}: |", "-".repeat(7)));
    println!();

    for (name, measurement) in measurements::<S>() {
        print!("| {name:<17} |");
        for (input, repeats) in inputs {
            print!(" {:>8.1} |", fastest(measurement, input, *repeats));
        }
        println!();
    }
}

fn main() {
    let inputs = SIZES.map(|(len, repeats)| (Input::new(len), repeats));

    print_table::<SBtreeSet<u64>>("SBtreeSet<u64>", &inputs);
    println!();
    print_table::<BTreeSet<u64>>("BTreeSet<u64>", &inputs);
}
