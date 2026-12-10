//! State-based actions: what the rules do on their own whenever a player would get
//! priority.
//!
//! Every condition is read from one view of the game, and then everything it calls for is
//! done at the same moment: the players who lose lose together, and the permanents that
//! leave the battlefield leave together.

use std::collections::BTreeMap;

use crate::state::State;
use riffle_engine::Word;
use riffle_engine::language::{Ability, Trigger};
use riffle_engine::word;
use riffle_engine::{
    Asked, Asks, Chars, Choice, Chooser, Game, Move, Object, ObjectId, PlayerId, Zone,
};

/// The poison counters a player loses with.
pub const POISON: u32 = 10;
/// The combat damage from one commander a player loses with.
pub const COMMANDER_DAMAGE: u32 = 21;

/// The number of a Saga's last chapter.
fn last_chapter(chars: &Chars) -> u32 {
    let chapter = |ability: &std::sync::Arc<Ability>| match &**ability {
        Ability::Triggered {
            when: Trigger::CountersPut { reaching, .. },
            ..
        } => *reaching,
        _ => None,
    };
    chars
        .abilities
        .iter()
        .filter_map(chapter)
        .max()
        .unwrap_or(0)
}

/// Check the game and do what the rules call for, rule by rule in the order of 704.5.
/// Returns whether anything was done.
pub(crate) fn check(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let losing = losers(game);
    game.lose(&losing, chooser);
    if game.drawn {
        return false;
    }
    let mut did = !losing.is_empty();
    did |= leave_battlefield(game, chooser);
    did |= complete_dungeons(game, chooser);
    did |= crate::day::check(game);
    did |= return_commanders(game, chooser);
    did |= cancel_counters(game);
    did
}

/// The players who lose: with no life left (704.5a), who drew from an empty library
/// (704.5b), with ten poison counters (704.5c), or dealt 21 combat damage by one commander
/// (704.6c).
fn losers(game: &Game) -> Vec<PlayerId> {
    let loses = |seat: &PlayerId| {
        let player = game.player(*seat);
        let poison = player.counters.get(&word!("poison")).copied().unwrap_or(0);
        !player.lost
            && (player.life <= 0
                || player.drew_from_empty
                || poison >= POISON
                || State::of(game).most_commander_damage(*seat) >= COMMANDER_DAMAGE)
    };
    (0..game.players().len()).filter(loses).collect()
}

/// Whether an object is still telling: one of its triggered abilities waits to be put on
/// the stack or is on it.
fn telling(game: &Game, id: ObjectId) -> bool {
    game.waiting.iter().any(|waiting| waiting.source == id)
        || game.stack().iter().any(|on| {
            let spell = game.object(*on).and_then(|object| object.spell.as_ref());
            spell
                .and_then(|spell| spell.ability.as_ref())
                .is_some_and(|(source, _)| *source == id)
        })
}

/// A permanent as the state-based actions see it.
struct Seen<'a> {
    game: &'a Game,
    id: ObjectId,
    object: &'a Object,
    chars: &'a Chars,
}

