//! Moving objects between zones, a player leaving the game, and what watches a move.

use std::sync::Arc;

use super::{Move, Moved};
use crate::choice::Chooser;
use crate::derive::{Derived, face};
use crate::eval::{Ctx, Look};
use crate::language::{Modification, Trigger, Zone};
use crate::state::{About, Floating, Game, Known, ObjectId, PlayerId, Target, What};

impl Game {
    /// Move objects together, with no replacement, and let what watches the moves trigger.
    pub(crate) fn relocate_all(&mut self, moves: Vec<Move>) -> Vec<Moved> {
        let before = self.derived_now();
        let watched_before = self.triggering_elsewhere();
        let mut done: Vec<Moved> = Vec::new();
        for moved in moves {
            let Some(old) = self.object(moved.object) else {
                continue;
            };
            let (from, owner) = (old.zone, old.owner);
            let fresh = self.is_held(moved.object);
            let Some(mut lifted) = self.lift(moved.object) else {
                continue;
            };
            // What the object was is kept as it leaves; the new object it becomes keeps none
            // of it.
            if matches!(from, Zone::BATTLEFIELD | Zone::STACK) && !fresh {
                let known = Known {
                    chars: before.objects.get(&lifted.id).cloned().unwrap_or_default(),
                    owner,
                    counters: std::mem::take(&mut lifted.counters),
                    linked: std::mem::take(&mut lifted.linked),
                    spell: lifted.spell.take(),
                    copiable: Arc::clone(face(&lifted)),
                    attached_to: lifted.attached_to,
                    attacking: lifted.attacking,
                    token: lifted.token,
                };
                self.last_known.insert(moved.object, known);
            }
            let melded = lifted.melded.take();
            let changed_hands = lifted.changed_hands;
            // A card cast or played as its other face keeps showing it on the stack and as
            // the permanent it becomes.
            let shown = lifted.transformed
                && matches!(
                    (from, moved.to),
                    (_, Zone::STACK) | (Zone::HAND | Zone::STACK, Zone::BATTLEFIELD)
                );
            // A melded permanent that leaves the battlefield is two cards that go to the same
            // zone (713.8). The second card is seen to arrive there, not to leave, so what
            // watches a permanent leave sees one permanent leave.
            let stays = moved.to == Zone::BATTLEFIELD && !moved.out;
            let apart = melded.as_ref().filter(|_| !stays);
            if let Some((card, printed)) = apart {
                if moved.out {
                    self.left.push(*card);
                } else {
                    let other =
                        self.land_card(owner, *card, Arc::clone(printed), moved.to, moved.bottom);
                    done.push((moved.object, Some(other), None, Some(moved.to)));
                }
            }
            let new = if moved.out {
                self.left.extend(lifted.card);
                None
            } else if fresh {
                Some(self.enter(lifted))
            } else {
                self.land(lifted, moved.to, moved.bottom)
            };
            // A card may be put into any zone with counters, as suspend exiles one.
            if let Some(new) = new.filter(|_| !moved.counters.is_empty() && !fresh) {
                let object = self.object_mut(new).expect("it has just landed");
                object.counters.clone_from(&moved.counters);
            }
            if let Some(new) = new
                && matches!(moved.to, Zone::BATTLEFIELD | Zone::STACK)
            {
                let controller = moved.controller.unwrap_or(owner);
                let hidden = moved
                    .veil
                    .map(|veil| (self.rules.face_down)(veil.face_down));
                let object = self.object_mut(new).expect("it has just landed");
                object.controller = controller;
                object.held_by = controller;
                object.transformed = moved.transformed || shown;
                // A spell that becomes a permanent is still the one its controller has kept.
                object.changed_hands = changed_hands && from == Zone::STACK;
                if let Some(hidden) = hidden {
                    (object.veil, object.face_down, object.copiable) = (moved.veil, true, hidden);
                }
                if moved.to == Zone::BATTLEFIELD {
                    object.tapped = moved.tapped;
                    object.counters = moved.counters;
                    object.attached_to = moved.attach;
                    object.melded = melded;
                    if moved.colour.is_some() {
                        object.rare_mut().colour = moved.colour;
                    }
                    if let Some(copy) = moved.copy {
                        object.copiable = copy;
                    }
                }
            }
            let to = (!moved.out).then_some(moved.to);
            if from == Zone::BATTLEFIELD && to == Some(Zone::GRAVEYARD) && !fresh {
                let name = before
                    .objects
                    .get(&moved.object)
                    .map(|chars| chars.name.to_string());
                self.note(owner, What::ToGraveyard(name.unwrap_or_default()));
            }
            done.push((moved.object, new, (!fresh).then_some(from), to));
        }
        let after = self.derived_now();
        let watched = [watched_before, self.triggering_elsewhere()];
        let left: Vec<ObjectId> = done
            .iter()
            .filter(|(.., from, _)| *from == Some(Zone::BATTLEFIELD))
            .map(|(old, ..)| *old)
            .collect();
        // An attack that has left the battlefield is gone from the combat chain.
        if !left.is_empty() && !self.chain().is_empty() {
            self.keep_in_play();
        }
        for each in &done {
            self.moved([&before, &after], &watched, &left, each);
            let (_, new, _, to) = *each;
            // Counters an object enters with count as put on it.
            let entered = new.filter(|_| to == Some(Zone::BATTLEFIELD));
            let held = entered.and_then(|id| Some((id, self.object(id)?.counters.clone())));
            for (id, (kind, count)) in held
                .iter()
                .flat_map(|(id, held)| held.iter().map(move |c| (*id, c)))
            {
                self.counters_put(Target::Object(id), *kind, *count);
            }
        }
        done
    }

