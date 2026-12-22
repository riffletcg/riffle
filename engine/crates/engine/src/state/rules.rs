//! What a game's own rules give the engine, and what they may forbid.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use super::{Extension, Game, ObjectId, PlayerId, Target};
use crate::choice::{Chooser, Decision};
use crate::derive::Chars;
use crate::goldfish::Setup;
use crate::language::{Ability, Behaviour, FaceDown, Zone};
use crate::mana::Resources;
use crate::rng::Stream;
use crate::word::Word;

/// What an event was about, for the abilities that trigger on it or replace it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub object: Option<ObjectId>,
    pub player: Option<PlayerId>,
    /// The source of the damage.
    pub source: Option<ObjectId>,
    /// The damage dealt, the life gained or lost, the counters put, or the spells cast
    /// before a spell this turn.
    pub amount: i32,
}

/// Something the rules of a game may forbid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// Whether a spell or ability from `source`, controlled by `controller`, may target
    /// the object or the player.
    Target {
        source: ObjectId,
        controller: PlayerId,
        target: Target,
    },
    /// Whether the object can be destroyed.
    Destroy(ObjectId),
    /// Whether damage from the source to the object or the player is dealt, and not
    /// prevented by what the object or the player is.
    Damage { source: ObjectId, to: Target },
    /// Whether an object may be, or stay, attached to another object or to a player.
    Attach { what: ObjectId, to: Target },
    /// Whether a spell or ability on the stack can be countered.
    Counter(ObjectId),
    /// Whether an effect may transform the permanent.
    Transform(ObjectId),
    /// Whether the object may be put onto the battlefield showing its own face, or its
    /// other face with `back`. An object put there face down, or as a copy, is not asked.
    Enter { what: ObjectId, back: bool },
    /// Whether the object's activated abilities may be activated.
    Activate(ObjectId),
}

/// What a game needs from the rules of the game being played.
#[derive(Debug)]
pub struct Rules {
    /// The game's code, as lists and releases name it.
    pub game: &'static str,
    /// A game not yet started, a player to each deck, each deck in the order given with
    /// its first card on top.
    pub deal: fn(&[Vec<Arc<Behaviour>>], Stream) -> Game,
    /// A goldfish game not yet started: the deck's player, and an opponent who does
    /// nothing.
    pub goldfish: fn(&[Arc<Behaviour>], Stream) -> Game,
    /// The start-of-game procedure.
    pub start: fn(&mut Game, &mut dyn Chooser),
    /// Play a started game until it is over or the turn given has begun, the players
    /// taking turns in order.
    pub play: fn(&mut Game, &mut dyn Chooser, u32),
    /// Play the first player's turns of a started goldfish game.
    pub play_out: fn(&mut Game, Setup, &mut dyn Chooser),
    /// Check the state and perform every action the rules call for at once. Returns
    /// whether anything was done, so the engine can check again.
    pub state_based_actions: fn(&mut Game, &mut dyn Chooser) -> bool,
    /// The abilities an object has from its types alone, such as a basic land's mana.
    pub intrinsic: fn(&Chars) -> Vec<Arc<Ability>>,
    /// The abilities an object's keywords stand for, added after its other abilities.
    pub keywords: fn(&Chars, &mut Vec<Arc<Ability>>),
    /// Whether the active player may now take one of the turn's main actions: in Magic,
    /// what is done only at a sorcery's time; in Flesh and Blood, an action.
    pub main_phase: fn(&Game) -> bool,
    /// Whether the player may now play a card with these characteristics, as far as the
    /// time goes.
    pub timely: fn(&Game, PlayerId, &Chars) -> bool,
    /// The action points playing a card, or activating one of its abilities, costs.
    pub actions: fn(&Chars, Option<&Ability>) -> u32,
    /// Whether the rules allow what is asked.
    pub allows: fn(&Game, Asks) -> bool,
    /// What damage that is dealt does: to a player's life, to a creature, to counters.
    /// After the source, what is dealt damage, and the amount, it is told whether the
    /// damage is combat damage, and whether it is Flesh and Blood's arcane damage.
    pub damage: fn(&mut Game, &mut dyn Chooser, ObjectId, Target, u32, bool, bool),
    /// The player a creature attacking this player or permanent attacks as its defending player.
    pub defending: fn(&Game, Target) -> Option<PlayerId>,
    /// What an object enters the battlefield with from its printed values alone.
    pub enters: fn(&Behaviour, &mut BTreeMap<Word, u32>),
    /// Whether a spell with these characteristics stays on the battlefield when it resolves.
    pub permanent: fn(&Chars) -> bool,
    /// Every player has passed in a row with something on the stack: resolve its top
    /// object, or do what the game's rules do instead. Returns whether the players' round
    /// of priority goes on.
    pub resolve: fn(&mut Game, &mut dyn Chooser) -> bool,
    /// Whether a game asked this decision can be copied and played on from it with
    /// `resume`.
    pub resumable: fn(&Game, &Decision) -> bool,
    /// Play on a copy of a game from a decision `resumable` allows, until the game is over
    /// or the turn given has begun.
    pub resume: fn(&mut Game, &mut dyn Chooser, u32),
    /// The values a face-down spell or permanent has.
    pub face_down: fn(FaceDown) -> Arc<Behaviour>,
    /// The emblem that stands for a designation a player can take, by its name.
    pub designation: fn(&str) -> Option<Arc<Behaviour>>,
    /// The zones the game has, and what it calls each.
    pub zones: Zones,
    /// The kinds of mana its players' pools hold, and what a card given up to pay a cost
    /// makes.
    pub resources: Resources,
    /// What the game's own rules keep in a game of this many players, as it is dealt.
    pub extension: fn(usize) -> Arc<dyn Extension>,
    /// How effects that apply together are ordered, where the game's rules differ.
    pub interactions: Interactions,
}

