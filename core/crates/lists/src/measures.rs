//! How far apart two lists are, and how a list plays.
//!
//! Two zones of lists are as far apart as the swaps that turn one into the other, a swap
//! being one card out and one in. A zone is a multiset: the second copy of a card is a card
//! of its own, so a four-of against a two-of is two swaps.
//!
//! A list's shape is the share of its spells at each mana value, the last share holding
//! every higher one too, and the share of its cards of each card type. A card is read by the
//! front face of its type line; a basic land is a land whether or not the release knows it,
//! and any other card the release lacks is left out, since its types and mana value are
//! unknown. A card of two types counts toward each. Two shapes are as far apart as the
//! straight line between them.

use std::collections::HashMap;

use riffle_core_api::{Code, Distance, Problem, Shape, ShapeCard, Stamp, Swaps, TypeShare, Zone};

/// The mana value whose share holds it and every higher one.
pub const TOP: usize = 7;
/// The most zones whose swaps are measured at once. Their table holds the square of this
/// many counts, 400 MB at the most, which a browser can still hold.
pub const MOST_ZONES: usize = 10_000;
/// The card types a shape counts, in the order it gives them.
pub const TYPES: [&str; 8] = [
    "creature",
    "artifact",
    "enchantment",
    "instant",
    "sorcery",
    "planeswalker",
    "battle",
    "land",
];

/// The swaps between every two of the zones, by their places: the larger of the two sides'
/// own cards. More than [`MOST_ZONES`] zones are refused.
pub fn swaps(zones: &[Zone]) -> Swaps {
    if zones.len() > MOST_ZONES {
        let params = [
            ("name", "zones".into()),
            ("value", zones.len().into()),
            ("maximum", MOST_ZONES.into()),
        ];
        return Swaps {
            stamp: Stamp::default(),
            swaps: Vec::new(),
            problems: vec![Problem::new(Code::MathTooLarge, "/zones", &params)],
        };
    }
    let sorted: Vec<Vec<(&str, u32)>> = zones
        .iter()
        .map(|zone| {
            let mut cards: Vec<(&str, u32)> = zone
                .cards
                .iter()
                .map(|(name, count)| (name.as_str(), *count))
                .collect();
            cards.sort_unstable();
            cards
        })
        .collect();
    let mut swaps = vec![vec![0; zones.len()]; zones.len()];
    for (i, a) in sorted.iter().enumerate() {
        for (j, b) in sorted.iter().enumerate().skip(i + 1) {
            let (ours, theirs) = own(a, b);
            swaps[i][j] = ours.max(theirs);
            swaps[j][i] = swaps[i][j];
        }
    }
    Swaps {
        stamp: Stamp::default(),
        swaps,
        problems: Vec::new(),
    }
}

/// The copies each of two zones, each sorted by name, holds that the other does not. A count
/// past the largest a swap can hold stays at that largest.
fn own(a: &[(&str, u32)], b: &[(&str, u32)]) -> (u32, u32) {
    let (mut ours, mut theirs) = (0_u32, 0_u32);
    let (mut a, mut b) = (a.iter().peekable(), b.iter().peekable());
    loop {
        match (a.peek(), b.peek()) {
            (Some((name, count)), Some((other, held))) => match name.cmp(other) {
                std::cmp::Ordering::Less => {
                    ours = ours.saturating_add(*count);
                    a.next();
                }
                std::cmp::Ordering::Greater => {
                    theirs = theirs.saturating_add(*held);
                    b.next();
                }
                std::cmp::Ordering::Equal => {
                    ours = ours.saturating_add(count.saturating_sub(*held));
                    theirs = theirs.saturating_add(held.saturating_sub(*count));
                    a.next();
                    b.next();
                }
            },
            (Some((_, count)), None) => {
                ours = ours.saturating_add(*count);
                a.next();
            }
            (None, Some((_, held))) => {
                theirs = theirs.saturating_add(*held);
                b.next();
            }
            (None, None) => return (ours, theirs),
        }
    }
}

