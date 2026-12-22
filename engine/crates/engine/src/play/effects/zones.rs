//! Effects that move cards between zones: drawing, destroying, exiling, returning,
//! sacrificing, discarding, milling, looking at the top of a library, searching it,
//! shuffling it, manifesting from it, intimidating, and pitching.

use crate::choice::{Asked, Choice, Chooser};
use crate::derive::Chars;
use crate::eval::Ctx;
use crate::event::{Event, Move};
use crate::language::{Ability, Amount, Effect, Selector, StaticEffect, Zone};
use crate::play::sources::Means;
use crate::state::{Game, ObjectId, Permit, PlayerId, Returning, Target, Veil};

impl Game {
    pub(super) fn draw_cards(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Draw { who, count } = effect else {
            return;
        };
        for player in self.players_of(ctx, who) {
            for _ in 0..self.number(ctx, count) {
                self.draw(player, chooser);
            }
        }
    }

    pub(super) fn destroy_chosen(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Destroy {
            what,
            no_regeneration,
        } = effect
        else {
            return;
        };
        let found = self.chosen(ctx, what, chooser);
        self.destroy_all(&found, *no_regeneration, chooser);
    }

    /// Exile what is chosen: face down or with leave to be cast if said, remembered by the
    /// object the ability is on under a name if said, and until that object leaves the
    /// battlefield if said, in which case nothing is exiled once it has left.
    pub(super) fn exile_chosen(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Exile {
            what,
            link,
            until_leaves,
            permit,
            face_down,
        } = effect
        else {
            return;
        };
        if *until_leaves && !self.battlefield().contains(&ctx.source) {
            return;
        }
        let found = self.chosen(ctx, what, chooser).into_iter();
        let moves = found.filter_map(|id| self.follow(id));
        let moves = moves.map(|id| Move::to(id, Zone::EXILE)).collect();
        let exiled: Vec<ObjectId> = self
            .perform_all(moves, chooser)
            .into_iter()
            .flatten()
            .filter(|id| self.exile().contains(id))
            .collect();
        let turn = self.turn + 1;
        for id in &exiled {
            let object = self.object_mut(*id).expect("it was just exiled");
            object.face_down = *face_down;
            object.permit = permit.as_ref().map(|way| Permit {
                way: Some(way.clone()),
                turn,
            });
        }
        if let (Some(name), Some(source)) = (link, self.object_mut(ctx.source)) {
            source
                .linked
                .entry(name.clone())
                .or_default()
                .extend(&exiled);
        }
        if *until_leaves {
            self.returning.push(Returning {
                source: ctx.source,
                cards: exiled,
            });
        }
    }

    pub(super) fn return_chosen(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Return {
            what,
            to,
            counters,
            tapped,
            under_your_control,
            bottom,
            attacking,
            attach,
        } = effect
        else {
            return;
        };
        let aura = attach.then_some(ctx.source);
        if aura.is_some_and(|aura| !self.battlefield().contains(&aura)) {
            return;
        }
        // What enters attacking attacks what the object selected attacks or last attacked.
        let attacked = attacking.as_ref().and_then(|selector| {
            let mut found = self.chosen(ctx, selector, chooser).into_iter();
            found.find_map(|id| match self.object(id) {
                Some(object) => object.attacking,
                None => self.last_known.get(&id)?.attacking,
            })
        });
        let found = self.chosen(ctx, what, chooser).into_iter();
        let live = found.filter_map(|id| self.follow(id));
        let elsewhere = live.filter(|id| self.object(*id).is_some_and(|o| o.zone != *to));
        let moves = elsewhere.map(|id| Move {
            counters: counters.clone(),
            tapped: *tapped,
            bottom: *bottom,
            controller: under_your_control.then_some(ctx.controller),
            ..Move::to(id, *to)
        });
        let entered = self.perform_all(moves.collect(), chooser);
        let entered = entered
            .into_iter()
            .flatten()
            .filter(|_| *to == Zone::BATTLEFIELD);
        for id in entered.collect::<Vec<_>>() {
            if let Some(attacked) = attacked {
                self.set_attacking(id, Some(attacked));
            }
            if let Some(follower) = aura.and_then(|aura| self.object_mut(aura)) {
                follower.rare_mut().follows = Some(id);
                let aura = follower.id;
                self.attach(aura, Target::Object(id));
            }
        }
    }

