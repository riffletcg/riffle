//! The combat phase: declaring attackers and blockers, and combat damage.
//!
//! Each function here is the turn-based action of one step. The steps themselves, and the
//! priority players get in them, are the turn's.

use riffle_engine::{Asked, Chars, Choice, Chooser, Event, Game, ObjectId, PlayerId, Target};

use crate::controlled;
use crate::keywords::{protected, qualities};

/// The creatures that are attacking, in the order they are on the battlefield.
pub fn attackers(game: &Game) -> Vec<ObjectId> {
    let attacking = |id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.attacking.is_some())
    };
    game.battlefield.iter().copied().filter(attacking).collect()
}

/// The creatures blocking an attacker, in the order they are on the battlefield.
pub fn blockers_of(game: &Game, attacker: ObjectId) -> Vec<ObjectId> {
    let blocking = |id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.blocking.contains(&attacker))
    };
    game.battlefield.iter().copied().filter(blocking).collect()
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
            Some(if chars.is("battle") {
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
    for id in &game.battlefield {
        let chars = &game.derived().objects[id];
        let walker = chars.is("planeswalker") && chars.controller != player;
        let battle = chars.is("battle") && protector(game, chars) != player;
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
/// defender that its controller has controlled since the turn began, or that has haste.
pub fn can_attack(game: &Game, id: ObjectId) -> bool {
    let able = |chars: &Chars| chars.is("creature") && !chars.has_keyword("defender");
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
        let vigilant = game.derived().objects[id].has_keyword("vigilance");
        game.set_attacking(*id, Some(*attacked));
        if !vigilant {
            game.tap(*id);
        }
    }
    for (id, _) in &declared {
        game.attacks(*id);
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
    if !defends || !blocks.is("creature") || game.object(blocker).is_none_or(|object| object.tapped)
    {
        return false;
    }
    let both = |word: &str| !attacks.has_keyword(word) || blocks.has_keyword(word);
    let shares = blocks
        .colours
        .iter()
        .any(|colour| attacks.colours.contains(colour));
    let size = |chars: &Chars| chars.power.unwrap_or(0);
    let look = game.look();
    let ctx = riffle_engine::Ctx::of(attacker, attacks.controller);
    let walks = qualities(attacks, "landwalk").any(|land| {
        controlled(game, blocks.controller)
            .into_iter()
            .any(|id| look.matches(&ctx, land, id))
    });
    !attacks.has_keyword("unblockable")
        && !blocks.has_keyword("can't block")
        && (!attacks.has_keyword("flying")
            || blocks.has_keyword("flying")
            || blocks.has_keyword("reach"))
        && both("horsemanship")
        && attacks.has_keyword("shadow") == blocks.has_keyword("shadow")
        && (!attacks.has_keyword("fear")
            || blocks.is("artifact")
            || blocks.colours.contains("black"))
        && (!attacks.has_keyword("intimidate") || blocks.is("artifact") || shares)
        && !(attacks.has_keyword("skulk") && size(blocks) > size(attacks))
        && !walks
        && !protected(game, attacker, blocker)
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
            let mut options = vec![Choice::No];
            let open = attacking
                .iter()
                .filter(|attacker| can_block(game, id, **attacker));
            options.extend(open.map(|attacker| Choice::Object(*attacker)));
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
        .filter(|attacker| game.derived().objects[attacker].has_keyword("menace"))
        .filter(|attacker| alone(&declared, *attacker))
        .collect();
    declared.retain(|(_, attacker)| !menaced.contains(attacker));
    let mut blocked: Vec<ObjectId> = Vec::new();
    for (blocker, attacker) in declared {
        game.set_blocking(blocker, Some(attacker));
        game.blocks(blocker, attacker, !blocked.contains(&attacker));
        blocked.push(attacker);
    }
}

fn strikes_first(chars: &Chars) -> bool {
    chars.has_keyword("first strike") || chars.has_keyword("double strike")
}

/// Whether the combat damage step about to begin is the first of two: a creature in combat
/// has first strike or double strike, and this combat has had no combat damage step yet.
pub fn first_strike_step(game: &Game) -> bool {
    let first = |id: &ObjectId| strikes_first(&game.derived().objects[id]);
    !game.struck_first && fighters(game).iter().any(first)
}

fn fighters(game: &Game) -> Vec<ObjectId> {
    let fights = |id: &ObjectId| {
        game.object(*id)
            .is_some_and(|object| object.attacking.is_some() || !object.blocking.is_empty())
    };
    game.battlefield.iter().copied().filter(fights).collect()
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
        Target::Player(player) => !game.players[*player].lost,
        Target::Object(id) => game.battlefield.contains(id),
    });
    if !object.blocked {
        return attacked
            .map(|attacked| (attacked, power))
            .into_iter()
            .collect();
    }
    let trample = chars.has_keyword("trample");
    let deathtouch = chars.has_keyword("deathtouch");
    let blockers = blockers_of(game, attacker);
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
            match game.ask(chooser, chars.controller, asked, options.collect()) {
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
            !struck || chars.has_keyword("double strike")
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
            let mut still = blocked.filter(|attacker| attackers(game).contains(attacker));
            dealt.extend(
                still
                    .next()
                    .map(|attacker| (*id, Target::Object(attacker), power)),
            );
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
        game.struck_first = true;
        for id in dealers {
            game.set_struck(id, true);
        }
    }
}

/// Combat ends: every creature leaves it.
pub fn end_combat(game: &mut Game) {
    game.struck_first = false;
    for id in game.battlefield.clone() {
        game.leave_combat(id);
        game.set_struck(id, false);
    }
}
