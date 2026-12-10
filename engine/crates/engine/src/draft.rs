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
//! Two other formats are dealt from the same packs:
//!
//! - **Rochester.** Each round every seat in turn opens one pack face up, and the seats
//!   take from it one card at a time, starting with the seat that opened it. The turn goes
//!   round the table and back, the seat at the end taking two cards in a row: to the left
//!   from the opener in the first round and every second round after it, and to the right
//!   in the others. The seats open their packs in the same direction, the first seat first.
//!   Over a round each seat takes as many cards as a pack holds. A pick is put as in a
//!   draft, its number counting the picks of the round.
//! - **Winston.** Every pack the pod opens, each seat's in turn, is put in one stack, and
//!   the stack's last three cards start three piles. The seats take turns, the first seat
//!   first. On its turn a seat looks at each pile that holds a card, in order, and takes it
//!   or leaves it; a pile left gets the stack's next card, and a pile taken is started again
//!   with one. A seat that leaves every pile takes the stack's next card unseen. A seat
//!   takes a pile without being asked when leaving it would leave it no card to take. The
//!   draft ends when the stack and the piles are empty. Whether to take a pile is put as
//!   [`Asked::May`], with the options [`Choice::Yes`] and [`Choice::No`].
//!
//! # What a seat is shown
//!
//! The table a pick is asked at is the [`Seat`]: the seat's own pool and the cards it may
//! take, which are the pack in its hand, the open pack of a Rochester draft, or the Winston
//! pile it looks at. The round and the pick are in the question. A seat's chooser is handed
//! nothing else, and a `Seat` leads nowhere else, so a policy cannot look at another seat's
//! pool or pack, at the sheets, or at a pack it has passed on.
//!
//! # Random numbers
//!
//! Opening packs and exchanging vouchers draw from the stream the caller gives, which is
//! the game's own ([`Stream::game`]). A seat that picks at random draws from a stream of
//! its own ([`random::seat`]), so the cards dealt do not depend on how the seats pick.
//! [`Pickers`] seats a pod's policies for one game this way, and every seeded deal, the
//! runner's and the service's alike, is dealt through it.

use std::mem;

use riffle_core_lists::format;
use serde_json::json;

