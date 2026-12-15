//! Effects on permanents: continuous effects, tapping and untapping, attaching, turning a
//! card over to its other face, goading, phasing, blocking requirements, marks, and
//! haunting.

use crate::choice::Chooser;
use crate::eval::Ctx;
use crate::language::{Amount, BackKind, Effect, Modification, Trigger, Zone};
use crate::state::{Asks, Floating, Game, ObjectId, Target};

impl Game {
    /// Make a continuous effect for each object chosen, the amounts it changes worked out
    /// once for each object, as the effect begins.
    pub(super) fn continuous(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Continuous {
            affects,
            modify,
            duration,
        } = effect
        else {
            return;
        };
        let timestamp = self.tick();
        for affected in self.pick(ctx, affects, chooser) {
            let look = self.look();
            let each = ctx.with(affected);
            let fixed = |amount: &Amount| Amount::Fixed(look.amount(&each, amount));
            let modify = modify.iter().map(|change| match change {
                Modification::SetPowerToughness(power, toughness) => {
                    Modification::SetPowerToughness(fixed(power), fixed(toughness))
                }
                Modification::AddPowerToughness(power, toughness) => {
                    Modification::AddPowerToughness(fixed(power), fixed(toughness))
                }
                other => other.clone(),
            });
            let effect = Floating {
                source: ctx.source,
                controller: ctx.controller,
                affected,
                modify: modify.collect(),
                duration: *duration,
                timestamp,
            };
            self.add_effect(effect);
        }
    }

    pub(super) fn tap_chosen(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let (Effect::Tap { what } | Effect::Untap { what }) = effect else {
            return;
        };
        for id in self.chosen(ctx, what, chooser) {
            if matches!(effect, Effect::Tap { .. }) {
                self.tap(id);
            } else {
                self.set_tapped(id, false);
            }
        }
    }

    pub(super) fn attach_chosen(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Attach { what, to } = effect else {
            return;
        };
        let host = self.chosen(ctx, to, chooser).first().copied();
        for id in self.chosen(ctx, what, chooser) {
            if let Some(to) = host {
                self.attach(id, Target::Object(to));
            }
        }
    }

    /// Transform a double-faced permanent to its other face, or flip a flip card's
    /// permanent, once and for good.
    pub(super) fn turn_over(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let (Effect::Transform { what } | Effect::FlipCard { what }) = effect else {
            return;
        };
        let transforms = matches!(effect, Effect::Transform { .. });
        for id in self.chosen(ctx, what, chooser) {
            let allowed = !transforms || (self.rules.allows)(self, Asks::Transform(id));
            let kind = if transforms {
                BackKind::Transforms
            } else {
                BackKind::Flips
            };
            if allowed
                && let Some(object) = self.object_mut(id)
                && object.copiable.back.is_some()
                && object.copiable.back_kind == kind
            {
                object.transformed = !transforms || !object.transformed;
            }
        }
    }

    /// Goad each creature chosen: it attacks each combat if able, and attacks a player
    /// other than the one who goaded it if able.
    pub(super) fn goad(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Goad { what } = effect else {
            return;
        };
        for id in self.chosen(ctx, what, chooser) {
            let goading = self.object(id).is_some_and(|object| {
                object.zone == Zone::BATTLEFIELD && !object.goaded.contains(&ctx.controller)
            });
            if goading && let Some(object) = self.object_mut(id) {
                object.goaded.push(ctx.controller);
            }
        }
    }

    pub(super) fn phase_out_chosen(
        &mut self,
        effect: &Effect,
        ctx: &Ctx,
        chooser: &mut dyn Chooser,
    ) {
        let Effect::PhaseOut { what } = effect else {
            return;
        };
        for id in self.chosen(ctx, what, chooser) {
            self.phase_out(id);
        }
    }

    /// Have each creature chosen block the attacker named this combat if able.
    pub(super) fn must_block(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::MustBlock { what, blocks } = effect else {
            return;
        };
        let attackers = self.chosen(ctx, blocks, chooser);
        for id in self.chosen(ctx, what, chooser) {
            if let Some(object) = self.object_mut(id) {
                object
                    .rare_mut()
                    .must_block
                    .extend(attackers.iter().copied());
            }
        }
    }

    /// Give each permanent chosen a mark, or take it away. What watches a permanent being
    /// given the mark triggers.
    pub(super) fn mark(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Mark { what, mark, remove } = effect else {
            return;
        };
        // A card the same ability has just put onto the battlefield is marked as the
        // permanent it became, as unearth marks the creature it returns (702.84a).
        let permanent = |id| {
            let now = self.follow(id)?;
            let stayed = now == id || self.object(now)?.zone == Zone::BATTLEFIELD;
            stayed.then_some(now)
        };
        let found = self.chosen(ctx, what, chooser).into_iter();
        let found: Vec<ObjectId> = found.filter_map(permanent).collect();
        for id in found {
            let has = self
                .object(id)
                .is_some_and(|object| object.rare().marks.contains(mark));
            if has == *remove
                && let Some(object) = self.object_mut(id)
                && object.zone == Zone::BATTLEFIELD
            {
                if *remove {
                    object.rare_mut().marks.retain(|held| held != mark);
                } else {
                    object.rare_mut().marks.push(mark.clone());
                    self.give_mark(id, mark);
                }
            }
        }
    }

    /// The abilities that watch a permanent given a mark trigger.
    pub(crate) fn give_mark(&mut self, id: ObjectId, mark: &str) {
        self.about_object(id, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Marked { what, mark: wanted }
                if wanted == mark && look.picks(ctx, what, Target::Object(id)))
        });
    }

    /// Exile the card the object the ability is on became, from a graveyard, haunting the
    /// creature chosen.
    pub(super) fn haunt(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Haunt { creature } = effect else {
            return;
        };
        let card = self.follow(ctx.source).filter(|card| {
            self.object(*card)
                .is_some_and(|object| object.zone == Zone::GRAVEYARD)
        });
        let haunted = self.chosen(ctx, creature, chooser).first().copied();
        if let (Some(card), Some(haunted)) = (card, haunted)
            && let Some(exiled) = self.move_to(card, Zone::EXILE, chooser)
            && let Some(object) = self.object_mut(exiled)
        {
            object.rare_mut().haunting = Some(haunted);
        }
    }
}
