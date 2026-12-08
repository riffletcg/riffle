//! Priority, the stack, and the moments the game's rules mark: steps, attacks, and blocks.

use std::sync::Arc;

use super::cast::spell_steps;
use super::{ACTION_LIMIT, GONE, RESOLUTION_LIMIT};
use crate::choice::{Asked, Choice, Chooser};
use crate::eval::Ctx;
use crate::event::{Event, Move};
use crate::language::{Ability, BackKind, Effect, TargetSpec, Trigger, Zone};
use crate::state::{
    About, Asks, Game, ObjectId, Permit, PlayerId, Priority, Spell, Target, Waiting, What,
};

impl Game {
    /// Give each player priority in turn until all pass in a row with nothing on the
    /// stack; when all pass with something on it, its top object resolves. Priority that
    /// would go to a player who has left the game goes to the next player in turn order.
    pub fn run_priority(&mut self, chooser: &mut dyn Chooser) {
        let start = Priority {
            holder: self.active,
            passed: 0,
        };
        self.priority_from(start, chooser);
    }

    /// Go on with the players' priority in a step from where it is.
    pub fn priority_from(&mut self, at: Priority, chooser: &mut dyn Chooser) {
        let Priority {
            mut holder,
            mut passed,
        } = at;
        loop {
            self.settle(chooser);
            if self.over() {
                return;
            }
            if self.player(holder).lost {
                holder = self.next_player(holder);
            }
            let options = if self.acted < ACTION_LIMIT {
                self.actions(holder)
            } else {
                vec![Choice::Pass]
            };
            self.priority = Priority { holder, passed };
            let action = self.ask(chooser, holder, Asked::Priority, options);
            let acted = match action {
                Some(Choice::Pass) | None => false,
                Some(action) => self.act(holder, &action, chooser).is_ok(),
            };
            if acted {
                (passed, self.resolved) = (0, 0);
                self.acted += 1;
                continue;
            }
            passed += 1;
            if passed < self.players_left() {
                holder = self.next_player(holder);
            } else if self.stack().is_empty() {
                return;
            } else {
                let goes_on = (self.rules.resolve)(self, chooser);
                self.resolved += 1;
                if self.resolved > RESOLUTION_LIMIT {
                    self.draw_game();
                    return;
                }
                // Once an effect has ended the turn no player gets priority until its cleanup
                // step (725.2).
                if !goes_on || self.ending {
                    return;
                }
                passed = 0;
                holder = self.active;
            }
        }
    }

    /// Bring the game to where a player may get priority: note who controls what, perform
    /// state-based actions until none is left, and put triggered abilities on the stack,
    /// again and again until there is nothing more to do. The active player's abilities
    /// go on the stack first, then each other player's in turn order, each player choosing
    /// the order of their own.
    pub fn settle(&mut self, chooser: &mut dyn Chooser) {
        let mut rounds = 0;
        loop {
            self.note_control();
            while (self.rules.state_based_actions)(self, chooser) {
                self.note_control();
                rounds += 1;
                if rounds > RESOLUTION_LIMIT {
                    self.draw_game();
                    return;
                }
            }
            if self.waiting.is_empty() || self.over() {
                return;
            }
            let waiting = std::mem::take(&mut self.waiting);
            for player in self.players_in_order() {
                let own = waiting
                    .iter()
                    .filter(|trigger| trigger.controller == player);
                let mut own: Vec<&Waiting> = own.collect();
                while !own.is_empty() {
                    let sources = own.iter().map(|trigger| Choice::Object(trigger.source));
                    let chosen = self.ask(chooser, player, Asked::Order, sources.collect());
                    let named = |trigger: &&Waiting| Some(Choice::Object(trigger.source)) == chosen;
                    let trigger = own.remove(own.iter().position(named).unwrap_or(0));
                    self.put_trigger(trigger, chooser);
                }
            }
        }
    }

    pub(super) fn put_trigger(&mut self, trigger: &Waiting, chooser: &mut dyn Chooser) {
        let Ability::Triggered { targets, .. } = &*trigger.ability else {
            return;
        };
        let (paid, x) = self.cast_with(trigger.source);
        let paid = paid.to_vec();
        let (carried, x) = match &trigger.carried {
            Some((targets, x)) => (Some(targets.clone()), *x),
            None => (None, x),
        };
        let on_stack = Spell {
            ability: Some((trigger.source, Arc::clone(&trigger.ability))),
            about: trigger.about,
            x,
            carried: carried.is_some(),
            targets: carried.clone().unwrap_or_default(),
            paid: paid.clone(),
            ..Spell::default()
        };
        let id = self.add_to_stack(trigger.controller, on_stack, None);
        let ctx = Ctx {
            about: trigger.about,
            paid: &paid,
            x,
            ..Ctx::of(trigger.source, trigger.controller)
        };
        // An ability with no legal target for a slot is removed from the stack.
        if carried.is_none() && self.choose_targets(id, &ctx, targets, chooser).is_err() {
            self.lift(id);
        } else {
            self.targeted(id, trigger.controller);
        }
    }

