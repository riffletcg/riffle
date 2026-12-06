//! Drafting: packs opened from a recipe of sheets and slots, passed around a pod of seats,
//! and picked from by each seat's policy.
//!
//! A draft needs packs and a way of picking, and no rules of any game. A card is known
//! here only by the number of its item; what an item is, is for the caller to know.
//!
//! # How a pack is opened
//!
//! A [`Recipe`] has sheets, slots, and vouchers. A sheet is a pile of single cards, and no
//! card is on two sheets. A pack is opened slot by slot, in the recipe's order. A slot with
//! cards to draw first chooses one sheet, each as likely as its weight is of the slot's
//! weights together, and then draws all its cards from that sheet, one at a time, each card
//! still on the sheet equally likely. The cards of a pack are kept in the order drawn.
//!
//! Every pack of a pod comes from the same sheets, and a card that has been drawn is gone:
//! sheets are drawn from without replacement, as the cards of a cube are. A pod is refused
//! unless its sheets hold enough cards whichever sheets its slots choose. Packs that are
//! each opened from full sheets, with weights on the items of a sheet, as a printed
//! product's are, are not built.
//!
//! A voucher is an item that stands for a draw. When a card joins a pool and its item is a
//! voucher, the card is set aside and one drawn from the sheet the voucher opens joins the
//! pool in its place; if that card is a voucher too, it is exchanged in the same way.
//!
//! # A pod
//!
//! In a sealed pod each seat in turn opens its packs and keeps every card. In a draft,
//! each round every seat opens a pack, the first seat first. Then, pick by pick, each seat
//! in turn takes one card from the pack in its hand into its pool, and the packs move on
//! one seat: to the left, which is the next seat by number, in the first round and every
//! second round after it, and to the right in the others. A round ends when the packs are
//! empty.
//!
//! A pick is put to the seat's chooser as [`Asked::Pick`], with one [`Choice::Item`] for
//! each card of the pack, in the pack's order. The last card of a pack is taken without
//! asking. When a pack holds an item twice and it is chosen, the first card of it leaves.
//!
//! # What a seat is shown
//!
//! The table a pick is asked at is the [`Seat`]: the seat's own pool and the pack in its
//! hand. The round and the pick are in the question. A seat's chooser is handed nothing
//! else, and a `Seat` leads nowhere else, so a policy cannot look at another seat's pool or
//! pack, at the sheets, or at a pack it has passed on.
//!
//! # Random numbers
//!
//! Opening packs and exchanging vouchers draw from the stream the caller gives, which is
//! the game's own. A seat that picks at random draws from a stream of its own
//! ([`random::seat`]), so the cards dealt do not depend on how the seats pick.

use std::mem;

use serde_json::json;

use crate::choice::{Asked, Choice, Chooser, Decision, Random, ask};
use crate::problem::Problem;
use crate::rng::{Stream, Use};

/// How packs are made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recipe {
    pub sheets: Vec<Sheet>,
    /// The parts of a pack, in the order they are drawn.
    pub slots: Vec<Slot>,
    pub vouchers: Vec<Voucher>,
}

/// A pile of cards that slots draw from. Each entry is one card, given as the number of
/// its item, so an item listed twice is two cards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub cards: Vec<u32>,
}

/// Cards of a pack that are drawn together: how many, and the sheets they may come from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub count: u32,
    pub sheets: Vec<Weighted>,
}

/// A sheet, by its place in the recipe, and how heavily a slot leans to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weighted {
    pub sheet: usize,
    pub weight: u32,
}

/// An item that is exchanged, when it joins a pool, for a card drawn from the sheet at
/// the place `opens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voucher {
    pub item: u32,
    pub opens: usize,
}

impl Slot {
    /// The sheets the slot can choose.
    fn weighted(&self) -> impl Iterator<Item = &Weighted> {
        self.sheets.iter().filter(|weighted| weighted.weight > 0)
    }

