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

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::choice::{Asked, Choice, Chooser};
use crate::derive::{Chars, Derived, excepted, face};
use crate::eval::{Ctx, Look};
use crate::language::{
    Ability, Behaviour, Instead, Modification, Replaced, Selector, StaticEffect, Trigger, Zone,
};
use crate::state::{
    About, Asks, Floating, Game, Known, ObjectId, PlayerId, Shielded, Target, Veil, Waiting,
};

/// An object going from the zone it is in to another.
#[derive(Clone, Debug)]
pub struct Move {
    pub object: ObjectId,
    pub to: Zone,
    /// Who controls it on the battlefield or the stack; its owner unless said.
    pub controller: Option<PlayerId>,
    pub tapped: bool,
    pub counters: BTreeMap<String, u32>,
    /// The values it takes when it enters as a copy.
    pub copy: Option<Arc<Behaviour>>,
    /// What it enters attached to.
    pub attach: Option<ObjectId>,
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
        kind: String,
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
struct Fits {
    source: ObjectId,
    controller: PlayerId,
    by: By,
    instead: Instead,
}

/// One finished move: the object that left, the object it became, and from where to where.
/// An object that left the game went to no zone.
type Moved = (ObjectId, Option<ObjectId>, Option<Zone>, Option<Zone>);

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
    /// object its controller chooses as it enters, without targeting it, from those it could
    /// enchant. With none, it stays where it is; a token is made unattached, and so ceases
    /// to exist.
    fn find_host(&mut self, event: Event, chooser: &mut dyn Chooser) -> Option<Event> {
        let Event::Move(mut moved) = event else {
            return Some(event);
        };
        let what = moved.object;
        let enchants = |chars: Chars| {
            chars
                .abilities
                .iter()
                .any(|ability| matches!(&**ability, Ability::Enchant { .. }))
        };
        let aura = self
            .object(what)
            .is_some_and(|object| object.zone != Zone::Battlefield)
            && self.chars(what).is_some_and(enchants);
        if moved.to != Zone::Battlefield || moved.attach.is_some() || !aura {
            return Some(Event::Move(moved));
        }
        let fits = |to: &&ObjectId| {
            **to != what && (self.rules.allows)(self, Asks::Attach { what, to: **to })
        };
        let options: Vec<Choice> = self
            .battlefield
            .iter()
            .filter(fits)
            .map(|to| Choice::Object(*to))
            .collect();
        let player = moved
            .controller
            .or(self.object(what).map(|object| object.owner))
            .unwrap_or(0);
        match self.ask(chooser, player, Asked::Choose, options) {
            Some(Choice::Object(host)) => moved.attach = Some(host),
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
        loop {
            let mut fits = self.replacements(&event, &applied);
            if fits.is_empty() {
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
            let options = fits.iter().map(|fit| Choice::Object(fit.source)).collect();
            let affected = self.affected(&event);
            let chosen = self.ask(chooser, affected, Asked::Replacement, options);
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

    /// The counters an object would enter the battlefield with are counters put on it, so
    /// each kind is offered to the effects that replace putting counters: those an effect
    /// gives it and those its printed values give it (122.6), a planeswalker's loyalty
    /// among them.
    fn entering_counters(&mut self, event: Event, chooser: &mut dyn Chooser) -> Event {
        let Event::Move(mut moved) = event else {
            return event;
        };
        if moved.to == Zone::Battlefield {
            if let Some(object) = self.object(moved.object) {
                let shown = moved.transformed
                    || (object.transformed && matches!(object.zone, Zone::Hand | Zone::Stack));
                let back = object.copiable.back.as_ref().filter(|_| shown);
                let values = moved.copy.as_ref().or(back).unwrap_or(&object.copiable);
                (self.rules.enters)(values, &mut moved.counters);
            }
            let on = Target::Object(moved.object);
            for (kind, count) in std::mem::take(&mut moved.counters) {
                let put = Event::Counters {
                    on,
                    kind: kind.clone(),
                    count,
                };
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
                let stopped = match to {
                    Target::Object(to) => !(self.rules.allows)(self, Asks::Damage { source, to }),
                    Target::Player(_) => false,
                };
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
            } => {
                for _ in 0..count {
                    let made = self.make_token(controller, Arc::clone(&token));
                    let entering = Move {
                        controller: Some(controller),
                        tapped,
                        ..Move::to(self.hold(made), Zone::Battlefield)
                    };
                    self.perform(Event::Move(entering), chooser);
                }
            }
            Event::Draw { player } => match self.players[player].library.last().copied() {
                Some(top) => {
                    self.move_to(top, Zone::Hand, chooser);
                    let about = About {
                        player: Some(player),
                        ..About::default()
                    };
                    self.happened(about, &|look, ctx, trigger| {
                        matches!(trigger, Trigger::Draws { who } if look.whose(ctx, *who, player))
                    });
                }
                None => self.players[player].drew_from_empty = true,
            },
            Event::GainLife { player, amount } => {
                if amount > 0 {
                    let change = i32::try_from(amount).unwrap_or(i32::MAX);
                    self.players[player].life = self.players[player].life.saturating_add(change);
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
            Event::Counters { on, kind, count } => self.put_counters(on, &kind, count),
            Event::Untap { object } => self.set_tapped(object, false),
            // Whoever destroys moves what is left to destroy, so that permanents destroyed
            // together leave together; a step that begins is its caller's to play.
            Event::Destroy { .. } | Event::Begin { .. } => {}
        }
        None
    }

    fn put_counters(&mut self, on: Target, kind: &str, count: u32) {
        if count == 0 {
            return;
        }
        match on {
            Target::Object(id) => {
                let Some(object) = self.object_mut(id) else {
                    return;
                };
                *object.counters.entry(kind.to_owned()).or_default() += count;
            }
            Target::Player(player) => {
                *self.players[player]
                    .counters
                    .entry(kind.to_owned())
                    .or_default() += count;
            }
        }
        self.counters_put(on, kind, count);
    }

    /// Counters were removed: abilities that watch for it trigger.
    pub fn counters_removed(&mut self, on: Target, kind: &str, count: u32) {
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
                counter.as_ref().is_none_or(|named| named == kind)
                    && (!last || none_left)
                    && look.picks(ctx, what, on)
            }
            _ => false,
        });
    }

    /// Counters were put: abilities that watch for it trigger.
    fn counters_put(&mut self, on: Target, kind: &str, count: u32) {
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
                counter.as_ref().is_none_or(|named| named == kind)
                    && reaching.is_none_or(crossed)
                    && look.picks(ctx, what, on)
            }
            _ => false,
        });
    }

