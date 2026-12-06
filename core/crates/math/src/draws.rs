//! Draws without replacement: how many ways a hand can hold what is asked of it.

use num_bigint::BigUint;
use num_traits::{One, Zero};
use riffle_core_api::{CardGroup, Look};

use crate::exact::Fraction;

/// The number of ways to choose `k` of `n`.
pub(crate) fn choose(n: u32, k: u32) -> BigUint {
    if k > n {
        return BigUint::zero();
    }
    let mut ways = BigUint::one();
    for step in 0..k.min(n - k) {
        ways = ways * (n - step) / (step + 1);
    }
    ways
}

/// Every count of ways to choose `0..=n` of `n`, which a table needs all at once.
pub(crate) fn choose_row(n: u32, up_to: u32) -> Vec<BigUint> {
    let mut row = vec![BigUint::one()];
    for k in 0..up_to.min(n) {
        let next = &row[k as usize] * (n - k) / (k + 1);
        row.push(next);
    }
    row
}

/// The chance that `draws` cards from a deck of `population` hold, of each group, a number
/// of cards within the group's bounds. The groups do not overlap.
pub(crate) fn chance(population: u32, groups: &[CardGroup], draws: u32) -> Fraction {
    // ways[j]: the ways to take j cards from the groups so far with every bound kept.
    let mut ways = vec![BigUint::one()];
    let mut grouped = 0;
    for group in groups {
        grouped += group.size;
        let row = choose_row(group.size, draws);
        let top = group.at_most.unwrap_or(u32::MAX).min(group.size).min(draws);
        let mut next = vec![BigUint::zero(); ways.len() + top as usize];
        for (taken, count) in ways.iter().enumerate() {
            for k in group.at_least..=top {
                next[taken + k as usize] += count * &row[k as usize];
            }
        }
        next.truncate(draws as usize + 1);
        ways = next;
    }
    let others = population - grouped;
    let mut favourable = BigUint::zero();
    for (taken, count) in (0..).zip(&ways) {
        favourable += count * choose(others, draws - taken);
    }
    Fraction::new(favourable, choose(population, draws))
}

/// For each look of a mulligan rule: the chance of reaching it, of keeping at it, and of
/// having kept by the end of it. A look is reached when every look before it was refused.
pub(crate) fn looks(
    population: u32,
    wanted: u32,
    looks: &[Look],
) -> Vec<(Fraction, Fraction, Fraction)> {
    let mut reached = Fraction::one();
    let mut refused_so_far = Fraction::one();
    let mut rows = Vec::new();
    for look in looks {
        let keeps = CardGroup {
            size: wanted,
            at_least: look.keep_at_least,
            at_most: Some(look.keep_at_most),
        };
        let keep = chance(population, &[keeps], look.cards);
        let kept = reached.times(&keep);
        refused_so_far = refused_so_far.times(&keep.complement());
        rows.push((reached.clone(), kept, refused_so_far.complement()));
        reached = refused_so_far.clone();
    }
    rows
}
