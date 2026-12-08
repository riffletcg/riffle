//! Exact probability for card games: draws, opening hands, and paying costs; the interval
//! every share is stated with; the win rate an archetype can expect against a field; and a
//! collection's money, whose ledger transactions are checked and whose gains and losses are
//! worked out by lot, in whole millionths, never in floating point ([`ledger`]).
//!
//! Every chance is computed as a fraction of whole numbers, so it is exact, and is returned
//! with its nearest double, found by integer arithmetic so a native build and a WebAssembly
//! build give the same bits. A share's interval and an expected win rate are computed in
//! floating point by operations that are exactly rounded everywhere, in one order, so they
//! too have the same bits in every build. Arguments that cannot be are answered with a
//! problem, never a panic.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod costs;
mod draws;
mod exact;
mod field;
mod interval;
pub mod ledger;
mod mana;
pub mod money;

pub use field::{MAX_MATCHES, REPLICATES, ResampledMatchups, SEED, bootstrap, expected_win_rate};
pub use mana::{MANA_KINDS, SNOW, mana_cost};

use riffle_core_api::{
    CardGroup, Castability, Chance, Code, Cost, Distribution, Kept, Look, Mulligans, Odds, Problem,
    Proportion, Source, Stamp, saturate,
};

/// The largest deck the functions accept, which bounds the time one call can take.
pub const MAX_POPULATION: u32 = 10_000;
/// The most kinds a cost's symbols may name.
pub const MAX_KINDS: u32 = 6;
/// The most hybrid symbols a cost may have, each of which may be paid in two ways.
pub const MAX_HYBRID: u32 = 10;
/// The level of every interval a share is stated with.
pub const LEVEL: f64 = 0.95;

/// The cards a player has seen by a turn: the opening hand and one draw a turn, less the
/// first turn's draw for the player who goes first. A count past the largest a `u32` holds
/// stays at that largest.
pub fn cards_seen(hand: u32, turn: u32, on_the_play: bool) -> u32 {
    let seen = (u64::from(hand) + u64::from(turn)).saturating_sub(u64::from(on_the_play));
    u32::try_from(seen).unwrap_or(u32::MAX)
}

/// The chance of drawing `wanted` of a deck's `successes` in `draws` cards: exactly, at
/// least, and at most that many. This is the hypergeometric distribution.
pub fn draw(population: u32, successes: u32, draws: u32, wanted: u32) -> Odds {
    let checked = deck(population, draws)
        .and_then(|()| at_most("successes", successes, population))
        .and_then(|()| at_most("wanted", wanted, draws));
    let of = |at_least, at_most| {
        let group = CardGroup {
            size: successes,
            at_least,
            at_most,
        };
        Some(draws::chance(population, &[group], draws).exact())
    };
    let stamp = Stamp::new(None);
    match checked {
        Ok(()) => Odds {
            stamp,
            exactly: of(wanted, Some(wanted)),
            at_least: of(wanted, None),
            at_most: of(0, Some(wanted)),
            problems: Vec::new(),
        },
        Err(problem) => Odds {
            stamp,
            exactly: None,
            at_least: None,
            at_most: None,
            problems: vec![problem],
        },
    }
}

/// The chance of each count of a deck's `successes` among `draws` cards, from none upward:
/// a land-count table's row.
pub fn draw_table(population: u32, successes: u32, draws: u32) -> Distribution {
    let checked =
        deck(population, draws).and_then(|()| at_most("successes", successes, population));
    let exactly = |wanted| {
        let group = CardGroup {
            size: successes,
            at_least: wanted,
            at_most: Some(wanted),
        };
        draws::chance(population, &[group], draws).exact()
    };
    let (chances, problems) = match checked {
        Ok(()) => (
            (0..=successes.min(draws)).map(exactly).collect(),
            Vec::new(),
        ),
        Err(problem) => (Vec::new(), vec![problem]),
    };
    Distribution {
        stamp: Stamp::new(None),
        chances,
        problems,
    }
}

/// The chance that `draws` cards hold, of each group, a number within the group's bounds.
/// The groups are parts of the deck that do not overlap. This is the multivariate
/// hypergeometric distribution.
pub fn draw_groups(population: u32, groups: &[CardGroup], draws: u32) -> Chance {
    let grouped = groups
        .iter()
        .fold(0u32, |sum, group| sum.saturating_add(group.size));
    let checked = deck(population, draws).and_then(|()| at_most("groups", grouped, population));
    let (chance, problems) = match checked {
        Ok(()) => (
            Some(draws::chance(population, groups, draws).exact()),
            Vec::new(),
        ),
        Err(problem) => (None, vec![problem]),
    };
    Chance {
        stamp: Stamp::new(None),
        chance,
        problems,
    }
}