    /// A player loses life.
    pub fn lose_life(&mut self, player: PlayerId, amount: u32) {
        if amount == 0 {
            return;
        }
        let change = i32::try_from(amount).unwrap_or(i32::MAX);
        self.players[player].life = self.players[player].life.saturating_sub(change);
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
            .is_some_and(|object| object.zone == Zone::Battlefield && !object.tapped);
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
        if self.players[player].hand.contains(&card) {
            let discarded = Move {
                discarded: true,
                ..Move::to(card, Zone::Graveyard)
            };
            let gone = self.perform(Event::Move(discarded), chooser);
            let about = About {
                object: gone,
                player: Some(player),
                ..About::default()
            };
            let mut holders = self.holders();
            holders.extend(gone.filter(|id| !holders.contains(id)));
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
            self.move_to(id, Zone::Graveyard, chooser);
        } else {
            self.lift(id);
        }
    }

    /// Take a creature out of combat.
    pub fn leave_combat(&mut self, id: ObjectId) {
        self.set_attacking(id, None);
        self.set_blocking(id, None);
    }

    /// The player an event happens to, who orders the replacement effects on it.
    fn affected(&self, event: &Event) -> PlayerId {
        let holder = |id: ObjectId| {
            let seen = self
                .derived()
                .objects
                .get(&id)
                .map(|chars| chars.controller);
            seen.or_else(|| self.object(id).map(|object| object.owner))
                .unwrap_or(self.active)
        };
        let of = |target: &Target| match target {
            Target::Player(player) => *player,
            Target::Object(id) => holder(*id),
        };
        match event {
            Event::Move(moved) => moved.controller.unwrap_or_else(|| holder(moved.object)),
            Event::Damage { to, .. } | Event::Counters { on: to, .. } => of(to),
            Event::Tokens { controller, .. } => *controller,
            Event::Draw { player } | Event::GainLife { player, .. } => *player,
            Event::Destroy { object, .. } | Event::Untap { object } => holder(*object),
            Event::Begin { .. } => self.active,
        }
    }