/// A main deck's shape, from its cards. The copies are counted in 64 bits, so no list of
/// cards a host can hold overflows them.
pub fn shape(cards: &[ShapeCard]) -> Shape {
    let mut curve = [0u64; TOP + 1];
    let mut types: HashMap<&str, u64> = HashMap::new();
    let (mut counted, mut spells) = (0, 0);
    for card in cards {
        let words = card_types(card);
        let count = u64::from(card.count);
        if !words.is_empty() {
            counted += count;
            for kind in TYPES.iter().filter(|kind| words.contains(kind)) {
                *types.entry(kind).or_default() += count;
            }
            if !words.contains(&"land") {
                spells += count;
                // Truncated toward zero, so a cost of one half is in the share of none.
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a float casts by saturating, so a cost below nought falls in the first share"
                )]
                let bucket = (card.mana_value.trunc() as usize).min(TOP);
                curve[bucket] += count;
            }
        }
    }
    let share = |held: u64, of: u64| {
        if of > 0 { held as f64 / of as f64 } else { 0.0 }
    };
    Shape {
        stamp: Stamp::default(),
        curve: curve.iter().map(|held| share(*held, spells)).collect(),
        types: TYPES
            .iter()
            .map(|kind| TypeShare {
                card_type: (*kind).to_owned(),
                share: share(types.get(kind).copied().unwrap_or(0), counted),
            })
            .collect(),
    }
}

/// The card types of a card's front face, in lower case; a basic land with no type line is
/// a land.
fn card_types(card: &ShapeCard) -> Vec<&'static str> {
    match card.type_line.as_deref().filter(|line| !line.is_empty()) {
        Some(line) => {
            let front = line.split(" // ").next().unwrap_or_default();
            let types = front.split('—').next().unwrap_or_default().to_lowercase();
            let words: Vec<&str> = types.split_whitespace().collect();
            TYPES
                .into_iter()
                .filter(|kind| words.contains(kind))
                .collect()
        }
        None if card.basic => vec!["land"],
        None => Vec::new(),
    }
}

/// How far apart two shapes are: the straight line between them, correctly rounded but in
/// the rarest of cases, and the same in every build.
///
/// The squares are summed exactly as pairs of doubles, after scaling by a power of two so
/// that nothing overflows or underflows, and the square root is corrected once by Newton's
/// step (the method of CPython's `math.dist`, so a host in Python gets the same bits).
/// Shapes of different lengths are refused, as `math.dist` refuses them, with the longer
/// named and the shorter's length as its most.
pub fn distance(a: &[f64], b: &[f64]) -> Distance {
    if a.len() != b.len() {
        let ((name, longer), shorter) = if a.len() > b.len() {
            (("a", a.len()), b.len())
        } else {
            (("b", b.len()), a.len())
        };
        let params = [
            ("name", name.into()),
            ("value", longer.into()),
            ("maximum", shorter.into()),
        ];
        return Distance {
            stamp: Stamp::default(),
            distance: None,
            problems: vec![Problem::new(
                Code::MathOutOfRange,
                format!("/{name}"),
                &params,
            )],
        };
    }
    let differences: Vec<f64> = a.iter().zip(b).map(|(a, b)| (a - b).abs()).collect();
    Distance {
        stamp: Stamp::default(),
        distance: Some(norm(&differences)),
        problems: Vec::new(),
    }
}

/// The Euclidean norm of a vector of magnitudes.
fn norm(values: &[f64]) -> f64 {
    let largest = values.iter().copied().fold(0.0, f64::max);
    if largest.is_infinite() {
        return largest;
    }
    if values.iter().any(|value| value.is_nan()) {
        return f64::NAN;
    }
    if largest == 0.0 || values.len() <= 1 {
        return largest;
    }
    let (_, exponent) = frexp(largest);
    if exponent < -1023 {
        let scaled: Vec<f64> = values
            .iter()
            .map(|value| value / f64::MIN_POSITIVE)
            .collect();
        return f64::MIN_POSITIVE * norm(&scaled);
    }
    let scale = 2f64.powi(-exponent);
    let (mut sum, mut low_products, mut low_sums) = (1.0, 0.0, 0.0);
    for value in values {
        let x = value * scale;
        let (high, low) = product(x, x);
        let (summed, carried) = fast_sum(sum, high);
        sum = summed;
        low_products += low;
        low_sums += carried;
    }
    let mut root = (sum - 1.0 + (low_products + low_sums)).sqrt();
    let (high, low) = product(-root, root);
    let (summed, carried) = fast_sum(sum, high);
    low_products += low;
    low_sums += carried;
    let residue = summed - 1.0 + (low_products + low_sums);
    root += residue / (2.0 * root);
    root / scale
}

