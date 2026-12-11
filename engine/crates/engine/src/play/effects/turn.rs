//! Effects on the game as a whole: exchanges, ending the turn, epic's lasting restriction,
//! and the time of day.

use std::sync::Arc;

use crate::choice::Chooser;
use crate::eval::Ctx;
use crate::event::{Event, Move};
use crate::language::{
    Ability, Amount, Behaviour, Duration, Effect, Exchanged, Modification, Selector, StaticEffect,
    Trigger, Who, Zone,
};
use crate::state::{Floating, Game, Target};

/// The name under which an epic emblem remembers the spell it copies.
const EPIC: &str = "epic";

impl Game {
    /// Restart the game, the controller going first (728.1a), keeping out of it the cards
    /// this object exiled under the name given that are still in exile (728.5).
    pub(super) fn restart_game(&mut self, effect: &Effect, ctx: &Ctx) {
        let Effect::Restart { keep, enter } = effect else {
            return;
        };
        let look = self.look();
        let linked = keep.iter().map(|name| Selector::Linked(name.clone()));
        let exiled = linked.flat_map(|linked| look.select(ctx, &linked));
        let exiled = exiled.filter_map(Target::object);
        let kept = exiled.filter(|id| self.exile().contains(id));
        let kept = kept.filter_map(|id| self.object(id)?.card).collect();
        self.restart(ctx.controller, kept, enter.clone().unwrap_or_default());
    }

    /// Exchange what the two selectors pick out, all of it or none (701.12b).
    pub(super) fn exchange(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Exchange { one, other, of } = effect else {
            return;
        };
        let (Some(one), Some(other)) = (
            self.pick(ctx, one, chooser).first().copied(),
            self.pick(ctx, other, chooser).first().copied(),
        ) else {
            return;
        };
        match (of, one, other) {
            (Exchanged::Life, Target::Player(one), Target::Player(other)) => {
                let (mine, theirs) = (self.player(one).life, self.player(other).life);
                for (player, change) in [(one, theirs - mine), (other, mine - theirs)] {
                    let amount = change.unsigned_abs();
                    if change > 0 {
                        self.perform(Event::GainLife { player, amount }, chooser);
                    } else {
                        self.lose_life(player, amount);
                    }
                }
            }
            (Exchanged::Control, Target::Object(one), Target::Object(other)) => {
                let on_battlefield = |id| self.battlefield().contains(&id);
                let holder = |id| self.chars(id).map(|chars| chars.controller);
                let (Some(first), Some(second)) = (holder(one), holder(other)) else {
                    return;
                };
                if first == second || !on_battlefield(one) || !on_battlefield(other) {
                    return;
                }
                let timestamp = self.tick();
                for (affected, controller) in [(one, second), (other, first)] {
                    self.add_effect(Floating {
                        source: ctx.source,
                        controller,
                        timestamp,
                        affected: Target::Object(affected),
                        modify: vec![Modification::Control(Selector::You)],
                        duration: Duration::Forever,
                    });
                }
            }
            (Exchanged::Zones, Target::Object(one), Target::Object(other)) => {
                let zone = |id| self.object(id).map(|object| object.zone);
                let (Some(first), Some(second)) = (zone(one), zone(other)) else {
                    return;
                };
                if first == second {
                    return;
                }
                let moved = |id, to: Zone| Move {
                    controller: (to == Zone::BATTLEFIELD).then_some(ctx.controller),
                    ..Move::to(id, to)
                };
                self.perform_all(vec![moved(one, second), moved(other, first)], chooser);
            }
            _ => {}
        }
    }

    /// End the turn (725.2): exile every object on the stack, the ending spell among them,
    /// take every creature out of combat, and skip to the cleanup step. State-based actions
    /// are checked, and what has triggered waits for the cleanup step.
    pub(super) fn end_turn(&mut self, chooser: &mut dyn Chooser) {
        for id in self.stack().to_vec() {
            let card = self.object(id).is_some_and(|object| object.card.is_some());
            if card {
                self.relocate(Move::to(id, Zone::EXILE));
            } else {
                self.lift(id);
            }
        }
        for id in self.battlefield().to_vec() {
            self.leave_combat(id);
        }
        self.extra_mut().end_turn();
        self.ending = true;
        while (self.rules.state_based_actions)(self, chooser) {}
    }

    /// Bar the controller from casting spells for the rest of the game, and copy this spell
    /// at the beginning of each of their upkeeps, by an emblem that remembers it. A copy of
    /// the spell does neither (702.50a).
    pub(super) fn epic(&mut self, ctx: &Ctx) {
        let copy = self
            .object(ctx.source)
            .and_then(|object| object.spell.as_ref());
        if copy.is_none_or(|spell| spell.copy) {
            return;
        }
        let barred = Ability::Static {
            zone: Zone::COMMAND,
            characteristic_defining: false,
            condition: None,
            effect: StaticEffect::NoSpells {
                who: Some(Who::You),
            },
        };
        let upkeep = Ability::Triggered {
            when: Trigger::Begins {
                step: "upkeep".to_owned(),
                whose: Some(Who::You),
            },
            zone: Some(Zone::COMMAND),
            condition: None,
            event_condition: None,
            targets: Vec::new(),
            effects: vec![Effect::CopySpell {
                what: Selector::Linked(EPIC.to_owned()),
                count: Amount::Fixed(1),
            }],
        };
        let name = self.name(ctx.source).unwrap_or_default();
        let values = Behaviour {
            name: format!("Epic of {name}"),
            abilities: vec![Arc::new(barred), Arc::new(upkeep)],
            ..Behaviour::default()
        };
        let emblem = self.add_emblem(ctx.controller, Arc::new(values));
        if let Some(object) = self.object_mut(emblem) {
            object.linked.insert(EPIC.to_owned(), vec![ctx.source]);
        }
    }
}
