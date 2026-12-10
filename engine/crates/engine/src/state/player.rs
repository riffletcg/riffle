//! Players: what each has, the order they take turns in, and how the game ends.

use std::collections::BTreeMap;

use super::{Game, Happened, ObjectId, PlayerId, What};
use crate::language::Zone;
use crate::mana::Pool;
use crate::word::Word;

/// A player: their life, their zones, their mana, and what they have done this turn.
#[derive(Clone, Debug, Default)]
pub struct Player {
    pub life: i32,
    /// The library, with its top card last.
    pub library: Vec<ObjectId>,
    pub hand: Vec<ObjectId>,
    pub graveyard: Vec<ObjectId>,
    /// The cards the player has outside the game.
    pub sideboard: Vec<ObjectId>,
    /// The cards in each of the player's zones that the game declares, such as Flesh and
    /// Blood's pitch and arsenal, by zone, in the order a card first went to each.
    pub declared: Vec<(Zone, Vec<ObjectId>)>,
    pub mana: Pool,
    /// The action points the player has, which a game that counts them spends on actions.
    pub actions: u32,
    /// The mulligans the player has taken.
    pub mulligans: u32,
    /// When the player's most recent turn began.
    pub turn_began: u64,
    pub drew_from_empty: bool,
    pub lost: bool,
    /// The counters the player has, such as poison.
    pub counters: BTreeMap<Word, u32>,
}

impl Player {
    /// The cards in one of the player's own zones: a library, hand, graveyard, or
    /// sideboard, or a zone the game declares. A shared zone holds none of the player's.
    pub fn cards(&self, zone: Zone) -> &[ObjectId] {
        match zone {
            Zone::LIBRARY => &self.library,
            Zone::HAND => &self.hand,
            Zone::GRAVEYARD => &self.graveyard,
            Zone::SIDEBOARD => &self.sideboard,
            _ => (self.declared.iter())
                .find(|(held, _)| *held == zone)
                .map_or(&[], |(_, cards)| cards.as_slice()),
        }
    }

    /// The cards in one of the player's own zones, to change.
    pub(super) fn cards_mut(&mut self, zone: Zone) -> &mut Vec<ObjectId> {
        match zone {
            Zone::LIBRARY => &mut self.library,
            Zone::HAND => &mut self.hand,
            Zone::GRAVEYARD => &mut self.graveyard,
            Zone::SIDEBOARD => &mut self.sideboard,
            _ => {
                let at = match self.declared.iter().position(|(held, _)| *held == zone) {
                    Some(at) => at,
                    None => {
                        self.declared.push((zone, Vec::new()));
                        self.declared.len() - 1
                    }
                };
                &mut self.declared[at].1
            }
        }
    }
}

impl Game {
    /// A player's mana pool, to change. No continuous effect reads a mana pool, so the
    /// characteristics are kept; `Game::check` holds this in debug builds.
    pub fn pool_mut(&mut self, player: PlayerId) -> &mut Pool {
        &mut self.players[player].mana
    }

    /// A player's action points, to spend. No continuous effect reads them, so the
    /// characteristics are kept; `Game::check` holds this in debug builds.
    pub fn actions_mut(&mut self, player: PlayerId) -> &mut u32 {
        &mut self.players[player].actions
    }

    /// Empty every player's mana pool, as happens when a step or phase ends.
    pub fn empty_mana(&mut self) {
        for player in &mut self.players {
            player.mana = Pool::default();
        }
    }

    /// The players still in the game, in turn order from the active player.
    pub fn players_in_order(&self) -> Vec<PlayerId> {
        let count = self.players.len();
        let seats = (0..count).map(|step| (self.active + step) % count);
        seats.filter(|seat| !self.players[*seat].lost).collect()
    }

    /// The player after this one, in turn order, who is still in the game.
    pub fn next_player(&self, player: PlayerId) -> PlayerId {
        let count = self.players.len();
        let mut after = (1..=count).map(|step| (player + step) % count);
        after
            .find(|seat| !self.players[*seat].lost)
            .unwrap_or(player)
    }

    /// The opponents of a player who are still in the game.
    pub fn opponents(&self, player: PlayerId) -> Vec<PlayerId> {
        let seats = self.players_in_order().into_iter();
        seats.filter(|seat| *seat != player).collect()
    }

    /// Whether the game has ended: it was drawn, at most one player is left in it, or an
    /// effect has restarted it.
    pub fn over(&self) -> bool {
        self.drawn || self.players_left() <= 1 || self.restarting.is_some()
    }

    /// How many players are still in the game.
    pub fn players_left(&self) -> usize {
        self.players.iter().filter(|player| !player.lost).count()
    }

    /// The player who has won: the one player left in a game that was not a draw.
    pub fn winner(&self) -> Option<PlayerId> {
        let mut left = (0..self.players.len()).filter(|seat| !self.players[*seat].lost);
        let last = left.next().filter(|_| !self.drawn);
        last.filter(|_| left.next().is_none())
    }

    /// End the game in a draw.
    pub fn draw_game(&mut self) {
        if !self.drawn {
            self.drawn = true;
            self.note(self.active, What::Drew);
        }
    }

    /// Note what a player did or had happen to them. A continuous effect may read it.
    pub fn note(&mut self, player: PlayerId, what: What) {
        self.touch_unread();
        let turn = self.turns_played;
        self.history.push(Happened { turn, player, what });
    }
}