/// A product as the double nearest it and what that double leaves out.
fn product(x: f64, y: f64) -> (f64, f64) {
    let high = x * y;
    (high, x.mul_add(y, -high))
}

/// A sum as the double nearest it and what that double leaves out, when `a` is the larger.
fn fast_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    (sum, b - (sum - a))
}

/// A positive finite double as a fraction in [0.5, 1) and a power of two.
fn frexp(value: f64) -> (f64, i32) {
    let bits = value.to_bits();
    let stored = ((bits >> 52) & 0x7ff) as i32;
    if stored == 0 {
        let (fraction, exponent) = frexp(value * 2f64.powi(64));
        return (fraction, exponent - 64);
    }
    let fraction = f64::from_bits((bits & !(0x7ff << 52)) | (1022 << 52));
    (fraction, stored - 1022)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frexp_gives_a_fraction_from_one_half_to_one_and_its_power_of_two() {
        for value in [1.0, 0.75, 3.0, 1e-310, f64::MIN_POSITIVE, 1e200] {
            let (fraction, exponent) = frexp(value);
            assert!((0.5..1.0).contains(&fraction), "{value}");
            assert_eq!(fraction * 2f64.powi(exponent + 100), value * 2f64.powi(100));
        }
    }

    #[test]
    fn the_distance_of_a_three_four_five_triangle_is_five() {
        assert_eq!(distance(&[0.0, 0.0], &[3.0, 4.0]).distance, Some(5.0));
        assert_eq!(distance(&[1.0], &[0.25]).distance, Some(0.75));
        assert_eq!(distance(&[], &[]).distance, Some(0.0));
    }

    #[test]
    fn shapes_of_different_lengths_are_refused_by_the_longer() {
        let refused = distance(&[0.0], &[0.0, 1.0, 2.0]);
        assert_eq!(refused.distance, None);
        let problem = &refused.problems[0];
        assert_eq!(
            (problem.code.as_str(), problem.path.as_str()),
            ("math.out_of_range", "/b")
        );
        assert_eq!(problem.params["value"], 3_u32.into());
        assert_eq!(problem.params["maximum"], 1_u32.into());
    }

    #[test]
    fn counts_at_their_largest_neither_overflow_a_shape_nor_a_swap() {
        let card = |type_line: &str| ShapeCard {
            count: u32::MAX,
            type_line: Some(type_line.to_owned()),
            mana_value: 2.0,
            basic: false,
        };
        let shaped = shape(&[card("Instant"), card("Instant"), card("Land")]);
        assert_eq!(shaped.curve[2], 1.0);
        assert_eq!(shaped.types[3].share, 2.0 / 3.0);
        let zone = |names: &[&str]| Zone {
            cards: names
                .iter()
                .map(|name| ((*name).to_owned(), u32::MAX))
                .collect(),
        };
        let swapped = swaps(&[zone(&["a", "b"]), zone(&[])]);
        assert_eq!(swapped.swaps[0][1], u32::MAX);
    }

    #[test]
    fn more_zones_than_a_table_can_hold_are_refused() {
        let zones = vec![
            Zone {
                cards: HashMap::new()
            };
            MOST_ZONES + 1
        ];
        let refused = swaps(&zones);
        assert!(refused.swaps.is_empty());
        assert_eq!(refused.problems[0].code, "math.too_large");
    }
}
