//! The combat phase: declaring attackers and blockers, and combat damage.
//!
//! Each function here is the turn-based action of one step. The steps themselves, and the
//! priority players get in them, are the turn's.

use riffle_engine::{Asked, Chars, Choice, Chooser, Event, Game, ObjectId, PlayerId, Target};

use crate::controlled;
use crate::keywords::{protected, qualities};
use crate::state::State;
use riffle_engine::Word;
use riffle_engine::word;

/// The creatures that are attacking, in the order they are on the battlefield.
pub fn attackers(game: &Game) -> Vec<ObjectId> {
    let attacking = |id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.attacking.is_some())
    };
    game.battlefield()
        .iter()
        .copied()
        .filter(attacking)
        .collect()
}

/// The creatures blocking an attacker, in the order they are on the battlefield.
pub fn blockers_of(game: &Game, attacker: ObjectId) -> Vec<ObjectId> {
    let blocking = |id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.blocking.contains(&attacker))
    };
    game.battlefield()
        .iter()
        .copied()
        .filter(blocking)
        .collect()
}

/// The player who protects a battle: the next opponent of its controller in turn order.
fn protector(game: &Game, battle: &Chars) -> PlayerId {
    game.next_player(battle.controller)
}

/// The player a creature attacking this would deal with as the defending player.
pub fn defending(game: &Game, attacked: Target) -> Option<PlayerId> {
    match attacked {
        Target::Player(player) => Some(player),
        Target::Object(id) => {
            let chars = game.chars(id)?;
            Some(if chars.is(word!("battle")) {
                protector(game, &chars)
            } else {
                chars.controller
            })
        }
    }
}

/// What a player's creatures may attack: each opponent, each planeswalker an opponent
/// controls, and each battle the player does not protect, of those whose defending player
/// is within the player's range of influence (801.3a).
fn attackable(game: &Game, player: PlayerId) -> Vec<Target> {
    let mut found: Vec<Target> = game
        .opponents(player)
        .into_iter()
        .map(Target::Player)
        .collect();
    for id in game.battlefield() {
        let chars = &game.derived().objects[id];
        let walker = chars.is(word!("planeswalker")) && chars.controller != player;
        let battle = chars.is(word!("battle")) && protector(game, chars) != player;
        if walker || battle {
            found.push(Target::Object(*id));
        }
    }
    found.retain(|attacked| {
        defending(game, *attacked).is_some_and(|other| game.in_range(player, other))
    });
    found
}

/// What a creature may attack: a goaded creature attacks if it is able, and attacks a
/// player who did not goad it, or what such a player defends, if it is able (701.15b).
fn choices(game: &Game, id: ObjectId, player: PlayerId) -> Vec<Choice> {
    let goaded = game.object(id).map_or(&[][..], |object| &object.goaded[..]);
    let mut found = attackable(game, player);
    if !goaded.is_empty() {
        let goader = |attacked: &Target| {
            defending(game, *attacked).is_some_and(|other| goaded.contains(&other))
        };
        if found.iter().any(|attacked| !goader(attacked)) {
            found.retain(|attacked| !goader(attacked));
        }
    }
    let mut options: Vec<Choice> = found.into_iter().map(Choice::Target).collect();
    if goaded.is_empty() || options.is_empty() {
        options.push(Choice::No);
    }
    options
}

/// Whether a permanent could be declared as an attacker: an untapped creature without
/// defender, and that no effect says can't attack, that its controller has controlled since
/// the turn began, or that has haste.
pub fn can_attack(game: &Game, id: ObjectId) -> bool {
    let able = |chars: &Chars| {
        chars.is(word!("creature"))
            && !chars.has_keyword(word!("defender"))
            && !chars.has_keyword(word!("can't attack"))
    };
    game.derived().objects.get(&id).is_some_and(able)
        && game.object(id).is_some_and(|object| !object.tapped)
        && !game.sick(id)
}

/// The active player declares attackers: for each creature that could attack, what it
/// attacks or that it does not. The attackers become tapped unless they have vigilance,
/// and abilities that watch a creature attack trigger.
pub fn declare_attackers(game: &mut Game, chooser: &mut dyn Chooser) {
    let active = game.active;
    let mut declared = Vec::new();
    for id in controlled(game, active) {
        if can_attack(game, id) {
            let options = choices(game, id, active);
            if let Some(Choice::Target(attacked)) =
                game.ask(chooser, active, Asked::Attack(id), options)
            {
                declared.push((id, attacked));
            }
        }
    }
    for (id, attacked) in &declared {
        let vigilant = game.derived().objects[id].has_keyword(word!("vigilance"));
        game.set_attacking(*id, Some(*attacked));
        if !vigilant {
            game.tap(*id);
        }
    }
    band(game, &declared, chooser);
    for (id, _) in &declared {
        game.attacks(*id);
    }
}