    /// The replacement effects that fit an event and have not yet been applied to it.
    fn replacements(&self, event: &Event, applied: &[By]) -> Vec<Fits> {
        let look = self.look();
        // An effect has had its chance at an event that is what it already made of another.
        let used = || applied.iter().chain(&self.replacing);
        let done = |holder: ObjectId, ability: &Arc<Ability>| {
            used().any(|by| {
                matches!(by, By::Ability(source, done) if *source == holder && Arc::ptr_eq(done, ability))
            })
        };
        // A spell's or ability's own replacement of its own effects comes before any other.
        let own: Vec<Fits> = self
            .own
            .iter()
            .filter(|own| {
                let ctx = Ctx {
                    targets: &own.targets,
                    ..Ctx::of(own.source, own.controller)
                };
                !used().any(|by| matches!(by, By::Own(number) if *number == own.number))
                    && self.replaces(&look, &ctx, &own.replacement.event, event)
            })
            .map(|own| Fits {
                source: own.source,
                controller: own.controller,
                by: By::Own(own.number),
                instead: own.replacement.with.clone(),
            })
            .collect();
        if !own.is_empty() {
            return own;
        }
        // An effect works from the zone its ability names. The object that is moving is
        // asked as well, where it is and as if it were already where it is going, so that
        // it can change how it enters; one that enters as a copy is asked as the copy.
        let moving = match event {
            Event::Move(moved) if !self.battlefield.contains(&moved.object) => Some(moved),
            _ => None,
        };
        // A card in its owner's graveyard may replace that player's draw, as dredge does.
        let drawing = match event {
            Event::Draw { player } if self.any_elsewhere() => {
                &self.zone(Zone::Graveyard, *player)[..]
            }
            _ => &[],
        };
        let holders = self
            .battlefield
            .iter()
            .chain(moving.map(|moved| &moved.object))
            .chain(drawing);
        let mut fits = Vec::new();
        for holder in holders.copied() {
            let entering = moving.filter(|moved| moved.object == holder);
            let Some(object) = self.object(holder) else {
                continue;
            };
            let copied = entering.and_then(|moved| moved.copy.as_ref());
            let chars: Cow<Chars> = match (copied, look.of(holder)) {
                (Some(copy), _) => Cow::Owned(copy.chars().clone()),
                (None, Some(chars)) => chars,
                (None, None) => continue,
            };
            let entered = entering.and_then(|moved| moved.controller);
            let controller = entered.unwrap_or(if copied.is_some() {
                object.owner
            } else {
                chars.controller
            });
            let (paid, x) = self.cast_with(holder);
            let ctx = Ctx {
                paid,
                x,
                ..Ctx::of(holder, controller)
            };
            for ability in chars.abilities.iter() {
                if let Ability::Static {
                    zone,
                    condition,
                    effect: StaticEffect::Replacement(replacement),
                    ..
                } = &**ability
                    && (*zone == object.zone && !self.is_held(holder)
                        || Some(*zone) == entering.map(|moved| moved.to))
                    && !done(holder, ability)
                    && condition
                        .as_ref()
                        .is_none_or(|condition| look.holds(&ctx, condition))
                    && self.replaces(&look, &ctx, &replacement.event, event)
                {
                    fits.push(Fits {
                        source: holder,
                        controller,
                        by: By::Ability(holder, Arc::clone(ability)),
                        instead: replacement.with.clone(),
                    });
                }
            }
        }
        for shield in &self.shields {
            let stands = match (shield.shielded, event) {
                (Shielded::Damage(target), Event::Damage { to, amount, .. }) => {
                    target == *to && *amount > 0
                }
                (
                    Shielded::Destroy(id),
                    Event::Destroy {
                        object,
                        no_regeneration,
                    },
                ) => id == *object && !no_regeneration,
                _ => false,
            };
            let used =
                used().any(|by| matches!(by, By::Shield(number) if *number == shield.number));
            if stands && !used {
                fits.push(Fits {
                    source: shield.source,
                    controller: shield.controller,
                    by: By::Shield(shield.number),
                    instead: shield.with.clone(),
                });
            }
        }
        fits
    }

