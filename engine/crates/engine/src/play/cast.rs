//! Casting spells and activating abilities: modes, targets, and putting them on the stack.

use std::sync::Arc;

use super::sources::Means;
use super::{GONE, Illegal, X_LIMIT};
use crate::choice::{Asked, Choice, Chooser};
use crate::derive::{Chars, face};
use crate::eval::{Ctx, objects};
use crate::event::Move;
use crate::language::{
    Ability, BackKind, Behaviour, Cost, Effect, Mode, TargetSpec, Trigger, Zone,
};
use crate::state::{About, Asks, Game, ObjectId, PlayerId, Spell, Target, Veil, Waiting, What};

impl Game {
    pub(super) fn can_cast(
        &self,
        means: &Means,
        card: ObjectId,
        chars: &Chars,
        alternative: Option<&str>,
    ) -> bool {
        let player = means.player;
        let leave = Vec::from_iter(self.leave(card, chars, alternative));
        let Some(costs) = self.costs(chars, alternative, &leave) else {
            return false;
        };
        let base = self.base(card, chars, alternative, &costs);
        let ctx = Ctx::of(card, player);
        let chars = &*self.shown(chars, alternative, player);
        let open = spell_modes(chars).is_none_or(|modes| {
            let ready = |mode: &&Mode| self.targets_exist(&ctx, &mode.targets);
            modes.modes.iter().filter(ready).count() >= modes.at_least as usize
        });
        open && self.player(player).actions >= (self.rules.actions)(chars, None)
            && self.can_pay(means, card, Some(card), &base, &costs)
            && spell_steps(chars, &[])
                .iter()
                .all(|(specs, _)| self.targets_exist(&ctx, specs))
    }

    pub(super) fn targets_exist(&self, ctx: &Ctx, specs: &[TargetSpec]) -> bool {
        let found = |spec: &TargetSpec| spec.optional || !self.legal_targets(ctx, spec).is_empty();
        specs.iter().all(found)
    }

    /// The players and objects a target slot may now take.
    pub fn legal_targets(&self, ctx: &Ctx, spec: &TargetSpec) -> Vec<Target> {
        let look = self.look();
        let mut found = Vec::new();
        // Nothing outside the controller's range of influence can be targeted (801.4).
        let reached = self.reach(ctx.controller);
        let allowed = |target: Target| {
            let asks = Asks::Target {
                source: ctx.source,
                controller: ctx.controller,
                target,
            };
            (self.rules.allows)(self, asks)
        };
        if spec.players {
            let seats = (0..self.players().len()).filter(|seat| !self.player(*seat).lost);
            let open = seats.filter(|seat| reached(*seat)).map(Target::Player);
            found.extend(open.filter(|target| allowed(*target)));
        }
        if let Some(filter) = &spec.objects {
            let open = |id: &ObjectId| {
                look.of(*id).is_none_or(|chars| reached(chars.controller))
                    && allowed(Target::Object(*id))
            };
            let found_objects = look.all(ctx, filter).into_iter();
            found.extend(found_objects.filter(open).map(Target::Object));
        }
        found
    }

    /// Choose a target for each slot of the spell or ability `on`, which stands at `ctx`.
    /// A slot that may be left empty takes [`GONE`] when it is.
    pub(super) fn choose_targets(
        &mut self,
        on: ObjectId,
        ctx: &Ctx,
        specs: &[TargetSpec],
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let mut targets = Vec::new();
        for (slot, spec) in specs.iter().enumerate() {
            let legal = self.legal_targets(ctx, spec).into_iter();
            let open = legal.filter(|target| *target != Target::Object(on));
            let mut options: Vec<Choice> = open.map(Choice::Target).collect();
            if spec.optional {
                options.push(Choice::No);
            }
            let asked = Asked::Target { of: on, slot };
            match self.ask(chooser, ctx.controller, asked, options) {
                Some(Choice::Target(target)) => targets.push(target),
                Some(Choice::No) => targets.push(GONE),
                _ => return Err(Illegal),
            }
        }
        let spell = self.spell_mut(on).ok_or(Illegal)?;
        spell.targets = targets;
        Ok(())
    }

    /// The objects a spell or ability on the stack targets become its targets: abilities
    /// that watch for that trigger.
    pub(super) fn targeted(&mut self, on: ObjectId, controller: PlayerId) {
        let spell = self.object(on).and_then(|object| object.spell.as_ref());
        let targets = spell.map(|spell| spell.targets.clone()).unwrap_or_default();
        for target in objects(targets) {
            let about = About {
                object: Some(target),
                player: Some(controller),
                source: Some(on),
                amount: 0,
            };
            self.happened(about, &|look, ctx, trigger| match trigger {
                Trigger::Targeted { what, by } => {
                    look.whose(ctx, *by, controller)
                        && look.picks(ctx, what, Target::Object(target))
                }
                _ => false,
            });
        }
    }

