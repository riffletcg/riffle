//! Effects on counters and levels: putting counters, removing them, proliferating, and
//! setting a Class's level.

use std::collections::BTreeMap;

use crate::choice::{Asked, Choice, Chooser};
use crate::eval::Ctx;
use crate::event::Event;
use crate::language::{Effect, Trigger};
use crate::state::{Game, Target};
use crate::word::Word;

impl Game {
    pub(super) fn put_counters_each(
        &mut self,
        effect: &Effect,
        ctx: &Ctx,
        chooser: &mut dyn Chooser,
    ) {
        let Effect::PutCounters {
            what,
            counter,
            count,
        } = effect
        else {
            return;
        };
        let count = self.number(ctx, count);
        for on in self.pick(ctx, what, chooser) {
            let event = Event::Counters {
                on,
                kind: *counter,
                count,
            };
            self.perform(event, chooser);
        }
    }

    /// Remove counters of a kind from each object or player chosen, as many as said or as
    /// many as it has.
    pub(super) fn remove_counters(
        &mut self,
        effect: &Effect,
        ctx: &Ctx,
        chooser: &mut dyn Chooser,
    ) {
        let Effect::RemoveCounters {
            what,
            counter,
            count,
        } = effect
        else {
            return;
        };
        let count = self.number(ctx, count);
        for on in self.pick(ctx, what, chooser) {
            let held = match on {
                Target::Object(id) => self.object_mut(id).map(|object| &mut object.counters),
                Target::Player(player) => Some(&mut self.player_mut(player).counters),
            };
            if let Some(kind) = held.and_then(|held| held.get_mut(counter)) {
                let removed = count.min(*kind);
                *kind -= removed;
                self.counters_removed(on, *counter, removed);
            }
        }
    }

    /// Choose any number of permanents and players with counters, and give each another
    /// counter of each kind it already has (701.34).
    pub(super) fn proliferate(&mut self, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let held = |game: &Game, on: Target| -> BTreeMap<Word, u32> {
            let counters = match on {
                Target::Object(id) => game.object(id).map(|object| object.counters.clone()),
                Target::Player(player) => Some(game.player(player).counters.clone()),
            };
            let counters = counters.unwrap_or_default().into_iter();
            counters.filter(|(_, count)| *count > 0).collect()
        };
        let permanents = self.battlefield().iter().copied().map(Target::Object);
        let seats = (0..self.players().len()).filter(|seat| !self.player(*seat).lost);
        let all = permanents.chain(seats.map(Target::Player));
        let mut open: Vec<Target> = all.filter(|on| !held(self, *on).is_empty()).collect();
        let mut chosen = Vec::new();
        while !open.is_empty() {
            let mut options: Vec<Choice> = open.iter().copied().map(Choice::Target).collect();
            options.push(Choice::No);
            let asked = self.ask(chooser, ctx.controller, Asked::Choose, options);
            let Some(Choice::Target(on)) = asked else {
                break;
            };
            open.retain(|other| *other != on);
            chosen.push(on);
        }
        for on in chosen {
            for kind in held(self, on).into_keys() {
                self.perform(Event::Counters { on, kind, count: 1 }, chooser);
            }
        }
    }

    /// The permanent the ability is on becomes this level, and abilities that watch for it
    /// trigger.
    pub(super) fn level(&mut self, effect: &Effect, ctx: &Ctx) {
        let Effect::Level { to } = effect else {
            return;
        };
        let leveled = ctx.source;
        if let Some(object) = self.object_mut(leveled) {
            object.level = *to;
            self.about_object(leveled, &|look, ctx, trigger| {
                matches!(trigger, Trigger::Levels { what, level } if level == to && look.picks(ctx, what, Target::Object(leveled)))
            });
        }
    }
}
