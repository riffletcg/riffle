//! Hidden information: what one seat can see of a game, and whole games that fit what it
//! sees.
//!
//! A seat sees every public zone, its own hand and arsenal, and how many cards each hidden
//! zone holds. It does not see another seat's hand or arsenal or the order of any library,
//! nor what a face-down card it neither owns nor controls is.
//! A sample deals the cards the seat cannot see back into the places it cannot see, at
//! random, which is what a search over hidden information plays its games from. What a
//! seat learned earlier and can no longer see, such as a card it put on the bottom of its
//! library, is not kept.

use serde::Serialize;

use crate::Zone;
use crate::rng::{Stream, Use};
use crate::state::{Game, ObjectId, PlayerId};

/// An object a seat can see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Seen {
    pub id: ObjectId,
    pub name: String,
    pub controller: PlayerId,
    pub tapped: bool,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
}

/// One player, as a seat sees them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SeenPlayer {
    pub life: i32,
    pub library: usize,
    pub hand: usize,
    /// The cards in hand: the seat's own, and no one else's.
    pub cards: Option<Vec<Seen>>,
    pub graveyard: Vec<Seen>,
    /// The cards given up for mana this turn, in a game that keeps them apart.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pitch: Vec<Seen>,
    /// How many cards the arsenal holds, and the seat's own.
    #[serde(skip_serializing_if = "is_zero")]
    pub arsenal: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arsenal_cards: Option<Vec<Seen>>,
    /// The action points, in a game that counts them.
    #[serde(skip_serializing_if = "is_zero_points")]
    pub actions: u32,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

fn is_zero_points(count: &u32) -> bool {
    *count == 0
}

/// A game as one seat sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct View {
    pub seat: PlayerId,
    pub turn: u32,
    pub active: PlayerId,
    pub step: &'static str,
    pub players: Vec<SeenPlayer>,
    pub battlefield: Vec<Seen>,
    pub stack: Vec<Seen>,
    pub exile: Vec<Seen>,
}

impl Game {
    /// Whether a seat cannot see what an object is: it is face down, and the seat neither
    /// owns nor controls it.
    fn hidden_from(&self, seat: PlayerId, id: ObjectId) -> bool {
        self.object(id).is_some_and(|object| {
            object.face_down && object.owner != seat && object.controller != seat
        })
    }

    fn seen(&self, seat: PlayerId, ids: &[ObjectId]) -> Vec<Seen> {
        let look = self.look();
        let seen = ids.iter().filter_map(|id| {
            let (object, chars) = (self.object(*id)?, look.of(*id)?);
            let shown = !self.hidden_from(seat, *id);
            // A face-down permanent's controller may look at it, and sees what it is.
            let name = match (shown, object.face_down) {
                (false, _) => String::new(),
                (true, true) => object.printed.name.clone(),
                (true, false) => chars.name.to_string(),
            };
            Some(Seen {
                id: *id,
                name,
                controller: chars.controller,
                tapped: object.tapped,
                power: chars.power.filter(|_| shown),
                toughness: chars.toughness.filter(|_| shown),
            })
        });
        seen.collect()
    }

    /// What a seat can see.
    pub fn view(&self, seat: PlayerId) -> View {
        let players = self
            .players
            .iter()
            .enumerate()
            .map(|(at, player)| SeenPlayer {
                life: player.life,
                library: player.library.len(),
                hand: player.hand.len(),
                cards: (at == seat).then(|| self.seen(seat, &player.hand)),
                graveyard: self.seen(seat, &player.graveyard),
                pitch: self.seen(seat, &player.pitch),
                arsenal: player.arsenal.len(),
                arsenal_cards: (at == seat && !player.arsenal.is_empty())
                    .then(|| self.seen(seat, &player.arsenal)),
                actions: player.actions,
            });
        View {
            seat,
            turn: self.turn,
            active: self.active,
            step: self.step,
            players: players.collect(),
            battlefield: self.seen(seat, &self.battlefield),
            stack: self.seen(seat, &self.stack),
            exile: self.seen(seat, &self.exile),
        }
    }

    /// A whole game that fits what a seat sees: the cards it cannot see, dealt at random
    /// into the places it cannot see. The cards are taken in the order of their numbers
    /// before they are dealt, and the game is given a stream of its own, so the sample
    /// depends on what the seat sees and on `stream`, and on nothing hidden.
    pub fn sample(&self, seat: PlayerId, stream: &mut Stream) -> Game {
        let mut game = self.clone();
        let seed = u64::from(stream.word()) << 32 | u64::from(stream.word());
        game.stream = Stream::new(seed, Use::Games, 0);
        for (owner, player) in self.players.iter().enumerate() {
            let mut places = player.library.clone();
            if owner != seat {
                places.extend(&player.hand);
                places.extend(&player.arsenal);
                let shared = [&self.exile, &self.battlefield, &self.stack];
                let all = shared.into_iter().flatten();
                let faced = all.filter(|id| self.hidden_from(seat, **id));
                places
                    .extend(faced.filter(|id| self.object(**id).is_some_and(|o| o.owner == owner)));
            }
            let held = places.iter().filter_map(|id| self.object(*id));
            let mut cards: Vec<_> = held
                .map(|object| (object.card, object.printed.clone()))
                .collect();
            cards.sort_by_key(|(card, _)| *card);
            stream.shuffle(&mut cards);
            for (place, (card, printed)) in places.iter().zip(cards) {
                let object = game
                    .object_mut(*place)
                    .expect("the copy holds the same objects");
                // A face-down spell or permanent keeps showing what face-down things show.
                if object.veil.is_none() {
                    object.copiable = printed.clone();
                }
                (object.card, object.printed) = (card, printed);
            }
        }
        game.recount_elsewhere();
        debug_assert_eq!(
            game.in_zone(Zone::Hand).count(),
            self.in_zone(Zone::Hand).count()
        );
        game
    }
}