    /// Each player named sacrifices as many permanents passing the filter as said, each
    /// choosing theirs, and then they are sacrificed at once.
    pub(super) fn sacrifice(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Sacrifice { who, what, count } = effect else {
            return;
        };
        let count = self.number(ctx, count);
        let mut moves = Vec::new();
        for player in self.players_of(ctx, who) {
            let look = self.look();
            let theirs = Ctx::of(ctx.source, player);
            let held = |id: &ObjectId| {
                look.of(*id).is_some_and(|chars| chars.controller == player)
                    && look.matches(&theirs, what, *id)
            };
            let from = self.battlefield().iter().copied().filter(held).collect();
            let picked = self.pick_some(player, &Asked::Sacrifice, from, count, chooser);
            moves.extend(picked.into_iter().map(|id| Move::to(id, Zone::GRAVEYARD)));
        }
        self.perform_all(moves, chooser);
    }

    pub(super) fn sacrifice_these(
        &mut self,
        effect: &Effect,
        ctx: &Ctx,
        chooser: &mut dyn Chooser,
    ) {
        let Effect::SacrificeThese { what } = effect else {
            return;
        };
        let look = self.look();
        let yours = |id: &ObjectId| {
            self.battlefield().contains(id)
                && look
                    .of(*id)
                    .is_some_and(|chars| chars.controller == ctx.controller)
        };
        let found = self.chosen(ctx, what, chooser).into_iter().filter(yours);
        let moves = found.map(|id| Move::to(id, Zone::GRAVEYARD)).collect();
        self.perform_all(moves, chooser);
    }

    pub(super) fn discard_cards(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Discard {
            who,
            count,
            random,
            then,
        } = effect
        else {
            return;
        };
        let count = self.number(ctx, count);
        // Each player chooses in turn order, and then they discard.
        let mut picked = Vec::new();
        for player in self.players_of(ctx, who) {
            let hand = self.player(player).hand.clone();
            let cards: Vec<ObjectId> = if *random {
                let mut hand = hand;
                self.stream.shuffle(&mut hand);
                hand.into_iter().take(count as usize).collect()
            } else {
                self.pick_some(player, &Asked::Discard, hand, count, chooser)
            };
            picked.extend(cards.into_iter().map(|card| (player, card)));
        }
        let mut gone = Vec::new();
        for (player, card) in picked {
            self.discard(player, card, chooser);
            gone.extend(self.follow(card));
        }
        for card in gone {
            self.run(then, &ctx.with(Target::Object(card)), chooser);
        }
    }

    pub(super) fn mill(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Mill { who, count } = effect else {
            return;
        };
        let count = self.number(ctx, count);
        for player in self.players_of(ctx, who) {
            let cards = self.top(player, count).into_iter();
            let moves = cards.map(|card| Move::to(card, Zone::GRAVEYARD)).collect();
            self.perform_all(moves, chooser);
        }
    }

    /// Look at the top cards of a library and put each on the bottom (scry, and fateseal
    /// with another player's library) or into the graveyard (surveil), or leave it. The
    /// controller chooses.
    pub(super) fn scry(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let (count, owner) = match effect {
            Effect::Scry { count, of } => (count, self.players_of(ctx, of).first().copied()),
            Effect::Surveil { count } => (count, Some(ctx.controller)),
            _ => return,
        };
        let (player, Some(owner)) = (ctx.controller, owner) else {
            return;
        };
        let scry = matches!(effect, Effect::Scry { .. });
        for card in self.top(owner, self.number(ctx, count)) {
            let asked = if scry {
                Asked::Scry(card)
            } else {
                Asked::Surveil(card)
            };
            let away = self.ask(chooser, player, asked, vec![Choice::No, Choice::Yes]);
            match (away == Some(Choice::Yes), scry) {
                (true, true) => self.sink(owner, card),
                (true, false) => drop(self.move_to(card, Zone::GRAVEYARD, chooser)),
                (false, _) => {}
            }
        }
    }

