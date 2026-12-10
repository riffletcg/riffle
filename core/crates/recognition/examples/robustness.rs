//! Measure how far `card-dct256-1` moves when a drawn card is photographed, against how far
//! apart different cards are. The crate's README holds the table.
//!
//! ```text
//! cargo run --release -p riffle-core-recognition --example robustness
//! ```

#[path = "../tests/drawn/mod.rs"]
mod drawn;

use riffle_core_api::text_to_bytes;
use riffle_core_recognition::{CARD_DCT, fingerprint_card};

const CARDS: u64 = 200;

fn fingerprint(card: &riffle_core_api::CardPicture) -> Vec<u8> {
    let reading = fingerprint_card(CARD_DCT, card);
    text_to_bytes(&reading.fingerprint.expect("a drawn card is fingerprinted")).unwrap()
}

fn main() {
    let cards: Vec<_> = (0..CARDS).map(|seed| drawn::card(1000 + seed)).collect();
    let index: Vec<_> = cards
        .iter()
        .map(|card| fingerprint(&card.straight_on()))
        .collect();
    let mut apart: Vec<f64> = Vec::new();
    for (at, one) in index.iter().enumerate() {
        apart.extend(
            index[at + 1..]
                .iter()
                .map(|other| drawn::distance(one, other)),
        );
    }
    apart.sort_by(f64::total_cmp);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the share is between nought and one, so the place is in the list"
    )]
    let share = |sorted: &[f64], share: f64| sorted[((sorted.len() - 1) as f64 * share) as usize];
    println!(
        "Different cards differ in: least {:.3}, 1st percentile {:.3}, median {:.3}.\n",
        apart[0],
        share(&apart, 0.01),
        share(&apart, 0.5)
    );
    println!("| Photographed | Mean | 95th percentile | Most | Nearest to its own | Least lead |");
    println!("| --- | ---: | ---: | ---: | ---: | ---: |");
    for (number, (name, shot)) in drawn::conditions().iter().enumerate() {
        let mut own = Vec::new();
        let (mut nearest, mut least_lead) = (0, f64::MAX);
        for (at, card) in cards.iter().enumerate() {
            let seed = number as u64 * CARDS + at as u64;
            let photo = fingerprint(&drawn::photograph(card, shot, seed, (600, 800)));
            let distance = drawn::distance(&photo, &index[at]);
            let other = (index.iter().enumerate())
                .filter(|(other, _)| *other != at)
                .map(|(_, other)| drawn::distance(&photo, other))
                .fold(1.0, f64::min);
            own.push(distance);
            nearest += usize::from(distance < other);
            least_lead = least_lead.min(other - distance);
        }
        own.sort_by(f64::total_cmp);
        println!(
            "| {name} | {:.3} | {:.3} | {:.3} | {nearest} of {CARDS} | {least_lead:.3} |",
            own.iter().sum::<f64>() / own.len() as f64,
            share(&own, 0.95),
            own[own.len() - 1],
        );
    }
}