/// A mulligan table: for each look at a fresh hand, the chance of reaching it, of keeping
/// at it, and of having kept by the end of it.
///
/// A look draws `cards` cards from the whole deck and is kept when the number of the deck's
/// `wanted` cards in it is within the look's bounds. A rule that draws seven every time and
/// a rule that draws one fewer each time are both lists of looks.
pub fn mulligans(population: u32, wanted: u32, looks: &[Look]) -> Mulligans {
    let most_cards = looks.iter().map(|look| look.cards).max().unwrap_or(0);
    let checked = deck(population, most_cards).and_then(|()| at_most("wanted", wanted, population));
    let (looks, problems) = match checked {
        Ok(()) => {
            let rows = draws::looks(population, wanted, looks).into_iter();
            let rows = rows.map(|(reached, kept, kept_by_now)| Kept {
                reached: reached.exact(),
                kept: kept.exact(),
                kept_by_now: kept_by_now.exact(),
            });
            (rows.collect(), Vec::new())
        }
        Err(problem) => (Vec::new(), vec![problem]),
    };
    Mulligans {
        stamp: Stamp::new(None),
        looks,
        problems,
    }
}

/// Whether a cost can be paid from the sources among `seen` cards of a deck.
///
/// Each source pays one resource of one kind it makes. A hybrid symbol is paid by a kind it
/// names or in its other way, whichever lets the cost be paid; a symbol that life can pay is
/// always paid with life, so it asks nothing of the sources. With the cards seen by a turn
/// (see [`cards_seen`]) and a cost no larger than the turn's number, this is the chance of
/// playing the card on curve.
pub fn castable(population: u32, sources: &[Source], cost: &Cost, seen: u32) -> Castability {
    let in_deck = sources
        .iter()
        .fold(0u32, |sum, source| sum.saturating_add(source.count));
    let checked = deck(population, seen)
        .and_then(|()| at_most("sources", in_deck, population))
        .and_then(|()| {
            at_most(
                "kinds",
                saturate::<_, u32>(costs::kinds(cost).len()),
                MAX_KINDS,
            )
        })
        .and_then(|()| at_most("hybrid", saturate::<_, u32>(cost.hybrid.len()), MAX_HYBRID));
    let stamp = Stamp::new(None);
    match checked {
        Ok(()) => {
            let (castable, enough) = costs::castable(population, sources, cost, seen);
            Castability {
                stamp,
                given_enough: (!enough.is_zero()).then(|| castable.over(&enough).exact()),
                castable: Some(castable.exact()),
                enough_sources: Some(enough.exact()),
                problems: Vec::new(),
            }
        }
        Err(problem) => Castability {
            stamp,
            castable: None,
            enough_sources: None,
            given_enough: None,
            problems: vec![problem],
        },
    }
}

/// A share of `successes` out of `n`, with its 95 % Wilson score interval.
pub fn wilson(successes: u64, n: u64) -> Proportion {
    let mut proportion = Proportion {
        stamp: Stamp::new(None),
        successes,
        n,
        value: None,
        interval_low: None,
        interval_high: None,
        level: LEVEL,
        method: "wilson".to_owned(),
        method_version: "1".to_owned(),
        problems: Vec::new(),
    };
    match at_most("successes", successes, n) {
        Ok(()) if n > 0 => {
            let (share, low, high) = interval::wilson(successes, n);
            proportion.value = Some(share);
            proportion.interval_low = Some(low);
            proportion.interval_high = Some(high);
        }
        Ok(()) => {}
        Err(problem) => proportion.problems.push(problem),
    }
    proportion
}

/// A deck no larger than the functions accept, and a draw no larger than the deck.
fn deck(population: u32, draws: u32) -> Result<(), Problem> {
    if population > MAX_POPULATION {
        let params = [
            ("name", "population".into()),
            ("value", population.into()),
            ("maximum", MAX_POPULATION.into()),
        ];
        return Err(Problem::new(Code::MathTooLarge, "/population", &params));
    }
    at_most("draws", draws, population)
}

fn at_most(name: &str, value: impl Into<u64>, maximum: impl Into<u64>) -> Result<(), Problem> {
    let (value, maximum) = (value.into(), maximum.into());
    if value <= maximum {
        return Ok(());
    }
    let params = [
        ("name", name.into()),
        ("value", value.into()),
        ("maximum", maximum.into()),
    ];
    Err(Problem::new(
        Code::MathOutOfRange,
        format!("/{name}"),
        &params,
    ))
}
