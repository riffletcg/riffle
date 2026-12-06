//! Paying a cost from the resource sources among the cards seen.
//!
//! A source pays one resource of one of the kinds it makes. A cost of named kinds and a
//! generic part can be paid when each named resource can be given a source of its own that
//! makes its kind, and the sources seen number at least the whole cost.

use std::collections::BTreeMap;

use num_bigint::BigUint;
use num_traits::{One, Zero};
use riffle_core_api::{Cost, Source};

use crate::draws::{choose, choose_row};
use crate::exact::Fraction;

/// The chance the sources among `seen` cards can pay the cost, and the chance they number
/// at least the cost's total.
pub(crate) fn castable(
    population: u32,
    sources: &[Source],
    cost: &Cost,
    seen: u32,
) -> (Fraction, Fraction) {
    let kinds: Vec<(&String, u32)> = {
        let named: BTreeMap<_, _> = cost.kinds.iter().filter(|(_, count)| **count > 0).collect();
        named
            .into_iter()
            .map(|(kind, count)| (kind, *count))
            .collect()
    };
    let total = cost.generic + kinds.iter().map(|(_, count)| count).sum::<u32>();
    // Each set of the cost's kinds, as a mask, and how many resources of those kinds the
    // cost asks for. By Hall's theorem the named part can be paid exactly when, for every
    // set, at least that many sources seen make a kind in the set.
    let needs: Vec<(u32, u32)> = (1..1u32 << kinds.len())
        .map(|set| {
            let wanted = kinds
                .iter()
                .enumerate()
                .filter(|(at, _)| set >> at & 1 == 1);
            (set, wanted.map(|(_, (_, count))| count).sum())
        })
        .collect();

    // Sources that make the same of the cost's kinds are alike here.
    let mut alike: BTreeMap<u32, u32> = BTreeMap::new();
    for source in sources {
        let makes = |(at, (kind, _)): (usize, &(&String, u32))| {
            source.makes.contains(kind).then_some(1 << at)
        };
        let mask = kinds.iter().enumerate().filter_map(makes).sum();
        *alike.entry(mask).or_default() += source.count;
    }

    // ways[(drawn, met)]: the ways to draw `drawn` sources from the groups so far, where
    // `met` holds, for each set of kinds, the sources drawn that serve it, capped at need.
    let mut ways: BTreeMap<(u32, Vec<u32>), BigUint> = BTreeMap::new();
    ways.insert((0, vec![0; needs.len()]), BigUint::one());
    for (mask, count) in &alike {
        let row = choose_row(*count, seen);
        let mut next: BTreeMap<(u32, Vec<u32>), BigUint> = BTreeMap::new();
        for ((drawn, met), so_far) in &ways {
            for k in 0..=(*count).min(seen - drawn) {
                let met = needs.iter().zip(met).map(|((set, need), have)| {
                    if set & mask == 0 {
                        *have
                    } else {
                        (have + k).min(*need)
                    }
                });
                *next.entry((drawn + k, met.collect())).or_default() += so_far * &row[k as usize];
            }
        }
        ways = next;
    }

    let others = population - alike.values().sum::<u32>();
    let (mut payable, mut enough) = (BigUint::zero(), BigUint::zero());
    for ((drawn, met), count) in &ways {
        if *drawn >= total {
            let hands = count * choose(others, seen - drawn);
            if needs.iter().zip(met).all(|((_, need), have)| have == need) {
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
