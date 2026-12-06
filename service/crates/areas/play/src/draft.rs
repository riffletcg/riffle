//! A draft at a table, dealt by the engine.
//!
//! Only the seed and the picks people made are kept. Reading a draft deals it again through
//! the engine's public interface: the engine opens the packs and passes them, a person's
//! pick is the one they recorded, and a bot picks as the engine's `random` policy does from
//! its seat's own stream. A bot takes a seat nobody sat in when the draft starts, and the
//! seat of a person who kept the draft waiting too long; it makes only the picks they had not
//! made. The deal is good up to the first pick a person has not made yet;
//! the packs then waiting are the ones shown, and the rest of the deal is thrown away.

use std::collections::{BTreeMap, BTreeSet};

use riffle_engine::draft::{Pod, Recipe, Seat, Sheet, Slot, Weighted, random};
use riffle_engine::rng::{Stream, Use};
use riffle_engine::{Asked, Chooser, Decision, Random};

/// The most cards a pack holds.
pub const MOST_PER_PACK: usize = 15;

/// What a draft is dealt from.
pub struct Dealt {
    pub seed: i64,
    pub seats: usize,
    pub packs: u32,
    pub pack_size: u32,
    /// How many cards the cube holds; an item is known by its place.
    pub cube: usize,
    /// The seats a bot picks for, where no pick was recorded.
    pub bots: BTreeSet<usize>,
    /// The picks people made, by seat, round, and pick.
    pub picks: BTreeMap<(usize, u32, u32), u32>,
}

/// A draft as it stands for one seat.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// The cards the seat has taken, in the order taken.
    pub pool: Vec<u32>,
    /// The pack waiting for the seat's pick, with the round and pick it is for.
    pub waiting: Option<(u32, u32, Vec<u32>)>,
    /// Whether every pick has been made.
    pub done: bool,
}

/// The recipe a cube is drafted from: one sheet of every card, and packs drawn from it.
pub fn recipe(cube: usize, pack_size: u32) -> Recipe {
    Recipe {
        sheets: vec![Sheet {
            name: "cube".to_owned(),
            cards: (0..cube as u32).collect(),
        }],
        slots: vec![Slot {
            count: pack_size,
            sheets: vec![Weighted {
                sheet: 0,
                weight: 1,
            }],
        }],
        vouchers: Vec::new(),
    }
}

/// A pod for a draft, or why the cube cannot be dealt so.
pub fn pod(dealt: &Dealt) -> Result<Pod, String> {
    Pod::new(
        recipe(dealt.cube, dealt.pack_size),
        dealt.seats as u32,
        dealt.packs,
    )
    .map_err(|problem| problem.to_string())
}

/// Answers each pick from what was recorded, or as a bot, and notes the first pick a
/// person has not made, with the pack each seat holds there.
struct Replay<'a> {
    dealt: &'a Dealt,
    bots: BTreeMap<usize, Random>,
    /// The first round and pick some person has not made, once one is met.
    frontier: Option<(u32, u32)>,
    waiting: BTreeMap<usize, Vec<u32>>,
    /// Each seat's pool as of its last pick up to the frontier.
    pools: BTreeMap<usize, Vec<u32>>,
}

impl Chooser<Seat> for Replay<'_> {
    fn choose(&mut self, table: &Seat, decision: &Decision) -> usize {
        let Asked::Pick { round, pick } = decision.asked else {
            return 0;
        };
        let seat = decision.player;
        let at = (round, pick);
        if self.frontier.is_some_and(|frontier| at > frontier) {
            return 0;
        }
        let recorded = self.dealt.picks.get(&(seat, round, pick));
        let place = match (recorded, self.bots.get_mut(&seat)) {
            (Some(item), _) => table.pack.iter().position(|card| card == item),
            (None, Some(bot)) => Some(bot.choose(table, decision)),
            (None, None) => None,
        };
        let mut pool = table.pool.clone();
        match place {
            Some(place) => pool.push(table.pack[place]),
            None => {
                self.frontier = Some(at);
                self.waiting.insert(seat, table.pack.clone());
            }
        }
        self.pools.insert(seat, pool);
        place.unwrap_or(0)
    }
}

/// Deal a draft again and say where it stands for a seat.
pub fn standing(dealt: &Dealt, seat: usize) -> Result<Standing, String> {
    let mut pod = pod(dealt)?;
    let bots = dealt
        .bots
        .iter()
        .map(|bot| (*bot, random::seat(dealt.seed as u64, 0, *bot as u32)))
        .collect();
    let mut replay = Replay {
        dealt,
        bots,
        frontier: None,
        waiting: BTreeMap::new(),
        pools: BTreeMap::new(),
    };
    let mut stream = Stream::new(dealt.seed as u64, Use::Games, 0);
    pod.draft(&mut stream, &mut replay);
    Ok(match replay.frontier {
        None => Standing {
            pool: pod.seats()[seat].pool.clone(),
            waiting: None,
            done: true,
        },
        Some((round, pick)) => Standing {
            pool: replay.pools.remove(&seat).unwrap_or_default(),
            waiting: replay.waiting.remove(&seat).map(|pack| (round, pick, pack)),
            done: false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dealt(bots: &[usize]) -> Dealt {
        Dealt {
            seed: 7,
            seats: 2,
            packs: 1,
            pack_size: 3,
            cube: 6,
            bots: bots.iter().copied().collect(),
            picks: BTreeMap::new(),
        }
    }

    #[test]
    fn a_seat_is_shown_its_first_pack_until_it_picks_from_it() {
        let draft = dealt(&[1]);
        let first = standing(&draft, 0).unwrap();
        let (round, pick, pack) = first.waiting.clone().expect("a pack waits");
        assert_eq!((round, pick, pack.len()), (0, 0, 3));
        assert_eq!(
            standing(&draft, 0).unwrap(),
            first,
            "dealt again, it is the same"
        );
    }

    #[test]
    fn a_draft_against_bots_ends_with_every_card_in_a_pool() {
        let mut draft = dealt(&[1]);
        while let Some((round, pick, pack)) = standing(&draft, 0).unwrap().waiting {
            draft.picks.insert((0, round, pick), pack[0]);
        }
        let done = standing(&draft, 0).unwrap();
        assert!(done.done);
        assert_eq!(done.pool.len(), 3, "a pack of three, one card a pick");
    }

    #[test]
    fn a_bot_that_takes_a_seat_keeps_its_picks_and_makes_the_rest() {
        let mut draft = dealt(&[1]);
        let (round, pick, pack) = standing(&draft, 0).unwrap().waiting.unwrap();
        draft.picks.insert((0, round, pick), pack[2]);
        draft.bots.insert(0);
        let done = standing(&draft, 0).unwrap();
        assert!(done.done, "nobody is left to wait for");
        assert_eq!(done.pool[0], pack[2], "the first pick was the person's");
        assert_eq!(done.pool.len(), 3);
    }

    #[test]
    fn a_cube_too_small_for_the_pod_is_refused() {
        let mut draft = dealt(&[]);
        draft.cube = 5;
        assert!(pod(&draft).is_err());
    }
}
