//! Effects on life, damage, and mana: dealing damage and fighting, gaining and losing life,
//! adding mana, preventing damage, regenerating, and losing the game.

use crate::choice::{Asked, Choice, Chooser};
use crate::eval::Ctx;
use crate::event::Event;
use crate::language::{Effect, Instead};
use crate::mana::{Made, Mana};
use crate::state::{Game, ObjectId, Shielded, Target};

impl Game {
    /// Deal damage to what is chosen, from the object named or else the object the ability
    /// is on.
    pub(super) fn damage(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Damage {
            amount,
            to,
            source,
            arcane,
        } = effect
        else {
            return;
        };
        let amount = self.number(ctx, amount);
        let named = source
            .as_ref()
            .map(|source| self.chosen(ctx, source, chooser));
        let source = named.and_then(|found| found.first().copied());
        for dealt_to in self.pick(ctx, to, chooser) {
            let event = Event::Damage {
                source: source.unwrap_or(ctx.source),
                to: dealt_to,
                amount,
                combat: false,
                arcane: *arcane,
            };
            self.perform(event, chooser);
        }
    }

    /// Two creatures fight: each deals damage equal to its power to the other. One that has
    /// left the battlefield, or is no longer a creature, fights no one, and neither deals
    /// damage.
    pub(super) fn fight(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Fight { one, other } = effect else {
            return;
        };
        let fighting = |game: &Game, id: &&ObjectId| {
            game.battlefield().contains(id)
                && game
                    .chars(**id)
                    .is_some_and(|chars| chars.is(word!("creature")))
        };
        let (one, other) = (
            self.chosen(ctx, one, chooser),
            self.chosen(ctx, other, chooser),
        );
        let (Some(one), Some(other)) = (
            one.first().filter(|id| fighting(self, id)),
            other.first().filter(|id| fighting(self, id)),
        ) else {
            return;
        };
        let power = |game: &Game, id: &ObjectId| {
            let power = game.chars(*id).and_then(|chars| chars.power);
            u32::try_from(power.unwrap_or(0)).unwrap_or(0)
        };
        for (source, to) in [(one, other), (other, one)] {
            let event = Event::Damage {
                source: *source,
                to: Target::Object(*to),
                amount: power(self, source),
                combat: false,
                arcane: false,
            };
            self.perform(event, chooser);
        }
    }

    pub(super) fn gain_life(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::GainLife { who, amount } = effect else {
            return;
        };
        let amount = self.number(ctx, amount);
        for player in self.players_of(ctx, who) {
            self.perform(Event::GainLife { player, amount }, chooser);
        }
    }

    pub(super) fn lose_life_each(&mut self, effect: &Effect, ctx: &Ctx) {
        let Effect::LoseLife { who, amount } = effect else {
            return;
        };
        let amount = self.number(ctx, amount);
        for player in self.players_of(ctx, who) {
            self.lose_life(player, amount);
        }
    }

    /// Add mana to the controller's pool as many times as said, a snow source's mana as
    /// snow mana. Mana of a colour the player chooses is chosen each time.
    pub(super) fn add_mana(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::AddMana { mana, times } = effect else {
            return;
        };
        let snow = self
            .look()
            .of(ctx.source)
            .is_some_and(|chars| chars.is_super(word!("snow")));
        for _ in 0..self.number(ctx, times) {
            let made = match **mana {
                Made::Kinds(made) => made,
                Made::AnyColour => {
                    let colours = self.rules.resources.colours().map(Choice::Mana).collect();
                    match self.ask(chooser, ctx.controller, Asked::Colour, colours) {
                        Some(Choice::Mana(colour)) => Mana::one(colour),
                        _ => Mana::default(),
                    }
                }
            };
            self.pool_mut(ctx.controller).add(&made, snow);
        }
    }

    /// Prevent the next damage, or this much of it, to what is chosen this turn.
    pub(super) fn prevent(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Prevent { to, amount } = effect else {
            return;
        };
        let with = match amount {
            Some(amount) => Instead::Prevent(self.number(ctx, amount)),
            None => Instead::Nothing,
        };
        for target in self.pick(ctx, to, chooser) {
            self.shield(ctx, Shielded::Damage(target), with.clone());
        }
    }

    pub(super) fn regenerate(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Regenerate { what } = effect else {
            return;
        };
        for id in self.chosen(ctx, what, chooser) {
            self.shield(ctx, Shielded::Destroy(id), Instead::Regenerate);
        }
    }

    pub(super) fn lose_each(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Lose { who } = effect else {
            return;
        };
        let losing = self.players_of(ctx, who);
        self.lose(&losing, chooser);
    }
}
