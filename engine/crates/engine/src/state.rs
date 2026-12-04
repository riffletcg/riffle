//! The state of one game: players, objects, and the zones the objects are in.
//!
//! A state is plain data. Copying one copies numbers and short lists and shares every
//! behaviour, so a search or a rollback may copy freely. Every collection keeps an order
//! that does not depend on the machine, so the same choices from the same seed give the
//! same game everywhere.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use serde::Serialize;

use crate::choice::{Chooser, Decision};
use crate::derive::{Chars, Derived};
use crate::eval::Reads;
use crate::event::By;
use crate::goldfish::Setup;
use crate::language::{
    Ability, Behaviour, Duration, FaceDown, Instead, Modification, Replacement, Zone,
};
use crate::mana::Mana;
use crate::mana::Pool;
use crate::rng::Stream;

/// A player's seat, counted from zero in turn order.
pub type PlayerId = usize;

/// One object. A card that changes zones becomes a new object with a new number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ObjectId(pub u32);

/// A player or an object that something points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Player(PlayerId),
    Object(ObjectId),
}

impl Target {
    pub fn object(self) -> Option<ObjectId> {
        match self {
            Target::Object(id) => Some(id),
            Target::Player(_) => None,
        }
    }

    pub fn player(self) -> Option<PlayerId> {
        match self {
            Target::Player(player) => Some(player),
            Target::Object(_) => None,
        }
    }
}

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
    /// the object.
    Target {
        source: ObjectId,
        controller: PlayerId,
        target: ObjectId,
    },
    /// Whether the object can be destroyed.
    Destroy(ObjectId),
    /// Whether damage from the source to the object is dealt, and not prevented by what
    /// the object is.
    Damage { source: ObjectId, to: ObjectId },
    /// Whether one object may be, or stay, attached to another.
    Attach { what: ObjectId, to: ObjectId },
    /// Whether a spell or ability on the stack can be countered.
    Counter(ObjectId),
    /// Whether an effect may transform the permanent.
    Transform(ObjectId),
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
    pub enters: fn(&Behaviour, &mut BTreeMap<String, u32>),
    /// Whether a spell with these characteristics stays on the battlefield when it resolves.
    pub permanent: fn(&Chars) -> bool,
    /// Every player has passed in a row with something on the stack: resolve its top
    /// object, or do what the game's rules do instead. Returns whether the players' round
    /// of priority goes on.
    pub resolve: fn(&mut Game, &mut dyn Chooser) -> bool,
    /// The zones a player plays cards from by the rules alone.
    pub hands: &'static [Zone],
    /// The subtypes a land may have, which an effect that sets land types replaces.
    pub land_types: &'static [&'static str],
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
}

/// What was chosen as a spell or ability was put on the stack.
#[derive(Clone, Debug, Default)]
pub struct Spell {
    /// For an ability on the stack: the object it came from, and the ability.
    pub ability: Option<(ObjectId, Arc<Ability>)>,
    pub targets: Vec<Target>,
    /// The names of the alternative and additional costs that were paid.
    pub paid: Vec<String>,
    /// What the event that triggered the ability was about.
    pub about: About,
    /// The value chosen for X.
    pub x: u32,
    /// The modes chosen, by their places.
    pub modes: Vec<usize>,
    /// Whether this is a copy of a spell, which is no card.
    pub copy: bool,
    /// Whether the targets were fixed by what made the ability, and none is chosen anew.
    pub carried: bool,
    /// The mana spent to cast the spell, by kind.
    pub spent: Mana,
    /// Whether a split card was cast as both its halves (702.102).
    pub fused: bool,
}

/// How a face-down spell or permanent is face down, and so how it may be turned face up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Veil {
    pub face_down: FaceDown,
    /// Whether it was manifested or cloaked, and so may be turned face up for its mana cost
    /// if it is a creature card.
    pub manifested: bool,
}