use crate::choice::{Asked, Choice, Chooser, Decision, Random, ask};
use crate::problem::Problem;
use crate::rng::Stream;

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
    /// A slot of `count` cards from the sheets given, each as its place in the recipe and
    /// its weight.
    pub fn new(count: u32, sheets: &[(usize, u32)]) -> Self {
        let weighted = |(sheet, weight): &(usize, u32)| Weighted {
            sheet: *sheet,
            weight: *weight,
        };
        Self {
            count,
            sheets: sheets.iter().map(weighted).collect(),
        }
    }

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
    /// The recipe the `packs` part of a format document gives a cube.
    ///
    /// `cube` is the cube's items, each with its copies, in the order of their numbers. A
    /// sheet holds the cube's cards whose items it lists, and those its search matches:
    /// for a sheet with a `where` expression, `searched` is given the sheet's name and the
    /// expression and answers, for each item of the cube, whether it matches. A card is on
    /// one sheet at most, since a single card cannot be dealt from two; a card on no sheet
    /// is never dealt. A name no sheet has, and an item the cube does not hold, are refused.
    pub fn read(
        packs: &format::Packs,
        cube: &[(&str, u32)],
        mut searched: impl FnMut(&str, &str) -> Result<Vec<bool>, Problem>,
    ) -> Result<Self, Problem> {
        let number = |item: &str| (0..).zip(cube).find(|(_, (known, _))| *known == item);
        let place = |sheet: &str| {
            let found = packs.sheets.iter().position(|known| known.name == sheet);
            found.ok_or_else(|| Problem::new("draft.sheet_unknown", &[("sheet", json!(sheet))]))
        };
        let mut on: Vec<Option<&str>> = vec![None; cube.len()];
        let mut sheets = Vec::new();
        for (at, sheet) in packs.sheets.iter().enumerate() {
            let name = sheet.name.as_str();
            if packs.sheets[..at].iter().any(|other| other.name == name) {
                return Err(Problem::new("draft.sheet_twice", &[("sheet", json!(name))]));
            }
            if let Some(stray) = sheet.items.iter().find(|id| number(id).is_none()) {
                let params = [("sheet", json!(name)), ("item_id", json!(stray))];
                return Err(Problem::new("draft.item_outside_cube", &params));
            }
            let matched = match &sheet.filter {
                Some(expression) => searched(name, expression)?,
                None => vec![false; cube.len()],
            };
            let mut cards = Vec::new();
            for (((number, (item, copies)), on), matched) in
                (0..).zip(cube).zip(&mut on).zip(matched)
            {
                if matched || sheet.items.iter().any(|id| id == item) {
                    if let Some(other) = on.replace(name) {
                        let params = [("item_id", json!(item)), ("sheets", json!([other, name]))];
                        return Err(Problem::new("draft.item_on_two_sheets", &params));
                    }
                    cards.extend(std::iter::repeat_n(number, *copies as usize));
                }
            }
            sheets.push(Sheet {
                name: name.to_owned(),
                cards,
            });
        }
        let slot = |slot: &format::Slot| {
            let weighted = slot.sheets.iter().map(|weighted| {
                Ok(Weighted {
                    sheet: place(&weighted.sheet)?,
                    weight: weighted.weight,
                })
            });
            Ok(Slot {
                count: slot.count,
                sheets: weighted.collect::<Result<_, Problem>>()?,
            })
        };
        let voucher = |voucher: &format::Voucher| {
            let item = voucher.item.as_str();
            let outside = || Problem::new("draft.item_outside_cube", &[("item_id", json!(item))]);
            Ok(Voucher {
                item: number(item).ok_or_else(outside)?.0,
                opens: place(&voucher.opens)?,
            })
        };
        Ok(Self {
            sheets,
            slots: packs
                .slots
                .iter()
                .map(slot)
                .collect::<Result<_, Problem>>()?,
            vouchers: (packs.vouchers.iter().map(voucher)).collect::<Result<_, Problem>>()?,
        })
    }

    /// A cube's recipe with nothing more to it: one sheet of the items numbered below
    /// `cards`, each once, and packs of `pack_size` cards drawn from it.
    pub fn cube(cards: u32, pack_size: u32) -> Self {
        Self {
            sheets: vec![Sheet {
                name: "cube".to_owned(),
                cards: (0..cards).collect(),
            }],
            slots: vec![Slot::new(pack_size, &[(0, 1)])],
            vouchers: Vec::new(),
        }
    }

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
            let number = crate::saturate(number);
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
                    self.pick(player, Asked::Pick { round, pick }, stream, choosers);
                }
                self.pass(round % 2 == 0);
            }
        }
    }

    /// Deal a Rochester draft, putting each pick to `choosers` as the seat that makes it.
    pub fn rochester(&mut self, stream: &mut Stream, choosers: &mut dyn Chooser<Seat>) {
        self.reset();
        let (seats, size) = (self.seats.len(), self.stock.recipe.pack_size());
        let mut open = Vec::new();
        for round in 0..self.packs {
            let left = round % 2 == 0;
            // The seat `offset` places on from `from`, in the round's direction.
            let on = |from: usize, offset: usize| {
                let offset = if left { offset } else { seats - offset };
                (from + offset) % seats
            };
            let mut pick = 0;
            for turn in 0..seats {
                let opener = on(0, turn);
                self.stock.open(stream, &mut open);
                for taken in 0..size as usize {
                    // Round the table and back: each lap after the first starts where the
                    // last one ended.
                    let (lap, place) = (taken / seats, taken % seats);
                    let offset = if lap % 2 == 0 {
                        place
                    } else {
                        seats - 1 - place
                    };
                    let player = on(opener, offset);
                    // The open pack is put in the hand of the seat that picks from it.
                    mem::swap(&mut open, &mut self.seats[player].pack);
                    self.pick(player, Asked::Pick { round, pick }, stream, choosers);
                    mem::swap(&mut open, &mut self.seats[player].pack);
                    pick += 1;
                }
            }
        }
    }

    /// Deal a Winston draft, putting each pile a seat looks at to `choosers`.
    pub fn winston(&mut self, stream: &mut Stream, choosers: &mut dyn Chooser<Seat>) {
        self.reset();
        let seats = self.seats.len();
        let mut stack = Vec::new();
        for _ in 0..seats * self.packs as usize {
            self.stock.open(stream, &mut stack);
        }
        let mut piles: [Vec<u32>; 3] = Default::default();
        for pile in &mut piles {
            pile.extend(stack.pop());
        }
        let mut player = 0;
        while piles.iter().any(|pile| !pile.is_empty()) {
            self.look(player, &mut piles, &mut stack, stream, choosers);
            player = (player + 1) % seats;
        }
    }

    /// One seat's turn of a Winston draft: take a pile, or the stack's next card.
    fn look(
        &mut self,
        player: usize,
        piles: &mut [Vec<u32>; 3],
        stack: &mut Vec<u32>,
        stream: &mut Stream,
        choosers: &mut dyn Chooser<Seat>,
    ) {
        for place in 0..piles.len() {
            if !piles[place].is_empty() {
                // Leaving the last pile with cards takes a card for it and one in its stead.
                let last = piles[place + 1..].iter().all(Vec::is_empty);
                let taken = (last && stack.len() < 2) || {
                    mem::swap(&mut piles[place], &mut self.seats[player].pack);
                    let options = vec![Choice::Yes, Choice::No];
                    let seat = &self.seats[player];
                    let answer = ask(seat, choosers, player, Asked::May, options);
                    mem::swap(&mut piles[place], &mut self.seats[player].pack);
                    answer == Some(Choice::Yes)
                };
                let pile = &mut piles[place];
                if taken {
                    for card in mem::take(pile) {
                        let joined = self.stock.join(card, stream);
                        self.seats[player].pool.push(joined);
                    }
                    pile.extend(stack.pop());
                    return;
                }
                pile.extend(stack.pop());
            }
        }
        if let Some(card) = stack.pop() {
            let joined = self.stock.join(card, stream);
            self.seats[player].pool.push(joined);
        }
    }

    /// Put a pick from the cards in a seat's hand to it, and move the card it takes into
    /// its pool.
    fn pick(
        &mut self,
        player: usize,
        asked: Asked,
        stream: &mut Stream,
        choosers: &mut dyn Chooser<Seat>,
    ) {
        let seat = &self.seats[player];
        let options = seat.pack.iter().map(|item| Choice::Item(*item)).collect();
        if let Some(Choice::Item(item)) = ask(seat, choosers, player, asked, options) {
            let Seat { pool, pack } = &mut self.seats[player];
            if let Some(place) = pack.iter().position(|card| *card == item) {
                pack.remove(place);
            }
            pool.push(self.stock.join(item, stream));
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

/// A seat's pick policy.
#[derive(Clone, Debug, PartialEq)]
pub enum Policy {
    /// [`random`]: any card, from the seat's own stream.
    Random,
    FirstOfGroups(FirstOfGroups),
    Ratings(Ratings),
}

/// The seats of a pod, each picking by its policy, seated for one game of a run: a seat
/// that picks at random draws from its own stream for that game ([`random::seat`]).
#[derive(Clone, Debug)]
pub struct Pickers {
    policies: Vec<Policy>,
    /// Each seat's own stream, drawn from only by a seat that picks at random.
    own: Vec<Random>,
}

impl Pickers {
    /// The policies given, one to a seat, seated for the numbered game of a run.
    pub fn new(policies: Vec<Policy>, seed: u64, game: u64) -> Self {
        let mut pickers = Self {
            policies,
            own: Vec::new(),
        };
        pickers.seat(seed, game);
        pickers
    }

    /// Seat the same policies for another game.
    pub fn seat(&mut self, seed: u64, game: u64) {
        let seats = (0..).zip(&self.policies);
        self.own = seats
            .map(|(seat, _)| random::seat(seed, game, seat))
            .collect();
    }
}

impl Chooser<Seat> for Pickers {
    fn choose(&mut self, seat: &Seat, decision: &Decision) -> usize {
        let player = decision.player;
        match &self.policies[player] {
            Policy::Random => self.own[player].choose(seat, decision),
            Policy::FirstOfGroups(policy) => best(seat, decision, |item| policy.score(item)),
            Policy::Ratings(policy) => best(seat, decision, |item| policy.score(item)),
        }
    }
}

/// The choice of a policy that scores the items it knows, a higher score preferred.
///
/// Of a pack it takes the card of the highest score, the first in the pack's order of
/// several, and the first card when it knows none. It takes a Winston pile that holds a
/// card it knows, and leaves one that does not.
fn best(seat: &Seat, decision: &Decision, score: impl Fn(u32) -> Option<f64>) -> usize {
    let place_of = |wanted: &Choice| decision.options.iter().position(|option| option == wanted);
    if decision.asked == Asked::May {
        let known = seat.pack.iter().any(|item| score(*item).is_some());
        let answer = if known { Choice::Yes } else { Choice::No };
        return place_of(&answer).unwrap_or(0);
    }
    let scored = |option: &Choice| match option {
        Choice::Item(item) => score(*item).unwrap_or(f64::NEG_INFINITY),
        _ => f64::NEG_INFINITY,
    };
    let mut chosen = (0, f64::NEG_INFINITY);
    for (place, option) in decision.options.iter().enumerate() {
        let here = scored(option);
        if place == 0 || here > chosen.1 {
            chosen = (place, here);
        }
    }
    chosen.0
}

/// A pick policy a seat of a pod can be given, by name and version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownPick {
    pub name: &'static str,
    pub version: &'static str,
    /// What it does, in a sentence, as the experiment schema describes it.
    pub about: &'static str,
    /// The parameter it takes, if any, and whether it must be given.
    pub takes: Option<(&'static str, bool)>,
}

/// Every pick policy, in the order a refusal lists them.
pub const PICKS: [KnownPick; 3] = [
    KnownPick {
        name: random::NAME,
        version: random::VERSION,
        about: "Takes any card of the pack, each equally likely, and in a Winston draft a pile \
                one time in two.",
        takes: None,
    },
    KnownPick {
        name: FirstOfGroups::NAME,
        version: FirstOfGroups::VERSION,
        about: "Takes the first card of the first of its groups that the pack has a card of, \
                and otherwise the first card of the pack. In a Winston draft it takes a pile \
                that holds a card of one of its groups.",
        takes: Some(("groups", false)),
    },
    KnownPick {
        name: Ratings::NAME,
        version: Ratings::VERSION,
        about: "Takes the card rated highest, the first of them if several are; a rated card \
                before any unrated one, and the first card of the pack if none is rated. In a \
                Winston draft it takes a pile that holds a rated card.",
        takes: Some(("ratings", true)),
    },
];

/// The pick policy `random`.
///
/// It takes any card of the pack, each equally likely, whatever the cards are: it is the
/// engine's [`Random`] chooser. For each pick put to it, it draws one number below the
/// number of options, and so it takes a Winston pile one time in two.
///
/// Each seat draws from a stream of its own, found from the run's seed, the game's number,
/// and the seat's number ([`Stream::picks`]), so no seat shares a stream with a game or
/// with another seat.
pub mod random {
    use super::{Random, Stream};

    pub const NAME: &str = "random";
    pub const VERSION: &str = "1";

    /// The policy for one seat of one game.
    pub fn seat(seed: u64, game: u64, seat: u32) -> Random {
        Random(Stream::picks(seed, game, seat))
    }
}

/// The pick policy `first-of-groups`.
///
/// It is given groups of items in an order of preference. It takes a card of the first
/// group that the pack has a card of; a pack with no card of any group gives up its first
/// card. Among the cards of that group it takes the first in the pack's order. A card in
/// several groups counts as a card of the earliest. It takes a Winston pile that holds a
/// card of any group. It draws no random number.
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

    /// How much the policy wants an item: the earlier its group, the more.
    fn score(&self, item: u32) -> Option<f64> {
        let place = self.rank.get(item as usize).copied();
        place
            .filter(|place| *place != u32::MAX)
            .map(|place| -f64::from(place))
    }
}

/// The pick policy `ratings`.
///
/// It is given a rating for some items, such as a card's win rate when drawn, and takes
/// the card of the pack rated highest; of several rated alike, the first in the pack's
/// order. A card with no rating comes below every rated one, and a pack with none rated
/// gives up its first card. It takes a Winston pile that holds a rated card. It draws no
/// random number.
#[derive(Clone, Debug, PartialEq)]
pub struct Ratings {
    /// For each item, by its number, its rating, if it has one.
    rating: Vec<Option<f64>>,
}

impl Ratings {
    pub const NAME: &'static str = "ratings";
    pub const VERSION: &'static str = "1";

    /// The policy that rates the items given. No ratings at all are refused, since the
    /// policy would only take each pack's first card; so is a rating that is not a finite
    /// number, and an item rated twice.
    pub fn new(ratings: &[(u32, f64)]) -> Result<Self, Problem> {
        if ratings.is_empty() {
            return Err(Problem::new("draft.ratings_missing", &[]));
        }
        let mut rating = Vec::new();
        for (item, value) in ratings {
            let at = *item as usize;
            if rating.len() <= at {
                rating.resize(at + 1, None);
            }
            if !value.is_finite() || rating[at].is_some() {
                let params = [("item", json!(item)), ("rating", json!(value.to_string()))];
                return Err(Problem::new("draft.rating_invalid", &params));
            }
            rating[at] = Some(*value);
        }
        Ok(Self { rating })
    }

    fn score(&self, item: u32) -> Option<f64> {
        self.rating.get(item as usize).copied().flatten()
    }
}

#[cfg(test)]
mod tests;
