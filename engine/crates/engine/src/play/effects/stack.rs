//! Effects on the stack: casting a card as an effect resolves, cascade, countering, and
//! copying a spell.

use super::super::WITHOUT_PAYING;
use super::super::cast::spell_steps;
use crate::choice::{Asked, Choice, Chooser};
use crate::eval::Ctx;
use crate::event::Move;
use crate::language::{Effect, TargetSpec, Zone};
use crate::state::{Asks, Game, ObjectId, Spell};

impl Game {
    /// Cast each card chosen, wherever it has gone since: one way named, or without paying
    /// its mana cost.
    pub(super) fn cast_chosen(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let (way, back, what) = match effect {
            Effect::Cast { way, what } => (way.as_str(), false, what),
            Effect::CastFree { back, what } => (WITHOUT_PAYING, *back, what),
            _ => return,
        };
        // A card that has moved, as one an ability exiled before casting it, is found where
        // it went.
        let found = self.chosen(ctx, what, chooser).into_iter();
        let found: Vec<ObjectId> = found.filter_map(|card| self.follow(card)).collect();
        for card in found {
            if let Some(cast) = self.cast_way(ctx.controller, card, way, back) {
                // A spell that turns out not to be castable after all stays where it is, and
                // the effect goes on: being unable to cast it is no error (608.2c).
                self.act(ctx.controller, &cast, chooser).ok();
            }
        }
    }

    /// Cascade (702.85): exile cards from the top of the library until a nonland card that
    /// costs less is exiled, which the player may cast without paying its mana cost or,
    /// where said, put into their hand; the rest go to the bottom in a random order.
    pub(super) fn cascade(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Cascade { most, or_hand } = effect else {
            return;
        };
        let player = ctx.controller;
        // Below a mana value of 0, nothing fits and the whole library is exiled.
        let fits = match most {
            Some(most) => Some(self.number(ctx, most)),
            None => self.look().mana_value(ctx.source).checked_sub(1),
        };
        let mut exiled = Vec::new();
        let mut hit = None;
        while hit.is_none()
            && let Some(card) = self.top(player, 1).pop()
            && let Some(gone) = self.move_to(card, Zone::EXILE, chooser)
        {
            exiled.push(gone);
            let look = self.look();
            let nonland = look.of(gone).is_some_and(|chars| !chars.is(word!("land")));
            if nonland && fits.is_some_and(|most| look.mana_value(gone) <= most) {
                hit = Some(gone);
            }
        }
        if let Some(card) = hit {
            let options = vec![Choice::Yes, Choice::No];
            let cast = match self.cast_way(player, card, WITHOUT_PAYING, false) {
                Some(cast) => {
                    self.ask(chooser, player, Asked::May, options) == Some(Choice::Yes)
                        && self.act(player, &cast, chooser).is_ok()
                }
                None => false,
            };
            if !cast && *or_hand {
                self.move_to(card, Zone::HAND, chooser);
            }
        }
        let still = self.zone(Zone::EXILE, player);
        let mut rest: Vec<ObjectId> = exiled.into_iter().filter(|id| still.contains(id)).collect();
        self.stream.shuffle(&mut rest);
        let under = |card| Move {
            bottom: true,
            ..Move::to(card, Zone::LIBRARY)
        };
        self.perform_all(rest.into_iter().map(under).collect(), chooser);
    }

    /// Counter each spell or ability chosen that can be countered, unless its controller
    /// pays the cost named: a countered card goes to its owner's graveyard, and anything
    /// else leaves the stack.
    pub(super) fn counter(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Counter { what, unless } = effect else {
            return;
        };
        for id in self.chosen(ctx, what, chooser) {
            let counterable = (self.rules.allows)(self, Asks::Counter(id));
            if let Some(object) = self
                .object(id)
                .filter(|object| object.zone == Zone::STACK && counterable)
            {
                let (payer, card) = (object.controller, object.card.is_some());
                let saved = unless
                    .as_ref()
                    .is_some_and(|cost| self.offer(payer, id, cost, "unless", chooser));
                if !saved && card {
                    self.move_to(id, Zone::GRAVEYARD, chooser);
                } else if !saved {
                    self.lift(id);
                }
            }
        }
    }

    /// Copy each spell chosen as many times as said. A spell that has left the stack is
    /// copied as it last was there (707.10). The copy's controller may choose new targets;
    /// a slot keeps the original's target unless another is chosen for it.
    pub(super) fn copy_spell(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::CopySpell { what, count } = effect else {
            return;
        };
        let count = self.number(ctx, count) as usize;
        let copied = self.chosen(ctx, what, chooser);
        let each = copied
            .into_iter()
            .flat_map(|id| std::iter::repeat_n(id, count));
        for id in each {
            if let Some((original, values, chars)) = self.copiable_spell(id) {
                let copy = Spell {
                    copy: true,
                    ..original.clone()
                };
                let copy = self.add_to_stack(ctx.controller, copy, Some(values));
                let steps = spell_steps(&chars, &original.modes).into_iter();
                let wanted: Vec<TargetSpec> =
                    steps.flat_map(|(specs, _)| specs.iter().cloned()).collect();
                let asked = Asked::Cost("new targets".to_owned());
                let options = vec![Choice::No, Choice::Yes];
                if !wanted.is_empty()
                    && self.ask(chooser, ctx.controller, asked, options) == Some(Choice::Yes)
                {
                    let ctx = Ctx::of(copy, ctx.controller);
                    if self.choose_targets(copy, &ctx, &wanted, chooser).is_err()
                        && let Some(spell) = self.spell_mut(copy)
                    {
                        spell.targets = original.targets.clone();
                    }
                }
            }
        }
    }
}