    /// Search the library, or its top cards, for a card passing the filter, put it where
    /// said, do what follows to it, and shuffle.
    pub(super) fn search(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Search {
            filter,
            to,
            tapped,
            top: among,
            counters,
            then,
        } = effect
        else {
            return;
        };
        let player = ctx.controller;
        let library = match among {
            Some(among) => self.top(player, self.number(ctx, among)),
            None => self.player(player).library.clone(),
        };
        let look = self.look();
        let found = library
            .into_iter()
            .filter(|card| look.matches(ctx, filter, *card));
        let mut options: Vec<Choice> = found.map(Choice::Object).collect();
        options.push(Choice::No);
        if let Some(Choice::Object(card)) = self.ask(chooser, player, Asked::Search, options) {
            let found = Move {
                tapped: *tapped,
                controller: Some(player),
                counters: counters.clone(),
                ..Move::to(card, *to)
            };
            if let Some(found) = self.perform(Event::Move(found), chooser) {
                self.run(then, &ctx.with(Target::Object(found)), chooser);
            }
        }
        self.cast_while_searching(player, chooser);
        self.shuffle_library(player);
    }

    /// Offer the player each card of their library they may cast while searching it, as
    /// Panglacial Wurm, before the search ends. A card cast so is cast in the middle of the
    /// effect's resolution, as one cast at any other time, and resolves after it (601.2).
    fn cast_while_searching(&mut self, player: PlayerId, chooser: &mut dyn Chooser) {
        let searching = |chars: &Chars| {
            chars.abilities.iter().any(|ability| {
                matches!(
                    &**ability,
                    Ability::Static {
                        zone: Zone::LIBRARY,
                        effect: StaticEffect::CastWhileSearching,
                        ..
                    }
                )
            })
        };
        let library = self.player(player).library.clone();
        for card in library {
            let look = self.look();
            let castable = look.of(card).is_some_and(|chars| {
                searching(&chars)
                    && !chars.is(word!("land"))
                    && chars.cost.is_some()
                    && self.can_cast(&Means::of(player), card, &chars, None)
            });
            let options = vec![Choice::Yes, Choice::No];
            if castable && self.ask(chooser, player, Asked::May, options) == Some(Choice::Yes) {
                let cast = Choice::Cast {
                    card,
                    alternative: None,
                    back: false,
                    fused: false,
                };
                self.act(player, &cast, chooser).ok();
            }
        }
    }

    pub(super) fn shuffle(&mut self, effect: &Effect, ctx: &Ctx) {
        let Effect::Shuffle { who } = effect else {
            return;
        };
        for player in self.players_of(ctx, who) {
            self.shuffle_library(player);
        }
    }

    /// Put the top cards of the library onto the battlefield face down as 2/2 creatures,
    /// or, when they are chosen among more, those chosen, the rest going to the graveyard
    /// after.
    pub(super) fn manifest(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Effect::Manifest {
            count,
            face_down,
            among,
        } = effect
        else {
            return;
        };
        let player = ctx.controller;
        let count = self.number(ctx, count);
        let (manifested, rest) = match among {
            Some(among) => {
                let looked = self.top(player, self.number(ctx, among));
                let picked = self.pick_some(player, &Asked::Choose, looked.clone(), count, chooser);
                let rest = looked.into_iter().filter(|card| !picked.contains(card));
                let rest = rest.map(|card| Move::to(card, Zone::GRAVEYARD)).collect();
                (picked, rest)
            }
            None => (self.top(player, count), Vec::new()),
        };
        for card in manifested {
            let veil = Veil {
                face_down: *face_down,
                manifested: true,
            };
            let entering = Move {
                controller: Some(player),
                veil: Some(veil),
                ..Move::to(card, Zone::BATTLEFIELD)
            };
            self.perform(Event::Move(entering), chooser);
        }
        self.perform_all(rest, chooser);
    }

    /// Each player named has a card from their hand chosen at random and banished.
    pub(super) fn intimidate_each(&mut self, who: &Selector, ctx: &Ctx, chooser: &mut dyn Chooser) {
        for player in self.players_of(ctx, who) {
            let hand = self.player(player).hand.clone();
            let count = crate::saturate(hand.len());
            if count > 0 {
                let card = hand[self.stream.below(count) as usize];
                self.intimidate(card, ctx, chooser);
            }
        }
    }

    /// The controller gives up as many cards from hand as the count, chosen one at a time,
    /// for the mana each makes; with too few that can be given up, none is (8.5.44a).
    pub(super) fn pitch_cards(&mut self, count: &Amount, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let player = ctx.controller;
        let count = self.number(ctx, count);
        let cards = self.pitchable(player, None);
        if count as usize <= cards.len() {
            let ids = cards.iter().map(|(id, _)| *id).collect();
            for card in self.pick_some(player, &Asked::Pitch, ids, count, chooser) {
                self.give_up(player, &cards, card, chooser);
            }
        }
    }
}
