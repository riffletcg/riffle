//! Choices: every point where a player decides, as a question with numbered options.
//!
//! The engine never decides for a player. It states who is asked, what about, and the
//! options the rules allow, and a chooser answers with the place of one option. A seat's
//! policy, a script, a search, and a person are all choosers. The table a question is asked
//! at is a game unless said: a draft asks its picks the same way, at a table of its own.

use serde::Serialize;

use crate::rng::Stream;
use crate::state::{Game, ObjectId, PlayerId, Target};

/// One thing a player may choose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Pass,
    /// Play a land, as its other face with `back`.
    PlayLand {
        card: ObjectId,
        back: bool,
    },
    /// Cast a card, for its mana cost or for the named alternative cost, and as its other
    /// face with `back`; with `fused`, a split card as both its halves (702.102).
    Cast {
        card: ObjectId,
        alternative: Option<String>,
        back: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        fused: bool,
    },
    /// Activate the numbered ability of an object.
    Activate {
        source: ObjectId,
        ability: usize,
    },
    /// Turn a face-down permanent face up: for its mana cost with `mana_cost`, and for the
    /// cost its own ability names otherwise.
    TurnFaceUp {
        card: ObjectId,
        mana_cost: bool,
    },
    Target(Target),
    Object(ObjectId),
    Yes,
    No,
    /// Let the engine tap for the mana a cost still needs.
    PayAutomatically,
    /// A kind of mana, by its place among the kinds.
    Mana(usize),
    Keep,
    Mulligan,
    /// A number: a value for X, a mode or a way to pay by its place, or an amount of damage.
    Number(u32),
    /// An item of a pack, by its number in the pool of items a draft is made from.
    Item(u32),
}

/// What a decision is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Asked {
    /// The player has priority: act, or pass.
    Priority,
    /// Choose the target for a slot of a spell or ability.
    Target { of: ObjectId, slot: usize },
    /// Whether to pay the named optional cost.
    Cost(String),
    /// Which of several replacement effects applies first; the options are their sources.
    /// Where replacement effects apply a kind at a time, it also asks which player applies
    /// theirs first; the options are those players.
    Replacement,
    /// What an object enters as a copy of, or `No` for nothing.
    Copy,
    /// What to sacrifice to pay a cost, or because an effect says to.
    Sacrifice,
    /// An object to pay the named part of a cost with: to exile, to tap, or to return.
    Give(&'static str),
    /// The value of X, the largest that can be paid first.
    X,
    /// Which way to pay the symbols of a cost that can be paid more than one way: the place
    /// of the way among those the player can pay, every symbol's first way first.
    Way,
    /// A mode of a modal spell, or `No` for no more.
    Mode,
    /// Which of the player's triggered abilities goes on the stack next; the options are
    /// their sources.
    Order,
    /// The kind of mana to spend on one generic mana of a cost.
    Spend,
    /// Whether to do what an effect says the player may do.
    May,
    /// Whether the card on top of the library goes to the bottom.
    Scry(ObjectId),
    /// Whether the card on top of the library goes to the graveyard.
    Surveil(ObjectId),
    /// A card found by searching, or `No` for none.
    Search,
    /// One object for an effect that says to choose one.
    Choose,
    /// Activate a mana ability towards a cost, or let the engine pay.
    Mana,
    /// A card in hand to give up for the mana a cost still needs.
    Pitch,
    /// A card to defend the attack with, or `No` for no more.
    Defend(ObjectId),
    /// A card from hand to put into the arsenal, or `No` for none.
    Arsenal,
    /// The kind of mana to add.
    Colour,
    /// Keep the opening hand or take a mulligan.
    Mulligan,
    /// A card to put on the bottom of the library after a mulligan.
    Bottom,
    /// What the creature attacks: `No` for nothing, or a player, planeswalker, or battle.
    Attack(ObjectId),
    /// What the creature blocks: `No` for nothing, or an attacker.
    Block(ObjectId),
    /// How much of the combat damage a creature still has to assign goes to this.
    Assign { from: ObjectId, to: Target },
    /// A card to discard down to the hand's size.
    Discard,
    /// A card to take from the pack in hand: the round of packs and the pick within it,
    /// each counted from zero.
    Pick { round: u32, pick: u32 },
}

/// A question put to a player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub player: PlayerId,
    pub asked: Asked,
    pub options: Vec<Choice>,
}

/// Something that answers the decisions put at a table: a game, unless another is named.
pub trait Chooser<Table: ?Sized = Game> {
    /// The place of the chosen option among the decision's options.
    fn choose(&mut self, table: &Table, decision: &Decision) -> usize;
}

/// Put a decision to a chooser and return the option chosen. A decision with one option is
/// not put; an answer past the last option is read as the last.
pub fn ask<Table: ?Sized>(
    table: &Table,
    chooser: &mut dyn Chooser<Table>,
    player: PlayerId,
    asked: Asked,
    options: Vec<Choice>,
) -> Option<Choice> {
    let decision = Decision {
        player,
        asked,
        options,
    };
    let place = match decision.options.len() {
        0 => return None,
        1 => 0,
        count => chooser.choose(table, &decision).min(count - 1),
    };
    decision.options.into_iter().nth(place)
}

impl Game {
    /// Put a decision about this game to a chooser.
    pub fn ask(
        &self,
        chooser: &mut dyn Chooser,
        player: PlayerId,
        asked: Asked,
        options: Vec<Choice>,
    ) -> Option<Choice> {
        ask(self, chooser, self.decider(player), asked, options)
    }
}

/// Always the first option: pass priority, pay automatically, say yes.
#[derive(Clone, Copy, Debug, Default)]
pub struct First;

impl<Table: ?Sized> Chooser<Table> for First {
    fn choose(&mut self, _: &Table, _: &Decision) -> usize {
        0
    }
}

/// Any option, each equally likely, from a stream of the chooser's own.
#[derive(Clone, Debug)]
pub struct Random(pub Stream);

impl<Table: ?Sized> Chooser<Table> for Random {
    fn choose(&mut self, _: &Table, decision: &Decision) -> usize {
        let count = crate::saturate(decision.options.len());
        self.0.below(count) as usize
    }
}

/// One chooser to a seat.
pub struct Seats<'a, Table: ?Sized = Game>(pub Vec<&'a mut dyn Chooser<Table>>);

impl<Table: ?Sized> Chooser<Table> for Seats<'_, Table> {
    fn choose(&mut self, table: &Table, decision: &Decision) -> usize {
        self.0[decision.player].choose(table, decision)
    }
}