impl Seen<'_> {
    fn counters(&self, kind: Word) -> u32 {
        self.object.counters.get(&kind).copied().unwrap_or(0)
    }

    fn toughness(&self) -> Option<i32> {
        self.chars
            .toughness
            .filter(|_| self.chars.is(word!("creature")))
    }

    /// A creature with toughness 0 or less (704.5f).
    fn no_toughness(&self) -> bool {
        self.toughness().is_some_and(|toughness| toughness <= 0)
    }

    /// A creature with lethal damage (704.5g), or damage from a source with deathtouch
    /// (704.5h).
    fn lethal_damage(&self) -> bool {
        let damage = self.object.damage;
        self.toughness().is_some_and(|toughness| {
            i64::from(damage) >= i64::from(toughness) || (self.object.deathtouched && damage > 0)
        })
    }

    /// A planeswalker with no loyalty (704.5i).
    fn no_loyalty(&self) -> bool {
        self.chars.is(word!("planeswalker")) && self.counters(word!("loyalty")) == 0
    }

    /// A battle with no defense; a Siege only once its ability for its last counter is done
    /// (704.5v, 704.5w, 310.7).
    fn no_defense(&self) -> bool {
        self.chars.is(word!("battle"))
            && self.counters(word!("defense")) == 0
            && !(self.chars.is_a(word!("siege")) && telling(self.game, self.id))
    }

    /// Whether it is attached to a permanent, or a player, it may be attached to.
    fn fits(&self) -> bool {
        self.object.attached_to.is_some_and(|host| {
            (self.game.rules.allows)(
                self.game,
                Asks::Attach {
                    what: self.id,
                    to: host,
                },
            )
        })
    }

    /// An Aura attached to nothing, or to something it cannot enchant (704.5m).
    fn stray_aura(&self) -> bool {
        self.chars.is_a(word!("aura")) && !self.fits()
    }

    /// Anything else attached to what it may not be attached to (704.5n, 704.5p).
    fn stray_attachment(&self) -> bool {
        self.object.attached_to.is_some() && !self.fits()
    }

    /// A Saga with as many lore counters as its last chapter, none of whose chapter
    /// abilities is waiting or on the stack (704.5s).
    fn told_saga(&self) -> bool {
        self.chars.is_a(word!("saga")) && {
            let chapters = last_chapter(self.chars);
            chapters > 0 && self.counters(word!("lore")) >= chapters && !telling(self.game, self.id)
        }
    }
}

/// Put into the graveyard, destroy, or unattach the permanents the rules call for, all at
/// once. A permanent that leaves is not counted again for the legend or world rules.
fn leave_battlefield(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let derived = game.derived_now();
    let mut buried: Vec<ObjectId> = Vec::new();
    let mut dying: Vec<ObjectId> = Vec::new();
    let mut loose: Vec<ObjectId> = Vec::new();
    let mut legends: BTreeMap<(PlayerId, &str), Vec<ObjectId>> = BTreeMap::new();
    let mut worlds: Vec<(u64, ObjectId)> = Vec::new();
    let mut exempt: Vec<PlayerId> = Vec::new();
    for id in game.battlefield() {
        if let (Some(object), Some(chars)) = (game.object(*id), derived.objects.get(id)) {
            let seen = Seen {
                game,
                id: *id,
                object,
                chars,
            };
            let buries = [
                Seen::no_toughness,
                Seen::no_loyalty,
                Seen::no_defense,
                Seen::stray_aura,
                Seen::told_saga,
            ];
            // State-based actions are checked at once, so a permanent leaving with them still
            // keeps the legend rule off.
            if chars.has_keyword(word!("legend rule doesn't apply")) {
                exempt.push(chars.controller);
            }
            if buries.iter().any(|rule| rule(&seen)) {
                buried.push(*id);
            } else if seen.lethal_damage() {
                dying.push(*id);
            } else {
                if seen.stray_attachment() {
                    loose.push(*id);
                }
                if chars.is_super(word!("legendary")) {
                    legends
                        .entry((chars.controller, &*chars.name))
                        .or_default()
                        .push(*id);
                }
                if chars.is_super(word!("world")) {
                    worlds.push((object.timestamp, *id));
                }
            }
        }
    }
    buried.extend(world_rule(&worlds));
    buried.extend(legend_rule(game, chooser, legends, &exempt));

    let mut moves: Vec<Move> = buried
        .into_iter()
        .map(|id| Move::to(id, Zone::GRAVEYARD))
        .collect();
    moves.extend(game.destroyed(&dying, false, chooser));
    // A creature that regenerated had its damage removed; one that cannot be destroyed
    // keeps its damage and is not looked at again until something changes.
    let moving: Vec<ObjectId> = moves.iter().map(|moved| moved.object).collect();
    let regenerated = |game: &Game, id: &ObjectId| {
        !moving.contains(id) && game.object(*id).is_some_and(|object| object.damage == 0)
    };
    let mut did = !moves.is_empty() || dying.iter().any(|id| regenerated(game, id));
    game.perform_all(moves, chooser);
    for id in loose {
        if let Some(object) = game.object_mut(id) {
            object.attached_to = None;
            did = true;
        }
    }
    did
}