    pub(super) fn cast(
        &mut self,
        player: PlayerId,
        card: ObjectId,
        alternative: Option<&str>,
        fused: bool,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let chars = match self.object(card) {
            // A split card is cast as the half chosen alone, or fused as both halves.
            Some(object) if fused => Chars {
                controller: player,
                ..crate::derive::base(object)
            },
            Some(object) if object.copiable.back_kind == BackKind::Split => {
                face(object).held_by(player)
            }
            _ => self.chars(card).ok_or(Illegal)?,
        };
        let base_before = |game: &Game, costs: &[Cost]| game.base(card, &chars, alternative, costs);
        let mut paid: Vec<String> = alternative.iter().map(|name| (*name).to_owned()).collect();
        paid.extend(self.leave(card, &chars, alternative));
        for ability in chars.abilities.iter() {
            if let Ability::AdditionalCost {
                name,
                optional,
                repeat,
                ..
            } = &**ability
            {
                let asked = Asked::Cost(name.clone());
                let yes_or_no = || vec![Choice::Yes, Choice::No];
                if *repeat {
                    // A cost paid any number of times is offered again while one more
                    // payment could be made.
                    for _ in 0..X_LIMIT {
                        let more = [paid.clone(), vec![name.clone()]].concat();
                        let affordable =
                            self.costs(&chars, alternative, &more).is_some_and(|costs| {
                                let base = base_before(self, &costs);
                                self.can_pay(&Means::of(player), card, Some(card), &base, &costs)
                            });
                        if !affordable
                            || self.ask(chooser, player, asked.clone(), yes_or_no())
                                != Some(Choice::Yes)
                        {
                            break;
                        }
                        paid.push(name.clone());
                    }
                } else if !optional
                    || self.ask(chooser, player, asked, yes_or_no()) == Some(Choice::Yes)
                {
                    paid.push(name.clone());
                }
            }
        }
        let mut costs = self.costs(&chars, alternative, &paid).ok_or(Illegal)?;
        let spliced = self.splice(player, card, (&chars, alternative), &costs, chooser);
        costs.extend(spliced.iter().map(|(_, cost)| cost.clone()));
        let base = base_before(self, &costs);
        let commander = self
            .commander(card)
            .filter(|_| self.command().contains(&card));
        let veil = face_down(&chars, alternative).map(|face_down| Veil {
            face_down,
            manifested: false,
        });
        let to_stack = Move {
            controller: Some(player),
            veil,
            ..Move::to(card, Zone::STACK)
        };
        let spell = self.relocate(to_stack).ok_or(Illegal)?;
        // A fused spell's characteristics are both halves', so its own are worked out again.
        let on_stack = self
            .object_mut(spell)
            .and_then(|object| object.spell.as_mut());
        on_stack.ok_or(Illegal)?.fused = fused;
        let shown = self.shown(&chars, alternative, player).into_owned();
        let mut chosen: Vec<usize> = Vec::new();
        if let Some(modes) = spell_modes(&shown) {
            let ctx = Ctx::of(spell, player);
            if modes
                .all_with
                .as_ref()
                .is_some_and(|name| paid.contains(name))
            {
                chosen = (0..modes.modes.len()).collect();
            }
            while chosen.len() < modes.at_most as usize {
                let open = (0..modes.modes.len()).filter(|mode| {
                    !chosen.contains(mode) && self.targets_exist(&ctx, &modes.modes[*mode].targets)
                });
                let mut options: Vec<Choice> = open
                    .map(|mode| Choice::Number(crate::saturate(mode)))
                    .collect();
                if chosen.len() >= modes.at_least as usize {
                    options.push(Choice::No);
                }
                match self.ask(chooser, player, Asked::Mode, options) {
                    Some(Choice::Number(mode)) => chosen.push(mode as usize),
                    Some(Choice::No) => break,
                    _ => return Err(Illegal),
                }
            }

            chosen.sort_unstable();
        }
        let spliced: Vec<Arc<Behaviour>> = spliced
            .into_iter()
            .filter_map(|(card, _)| self.object(card).map(|object| Arc::clone(face(object))))
            .collect();
        let steps = spell_steps(&shown, &chosen).into_iter();
        let more = spliced
            .iter()
            .flat_map(|values| spell_steps(values.chars(), &[]));
        let wanted: Vec<TargetSpec> = steps
            .chain(more)
            .flat_map(|(specs, _)| specs.iter().cloned())
            .collect();
        let (way, x) = self.settle_cost(player, Some(spell), &base, &costs, spell, chooser)?;
        let on_stack = self.spell_mut(spell).ok_or(Illegal)?;
        (on_stack.paid, on_stack.x, on_stack.modes) = (paid, x, chosen);
        on_stack.spliced = spliced;
        self.choose_targets(spell, &Ctx::of(spell, player), &wanted, chooser)?;
        let (spent, given) = self.pay(player, spell, &way.mana, way.life, &costs, chooser)?;
        let on_stack = self.spell_mut(spell).ok_or(Illegal)?;
        (on_stack.spent, on_stack.given) = (spent, given);
        self.spend_actions(player, (self.rules.actions)(&shown, None))?;
        if let Some(card) = commander {
            self.extra_mut().cast_commander(card);
        }
        self.note(player, What::Cast(chars.name.to_string()));
        let about = About {
            object: Some(spell),
            player: Some(player),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| match trigger {
            Trigger::Casts { who, what } => {
                look.whose(ctx, *who, player) && look.matches(ctx, what, spell)
            }
            _ => false,
        });
        self.cast_itself(spell, about);
        self.targeted(spell, player);
        Ok(())
    }