/// The active player may put attackers in bands: each band is a creature with banding and
/// any number of other attackers with banding, with at most one without it, all attacking
/// the same player or permanent (702.22c).
fn band(game: &mut Game, declared: &[(ObjectId, Target)], chooser: &mut dyn Chooser) {
    let banding =
        |game: &Game, id: &ObjectId| game.derived().objects[id].has_keyword(word!("banding"));
    let free = |game: &Game, id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.rare().band.is_none())
    };
    for (leader, attacked) in declared {
        if banding(game, leader) && free(game, leader) {
            let mut without = 0;
            loop {
                let mut options: Vec<Choice> = declared
                    .iter()
                    .filter(|(id, other)| {
                        id != leader
                            && other == attacked
                            && free(game, id)
                            && (without == 0 || banding(game, id))
                    })
                    .map(|(id, _)| Choice::Object(*id))
                    .collect();
                if options.is_empty() {
                    break;
                }
                options.insert(0, Choice::No);
                let Some(Choice::Object(member)) =
                    game.ask(chooser, game.active, Asked::Choose, options)
                else {
                    break;
                };
                without += usize::from(!banding(game, &member));
                game.set_band(*leader, *leader);
                game.set_band(member, *leader);
            }
        }
    }
}

/// The attackers in the same band as an attacker, the attacker included.
fn band_of(game: &Game, attacker: ObjectId) -> Vec<ObjectId> {
    let band = game.object(attacker).and_then(|object| object.rare().band);
    match band {
        Some(band) => attackers(game)
            .into_iter()
            .filter(|id| {
                game.object(*id)
                    .is_some_and(|object| object.rare().band == Some(band))
            })
            .collect(),
        None => vec![attacker],
    }
}

/// Whether a permanent could block an attacker: an untapped creature, controlled by the
/// attacker's defending player once it attacks, that what the two of them are does not stop.
pub fn can_block(game: &Game, blocker: ObjectId, attacker: ObjectId) -> bool {
    let objects = &game.derived().objects;
    let (Some(blocks), Some(attacks)) = (objects.get(&blocker), objects.get(&attacker)) else {
        return false;
    };
    let attacked = game.object(attacker).and_then(|object| object.attacking);
    let defends =
        attacked.is_none_or(|attacked| defending(game, attacked) == Some(blocks.controller));
    if !defends
        || !blocks.is(word!("creature"))
        || game.object(blocker).is_none_or(|object| object.tapped)
    {
        return false;
    }
    let both = |word: Word| !attacks.has_keyword(word) || blocks.has_keyword(word);
    let shares = blocks
        .colours
        .iter()
        .any(|colour| attacks.colours.contains(colour));
    let size = |chars: &Chars| chars.power.unwrap_or(0);
    let look = game.look();
    let ctx = riffle_engine::Ctx::of(attacker, attacks.controller);
    let walks = qualities(attacks, word!("landwalk")).any(|land| {
        controlled(game, blocks.controller)
            .into_iter()
            .any(|id| look.matches(&ctx, land, id))
    });
    !attacks.has_keyword(word!("unblockable"))
        && !blocks.has_keyword(word!("can't block"))
        && (!attacks.has_keyword(word!("flying"))
            || blocks.has_keyword(word!("flying"))
            || blocks.has_keyword(word!("reach")))
        && both(word!("horsemanship"))
        && attacks.has_keyword(word!("shadow")) == blocks.has_keyword(word!("shadow"))
        && (!attacks.has_keyword(word!("fear"))
            || blocks.is(word!("artifact"))
            || blocks.colours.contains(&word!("black")))
        && (!attacks.has_keyword(word!("intimidate")) || blocks.is(word!("artifact")) || shares)
        && !(attacks.has_keyword(word!("skulk")) && size(blocks) > size(attacks))
        && !walks
        && !protected(game, Target::Object(attacker), blocker)
}