    /// Move one object with no replacement.
    pub(crate) fn relocate(&mut self, moved: Move) -> Option<ObjectId> {
        let done = self.relocate_all(vec![moved]);
        done.first().and_then(|(_, new, ..)| *new)
    }

    /// A player leaves the game. Every object the player owns leaves it, the abilities and
    /// the copies of spells the player has on the stack among them, and every effect of a
    /// spell or ability that gives the player control of an object ends. Whatever the
    /// player still controls then is exiled. An ability the player would control is not
    /// put on the stack.
    pub(crate) fn leaves(&mut self, player: PlayerId, chooser: &mut dyn Chooser) {
        let look = self.look();
        let gives = |effect: &&Floating| {
            let ctx = Ctx::of(effect.source, effect.controller);
            effect.modify.iter().any(|change| {
                matches!(change, Modification::Control(who) if look.player(&ctx, who) == Some(player))
            })
        };
        let ended: Vec<u64> = self
            .effects()
            .iter()
            .filter(gives)
            .map(|effect| effect.timestamp)
            .collect();
        self.end_effects(|effect| ended.contains(&effect.timestamp));
        // A designation the player has goes to the active player as they leave, or to the
        // next player in turn order when the active player is the one leaving (726.4,
        // 727.4).
        let heir = Some(self.active)
            .filter(|seat| *seat != player && !self.player(*seat).lost)
            .unwrap_or_else(|| self.next_player(self.active));
        let designations: Vec<String> = self
            .command()
            .iter()
            .filter_map(|id| self.object(*id))
            .filter(|object| {
                object.owner == player && object.card.is_none() && object.room.is_none()
            })
            .map(|object| object.printed.name.clone())
            .filter(|name| (self.rules.designation)(name).is_some())
            .collect();
        if heir != player {
            for name in designations {
                self.designate(&name, heir);
            }
        }
        let owned = self.objects().filter(|object| object.owner == player);
        let out = owned.map(|object| Move {
            out: true,
            ..Move::to(object.id, object.zone)
        });
        let mut done = self.relocate_all(out.collect());
        let look = self.look();
        let held = |id: &ObjectId| look.of(*id).is_some_and(|chars| chars.controller == player);
        let kept = [self.battlefield(), self.stack()]
            .concat()
            .into_iter()
            .filter(held);
        let exiled = kept.map(|id| Move::to(id, Zone::EXILE)).collect();
        done.extend(self.relocate_all(exiled));
        self.come_back(&done, chooser);
        self.waiting.retain(|trigger| trigger.controller != player);
        self.delayed.retain(|delayed| delayed.controller != player);
        // What was attacking the player is removed from combat.
        let gone = Some(Target::Player(player));
        let attacking = self.battlefield().iter().copied();
        let attacking = attacking.filter(|id| {
            self.object(*id)
                .is_some_and(|object| object.attacking == gone)
        });
        for id in attacking.collect::<Vec<_>>() {
            self.leave_combat(id);
        }
    }