    /// Choose the sheet this slot draws from in one pack.
    fn choose(&self, stream: &mut Stream) -> usize {
        let total: u32 = self.sheets.iter().map(|weighted| weighted.weight).sum();
        // The sheet whose stretch of the weights, laid end to end, holds the number.
        let mut at = stream.below(total);
        let chosen = self.sheets.iter().find(|weighted| {
            let here = at < weighted.weight;
            if !here {
                at -= weighted.weight;
            }
            here
        });
        chosen
            .expect("a number below the weights' total falls on a sheet")
            .sheet
    }
}

impl Recipe {
    /// The number of cards in a pack.
    pub fn pack_size(&self) -> u32 {
        self.slots
            .iter()
            .fold(0, |cards, slot| cards.saturating_add(slot.count))
    }

    /// Whether `packs` packs can be opened, and every voucher in them exchanged, whichever
    /// sheets the slots choose; if not, why not.
    ///
    /// A sheet must hold a card for every draw that can fall on it: the cards of every
    /// slot that can choose it, in every pack, and one for each card anywhere in the
    /// recipe whose item is a voucher that opens it.
    pub fn check(&self, packs: u32) -> Result<(), Problem> {
        let sheets = self.sheets.len();
        let known = |sheet: usize, code: &'static str, named: (&'static str, u32)| {
            let params = [
                (named.0, json!(named.1)),
                ("sheet", json!(sheet)),
                ("sheets", json!(sheets)),
            ];
            (sheet < sheets)
                .then_some(())
                .ok_or_else(|| Problem::new(code, &params))
        };
        let drawn = self.slots.iter().enumerate();
        for (number, slot) in drawn.filter(|(_, slot)| slot.count > 0) {
            let number = u32::try_from(number).unwrap_or(u32::MAX);
            for weighted in &slot.sheets {
                known(weighted.sheet, "draft.slot_sheet_unknown", ("slot", number))?;
            }
            let total: u64 = slot.sheets.iter().map(|w| u64::from(w.weight)).sum();
            if total == 0 || total > u64::from(u32::MAX) {
                let params = [
                    ("slot", json!(number)),
                    ("total", json!(total)),
                    ("most", json!(u32::MAX)),
                ];
                return Err(Problem::new("draft.slot_weights_invalid", &params));
            }
        }
        for (number, voucher) in self.vouchers.iter().enumerate() {
            let item = ("item", voucher.item);
            known(voucher.opens, "draft.voucher_sheet_unknown", item)?;
            if self.vouchers[..number]
                .iter()
                .any(|other| other.item == voucher.item)
            {
                let params = [("item", json!(voucher.item))];
                return Err(Problem::new("draft.voucher_repeated", &params));
            }
        }
        for (place, sheet) in self.sheets.iter().enumerate() {
            let dealt: u64 = self
                .slots
                .iter()
                .filter(|slot| slot.weighted().any(|weighted| weighted.sheet == place))
                .map(|slot| u64::from(packs) * u64::from(slot.count))
                .sum();
            let opening = self
                .vouchers
                .iter()
                .filter(|voucher| voucher.opens == place);
            let exchanged: usize = opening.map(|voucher| self.copies(voucher.item)).sum();
            let needed = dealt + exchanged as u64;
            if needed > sheet.cards.len() as u64 {
                let params = [
                    ("packs", json!(packs)),
                    ("needed", json!(needed)),
                    ("sheet", json!(sheet.name)),
                    ("holds", json!(sheet.cards.len())),
                ];
                return Err(Problem::new("draft.sheet_short", &params));
            }
        }
        Ok(())
    }

    /// The cards of an item on all the sheets.
    fn copies(&self, item: u32) -> usize {
        let cards = self.sheets.iter().flat_map(|sheet| &sheet.cards);
        cards.filter(|card| **card == item).count()
    }
}

/// A recipe with the cards of its sheets that have not been dealt yet.
#[derive(Clone, Debug)]
struct Stock {
    recipe: Recipe,
    left: Vec<Vec<u32>>,
}

/// Take one card from the cards left on a sheet, each equally likely.
fn draw(left: &mut Vec<u32>, stream: &mut Stream) -> u32 {
    let count = u32::try_from(left.len()).expect("a sheet holds fewer cards than 2^32");
    left.swap_remove(stream.below(count) as usize)
}