/// Of two or more world permanents only the newest stays, and none stays when several are
/// the newest (704.5k). Returns those put into the graveyard.
fn world_rule(worlds: &[(u64, ObjectId)]) -> Vec<ObjectId> {
    if worlds.len() < 2 {
        return Vec::new();
    }
    let newest = worlds.iter().map(|(since, _)| *since).max();
    let stays = |since: u64| {
        Some(since) == newest && worlds.iter().filter(|(other, _)| *other == since).count() == 1
    };
    worlds
        .iter()
        .filter(|(since, _)| !stays(*since))
        .map(|(_, id)| *id)
        .collect()
}

/// A player who controls two or more legendary permanents with one name keeps one
/// (704.5j), unless the player controls a permanent saying the legend rule doesn't apply to
/// their permanents. Returns those put into the graveyard.
fn legend_rule(
    game: &mut Game,
    chooser: &mut dyn Chooser,
    legends: BTreeMap<(PlayerId, &str), Vec<ObjectId>>,
    exempt: &[PlayerId],
) -> Vec<ObjectId> {
    let mut buried = Vec::new();
    for ((player, _), same) in legends {
        if same.len() > 1 && !exempt.contains(&player) {
            let options = same.iter().copied().map(Choice::Object).collect();
            let kept = match game.ask(chooser, player, Asked::Choose, options) {
                Some(Choice::Object(kept)) => kept,
                _ => same[0],
            };
            buried.extend(same.into_iter().filter(|id| *id != kept));
        }
    }
    buried
}

/// A dungeon whose venture marker is in a bottommost room is completed, once that room's
/// ability is done (704.5t, 309.6).
fn complete_dungeons(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let completed: Vec<ObjectId> = game
        .command()
        .iter()
        .copied()
        .filter(|id| {
            let (room, next) = game.rooms(*id);
            room.is_some() && next.is_empty() && !telling(game, *id)
        })
        .collect();
    for id in &completed {
        game.clear(*id, chooser);
    }
    !completed.is_empty()
}

/// A commander in a graveyard or in exile is put into the command zone (903.9a).
fn return_commanders(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let commander = |id: &ObjectId| {
        let card = game.object(*id).and_then(|object| object.card);
        card.is_some_and(|card| State::of(game).commands(card))
    };
    let astray: Vec<ObjectId> = [Zone::GRAVEYARD, Zone::EXILE]
        .into_iter()
        .flat_map(|zone| game.in_zone(zone))
        .filter(commander)
        .collect();
    for id in &astray {
        game.move_to(*id, Zone::COMMAND, chooser);
    }
    !astray.is_empty()
}

/// A +1/+1 counter and a -1/-1 counter on one permanent remove each other (704.5q).
fn cancel_counters(game: &mut Game) -> bool {
    let kinds = [word!("+1/+1"), word!("-1/-1")];
    let both = |id: &ObjectId| {
        let held = |kind: &Word| {
            let object = game.object(*id);
            object
                .and_then(|object| object.counters.get(kind).copied())
                .unwrap_or(0)
        };
        let both = held(&kinds[0]).min(held(&kinds[1]));
        (both > 0).then_some((*id, both))
    };
    let cancelling: Vec<(ObjectId, u32)> = game.battlefield().iter().filter_map(both).collect();
    for (id, both) in &cancelling {
        let object = game.object_mut(*id).expect("it is on the battlefield");
        for kind in &kinds {
            *object.counters.get_mut(kind).expect("it holds both kinds") -= both;
        }
    }
    !cancelling.is_empty()
}
