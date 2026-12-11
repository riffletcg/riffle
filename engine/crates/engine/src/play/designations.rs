//! Designations, dungeons, melding, shields, and attaching: what the game marks on players
//! and permanents beside their characteristics.

use std::sync::Arc;

use crate::choice::{Asked, Choice, Chooser};
use crate::eval::Ctx;
use crate::event::{Event, Move};
use crate::language::{Ability, BackKind, Effect, Instead, Selector, Trigger, Zone};
use crate::state::{About, Asks, Delayed, Game, ObjectId, PlayerId, Shield, Shielded, Target};

impl Game {
    /// Banish a card face down until the end phase begins, when it returns to its owner's
    /// hand.
    pub(super) fn intimidate(&mut self, card: ObjectId, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Some(banished) = self.move_to(card, Zone::EXILE, chooser) else {
            return;
        };
        if let Some(object) = self.object_mut(banished) {
            object.face_down = true;
        }
        let back = Ability::Triggered {
            zone: None,
            when: Trigger::Begins {
                step: "end".to_owned(),
                whose: None,
            },
            condition: None,
            event_condition: None,
            targets: Vec::new(),
            effects: vec![Effect::return_to(Selector::Target(0), Zone::HAND)],
        };
        self.delayed.push(Delayed {
            source: ctx.source,
            controller: ctx.controller,
            ability: Arc::new(back),
            targets: vec![Target::Object(banished)],
            about: ctx.about,
            x: 0,
            this_turn: true,
        });
    }

    /// Give a player the designation of a name from whoever has it (726.3, 727.3): the
    /// emblem that stands for it changes hands, or the game's rules make one. Abilities that
    /// watch for a player taking it trigger, even when the player had it already (727.5).
    pub(crate) fn designate(&mut self, name: &str, player: PlayerId) {
        let held = self.command().iter().copied().find(|id| {
            self.object(*id).is_some_and(|object| {
                object.card.is_none() && object.room.is_none() && object.printed.name == name
            })
        });
        match held {
            Some(id) => {
                let object = self.object_mut(id).expect("it is in the command zone");
                (object.owner, object.controller, object.held_by) = (player, player, player);
            }
            None => {
                if let Some(values) = (self.rules.designation)(name) {
                    self.add_emblem(player, values);
                }
            }
        }
        let about = About {
            player: Some(player),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Takes { name: taken, who } if taken == name && look.whose(ctx, *who, player))
        });
    }

    /// Meld the permanent an ability is on with the card of its pair that is named, when the
    /// ability's controller owns and controls both (701.42): they are exiled, and return as
    /// one permanent showing the melded face, the card of the ability carrying its pair.
    pub(super) fn meld(&mut self, ctx: &Ctx, with: &str, chooser: &mut dyn Chooser) {
        let player = ctx.controller;
        let pair = {
            let look = self.look();
            let yours = |id: &ObjectId| {
                self.object(*id)
                    .is_some_and(|object| object.owner == player)
                    && look.of(*id).is_some_and(|chars| chars.controller == player)
            };
            let melds = self.object(ctx.source).is_some_and(|object| {
                object.zone == Zone::BATTLEFIELD && object.copiable.back_kind == BackKind::Melds
            });
            let other = self.battlefield().iter().copied().find(|id| {
                *id != ctx.source && yours(id) && self.name(*id).as_deref() == Some(with)
            });
            other.filter(|_| melds && yours(&ctx.source))
        };
        let Some(pair) = pair else {
            return;
        };
        let exiled = self.perform_all(
            vec![
                Move::to(ctx.source, Zone::EXILE),
                Move::to(pair, Zone::EXILE),
            ],
            chooser,
        );
        let [Some(one), Some(two)] = exiled[..] else {
            return;
        };
        if !(self.exile().contains(&one) && self.exile().contains(&two)) {
            return;
        }
        let other = self.lift(two).expect("it is in exile");
        let card = other.card.expect("a card is exiled");
        self.object_mut(one).expect("it is in exile").melded = Some((card, other.printed));
        let entering = Move {
            controller: Some(player),
            transformed: true,
            ..Move::to(one, Zone::BATTLEFIELD)
        };
        self.perform(Event::Move(entering), chooser);
    }

    /// A player ventures into the dungeon (701.49).
    pub(crate) fn venture(
        &mut self,
        player: PlayerId,
        dungeons: &[String],
        chooser: &mut dyn Chooser,
    ) {
        let held = self.command().iter().copied().find(|id| {
            self.object(*id)
                .is_some_and(|object| object.owner == player && object.room.is_some())
        });
        if let Some(dungeon) = held {
            let next = self.rooms(dungeon).1;
            if next.is_empty() {
                // From a bottommost room, the dungeon is completed (701.49c).
                self.lift(dungeon);
            } else {
                let options = next.into_iter().map(Choice::Number).collect();
                if let Some(Choice::Number(room)) =
                    self.ask(chooser, player, Asked::Choose, options)
                {
                    self.enter_room(dungeon, room);
                }
                return;
            }
        }
        let options = (0..dungeons.len()).map(|at| Choice::Number(crate::saturate(at)));
        let chosen = self.ask(chooser, player, Asked::Choose, options.collect());
        let named = match chosen {
            Some(Choice::Number(at)) => dungeons.get(at as usize),
            _ => None,
        };
        if let Some(values) = named.and_then(|name| (self.rules.designation)(name)) {
            let dungeon = self.add_emblem(player, values);
            self.enter_room(dungeon, 0);
        }
    }

    /// The room a dungeon's venture marker is in, and the rooms its arrows lead to.
    pub fn rooms(&self, dungeon: ObjectId) -> (Option<u32>, Vec<u32>) {
        let Some(object) = self.object(dungeon) else {
            return (None, Vec::new());
        };
        let next = object
            .printed
            .abilities
            .iter()
            .find_map(|ability| match &**ability {
                Ability::Triggered {
                    when: Trigger::Room { room, next },
                    ..
                } if Some(*room) == object.room => Some(next.clone()),
                _ => None,
            });
        (object.room, next.unwrap_or_default())
    }

    /// Move a dungeon's venture marker into a room, whose ability triggers.
    pub(super) fn enter_room(&mut self, dungeon: ObjectId, room: u32) {
        if let Some(object) = self.object_mut(dungeon) {
            object.room = Some(room);
        }
        self.about_object(dungeon, &|_, ctx, trigger| {
            ctx.source == dungeon
                && matches!(trigger, Trigger::Room { room: entered, .. } if *entered == room)
        });
    }

    /// Leave a shield behind for the rest of the turn.
    pub(super) fn shield(&mut self, ctx: &Ctx, shielded: Shielded, with: Instead) {
        let number = self.tick();
        self.shields.push(Shield {
            number,
            source: ctx.source,
            controller: ctx.controller,
            shielded,
            with,
        });
    }

    /// Attach a permanent to another, or to a player still in the game, if the rules allow
    /// it there.
    pub fn attach(&mut self, what: ObjectId, to: Target) -> bool {
        let there = match to {
            Target::Object(host) => host != what && self.battlefield().contains(&host),
            Target::Player(player) => !self.player(player).lost,
        };
        let allowed = there
            && self.battlefield().contains(&what)
            && (self.rules.allows)(self, Asks::Attach { what, to });
        if allowed {
            let moment = self.tick();
            let object = self.object_mut(what).expect("it is on the battlefield");
            (object.attached_to, object.timestamp) = (Some(to), moment);
        }
        allowed
    }
}
