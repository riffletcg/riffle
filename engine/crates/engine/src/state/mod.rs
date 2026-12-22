//! The state of one game: players, objects, and the zones the objects are in.
//!
//! A state is plain data. Copying one copies numbers and short lists and shares every
//! behaviour, so a search or a rollback may copy freely. Every collection keeps an order
//! that does not depend on the machine, so the same choices from the same seed give the
//! same game everywhere.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use serde::Serialize;

use crate::derive::Derived;
use crate::eval::Reads;
use crate::event::By;
use crate::language::{Modification, Zone};
use crate::rng::Stream;

mod extension;
mod lasting;
mod object;
mod phasing;
mod player;
mod restart;
mod rules;

pub use extension::{Copied, Extension};
pub(crate) use lasting::Own;
pub use lasting::{Delayed, Floating, Returning, Shield, Shielded, Waiting};
use object::Objects;
pub use object::{Known, Object, Permit, Rare, Spell, Veil};
pub use player::Player;
use restart::Restarting;
pub use rules::{About, Asks, Interactions, Rules, Zones};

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

/// Where the players are in a step's priority.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Priority {
    /// The player who holds priority.
    pub holder: PlayerId,
    /// How many players in a row have passed before them.
    pub passed: usize,
}

/// Something that happened, kept so that outcomes can be read off a finished game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Happened {
    /// The turn it happened in, counted as [`Game::turns_played`] counts it.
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
    /// A permanent of this name was put into the player's graveyard from the battlefield.
    ToGraveyard(String),
    /// The game was a draw: it could not go on.
    Drew,
    /// The player's turn began.
    TurnBegan,
}