/// Leave to cast a card from where it is: for the alternative cost of a name, or for its
/// mana cost when none is named, from a turn on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permit {
    pub way: Option<String>,
    pub turn: u32,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub id: ObjectId,
    /// The card's number, kept through every zone. A token or an ability has none.
    pub card: Option<u32>,
    pub owner: PlayerId,
    /// Who controls the object before any effect says otherwise.
    pub controller: PlayerId,
    pub zone: Zone,
    /// What the card is printed with.
    pub printed: Arc<Behaviour>,
    /// The values a copy of this object would take: the printed ones, unless the object
    /// entered as a copy of another or has transformed.
    pub copiable: Arc<Behaviour>,
    /// When the object entered its zone or was last attached, for ordering effects.
    pub timestamp: u64,
    /// Who was last seen to control it, with every effect counted, and since when.
    pub held_by: PlayerId,
    pub control_since: u64,
    pub tapped: bool,
    pub damage: u32,
    /// Whether a source with deathtouch has dealt it damage since the rules last checked.
    pub deathtouched: bool,
    pub counters: BTreeMap<String, u32>,
    pub attached_to: Option<ObjectId>,
    /// The player or permanent it is attacking.
    pub attacking: Option<Target>,
    /// The attackers it is blocking.
    pub blocking: Vec<ObjectId>,
    /// Whether, as an attacker, it has been blocked.
    pub blocked: bool,
    /// Whether it has dealt combat damage in this combat's first combat damage step.
    pub struck: bool,
    /// Whether it is a token.
    pub token: bool,
    /// Whether it shows its other face.
    pub transformed: bool,
    /// Whether it is face down: private to every player but its owner and controller.
    pub face_down: bool,
    /// For a face-down spell or permanent, which shows the values the game's rules give
    /// such a thing in place of its own: how it is face down.
    pub veil: Option<Veil>,
    /// Leave its owner has to cast it from where it is: an Adventurer card exiled as its
    /// Adventure resolved, a foretold card, a plotted card.
    pub permit: Option<Permit>,
    /// Whether a loyalty ability of it has been activated this turn.
    pub used: bool,
    /// Its level, which a Class's abilities read; 0 when it has none (717.2).
    pub level: u32,
    /// The card it was melded with, and that card's printed values: a melded permanent is
    /// one object that two cards make (713.6).
    pub melded: Option<(u32, Arc<Behaviour>)>,
    /// For a dungeon, the room its venture marker is in.
    pub room: Option<u32>,
    /// The players who goaded it, until each one's next turn (701.15).
    pub goaded: Vec<PlayerId>,
    /// Whether a player other than the one who controlled it as it became this spell or
    /// permanent has controlled it since.
    pub changed_hands: bool,
    /// The object this card was in the zone it came from.
    pub previous: Option<ObjectId>,
    /// The cards abilities of this object exiled, by the name each pair of abilities
    /// shares.
    pub linked: BTreeMap<String, Vec<ObjectId>>,
    pub spell: Option<Spell>,
    /// Its characteristics where no other object's effects reach, once worked out, for an
    /// object whose own abilities define none of them. Forgotten when the object changes.
    pub(crate) own: OnceLock<Chars>,
}

#[derive(Clone, Debug, Default)]
pub struct Player {
    pub life: i32,
    /// The library, with its top card last.
    pub library: Vec<ObjectId>,
    pub hand: Vec<ObjectId>,
    pub graveyard: Vec<ObjectId>,
    pub pitch: Vec<ObjectId>,
    pub arsenal: Vec<ObjectId>,
    /// The cards the player has outside the game.
    pub sideboard: Vec<ObjectId>,
    pub mana: Pool,
    /// The action points the player has, which a game that counts them spends on actions.
    pub actions: u32,
    pub lands_played: u32,
    /// The mulligans the player has taken.
    pub mulligans: u32,
    /// When the player's most recent turn began.
    pub turn_began: u64,
    pub drew_from_empty: bool,
    pub lost: bool,
    /// The counters the player has, such as poison.
    pub counters: BTreeMap<String, u32>,
    /// The combat damage each commander has dealt the player, by the commander's card.
    pub commander_damage: BTreeMap<u32, u32>,
}

/// A continuous effect a resolved spell or ability left behind on one object.
#[derive(Clone, Debug)]
pub struct Floating {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub timestamp: u64,
    pub affected: ObjectId,
    /// What it does, with every amount worked out as it began.
    pub modify: Vec<Modification>,
    pub duration: Duration,
}

/// A triggered ability that has triggered and waits to be put on the stack.
#[derive(Clone, Debug)]
pub struct Waiting {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub ability: Arc<Ability>,
    pub about: About,
    /// The targets and X of the ability that made a delayed trigger.
    pub carried: Option<(Vec<Target>, u32)>,
}

/// A triggered ability a resolving spell or ability made, which triggers once.
#[derive(Clone, Debug)]
pub struct Delayed {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub ability: Arc<Ability>,
    pub targets: Vec<Target>,
    pub about: About,
    pub x: u32,
    /// Whether it is forgotten when the turn ends.
    pub this_turn: bool,
}

