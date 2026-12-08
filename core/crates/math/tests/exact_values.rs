//! Every function against values worked by hand or counted by an independent method: the
//! hands of a small deck listed one by one.

use std::collections::HashMap;

use proptest::prelude::*;
use riffle_core_api::{CardGroup, Cost, Exact, Hybrid, Look, Source};
use riffle_core_math::{
    MAX_POPULATION, cards_seen, castable, draw, draw_groups, draw_table, mulligans,
};

/// A fraction in lowest terms, by Euclid's algorithm on machine integers.
fn lowest(numerator: u128, denominator: u128) -> (String, String) {
    let (mut a, mut b) = (numerator, denominator);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    ((numerator / a).to_string(), (denominator / a).to_string())
}

fn assert_is(exact: &Exact, numerator: u128, denominator: u128) {
    let expected = lowest(numerator, denominator);
    assert_eq!(
        (exact.numerator.clone(), exact.denominator.clone()),
        expected
    );
    assert_eq!(exact.value, numerator as f64 / denominator as f64);
}

/// Every hand of `size` cards from a deck, each card once.
fn hands<T: Copy>(deck: &[T], size: usize) -> Vec<Vec<T>> {
    match (size, deck) {
        (0, _) => vec![Vec::new()],
        (_, []) => Vec::new(),
        (_, [first, rest @ ..]) => {
            let mut with = hands(rest, size - 1);
            with.iter_mut().for_each(|hand| hand.push(*first));
            with.extend(hands(rest, size));
            with
        }
    }
}

#[test]
fn three_lands_in_seven_cards_from_twenty_four_in_sixty() {
    // C(24,3) = 2024, C(36,4) = 58905, C(60,7) = 386206920.
    let odds = draw(60, 24, 7, 3);
    assert_is(&odds.exactly.unwrap(), 2024 * 58_905, 386_206_920);
}

#[test]
fn no_land_in_seven_cards_from_twenty_four_in_sixty() {
    // C(36,7) = 8347680 hands hold no land.
    let odds = draw(60, 24, 7, 0);
    assert_is(&odds.at_most.unwrap(), 8_347_680, 386_206_920);
    assert_is(&odds.at_least.unwrap(), 1, 1);
}

#[test]
fn at_least_one_ace_in_five_cards() {
    // C(48,5) = 1712304 of the C(52,5) = 2598960 hands hold no ace.
    let odds = draw(52, 4, 5, 1);
    assert_is(&odds.at_least.unwrap(), 2_598_960 - 1_712_304, 2_598_960);
}

#[test]
fn two_cards_from_a_deck_of_four_with_two_wanted() {
    // The six hands: one holds both wanted cards, one holds neither, four hold one.
    let table = draw_table(4, 2, 2);
    let expected = [(1, 6), (4, 6), (1, 6)];
    assert_eq!(table.chances.len(), expected.len());
    for (chance, (numerator, denominator)) in table.chances.iter().zip(expected) {
        assert_is(chance, numerator, denominator);
    }
}

#[test]
fn groups_agree_with_listing_every_hand() {
    // Twelve cards: 4 of group a, 3 of group b, 5 others. Five drawn; at least 1 of a and
    // between 1 and 2 of b.
    let deck: Vec<char> = "aaaabbbooooo".chars().collect();
    let all = hands(&deck, 5);
    let count = |hand: &[char], group| hand.iter().filter(|card| **card == group).count();
    let fits = all
        .iter()
        .filter(|hand| count(hand, 'a') >= 1 && (1..=2).contains(&count(hand, 'b')));
    let groups = [
        CardGroup {
            size: 4,
            at_least: 1,
            at_most: None,
        },
        CardGroup {
            size: 3,
            at_least: 1,
            at_most: Some(2),
        },
    ];
    let chance = draw_groups(12, &groups, 5).chance.unwrap();
    assert_is(&chance, fits.count() as u128, all.len() as u128);
    assert_eq!(all.len(), 792);
}

#[test]
fn a_mulligan_table_for_a_deck_of_four_worked_by_hand() {
    // Two cards drawn, kept with exactly one wanted card: a keep is 4 hands of 6, so 2/3.
    let look = Look {
        cards: 2,
        keep_at_least: 1,
        keep_at_most: 1,
    };
    let table = mulligans(4, 2, &[look.clone(), look]);
    let first = &table.looks[0];
    assert_is(&first.reached, 1, 1);
    assert_is(&first.kept, 2, 3);
    assert_is(&first.kept_by_now, 2, 3);
    let second = &table.looks[1];
    assert_is(&second.reached, 1, 3);
    assert_is(&second.kept, 2, 9);
    assert_is(&second.kept_by_now, 8, 9);
}

#[test]
fn three_looks_at_seven_cards_keep_as_often_as_one_minus_three_refusals() {
    // Keep two to five lands of seven cards, twenty-four lands in sixty.
    let look = Look {
        cards: 7,
        keep_at_least: 2,
        keep_at_most: 5,
    };
    let table = mulligans(60, 24, &[look.clone(), look.clone(), look]);
    let keep: u128 = [(2, 5), (3, 4), (4, 3), (5, 2)]
        .iter()
        .map(|(lands, spells)| choose(24, *lands) * choose(36, *spells))
        .sum();
    let hands = choose(60, 7);
    let refuse = hands - keep;
    assert_is(&table.looks[0].kept, keep, hands);
    assert_is(
        &table.looks[2].kept_by_now,
        hands.pow(3) - refuse.pow(3),
        hands.pow(3),
    );
}