impl Stock {
    /// Put every card back on its sheet.
    fn refill(&mut self) {
        for (left, sheet) in self.left.iter_mut().zip(&self.recipe.sheets) {
            left.clone_from(&sheet.cards);
        }
    }

    /// Open a pack, adding its cards to `pack`.
    fn open(&mut self, stream: &mut Stream, pack: &mut Vec<u32>) {
        for slot in self.recipe.slots.iter().filter(|slot| slot.count > 0) {
            let left = &mut self.left[slot.choose(stream)];
            pack.extend((0..slot.count).map(|_| draw(left, stream)));
        }
    }

    /// The card that joins a pool when a card of `item` is taken: itself, or, for a
    /// voucher, the card it is exchanged for.
    fn join(&mut self, mut item: u32, stream: &mut Stream) -> u32 {
        let vouchers = &self.recipe.vouchers;
        while let Some(voucher) = vouchers.iter().find(|voucher| voucher.item == item) {
            item = draw(&mut self.left[voucher.opens], stream);
        }
        item
    }
}

/// What one seat of a pod holds, and all that its policy is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    /// The cards the seat has taken, in the order it took them.
    pub pool: Vec<u32>,
    /// The pack in the seat's hand, in the order its cards were drawn.
    pub pack: Vec<u32>,
}

/// A table of seats that open packs of one recipe: so many seats, and so many packs to
/// each. A pod can be dealt again and again; each deal starts from full sheets.
#[derive(Clone, Debug)]
pub struct Pod {
    stock: Stock,
    seats: Vec<Seat>,
    packs: u32,
    lone: Vec<u32>,
}

impl Pod {
    /// A pod, or why the recipe cannot be relied on to deal it.
    pub fn new(recipe: Recipe, seats: u32, packs: u32) -> Result<Self, Problem> {
        if seats.checked_mul(packs).is_none_or(|all| all == 0) {
            let params = [
                ("seats", json!(seats)),
                ("packs", json!(packs)),
                ("most", json!(u32::MAX)),
            ];
            return Err(Problem::new("draft.pod_invalid", &params));
        }
        if recipe.pack_size() == 0 {
            return Err(Problem::new("draft.pack_empty", &[]));
        }
        recipe.check(seats * packs)?;
        Ok(Self {
            stock: Stock {
                left: vec![Vec::new(); recipe.sheets.len()],
                recipe,
            },
            seats: vec![Seat::default(); seats as usize],
            packs,
            lone: Vec::new(),
        })
    }

    pub fn recipe(&self) -> &Recipe {
        &self.stock.recipe
    }

    /// The seats as the last deal left them.
    pub fn seats(&self) -> &[Seat] {
        &self.seats
    }

    /// The packs each seat opens.
    pub fn packs(&self) -> u32 {
        self.packs
    }

    fn reset(&mut self) {
        self.stock.refill();
        for seat in &mut self.seats {
            seat.pool.clear();
            seat.pack.clear();
        }
    }

    /// Open one pack from full sheets, on its own: no seat holds it.
    pub fn pack(&mut self, stream: &mut Stream) -> &[u32] {
        self.stock.refill();
        self.lone.clear();
        self.stock.open(stream, &mut self.lone);
        &self.lone
    }

    /// Deal a sealed pod: each seat in turn opens its packs and keeps every card.
    pub fn sealed(&mut self, stream: &mut Stream) {
        self.reset();
        for Seat { pool, pack } in &mut self.seats {
            for _ in 0..self.packs {
                self.stock.open(stream, pack);
                for card in pack.drain(..) {
                    pool.push(self.stock.join(card, stream));
                }
            }
        }
    }

    /// Deal a draft, putting each pick to `choosers` as the seat that makes it.
    pub fn draft(&mut self, stream: &mut Stream, choosers: &mut dyn Chooser<Seat>) {
        self.reset();
        let picks = self.stock.recipe.pack_size();
        for round in 0..self.packs {
            for seat in &mut self.seats {
                self.stock.open(stream, &mut seat.pack);
            }
            for pick in 0..picks {
                for player in 0..self.seats.len() {
                    let seat = &self.seats[player];
                    let options = seat.pack.iter().map(|item| Choice::Item(*item)).collect();
                    let asked = Asked::Pick { round, pick };
                    let taken = ask(seat, choosers, player, asked, options);
                    if let Some(Choice::Item(item)) = taken {
                        let Seat { pool, pack } = &mut self.seats[player];
                        if let Some(place) = pack.iter().position(|card| *card == item) {
                            pack.remove(place);
                        }
                        pool.push(self.stock.join(item, stream));
                    }
                }
                self.pass(round % 2 == 0);
            }
        }
    }