/// What a shield stands in front of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shielded {
    /// Damage that would be dealt to this.
    Damage(Target),
    /// This permanent being destroyed.
    Destroy(ObjectId),
}

/// A replacement or prevention effect a resolved spell or ability left behind, which lasts
/// until the end of the turn or until it is used up.
#[derive(Clone, Debug)]
pub struct Shield {
    pub number: u64,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub shielded: Shielded,
    pub with: Instead,
}

/// A replacement effect of a resolving spell's or ability's own (614.15), which lasts while
/// the effects it belongs to happen.
#[derive(Clone, Debug)]
pub(crate) struct Own {
    pub number: u64,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub targets: Vec<Target>,
    pub replacement: Replacement,
}

/// Cards exiled until an object leaves the battlefield.
#[derive(Clone, Debug)]
pub struct Returning {
    pub source: ObjectId,
    pub cards: Vec<ObjectId>,
}

/// An object as it last was on the battlefield or the stack.
#[derive(Clone, Debug)]
pub struct Known {
    pub chars: Chars,
    pub owner: PlayerId,
    pub counters: BTreeMap<String, u32>,
    pub linked: BTreeMap<String, Vec<ObjectId>>,
    /// What was chosen for it, when it was a spell or an ability on the stack, and the
    /// values a copy of it would take.
    pub spell: Option<Spell>,
    pub copiable: Arc<Behaviour>,
    pub attached_to: Option<ObjectId>,
    pub token: bool,
}

/// Something that happened, kept so that outcomes can be read off a finished game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Happened {
    pub turn: u32,
    pub player: PlayerId,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// The player kept an opening hand after this many mulligans.
    Kept(u32),
    PlayedLand(String),
    Cast(String),
    Resolved(String),
    /// The player was dealt this much damage.
    Damaged(u32),
    Lost,
    /// The game was a draw: it could not go on.
    Drew,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub rules: &'static Rules,
    pub players: Vec<Player>,
    pub battlefield: Vec<ObjectId>,
    /// The stack, with its top object last.
    pub stack: Vec<ObjectId>,
    pub exile: Vec<ObjectId>,
    pub command: Vec<ObjectId>,
    pub turn: u32,
    pub active: PlayerId,
    pub step: &'static str,
    pub waiting: Vec<Waiting>,
    pub delayed: Vec<Delayed>,
    pub shields: Vec<Shield>,
    pub returning: Vec<Returning>,
    pub last_known: BTreeMap<ObjectId, Known>,
    pub history: Vec<Happened>,
    pub stream: Stream,
    /// The cards that are commanders, and how often each has been cast from the command
    /// zone.
    pub commanders: BTreeMap<u32, u32>,
    /// Whether the game ended in a draw.
    pub drawn: bool,
    /// The cards that have left the game with the players who owned them.
    pub left: Vec<u32>,
    /// Whether this combat has had the first of two combat damage steps.
    pub struck_first: bool,
    /// The attacks waiting to join the chain, in the order they left the stack: Flesh and
    /// Blood's queue.
    pub queue: Vec<ObjectId>,
    /// The attacks of a combat that is a chain of attacks, in the order they were made;
    /// the last is the one being fought.
    pub chain: Vec<ObjectId>,
    /// Who holds priority, and how many players in a row have passed: where the players
    /// are in the step, so that a copy of a game asked at priority can be played on.
    pub priority: (PlayerId, usize),
    /// What players have done, and what has resolved with no player doing anything, since
    /// the step began: the two counts that bound a loop.
    pub acted: u32,
    pub resolved: u32,
    /// The replacement effects whose own effects are now happening in place of an event:
    /// the events those effects make are what the event became, so they do not apply again.
    pub(crate) replacing: Vec<By>,
    /// The spell now resolving, until it has left the stack.
    pub(crate) resolving: Option<ObjectId>,
    /// Whether it is day, night, or neither (732): `Some(true)` for day.
    pub day: Option<bool>,
    /// How many seats away each player's range of influence reaches, when the game limits
    /// it (801); every player is in range of every other otherwise.
    pub range: Option<usize>,
    /// The self-replacement effects of the effects now happening.
    pub(crate) own: Vec<Own>,
    objects: Objects,
    effects: Vec<Floating>,
    /// Objects that are in no zone yet: tokens about to enter the battlefield.
    held: Vec<ObjectId>,
    /// How many objects in exile, the command zone, and the graveyards have an ability that
    /// works there, so that looking for them costs nothing in a game with none.
    elsewhere: u32,
    clock: u64,
    next_object: u32,
    next_card: u32,
    derived: OnceLock<Arc<Derived>>,
}

