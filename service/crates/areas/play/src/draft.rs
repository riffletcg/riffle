//! A draft at a table, dealt by the engine.
//!
//! Only the seed, the cube, the recipe of its packs, and the picks people made are kept.
//! Reading a draft deals it again through the engine's public interface: the engine opens
//! the packs and passes them, a person's pick is the one they recorded, and a bot picks as
//! the engine's `random` policy does from its seat's own stream. A bot takes a seat nobody
//! sat in when the draft starts, and the seat of a person who kept the draft waiting too
//! long; it makes only the picks they had not made. The deal is good up to the first pick a
//! person has not made yet; the packs then waiting are the ones shown, and the rest of the
//! deal is thrown away.
//!
//! A draft is dealt as game 0 of a run with the draft's seed, so it is the deal the
//! engine's runner makes of a pod of random seats for that seed.
//!
//! # A cube's packs
//!
//! A cube's packs follow the `packs` part of its format document, in the core's grammar:
//! named sheets of the cube's items, slots that draw from them by weight, and vouchers that
//! are exchanged for a card of a sheet when they are taken. A sheet names its cards by
//! their items; a sheet chosen by a search is resolved to its items by the client, against
//! the release it reads, before the table is opened, so a table's packs never change with a
//! later release. A cube with no recipe is one sheet of every card, in packs as large as
//! the cube allows, up to [`MOST_PER_PACK`].

use std::collections::{BTreeMap, BTreeSet};

use riffle_core_lists::format::Packs;
use riffle_engine::draft::{Pickers, Pod, Policy, Recipe, Seat};
use riffle_engine::rng::Stream;
use riffle_engine::{Asked, Chooser, Decision, Problem};
use serde_json::json;

/// The most cards a pack holds.
pub const MOST_PER_PACK: u32 = 15;

/// The game of a run a table's draft is dealt as.
const GAME: u64 = 0;

