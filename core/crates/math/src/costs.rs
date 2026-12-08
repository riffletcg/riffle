//! Paying a cost from the resource sources among the cards seen.
//!
//! A source pays one resource of one of the kinds it makes. A cost is a number of resources
//! of any kind and a number of symbols, each paid by one resource of a kind it names. A
//! hybrid symbol names several kinds, any one of which pays it, and may be paid instead by
//! resources of any kind or by life. A cost can be paid when, for one way of paying its
//! hybrid symbols, each symbol can be given a source of its own that makes a kind it names,
//! and the sources seen number at least the whole of that way.
//!
//! By Hall's theorem, symbols can be given sources of their own exactly when, for every set
//! of kinds, the sources seen that make a kind in the set number at least the symbols that
//! name only kinds in the set.

use std::collections::{BTreeMap, BTreeSet};

use num_bigint::BigUint;
use num_traits::{One, Zero};
use riffle_core_api::{Cost, Source};

use crate::draws::{choose, choose_row};
use crate::exact::Fraction;

/// The kinds a cost's symbols name, in order: those its named part asks for and those of its
/// hybrid symbols that are not paid with life. Life is always there to pay, so a symbol it
/// can pay asks nothing of the sources.
pub(crate) fn kinds(cost: &Cost) -> BTreeSet<&String> {
    let named = cost.kinds.iter().filter(|(_, count)| **count > 0);
    let hybrid = cost.hybrid.iter().filter(|symbol| !symbol.life);
    named
        .map(|(kind, _)| kind)
        .chain(hybrid.flat_map(|symbol| &symbol.kinds))
        .collect()
}

/// One way of paying a cost: how many symbols name each set of kinds, as a mask, and how many
/// resources of any kind it takes.
struct Way {
    symbols: BTreeMap<u32, u64>,
    generic: u64,
}

impl Way {
    /// How many resources of a set's kinds the way asks for: the symbols that name only
    /// kinds in the set.
    fn need(&self, set: u32) -> u64 {
        let within = self.symbols.iter().filter(|(mask, _)| *mask & !set == 0);
        within.map(|(_, count)| count).sum()
    }

    /// How many sources the way takes in all.
    fn total(&self) -> u64 {
        self.generic + self.symbols.values().sum::<u64>()
    }
}

/// Every way of paying a cost's symbols: each hybrid symbol that resources of any kind can
/// pay is paid either by a resource of a kind it names or by those resources. A way with a
/// symbol no source can pay is left out.
fn ways(cost: &Cost, kinds: &[&String]) -> Vec<Way> {
    let mask = |named: &[String]| {
        let bit = |(at, kind): (usize, &&String)| named.contains(kind).then_some(1 << at);
        kinds.iter().enumerate().filter_map(bit).sum::<u32>()
    };
    let mut fixed = Way {
        symbols: BTreeMap::new(),
        generic: u64::from(cost.generic),
    };
    for (kind, count) in cost.kinds.iter().filter(|(_, count)| **count > 0) {
        *fixed
            .symbols
            .entry(mask(std::slice::from_ref(kind)))
            .or_default() += u64::from(*count);
    }
    // Symbols alike in their kinds and their generic number are paid alike, so a way is how
    // many of each such group are paid by resources of any kind.
    let mut either: BTreeMap<(u32, u32), u64> = BTreeMap::new();
    for symbol in cost.hybrid.iter().filter(|symbol| !symbol.life) {
        let symbol_mask = mask(&symbol.kinds);
        if symbol.generic == 0 {
            *fixed.symbols.entry(symbol_mask).or_default() += 1;
        } else {
            *either.entry((symbol_mask, symbol.generic)).or_default() += 1;
        }
    }
    let mut ways = vec![fixed];
    for ((symbol_mask, generic), count) in either {
        ways = ways
            .into_iter()
            .flat_map(|way| {
                (0..=count).map(move |by_generic| {
                    let mut symbols = way.symbols.clone();
                    if count > by_generic {
                        *symbols.entry(symbol_mask).or_default() += count - by_generic;
                    }
                    Way {
                        symbols,
                        generic: way.generic + by_generic * u64::from(generic),
                    }
                })
            })
            .collect();
    }
    ways.retain(|way| !way.symbols.contains_key(&0));
    ways
}

/// The chance the sources among `seen` cards can pay the cost, and the chance they number
/// at least the fewest any way of paying it takes.
pub(crate) fn castable(
    population: u32,
    sources: &[Source],
    cost: &Cost,
    seen: u32,
) -> (Fraction, Fraction) {
    let kinds: Vec<&String> = kinds(cost).into_iter().collect();
    let ways = ways(cost, &kinds);
    let sets: Vec<u32> = (1..1u32 << kinds.len()).collect();
    // What each way needs of each set of kinds. A need past the deck's size can never be
    // met, so it is kept at one more than that.
    let most = u64::from(population) + 1;
    let needs: Vec<Vec<u32>> = ways
        .iter()
        .map(|way| {
            let need = |set: &u32| u32::try_from(way.need(*set).min(most)).unwrap_or(u32::MAX);
            sets.iter().map(need).collect()
        })
        .collect();
    // Sources drawn are counted for a set up to the most any way needs of it.
    let caps: Vec<u32> = (0..sets.len())
        .map(|at| needs.iter().map(|need| need[at]).max().unwrap_or(0))
        .collect();

    // Sources that make the same of the cost's kinds are alike here.
    let mut alike: BTreeMap<u32, u32> = BTreeMap::new();
    for source in sources {
        let makes = |(at, kind): (usize, &&String)| source.makes.contains(kind).then_some(1 << at);
        let mask = kinds.iter().enumerate().filter_map(makes).sum();
        *alike.entry(mask).or_default() += source.count;
    }

    // drawn_ways[(drawn, met)]: the ways to draw `drawn` sources from the groups so far,
    // where `met` holds, for each set of kinds, the sources drawn that make a kind in it,
    // capped at the most any way needs.
    let mut drawn_ways: BTreeMap<(u32, Vec<u32>), BigUint> = BTreeMap::new();
    drawn_ways.insert((0, vec![0; sets.len()]), BigUint::one());
    for (mask, count) in &alike {
        let row = choose_row(*count, seen);
        let mut next: BTreeMap<(u32, Vec<u32>), BigUint> = BTreeMap::new();
        for ((drawn, met), so_far) in &drawn_ways {
            for k in 0..=(*count).min(seen - drawn) {
                let met = sets.iter().zip(met).zip(&caps).map(|((set, have), cap)| {
                    if set & mask == 0 {
                        *have
                    } else {
                        (have + k).min(*cap)
                    }
                });
                *next.entry((drawn + k, met.collect())).or_default() += so_far * &row[k as usize];
            }
        }
        drawn_ways = next;
    }

    let fewest = ways.iter().map(Way::total).min();
    let others = population - alike.values().sum::<u32>();
    let (mut payable, mut enough) = (BigUint::zero(), BigUint::zero());
    for ((drawn, met), count) in &drawn_ways {
        let drawn_enough = |total: u64| u64::from(*drawn) >= total;
        if fewest.is_some_and(drawn_enough) {
            let hands = count * choose(others, seen - drawn);
            let pays = |(way, need): (&Way, &Vec<u32>)| {
                drawn_enough(way.total()) && met.iter().zip(need).all(|(have, need)| have >= need)
            };
            if ways.iter().zip(&needs).any(pays) {
                payable += &hands;
            }
            enough += hands;
        }
    }
    let hands = choose(population, seen);
    (
        Fraction::new(payable, hands.clone()),
        Fraction::new(enough, hands),
    )
}