    /// Return the cards that were exiled until an object that has now left the battlefield
    /// left it.
    pub(super) fn come_back(&mut self, done: &[Moved], chooser: &mut dyn Chooser) {
        for (old, _, from, _) in done {
            if *from == Some(Zone::BATTLEFIELD) {
                let mut cards = Vec::new();
                self.returning.retain(|returning| {
                    let ends = returning.source == *old;
                    if ends {
                        cards.extend(&returning.cards);
                    }
                    !ends
                });
                let back = cards.into_iter().filter(|card| self.exile().contains(card));
                let moves = back.map(|card| Move::to(card, Zone::BATTLEFIELD)).collect();
                self.perform_all(moves, chooser);
            }
        }
    }

    /// Let the abilities that watch for a move trigger.
    ///
    /// An ability that watches something leave the battlefield sees the game as it was
    /// just before, so an object sees itself leave and sees what `left` the battlefield
    /// beside it, and an object elsewhere whose ability works from where it is sees it only
    /// if it was there before. Every other ability sees the game as it is after the move,
    /// and an object that has moved to a zone out of view is asked about its own move
    /// there. The characteristics, and the objects elsewhere that watch, are given as they
    /// were before the moves and as they are after.
    pub(super) fn moved(
        &mut self,
        [before, after]: [&Derived; 2],
        [watched_before, watched_after]: &[Vec<ObjectId>; 2],
        left: &[ObjectId],
        &(old, new, from, to): &Moved,
    ) {
        let leaving = from == Some(Zone::BATTLEFIELD);
        let (view, subject, watched) = if leaving {
            (before, old, watched_before)
        } else {
            (after, new.unwrap_or(old), watched_after)
        };
        let mut holders: Vec<ObjectId> = view
            .objects
            .keys()
            .copied()
            .filter(|id| {
                let here = self
                    .object(*id)
                    .is_some_and(|object| object.zone == Zone::BATTLEFIELD);
                here || (leaving && left.contains(id))
            })
            .collect();
        let hidden = !matches!(to, Some(Zone::BATTLEFIELD | Zone::STACK) | None) && !leaving;
        holders.extend(new.filter(|_| hidden));
        let elsewhere: Vec<ObjectId> = watched
            .iter()
            .copied()
            .filter(|id| !holders.contains(id))
            .collect();
        holders.extend(elsewhere);
        let holder = view.objects.get(&subject).map(|chars| chars.controller);
        let about = About {
            object: Some(subject),
            player: holder.or_else(|| self.object(subject).map(|object| object.owner)),
            ..About::default()
        };
        let look = Look::over(self, &view.objects);
        let triggered = self.watching(
            &look,
            &holders,
            about,
            &|look, ctx, trigger| match trigger {
                Trigger::Moves {
                    what,
                    from: left,
                    to: reached,
                } => {
                    left.is_none_or(|zone| Some(zone) == from)
                        && reached.is_none_or(|zone| Some(zone) == to)
                        && look.picks(ctx, what, Target::Object(subject))
                }
                _ => false,
            },
        );
        self.trigger(triggered);
    }
}