    /// Record a change of controller, which is when a creature's wait to attack begins and
    /// when it leaves combat.
    pub(super) fn note_control(&mut self) {
        let changed: Vec<(ObjectId, PlayerId)> = self
            .battlefield()
            .iter()
            .filter_map(|id| {
                let now = self.derived().objects.get(id)?.controller;
                (self.object(*id)?.held_by != now).then_some((*id, now))
            })
            .collect();
        for (id, now) in changed {
            let moment = self.tick();
            if let Some(object) = self.object_mut(id) {
                (object.held_by, object.control_since) = (now, moment);
                object.changed_hands = true;
            }
            self.leave_combat(id);
        }
    }

    /// Resolve the top object of the stack.
    pub fn resolve_top(&mut self, chooser: &mut dyn Chooser) {
        let Some(id) = self.stack().last().copied() else {
            return;
        };
        let (Some(object), Some(chars)) = (self.object(id), self.chars(id)) else {
            return;
        };
        let spell = object.spell.clone().unwrap_or_default();
        let controller = chars.controller;
        // Each part is its targets and its effects; a part's effects count its own targets.
        let mut parts: Vec<(Vec<TargetSpec>, Vec<Effect>)> = Vec::new();
        let mut condition = None;
        let source = match &spell.ability {
            Some((source, ability)) => {
                match &**ability {
                    Ability::Activated {
                        targets, effects, ..
                    } => parts.push((targets.clone(), effects.clone())),
                    Ability::Triggered {
                        targets,
                        effects,
                        condition: holds,
                        ..
                    } => {
                        parts.push((targets.clone(), effects.clone()));
                        condition = holds.clone();
                    }
                    _ => {}
                }
                *source
            }
            None => {
                // A spell gets the effects of the cards spliced onto it after its own.
                let spliced = spell.spliced.iter();
                let steps = spell_steps(&chars, &spell.modes)
                    .into_iter()
                    .chain(spliced.flat_map(|values| spell_steps(values.chars(), &[])));
                parts = steps
                    .map(|(specs, effects)| (specs.to_vec(), effects.to_vec()))
                    .collect();
                id
            }
        };
        // A target that is no longer legal is left out; a spell or ability whose every
        // target has become illegal does nothing. Targets carried from the ability that
        // made a delayed one are kept as they are.
        let look_ctx = Ctx {
            about: spell.about,
            paid: &spell.paid,
            x: spell.x,
            given: &spell.given,
            ..Ctx::of(source, controller)
        };
        let specs = parts.iter().flat_map(|(specs, _)| specs);
        let still: Vec<bool> = specs
            .zip(&spell.targets)
            .map(|(spec, target)| self.legal_targets(&look_ctx, spec).contains(target))
            .collect();
        let chosen = spell
            .targets
            .iter()
            .filter(|target| **target != GONE)
            .count();
        let fizzled = !spell.carried && chosen > 0 && still.iter().all(|legal| !legal);
        let kept: Vec<Target> = if spell.carried {
            spell.targets.clone()
        } else {
            let judged = spell.targets.iter().zip(&still);
            judged
                .map(|(target, legal)| if *legal { *target } else { GONE })
                .collect()
        };
        let holds = condition.as_ref().is_none_or(|condition| {
            let ctx = Ctx {
                targets: &kept,
                ..look_ctx
            };
            self.look().holds(&ctx, condition)
        });
        let run = |game: &mut Game, chooser: &mut dyn Chooser| {
            let mut from = 0;
            for (specs, effects) in &parts {
                let count = if spell.carried {
                    kept.len()
                } else {
                    specs.len()
                };
                let ctx = Ctx {
                    targets: kept.get(from..from + count).unwrap_or(&[]),
                    ..look_ctx
                };
                game.run(effects, &ctx, chooser);
                from += count;
            }
        };
        self.note(controller, What::Resolved(chars.name.to_string()));
        if spell.ability.is_some() {
            self.lift(id);
            if holds && !fizzled {
                run(self, chooser);
            }
        } else if (self.rules.permanent)(&chars) && !fizzled && !spell.copy {
            let enchants = chars
                .abilities
                .iter()
                .any(|ability| matches!(&**ability, Ability::Enchant { .. }));
            let attach = kept.first().copied();
            let entering = Move {
                controller: Some(controller),
                attach: attach.filter(|_| enchants),
                veil: self.object(id).and_then(|object| object.veil),
                ..Move::to(id, Zone::BATTLEFIELD)
            };
            self.perform(Event::Move(entering), chooser);
        } else {
            let adventure = self.object(id).is_some_and(|object| {
                object.transformed && object.copiable.back_kind == BackKind::Adventure
            });
            self.set_resolving(Some(id));
            if !fizzled {
                run(self, chooser);
            }
            if self.stack().contains(&id) {
                if spell.copy {
                    self.lift(id);
                } else if adventure && !fizzled {
                    // An Adventure that resolves is exiled, and its owner may later cast the
                    // card from exile as what it is elsewhere.
                    let exiled = self.move_to(id, Zone::EXILE, chooser);
                    let turn = self.turn;
                    if let Some(object) = exiled.and_then(|exiled| self.object_mut(exiled)) {
                        object.permit = Some(Permit { way: None, turn });
                    }
                } else {
                    self.move_to(id, Zone::GRAVEYARD, chooser);
                }
            }
            self.set_resolving(None);
        }
    }

