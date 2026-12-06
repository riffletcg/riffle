//! State-based actions: what the rules do on their own whenever a player would get
//! priority.
//!
//! Every condition is read from one view of the game, and then everything it calls for is
//! done at the same moment: the players who lose lose together, and the permanents that
//! leave the battlefield leave together.

use std::collections::BTreeMap;

use riffle_engine::language::{Ability, Trigger};
use riffle_engine::{Asked, Asks, Chars, Choice, Chooser, Game, Move, ObjectId, PlayerId, Zone};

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

/// Check the game and do what the rules call for. Returns whether anything was done.
pub(crate) fn check(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let mut did = false;

    // A player with no life left, who drew from an empty library, with ten poison
    // counters, or dealt 21 combat damage by one commander loses.
    let loses = |game: &Game, seat: PlayerId| {
        let player = &game.players[seat];
        let poison = player.counters.get("poison").copied().unwrap_or(0);
        !player.lost
            && (player.life <= 0
                || player.drew_from_empty
                || poison >= POISON
                || player
                    .commander_damage
                    .values()
                    .any(|dealt| *dealt >= COMMANDER_DAMAGE))
    };
    let losing: Vec<PlayerId> = (0..game.players.len())
        .filter(|seat| loses(game, *seat))
        .collect();
    game.lose(&losing, chooser);
    if game.drawn {
        return false;
    }
    did |= !losing.is_empty();

    // An object is still telling when one of its triggered abilities waits to be put on
    // the stack or is on it.
    let telling = |game: &Game, id: ObjectId| {
        game.waiting.iter().any(|waiting| waiting.source == id)
            || game.stack.iter().any(|on| {
                let spell = game.object(*on).and_then(|object| object.spell.as_ref());
                spell
                    .and_then(|spell| spell.ability.as_ref())
                    .is_some_and(|(source, _)| *source == id)
            })
    };

    let derived = game.derived_now();
    let on_battlefield = &game.battlefield;
    let mut buried: Vec<ObjectId> = Vec::new();
    let mut dying: Vec<ObjectId> = Vec::new();
    let mut loose: Vec<ObjectId> = Vec::new();
    let mut legends: BTreeMap<(PlayerId, &str), Vec<ObjectId>> = BTreeMap::new();
    let mut worlds: Vec<(u64, ObjectId)> = Vec::new();
    for id in on_battlefield {
        let (Some(object), Some(chars)) = (game.object(*id), derived.objects.get(id)) else {
            continue;
        };
        let counters = |kind: &str| object.counters.get(kind).copied().unwrap_or(0);
        let toughness = chars.toughness.filter(|_| chars.is("creature"));
        // A creature with no toughness left is put into the graveyard; one with lethal
        // damage, or damage from a source with deathtouch, is destroyed.
        let spent = toughness.is_some_and(|toughness| toughness <= 0);
        let lethal =
            toughness.is_some_and(|toughness| i64::from(object.damage) >= i64::from(toughness));
        let touched = toughness.is_some() && object.deathtouched && object.damage > 0;
        // A planeswalker with no loyalty and a battle with no defense are put into the
        // graveyard, a Siege only once its ability for its last counter is done (310.7).
        let siege = || chars.subtypes.contains("siege") && telling(game, *id);
        let emptied = (chars.is("planeswalker") && counters("loyalty") == 0)
            || (chars.is("battle") && counters("defense") == 0 && !siege());
        // An Aura attached to nothing, or to something it cannot enchant, is put into the
        // graveyard. Anything else attached to what it may not be attached to comes off.
        let fits = object.attached_to.is_some_and(|host| {
            on_battlefield.contains(&host)
                && (game.rules.allows)(
                    game,
                    Asks::Attach {
                        what: *id,
                        to: host,
                    },
                )
        });
        let aura = chars.subtypes.contains("aura");
        // A Saga with as many lore counters as its last chapter, none of whose chapter
        // abilities is waiting or on the stack, is sacrificed.
        let told = chars.subtypes.contains("saga") && {
            let chapters = last_chapter(chars);
            chapters > 0 && counters("lore") >= chapters && !telling(game, *id)
        };
        if spent || emptied || (aura && !fits) || told {
            buried.push(*id);
        } else if lethal || touched {
            dying.push(*id);
        } else {
            if object.attached_to.is_some() && !fits {
                loose.push(*id);
            }
            if chars.supertypes.contains("legendary") {
                legends
                    .entry((chars.controller, &*chars.name))
                    .or_default()
                    .push(*id);
            }
            if chars.supertypes.contains("world") {
                worlds.push((object.timestamp, *id));
            }
        }
    }

    // Of two or more world permanents only the newest stays, and none stays when several
    // are the newest.
    let newest = worlds.iter().map(|(since, _)| *since).max();
    let stays = |since: u64| {
        Some(since) == newest && worlds.iter().filter(|(other, _)| *other == since).count() == 1
    };
    if worlds.len() > 1 {
        buried.extend(
            worlds
                .iter()
                .filter(|(since, _)| !stays(*since))
                .map(|(_, id)| *id),
        );
    }

    // A player who controls two or more legendary permanents with one name keeps one.
    for ((player, _), same) in legends {
        if same.len() > 1 {
            let options = same.iter().copied().map(Choice::Object).collect();
            let kept = match game.ask(chooser, player, Asked::Choose, options) {
                Some(Choice::Object(kept)) => kept,
                _ => same[0],
            };
            buried.extend(same.into_iter().filter(|id| *id != kept));
        }
    }
    let mut moves: Vec<Move> = buried
        .into_iter()
        .map(|id| Move::to(id, Zone::Graveyard))
        .collect();
    let marked = dying.clone();
    moves.extend(game.destroyed(&dying, false, chooser));
    // A creature that regenerated had its damage removed; one that cannot be destroyed
    // keeps its damage and is not looked at again until something changes.
    let moving: Vec<ObjectId> = moves.iter().map(|moved| moved.object).collect();
    let regenerated = |game: &Game, id: &ObjectId| {
        !moving.contains(id) && game.object(*id).is_some_and(|object| object.damage == 0)
    };
    did |= !moves.is_empty() || marked.iter().any(|id| regenerated(game, id));
    game.perform_all(moves, chooser);
    for id in loose {
        if let Some(object) = game.object_mut(id) {
            object.attached_to = None;
            did = true;
        }
    }

    // A dungeon whose venture marker is in a bottommost room is completed, once that room's
    // ability is done (309.6).
    let completed: Vec<ObjectId> = game
        .command
        .iter()
        .copied()
        .filter(|id| {
            let (room, next) = game.rooms(*id);
            room.is_some() && next.is_empty() && !telling(game, *id)
        })
        .collect();
    for id in completed {
        game.clear(id, chooser);
        did = true;
    }

    did |= crate::day::check(game);

    // A commander in a graveyard or in exile is put into the command zone.
    let commander = |id: &ObjectId| {
        let card = game.object(*id).and_then(|object| object.card);
        card.is_some_and(|card| game.commanders.contains_key(&card))
    };
    let elsewhere = [Zone::Graveyard, Zone::Exile]
        .into_iter()
        .flat_map(|zone| game.in_zone(zone));
    let astray: Vec<ObjectId> = elsewhere.filter(commander).collect();
    for id in astray {
        game.move_to(id, Zone::Command, chooser);
        did = true;
    }

    // A +1/+1 counter and a -1/-1 counter on one permanent remove each other.
    let both = |id: &ObjectId| {
        let held = |kind: &str| {
            let object = game.object(*id);
            object
                .and_then(|object| object.counters.get(kind).copied())
                .unwrap_or(0)
        };
        let both = held("+1/+1").min(held("-1/-1"));
        (both > 0).then_some((*id, both))
    };
    let cancelling: Vec<(ObjectId, u32)> = game.battlefield.iter().filter_map(both).collect();
    for (id, both) in cancelling {
        let object = game.object_mut(id).expect("it is on the battlefield");
        for kind in ["+1/+1", "-1/-1"] {
            *object.counters.get_mut(kind).expect("it holds both kinds") -= both;
        }
        did = true;
    }
    did
}