    /// Move every pack one seat on: to the next seat by number, or to the one before.
    fn pass(&mut self, left: bool) {
        // Swapping neighbours along the table carries the end seat's pack round to the
        // other end and leaves every other pack one seat on.
        let last = self.seats.len() - 1;
        for step in 0..last {
            let lower = if left { last - step - 1 } else { step };
            let (before, after) = self.seats.split_at_mut(lower + 1);
            mem::swap(&mut before[lower].pack, &mut after[0].pack);
        }
    }
}

/// The pick policy `random`.
///
/// It takes any card of the pack, each equally likely, whatever the cards are: it is the
/// engine's [`Random`] chooser. For each pick put to it, it draws one number below the
/// number of cards in the pack.
///
/// Each seat draws from a stream of its own, found from the run's seed, the game's
/// number, and the seat's number: the stream for games at the index
/// `(seat + 1) * 2^32 + game`. A game's own stream is at the index `game`, and a run's
/// games are numbered below 2^32, so no seat shares a stream with a game or with another
/// seat.
pub mod random {
    use super::{Random, Stream, Use};

    pub const NAME: &str = "random";
    pub const VERSION: &str = "1";

    /// The policy for one seat of one game.
    pub fn seat(seed: u64, game: u64, seat: u32) -> Random {
        debug_assert!(game < 1 << 32, "a run's games are numbered below 2^32");
        Random(Stream::new(
            seed,
            Use::Games,
            ((u64::from(seat) + 1) << 32) | game,
        ))
    }
}

/// The pick policy `first-of-groups`.
///
/// It is given groups of items in an order of preference. It takes a card of the first
/// group that the pack has a card of; a pack with no card of any group gives up its first
/// card. Among the cards of that group it takes the first in the pack's order. A card in
/// several groups counts as a card of the earliest. It draws no random number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstOfGroups {
    /// For each item, by its number, the place of the earliest group it is in.
    rank: Vec<u32>,
}

impl FirstOfGroups {
    pub const NAME: &'static str = "first-of-groups";
    pub const VERSION: &'static str = "1";

    /// The policy that prefers the groups in the order given, each a list of items.
    pub fn new(groups: &[Vec<u32>]) -> Self {
        let mut rank = Vec::new();
        for (place, group) in (0..).zip(groups) {
            for item in group {
                let item = *item as usize;
                if rank.len() <= item {
                    rank.resize(item + 1, u32::MAX);
                }
                rank[item] = rank[item].min(place);
            }
        }
        Self { rank }
    }

    fn rank(&self, option: &Choice) -> u32 {
        let of = |item: &u32| self.rank.get(*item as usize).copied();
        match option {
            Choice::Item(item) => of(item).unwrap_or(u32::MAX),
            _ => u32::MAX,
        }
    }
}