/// How a game orders effects that apply together, where its rules differ from Magic's.
#[derive(Clone, Copy, Debug)]
pub struct Interactions {
    /// Replacement effects are applied a kind at a time, as Flesh and Blood's are (6.5):
    /// a spell's or ability's own and those that say how an object enters, then the rest,
    /// then those that prevent damage. Within a kind the players apply theirs in turn from
    /// one the active player selects, once for the event, each ordering their own.
    /// Otherwise the affected player orders them all, after a spell's or ability's own
    /// (616.1).
    pub replacements_by_kind: bool,
    /// Within a layer, an effect that takes abilities away applies before every effect
    /// that gives one, so it takes away only what an object has apart from other effects,
    /// as in Flesh and Blood (6.3.6). Otherwise effects apply in timestamp order (613.7).
    pub removals_first: bool,
}

impl Rules {
    /// The first zone a behaviour names that the game does not have, if one does.
    pub fn lacks(&self, behaviour: &Behaviour) -> Option<Zone> {
        let named = behaviour.zones().iter();
        named.copied().find(|zone| !self.zones.has(*zone))
    }
}

/// The zones a game has, as it declares them: the engine's own that it has, and its own.
///
/// Each is named as a behaviour names it, beside what the game calls it, as a scenario
/// names it. A zone that is not one of the engine's own is one the game declares, and each
/// player has one of it. The names are read into zones the first time they are asked for.
#[derive(Debug)]
pub struct Zones {
    names: &'static [(&'static str, &'static str)],
    hands: &'static [&'static str],
    hidden: &'static [&'static str],
    read: OnceLock<Read>,
}

/// A game's zones, read from their names.
#[derive(Debug)]
struct Read {
    /// Every zone the game has, with what the game calls it, in the order declared.
    called: Vec<(Zone, &'static str)>,
    /// The zones that are not the engine's own, by their names in a behaviour.
    named: Vec<(&'static str, Zone)>,
    /// The zones that are not the engine's own, in the order declared.
    declared: Vec<Zone>,
    hands: Vec<Zone>,
    hidden: Vec<Zone>,
}

impl Zones {
    /// A game's zones: each zone it has by its name in a behaviour, with what the game
    /// calls it; the zones a player plays cards from by the rules alone; and the zones it
    /// declares whose cards only their owner sees, as a hand's. Each name is read as
    /// [`Zone::new`] reads it, and a name it refuses is a fault in the game's own rules,
    /// found the first time they are played.
    pub const fn new(
        names: &'static [(&'static str, &'static str)],
        hands: &'static [&'static str],
        hidden: &'static [&'static str],
    ) -> Self {
        Self {
            names,
            hands,
            hidden,
            read: OnceLock::new(),
        }
    }

    fn read(&self) -> &Read {
        self.read.get_or_init(|| {
            let zone = |name: &str| Zone::new(name).unwrap_or_else(|error| panic!("{error}"));
            let called: Vec<(Zone, &str)> = (self.names.iter())
                .map(|(name, called)| (zone(name), *called))
                .collect();
            let named: Vec<(&str, Zone)> = (self.names.iter().zip(&called))
                .map(|((name, _), (zone, _))| (*name, *zone))
                .filter(|(_, zone)| !zone.own())
                .collect();
            Read {
                declared: named.iter().map(|(_, zone)| *zone).collect(),
                named,
                hands: self.hands.iter().map(|name| zone(name)).collect(),
                hidden: self.hidden.iter().map(|name| zone(name)).collect(),
                called,
            }
        })
    }

    /// Every zone the game has, with what the game calls it, in the order declared.
    pub fn all(&self) -> impl Iterator<Item = (Zone, &'static str)> + '_ {
        self.read().called.iter().copied()
    }

    /// Whether the game has the zone.
    pub fn has(&self, zone: Zone) -> bool {
        self.all().any(|(held, _)| held == zone)
    }

    /// The zones the game declares that are not the engine's own, in the order declared.
    pub fn declared(&self) -> &[Zone] {
        &self.read().declared
    }

    /// A zone the game declares, by its name in a behaviour; nothing for a name the game
    /// does not declare.
    pub fn named(&self, name: &str) -> Option<Zone> {
        let named = self.read().named.iter();
        named
            .copied()
            .find_map(|(held, zone)| (held == name).then_some(zone))
    }

    /// The zones a player plays cards from by the rules alone.
    pub fn hands(&self) -> &[Zone] {
        &self.read().hands
    }

    /// The zones the game declares whose cards only their owner sees.
    pub fn hidden(&self) -> &[Zone] {
        &self.read().hidden
    }

    /// What the game calls a zone; nothing for a zone it does not have.
    pub fn called(&self, zone: Zone) -> &'static str {
        let named = self.read().called.iter().find(|(held, _)| *held == zone);
        named.map_or("", |(_, called)| called)
    }
}
