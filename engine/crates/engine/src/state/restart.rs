//! Restarting the game (728): the game as it is ends, and a new one begins among the same
//! players with the same cards.

use std::sync::Arc;

use super::{Game, ObjectId, PlayerId};
use crate::eval::Ctx;
use crate::language::{Behaviour, Filter, Zone};

/// A restart an effect has called for.
#[derive(Clone, Debug)]
pub(super) struct Restarting {
    /// The player who controlled the effect, who goes first in the new game.
    starter: PlayerId,
    /// The cards the effect keeps out of the new game, by number.
    kept: Vec<u32>,
    /// The kept cards that are put onto the battlefield once the players have kept their
    /// hands.
    enter: Filter,
}

impl Game {
    /// End the game as it is, to restart it once what is happening now is done (728.1).
    /// The game is over until it restarts.
    pub(crate) fn restart(&mut self, starter: PlayerId, kept: Vec<u32>, enter: Filter) {
        self.restarting = Some(Restarting {
            starter,
            kept,
            enter,
        });
    }

    /// The player who goes first in the game an effect has restarted, if one has.
    pub fn restarting(&self) -> Option<PlayerId> {
        self.restarting
            .as_ref()
            .map(|restarting| restarting.starter)
    }

    /// The new game a restart begins, not yet started, with the kept cards in exile
    /// (728.2, 728.5), and those of them that are to be put onto the battlefield.
    ///
    /// Each player still in the game has every card they owned in it, by its number, in
    /// their library, and their commanders in the command zone; their cards outside the
    /// game stay outside it. Tokens, copies, and every effect are gone, and each player
    /// has the life given. The new game's turns are numbered from the first again, while
    /// the turns played go on being counted, and the game's record goes on.
    pub fn restarted(&self, life: i32) -> (Game, Vec<ObjectId>) {
        let Some(restarting) = &self.restarting else {
            return (self.clone(), Vec::new());
        };
        let kept = restarting.kept.as_slice();
        let mut cards: Vec<(u32, PlayerId, Arc<Behaviour>, Zone)> = Vec::new();
        let place = |card: u32, zone: Zone| match zone {
            Zone::SIDEBOARD => Zone::SIDEBOARD,
            _ if kept.contains(&card) => Zone::EXILE,
            _ if self.extra().commander_casts(card).is_some() => Zone::COMMAND,
            _ => Zone::LIBRARY,
        };
        for object in self.objects() {
            let owner = object.owner;
            if let Some(card) = object.card.filter(|_| !self.player(owner).lost) {
                let printed = Arc::clone(&object.printed);
                cards.push((card, owner, printed, place(card, object.zone)));
                if let Some((other, printed)) = &object.melded {
                    let zone = place(*other, object.zone);
                    cards.push((*other, owner, Arc::clone(printed), zone));
                }
            }
        }
        cards.sort_by_key(|(card, ..)| *card);
        let mut game = Game::new(self.rules, self.players.len(), life, self.stream.clone());
        (game.active, game.clock) = (self.active, self.clock);
        game.turns_played = self.turns_played;
        game.next_object = self.next_object;
        game.history.clone_from(&self.history);
        game.left.clone_from(&self.left);
        for (player, was) in game.players.iter_mut().zip(&self.players) {
            player.lost = was.lost;
        }
        let mut exiled = Vec::new();
        for (card, owner, printed, zone) in cards {
            game.next_card = card - 1;
            let id = game.add_card(owner, printed, zone);
            if zone == Zone::EXILE {
                exiled.push(id);
            }
        }
        game.next_card = self.next_card;
        let look = game.look();
        let ctx = |id| Ctx::of(id, restarting.starter);
        let entering = exiled
            .into_iter()
            .filter(|id| look.matches(&ctx(*id), &restarting.enter, *id))
            .collect();
        (game, entering)
    }
}