    fn replaces(&self, look: &Look, ctx: &Ctx, watched: &Replaced, event: &Event) -> bool {
        let object = |id: &ObjectId| Target::Object(*id);
        match (watched, event) {
            (
                Replaced::Damage {
                    source: by,
                    to: dealt,
                    combat: kind,
                },
                Event::Damage {
                    source,
                    to,
                    amount,
                    combat,
                    ..
                },
            ) => {
                *amount > 0
                    && by.as_ref().is_none_or(|by| look.matches(ctx, by, *source))
                    && dealt
                        .as_ref()
                        .is_none_or(|dealt| look.picks(ctx, dealt, *to))
                    && kind.is_none_or(|kind| kind == *combat)
            }
            (Replaced::Tokens { controller: who }, Event::Tokens { controller, .. }) => {
                look.whose(ctx, *who, *controller)
            }
            (Replaced::Move { what, from, to }, Event::Move(moved)) => {
                let here = self.object(moved.object).map(|object| object.zone);
                let here = here.filter(|_| !self.is_held(moved.object));
                from.is_none_or(|zone| Some(zone) == here)
                    && to.is_none_or(|zone| zone == moved.to)
                    && look.picks(ctx, what, object(&moved.object))
            }
            (Replaced::Draw { who }, Event::Draw { player })
            | (Replaced::GainLife { who }, Event::GainLife { player, .. }) => {
                look.whose(ctx, *who, *player)
            }
            (Replaced::Counters { on, counter }, Event::Counters { on: put, kind, .. }) => {
                counter.as_ref().is_none_or(|named| named == kind) && look.picks(ctx, on, *put)
            }
            (Replaced::Discard { what }, Event::Move(moved)) => {
                moved.discarded && look.picks(ctx, what, object(&moved.object))
            }
            (Replaced::Destroy { what }, Event::Destroy { object: id, .. })
            | (Replaced::Untap { what }, Event::Untap { object: id }) => {
                look.picks(ctx, what, object(id))
            }
            (Replaced::Begin { step, whose }, Event::Begin { step: begins }) => {
                step == begins && look.whose(ctx, *whose, self.active)
            }
            _ => false,
        }
    }