/// What a draft is dealt from.
pub struct Dealt {
    /// The seed the packs are opened and the bots pick from.
    pub seed: i64,
    /// The seats at the table.
    pub seats: u32,
    /// The packs each seat opens.
    pub packs: u32,
    /// How a pack is made, each card given as the place of its item in the cube.
    pub recipe: Recipe,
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

/// The recipe a cube is dealt by: its format's packs, or else packs of `pack_size` cards
/// from one sheet of every card. A recipe that names something the cube does not hold is
/// refused, and so is one that puts a card on two sheets or whose packs are too large.
pub fn recipe(cube: &[String], packs: Option<&Packs>, pack_size: u32) -> Result<Recipe, Problem> {
    let recipe = match packs {
        Some(packs) => {
            let cube: Vec<(&str, u32)> = cube.iter().map(|item| (item.as_str(), 1)).collect();
            let searched = |sheet: &str, _: &str| {
                Err(Problem::new(
                    "play.sheet_by_search",
                    &[("sheet", json!(sheet))],
                ))
            };
            Recipe::read(packs, &cube, searched)?
        }
        None => Recipe::cube(fitted(cube.len())?, pack_size),
    };
    let size = recipe.pack_size();
    if size > MOST_PER_PACK {
        let params = [("size", json!(size)), ("most", json!(MOST_PER_PACK))];
        return Err(Problem::new("play.pack_too_large", &params));
    }
    Ok(recipe)
}

/// A count as the engine numbers it, or the refusal of a cube too large to number.
fn fitted(count: usize) -> Result<u32, Problem> {
    u32::try_from(count)
        .map_err(|_| Problem::new("play.cube_too_large", &[("cards", json!(count))]))
}

/// A pod for a draft, or the engine's reason the recipe cannot be relied on to deal it.
pub fn pod(dealt: &Dealt) -> Result<Pod, Problem> {
    Pod::new(dealt.recipe.clone(), dealt.seats, dealt.packs)
}

/// Answers each pick from what was recorded, or as a bot, and notes the first pick a
/// person has not made, with the pack each seat holds there.
struct Replay<'a> {
    dealt: &'a Dealt,
    /// Every seat picking at random from its own stream, for the seats a bot has.
    bots: Pickers,
    /// The first round and pick some person has not made, once one is met.
    frontier: Option<(u32, u32)>,
    waiting: BTreeMap<usize, Vec<u32>>,
    /// Each seat's pool as of its last pick up to the frontier.
    pools: BTreeMap<usize, Vec<u32>>,
    /// A recorded pick of a card the pack did not hold, once one is met.
    wrong: Option<Problem>,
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
        let place = match recorded {
            Some(item) => {
                let place = table.pack.iter().position(|card| card == item);
                if place.is_none() {
                    let params = [
                        ("seat", json!(seat)),
                        ("round", json!(round)),
                        ("pick", json!(pick)),
                        ("item", json!(item)),
                    ];
                    self.wrong = Some(Problem::new("play.pick_not_in_pack", &params));
                    self.frontier = Some(at);
                    return 0;
                }
                place
            }
            None if self.dealt.bots.contains(&seat) => Some(self.bots.choose(table, decision)),
            None => None,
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
pub fn standing(dealt: &Dealt, seat: usize) -> Result<Standing, Problem> {
    let mut pod = pod(dealt)?;
    // The seed is kept as a signed number; the engine reads the same 64 bits unsigned.
    let seed = dealt.seed.cast_unsigned();
    let seats = vec![Policy::Random; pod.seats().len()];
    let mut replay = Replay {
        dealt,
        bots: Pickers::new(seats, seed, GAME),
        frontier: None,
        waiting: BTreeMap::new(),
        pools: BTreeMap::new(),
        wrong: None,
    };
    pod.draft(&mut Stream::game(seed, GAME), &mut replay);
    if let Some(problem) = replay.wrong {
        return Err(problem);
    }
    Ok(match replay.frontier {
        None => {
            let unknown = || Problem::new("play.seat_unknown", &[("seat", json!(seat))]);
            Standing {
                pool: pod.seats().get(seat).ok_or_else(unknown)?.pool.clone(),
                waiting: None,
                done: true,
            }
        }
        Some((round, pick)) => Standing {
            pool: replay.pools.remove(&seat).unwrap_or_default(),
            waiting: replay.waiting.remove(&seat).map(|pack| (round, pick, pack)),
            done: false,
        },
    })
}

#[cfg(test)]
mod tests {
    use riffle_engine::draft::Voucher;

    use super::*;

    fn dealt(seats: u32, packs: u32, cube: u32, bots: &[usize]) -> Dealt {
        Dealt {
            seed: 7,
            seats,
            packs,
            recipe: Recipe::cube(cube, 3),
            bots: bots.iter().copied().collect(),
            picks: BTreeMap::new(),
        }
    }

    /// Make every pick waiting for a person, taking the card at `place` of each pack, until
    /// the draft is done.
    fn finish(draft: &mut Dealt, people: &[usize], place: usize) {
        let mut waiting = true;
        while waiting {
            waiting = false;
            for seat in people {
                if let Some((round, pick, pack)) = standing(draft, *seat).unwrap().waiting {
                    draft
                        .picks
                        .insert((*seat, round, pick), pack[place.min(pack.len() - 1)]);
                    waiting = true;
                }
            }
        }
    }

    #[test]
    fn a_seat_is_shown_its_first_pack_until_it_picks_from_it() {
        let draft = dealt(2, 1, 6, &[1]);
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
        let mut draft = dealt(2, 1, 6, &[1]);
        finish(&mut draft, &[0], 0);
        let done = standing(&draft, 0).unwrap();
        assert!(done.done);
        assert_eq!(done.pool.len(), 3, "a pack of three, one card a pick");
    }

    #[test]
    fn a_bot_that_takes_a_seat_keeps_its_picks_and_makes_the_rest() {
        let mut draft = dealt(2, 1, 6, &[1]);
        let (round, pick, pack) = standing(&draft, 0).unwrap().waiting.unwrap();
        draft.picks.insert((0, round, pick), pack[2]);
        draft.bots.insert(0);
        let done = standing(&draft, 0).unwrap();
        assert!(done.done, "nobody is left to wait for");
        assert_eq!(done.pool[0], pack[2], "the first pick was the person's");
        assert_eq!(done.pool.len(), 3);
    }

    #[test]
    fn a_table_of_bots_is_dealt_as_the_engine_deals_a_pod_of_random_seats() {
        // The runner deals each game of a run this way, so a table's draft and the
        // runner's pod agree for a seed.
        let draft = dealt(3, 2, 40, &[0, 1, 2]);
        let seed = draft.seed.cast_unsigned();
        let mut pod = pod(&draft).unwrap();
        let mut seats = Pickers::new(vec![Policy::Random; 3], seed, GAME);
        pod.draft(&mut Stream::game(seed, GAME), &mut seats);
        for (seat, dealt) in pod.seats().iter().enumerate() {
            let standing = standing(&draft, seat).unwrap();
            assert!(standing.done);
            assert_eq!(standing.pool, dealt.pool, "seat {seat}");
        }
        assert_eq!(standing(&draft, 0).unwrap().pool, PINNED_POOL);
    }

    const PINNED_POOL: [u32; 6] = [17, 13, 0, 11, 16, 29];

    #[test]
    fn the_packs_go_to_the_seat_before_in_the_second_round() {
        let mut draft = dealt(3, 2, 18, &[]);
        let people = [0, 1, 2];
        // The first round: each seat takes the first card of every pack it is asked about,
        // the last card of a pack being taken without asking.
        for _v in 0..2 {
            for seat in people {
                let (round, pick, pack) = standing(&draft, seat).unwrap().waiting.unwrap();
                assert_eq!(round, 0);
                draft.picks.insert((seat, round, pick), pack[0]);
            }
        }
        let opened: Vec<Vec<u32>> = (people.iter())
            .map(|seat| standing(&draft, *seat).unwrap().waiting.unwrap().2)
            .collect();
        for seat in people {
            draft.picks.insert((seat, 1, 0), opened[seat][0]);
        }
        for seat in people {
            let (round, pick, pack) = standing(&draft, seat).unwrap().waiting.unwrap();
            assert_eq!((round, pick), (1, 1));
            assert_eq!(pack, opened[(seat + 1) % 3][1..], "seat {seat}");
        }
    }

    #[test]
    fn a_recorded_pick_the_pack_does_not_hold_is_refused() {
        let mut draft = dealt(2, 1, 6, &[1]);
        let (_, _, pack) = standing(&draft, 0).unwrap().waiting.unwrap();
        let outside = (0..6).find(|card| !pack.contains(card)).unwrap();
        draft.picks.insert((0, 0, 0), outside);
        let problem = standing(&draft, 0).unwrap_err();
        assert_eq!(problem.code, "play.pick_not_in_pack");
        assert_eq!(problem.params["item"], json!(outside));
    }

    #[test]
    fn a_cube_too_small_for_the_pod_is_refused_with_the_engines_reason() {
        let draft = dealt(2, 1, 5, &[]);
        assert_eq!(pod(&draft).unwrap_err().code, "draft.sheet_short");
    }

    fn cube(count: usize) -> Vec<String> {
        (0..count).map(|card| format!("card-{card:02}")).collect()
    }

    fn packs(text: serde_json::Value) -> Packs {
        serde_json::from_value(text).unwrap()
    }

    #[test]
    fn a_format_s_packs_are_dealt_with_their_vouchers_exchanged() {
        // Packs of two commons and a rare, and a voucher among the commons that is
        // exchanged for another rare.
        let recipe = recipe(
            &cube(30),
            Some(&packs(json!({
                "sheets": [
                    {"name": "commons", "items": (0..20).map(|card| format!("card-{card:02}")).collect::<Vec<_>>()},
                    {"name": "rares", "items": (20..30).map(|card| format!("card-{card:02}")).collect::<Vec<_>>()},
                ],
                "slots": [
                    {"count": 2, "sheets": [{"sheet": "commons", "weight": 1}]},
                    {"count": 1, "sheets": [{"sheet": "rares", "weight": 1}]},
                ],
                "vouchers": [{"item": "card-00", "opens": "rares"}],
            }))),
            MOST_PER_PACK,
        )
        .unwrap();
        assert_eq!(recipe.pack_size(), 3);
        assert_eq!(recipe.vouchers, [Voucher { item: 0, opens: 1 }]);
        let mut draft = dealt(2, 2, 0, &[0, 1]);
        draft.recipe = recipe;
        let pools: Vec<u32> = (0..2)
            .flat_map(|seat| standing(&draft, seat).unwrap().pool)
            .collect();
        assert_eq!(pools.len(), 12, "four packs of three");
        assert!(!pools.contains(&0), "a voucher is never in a pool");
        // A rare in each pack, and one more for the voucher when it was dealt.
        let rares = pools.iter().filter(|card| **card >= 20).count();
        assert!((4..=5).contains(&rares), "{pools:?}");
    }

    #[test]
    fn a_format_s_packs_that_do_not_fit_the_cube_are_refused() {
        let refused = |sheets: serde_json::Value, slot: &str| {
            let packs = packs(json!({
                "sheets": sheets,
                "slots": [{"count": 1, "sheets": [{"sheet": slot, "weight": 1}]}],
            }));
            recipe(&cube(4), Some(&packs), 3).unwrap_err().code
        };
        let one = json!([{"name": "a", "items": ["card-00"]}]);
        assert_eq!(refused(one.clone(), "b"), "draft.sheet_unknown");
        let stray = json!([{"name": "a", "items": ["card-09"]}]);
        assert_eq!(refused(stray, "a"), "draft.item_outside_cube");
        let twice =
            json!([{"name": "a", "items": ["card-00"]}, {"name": "b", "items": ["card-00"]}]);
        assert_eq!(refused(twice, "a"), "draft.item_on_two_sheets");
        let same = json!([{"name": "a", "items": []}, {"name": "a", "items": []}]);
        assert_eq!(refused(same, "a"), "draft.sheet_twice");
        let searched = json!([{"name": "a", "where": "t:creature"}]);
        assert_eq!(refused(searched, "a"), "play.sheet_by_search");
        let large = packs(json!({
            "sheets": [{"name": "a", "items": ["card-00"]}],
            "slots": [{"count": 16, "sheets": [{"sheet": "a", "weight": 1}]}],
        }));
        assert_eq!(
            recipe(&cube(4), Some(&large), 3).unwrap_err().code,
            "play.pack_too_large"
        );
    }
}
