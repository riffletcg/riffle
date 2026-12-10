//! The combat chain: each attack fought through the Layer, Attack, Defend, Reaction,
//! Damage, and Resolution Steps as a chain link, and the Close Step when the chain ends.
//!
//! An attack is a card with the subtype attack, or an ability whose effect is to attack,
//! which stands for the weapon or other object it is on. When every player passes with an
//! attack on top of the stack, the attack is taken off it and put in the queue, which is
//! kept in the arena; a chain link's attack and the cards defending it are in the arena,
//! attacking and blocking, until the chain closes. An attack that leaves the stack with
//! the chain closed, or in the Resolution Step, ends the Layer Step, and the next attack in
//! the queue becomes a chain link; one played as an instant in another step of combat
//! waits in the queue until the active chain link resolves.
//!
//! An attack's target is an attackable object an opponent of its controller controls: their
//! hero, or an ally (1.4.5, 8.2.8). With one such target the attack has it; with more, the
//! attack's controller chooses as the attack becomes attacking, where the rules have them
//! choose as the attack is played.

use riffle_engine::language::{Ability, Effect, Zone};
use riffle_engine::{
    Asked, Chars, Choice, Chooser, Ctx, Event, Game, Move, ObjectId, PlayerId, Target,
};

use crate::resolve_all;
use crate::state::Combat;
use riffle_engine::Word;
use riffle_engine::word;
use riffle_engine::words;

/// The steps of combat in which players get priority, in order, after the Layer Step.
pub const STEPS: [&str; 5] = ["attack", "defend", "reaction", "damage", "resolution"];

/// The attack of the active chain link, while it is attacking.
pub fn attack(game: &Game) -> Option<ObjectId> {
    let active = Combat::of(game).active?;
    let attacking = game.object(active)?.attacking.is_some();
    attacking.then_some(active)
}

/// The attack-target of the active chain link: a player's hero, or an ally.
pub fn target(game: &Game) -> Option<Target> {
    game.object(attack(game)?)?.attacking
}

/// The defending hero's player: the one whose hero or ally the active chain link attacks
/// (7.2.3b, 8.2.8d).
pub fn defender(game: &Game) -> Option<PlayerId> {
    attacked(game, target(game)?)
}

/// The player an attack-target belongs to: the player of a hero, the controller of an ally.
pub(crate) fn attacked(game: &Game, target: Target) -> Option<PlayerId> {
    match target {
        Target::Player(player) => Some(player),
        Target::Object(id) => game.chars(id).map(|chars| chars.controller),
    }
}

/// The cards defending an attack.
pub fn defending(game: &Game, attack: ObjectId) -> Vec<ObjectId> {
    let defends = |id: &&ObjectId| {
        game.object(**id)
            .is_some_and(|object| object.blocking.contains(&attack))
    };
    game.battlefield().iter().filter(defends).copied().collect()
}

/// Whether a card defending came from a hand: every defending card but an equipment or
/// other arena-card, which defends from the arena.
fn from_hand(game: &Game, id: ObjectId) -> bool {
    game.chars(id)
        .is_none_or(|chars| !crate::rules::arena_card(&chars))
}

/// Whether a card is an action card, wherever it is.
fn action(game: &Game, id: ObjectId) -> bool {
    game.look()
        .of(id)
        .is_some_and(|chars| chars.is(word!("action")))
}

/// What a card that would defend is: whether it comes from a hand, and whether it is an
/// action card.
#[derive(Clone, Copy, Debug)]
pub struct Defender {
    pub hand: bool,
    pub action: bool,
}