fn choose(n: u128, k: u128) -> u128 {
    (0..k).fold(1, |ways, step| ways * (n - step) / (step + 1))
}

/// Whether sources can pay a cost, by trying every way to give each named resource a source.
/// Whether sources can pay symbols, each by a source of its own that makes one of the
/// symbol's kinds, and as many more of any kind.
fn can_pay(sources: &[&[&str]], named: &[&[&str]], generic: usize) -> bool {
    fn assign(sources: &[&[&str]], used: &mut Vec<bool>, named: &[&[&str]]) -> bool {
        let Some((kinds, rest)) = named.split_first() else {
            return true;
        };
        for at in 0..sources.len() {
            if !used[at] && kinds.iter().any(|kind| sources[at].contains(kind)) {
                used[at] = true;
                let paid = assign(sources, used, rest);
                used[at] = false;
                if paid {
                    return true;
                }
            }
        }
        false
    }
    sources.len() >= named.len() + generic
        && assign(sources, &mut vec![false; sources.len()], named)
}

#[test]
fn paying_a_cost_agrees_with_listing_every_hand() {
    // Twelve cards: 3 sources of g, 2 of g or u, 2 of u, 1 of r, and 4 that are no source.
    let groups: [(&[&str], u32); 4] = [(&["g"], 3), (&["g", "u"], 2), (&["u"], 2), (&["r"], 1)];
    let mut deck: Vec<Option<&[&str]>> = vec![None; 4];
    for (makes, count) in groups {
        deck.extend(std::iter::repeat_n(Some(makes), count as usize));
    }
    let sources: Vec<Source> = groups
        .iter()
        .map(|(makes, count)| Source {
            makes: makes.iter().map(|kind| (*kind).to_owned()).collect(),
            count: *count,
        })
        .collect();
    // One g, one u, and one of any kind, from five cards seen.
    let cost = Cost {
        kinds: HashMap::from([("g".to_owned(), 1), ("u".to_owned(), 1)]),
        generic: 1,
        hybrid: Vec::new(),
    };
    let all = hands(&deck, 5);
    let seen_sources = |hand: &[Option<&'static [&'static str]>]| {
        hand.iter().flatten().copied().collect::<Vec<_>>()
    };
    let payable = all
        .iter()
        .filter(|hand| can_pay(&seen_sources(hand), &[&["g"], &["u"]], 1))
        .count();
    let enough = all
        .iter()
        .filter(|hand| seen_sources(hand).len() >= 3)
        .count();
    let result = castable(12, &sources, &cost, 5);
    assert_is(
        &result.castable.unwrap(),
        payable as u128,
        all.len() as u128,
    );
    assert_is(
        &result.enough_sources.unwrap(),
        enough as u128,
        all.len() as u128,
    );
    assert_is(
        &result.given_enough.unwrap(),
        payable as u128,
        enough as u128,
    );
}

#[test]
fn paying_hybrid_symbols_agrees_with_listing_every_hand() {
    // The twelve cards above. The cost is {g}{g/u}{2/r}{u/P}: life pays the Phyrexian
    // symbol, and {2/r} is paid by an r or by two of any kind.
    let groups: [(&[&str], u32); 4] = [(&["g"], 3), (&["g", "u"], 2), (&["u"], 2), (&["r"], 1)];
    let mut deck: Vec<Option<&[&str]>> = vec![None; 4];
    for (makes, count) in groups {
        deck.extend(std::iter::repeat_n(Some(makes), count as usize));
    }
    let sources: Vec<Source> = groups
        .iter()
        .map(|(makes, count)| Source {
            makes: makes.iter().map(|kind| (*kind).to_owned()).collect(),
            count: *count,
        })
        .collect();
    let hybrid = |kinds: &[&str], generic, life| Hybrid {
        kinds: kinds.iter().map(|kind| (*kind).to_owned()).collect(),
        generic,
        life,
    };
    let cost = Cost {
        kinds: HashMap::from([("g".to_owned(), 1)]),
        generic: 0,
        hybrid: vec![
            hybrid(&["g", "u"], 0, false),
            hybrid(&["r"], 2, false),
            hybrid(&["u"], 0, true),
        ],
    };
    for seen in [4, 6] {
        let all = hands(&deck, seen);
        let sources_in = |hand: &Vec<Option<&'static [&'static str]>>| {
            hand.iter().flatten().copied().collect::<Vec<_>>()
        };
        let payable = all
            .iter()
            .filter(|hand| {
                let seen = sources_in(hand);
                can_pay(&seen, &[&["g"], &["g", "u"], &["r"]], 0)
                    || can_pay(&seen, &[&["g"], &["g", "u"]], 2)
            })
            .count();
        let enough = all
            .iter()
            .filter(|hand| sources_in(hand).len() >= 3)
            .count();
        let result = castable(12, &sources, &cost, u32::try_from(seen).unwrap());
        assert_is(
            &result.castable.unwrap(),
            payable as u128,
            all.len() as u128,
        );
        assert_is(
            &result.enough_sources.unwrap(),
            enough as u128,
            all.len() as u128,
        );
    }
}

