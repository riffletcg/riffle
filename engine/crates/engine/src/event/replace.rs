//! Replacement and prevention effects: which fit an event, who orders them, and what each
//! makes of it.

use std::borrow::Cow;
use std::sync::Arc;

use super::{By, Event, Fits, about};
use crate::choice::{Asked, Choice, Chooser};
use crate::derive::{Chars, excepted, face};
use crate::eval::{Ctx, Look};
use crate::language::{Ability, Instead, Replaced, StaticEffect, Zone};
use crate::mana::COLOURS;
use crate::state::{Game, ObjectId, PlayerId, Shielded, Target};
use crate::word::Word;

/// The kinds of replacement effect, in the order Flesh and Blood applies them (6.5.3 to
/// 6.5.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// A spell's or ability's own replacement of its own effects (6.4.7), or one that says
    /// how an object enters (6.4.8).
    Own,
    /// Any other that changes the event (6.4.9).
    Standard,
    /// One that prevents damage (6.4.10).
    Prevention,
}

impl Fits {
    fn kind(&self) -> Kind {
        match (&self.by, &self.instead) {
            (By::Own(_), _)
            | (
                _,
                Instead::Counters { .. }
                | Instead::CopyOf { .. }
                | Instead::ChooseColour
                | Instead::Tapped
                | Instead::Transformed,
            ) => Kind::Own,
            (_, Instead::Prevent(_)) => Kind::Prevention,
            _ => Kind::Standard,
        }
    }
}

impl Game {
    /// Of the replacement effects that fit an event, where they apply a kind at a time,
    /// those the next is chosen from, and the player who chooses it (6.5.2): the effects of
    /// the first kind left, and of those the ones of the first player in turn order from
    /// the player the active player selects. That player is selected the first time two
    /// players' effects are of one kind, and stays selected for the event.
    pub(super) fn by_kind(
        &mut self,
        mut fits: Vec<Fits>,
        first: &mut Option<PlayerId>,
        chooser: &mut dyn Chooser,
    ) -> (Vec<Fits>, PlayerId) {
        let kind = fits.iter().map(Fits::kind).min();
        fits.retain(|fit| Some(fit.kind()) == kind);
        let count = self.players().len();
        let after = |from: PlayerId, player: &PlayerId| (player + count - from) % count;
        let mut players: Vec<PlayerId> = fits.iter().map(|fit| fit.controller).collect();
        players.sort_by_key(|player| after(self.active, player));
        players.dedup();
        if players.len() > 1 && first.is_none() {
            let options = players
                .iter()
                .map(|player| Choice::Target(Target::Player(*player)))
                .collect();
            if let Some(Choice::Target(Target::Player(chosen))) =
                self.ask(chooser, self.active, Asked::Replacement, options)
            {
                *first = Some(chosen);
            }
        }
        let from = first.unwrap_or(self.active);
        let player = players
            .into_iter()
            .min_by_key(|player| after(from, player))
            .unwrap_or(from);
        fits.retain(|fit| fit.controller == player);
        (fits, player)
    }

    /// The player an event happens to, who orders the replacement effects on it.
    pub(super) fn affected(&self, event: &Event) -> PlayerId {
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
    pub(super) fn replacements(&self, event: &Event, applied: &[By]) -> Vec<Fits> {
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
            Event::Move(moved) if !self.battlefield().contains(&moved.object) => Some(moved),
            _ => None,
        };
        // A card in its owner's graveyard may replace that player's draw, as dredge does.
        let drawing = match event {
            Event::Draw { player } if self.any_elsewhere() => self.zone(Zone::GRAVEYARD, *player),
            _ => &[],
        };
        let holders = self
            .battlefield()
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

    pub(super) fn replaces(
        &self,
        look: &Look,
        ctx: &Ctx,
        watched: &Replaced,
        event: &Event,
    ) -> bool {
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
                counter.is_none_or(|named| named == *kind) && look.picks(ctx, on, *put)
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
    pub(super) fn rewrite(
        &mut self,
        event: &mut Event,
        fit: &Fits,
        chooser: &mut dyn Chooser,
    ) -> bool {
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
                *moved.counters.entry(*kind).or_default() += count;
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
            (Instead::ChooseColour, Event::Move(moved)) => {
                let player = moved.controller.unwrap_or(fit.controller);
                let colours = self.rules.resources.colours().map(Choice::Mana).collect();
                if let Some(Choice::Mana(colour)) =
                    self.ask(chooser, player, Asked::Colour, colours)
                {
                    moved.colour = COLOURS.get(colour).map(|name| Word::new(name));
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
}