/// Whether a card may join the cards defending an attack, beside those already defending
/// and those chosen to defend with it. An attack with dominate is defended by at most one
/// card from hand, and one with overpower by at most one action card.
pub fn room(game: &Game, attack: ObjectId, card: Defender, chosen: &[ObjectId]) -> bool {
    let has = |word: Word| {
        game.chars(attack)
            .is_some_and(|chars| chars.has_keyword(word))
    };
    let mut with = defending(game, attack);
    with.extend(chosen);
    let hands = with.iter().filter(|id| from_hand(game, **id)).count();
    let actions = with.iter().filter(|id| action(game, **id)).count();
    let dominated = card.hand && has(word!("dominate")) && hands >= 1;
    let overpowered = card.action && has(word!("overpower")) && actions >= 1;
    !(dominated || overpowered)
}

/// What the attack on top of the stack attacks with, when the top of the stack is an
/// attack: the card itself, or the object an attacking ability is on.
fn attacker(game: &Game, top: ObjectId) -> Option<ObjectId> {
    let object = game.object(top)?;
    match object.spell.as_ref()?.ability.as_ref() {
        Some((source, ability)) => {
            let attacks = matches!(&**ability, Ability::Activated { effects, .. }
                if effects.iter().any(|effect| matches!(effect, Effect::Attack {})));
            attacks.then_some(*source)
        }
        None => game
            .chars(top)
            .filter(|chars| chars.is_a(word!("attack")))
            .map(|_| top),
    }
}

/// Every player has passed in a row with something on the stack.
///
/// An attack goes to the queue. With the chain closed, or in the Resolution Step, the
/// players' round of priority then ends with the Layer Step; in another step of combat
/// the round goes on. A defense reaction's effects happen and it becomes a defending card,
/// or it fails to resolve when it cannot. Anything else resolves, and a card with go again
/// gives its controller an action point after its other effects.
pub(crate) fn resolve(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    let Some(top) = game.stack().last().copied() else {
        return true;
    };
    let Some(chars) = game.chars(top) else {
        return true;
    };
    let controller = chars.controller;
    if let Some(attacker) = attacker(game, top) {
        let joined = if attacker == top {
            let onto = Move {
                controller: Some(controller),
                ..Move::to(top, Zone::BATTLEFIELD)
            };
            game.perform(Event::Move(onto), chooser)
        } else {
            game.clear(top, chooser);
            Some(attacker)
        };
        if let Some(attacker) = joined {
            Combat::of_mut(game).queue.push(attacker);
        }
        if matches!(game.step, "action" | "resolution") {
            game.step = "layer";
            return false;
        }
        return true;
    }
    let card = game
        .object(top)
        .and_then(|object| object.spell.as_ref())
        .is_some_and(|spell| spell.ability.is_none());
    if card && chars.is(word!("defense reaction")) {
        let hand = Defender {
            hand: true,
            action: chars.is(word!("action")),
        };
        let Some(attack) = attack(game).filter(|attack| room(game, *attack, hand, &[])) else {
            game.clear(top, chooser);
            return true;
        };
        let effects = chars.abilities.iter().find_map(|ability| match &**ability {
            Ability::Spell { effects, .. } => Some(effects.clone()),
            _ => None,
        });
        game.run(
            &effects.unwrap_or_default(),
            &Ctx::of(top, controller),
            chooser,
        );
        let onto = Move {
            controller: Some(controller),
            ..Move::to(top, Zone::BATTLEFIELD)
        };
        if let Some(card) = game.perform(Event::Move(onto), chooser) {
            defend(game, attack, &[card]);
        }
        return true;
    }
    let go_again = card && chars.has_keyword(word!("go again"));
    if card && flips(game, top, &chars) {
        let onto = Move {
            controller: Some(controller),
            transformed: true,
            ..Move::to(top, Zone::BATTLEFIELD)
        };
        game.perform(Event::Move(onto), chooser);
    } else {
        game.resolve_top(chooser);
    }
    if go_again {
        gain_action(game, controller);
    }
    true
}

/// The subtypes of a flip-card whose front-face resolves into the arena with its back-face
/// active (8.2.13a, 8.2.14a).
const FLIPS: [&str; 2] = ["invocation", "construct"];