    /// Apply one replacement to an event. Returns whether nothing is left of the event.
    fn rewrite(&mut self, event: &mut Event, fit: &Fits, chooser: &mut dyn Chooser) -> bool {
        let mut gone = false;
        let mut stopped = 0;
        match (&fit.instead, &mut *event) {
            (
                Instead::Times(by),
                Event::Damage { amount: number, .. }
                | Event::GainLife { amount: number, .. }
                | Event::Tokens { count: number, .. }
                | Event::Counters { count: number, .. },
            ) => *number = number.saturating_mul(*by),
            (
                Instead::Plus(more),
                Event::Damage { amount: number, .. }
                | Event::GainLife { amount: number, .. }
                | Event::Tokens { count: number, .. }
                | Event::Counters { count: number, .. },
            ) => *number = number.saturating_add_signed(*more),
            (Instead::Zone(zone), Event::Move(moved)) => moved.to = *zone,
            (Instead::Tapped, Event::Move(moved)) => moved.tapped = true,
            (Instead::Transformed, Event::Move(moved)) => moved.transformed = true,
            (Instead::Counters { kind, count }, Event::Move(moved)) => {
                let (paid, x) = self.cast_with(moved.object);
                let ctx = Ctx {
                    paid,
                    x,
                    ..Ctx::of(fit.source, moved.controller.unwrap_or(fit.controller))
                };
                let entering = ctx.with(Target::Object(moved.object));
                let count = u32::try_from(self.look().amount(&entering, count)).unwrap_or(0);
                *moved.counters.entry(kind.clone()).or_default() += count;
            }
            (Instead::CopyOf { filter, except }, Event::Move(moved)) => {
                let player = moved.controller.unwrap_or(fit.controller);
                let ctx = Ctx::of(fit.source, player);
                let found = self.look().all(&ctx, filter).into_iter();
                let mut options: Vec<Choice> = found.map(Choice::Object).collect();
                options.push(Choice::No);
                if let Some(Choice::Object(original)) =
                    self.ask(chooser, player, Asked::Copy, options)
                {
                    let values = self
                        .object(original)
                        .map(|object| excepted(face(object), except));
                    moved.copy = values;
                }
            }
            (Instead::Prevent(most), Event::Damage { amount, .. }) => {
                stopped = (*most).min(*amount);
                *amount -= stopped;
                gone = *amount == 0;
            }
            (Instead::Regenerate, Event::Destroy { object, .. }) => {
                let id = *object;
                self.set_tapped(id, true);
                self.set_damage(id, 0, false);
                self.leave_combat(id);
                gone = true;
            }
            (Instead::Effects(effects), _) => {
                let (paid, x) = self.cast_with(fit.source);
                let paid = paid.to_vec();
                let ctx = Ctx {
                    about: about(event),
                    paid: &paid,
                    x,
                    ..Ctx::of(fit.source, fit.controller)
                };
                self.replacing.push(fit.by.clone());
                self.run(effects, &ctx, chooser);
                self.replacing.pop();
                gone = true;
            }
            (Instead::Nothing, _) => gone = true,
            _ => {}
        }
        // A shield that prevents a number of damage, or regenerates, is used up.
        if let By::Shield(number) = fit.by {
            let place = self
                .shields
                .iter()
                .position(|shield| shield.number == number);
            match (place, &fit.instead) {
                (Some(place), Instead::Prevent(most)) if *most > stopped => {
                    self.shields[place].with = Instead::Prevent(most - stopped);
                }
                (Some(place), Instead::Prevent(_) | Instead::Regenerate) => {
                    self.shields.remove(place);
                }
                _ => {}
            }
        }
        gone
    }

    /// Move objects together, with no replacement, and let what watches the moves trigger.
    pub(crate) fn relocate_all(&mut self, moves: Vec<Move>) -> Vec<Moved> {
        let before = self.derived_now();
        let mut done: Vec<Moved> = Vec::new();
        for moved in moves {
            let Some(old) = self.object(moved.object) else {
                continue;
            };
            let (from, owner) = (old.zone, old.owner);
            let fresh = self.is_held(moved.object);
            if matches!(from, Zone::Battlefield | Zone::Stack) && !fresh {
                let known = Known {
                    chars: before.objects.get(&old.id).cloned().unwrap_or_default(),
                    owner,
                    counters: old.counters.clone(),
                    linked: old.linked.clone(),
                    spell: old.spell.clone(),
                    copiable: Arc::clone(face(old)),
                    attached_to: old.attached_to,
                    token: old.token,
                };
                self.last_known.insert(moved.object, known);
            }
            let Some(mut lifted) = self.lift(moved.object) else {
                continue;
            };
            let melded = lifted.melded.take();
            let changed_hands = lifted.changed_hands;
            // A card cast or played as its other face keeps showing it on the stack and as
            // the permanent it becomes.
            let shown = lifted.transformed
                && matches!(
                    (from, moved.to),
                    (_, Zone::Stack) | (Zone::Hand | Zone::Stack, Zone::Battlefield)
                );
            // A melded permanent that leaves the battlefield is two cards that go to the same
            // zone (713.8). The second card is seen to arrive there, not to leave, so what
            // watches a permanent leave sees one permanent leave.
            let stays = moved.to == Zone::Battlefield && !moved.out;
            let apart = melded.as_ref().filter(|_| !stays);
            if let Some((card, printed)) = apart {
                if moved.out {
                    self.left.push(*card);
                } else {
                    let other =
                        self.land_card(owner, *card, Arc::clone(printed), moved.to, moved.bottom);
                    done.push((moved.object, Some(other), None, Some(moved.to)));
                }
            }
            let new = if moved.out {
                self.left.extend(lifted.card);
                None
            } else if fresh {
                Some(self.enter(lifted))
            } else {
                self.land(lifted, moved.to, moved.bottom)
            };
            // A card may be put into any zone with counters, as suspend exiles one.
            if let Some(new) = new.filter(|_| !moved.counters.is_empty() && !fresh) {
                let object = self.object_mut(new).expect("it has just landed");
                object.counters.clone_from(&moved.counters);
            }
            if let Some(new) = new
                && matches!(moved.to, Zone::Battlefield | Zone::Stack)
            {
                let controller = moved.controller.unwrap_or(owner);
                let hidden = moved
                    .veil
                    .map(|veil| (self.rules.face_down)(veil.face_down));
                let object = self.object_mut(new).expect("it has just landed");
                object.controller = controller;
                object.held_by = controller;
                object.transformed = moved.transformed || shown;
                // A spell that becomes a permanent is still the one its controller has kept.
                object.changed_hands = changed_hands && from == Zone::Stack;
                if let Some(hidden) = hidden {
                    (object.veil, object.face_down, object.copiable) = (moved.veil, true, hidden);
                }
                if moved.to == Zone::Battlefield {
                    object.tapped = moved.tapped;
                    object.counters = moved.counters;
                    object.attached_to = moved.attach;
                    object.melded = melded;
                    if let Some(copy) = moved.copy {
                        object.copiable = copy;
                    }
                }
            }
            let to = (!moved.out).then_some(moved.to);
            done.push((moved.object, new, (!fresh).then_some(from), to));
        }
        let after = self.derived_now();
        let left: Vec<ObjectId> = done
            .iter()
            .filter(|(.., from, _)| *from == Some(Zone::Battlefield))
            .map(|(old, ..)| *old)
            .collect();
        for each in &done {
            self.moved(&before, &after, &left, each);
            let (_, new, _, to) = *each;
            // Counters an object enters with count as put on it.
            let entered = new.filter(|_| to == Some(Zone::Battlefield));
            let held = entered.and_then(|id| Some((id, self.object(id)?.counters.clone())));
            for (id, (kind, count)) in held
                .iter()
                .flat_map(|(id, held)| held.iter().map(move |c| (*id, c)))
            {
                self.counters_put(Target::Object(id), kind, *count);
            }
        }
        done
    }