/// Each defending player in turn order declares blockers: for each creature that could block,
/// the attacker it blocks or that it does not block. A creature blocks only what attacks its
/// controller or a permanent its controller defends. A block that leaves a creature with
/// menace blocked by one creature is not made. Abilities that watch a creature block, or
/// become blocked, trigger.
pub fn declare_blockers(game: &mut Game, chooser: &mut dyn Chooser) {
    let attacking = attackers(game);
    let mut declared: Vec<(ObjectId, ObjectId)> = Vec::new();
    for defender in game.opponents(game.active) {
        for id in controlled(game, defender) {
            let open: Vec<ObjectId> = attacking
                .iter()
                .copied()
                .filter(|attacker| can_block(game, id, *attacker))
                .collect();
            // A creature that must block an attacker blocks it if it is able (509.1c).
            let required = game
                .object(id)
                .map_or(&[][..], |object| &object.rare().must_block[..]);
            let must: Vec<ObjectId> = open
                .iter()
                .copied()
                .filter(|attacker| required.contains(attacker))
                .collect();
            let mut options = if must.is_empty() {
                vec![Choice::No]
            } else {
                Vec::new()
            };
            let blockable = if must.is_empty() { open } else { must };
            options.extend(blockable.into_iter().map(Choice::Object));
            if let Some(Choice::Object(attacker)) =
                game.ask(chooser, defender, Asked::Block(id), options)
            {
                declared.push((id, attacker));
            }
        }
    }
    let alone = |declared: &[(ObjectId, ObjectId)], attacker: ObjectId| {
        declared
            .iter()
            .filter(|(_, blocked)| *blocked == attacker)
            .count()
            == 1
    };
    let menaced: Vec<ObjectId> = attacking
        .iter()
        .copied()
        .filter(|attacker| game.derived().objects[attacker].has_keyword(word!("menace")))
        .filter(|attacker| alone(&declared, *attacker))
        .collect();
    declared.retain(|(_, attacker)| !menaced.contains(attacker));
    // A creature that blocks one creature of a band blocks the whole band (702.22h).
    let mut blocked: Vec<ObjectId> = Vec::new();
    for (blocker, attacker) in declared {
        for member in band_of(game, attacker) {
            game.set_blocking(blocker, Some(member));
            game.blocks(blocker, member, !blocked.contains(&member));
            blocked.push(member);
        }
    }
    for attacker in attacking {
        if !blocked.contains(&attacker) {
            game.unblocked(attacker);
        }
    }
}

fn strikes_first(chars: &Chars) -> bool {
    chars.has_keyword(word!("first strike")) || chars.has_keyword(word!("double strike"))
}

/// Whether the combat damage step about to begin is the first of two: a creature in combat
/// has first strike or double strike, and this combat has had no combat damage step yet.
pub fn first_strike_step(game: &Game) -> bool {
    let first = |id: &ObjectId| strikes_first(&game.derived().objects[id]);
    !State::of(game).struck_first && fighters(game).iter().any(first)
}

fn fighters(game: &Game) -> Vec<ObjectId> {
    let fights = |id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.attacking.is_some() || !object.blocking.is_empty())
    };
    game.battlefield().iter().copied().filter(fights).collect()
}

/// The damage that would destroy a creature, from a source with deathtouch or without.
fn lethal(game: &Game, creature: ObjectId, deathtouch: bool) -> u32 {
    let toughness = game.derived().objects[&creature].toughness.unwrap_or(0);
    let marked = game.object(creature).map_or(0, |object| object.damage);
    let left = u32::try_from(toughness).unwrap_or(0).saturating_sub(marked);
    if deathtouch { left.min(1) } else { left }
}

/// The combat damage an attacker assigns: all of it to what it attacks when it is not
/// blocked; divided among its blockers as its controller chooses when it is; and with
/// trample, what is left once each blocker is assigned lethal damage to what it attacks.
fn assign(
    game: &Game,
    attacker: ObjectId,
    power: u32,
    chooser: &mut dyn Chooser,
) -> Vec<(Target, u32)> {
    let chars = &game.derived().objects[&attacker];
    let Some(object) = game.object(attacker) else {
        return Vec::new();
    };
    let attacked = object.attacking.filter(|attacked| match attacked {
        Target::Player(player) => !game.player(*player).lost,
        Target::Object(id) => game.battlefield().contains(id),
    });
    if !object.blocked {
        return attacked
            .map(|attacked| (attacked, power))
            .into_iter()
            .collect();
    }
    let trample = chars.has_keyword(word!("trample"));
    let deathtouch = chars.has_keyword(word!("deathtouch"));
    let blockers = blockers_of(game, attacker);
    // With a creature with banding among the blockers, the defending player divides the
    // attacker's damage (702.22j).
    let banded = blockers
        .iter()
        .find(|id| game.derived().objects[*id].has_keyword(word!("banding")));
    let assigner = banded.map_or(chars.controller, |id| game.derived().objects[id].controller);
    let mut left = power;
    let mut assigned = Vec::new();
    for (place, blocker) in blockers.iter().enumerate() {
        let needed = lethal(game, *blocker, deathtouch).min(left);
        let last = place + 1 == blockers.len();
        let amount = if last && !trample {
            left
        } else {
            // The lethal amount is offered first; with trample no less is offered.
            let fewest = if trample { needed } else { 0 };
            let others = (fewest..=left).filter(|amount| *amount != needed);
            let options = std::iter::once(needed).chain(others).map(Choice::Number);
            let asked = Asked::Assign {
                from: attacker,
                to: Target::Object(*blocker),
            };
            match game.ask(chooser, assigner, asked, options.collect()) {
                Some(Choice::Number(amount)) => amount,
                _ => needed,
            }
        };
        assigned.push((Target::Object(*blocker), amount));
        left -= amount;
    }
    if trample && let Some(attacked) = attacked {
        assigned.push((attacked, left));
    }
    assigned
}