    /// The cards in the player's hand to splice onto a spell being cast (702.47), each one
    /// the player chooses to and can pay for with the costs already to pay, with its cost.
    /// They are revealed.
    fn splice(
        &mut self,
        player: PlayerId,
        card: ObjectId,
        (chars, alternative): (&Chars, Option<&str>),
        costs: &[Cost],
        chooser: &mut dyn Chooser,
    ) -> Vec<(ObjectId, Cost)> {
        let mut spliced: Vec<(ObjectId, Cost)> = Vec::new();
        let ctx = Ctx::of(card, player);
        for other in self.player(player).hand.clone() {
            let look = self.look();
            let offered = look.of(other).and_then(|held| {
                held.abilities.iter().find_map(|ability| match &**ability {
                    Ability::Splice { onto, cost } if look.matches(&ctx, onto, card) => {
                        Some(cost.clone())
                    }
                    _ => None,
                })
            });
            if let Some(cost) = offered.filter(|_| other != card) {
                let mut all = costs.to_vec();
                all.extend(spliced.iter().map(|(_, cost)| cost.clone()));
                all.push(cost.clone());
                let base = self.base(card, chars, alternative, &all);
                let asked = Asked::Cost("splice".to_owned());
                if self.can_pay(&Means::of(player), card, Some(card), &base, &all)
                    && self.ask(chooser, player, asked, vec![Choice::Yes, Choice::No])
                        == Some(Choice::Yes)
                {
                    self.set_revealed(other, true);
                    spliced.push((other, cost));
                }
            }
        }
        spliced
    }

    pub(super) fn activate(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        number: usize,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let chars = self.chars(source).ok_or(Illegal)?;
        let ability = chars.abilities.get(number).ok_or(Illegal)?;
        let Ability::Activated {
            cost,
            targets,
            effects,
            ..
        } = &**ability
        else {
            return Err(Illegal);
        };
        let costs = std::slice::from_ref(cost);
        let base = self.mana_of(costs);
        let (way, x) = self.settle_cost(player, None, &base, costs, source, chooser)?;
        let special = matches!(&**ability, Ability::Activated { special: true, .. });
        if ability.is_mana() || special {
            // A mana ability does not use the stack: it is paid for and happens at once,
            // and so does an ability that triggers on the mana being made, and so does a
            // special action.
            self.pay(player, source, &way.mana, way.life, costs, chooser)?;
            let ctx = Ctx {
                x,
                ..Ctx::of(source, player)
            };
            self.run(effects, &ctx, chooser);
            if cost.tap && !special {
                self.about_object(source, &|look, ctx, trigger| {
                    matches!(trigger, Trigger::TappedForMana { what } if look.picks(ctx, what, Target::Object(source)))
                });
                self.mana_triggers(chooser);
            }
            return Ok(());
        }
        let on_stack = Spell {
            ability: Some((source, Arc::clone(ability))),
            x,
            ..Spell::default()
        };
        let id = self.add_to_stack(player, on_stack, None);
        let ctx = Ctx {
            x,
            ..Ctx::of(source, player)
        };
        self.choose_targets(id, &ctx, targets, chooser)?;
        let (_, given) = self.pay(player, source, &way.mana, way.life, costs, chooser)?;
        self.spell_mut(id).ok_or(Illegal)?.given = given;
        self.spend_actions(player, (self.rules.actions)(&chars, Some(ability)))?;
        if cost.loyalty.is_some()
            || matches!(
                &**ability,
                Ability::Activated {
                    once_per_turn: true,
                    ..
                }
            )
        {
            self.set_used(source, true);
        }
        self.targeted(id, player);
        Ok(())
    }