/// Whether a card resolving is a flip-card that enters the arena with its back-face active.
fn flips(game: &Game, id: ObjectId, chars: &Chars) -> bool {
    let back = game
        .object(id)
        .is_some_and(|object| object.printed.back.is_some());
    back && words!(FLIPS).iter().any(|subtype| chars.is_a(*subtype))
}

/// A player gains an action point, which they can only do in their own action phase.
fn gain_action(game: &mut Game, player: PlayerId) {
    if player == game.active && !matches!(game.step, "start" | "end") {
        game.player_mut(player).actions += 1;
    }
}

/// Cards become defending cards together: each is blocking the attack, and abilities that
/// watch for defending trigger.
fn defend(game: &mut Game, attack: ObjectId, cards: &[ObjectId]) {
    let first = defending(game, attack).is_empty();
    for (place, card) in cards.iter().enumerate() {
        game.set_blocking(*card, Some(attack));
        game.blocks(*card, attack, first && place == 0);
    }
}

/// The step of combat after the one that has ended, when every player has passed with the
/// stack empty or an attack has left the stack. Returns whether the action phase goes on.
pub(crate) fn advance(game: &mut Game, chooser: &mut dyn Chooser) -> bool {
    match game.step {
        "layer" => attack_step(game, chooser),
        "attack" => {
            if game.begin("defend", chooser) {
                declare(game, chooser);
            }
        }
        "defend" => {
            game.begin("reaction", chooser);
        }
        "reaction" => {
            if game.begin("damage", chooser) {
                damage(game, chooser);
            }
        }
        "damage" => {
            if game.begin("resolution", chooser) {
                go_again(game);
            }
        }
        "resolution" if !Combat::of(game).queue.is_empty() => attack_step(game, chooser),
        "resolution" => close(game, chooser),
        _ => return false,
    }
    true
}

/// The Attack Step: the next attack in the queue becomes the attack of a new chain link,
/// attacking the hero or an ally of an opponent of its controller, and abilities that
/// watch for attacks trigger. An attack that is gone, or that has nothing to attack, is
/// cleared, and the next in the queue is tried; with none left the chain closes (7.2.2c).
fn attack_step(game: &mut Game, chooser: &mut dyn Chooser) {
    while !Combat::of(game).queue.is_empty() {
        let attacker = Combat::of_mut(game).queue.remove(0);
        let held = Some(attacker)
            .filter(|id| game.battlefield().contains(id))
            .and_then(|id| game.chars(id));
        let Some(chars) = held else {
            continue;
        };
        let targets: Vec<Choice> = attackable(game, chars.controller, attacker)
            .into_iter()
            .map(Choice::Target)
            .collect();
        let target = match targets.as_slice() {
            [] => None,
            [only] => Some(only.clone()),
            _ => game.ask(chooser, chars.controller, Asked::Attack(attacker), targets),
        };
        if let Some(Choice::Target(target)) = target {
            let combat = Combat::of_mut(game);
            combat.chain.push(attacker);
            combat.active = Some(attacker);
            if game.begin("attack", chooser) {
                game.set_attacking(attacker, Some(target));
                game.attacks(attacker);
                return;
            }
            break;
        }
        if !crate::rules::permanent(&chars) {
            game.move_to(attacker, Zone::GRAVEYARD, chooser);
        }
    }
    close(game, chooser);
}

/// What an attack its controller makes may attack: each opponent's hero, and each ally an
/// opponent controls but the attack's own source (1.4.5a).
fn attackable(game: &Game, controller: PlayerId, attacker: ObjectId) -> Vec<Target> {
    let opponents = game.opponents(controller);
    let heroes = opponents
        .iter()
        .filter(|player| crate::hero(game, **player).is_some())
        .map(|player| Target::Player(*player));
    let allies = game.battlefield().iter().copied().filter(|id| {
        *id != attacker
            && crate::rules::living(game, *id)
            && game
                .chars(*id)
                .is_some_and(|chars| opponents.contains(&chars.controller))
    });
    heroes.chain(allies.map(Target::Object)).collect()
}

