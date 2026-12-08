//! Hidden information: what one seat can see of a game, and whole games that fit what it
//! sees.
//!
//! A seat sees every public zone, its own hand and sideboard and each hidden zone its game
//! declares, how many cards each hidden zone holds, and every card that has been revealed
//! where it still is (701.20). It does not see into another seat's hidden zones or the
//! order of any library, nor what a face-down card it neither owns nor controls is. A view
//! shows every zone the game declares, by its name in a behaviour and by what the game calls
//! it: each player's own, then those the players share. A seat that controls the active player during their turn sees what
//! that player sees as well (724.4).
//!
//! A sample deals the cards the seat cannot see back into the places it cannot see, at
//! random, which is what a search over hidden information plays its games from. A revealed
//! card stays where it is. What a seat learned earlier and can no longer see, such as a
//! card it put on the bottom of its library, is not kept.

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

/// One of a game's zones, as a seat sees it: by its name in a behaviour and by what the game
/// calls it, how many cards it holds, and those the seat can see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SeenZone {
    pub zone: Zone,
    /// What the game calls it, such as Flesh and Blood's `arena` for the battlefield.
    pub called: &'static str,
    pub count: usize,
    /// Its cards in its order, when the seat can see into it: every zone but a library and
    /// another player's hidden zones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards: Option<Vec<Seen>>,
}

/// One player, as a seat sees them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SeenPlayer {
    pub life: i32,
    /// The player's own zones, each the game declares, in the order it declares them.
    pub zones: Vec<SeenZone>,
    /// The cards in the player's hidden zones that have been revealed there, which every
    /// seat knows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revealed: Vec<Seen>,
    /// The action points, in a game that counts them.
    #[serde(skip_serializing_if = "crate::is_zero")]
    pub actions: u32,
}

/// A game as one seat sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct View {
    pub seat: PlayerId,
    pub turn: u32,
    pub active: PlayerId,
    pub step: &'static str,
    pub players: Vec<SeenPlayer>,
    /// The zones the players share, each the game declares, in the order it declares them:
    /// Magic's battlefield, stack, exile, and command zone.
    pub zones: Vec<SeenZone>,
}

/// The zone of those given, if it is among them.
fn find(zones: &[SeenZone], zone: Zone) -> Option<&SeenZone> {
    zones.iter().find(|seen| seen.zone == zone)
}

impl SeenPlayer {
    /// One of the player's zones; nothing for a zone the game does not have.
    pub fn zone(&self, zone: Zone) -> Option<&SeenZone> {
        find(&self.zones, zone)
    }

    /// How many cards one of the player's zones holds: none in a zone the game does not have.
    pub fn count(&self, zone: Zone) -> usize {
        self.zone(zone).map_or(0, |seen| seen.count)
    }

    /// The cards the seat sees in one of the player's zones, if it can see into it.
    pub fn cards(&self, zone: Zone) -> Option<&Vec<Seen>> {
        self.zone(zone).and_then(|seen| seen.cards.as_ref())
    }
}

impl View {
    /// One of the zones the players share; nothing for a zone the game does not have.
    pub fn zone(&self, zone: Zone) -> Option<&SeenZone> {
        find(&self.zones, zone)
    }
}

impl Game {
    /// Whether a seat cannot see what an object is: it is face down, and the seat neither
    /// owns nor controls it.
    fn hidden_from(&self, seat: PlayerId, id: ObjectId) -> bool {
        self.object(id).is_some_and(|object| {
            object.face_down
                && !self.sees(seat, object.owner)
                && !self.sees(seat, object.controller)
        })
    }

    /// The revealed cards in a player's hidden zones.
    fn revealed_of(&self, player: PlayerId) -> Vec<ObjectId> {
        let held = self.player(player);
        let all = self
            .hidden_zones()
            .flat_map(|zone| held.cards(zone))
            .copied();
        let shown = |id: &ObjectId| self.object(*id).is_some_and(|object| object.revealed);
        all.filter(shown).collect()
    }

    /// A player's zones that no one else sees into, in the order a sample deals into them:
    /// the library, the hand, each hidden zone the game declares, and the sideboard.
    fn hidden_zones(&self) -> impl Iterator<Item = Zone> + '_ {
        let declared = self.rules.zones.hidden().iter().copied();
        [Zone::LIBRARY, Zone::HAND]
            .into_iter()
            .chain(declared)
            .chain([Zone::SIDEBOARD])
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

    /// One zone of a player's, or of those shared when `owner` is none, as a seat sees it.
    fn seen_zone(&self, seat: PlayerId, zone: Zone, owner: Option<PlayerId>) -> SeenZone {
        let ids = self.zone(zone, owner.unwrap_or_default());
        let private = owner.is_some_and(|owner| {
            zone == Zone::LIBRARY
                || (!self.sees(seat, owner) && self.hidden_zones().any(|hidden| hidden == zone))
        });
        SeenZone {
            zone,
            called: self.rules.zones.called(zone),
            count: ids.len(),
            cards: (!private).then(|| self.seen(seat, ids)),
        }
    }

    /// What a seat can see.
    pub fn view(&self, seat: PlayerId) -> View {
        let zones = || self.rules.zones.all().map(|(zone, _)| zone);
        let players = self.players().iter().enumerate().map(|(at, player)| {
            let own = zones().filter(|zone| !zone.shared());
            SeenPlayer {
                life: player.life,
                zones: own
                    .map(|zone| self.seen_zone(seat, zone, Some(at)))
                    .collect(),
                revealed: self.seen(seat, &self.revealed_of(at)),
                actions: player.actions,
            }
        });
        let shared = zones().filter(|zone| zone.shared());
        View {
            seat,
            turn: self.turn,
            active: self.active,
            step: self.step,
            players: players.collect(),
            zones: shared
                .map(|zone| self.seen_zone(seat, zone, None))
                .collect(),
        }
    }

    /// A whole game that fits what a seat sees: the cards it cannot see, dealt at random
    /// into the places it cannot see. The cards are taken in the order of their numbers
    /// before they are dealt, and the game is given a stream of its own, so the sample
    /// depends on what the seat sees and on `stream`, and on nothing hidden.
    pub fn sample(&self, seat: PlayerId, stream: &mut Stream) -> Game {
        let mut game = self.clone();
        game.stream = stream.split(Use::Games);
        for (owner, player) in self.players().iter().enumerate() {
            let mut places = player.library.clone();
            if !self.sees(seat, owner) {
                places.extend(
                    self.hidden_zones()
                        .skip(1)
                        .flat_map(|zone| player.cards(zone)),
                );
                let shared = [self.exile(), self.battlefield(), self.stack()];
                let all = shared.into_iter().flatten();
                let faced = all.filter(|id| self.hidden_from(seat, **id));
                places
                    .extend(faced.filter(|id| self.object(**id).is_some_and(|o| o.owner == owner)));
            }
            places.retain(|id| self.object(*id).is_some_and(|object| !object.revealed));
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
            game.in_zone(Zone::HAND).count(),
            self.in_zone(Zone::HAND).count()
        );
        game
    }
}