/// The objects of a game, each found by its number at once.
///
/// An object's number is its place in `places`, which holds where the object is kept in
/// `kept`. Numbers are never used again, so `places` grows by one for each object a game
/// makes, while `kept` holds only the objects that exist.
#[derive(Clone, Debug, Default)]
struct Objects {
    kept: Vec<Object>,
    places: Vec<Option<u32>>,
}

impl Objects {
    fn place(&self, id: ObjectId) -> Option<usize> {
        let place = self.places.get(id.0 as usize).copied().flatten()?;
        Some(place as usize)
    }

    fn get(&self, id: ObjectId) -> Option<&Object> {
        self.place(id).map(|place| &self.kept[place])
    }

    fn get_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.place(id).map(|place| &mut self.kept[place])
    }

    /// Every object, in the order of their numbers.
    fn iter(&self) -> impl Iterator<Item = &Object> {
        self.places
            .iter()
            .flatten()
            .map(|place| &self.kept[*place as usize])
    }

    fn len(&self) -> usize {
        self.kept.len()
    }

    fn insert(&mut self, object: Object) {
        let number = object.id.0 as usize;
        if self.places.len() <= number {
            self.places.resize(number + 1, None);
        }
        self.places[number] = u32::try_from(self.kept.len()).ok();
        self.kept.push(object);
    }

    fn remove(&mut self, id: ObjectId) -> Option<Object> {
        let place = self.places.get_mut(id.0 as usize)?.take()? as usize;
        let object = self.kept.swap_remove(place);
        if let Some(moved) = self.kept.get(place) {
            self.places[moved.id.0 as usize] = u32::try_from(place).ok();
        }
        Some(object)
    }
}

/// Every zone, in the order they are checked.
pub const ZONES: [Zone; 10] = [
    Zone::Library,
    Zone::Hand,
    Zone::Battlefield,
    Zone::Graveyard,
    Zone::Stack,
    Zone::Exile,
    Zone::Command,
    Zone::Pitch,
    Zone::Arsenal,
    Zone::Sideboard,
];

impl Game {
    /// A game with no cards yet, for the given number of players.
    pub fn new(rules: &'static Rules, players: usize, life: i32, stream: Stream) -> Self {
        let player = Player {
            life,
            ..Player::default()
        };
        Self {
            rules,
            players: vec![player; players],
            battlefield: Vec::new(),
            stack: Vec::new(),
            exile: Vec::new(),
            command: Vec::new(),
            turn: 0,
            active: 0,
            step: "",
            waiting: Vec::new(),
            delayed: Vec::new(),
            shields: Vec::new(),
            returning: Vec::new(),
            last_known: BTreeMap::new(),
            history: Vec::new(),
            stream,
            commanders: BTreeMap::new(),
            drawn: false,
            left: Vec::new(),
            struck_first: false,
            chain: Vec::new(),
            queue: Vec::new(),
            priority: (0, 0),
            acted: 0,
            resolved: 0,
            replacing: Vec::new(),
            resolving: None,
            day: None,
            range: None,
            own: Vec::new(),
            objects: Objects::default(),
            effects: Vec::new(),
            held: Vec::new(),
            elsewhere: 0,
            clock: 0,
            next_object: 0,
            next_card: 0,
            derived: OnceLock::new(),
        }
    }

    /// The next moment, later than every moment before it.
    pub fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Forget the computed characteristics, which every change to the state may alter.
    fn touch(&mut self) {
        self.derived = OnceLock::new();
    }

    /// Forget them unless what they read is known not to include what changed.
    fn touch_if(&mut self, read: impl Fn(Reads) -> bool) {
        if self
            .derived
            .get()
            .is_some_and(|derived| read(derived.reads))
        {
            self.touch();
        }
    }

    /// Forget them after a change to an object in a zone, or in none. They are worked out
    /// from the objects on the battlefield and the stack, and read objects elsewhere only
    /// through what an effect reads beyond those.
    fn touch_in(&mut self, zone: Option<Zone>) {
        if matches!(zone, Some(Zone::Battlefield | Zone::Stack)) {
            self.touch();
        } else {
            self.touch_unread();
        }
    }

    /// Forget them after a change that no continuous effect reads. One that reads beyond
    /// the objects in view may read what else has changed in the game since, so with one
    /// every change forgets them.
    fn touch_unread(&mut self) {
        self.touch_if(|reads| reads.beyond);
    }

