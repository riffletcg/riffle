//! Randomness from a seed: one portable generator, and one stream of it for every game.
//!
//! A run has one seed. Each game, and each replicate of a resampling, draws from its own
//! stream, found from the seed, what the stream is for, and its index, so a result does not
//! depend on how many threads computed it or in what order. The generator is ChaCha with
//! eight rounds; only 32-bit words are drawn from it, and a number below a bound is found
//! from them here, so no value depends on a machine's word size or on another library's
//! sampling.
//!
//! The streams a run draws from are placed so that no two share one. Each use has a key of
//! its own, and under it each stream has an index:
//!
//! | Use | Index | Drawn from by |
//! |---|---|---|
//! | games | `game`, below 2^32 | a run's numbered game: its deal and every random choice its rules make ([`Stream::game`]) |
//! | games | `(seat + 1) * 2^32 + game` | a seat's draft picks in a numbered game ([`Stream::picks`]) |
//! | replicates | the first replicate's index, plus the replicate | a bootstrap's replicates |
//! | policies | `seat * 2^40 + decision`, seats below 2^22 | a seat's policy at its numbered decision ([`Stream::decision`]) |
//! | policies | `2^62 + game` | what a numbered game's policies are seeded from ([`Stream::seating`]) |
//!
//! A stream split from another ([`Stream::split`]) has a key of its own, from the other's
//! next 64 bits, so it shares no stream with the table above.

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

use crate::state::PlayerId;

/// The generator's name, as a run record gives it.
pub const NAME: &str = "chacha8";
/// The version of the way streams are keyed and bounded numbers are drawn. A change that
/// would alter any value drawn is a new version.
pub const VERSION: &str = "1";

/// What a stream is for. Streams for different uses never share values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// The games of a run, one stream to a game.
    Games = 0,
    /// The replicates of a bootstrap, one stream to a replicate.
    Replicates = 1,
    /// The decisions a seat's policy makes, one stream to a decision.
    Policies = 2,
}

/// A run's games are numbered below this.
pub const GAMES: u64 = 1 << 32;
/// A policy's decisions in one game are numbered below this.
const DECISIONS: u64 = 1 << 40;
/// The seats a policy's decisions can be told apart for.
const SEATS: u64 = 1 << 22;
/// Where the streams that seed a game's policies begin.
const SEATING: u64 = 1 << 62;

fn game_index(game: u64) -> u64 {
    debug_assert!(game < GAMES, "a run's games are numbered below 2^32");
    game
}

fn picks_index(game: u64, seat: u32) -> u64 {
    debug_assert!(seat < u32::MAX, "a pod's seats are numbered below 2^32 - 1");
    ((u64::from(seat) + 1) << GAMES.trailing_zeros()) | game_index(game)
}

fn decision_index(seat: PlayerId, decision: u64) -> u64 {
    let seat = seat as u64;
    debug_assert!(seat < SEATS && decision < DECISIONS);
    seat << DECISIONS.trailing_zeros() | decision
}

fn seating_index(game: u64) -> u64 {
    SEATING | game_index(game)
}

/// One stream of random numbers.
#[derive(Clone, Debug)]
pub struct Stream(ChaCha8Rng);

impl Stream {
    /// The stream for one game or replicate of a run.
    ///
    /// The key is the seed and the use, each as eight little-endian bytes, then zeros; the
    /// index selects the stream under that key.
    pub fn new(seed: u64, used_for: Use, index: u64) -> Self {
        let mut key = [0u8; 32];
        key[..8].copy_from_slice(&seed.to_le_bytes());
        key[8..16].copy_from_slice(&(used_for as u64).to_le_bytes());
        let mut generator = ChaCha8Rng::from_seed(key);
        generator.set_stream(index);
        Self(generator)
    }

    /// The stream of a run's numbered game: its deal, and every random choice its rules
    /// make.
    pub fn game(seed: u64, game: u64) -> Self {
        Self::new(seed, Use::Games, game_index(game))
    }

    /// The stream a seat draws its draft picks from in a run's numbered game.
    pub fn picks(seed: u64, game: u64, seat: u32) -> Self {
        Self::new(seed, Use::Games, picks_index(game, seat))
    }

    /// The stream a seat's policy draws from at its numbered decision.
    pub fn decision(seed: u64, seat: PlayerId, decision: u64) -> Self {
        Self::new(seed, Use::Policies, decision_index(seat, decision))
    }

    /// The stream the policies of a run's numbered game are seeded from.
    pub fn seating(seed: u64, game: u64) -> Self {
        Self::new(seed, Use::Policies, seating_index(game))
    }

    /// A stream of its own for the use given, keyed by this one's next 64 bits: for a part
    /// of the work that must not share this stream's numbers.
    pub fn split(&mut self, used_for: Use) -> Self {
        Self::new(self.word64(), used_for, 0)
    }

    /// The next 32 bits.
    pub fn word(&mut self) -> u32 {
        self.0.next_u32()
    }

    /// The next 64 bits: two words, the first the high half.
    pub fn word64(&mut self) -> u64 {
        u64::from(self.word()) << 32 | u64::from(self.word())
    }