    /// Resolve at once the triggered abilities that are mana abilities.
    pub(super) fn mana_triggers(&mut self, chooser: &mut dyn Chooser) {
        let waiting = std::mem::take(&mut self.waiting);
        let (mana, rest): (Vec<Waiting>, Vec<Waiting>) = waiting
            .into_iter()
            .partition(|trigger| trigger.ability.is_mana());
        self.waiting = rest;
        for trigger in mana {
            if let Ability::Triggered { effects, .. } = &*trigger.ability {
                let ctx = Ctx {
                    about: trigger.about,
                    ..Ctx::of(trigger.source, trigger.controller)
                };
                self.run(effects, &ctx, chooser);
            }
        }
    }

    /// Casting a card one way, if the player could cast it so now apart from when it may
    /// be cast: without paying its mana cost, or for its alternative cost of that name.
    pub(super) fn cast_way(
        &self,
        player: PlayerId,
        card: ObjectId,
        way: &str,
        back: bool,
    ) -> Option<Choice> {
        let chars = match back {
            true => self.object(card)?.copiable.back.as_ref()?.held_by(player),
            false => self.chars(card)?,
        };
        let castable = !chars.is(word!("land"))
            && !self.silenced(player).1
            && self.can_cast(&Means::of(player), card, &chars, Some(way));
        castable.then(|| Choice::Cast {
            card,
            alternative: Some(way.to_owned()),
            back,
            fused: false,
        })
    }

    /// A spell of a card to copy, as it is on the stack or as it last was there: what was
    /// chosen for it, its copiable values, and its characteristics.
    pub(super) fn copiable_spell(&self, id: ObjectId) -> Option<(Spell, Arc<Behaviour>, Chars)> {
        match self.object(id) {
            Some(object) => {
                let spell = object.spell.clone().filter(|_| object.card.is_some())?;
                Some((spell, Arc::clone(face(object)), self.chars(id)?))
            }
            None => {
                let known = self.last_known.get(&id)?;
                let spell = known.spell.clone();
                let spell = spell.filter(|spell| spell.ability.is_none() && !spell.copy)?;
                Some((spell, Arc::clone(&known.copiable), known.chars.clone()))
            }
        }
    }
}

/// How a card is cast face down one way, if that way casts it so.
pub(super) fn face_down(
    chars: &Chars,
    alternative: Option<&str>,
) -> Option<crate::language::FaceDown> {
    let wanted = alternative?;
    chars.abilities.iter().find_map(|ability| match &**ability {
        Ability::AlternativeCost {
            name, face_down, ..
        } if name == wanted => *face_down,
        _ => None,
    })
}

/// The modes of a modal spell.
pub(super) fn spell_modes(chars: &Chars) -> Option<&crate::language::Modes> {
    chars.abilities.iter().find_map(|ability| match &**ability {
        Ability::Spell { modes, .. } => modes.as_ref(),
        _ => None,
    })
}

/// What a card does as a spell with the modes chosen, in the order it is done: each part's
/// targets and the effects that count them. A spell ability is a part, and so is each mode
/// chosen of it and what an Aura enchants; a fused split spell has a spell ability for each
/// half, the left first (702.102d).
pub(super) fn spell_steps<'a>(
    chars: &'a Chars,
    chosen: &[usize],
) -> Vec<(&'a [TargetSpec], &'a [Effect])> {
    let mut steps = Vec::new();
    for ability in chars.abilities.iter() {
        match &**ability {
            Ability::Spell {
                targets,
                effects,
                modes,
            } => {
                steps.push((&targets[..], &effects[..]));
                let picked = chosen
                    .iter()
                    .filter_map(|mode| modes.as_ref()?.modes.get(*mode));
                steps.extend(picked.map(|mode| (&mode.targets[..], &mode.effects[..])));
            }
            Ability::Enchant { target } => steps.push((std::slice::from_ref(target), &[][..])),
            _ => {}
        }
    }
    steps
}