/// The cards a player may still declare as defending: each card in hand with a defense
/// that is not a defense reaction, and each equipment they control with a defense that is
/// not yet defending, as far as the attack leaves room.
fn declarable(
    game: &Game,
    player: PlayerId,
    attack: ObjectId,
    chosen: &[ObjectId],
) -> Vec<ObjectId> {
    let defends = |id: &ObjectId| {
        let hand = game.player(player).hand.contains(id);
        let card = Defender {
            hand,
            action: action(game, *id),
        };
        game.object(*id).is_some_and(|object| {
            let printed = &object.printed;
            printed.defense.is_some()
                && !printed.types.iter().any(|kind| kind == "defense reaction")
                && !chosen.contains(id)
                && object.blocking.is_empty()
                && room(game, attack, card, chosen)
        })
    };
    let hand = game.player(player).hand.iter().copied();
    let equipped = game.battlefield().iter().copied().filter(|id| {
        game.chars(*id)
            .is_some_and(|chars| chars.is(word!("equipment")) && chars.controller == player)
    });
    hand.chain(equipped).filter(defends).collect()
}

/// The Defend Step's declaration: the defending player chooses cards one at a time, and
/// they become defending together. A player whose ally is attacked declares none (8.2.8d).
fn declare(game: &mut Game, chooser: &mut dyn Chooser) {
    let (Some(attack), Some(Target::Player(player))) = (attack(game), target(game)) else {
        return;
    };
    let mut chosen = Vec::new();
    loop {
        let mut options = vec![Choice::No];
        options.extend(
            declarable(game, player, attack, &chosen)
                .into_iter()
                .map(Choice::Object),
        );
        match game.ask(chooser, player, Asked::Defend(attack), options) {
            Some(Choice::Object(card)) => chosen.push(card),
            _ => break,
        }
    }
    let (held, moved): (Vec<ObjectId>, Vec<ObjectId>) = chosen
        .into_iter()
        .partition(|card| game.battlefield().contains(card));
    let moves = moved
        .iter()
        .map(|card| Move {
            controller: Some(player),
            ..Move::to(*card, Zone::BATTLEFIELD)
        })
        .collect();
    let arrived = game.perform_all(moves, chooser).into_iter().flatten();
    let cards: Vec<ObjectId> = held.into_iter().chain(arrived).collect();
    defend(game, attack, &cards);
}

/// The defense a card adds to the chain link it defends: its defense as effects and
/// counters have modified it, and never less than none.
fn defense(game: &Game, id: ObjectId) -> u32 {
    let defense = game.chars(id).and_then(|chars| chars.defense);
    u32::try_from(defense.unwrap_or(0)).unwrap_or(0)
}

/// An attack's power: its own, and with piercing as much more when an equipment defends
/// it.
pub fn power(game: &Game, attack: ObjectId) -> u32 {
    let power = game.chars(attack).and_then(|chars| chars.power);
    let piercing = crate::rules::keyword(game, attack, "piercing").unwrap_or(0);
    let pierced = defending(game, attack).iter().any(|id| {
        game.chars(*id)
            .is_some_and(|chars| chars.is(word!("equipment")))
    });
    let power = u32::try_from(power.unwrap_or(0)).unwrap_or(0);
    power + if pierced { piercing } else { 0 }
}

/// The Damage Step: an attack with more power than the defense of the cards defending it
/// hits the hero or ally it attacks for the difference. An attack-target that is gone is
/// dealt nothing (7.5.2b).
fn damage(game: &mut Game, chooser: &mut dyn Chooser) {
    let (Some(attack), Some(to)) = (attack(game), target(game)) else {
        return;
    };
    let gone = match to {
        Target::Player(player) => game.player(player).lost,
        Target::Object(id) => !game.battlefield().contains(&id),
    };
    if gone {
        return;
    }
    let power = power(game, attack);
    let total: u32 = defending(game, attack)
        .iter()
        .map(|card| defense(game, *card))
        .sum();
    if power > total {
        let hit = Event::Damage {
            source: attack,
            to,
            amount: power - total,
            combat: true,
            arcane: false,
        };
        game.perform(hit, chooser);
    }
}

