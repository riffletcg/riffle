//! Events: the things that happen to objects and players, each open to replacement before
//! it happens and to triggers after.
//!
//! An event is first offered to every replacement and prevention effect that watches for
//! it: the static abilities of permanents, the abilities of an object that is entering, and
//! the shields resolved spells and abilities left behind. Each effect gets one chance at an
//! event, however the event is rewritten. An effect of the object the event is about goes
//! first; among the rest, the player the event affects chooses, and the choice is put again
//! after each one is applied, since applying one can change which others still fit. What
//! is left of the event then happens, and the abilities that watch for it trigger.
//!
//! Replacement is in `replace.rs`, moves between zones in `zones.rs`, and what triggers in
//! `trigger.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::choice::{Asked, Choice, Chooser};
use crate::derive::Chars;
use crate::language::{Ability, Behaviour, Instead, Selector, Trigger, Zone};
use crate::state::{About, Asks, Game, Object, ObjectId, PlayerId, Target, Veil};
use crate::word::Word;

mod replace;
mod trigger;
mod zones;

/// An object going from the zone it is in to another.
#[derive(Clone, Debug)]
pub struct Move {
    pub object: ObjectId,
    pub to: Zone,
    /// Who controls it on the battlefield or the stack; its owner unless said.
    pub controller: Option<PlayerId>,
    pub tapped: bool,
    pub counters: BTreeMap<Word, u32>,
    /// The values it takes when it enters as a copy.
    pub copy: Option<Arc<Behaviour>>,
    /// What it enters attached to.
    pub attach: Option<Target>,
    /// To the bottom of a library, not the top.
    pub bottom: bool,
    /// Whether it enters showing its other face.
    pub transformed: bool,
    /// Whether it leaves the game and goes to no zone, as what a player owns does when the
    /// player leaves.
    pub out: bool,
    /// Whether a player is discarding it.
    pub discarded: bool,
    /// How it is face down on the stack or the battlefield, if it is.
    pub veil: Option<Veil>,
    /// The colour chosen for it as it enters (614.1c, 614.12a).
    pub colour: Option<Word>,
}