    /// Move one object with no replacement.
    pub(crate) fn relocate(&mut self, moved: Move) -> Option<ObjectId> {
        let done = self.relocate_all(vec![moved]);
        done.first().and_then(|(_, new, ..)| *new)
    }

    /// A player leaves the game. Every object the player owns leaves it, the abilities and
    /// the copies of spells the player has on the stack among them, and every effect of a
    /// spell or ability that gives the player control of an object ends. Whatever the
    /// player still controls then is exiled. An ability the player would control is not
    /// put on the stack.
    pub(crate) fn leaves(&mut self, player: PlayerId, chooser: &mut dyn Chooser) {
        let look = self.look();
        let gives = |effect: &&Floating| {
            let ctx = Ctx::of(effect.source, effect.controller);
            effect.modify.iter().any(|change| {
                matches!(change, Modification::Control(who) if look.player(&ctx, who) == Some(player))
            })
        };
        let ended: Vec<u64> = self
            .effects()
            .iter()
            .filter(gives)
            .map(|effect| effect.timestamp)
            .collect();
        self.end_effects(|effect| ended.contains(&effect.timestamp));
        // A designation the player has goes to the active player as they leave, or to the
        // next player in turn order when the active player is the one leaving (726.4,
        // 727.4).
        let heir = Some(self.active)
            .filter(|seat| *seat != player && !self.players[*seat].lost)
            .unwrap_or_else(|| self.next_player(self.active));
        let designations: Vec<String> = self
            .command
            .iter()
            .filter_map(|id| self.object(*id))
            .filter(|object| {
                object.owner == player && object.card.is_none() && object.room.is_none()
            })
            .map(|object| object.printed.name.clone())
            .filter(|name| (self.rules.designation)(name).is_some())
            .collect();
        if heir != player {
            for name in designations {
                self.designate(&name, heir);
            }
        }
        let owned = self.objects().filter(|object| object.owner == player);
        let out = owned.map(|object| Move {
            out: true,
            ..Move::to(object.id, object.zone)
        });
        let mut done = self.relocate_all(out.collect());
        let look = self.look();
        let held = |id: &ObjectId| look.of(*id).is_some_and(|chars| chars.controller == player);
        let kept = [self.battlefield.clone(), self.stack.clone()]
            .concat()
            .into_iter()
            .filter(held);
        let exiled = kept.map(|id| Move::to(id, Zone::Exile)).collect();
        done.extend(self.relocate_all(exiled));
        self.come_back(&done, chooser);
        self.waiting.retain(|trigger| trigger.controller != player);
        self.delayed.retain(|delayed| delayed.controller != player);
        // What was attacking the player is removed from combat.
        let gone = Some(Target::Player(player));
        let attacking = self.battlefield.iter().copied();
        let attacking = attacking.filter(|id| {
            self.object(*id)
                .is_some_and(|object| object.attacking == gone)
        });
        for id in attacking.collect::<Vec<_>>() {
            self.leave_combat(id);
        }
        // An attack the player owned is gone from the combat chain and from the queue.
        let battlefield = &self.battlefield;
        self.chain.retain(|id| battlefield.contains(id));
        self.queue.retain(|id| battlefield.contains(id));
    }

