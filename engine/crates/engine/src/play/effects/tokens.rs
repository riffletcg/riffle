//! Effects that make objects: tokens, copies of permanents as tokens, and emblems.

use std::sync::Arc;

use crate::choice::Chooser;
use crate::derive::{excepted, face};
use crate::eval::Ctx;
use crate::event::Event;
use crate::language::{Behaviour, Effect};
use crate::state::Game;

impl Game {
    pub(super) fn create_tokens(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::CreateTokens {
            count,
            token,
            tapped,
            counters,
        } = effect
        else {
            return;
        };
        let event = Event::Tokens {
            controller: ctx.controller,
            count: self.number(ctx, count),
            token: Arc::clone(token),
            tapped: *tapped,
            counters: counters.clone(),
        };
        self.perform(event, chooser);
    }

    /// Create tokens that are copies of each object chosen, with the exceptions named.
    pub(super) fn copy_tokens(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::CopyTokens { of, count, except } = effect else {
            return;
        };
        let count = self.number(ctx, count);
        for original in self.chosen(ctx, of, chooser) {
            let values = self
                .object(original)
                .map(|object| excepted(face(object), except));
            if let Some(token) = values {
                let event = Event::Tokens {
                    controller: ctx.controller,
                    count,
                    token,
                    tapped: false,
                    counters: Default::default(),
                };
                self.perform(event, chooser);
            }
        }
    }

    /// Give the controller an emblem with these abilities.
    pub(super) fn emblem(&mut self, effect: &Effect, ctx: &Ctx) {
        let Effect::Emblem { abilities } = effect else {
            return;
        };
        let mut values = Behaviour {
            name: "Emblem".to_owned(),
            ..Behaviour::default()
        };
        values.abilities.clone_from(abilities);
        self.add_emblem(ctx.controller, Arc::new(values));
    }
}