    /// A number from zero up to, and not including, `bound`, each equally likely. The bound
    /// must not be zero.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the low half of the 64-bit product is the part compared"
    )]
    pub fn below(&mut self, bound: u32) -> u32 {
        // The high half of a 32-bit draw times the bound is nearly even; drawing again for
        // the few low halves under the threshold makes it exactly even (Lemire, "Fast Random
        // Integer Generation in an Interval", 2019).
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let wide = u64::from(self.word()) * u64::from(bound);
            if wide as u32 >= threshold {
                return (wide >> 32) as u32;
            }
        }
    }

    /// Put the first `count` places of `items` in a random order drawn from all of them,
    /// every arrangement equally likely. Shuffling every place shuffles the whole.
    pub fn shuffle_first<T>(&mut self, items: &mut [T], count: usize) {
        let len = u32::try_from(items.len()).expect("a zone holds fewer cards than 2^32");
        for place in 0..len.min(u32::try_from(count).unwrap_or(len)) {
            let other = place + self.below(len - place);
            items.swap(place as usize, other as usize);
        }
    }

    /// Put `items` in a random order, every order equally likely.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        self.shuffle_first(items, items.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generator_gives_the_published_values_for_a_key_of_zeros() {
        // The first words of ChaCha8's keystream for a key and nonce of zeros, from the
        // cipher's test vectors: 3e00ef2f 895f40d6 7f5bb8e8 1f09a5a1, read as bytes.
        let mut stream = Stream::new(0, Use::Games, 0);
        let words: Vec<u32> = (0..4).map(|_| stream.word()).collect();
        assert_eq!(words, [0x2fef_003e, 0xd640_5f89, 0xe8b8_5b7f, 0xa1a5_091f]);
    }

    #[test]
    fn the_values_drawn_for_a_seed_never_change() {
        let mut game = Stream::new(20_261_202, Use::Games, 7);
        let drawn: Vec<u32> = (0..6).map(|_| game.below(60)).collect();
        assert_eq!(drawn, PINNED_BELOW_60);
        let mut deck: Vec<u32> = (0..10).collect();
        Stream::new(20_261_202, Use::Replicates, 7).shuffle(&mut deck);
        assert_eq!(deck, PINNED_SHUFFLE);
    }

    const PINNED_BELOW_60: [u32; 6] = [53, 50, 31, 49, 37, 28];
    const PINNED_SHUFFLE: [u32; 10] = [7, 3, 1, 8, 2, 5, 9, 4, 6, 0];

    #[test]
    fn streams_differ_by_seed_by_use_and_by_index() {
        let first = |seed, used_for, index| Stream::new(seed, used_for, index).word();
        let base = first(1, Use::Games, 0);
        assert_ne!(base, first(2, Use::Games, 0));
        assert_ne!(base, first(1, Use::Replicates, 0));
        assert_ne!(base, first(1, Use::Games, 1));
        assert_eq!(base, first(1, Use::Games, 0));
    }

    #[test]
    fn no_two_places_under_one_use_meet() {
        // Under games, every game comes before the first seat's picks, and each seat's
        // picks before the next seat's.
        assert!(game_index(GAMES - 1) < picks_index(0, 0));
        assert!(picks_index(GAMES - 1, 0) < picks_index(0, 1));
        assert!(picks_index(GAMES - 1, u32::MAX - 2) < picks_index(0, u32::MAX - 1));
        // Under policies, each seat's decisions come before the next seat's, and every
        // seat's before the streams that seed a game's policies.
        assert!(decision_index(0, DECISIONS - 1) < decision_index(1, 0));
        let last = usize::try_from(SEATS - 1).unwrap();
        assert!(decision_index(last, DECISIONS - 1) < seating_index(0));
        assert!(seating_index(GAMES - 1) > seating_index(0));
    }

    #[test]
    fn the_named_streams_draw_what_their_places_give() {
        let first = |mut stream: Stream| stream.word();
        assert_eq!(
            first(Stream::game(9, 4)),
            first(Stream::new(9, Use::Games, 4))
        );
        let picks = Stream::new(9, Use::Games, (3 << 32) | 4);
        assert_eq!(first(Stream::picks(9, 4, 2)), first(picks));
        let decision = Stream::new(9, Use::Policies, (2 << 40) | 5);
        assert_eq!(first(Stream::decision(9, 2, 5)), first(decision));
        let seating = Stream::new(9, Use::Policies, (1 << 62) | 4);
        assert_eq!(first(Stream::seating(9, 4)), first(seating));

        let (mut wide, mut narrow) = (Stream::game(9, 0), Stream::game(9, 0));
        let high = u64::from(narrow.word());
        assert_eq!(wide.word64(), high << 32 | u64::from(narrow.word()));
        let split = Stream::game(9, 0).split(Use::Games);
        let key = Stream::game(9, 0).word64();
        assert_eq!(first(split), first(Stream::new(key, Use::Games, 0)));
    }

    #[test]
    fn a_bounded_number_is_below_its_bound_and_every_value_turns_up() {
        let mut stream = Stream::new(3, Use::Games, 0);
        let mut seen = [0u32; 7];
        for _ in 0..7_000 {
            seen[stream.below(7) as usize] += 1;
        }
        // Each count is near 1,000; six standard deviations is about 180.
        assert!(
            seen.iter().all(|count| (820..=1180).contains(count)),
            "{seen:?}"
        );
    }

    #[test]
    fn a_shuffle_keeps_every_item_once() {
        let mut deck: Vec<u32> = (0..60).collect();
        Stream::new(5, Use::Games, 0).shuffle(&mut deck);
        assert_ne!(deck, (0..60).collect::<Vec<_>>());
        deck.sort_unstable();
        assert_eq!(deck, (0..60).collect::<Vec<_>>());
    }
}