impl Chooser<Seat> for FirstOfGroups {
    fn choose(&mut self, _: &Seat, decision: &Decision) -> usize {
        let ranked = decision.options.iter().enumerate();
        // Of several least, `min_by_key` gives the first.
        ranked
            .min_by_key(|(_, option)| self.rank(option))
            .map_or(0, |(place, _)| place)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::choice::{First, Seats};

    fn sheet(name: &str, cards: impl IntoIterator<Item = u32>) -> Sheet {
        Sheet {
            name: name.to_owned(),
            cards: cards.into_iter().collect(),
        }
    }

    fn slot(count: u32, sheets: &[(usize, u32)]) -> Slot {
        Slot {
            count,
            sheets: sheets
                .iter()
                .map(|(sheet, weight)| Weighted {
                    sheet: *sheet,
                    weight: *weight,
                })
                .collect(),
        }
    }

    /// A cube of `cards` cards, each its own item, in packs of `size`.
    fn cube(cards: u32, size: u32) -> Recipe {
        Recipe {
            sheets: vec![sheet("cube", 0..cards)],
            slots: vec![slot(size, &[(0, 1)])],
            vouchers: Vec::new(),
        }
    }

    /// Two sheets of thirty, with three vouchers on the first that open the second: a pack
    /// is two cards of the first sheet, then one of either, the second three times in four.
    fn two_sheets() -> Recipe {
        Recipe {
            sheets: vec![sheet("main", 0..30), sheet("rare", 100..130)],
            slots: vec![slot(2, &[(0, 1)]), slot(1, &[(0, 1), (1, 3)])],
            vouchers: vec![
                Voucher { item: 0, opens: 1 },
                Voucher { item: 1, opens: 1 },
                Voucher { item: 2, opens: 1 },
            ],
        }
    }

    fn stream(seed: u64) -> Stream {
        Stream::new(seed, Use::Games, 0)
    }

    fn drafted(pod: &mut Pod, seed: u64) -> Vec<Vec<u32>> {
        let mut seats: Vec<Random> = (0..pod.seats().len() as u32)
            .map(|seat| random::seat(seed, 0, seat))
            .collect();
        let choosers = seats.iter_mut().map(|seat| seat as &mut dyn Chooser<Seat>);
        pod.draft(&mut stream(seed), &mut Seats(choosers.collect()));
        pod.seats().iter().map(|seat| seat.pool.clone()).collect()
    }

    fn sorted(mut cards: Vec<u32>) -> Vec<u32> {
        cards.sort_unstable();
        cards
    }

    #[test]
    fn a_pack_holds_each_slots_cards_from_the_sheet_its_weights_choose() {
        let mut pod = Pod::new(two_sheets(), 1, 1).unwrap();
        let mut stream = stream(11);
        let mut rare = 0;
        for _ in 0..4000 {
            let pack = pod.pack(&mut stream).to_vec();
            assert_eq!(pack.len(), 3);
            assert!(pack[..2].iter().all(|card| *card < 30), "{pack:?}");
            assert!(pack[0] != pack[1] && pack[1] != pack[2] && pack[0] != pack[2]);
            rare += u32::from(pack[2] >= 100);
        }
        // Three packs in four: 3,000, and six standard deviations is about 165.
        assert!((2835..=3165).contains(&rare), "{rare}");
    }

    #[test]
    fn a_seeded_draft_never_changes() {
        let mut pod = Pod::new(cube(12, 3), 2, 2).unwrap();
        assert_eq!(drafted(&mut pod, 3), PINNED_POOLS);
    }

    const PINNED_POOLS: [[u32; 6]; 2] = [[10, 6, 4, 1, 5, 9], [7, 8, 3, 11, 2, 0]];

    #[test]
    fn packs_go_left_in_the_first_round_and_right_in_the_second() {
        struct Watch(Vec<(usize, Asked, Vec<u32>)>);
        impl Chooser<Seat> for Watch {
            fn choose(&mut self, seat: &Seat, decision: &Decision) -> usize {
                self.0
                    .push((decision.player, decision.asked.clone(), seat.pack.clone()));
                0
            }
        }
        let mut pod = Pod::new(cube(24, 3), 4, 2).unwrap();
        let mut watch = Watch(Vec::new());
        pod.draft(&mut stream(3), &mut watch);
        let pack = |player: usize, round: u32, pick: u32| {
            let asked = Asked::Pick { round, pick };
            let seen = watch
                .0
                .iter()
                .find(|seen| seen.0 == player && seen.1 == asked);
            &seen.expect("the pick was put").2
        };
        for player in 0..4 {
            let (right, left) = ((player + 3) % 4, (player + 1) % 4);
            // The first seat takes the first card, so what it passes on is the rest.
            assert_eq!(pack(player, 0, 1), &pack(right, 0, 0)[1..]);
            assert_eq!(pack(player, 1, 1), &pack(left, 1, 0)[1..]);
        }
    }

    #[test]
    fn a_seat_is_shown_its_own_pool_and_the_pack_in_its_hand_and_nothing_else() {
        struct Watch(Vec<(usize, Vec<u32>, u32)>);
        impl Chooser<Seat> for Watch {
            fn choose(&mut self, seat: &Seat, decision: &Decision) -> usize {
                // Naming every part of a seat keeps this test from compiling when a seat
                // is given another part to show.
                let Seat { pool, pack } = seat;
                let offered: Vec<Choice> = pack.iter().map(|item| Choice::Item(*item)).collect();
                assert_eq!(offered, decision.options);
                self.0.push((decision.player, pool.clone(), pack[1]));
                1
            }
        }
        let mut pod = Pod::new(cube(40, 5), 4, 2).unwrap();
        let mut watch = Watch(Vec::new());
        pod.draft(&mut stream(5), &mut watch);
        // Four picks of each pack of five are put; the last card is taken without asking.
        assert_eq!(watch.0.len(), 4 * 2 * 4);
        for (player, shown, took) in &watch.0 {
            let pool = &pod.seats()[*player].pool;
            assert_eq!(
                shown,
                &pool[..shown.len()],
                "seat {player} sees its own picks"
            );
            assert_eq!(*took, pool[shown.len()]);
        }
        let seen = |player: usize| watch.0.iter().filter(move |seen| seen.0 == player);
        for player in 0..4 {
            let sizes: Vec<usize> = seen(player).map(|seen| seen.1.len()).collect();
            assert_eq!(sizes, [0, 1, 2, 3, 5, 6, 7, 8]);
        }
    }

    #[test]
    fn a_voucher_is_exchanged_for_a_card_of_the_sheet_it_opens() {
        for sealed in [true, false] {
            let mut pod = Pod::new(two_sheets(), 5, 2).unwrap();
            let mut stream = stream(8);
            let mut exchanged = 0;
            for _ in 0..200 {
                if sealed {
                    pod.sealed(&mut stream);
                } else {
                    pod.draft(&mut stream, &mut First);
                }
                let pools = pod.seats().iter().flat_map(|seat| &seat.pool);
                let pools: Vec<u32> = pools.copied().collect();
                assert_eq!(pools.len(), 30, "a card joins a pool for each card dealt");
                assert!(
                    pools.iter().all(|card| *card >= 3),
                    "no voucher is in a pool"
                );
                // Each card is in a pool, still on its sheet, or a voucher set aside.
                let left = &pod.stock.left;
                let aside: Vec<u32> = (0..3).filter(|item| !left[0].contains(item)).collect();
                let everywhere = [&pools, &left[0], &left[1], &aside];
                let everywhere: Vec<u32> = everywhere.into_iter().flatten().copied().collect();
                assert_eq!(
                    sorted(everywhere),
                    (0..30).chain(100..130).collect::<Vec<u32>>()
                );
                exchanged += aside.len();
            }
            assert!(exchanged > 0, "some voucher was drawn");
        }
    }

    #[test]
    fn a_recipe_that_cannot_always_be_dealt_is_refused() {
        let refused =
            |recipe: Recipe, seats, packs| Pod::new(recipe, seats, packs).unwrap_err().to_string();
        assert!(Pod::new(cube(24, 3), 4, 2).is_ok());
        let short = refused(cube(23, 3), 4, 2);
        assert_eq!(
            short,
            r#"draft.sheet_short holds=23 needed=24 packs=8 sheet="cube""#
        );

        // A slot that may fall on either sheet may fall on the same one every time.
        let either = |rare| Recipe {
            sheets: vec![sheet("main", 0..10), sheet("rare", 0..rare)],
            slots: vec![slot(1, &[(0, 9), (1, 1)])],
            vouchers: Vec::new(),
        };
        assert!(Pod::new(either(10), 5, 2).is_ok());
        assert!(refused(either(9), 5, 2).contains(r#"needed=10 packs=10 sheet="rare""#));

        // Every voucher may be drawn, and each then takes a card of the sheet it opens.
        let mut vouchers = two_sheets();
        assert!(Pod::new(vouchers.clone(), 10, 1).is_ok());
        vouchers.sheets[1].cards.truncate(12);
        assert!(refused(vouchers.clone(), 10, 1).contains(r#"needed=13 packs=10 sheet="rare""#));
        vouchers.vouchers.push(Voucher { item: 0, opens: 0 });
        assert_eq!(refused(vouchers, 1, 1), "draft.voucher_repeated item=0");

        let mut unweighted = cube(24, 3);
        unweighted.slots[0].sheets[0].weight = 0;
        assert!(refused(unweighted, 1, 1).contains("draft.slot_weights_invalid"));
        let mut nowhere = cube(24, 3);
        nowhere.slots[0].sheets[0].sheet = 1;
        assert_eq!(
            refused(nowhere, 1, 1),
            "draft.slot_sheet_unknown sheet=1 sheets=1 slot=0"
        );
        assert_eq!(refused(cube(24, 0), 1, 1), "draft.pack_empty");
        assert!(refused(cube(24, 3), 0, 2).contains("seats=0"));
        assert!(refused(cube(24, 3), 2, 0).contains("packs=0"));
    }

    #[test]
    fn first_of_groups_takes_the_first_card_of_the_earliest_group_in_the_pack() {
        let mut policy = FirstOfGroups::new(&[vec![7, 8], vec![1, 8, 2]]);
        let mut pick = |pack: &[u32]| {
            let decision = Decision {
                player: 0,
                asked: Asked::Pick { round: 0, pick: 0 },
                options: pack.iter().map(|item| Choice::Item(*item)).collect(),
            };
            pack[policy.choose(&Seat::default(), &decision)]
        };
        assert_eq!(pick(&[5, 2, 8, 7]), 8, "the first card of the first group");
        assert_eq!(
            pick(&[5, 2, 1, 40]),
            2,
            "the first card of the second group"
        );
        assert_eq!(
            pick(&[5, 40, 6]),
            5,
            "the first card when no group is offered"
        );
    }

    #[test]
    fn a_seat_that_picks_at_random_has_a_stream_of_its_own() {
        let first = |mut policy: Random| policy.0.word();
        let seat = first(random::seat(1, 5, 0));
        assert_eq!(seat, first(random::seat(1, 5, 0)));
        assert_ne!(seat, first(random::seat(1, 5, 1)));
        assert_ne!(seat, first(random::seat(1, 6, 0)));
        assert_ne!(seat, first(random::seat(2, 5, 0)));
        assert_ne!(seat, stream(1).word());
        assert_ne!(seat, Stream::new(1, Use::Games, 5).word());
    }

    proptest! {
        #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(96) })]

        #[test]
        fn every_card_dealt_ends_in_exactly_one_pool(
            seed in any::<u64>(),
            seats in 1u32..7,
            packs in 1u32..4,
            size in 1u32..6,
            spare in 0u32..5,
        ) {
            let dealt = seats * packs * size;
            let mut pod = Pod::new(cube(dealt + spare, size), seats, packs).unwrap();
            let mut sealed = stream(seed);
            pod.sealed(&mut sealed);
            let opened: Vec<Vec<u32>> = pod.seats().iter().map(|seat| seat.pool.clone()).collect();
            for pools in [opened, drafted(&mut pod, seed)] {
                prop_assert!(pools.iter().all(|pool| pool.len() == (packs * size) as usize));
                let mut cards = sorted(pools.concat());
                prop_assert!(cards.iter().all(|card| *card < dealt + spare));
                cards.dedup();
                prop_assert_eq!(cards.len(), dealt as usize);
            }
            prop_assert!(pod.seats().iter().all(|seat| seat.pack.is_empty()));
        }

        #[test]
        fn a_seeded_draft_replays_identically(seed in any::<u64>(), seats in 1u32..7) {
            let mut pod = Pod::new(cube(seats * 8 + 3, 4), seats, 2).unwrap();
            let first = drafted(&mut pod, seed);
            prop_assert_eq!(&first, &drafted(&mut pod, seed));
            let mut fresh = Pod::new(cube(seats * 8 + 3, 4), seats, 2).unwrap();
            prop_assert_eq!(&first, &drafted(&mut fresh, seed));
            prop_assert_ne!(&first, &drafted(&mut pod, seed ^ 1));
        }
    }
}