    /// Forget them after a change that only an effect that reads whether objects are
    /// tapped, attacking, or blocking, or that reads beyond the objects, could notice.
    fn touch_status(&mut self) {
        self.touch_if(|reads| reads.status || reads.beyond);
    }

    /// The characteristics of everything on the battlefield and the stack, with every
    /// continuous effect applied.
    pub fn derived(&self) -> &Derived {
        self.derived
            .get_or_init(|| Arc::new(crate::derive::compute(self)))
    }

    /// The same, held apart from the state so the state can change under it.
    pub fn derived_now(&self) -> Arc<Derived> {
        self.derived();
        Arc::clone(self.derived.get().expect("just computed"))
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.objects.get(id)
    }

    pub fn objects(&self) -> impl Iterator<Item = &Object> {
        self.objects.iter()
    }

    /// An object to change. Any change may alter what continuous effects do.
    pub fn object_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.touch_in(self.objects.get(id).map(|object| object.zone));
        let object = self.objects.get_mut(id)?;
        object.own = OnceLock::new();
        Some(object)
    }

    /// An object to change in what no continuous effect reads but its status.
    fn status_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.touch_status();
        self.objects.get_mut(id)
    }

    pub fn set_tapped(&mut self, id: ObjectId, tapped: bool) {
        if let Some(object) = self.status_mut(id) {
            object.tapped = tapped;
        }
    }

    pub fn set_attacking(&mut self, id: ObjectId, attacking: Option<Target>) {
        if let Some(object) = self.status_mut(id) {
            object.attacking = attacking;
            object.blocked = false;
        }
    }

    /// Have a creature block an attacker, or with `None` stop blocking.
    pub fn set_blocking(&mut self, id: ObjectId, attacker: Option<ObjectId>) {
        if let Some(object) = self.status_mut(id) {
            match attacker {
                Some(attacker) => object.blocking.push(attacker),
                None => object.blocking.clear(),
            }
        }
        if let Some(attacker) = attacker.and_then(|attacker| self.status_mut(attacker)) {
            attacker.blocked = true;
        }
    }

    /// The choices made for a spell or ability on the stack, to change. Of them a continuous
    /// effect reads only a spell's X, through its mana value.
    pub(crate) fn spell_mut(&mut self, id: ObjectId) -> Option<&mut Spell> {
        self.touch_if(|reads| reads.chosen || reads.beyond);
        self.objects.get_mut(id)?.spell.as_mut()
    }

    /// Note whether a loyalty ability of a permanent has been activated this turn. No
    /// continuous effect reads it.
    pub fn set_used(&mut self, id: ObjectId, used: bool) {
        self.touch_unread();
        if let Some(object) = self.objects.get_mut(id) {
            object.used = used;
        }
    }

    /// Set the damage marked on an object. No continuous effect reads it.
    pub fn set_damage(&mut self, id: ObjectId, damage: u32, deathtouched: bool) {
        if let Some(object) = self.objects.get_mut(id) {
            (object.damage, object.deathtouched) = (damage, deathtouched);
        }
    }

    /// Note whether a creature has dealt combat damage in a first combat damage step. No
    /// continuous effect reads it.
    pub fn set_struck(&mut self, id: ObjectId, struck: bool) {
        if let Some(object) = self.objects.get_mut(id) {
            object.struck = struck;
        }
    }

    pub fn effects(&self) -> &[Floating] {
        &self.effects
    }

    pub fn add_effect(&mut self, effect: Floating) {
        self.touch();
        self.effects.push(effect);
    }

    /// End every effect whose duration is the one given.
    pub fn end_effects(&mut self, ended: impl Fn(&Floating) -> bool) {
        if self.effects.iter().any(&ended) {
            self.touch();
            self.effects.retain(|effect| !ended(effect));
        } else {
            self.touch_unread();
        }
    }

    /// The list of a zone. A library, hand, or graveyard is its owner's.
    pub fn zone(&self, zone: Zone, owner: PlayerId) -> &Vec<ObjectId> {
        match zone {
            Zone::Library => &self.players[owner].library,
            Zone::Hand => &self.players[owner].hand,
            Zone::Graveyard => &self.players[owner].graveyard,
            Zone::Pitch => &self.players[owner].pitch,
            Zone::Arsenal => &self.players[owner].arsenal,
            Zone::Sideboard => &self.players[owner].sideboard,
            Zone::Battlefield => &self.battlefield,
            Zone::Stack => &self.stack,
            Zone::Exile => &self.exile,
            Zone::Command => &self.command,
        }
    }

    fn zone_mut(&mut self, zone: Zone, owner: PlayerId) -> &mut Vec<ObjectId> {
        match zone {
            Zone::Library => &mut self.players[owner].library,
            Zone::Hand => &mut self.players[owner].hand,
            Zone::Graveyard => &mut self.players[owner].graveyard,
            Zone::Pitch => &mut self.players[owner].pitch,
            Zone::Arsenal => &mut self.players[owner].arsenal,
            Zone::Sideboard => &mut self.players[owner].sideboard,
            Zone::Battlefield => &mut self.battlefield,
            Zone::Stack => &mut self.stack,
            Zone::Exile => &mut self.exile,
            Zone::Command => &mut self.command,
        }
    }

    /// Every object in a zone, over all players for the zones each player has.
    pub fn in_zone(&self, zone: Zone) -> impl Iterator<Item = ObjectId> + '_ {
        let seats = match zone {
            Zone::Library
            | Zone::Hand
            | Zone::Graveyard
            | Zone::Pitch
            | Zone::Arsenal
            | Zone::Sideboard => self.players.len(),
            _ => 1,
        };
        (0..seats).flat_map(move |seat| self.zone(zone, seat).iter().copied())
    }

    /// A new object in no zone yet.
    fn make(&mut self, owner: PlayerId, card: Option<u32>, printed: Arc<Behaviour>) -> Object {
        self.next_object += 1;
        let now = self.tick();
        Object {
            id: ObjectId(self.next_object),
            card,
            owner,
            controller: owner,
            zone: Zone::Library,
            copiable: Arc::clone(&printed),
            printed,
            timestamp: now,
            held_by: owner,
            control_since: now,
            tapped: false,
            damage: 0,
            deathtouched: false,
            counters: BTreeMap::new(),
            attached_to: None,
            attacking: None,
            blocking: Vec::new(),
            blocked: false,
            struck: false,
            token: false,
            transformed: false,
            face_down: false,
            veil: None,
            permit: None,
            used: false,
            level: 0,
            melded: None,
            room: None,
            goaded: Vec::new(),
            changed_hands: false,
            previous: None,
            linked: BTreeMap::new(),
            spell: None,
            own: OnceLock::new(),
        }
    }

    fn place(&mut self, mut object: Object, zone: Zone) -> ObjectId {
        self.touch_in(Some(zone));
        let id = object.id;
        object.zone = zone;
        object.own = OnceLock::new();
        self.zone_mut(zone, object.owner).push(id);
        self.count_elsewhere(&object, 1);
        self.objects.insert(object);
        id
    }

    /// Whether an object is in exile, the command zone, or a graveyard, and has an ability
    /// that may work from there.
    fn works_elsewhere(&self, object: &Object) -> bool {
        matches!(object.zone, Zone::Exile | Zone::Command | Zone::Graveyard)
            && object.printed.works_elsewhere(self.rules.keywords)
    }

    /// Count an object that comes into its zone, or with `-1` leaves it.
    fn count_elsewhere(&mut self, object: &Object, change: i32) {
        if self.works_elsewhere(object) {
            self.elsewhere = self.elsewhere.saturating_add_signed(change);
        }
    }

    /// Count again the objects with abilities that work outside the battlefield, after the
    /// cards in the zones were dealt again.
    pub(crate) fn recount_elsewhere(&mut self) {
        self.elsewhere = self.counted_elsewhere();
    }

    fn counted_elsewhere(&self) -> u32 {
        let counted = self
            .objects
            .iter()
            .filter(|object| self.works_elsewhere(object));
        u32::try_from(counted.count()).unwrap_or(u32::MAX)
    }

    /// Whether any object outside the battlefield has an ability that works where it is.
    pub(crate) fn any_elsewhere(&self) -> bool {
        self.elsewhere > 0
    }

    /// Put a new card into a zone, as when a game is set up. No event happens.
    pub fn add_card(&mut self, owner: PlayerId, behaviour: Arc<Behaviour>, zone: Zone) -> ObjectId {
        self.next_card += 1;
        let mut object = self.make(owner, Some(self.next_card), behaviour);
        if zone == Zone::Battlefield {
            (self.rules.enters)(&object.printed, &mut object.counters);
        }
        self.place(object, zone)
    }

    /// Put an emblem, an object that is no card, into the command zone under a player's
    /// control.
    pub(crate) fn add_emblem(&mut self, owner: PlayerId, values: Arc<Behaviour>) -> ObjectId {
        let emblem = self.make(owner, None, values);
        self.place(emblem, Zone::Command)
    }

    /// A token about to enter the battlefield, in no zone yet.
    pub(crate) fn make_token(&mut self, owner: PlayerId, behaviour: Arc<Behaviour>) -> Object {
        let mut token = self.make(owner, None, behaviour);
        token.token = true;
        token
    }

    /// Keep an object that is in no zone yet where events can ask about it.
    pub(crate) fn hold(&mut self, object: Object) -> ObjectId {
        let id = object.id;
        self.held.push(id);
        self.objects.insert(object);
        id
    }

    /// Whether an object is in no zone yet.
    pub(crate) fn is_held(&self, id: ObjectId) -> bool {
        self.held.contains(&id)
    }

    /// The costs a spell was cast with and its X: of a spell on the stack, of the
    /// permanent it became, or of either as it last was.
    pub fn cast_with(&self, id: ObjectId) -> (&[String], u32) {
        self.cast_as(id)
            .map_or((&[], 0), |spell| (&spell.paid, spell.x))
    }

    /// What was chosen for a spell: on the stack, of the permanent it became, or of either
    /// as it last was.
    pub fn cast_as(&self, id: ObjectId) -> Option<&Spell> {
        let object = self.objects.get(id);
        if let Some(spell) = object.and_then(|object| object.spell.as_ref()) {
            return Some(spell);
        }
        let was = object.and_then(|object| object.previous).unwrap_or(id);
        self.last_known
            .get(&was)
            .and_then(|known| known.spell.as_ref())
    }

    /// Put an ability, or a copy of a spell with the values given, on the stack as an
    /// object of its own.
    pub(crate) fn add_to_stack(
        &mut self,
        controller: PlayerId,
        spell: Spell,
        values: Option<Arc<Behaviour>>,
    ) -> ObjectId {
        let about = values.unwrap_or_else(|| {
            let name = spell
                .ability
                .as_ref()
                .and_then(|(source, _)| self.name(*source));
            Arc::new(Behaviour {
                name: format!("ability of {}", name.unwrap_or_default()),
                ..Behaviour::default()
            })
        });
        let mut object = self.make(controller, None, about);
        object.spell = Some(spell);
        self.place(object, Zone::Stack)
    }

    /// The name of an object, as it is or as it last was: of the face it shows.
    pub fn name(&self, id: ObjectId) -> Option<String> {
        let live = self
            .objects
            .get(id)
            .map(|object| crate::derive::face(object).name.clone());
        live.or_else(|| {
            self.last_known
                .get(&id)
                .map(|known| known.chars.name.to_string())
        })
    }

    /// Take an object out of the game's zones and return it.
    pub(crate) fn lift(&mut self, id: ObjectId) -> Option<Object> {
        self.touch_in(self.objects.get(id).map(|object| object.zone));
        let object = self.objects.remove(id)?;
        if self.held.contains(&id) {
            self.held.retain(|held| *held != id);
        } else {
            self.zone_mut(object.zone, object.owner)
                .retain(|held| *held != id);
            self.count_elsewhere(&object, -1);
        }
        Some(object)
    }

    /// Put a lifted object into a zone as the new object it becomes there.
    ///
    /// A card keeps its number and its printed values and nothing else. A token, an
    /// ability, or a copy of a spell that leaves its zone is gone, and `None` is returned.
    pub(crate) fn land(&mut self, old: Object, zone: Zone, bottom: bool) -> Option<ObjectId> {
        let card = old.card?;
        let new = self.land_card(old.owner, card, old.printed, zone, bottom);
        if let Some(object) = self.objects.get_mut(new) {
            object.previous = Some(old.id);
        }
        Some(new)
    }

    /// Put a card into a zone as a new object, with nothing but its number and its printed
    /// values.
    pub(crate) fn land_card(
        &mut self,
        owner: PlayerId,
        card: u32,
        printed: Arc<Behaviour>,
        zone: Zone,
        bottom: bool,
    ) -> ObjectId {
        let mut new = self.make(owner, Some(card), printed);
        if zone == Zone::Stack {
            new.spell = Some(Spell::default());
        }
        if bottom {
            let id = new.id;
            new.zone = zone;
            self.zone_mut(zone, new.owner).insert(0, id);
            self.count_elsewhere(&new, 1);
            self.objects.insert(new);
            self.touch_in(Some(zone));
            id
        } else {
            self.place(new, zone)
        }
    }

    /// Put an object that is in no zone onto the battlefield as it is.
    pub(crate) fn enter(&mut self, object: Object) -> ObjectId {
        self.place(object, Zone::Battlefield)
    }

    /// The object a card became when it left the zone where it was the given object, if
    /// it has not moved again since; or the object itself while it is still there.
    pub fn follow(&self, id: ObjectId) -> Option<ObjectId> {
        if self.objects.get(id).is_some() {
            return Some(id);
        }
        let next = self
            .objects
            .iter()
            .find(|object| object.previous == Some(id));
        next.map(|object| object.id)
    }

    /// Put a card of a player's library on its bottom. It stays the same object.
    pub(crate) fn sink(&mut self, player: PlayerId, card: ObjectId) {
        let library = &mut self.players[player].library;
        if let Some(place) = library.iter().position(|held| *held == card) {
            library.remove(place);
            library.insert(0, card);
        }
    }

    /// Put a player's library in a random order, drawn from the game's stream.
    pub fn shuffle_library(&mut self, player: PlayerId) {
        let mut library = std::mem::take(&mut self.players[player].library);
        self.stream.shuffle(&mut library);
        self.players[player].library = library;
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

    /// Whether a player is within another's range of influence (801.2): at most the range
    /// of seats away from them, counted either way round the table among the players still
    /// in the game. A player is always in their own range.
    pub fn in_range(&self, player: PlayerId, other: PlayerId) -> bool {
        let Some(range) = self.range else {
            return true;
        };
        let seats = self.players_in_order();
        let place = |seat| seats.iter().position(|held| *held == seat);
        let (Some(one), Some(two)) = (place(player), place(other)) else {
            return player == other;
        };
        let apart = one.abs_diff(two);
        apart.min(seats.len() - apart) <= range
    }

    /// Make it day, or night, as the game's rules have it become (732).
    pub fn set_day(&mut self, day: Option<bool>) {
        self.touch();
        self.day = day;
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

    /// Whether the game has ended: it was drawn, or at most one player is left in it.
    pub fn over(&self) -> bool {
        self.drawn || self.players.iter().filter(|player| !player.lost).count() <= 1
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

    pub fn note(&mut self, player: PlayerId, what: What) {
        let turn = self.turn;
        self.history.push(Happened { turn, player, what });
    }

    /// Whether the state is one the rules allow: every card in exactly one zone or out of
    /// the game with its owner, and every zone's list agreeing with the objects in it.
    /// Returns what is wrong.
    pub fn check(&self) -> Result<(), String> {
        let mut seen = BTreeMap::new();
        for zone in ZONES {
            for id in self.in_zone(zone) {
                let object = self
                    .object(id)
                    .ok_or(format!("{id:?} is listed and is not an object"))?;
                if object.zone != zone {
                    return Err(format!(
                        "{id:?} is listed in {zone:?} and says {:?}",
                        object.zone
                    ));
                }
                if seen.insert(id, zone).is_some() {
                    return Err(format!("{id:?} is in two zones"));
                }
                let marked = object.tapped
                    || object.damage > 0
                    || object.attached_to.is_some()
                    || object.attacking.is_some()
                    || !object.blocking.is_empty();
                if zone != Zone::Battlefield && marked {
                    return Err(format!(
                        "{id:?} in {zone:?} is tapped, damaged, attached, or in combat"
                    ));
                }
                if zone != Zone::Battlefield && object.token {
                    return Err(format!("{id:?} is a token in {zone:?}"));
                }
                if (zone == Zone::Stack) != object.spell.is_some() {
                    return Err(format!("{id:?} in {zone:?} is or is not a spell wrongly"));
                }
            }
        }
        if seen.len() + self.held.len() != self.objects.len() {
            return Err("an object is in no zone".to_owned());
        }
        if self.counted_elsewhere() != self.elsewhere {
            return Err(
                "the objects with abilities that work outside the battlefield are miscounted"
                    .to_owned(),
            );
        }
        let mut cards: Vec<u32> = self
            .objects
            .iter()
            .flat_map(|object| {
                object
                    .card
                    .into_iter()
                    .chain(object.melded.as_ref().map(|(card, _)| *card))
            })
            .chain(self.left.iter().copied())
            .collect();
        cards.sort_unstable();
        if cards != (1..=self.next_card).collect::<Vec<_>>() {
            return Err("a card is missing or is in the game twice".to_owned());
        }
        Ok(())
    }
}