#[test]
fn a_symbol_no_source_and_no_other_way_can_pay_is_never_paid() {
    let sources = [Source {
        makes: vec!["R".to_owned()],
        count: 20,
    }];
    let cost = Cost {
        kinds: HashMap::new(),
        generic: 0,
        hybrid: vec![Hybrid {
            kinds: Vec::new(),
            generic: 0,
            life: false,
        }],
    };
    assert_eq!(
        castable(60, &sources, &cost, 7).castable.unwrap().numerator,
        "0"
    );
}

#[test]
fn a_cost_of_one_kind_is_a_draw_of_that_kind_s_sources_and_of_all_sources() {
    // Two of one kind and one more: at least two of the 14 red sources and three of the 24
    // sources in all, among nine cards of sixty.
    let sources = [
        Source {
            makes: vec!["r".to_owned()],
            count: 14,
        },
        Source {
            makes: vec!["g".to_owned()],
            count: 10,
        },
    ];
    let cost = Cost {
        kinds: HashMap::from([("r".to_owned(), 2)]),
        generic: 1,
        hybrid: Vec::new(),
    };
    let mut payable = 0;
    for red in 2..=9 {
        for green in 0..=9 - red {
            if red + green >= 3 {
                payable += choose(14, red) * choose(10, green) * choose(36, 9 - red - green);
            }
        }
    }
    let result = castable(60, &sources, &cost, 9);
    assert_is(&result.castable.unwrap(), payable, choose(60, 9));
}

#[test]
fn the_cards_seen_by_a_turn_count_the_hand_and_the_draws() {
    assert_eq!(cards_seen(7, 1, true), 7);
    assert_eq!(cards_seen(7, 1, false), 8);
    assert_eq!(cards_seen(7, 4, true), 10);
}

#[test]
fn numbers_at_their_largest_give_an_answer_and_never_overflow() {
    assert_eq!(cards_seen(u32::MAX, u32::MAX, false), u32::MAX);
    assert_eq!(cards_seen(u32::MAX, 1, true), u32::MAX);
    let sources = [Source {
        makes: vec!["R".to_owned(), "G".to_owned()],
        count: 20,
    }];
    let cost = |kinds: &[(&str, u32)], generic| Cost {
        kinds: kinds
            .iter()
            .map(|(kind, count)| ((*kind).to_owned(), *count))
            .collect(),
        generic,
        hybrid: Vec::new(),
    };
    let never = [
        cost(&[("R", 1)], u32::MAX),
        cost(&[("R", u32::MAX), ("G", u32::MAX)], 0),
        cost(&[("R", u32::MAX)], u32::MAX),
    ];
    for cost in never {
        let paid = castable(60, &sources, &cost, 7);
        assert!(paid.problems.is_empty(), "{:?}", paid.problems);
        assert_eq!(paid.castable.unwrap().numerator, "0");
    }
}

#[test]
fn arguments_that_cannot_be_are_problems_with_no_value() {
    let more_draws_than_cards = draw(40, 17, 41, 1);
    assert_eq!(more_draws_than_cards.problems[0].code, "math.out_of_range");
    assert_eq!(more_draws_than_cards.problems[0].path, "/draws");
    assert!(more_draws_than_cards.exactly.is_none());
    let too_big = draw_table(MAX_POPULATION + 1, 1, 1);
    assert_eq!(too_big.problems[0].code, "math.too_large");
    let groups_larger_than_deck = draw_groups(
        10,
        &[CardGroup {
            size: 11,
            at_least: 0,
            at_most: None,
        }],
        1,
    );
    assert_eq!(groups_larger_than_deck.problems[0].path, "/groups");
}

proptest! {
    #[test]
    fn a_table_s_chances_sum_to_one_and_agree_with_the_tails(
        population in 1u32..=40, successes in 0u32..=40, draws in 0u32..=40, wanted in 0u32..=40,
    ) {
        let (successes, draws) = (successes.min(population), draws.min(population));
        let wanted = wanted.min(draws);
        let hands = choose(u128::from(population), u128::from(draws));
        let scaled = |exact: &Exact| {
            let numerator: u128 = exact.numerator.parse().unwrap();
            let denominator: u128 = exact.denominator.parse().unwrap();
            numerator * (hands / denominator)
        };
        let table = draw_table(population, successes, draws);
        prop_assert_eq!(table.chances.iter().map(scaled).sum::<u128>(), hands);
        let odds = draw(population, successes, draws, wanted);
        let below: u128 = table.chances.iter().take(wanted as usize).map(scaled).sum();
        prop_assert_eq!(scaled(&odds.at_least.unwrap()), hands - below);
        prop_assert_eq!(scaled(&odds.at_most.unwrap()) , below + table.chances.get(wanted as usize).map_or(0, scaled));
    }
}