/// The Resolution Step begins: an attack with go again gives its controller an action
/// point.
fn go_again(game: &mut Game) {
    let Some(attack) = Combat::of(game).active else {
        return;
    };
    let chars = game.chars(attack).or_else(|| {
        let known = game.last_known.get(&attack)?;
        Some(known.chars.clone())
    });
    if let Some(chars) = chars.filter(|chars| chars.has_keyword(word!("go again"))) {
        gain_action(game, chars.controller);
    }
}

/// Whether an object on the chain stays in the arena as the chain closes: a hero, an
/// equipment, a weapon, or a token; or a permanent that attacked through an ability of its
/// own, such as an ally. A card that defended from a hand, an item or an aura among them,
/// never became a permanent (8.2.4, 8.2.5b), and an attack-card is no permanent.
fn stays(game: &Game, id: ObjectId, chars: &Chars) -> bool {
    let defended = game
        .object(id)
        .is_some_and(|object| !object.blocking.is_empty());
    crate::rules::arena_card(chars)
        || (crate::rules::permanent(chars) && !defended && !chars.is_a(word!("attack")))
}

/// The Close Step: abilities that watch for the chain closing trigger and resolve, an
/// equipment with battleworn or temper that defended gets a -1 defense counter, one with
/// blade break that defended, or with temper and no defense left, is destroyed, the permanents on the chain go
/// back to where they were, everything else on it is cleared, and the action phase goes
/// on.
fn close(game: &mut Game, chooser: &mut dyn Chooser) {
    game.begin("close", chooser);
    let on_chain = |game: &Game| -> Vec<ObjectId> {
        let held = |id: &&ObjectId| {
            game.object(**id).is_some_and(|object| {
                object.attacking.is_some()
                    || !object.blocking.is_empty()
                    || game.chain().contains(id)
                    || Combat::of(game).queue.contains(id)
            })
        };
        game.battlefield().iter().filter(held).copied().collect()
    };
    // The objects on the chain that defended and have the keyword.
    let defended_with = |game: &Game, word: Word| -> Vec<ObjectId> {
        let defended = |id: &ObjectId| {
            game.object(*id)
                .is_some_and(|object| !object.blocking.is_empty())
                && game.chars(*id).is_some_and(|chars| chars.has_keyword(word))
        };
        on_chain(game).into_iter().filter(defended).collect()
    };
    // Battleworn and temper put a -1 defense counter on what defended (8.3.2, 8.3.10).
    let worn = [
        defended_with(game, word!("battleworn")),
        defended_with(game, word!("temper")),
    ]
    .concat();
    for id in worn {
        let event = Event::Counters {
            on: Target::Object(id),
            kind: word!("-1 defense"),
            count: 1,
        };
        game.perform(event, chooser);
    }
    // Blade break destroys what defended, and temper what has no defense left.
    let mut broken = defended_with(game, word!("blade break"));
    let spent = defended_with(game, word!("temper"))
        .into_iter()
        .filter(|id| defense(game, *id) == 0);
    broken.extend(spent);
    game.destroy_all(&broken, false, chooser);
    resolve_all(game, chooser);
    let mut cleared = Vec::new();
    for id in on_chain(game) {
        let stays = game.chars(id).is_some_and(|chars| stays(game, id, &chars));
        if stays {
            game.leave_combat(id);
        } else {
            game.leave_combat(id);
            cleared.push(Move::to(id, Zone::GRAVEYARD));
        }
    }
    game.perform_all(cleared, chooser);
    let held = Combat::of(game);
    if !(held.chain.is_empty() && held.queue.is_empty() && held.active.is_none()) {
        *Combat::of_mut(game) = Combat::default();
    }
    game.step = "action";
}