    /// A step or phase begins, unless an effect skips it: abilities that watch for it
    /// trigger. Returns whether it began.
    pub fn begin(&mut self, step: &'static str, chooser: &mut dyn Chooser) -> bool {
        (self.step, self.acted, self.resolved) = (step, 0, 0);
        // An ended turn goes on from its cleanup step (725.2).
        self.ending &= step != "cleanup";
        if !self.happens(Event::Begin { step }, chooser) {
            return false;
        }
        let active = self.active;
        let about = About {
            player: Some(active),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| match trigger {
            Trigger::Begins { step: named, whose } => {
                named == step && look.whose(ctx, *whose, active)
            }
            _ => false,
        });
        true
    }

    /// A creature attacks: abilities that watch for it trigger.
    pub fn attacks(&mut self, attacker: ObjectId) {
        self.about_object(attacker, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Attacks { what } if look.picks(ctx, what, Target::Object(attacker)))
        });
    }

    /// A creature blocks an attacker, and the attacker becomes blocked if it was not:
    /// abilities that watch for either trigger.
    pub fn blocks(&mut self, blocker: ObjectId, attacker: ObjectId, first: bool) {
        let about = About {
            object: Some(blocker),
            source: Some(attacker),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Blocks { what } if look.picks(ctx, what, Target::Object(blocker)))
        });
        if first {
            let about = About {
                object: Some(attacker),
                source: Some(blocker),
                ..About::default()
            };
            self.happened(about, &|look, ctx, trigger| {
                matches!(trigger, Trigger::Blocked { what } if look.picks(ctx, what, Target::Object(attacker)))
            });
        }
    }

    /// An attacker has not been blocked as blockers are declared: the abilities that watch
    /// for it trigger.
    pub fn unblocked(&mut self, attacker: ObjectId) {
        self.about_object(attacker, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Unblocked { what } if look.picks(ctx, what, Target::Object(attacker)))
        });
    }

    /// A player draws a card, or is marked as having tried to draw from an empty library.
    pub fn draw(&mut self, player: PlayerId, chooser: &mut dyn Chooser) {
        self.perform(Event::Draw { player }, chooser);
    }

    /// Destroy permanents at the same moment: each that can be destroyed, and that nothing
    /// regenerates or otherwise saves, goes to its owner's graveyard.
    pub fn destroy_all(
        &mut self,
        permanents: &[ObjectId],
        no_regeneration: bool,
        chooser: &mut dyn Chooser,
    ) {
        let moves = self.destroyed(permanents, no_regeneration, chooser);
        self.perform_all(moves, chooser);
    }

    /// The moves that destroying permanents comes to, once what cannot be destroyed and
    /// what is regenerated or otherwise saved has been left out.
    pub fn destroyed(
        &mut self,
        permanents: &[ObjectId],
        no_regeneration: bool,
        chooser: &mut dyn Chooser,
    ) -> Vec<Move> {
        let mut moves = Vec::new();
        for object in permanents {
            let event = Event::Destroy {
                object: *object,
                no_regeneration,
            };
            if self.battlefield().contains(object)
                && (self.rules.allows)(self, Asks::Destroy(*object))
                && self.happens(event, chooser)
            {
                moves.push(Move::to(*object, Zone::GRAVEYARD));
            }
        }
        moves
    }

    /// Players lose the game at the same moment. When they are every player still in it,
    /// the game is a draw instead. In a game that goes on without them, they leave it.
    pub fn lose(&mut self, losing: &[PlayerId], chooser: &mut dyn Chooser) {
        let still = losing
            .iter()
            .copied()
            .filter(|seat| !self.player(*seat).lost);
        let losing: Vec<PlayerId> = still.collect();
        if losing.is_empty() {
            return;
        }
        let everyone = self
            .players_in_order()
            .iter()
            .all(|seat| losing.contains(seat));
        if everyone {
            self.draw_game();
            return;
        }
        for player in &losing {
            self.player_mut(*player).lost = true;
            self.note(*player, What::Lost);
        }
        if !self.over() {
            for player in losing {
                self.leaves(player, chooser);
            }
        }
    }
}