/// The combat damage a blocker assigns: all of it to the attacker it blocks, or divided
/// among those it blocks as its controller chooses (510.1d), or, when a creature it blocks
/// has banding, as the attacking player chooses (702.22k).
fn divide(
    game: &Game,
    blocker: ObjectId,
    blocked: &[ObjectId],
    power: u32,
    chooser: &mut dyn Chooser,
) -> Vec<(Target, u32)> {
    let Some((last, others)) = blocked.split_last() else {
        return Vec::new();
    };
    if others.is_empty() {
        return vec![(Target::Object(*last), power)];
    }
    let objects = &game.derived().objects;
    let banding = blocked
        .iter()
        .any(|id| objects[id].has_keyword(word!("banding")));
    let assigner = if banding {
        game.active
    } else {
        objects[&blocker].controller
    };
    let mut left = power;
    let mut assigned = Vec::new();
    for attacker in others {
        let options = (0..=left).map(Choice::Number).collect();
        let asked = Asked::Assign {
            from: blocker,
            to: Target::Object(*attacker),
        };
        let amount = match game.ask(chooser, assigner, asked, options) {
            Some(Choice::Number(amount)) => amount,
            _ => 0,
        };
        assigned.push((Target::Object(*attacker), amount));
        left -= amount;
    }
    assigned.push((Target::Object(*last), left));
    assigned
}

/// Combat damage: every creature that deals damage in this step assigns it, and all of it
/// is dealt at once. In the first of two steps only creatures with first strike or double
/// strike deal damage; in the second, those that did not and those with double strike.
pub fn combat_damage(game: &mut Game, chooser: &mut dyn Chooser) {
    let first = first_strike_step(game);
    let fighting = fighters(game);
    let deals = |id: &ObjectId| {
        let chars = &game.derived().objects[id];
        let struck = game.object(*id).is_some_and(|object| object.struck);
        if first {
            strikes_first(chars)
        } else {
            !struck || chars.has_keyword(word!("double strike"))
        }
    };
    let dealers: Vec<ObjectId> = fighting.iter().copied().filter(deals).collect();
    let mut dealt: Vec<(ObjectId, Target, u32)> = Vec::new();
    for id in &dealers {
        let power = game.derived().objects[id].power.unwrap_or(0);
        let power = u32::try_from(power).unwrap_or(0);
        let Some(object) = game.object(*id) else {
            continue;
        };
        if object.attacking.is_some() {
            let assigned = assign(game, *id, power, chooser);
            dealt.extend(assigned.into_iter().map(|(to, amount)| (*id, to, amount)));
        } else {
            let blocked = object.blocking.iter().copied();
            let still: Vec<ObjectId> = blocked
                .filter(|attacker| attackers(game).contains(attacker))
                .collect();
            let assigned = divide(game, *id, &still, power, chooser);
            dealt.extend(assigned.into_iter().map(|(to, amount)| (*id, to, amount)));
        }
    }
    for (source, to, amount) in dealt {
        let event = Event::Damage {
            source,
            to,
            amount,
            combat: true,
            arcane: false,
        };
        game.perform(event, chooser);
    }
    if first {
        State::strike_first(game, true);
        for id in dealers {
            game.set_struck(id, true);
        }
    }
}

/// Combat ends: every creature leaves it.
pub fn end_combat(game: &mut Game) {
    State::strike_first(game, false);
    for id in game.battlefield().to_vec() {
        game.leave_combat(id);
        game.set_struck(id, false);
    }
}