    /// Return the cards that were exiled until an object that has now left the battlefield
    /// left it.
    fn come_back(&mut self, done: &[Moved], chooser: &mut dyn Chooser) {
        for (old, _, from, _) in done {
            if *from == Some(Zone::Battlefield) {
                let mut cards = Vec::new();
                self.returning.retain(|returning| {
                    let ends = returning.source == *old;
                    if ends {
                        cards.extend(&returning.cards);
                    }
                    !ends
                });
                let back = cards.into_iter().filter(|card| self.exile.contains(card));
                let moves = back.map(|card| Move::to(card, Zone::Battlefield)).collect();
                self.perform_all(moves, chooser);
            }
        }
    }

    /// Let the abilities that watch for a move trigger.
    ///
    /// An ability that watches something leave the battlefield sees the game as it was
    /// just before, so an object sees itself leave and sees what `left` the battlefield
    /// beside it. Every other ability sees the game as it is after the move, and an object
    /// that has moved to a zone out of view is asked about its own move there.
    fn moved(
        &mut self,
        before: &Derived,
        after: &Derived,
        left: &[ObjectId],
        &(old, new, from, to): &Moved,
    ) {
        let leaving = from == Some(Zone::Battlefield);
        let (view, subject) = if leaving {
            (before, old)
        } else {
            (after, new.unwrap_or(old))
        };
        let mut holders: Vec<ObjectId> = view
            .objects
            .keys()
            .copied()
            .filter(|id| {
                let here = self
                    .object(*id)
                    .is_some_and(|object| object.zone == Zone::Battlefield);
                here || (leaving && left.contains(id))
            })
            .collect();
        let hidden = !matches!(to, Some(Zone::Battlefield | Zone::Stack) | None) && !leaving;
        holders.extend(new.filter(|_| hidden));
        let holder = view.objects.get(&subject).map(|chars| chars.controller);
        let about = About {
            object: Some(subject),
            player: holder.or_else(|| self.object(subject).map(|object| object.owner)),
            ..About::default()
        };
        let look = Look::over(self, &view.objects);
        let triggered = self.watching(
            &look,
            &holders,
            about,
            &|look, ctx, trigger| match trigger {
                Trigger::Moves {
                    what,
                    from: left,
                    to: reached,
                } => {
                    left.is_none_or(|zone| Some(zone) == from)
                        && reached.is_none_or(|zone| Some(zone) == to)
                        && look.picks(ctx, what, Target::Object(subject))
                }
                _ => false,
            },
        );
        self.trigger(triggered);
    }