impl Move {
    pub fn to(object: ObjectId, to: Zone) -> Self {
        Self {
            object,
            to,
            controller: None,
            tapped: false,
            counters: BTreeMap::new(),
            copy: None,
            attach: None,
            bottom: false,
            transformed: false,
            out: false,
            discarded: false,
            veil: None,
            colour: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Move(Move),
    Damage {
        source: ObjectId,
        to: Target,
        amount: u32,
        combat: bool,
        /// Flesh and Blood's arcane damage.
        arcane: bool,
    },
    Tokens {
        controller: PlayerId,
        count: u32,
        token: Arc<Behaviour>,
        tapped: bool,
        /// The counters each token enters with.
        counters: BTreeMap<Word, u32>,
    },
    Draw {
        player: PlayerId,
    },
    GainLife {
        player: PlayerId,
        amount: u32,
    },
    /// Counters put on an object or given to a player.
    Counters {
        on: Target,
        kind: Word,
        count: u32,
    },
    Destroy {
        object: ObjectId,
        no_regeneration: bool,
    },
    /// A permanent untaps as its controller's untap step has it do.
    Untap {
        object: ObjectId,
    },
    /// A step or phase of the active player's turn begins.
    Begin {
        step: &'static str,
    },
}

/// What makes a replacement: a static ability of an object, or a shield by its number.
#[derive(Clone, Debug)]
pub(crate) enum By {
    Ability(ObjectId, Arc<Ability>),
    Shield(u64),
    /// A self-replacement effect, by its number.
    Own(u64),
}

/// A replacement effect that fits an event.
pub(super) struct Fits {
    source: ObjectId,
    controller: PlayerId,
    by: By,
    instead: Instead,
}

/// One finished move: the object that left, the object it became, and from where to where.
/// An object that left the game went to no zone.
pub(super) type Moved = (ObjectId, Option<ObjectId>, Option<Zone>, Option<Zone>);

impl Game {
    /// Make an event happen, after every replacement effect has had its say. Returns the
    /// new object when the event moved one.
    pub fn perform(&mut self, event: Event, chooser: &mut dyn Chooser) -> Option<ObjectId> {
        let event = self.replaced(event, chooser)?;
        self.carry_out(event, chooser)
    }

    /// The same, for an event with nothing to return: whether it happened at all.
    pub fn happens(&mut self, event: Event, chooser: &mut dyn Chooser) -> bool {
        match self.replaced(event, chooser) {
            Some(event) => {
                self.carry_out(event, chooser);
                true
            }
            None => false,
        }
    }

    /// Move an object to a zone, open to replacement.
    pub fn move_to(
        &mut self,
        object: ObjectId,
        to: Zone,
        chooser: &mut dyn Chooser,
    ) -> Option<ObjectId> {
        self.perform(Event::Move(Move::to(object, to)), chooser)
    }

    /// Move several objects at the same moment: each move is open to replacement, then all
    /// happen together, and what watches sees them leave side by side.
    pub fn perform_all(
        &mut self,
        moves: Vec<Move>,
        chooser: &mut dyn Chooser,
    ) -> Vec<Option<ObjectId>> {
        let mut settled = Vec::new();
        for moved in moves {
            if let Some(Event::Move(moved)) = self.replaced(Event::Move(moved), chooser) {
                settled.push(moved);
            }
        }
        let done = self.relocate_all(settled);
        self.come_back(&done, chooser);
        done.into_iter().map(|(_, new, ..)| new).collect()
    }

    /// An Aura put onto the battlefield other than by resolving as a spell enchants an
    /// object or a player its controller chooses as it enters, without targeting it, from
    /// those it could enchant (303.4f). With none, it stays where it is; a token is made
    /// unattached, and so ceases to exist.
    fn find_host(&mut self, event: Event, chooser: &mut dyn Chooser) -> Option<Event> {
        let Event::Move(mut moved) = event else {
            return Some(event);
        };
        let what = moved.object;
        // What an Aura may enchant is on the battlefield, unless its enchant ability names
        // another zone, as Animate Dead's names a graveyard.
        let enchants = |chars: Chars| {
            chars.abilities.iter().find_map(|ability| match &**ability {
                Ability::Enchant { target } => {
                    let zone = target.objects.as_ref().and_then(|filter| filter.zone);
                    Some((zone.unwrap_or(Zone::BATTLEFIELD), target.players))
                }
                _ => None,
            })
        };
        let entering = self
            .object(what)
            .is_some_and(|object| object.zone != Zone::BATTLEFIELD);
        let zone = self.chars(what).and_then(enchants).filter(|_| entering);
        let Some((zone, players)) =
            zone.filter(|_| moved.to == Zone::BATTLEFIELD && moved.attach.is_none())
        else {
            return Some(Event::Move(moved));
        };
        let fits = |to: &Target| {
            *to != Target::Object(what) && (self.rules.allows)(self, Asks::Attach { what, to: *to })
        };
        let objects: Vec<ObjectId> = match zone {
            Zone::BATTLEFIELD => self.battlefield().to_vec(),
            zone => self.in_zone(zone).collect(),
        };
        let in_game = (0..self.players().len()).filter(|player| !self.player(*player).lost);
        let players = in_game.filter(|_| players).map(Target::Player);
        // A host is offered as an object, as any object chosen without targeting is, and a
        // player as a target.
        let options = (objects.into_iter().map(Target::Object))
            .chain(players)
            .filter(fits)
            .map(|host| match host {
                Target::Object(id) => Choice::Object(id),
                Target::Player(_) => Choice::Target(host),
            })
            .collect();
        let player = moved
            .controller
            .or(self.object(what).map(|object| object.owner))
            .unwrap_or(0);
        match self.ask(chooser, player, Asked::Choose, options) {
            Some(Choice::Object(host)) => moved.attach = Some(Target::Object(host)),
            Some(Choice::Target(host)) => moved.attach = Some(host),
            _ if !self.is_held(what) => return None,
            _ => {}
        }
        Some(Event::Move(moved))
    }

    /// Offer an event to the effects that replace it, one at a time. Returns what is left
    /// of it to happen, or `None` when it was replaced altogether.
    fn replaced(&mut self, event: Event, chooser: &mut dyn Chooser) -> Option<Event> {
        let mut event = event;
        let mut applied: Vec<By> = Vec::new();
        // The player the active player selects to apply their replacement effects first,
        // once for the event (6.5.2b).
        let mut first = None;
        loop {
            let mut fits = self.replacements(&event, &applied);
            if fits.is_empty() {
                if let Event::Move(moved) = &event
                    && !self.may_enter(moved)
                {
                    return None;
                }
                let event = self.entering_counters(event, chooser);
                return self.find_host(event, chooser);
            }
            let subject = match &event {
                Event::Move(moved) => Some(moved.object),
                _ => None,
            };
            let own = |fit: &Fits| Some(fit.source) == subject && matches!(fit.by, By::Ability(..));
            if fits.iter().any(own) {
                fits.retain(own);
            }
            let (mut fits, player) = if self.rules.interactions.replacements_by_kind {
                self.by_kind(fits, &mut first, chooser)
            } else {
                let affected = self.affected(&event);
                (fits, affected)
            };
            let options = fits.iter().map(|fit| Choice::Object(fit.source)).collect();
            let chosen = self.ask(chooser, player, Asked::Replacement, options);
            let place = fits
                .iter()
                .position(|fit| Some(Choice::Object(fit.source)) == chosen);
            let fit = fits.swap_remove(place.unwrap_or(0));
            let gone = self.rewrite(&mut event, &fit, chooser);
            applied.push(fit.by);
            if gone {
                return None;
            }
        }
    }

    /// Whether an object that would be put onto the battlefield showing its own values may
    /// be. One that may not stays where it is (304.4, 307.4).
    fn may_enter(&self, moved: &Move) -> bool {
        let asks = |object: &Object| Asks::Enter {
            what: moved.object,
            back: shows_back(object, moved),
        };
        let plain = moved.copy.is_none() && moved.veil.is_none();
        moved.to != Zone::BATTLEFIELD
            || !plain
            || self
                .object(moved.object)
                .is_none_or(|object| (self.rules.allows)(self, asks(object)))
    }

    /// The counters an object would enter the battlefield with are counters put on it, so
    /// each kind is offered to the effects that replace putting counters: those an effect
    /// gives it and those its printed values give it (122.6), a planeswalker's loyalty
    /// among them.
    fn entering_counters(&mut self, event: Event, chooser: &mut dyn Chooser) -> Event {
        let Event::Move(mut moved) = event else {
            return event;
        };
        if moved.to == Zone::BATTLEFIELD {
            if let Some(object) = self.object(moved.object) {
                let back = object
                    .copiable
                    .back
                    .as_ref()
                    .filter(|_| shows_back(object, &moved));
                let values = moved.copy.as_ref().or(back).unwrap_or(&object.copiable);
                (self.rules.enters)(values, &mut moved.counters);
            }
            let on = Target::Object(moved.object);
            for (kind, count) in std::mem::take(&mut moved.counters) {
                let put = Event::Counters { on, kind, count };
                if let Some(Event::Counters { count, .. }) = self.replaced(put, chooser) {
                    moved.counters.insert(kind, count);
                }
            }
        }
        Event::Move(moved)
    }

    /// Make an event happen as it stands.
    fn carry_out(&mut self, event: Event, chooser: &mut dyn Chooser) -> Option<ObjectId> {
        match event {
            Event::Move(moved) => {
                let done = self.relocate_all(vec![moved]);
                self.come_back(&done, chooser);
                return done.first().and_then(|(_, new, ..)| *new);
            }
            Event::Damage {
                source,
                to,
                amount,
                combat,
                arcane,
            } => {
                let stopped = !(self.rules.allows)(self, Asks::Damage { source, to });
                if amount > 0 && !stopped {
                    (self.rules.damage)(self, chooser, source, to, amount, combat, arcane);
                    let about = About {
                        object: to.object(),
                        player: to.player(),
                        source: Some(source),
                        amount: i32::try_from(amount).unwrap_or(i32::MAX),
                    };
                    self.happened(about, &|look, ctx, trigger| match trigger {
                        Trigger::Damage {
                            source: by,
                            to: dealt,
                            combat: kind,
                        } => {
                            let from = Target::Object(source);
                            by.as_ref().is_none_or(|by| look.picks(ctx, by, from))
                                && dealt
                                    .as_ref()
                                    .is_none_or(|dealt| look.picks(ctx, dealt, to))
                                && kind.is_none_or(|kind| kind == combat)
                        }
                        _ => false,
                    });
                }
            }
            Event::Tokens {
                controller,
                count,
                token,
                tapped,
                counters,
            } => {
                for _ in 0..count {
                    let made = self.make_token(controller, Arc::clone(&token));
                    let entering = Move {
                        controller: Some(controller),
                        tapped,
                        counters: counters.clone(),
                        ..Move::to(self.hold(made), Zone::BATTLEFIELD)
                    };
                    self.perform(Event::Move(entering), chooser);
                }
            }
            Event::Draw { player } => match self.player(player).library.last().copied() {
                Some(top) => {
                    self.move_to(top, Zone::HAND, chooser);
                    let about = About {
                        player: Some(player),
                        ..About::default()
                    };
                    self.happened(about, &|look, ctx, trigger| {
                        matches!(trigger, Trigger::Draws { who } if look.whose(ctx, *who, player))
                    });
                }
                None => self.player_mut(player).drew_from_empty = true,
            },
            Event::GainLife { player, amount } => {
                if amount > 0 && !self.life_fixed(player) {
                    let change = i32::try_from(amount).unwrap_or(i32::MAX);
                    let life = &mut self.player_mut(player).life;
                    *life = life.saturating_add(change);
                    let about = About {
                        player: Some(player),
                        amount: change,
                        ..About::default()
                    };
                    self.happened(about, &|look, ctx, trigger| {
                        matches!(trigger, Trigger::GainsLife { who } if look.whose(ctx, *who, player))
                    });
                }
            }
            Event::Counters { on, kind, count } => self.put_counters(on, kind, count),
            Event::Untap { object } => self.set_tapped(object, false),
            // Whoever destroys moves what is left to destroy, so that permanents destroyed
            // together leave together; a step that begins is its caller's to play.
            Event::Destroy { .. } | Event::Begin { .. } => {}
        }
        None
    }

    fn put_counters(&mut self, on: Target, kind: Word, count: u32) {
        if count == 0 {
            return;
        }
        match on {
            Target::Object(id) => {
                let Some(object) = self.object_mut(id) else {
                    return;
                };
                *object.counters.entry(kind).or_default() += count;
            }
            Target::Player(player) => {
                *self.player_mut(player).counters.entry(kind).or_default() += count;
            }
        }
        self.counters_put(on, kind, count);
    }

    /// Counters were removed: abilities that watch for it trigger.
    pub fn counters_removed(&mut self, on: Target, kind: Word, count: u32) {
        if count == 0 {
            return;
        }
        let about = About {
            object: on.object(),
            player: on.player(),
            amount: i32::try_from(count).unwrap_or(i32::MAX),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| match trigger {
            Trigger::CountersRemoved {
                what,
                counter,
                last,
            } => {
                let none_left = on.object().is_none_or(|id| look.counters(id, kind) == 0);
                counter.is_none_or(|named| named == kind)
                    && (!last || none_left)
                    && look.picks(ctx, what, on)
            }
            _ => false,
        });
    }

    /// Counters were put: abilities that watch for it trigger.
    fn counters_put(&mut self, on: Target, kind: Word, count: u32) {
        let about = About {
            object: on.object(),
            player: on.player(),
            amount: i32::try_from(count).unwrap_or(i32::MAX),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| match trigger {
            Trigger::CountersPut {
                what,
                counter,
                reaching,
            } => {
                let crossed = |mark: u32| {
                    let now = on.object().map_or(0, |id| look.counters(id, kind));
                    now >= mark && now.saturating_sub(count) < mark
                };
                counter.is_none_or(|named| named == kind)
                    && reaching.is_none_or(crossed)
                    && look.picks(ctx, what, on)
            }
            _ => false,
        });
    }

    /// A player loses life.
    pub fn lose_life(&mut self, player: PlayerId, amount: u32) {
        if amount == 0 || self.life_fixed(player) {
            return;
        }
        let change = i32::try_from(amount).unwrap_or(i32::MAX);
        let life = &mut self.player_mut(player).life;
        *life = life.saturating_sub(change);
        let about = About {
            player: Some(player),
            amount: change,
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| {
            matches!(trigger, Trigger::LosesLife { who } if look.whose(ctx, *who, player))
        });
    }

    /// Tap a permanent that is untapped. Returns whether it became tapped.
    pub fn tap(&mut self, id: ObjectId) -> bool {
        let untapped = self
            .object(id)
            .is_some_and(|object| object.zone == Zone::BATTLEFIELD && !object.tapped);
        if untapped {
            self.set_tapped(id, true);
            self.about_object(id, &|look, ctx, trigger| {
                matches!(trigger, Trigger::Tapped { what } if look.picks(ctx, what, Target::Object(id)))
            });
        }
        untapped
    }

    /// A player discards a card.
    /// A player discards a card. What watches for it triggers, and so does the card itself
    /// wherever it went: madness exiles it, and asks it.
    pub fn discard(&mut self, player: PlayerId, card: ObjectId, chooser: &mut dyn Chooser) {
        if self.player(player).hand.contains(&card) {
            let discarded = Move {
                discarded: true,
                ..Move::to(card, Zone::GRAVEYARD)
            };
            let gone = self.perform(Event::Move(discarded), chooser);
            let about = About {
                object: gone,
                player: Some(player),
                ..About::default()
            };
            let mut holders = self.holders();
            let unheld = gone.filter(|id| !holders.contains(id));
            holders.to_mut().extend(unheld);
            let look = self.look();
            let triggered = self.watching(&look, &holders, about, &|look, ctx, trigger| {
                let Trigger::Discards { who, what } = trigger else {
                    return false;
                };
                let picked = |what: &Selector| {
                    gone.is_some_and(|id| look.picks(ctx, what, Target::Object(id)))
                };
                look.whose(ctx, *who, player) && what.as_ref().is_none_or(picked)
            });
            self.trigger(triggered);
        }
    }

    /// Clear an object: a card goes to its owner's graveyard, and anything else, a token,
    /// an ability, or a copy of a spell, ceases to exist.
    pub fn clear(&mut self, id: ObjectId, chooser: &mut dyn Chooser) {
        let card = self
            .object(id)
            .is_some_and(|object| object.card.is_some() && !object.token);
        if card {
            self.move_to(id, Zone::GRAVEYARD, chooser);
        } else {
            self.lift(id);
        }
    }

    /// Take a creature out of combat.
    pub fn leave_combat(&mut self, id: ObjectId) {
        self.set_attacking(id, None);
        self.set_blocking(id, None);
    }
}

/// What an event is about, for the effects that take its place.
pub(super) fn about(event: &Event) -> About {
    let amount = |number: &u32| i32::try_from(*number).unwrap_or(i32::MAX);
    match event {
        Event::Move(moved) => About {
            object: Some(moved.object),
            player: moved.controller,
            ..About::default()
        },
        Event::Damage {
            source,
            to,
            amount: dealt,
            ..
        } => About {
            object: to.object(),
            player: to.player(),
            source: Some(*source),
            amount: amount(dealt),
        },
        Event::Tokens {
            controller, count, ..
        } => About {
            player: Some(*controller),
            amount: amount(count),
            ..About::default()
        },
        Event::Draw { player } => About {
            player: Some(*player),
            ..About::default()
        },
        Event::GainLife {
            player,
            amount: gained,
        } => About {
            player: Some(*player),
            amount: amount(gained),
            ..About::default()
        },
        Event::Counters { on, count, .. } => About {
            object: on.object(),
            player: on.player(),
            amount: amount(count),
            ..About::default()
        },
        Event::Destroy { object, .. } | Event::Untap { object } => About {
            object: Some(*object),
            ..About::default()
        },
        Event::Begin { .. } => About::default(),
    }
}

/// Whether an object that moves shows its other face where it arrives: when the move says
/// so, or when it was cast or is to be played as that face.
fn shows_back(object: &Object, moved: &Move) -> bool {
    moved.transformed || (object.transformed && matches!(object.zone, Zone::HAND | Zone::STACK))
}
