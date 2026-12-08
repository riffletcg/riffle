//! Effects on what players know: revealing cards, looking at the top of a library, clashing,
//! and naming a card.

use crate::choice::{Asked, Choice, Chooser};
use crate::eval::Ctx;
use crate::language::Effect;
use crate::state::{Game, ObjectId, PlayerId, Target};

impl Game {
    /// Reveal each card chosen, then do what follows for each.
    pub(super) fn reveal_chosen(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Reveal { what, then } = effect else {
            return;
        };
        let cards = self.chosen(ctx, what, chooser);
        for card in &cards {
            self.set_revealed(*card, true);
        }
        for card in cards {
            self.run(then, &ctx.with(Target::Object(card)), chooser);
        }
    }

    /// Look at the top cards of the controller's library, revealing them if said; do what
    /// follows for the one picked, or for each; and put the rest on the bottom in a random
    /// order, where no one knows which is which.
    pub(super) fn look_at(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Look {
            count,
            reveal,
            pick,
            then,
        } = effect
        else {
            return;
        };
        let player = ctx.controller;
        let looked = self.top(player, self.number(ctx, count));
        if *reveal {
            for card in &looked {
                self.set_revealed(*card, true);
            }
        }
        let chosen = match pick {
            Some(filter) => {
                let look = self.look();
                let fits = looked
                    .iter()
                    .filter(|card| look.matches(ctx, filter, **card));
                let options = fits.map(|card| Choice::Object(*card)).collect();
                match self.ask(chooser, player, Asked::Choose, options) {
                    Some(Choice::Object(card)) => vec![card],
                    _ => Vec::new(),
                }
            }
            None => looked.clone(),
        };
        for card in chosen {
            self.run(then, &ctx.with(Target::Object(card)), chooser);
        }
        let library = &self.player(player).library;
        let mut rest: Vec<ObjectId> = looked
            .into_iter()
            .filter(|card| library.contains(card))
            .collect();
        self.stream.shuffle(&mut rest);
        for card in rest {
            self.set_revealed(card, false);
            self.sink(player, card);
        }
    }

    /// Clash with an opponent the controller chooses: each reveals their top card and may
    /// put it on the bottom, and the controller wins with the higher mana value (701.30).
    pub(super) fn clash(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Clash { won } = effect else {
            return;
        };
        let player = ctx.controller;
        let reached = self.opponents(player).into_iter();
        let reached = reached.filter(|other| self.in_range(player, *other));
        let options = reached.map(|other| Choice::Target(Target::Player(other)));
        let Some(Choice::Target(Target::Player(other))) =
            self.ask(chooser, player, Asked::Choose, options.collect())
        else {
            return;
        };
        let value = |game: &Game, seat: PlayerId| {
            let top = game.player(seat).library.last().copied();
            top.map(|card| (card, game.look().mana_value(card)))
        };
        let revealed = [player, other].map(|seat| (seat, value(self, seat)));
        for (seat, top) in revealed {
            if let Some((card, _)) = top {
                self.set_revealed(card, true);
                let options = vec![Choice::No, Choice::Yes];
                if self.ask(chooser, seat, Asked::Scry(card), options) == Some(Choice::Yes) {
                    self.set_revealed(card, false);
                    self.sink(seat, card);
                }
            }
        }
        let [(_, mine), (_, theirs)] = revealed.map(|(seat, top)| (seat, top.map(|(_, v)| v)));
        if mine.is_some_and(|mine| theirs.is_none_or(|theirs| mine > theirs)) {
            self.run(won, ctx, chooser);
        }
    }

    /// The controller chooses a card name, from the names of the cards in the game, and the
    /// object the ability is on keeps it.
    pub(super) fn name_card(&mut self, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let mut names: Vec<String> = self
            .objects()
            .filter(|object| object.card.is_some())
            .map(|object| object.printed.name.clone())
            .collect();
        names.sort_unstable();
        names.dedup();
        let options = (0..names.len()).map(|place| Choice::Number(crate::saturate(place)));
        let chosen = match self.ask(chooser, ctx.controller, Asked::Choose, options.collect()) {
            Some(Choice::Number(place)) => names.get(place as usize).cloned(),
            _ => None,
        };
        if let Some(object) = self.object_mut(ctx.source) {
            object.rare_mut().named = chosen;
        }
    }
}