    /// The abilities of the holders, and the delayed abilities, that an event triggers.
    fn watching(
        &self,
        look: &Look,
        holders: &[ObjectId],
        about: About,
        fits: &dyn Fn(&Look, &Ctx, &Trigger) -> bool,
    ) -> (Vec<Waiting>, Vec<usize>) {
        let mut triggered = Vec::new();
        for id in holders {
            let Some(chars) = look.of(*id) else {
                continue;
            };
            let (paid, x) = self.cast_with(*id);
            let ctx = Ctx {
                about,
                paid,
                x,
                ..Ctx::of(*id, chars.controller)
            };
            let zone = self.object(*id).map(|object| object.zone);
            for ability in chars.abilities.iter() {
                if let Ability::Triggered {
                    when,
                    condition,
                    zone: works,
                    ..
                } = &**ability
                    && works.is_none_or(|works| Some(works) == zone)
                    && fits(look, &ctx, when)
                    && condition
                        .as_ref()
                        .is_none_or(|condition| look.holds(&ctx, condition))
                {
                    triggered.push(Waiting {
                        source: *id,
                        controller: chars.controller,
                        ability: Arc::clone(ability),
                        about,
                        carried: None,
                    });
                }
            }
        }
        let mut fired = Vec::new();
        for (place, delayed) in self.delayed.iter().enumerate() {
            let ctx = Ctx {
                about,
                targets: &delayed.targets,
                x: delayed.x,
                ..Ctx::of(delayed.source, delayed.controller)
            };
            if let Ability::Triggered { when, .. } = &*delayed.ability
                && fits(look, &ctx, when)
            {
                triggered.push(Waiting {
                    source: delayed.source,
                    controller: delayed.controller,
                    ability: Arc::clone(&delayed.ability),
                    about: delayed.about,
                    carried: Some((delayed.targets.clone(), delayed.x)),
                });
                fired.push(place);
            }
        }
        (triggered, fired)
    }

    fn trigger(&mut self, (triggered, fired): (Vec<Waiting>, Vec<usize>)) {
        for place in fired.into_iter().rev() {
            self.delayed.remove(place);
        }
        self.waiting.extend(triggered);
    }

    /// Let the abilities on the battlefield, and the delayed abilities, that watch for
    /// something other than a move trigger: `fits` says whether an ability's trigger is
    /// the thing that happened.
    pub fn happened(&mut self, about: About, fits: &dyn Fn(&Look, &Ctx, &Trigger) -> bool) {
        let look = self.look();
        let triggered = self.watching(&look, &self.holders(), about, fits);
        self.trigger(triggered);
    }

    /// The objects whose triggered abilities may trigger: those on the battlefield, and
    /// those elsewhere with an ability that works from where they are.
    fn holders(&self) -> Vec<ObjectId> {
        if !self.any_elsewhere() {
            return self.battlefield.clone();
        }
        let look = self.look();
        let works = |id: &ObjectId| {
            let zone = self.object(*id).map(|object| object.zone);
            look.of(*id).is_some_and(|chars| {
                chars.abilities.iter().any(|ability| {
                    matches!(&**ability, Ability::Triggered { zone: Some(works), .. } if Some(*works) == zone)
                })
            })
        };
        let elsewhere = [Zone::Exile, Zone::Command, Zone::Graveyard]
            .into_iter()
            .flat_map(|zone| self.in_zone(zone))
            .filter(works);
        self.battlefield.iter().copied().chain(elsewhere).collect()
    }

    /// A spell is cast: its own abilities that watch for that trigger, told how many spells
    /// were cast before it this turn.
    pub(crate) fn cast_itself(&mut self, spell: ObjectId, about: About) {
        let this_turn = self.history.iter().filter(|happened| {
            happened.turn == self.turn && matches!(happened.what, crate::state::What::Cast(_))
        });
        let before = this_turn.count().saturating_sub(1);
        let about = About {
            amount: i32::try_from(before).unwrap_or(i32::MAX),
            ..about
        };
        let look = self.look();
        let fits = |_: &Look, _: &Ctx, trigger: &Trigger| matches!(trigger, Trigger::CastThis {});
        let triggered = self.watching(&look, &[spell], about, &fits);
        self.trigger(triggered);
    }

    /// The same, for something that happened to one object.
    pub fn about_object(&mut self, id: ObjectId, fits: &dyn Fn(&Look, &Ctx, &Trigger) -> bool) {
        let about = About {
            object: Some(id),
            player: self
                .derived()
                .objects
                .get(&id)
                .map(|chars| chars.controller),
            ..About::default()
        };
        self.happened(about, fits);
    }
}

/// What an event is about, for the effects that take its place.
fn about(event: &Event) -> About {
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