#[derive(Clone, Debug)]
pub struct Game {
    pub rules: &'static Rules,
    players: Vec<Player>,
    /// The permanents on the battlefield that have not phased out.
    battlefield: Vec<ObjectId>,
    /// The stack, with its top object last.
    stack: Vec<ObjectId>,
    exile: Vec<ObjectId>,
    command: Vec<ObjectId>,
    /// The game's turn number, counted from the first turn of a game an effect restarted.
    pub turn: u32,
    /// Every turn begun, in this game and in each game it was restarted from: what a limit
    /// on turns counts, and what the record notes each happening by.
    pub turns_played: u32,
    pub active: PlayerId,
    pub step: &'static str,
    pub waiting: Vec<Waiting>,
    pub delayed: Vec<Delayed>,
    pub shields: Vec<Shield>,
    pub returning: Vec<Returning>,
    pub last_known: BTreeMap<ObjectId, Known>,
    pub history: Vec<Happened>,
    pub stream: Stream,
    /// Whether the game ended in a draw.
    pub drawn: bool,
    /// The cards that have left the game with the players who owned them.
    pub left: Vec<u32>,
    /// Where the players are in the step's priority, so that a copy of a game asked at
    /// priority can be played on.
    pub priority: Priority,
    /// The actions players have taken since the step began, which bounds a loop of actions.
    pub acted: u32,
    /// The objects that have resolved since a player last took an action, which bounds a
    /// loop of resolutions with no player acting.
    pub resolved: u32,
    /// The replacement effects whose own effects are now happening in place of an event:
    /// the events those effects make are what the event became, so they do not apply again.
    pub(crate) replacing: Vec<By>,
    /// The spell now resolving, until it has left the stack.
    pub(crate) resolving: Option<ObjectId>,
    /// The self-replacement effects of the effects now happening.
    pub(crate) own: Vec<Own>,
    /// Whether an effect has ended the turn, so that the steps left before its cleanup step
    /// are skipped (725.2).
    pub(crate) ending: bool,
    /// The player who controls the active player this turn (724).
    controlling: Option<PlayerId>,
    /// The players whose next turn another player is to control, each with that player
    /// (724.1).
    to_control: Vec<(PlayerId, PlayerId)>,
    /// The restart an effect has called for, which ends the game as it is (728.1).
    restarting: Option<Restarting>,
    objects: Objects,
    /// What the game's own rules keep, shared with every copy of the game until one changes
    /// it.
    extension: Arc<dyn Extension>,
    /// The permanents that have phased out, which are on the battlefield and in no list of
    /// it.
    phased: Vec<ObjectId>,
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
            turns_played: 0,
            active: 0,
            step: "",
            waiting: Vec::new(),
            delayed: Vec::new(),
            shields: Vec::new(),
            returning: Vec::new(),
            last_known: BTreeMap::new(),
            history: Vec::new(),
            stream,
            drawn: false,
            left: Vec::new(),
            priority: Priority::default(),
            acted: 0,
            resolved: 0,
            replacing: Vec::new(),
            resolving: None,
            own: Vec::new(),
            ending: false,
            controlling: None,
            to_control: Vec::new(),
            restarting: None,
            objects: Objects::default(),
            extension: (rules.extension)(players),
            phased: Vec::new(),
            effects: Vec::new(),
            held: Vec::new(),
            elsewhere: 0,
            clock: 0,
            next_object: 0,
            next_card: 0,
            derived: OnceLock::new(),
        }
    }

    /// Make a change that may prove illegal partway, and put the game back as it was if it
    /// does.
    ///
    /// The copy kept to go back to leaves out the two records that only grow, so that
    /// copying costs nothing for them however long the game has run. The history is cut back
    /// to its length. What is known of objects that have left only ever gains objects that
    /// were in the game when the copy was made, or were made since, so it is cut back to
    /// the objects that were neither.
    pub(crate) fn undoing<T, E>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let history = std::mem::take(&mut self.history);
        let last_known = std::mem::take(&mut self.last_known);
        let before = self.clone();
        (self.history, self.last_known) = (history, last_known);
        let said = self.history.len();
        let done = change(self);
        if done.is_err() {
            let mut history = std::mem::take(&mut self.history);
            let mut last_known = std::mem::take(&mut self.last_known);
            history.truncate(said);
            last_known.retain(|id, _| id.0 <= before.next_object && before.object(*id).is_none());
            *self = before;
            (self.history, self.last_known) = (history, last_known);
        }
        done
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
    /// from the objects on the battlefield, the stack, and the command zone, where emblems
    /// and dungeons are, and read objects elsewhere only through what an effect reads
    /// beyond those.
    fn touch_in(&mut self, zone: Option<Zone>) {
        if matches!(zone, Some(Zone::BATTLEFIELD | Zone::STACK | Zone::COMMAND)) {
            self.touch();
        } else {
            self.touch_unread();
        }
    }

    /// Forget them after a change that no continuous effect reads. One that reads beyond
    /// the objects in view may read what else has changed in the game since, so with one
    /// every change forgets them.
    pub(crate) fn touch_unread(&mut self) {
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

    /// Every player, in seat order, whether still in the game or not.
    pub fn players(&self) -> &[Player] {
        &self.players
    }

    /// A player.
    pub fn player(&self, player: PlayerId) -> &Player {
        &self.players[player]
    }

    /// A player to change. A continuous effect may read a player's life, counters, and
    /// library, so the characteristics are forgotten whenever one reads beyond the objects
    /// in view.
    pub fn player_mut(&mut self, player: PlayerId) -> &mut Player {
        self.touch_unread();
        &mut self.players[player]
    }

    /// Make it this player's turn, the turn of this number; a higher number counts the
    /// turns it passes as played. An effect may read whose turn it is, or what happened
    /// this turn, so the characteristics are forgotten.
    pub fn set_turn(&mut self, active: PlayerId, turn: u32) {
        // A turn an effect ended is over once another begins.
        self.ending &= turn == self.turn;
        // Control of a player lasts their whole turn, and begins with the next turn they
        // take (724.1).
        if active != self.active || turn != self.turn {
            self.controlling = None;
        }
        if turn != self.turn
            && let Some(place) = self.to_control.iter().position(|(held, _)| *held == active)
        {
            self.controlling = Some(self.to_control.remove(place).1);
        }
        self.turns_played += turn.saturating_sub(self.turn);
        self.active = active;
        self.turn = turn;
        self.touch();
    }

    /// Have a player control another player's next turn. A later effect to control the
    /// same player replaces an earlier one (724.1a).
    pub(crate) fn control_next_turn(&mut self, player: PlayerId, controller: PlayerId) {
        self.to_control.retain(|(held, _)| *held != player);
        self.to_control.push((player, controller));
    }

    /// The player who makes a player's decisions: the player controlling them during their
    /// turn, while that player is in the game, and the player themself otherwise (724.5).
    pub fn decider(&self, player: PlayerId) -> PlayerId {
        match self.controlling {
            Some(controller) if player == self.active && !self.player(controller).lost => {
                controller
            }
            _ => player,
        }
    }

    /// Whether a seat sees what a player sees: its own, and the active player's while it
    /// controls them (724.4).
    pub fn sees(&self, seat: PlayerId, player: PlayerId) -> bool {
        seat == player || (player == self.active && self.controlling == Some(seat))
    }

    /// Whether an effect has ended the turn and its cleanup step has yet to begin.
    pub fn turn_ending(&self) -> bool {
        self.ending
    }

    /// Set the spell now resolving. An effect may read whether its spell is resolving, so
    /// the characteristics are forgotten whenever one reads beyond the objects in view.
    pub(crate) fn set_resolving(&mut self, spell: Option<ObjectId>) {
        self.resolving = spell;
        self.touch_unread();
    }

    /// The permanents on the battlefield, but for those that have phased out.
    pub fn battlefield(&self) -> &[ObjectId] {
        &self.battlefield
    }

    /// The stack, with its top object last.
    pub fn stack(&self) -> &[ObjectId] {
        &self.stack
    }

    pub fn exile(&self) -> &[ObjectId] {
        &self.exile
    }

    pub fn command(&self) -> &[ObjectId] {
        &self.command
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
            if attacking.is_none()
                && let Some(rare) = object.rare.as_mut()
            {
                rare.band = None;
            }
        }
    }

    /// Put an attacking creature in the band named by its first creature (702.22c).
    pub fn set_band(&mut self, id: ObjectId, band: ObjectId) {
        if let Some(object) = self.status_mut(id) {
            object.rare_mut().band = Some(band);
        }
    }

    /// Have a creature block an attacker, or with `None` stop blocking.
    pub fn set_blocking(&mut self, id: ObjectId, attacker: Option<ObjectId>) {
        if let Some(object) = self.status_mut(id) {
            match attacker {
                Some(attacker) => object.blocking.push(attacker),
                None => {
                    object.blocking.clear();
                    if let Some(rare) = object.rare.as_mut() {
                        rare.must_block.clear();
                    }
                }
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

    /// What the lasting effects on a player do to them.
    pub fn on_player(&self, player: PlayerId) -> impl Iterator<Item = &Modification> {
        let on = self.effects.iter();
        let on = on.filter(move |effect| effect.affected == Target::Player(player));
        on.flat_map(|effect| &effect.modify)
    }

    /// Whether a player's life total can't change: they neither gain nor lose life, and
    /// pay no life but none (119.7, 119.8).
    pub fn life_fixed(&self, player: PlayerId) -> bool {
        let mut changes = self.on_player(player);
        changes.any(|change| matches!(change, Modification::LifeCantChange))
    }

    /// Whether a player can pay this much life: none, or no more than they have while
    /// their life total can change (119.4).
    pub(crate) fn can_pay_life(&self, player: PlayerId, life: u32) -> bool {
        life == 0
            || (i32::try_from(life).is_ok_and(|life| self.player(player).life >= life)
                && !self.life_fixed(player))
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

    /// The list of a zone. A zone each player has one of, such as a library or a hand, is
    /// its owner's.
    pub fn zone(&self, zone: Zone, owner: PlayerId) -> &[ObjectId] {
        match zone {
            Zone::BATTLEFIELD => &self.battlefield,
            Zone::STACK => &self.stack,
            Zone::EXILE => &self.exile,
            Zone::COMMAND => &self.command,
            _ => self.players[owner].cards(zone),
        }
    }

    fn zone_mut(&mut self, zone: Zone, owner: PlayerId) -> &mut Vec<ObjectId> {
        match zone {
            Zone::BATTLEFIELD => &mut self.battlefield,
            Zone::STACK => &mut self.stack,
            Zone::EXILE => &mut self.exile,
            Zone::COMMAND => &mut self.command,
            _ => self.players[owner].cards_mut(zone),
        }
    }

    /// Every object in a zone, over all players for the zones each player has.
    pub fn in_zone(&self, zone: Zone) -> impl Iterator<Item = ObjectId> + '_ {
        let seats = if zone.shared() { 1 } else { self.players.len() };
        (0..seats).flat_map(move |seat| self.zone(zone, seat).iter().copied())
    }

    /// Every object in the game, in every zone but the sideboard, whose cards are outside
    /// the game (400.11).
    pub fn in_game(&self) -> impl Iterator<Item = ObjectId> + '_ {
        let zones = self.zones().into_iter();
        let inside = zones.filter(|zone| *zone != Zone::SIDEBOARD);
        inside.flat_map(move |zone| self.in_zone(zone))
    }

    /// Every zone that can hold an object: the engine's own, then each the game declares,
    /// then any other a player's cards have gone to.
    fn zones(&self) -> Vec<Zone> {
        let mut zones = Zone::OWN.to_vec();
        let declared = self.rules.zones.declared().iter().copied();
        let elsewhere = self.players.iter().flat_map(|player| &player.declared);
        for zone in declared.chain(elsewhere.map(|(zone, _)| *zone)) {
            if !zones.contains(&zone) {
                zones.push(zone);
            }
        }
        zones
    }

    /// Whether the state is one the rules allow: every card in exactly one zone or out of
    /// the game with its owner, and every zone's list agreeing with the objects in it. A
    /// debug build also checks that the characteristics kept are those the state gives, so
    /// that a change which should have forgotten them is found where it happens.
    /// Returns what is wrong.
    pub fn check(&self) -> Result<(), String> {
        if cfg!(debug_assertions)
            && let Some(kept) = self.derived.get()
        {
            let fresh = crate::derive::compute(self).objects;
            let mut ids = kept.objects.keys().chain(fresh.keys());
            if let Some(stale) = ids.find(|id| kept.objects.get(id) != fresh.get(id)) {
                return Err(format!(
                    "the characteristics kept of {stale:?} are not those the state gives"
                ));
            }
        }
        let mut seen = BTreeMap::new();
        for zone in self.zones() {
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
                if zone != Zone::BATTLEFIELD && marked {
                    return Err(format!(
                        "{id:?} in {zone:?} is tapped, damaged, attached, or in combat"
                    ));
                }
                if zone != Zone::BATTLEFIELD && object.token {
                    return Err(format!("{id:?} is a token in {zone:?}"));
                }
                if (zone == Zone::STACK) != object.spell.is_some() {
                    return Err(format!("{id:?} in {zone:?} is or is not a spell wrongly"));
                }
            }
        }
        if let Some(id) = self
            .last_known
            .keys()
            .find(|id| self.object(**id).is_some())
        {
            return Err(format!("{id:?} is kept as having left and is in the game"));
        }
        for id in &self.phased {
            let object = self
                .object(*id)
                .ok_or(format!("{id:?} has phased out and is not an object"))?;
            if object.zone != Zone::BATTLEFIELD || !object.phased_out {
                return Err(format!("{id:?} has phased out and is not so"));
            }
            if seen.insert(*id, Zone::BATTLEFIELD).is_some() {
                return Err(format!("{id:?} has phased out and is in a zone's list"));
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
