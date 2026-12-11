//! Triggered abilities: which an event triggers, on which objects, and the delayed ones.

use std::borrow::Cow;
use std::sync::Arc;

use crate::eval::{Ctx, Look};
use crate::language::{Ability, Trigger, Zone};
use crate::state::{About, Game, ObjectId, Waiting};

impl Game {
    /// The abilities of the holders, and the delayed abilities, that an event triggers.
    pub(super) fn watching(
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
                    event_condition,
                    zone: works,
                    ..
                } = &**ability
                    && works.is_none_or(|works| Some(works) == zone)
                    && fits(look, &ctx, when)
                    && [condition, event_condition]
                        .into_iter()
                        .flatten()
                        .all(|condition| look.holds(&ctx, condition))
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

    pub(super) fn trigger(&mut self, (triggered, fired): (Vec<Waiting>, Vec<usize>)) {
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
    pub(super) fn holders(&self) -> Cow<'_, [ObjectId]> {
        let elsewhere = self.triggering_elsewhere();
        if elsewhere.is_empty() {
            return Cow::Borrowed(self.battlefield());
        }
        let battlefield = self.battlefield().iter().copied();
        Cow::Owned(battlefield.chain(elsewhere).collect())
    }

    /// The objects in exile, the command zone, and the graveyards with a triggered ability
    /// that works from where they are.
    pub(super) fn triggering_elsewhere(&self) -> Vec<ObjectId> {
        if !self.any_elsewhere() {
            return Vec::new();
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
        let elsewhere = [Zone::EXILE, Zone::COMMAND, Zone::GRAVEYARD]
            .into_iter()
            .flat_map(|zone| self.in_zone(zone));
        elsewhere.filter(works).collect()
    }

    /// A spell is cast: its own abilities that watch for that trigger, told how many spells
    /// were cast before it this turn.
    pub(crate) fn cast_itself(&mut self, spell: ObjectId, about: About) {
        let this_turn = self.history.iter().filter(|happened| {
            happened.turn == self.turns_played
                && matches!(happened.what, crate::state::What::Cast(_))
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
