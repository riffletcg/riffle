//! Effects that decide which other effects happen, and when: conditions, choices, votes,
//! costs a player may pay to stop them, coin flips, effects for each of several things,
//! delayed triggered abilities, and an effect's own replacement of what it does.

use std::sync::Arc;

use crate::choice::{Asked, Choice, Chooser};
use crate::eval::Ctx;
use crate::language::{Ability, Cost, Effect, Trigger};
use crate::state::{About, Delayed, Game, Own};

impl Game {
    pub(super) fn run_if(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::If {
            condition,
            then,
            otherwise,
        } = effect
        else {
            return;
        };
        let holds = self.look().holds(ctx, condition);
        self.run(if holds { then } else { otherwise }, ctx, chooser);
    }

    pub(super) fn for_each(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::ForEach { what, effects } = effect else {
            return;
        };
        for it in self.pick(ctx, what, chooser) {
            self.run(effects, &ctx.with(it), chooser);
        }
    }

    pub(super) fn may(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::May { effects } = effect else {
            return;
        };
        let options = vec![Choice::Yes, Choice::No];
        if self.ask(chooser, ctx.controller, Asked::May, options) == Some(Choice::Yes) {
            self.run(effects, ctx, chooser);
        }
    }

    /// The effects happen unless a player named pays the cost, as many times over as said.
    pub(super) fn unless(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Unless {
            who,
            cost,
            effects,
            times,
        } = effect
        else {
            return;
        };
        let times = times.as_ref().map_or(1, |times| self.number(ctx, times));
        let cost = Cost {
            mana: cost.mana.as_deref().map(|mana| mana.times(times).into()),
            life: cost.life.saturating_mul(times),
            ..cost.clone()
        };
        let payers = self.players_of(ctx, who);
        let paid = payers
            .into_iter()
            .any(|player| self.offer(player, ctx.source, &cost, "unless", chooser));
        if !paid {
            self.run(effects, ctx, chooser);
        }
    }

    /// Flip a coin: the controller calls it first if said, and wins with the right call, or
    /// with heads when there is no call (705.1-705.2). What watches a flip triggers.
    pub(super) fn flip(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Flip { won, lost, call } = effect else {
            return;
        };
        let called_heads = !*call || {
            let options = vec![Choice::Number(0), Choice::Number(1)];
            self.ask(chooser, ctx.controller, Asked::Choose, options) == Some(Choice::Number(0))
        };
        let heads = self.stream.below(2) == 0;
        let win = heads == called_heads;
        let player = ctx.controller;
        let about = About {
            player: Some(player),
            amount: i32::from(win),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Flips { who, won } if look.whose(ctx, *who, player)
                && won.is_none_or(|won| won == win))
        });
        self.run(if win { won } else { lost }, ctx, chooser);
    }

    /// Each player votes, in turn order from the controller, and the options' effects are
    /// done: once for each vote, or once for each option with the most votes (701.38).
    pub(super) fn vote(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Vote { options, most } = effect else {
            return;
        };
        let names: Vec<&String> = options.keys().collect();
        let mut votes = vec![0_u32; names.len()];
        let count = self.players().len();
        let voters = (0..count).map(|step| (ctx.controller + step) % count);
        for voter in voters.filter(|seat| !self.player(*seat).lost) {
            let offered = (0..names.len()).map(|place| Choice::Number(crate::saturate(place)));
            if let Some(Choice::Number(place)) =
                self.ask(chooser, voter, Asked::Choose, offered.collect())
            {
                votes[place as usize] += 1;
            }
        }
        let highest = votes.iter().copied().max().unwrap_or(0);
        for (name, got) in names.into_iter().zip(votes) {
            let times = match most {
                true => u32::from(got == highest && got > 0),
                false => got,
            };
            for _ in 0..times {
                self.run(&options[name], ctx, chooser);
            }
        }
    }

    /// The controller chooses one list of effects and it is done.
    pub(super) fn one_of(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::OneOf { options } = effect else {
            return;
        };
        let offered = (0..options.len()).map(|place| Choice::Number(crate::saturate(place)));
        if let Some(Choice::Number(place)) =
            self.ask(chooser, ctx.controller, Asked::Mode, offered.collect())
        {
            self.run(&options[place as usize], ctx, chooser);
        }
    }

    /// Make a delayed triggered ability, which carries the targets, the event, and X of the
    /// ability that made it.
    pub(super) fn delay(&mut self, effect: &Effect, ctx: &Ctx) {
        let Effect::Delayed {
            when,
            effects,
            this_turn,
        } = effect
        else {
            return;
        };
        let ability = Ability::Triggered {
            when: when.clone(),
            zone: None,
            condition: None,
            event_condition: None,
            targets: Vec::new(),
            effects: effects.clone(),
        };
        self.delayed.push(Delayed {
            source: ctx.source,
            controller: ctx.controller,
            ability: Arc::new(ability),
            targets: ctx.targets.to_vec(),
            about: ctx.about,
            x: ctx.x,
            this_turn: *this_turn,
        });
    }

    /// Do the effects with a replacement of their own in force while they happen.
    pub(super) fn replacing(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Replacing {
            replacement,
            effects,
        } = effect
        else {
            return;
        };
        let number = self.tick();
        self.own.push(Own {
            number,
            source: ctx.source,
            controller: ctx.controller,
            targets: ctx.targets.to_vec(),
            replacement: replacement.clone(),
        });
        self.run(effects, ctx, chooser);
        self.own.retain(|own| own.number != number);
    }
}
