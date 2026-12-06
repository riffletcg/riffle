//! Playing: what a player with priority may do, casting and activating, paying costs, the
//! stack, and resolving what is on it.
//!
//! A spell is cast in the order the rules give: it goes to the stack, its modes, its
//! optional costs, the way its two-way symbols are paid, and its X are chosen, its targets
//! are chosen, its total cost is fixed, mana abilities may be activated, and the cost is
//! paid. If any step cannot be done the whole action is undone, by putting back a copy of
//! the state taken before it began.
//!
//! Three counts bound what the rules allow to go on for ever. A player who has acted
//! [`ACTION_LIMIT`] times in one step may only pass. When [`RESOLUTION_LIMIT`] spells and
//! abilities have resolved in a row with no player acting between them, or state-based
//! actions have been performed that many times without the game coming to rest, the game
//! is a draw, as a loop of mandatory actions is.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::choice::{Asked, Choice, Chooser, Decision};
use crate::derive::{Chars, excepted, face};
use crate::eval::{Ctx, Look, objects};
use crate::event::{Event, Move};
use crate::language::{
    ANY, Ability, Amount, BackKind, Behaviour, Cost, Effect, Give, Instead, Mode, Modification,
    Pick, Selector, StaticEffect, TargetSpec, Trigger, Zone,
};
use crate::mana::{Mana, ManaCost, Pool};
use crate::state::{
    About, Asks, Delayed, Floating, Game, ObjectId, Own, Permit, PlayerId, Returning, Shield,
    Shielded, Spell, Target, Veil, Waiting, What,
};

/// An action that could not be completed. The state is as it was before it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Illegal;

/// The alternative cost of a spell cast without paying its mana cost.
pub const WITHOUT_PAYING: &str = "without paying its mana cost";

/// How often a player may act in one step before only passing is offered.
pub const ACTION_LIMIT: u32 = 300;

/// How many spells and abilities may resolve in a row, with no player acting, before the
/// game is a draw.
pub const RESOLUTION_LIMIT: u32 = 300;

/// The largest value offered for X.
const X_LIMIT: u32 = 30;

/// The mana one object can make by itself: each way, as how it is made and what it adds.
struct Source {
    object: ObjectId,
    /// Whether making the mana uses the object up.
    spent: bool,
    snow: bool,
    ways: Vec<(Making, Mana)>,
}

/// How an object makes mana towards a cost: by its numbered mana ability, or by being
/// given for a spell that may be paid for so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Making {
    Ability(usize),
    Given(Give),
}

/// For each source in the order they are tried, the way it is tapped, if it is.
type Tapping = Vec<Option<(Making, Mana)>>;

/// One way to pay a cost: which way each two-way symbol is paid, the mana that comes to,
/// and the life.
struct Way {
    first: Vec<bool>,
    mana: ManaCost,
    life: u32,
}

/// The parts of a cost paid with objects the payer picks.
#[derive(Clone, Copy)]
enum Given {
    Discard,
    Exile,
    Tap,
    Return,
}

/// Answers the questions a planned mana payment raises, and passes on every other.
struct Planned<'a> {
    kind: usize,
    inner: &'a mut dyn Chooser,
}

impl Chooser for Planned<'_> {
    fn choose(&mut self, game: &Game, decision: &Decision) -> usize {
        match decision.asked {
            Asked::Colour => decision
                .options
                .iter()
                .position(|option| *option == Choice::Mana(self.kind))
                .unwrap_or(0),
            Asked::Mana => 0,
            _ => self.inner.choose(game, decision),
        }
    }
}

impl Game {
    /// Whether an effect now stops spells and abilities that are not mana abilities.
    fn silenced(&self) -> bool {
        self.derived().objects.iter().any(|(id, chars)| {
            let zone = self.object(*id).map(|object| object.zone);
            chars.abilities.iter().any(|ability| {
                matches!(&**ability, Ability::Static { zone: works, effect: StaticEffect::NoSpellsOrAbilities, .. } if Some(*works) == zone)
            })
        })
    }

    /// Whether a creature came under its controller's control since that player's turn
    /// began, and so cannot attack or pay a cost by tapping or untapping.
    pub fn sick(&self, id: ObjectId) -> bool {
        let (Some(object), Some(chars)) = (self.object(id), self.derived().objects.get(&id)) else {
            return false;
        };
        chars.is("creature")
            && !chars.has_keyword("haste")
            && object.control_since > self.players[chars.controller].turn_began
    }

    /// Whether the player could now cast a sorcery: in Flesh and Blood, take an action.
    pub fn own_time(&self, player: PlayerId) -> bool {
        player == self.active && self.stack.is_empty() && (self.rules.main_phase)(self)
    }

    /// Everything the player may do with priority, passing first.
    pub fn actions(&self, player: PlayerId) -> Vec<Choice> {
        let mut options = vec![Choice::Pass];
        if self.players[player].lost {
            return options;
        }
        let look = self.look();
        let silenced = self.silenced();
        let own_time = self.own_time(player);
        let timely = |chars: &Chars| (self.rules.timely)(self, player, chars);
        let zones = [
            Zone::Hand,
            Zone::Graveyard,
            Zone::Exile,
            Zone::Command,
            Zone::Arsenal,
        ];
        for zone in zones {
            let held = self.zone(zone, player).iter().filter(|_| !silenced);
            for card in held.filter(|card| self.object(**card).is_some_and(|c| c.owner == player)) {
                let (Some(object), Some(chars)) = (self.object(*card), look.of(*card)) else {
                    continue;
                };
                // A modal double-faced card, an Adventurer card, and a split card may be played
                // or cast from a hand as their other face or half.
                let other = object.copiable.back.as_ref().filter(|_| {
                    zone == Zone::Hand
                        && matches!(
                            object.copiable.back_kind,
                            BackKind::Modal | BackKind::Adventure | BackKind::Split
                        )
                });
                let other = other.map(|back| Cow::Owned(back.held_by(player)));
                // A split card is cast as one half alone.
                let split = object.copiable.back_kind == BackKind::Split;
                let chars = if split {
                    Cow::Owned(object.copiable.held_by(player))
                } else {
                    chars
                };
                let commander = zone == Zone::Command && self.commander(*card).is_some();
                let permitted = |way: Option<&str>| {
                    object.permit.as_ref().is_some_and(|permit| {
                        permit.way.as_deref() == way && self.turn >= permit.turn
                    })
                };
                let castable = self.rules.hands.contains(&zone) || commander || permitted(None);
                // A split card with fuse may be cast from a hand as both its halves.
                let fused = split && zone == Zone::Hand && chars.has_keyword("fuse") && {
                    let both = crate::derive::base(object);
                    timely(&both) && self.can_cast(player, *card, &both, None)
                };
                if fused {
                    options.push(Choice::Cast {
                        card: *card,
                        alternative: None,
                        back: false,
                        fused: true,
                    });
                }
                for (back, chars) in [(false, Some(chars)), (true, other)] {
                    let Some(chars) = chars else {
                        continue;
                    };
                    if chars.is("land") {
                        if zone == Zone::Hand && own_time && self.players[player].lands_played == 0
                        {
                            options.push(Choice::PlayLand { card: *card, back });
                        }
                    } else {
                        let mut ways: Vec<Option<String>> = Vec::new();
                        if castable && chars.cost.is_some() {
                            ways.push(None);
                        }
                        let named = chars
                            .abilities
                            .iter()
                            .filter_map(|ability| match &**ability {
                                Ability::AlternativeCost {
                                    name,
                                    from,
                                    permitted: needs,
                                    sorcery,
                                    ..
                                } if *from == zone
                                    && (!needs || permitted(Some(name)))
                                    && (!sorcery || own_time) =>
                                {
                                    Some(Some(name.clone()))
                                }
                                _ => None,
                            });
                        ways.extend(named);
                        for alternative in ways {
                            if timely(&self.shown(&chars, alternative.as_deref(), player))
                                && self.can_cast(player, *card, &chars, alternative.as_deref())
                            {
                                options.push(Choice::Cast {
                                    card: *card,
                                    alternative,
                                    back,
                                    fused: false,
                                });
                            }
                        }
                    }
                }
            }
        }
        options.extend(self.abilities(player, silenced));
        options.extend(self.turnings(player));
        options
    }

    /// The characteristics a card is cast with one way: a face-down spell's, when the way
    /// casts it face down, and its own otherwise.
    fn shown<'c>(
        &self,
        chars: &'c Chars,
        alternative: Option<&str>,
        player: PlayerId,
    ) -> Cow<'c, Chars> {
        match face_down(chars, alternative) {
            Some(kind) => Cow::Owned((self.rules.face_down)(kind).held_by(player)),
            None => Cow::Borrowed(chars),
        }
    }

    /// The ways a player may now turn a face-down permanent they control face up.
    fn turnings(&self, player: PlayerId) -> Vec<Choice> {
        let mut options = Vec::new();
        for card in self.battlefield.iter().copied() {
            let held = self
                .derived()
                .objects
                .get(&card)
                .is_some_and(|chars| chars.controller == player);
            if let Some(object) = self.object(card).filter(|_| held) {
                for (mana_cost, cost, _) in self.face_up_costs(object) {
                    let costs = std::slice::from_ref(&cost);
                    if self.can_pay(player, card, None, &self.mana_of(costs), costs) {
                        options.push(Choice::TurnFaceUp { card, mana_cost });
                    }
                }
            }
        }
        options
    }

    /// What a face-down permanent may be turned face up for (116.2b): the cost of an ability
    /// of its own that allows it, as morph's and disguise's do, and, when it was manifested
    /// or cloaked and is a creature card, its mana cost, which is marked.
    fn face_up_costs(&self, object: &crate::state::Object) -> Vec<(bool, Cost, Vec<Effect>)> {
        let Some(veil) = object.veil else {
            return Vec::new();
        };
        let real = object.printed.held_by(object.controller);
        let mut abilities = real.abilities.to_vec();
        (self.rules.keywords)(&real, &mut abilities);
        let mut costs: Vec<(bool, Cost, Vec<Effect>)> = abilities
            .iter()
            .filter_map(|ability| match &**ability {
                Ability::TurnFaceUp { cost, effects } => {
                    Some((false, cost.clone(), effects.clone()))
                }
                _ => None,
            })
            .collect();
        if veil.manifested && real.is("creature") {
            let mana = object.printed.cost.clone().unwrap_or_default();
            costs.push((
                true,
                Cost {
                    mana: Some(mana),
                    ..Cost::default()
                },
                Vec::new(),
            ));
        }
        costs
    }

    /// Turn a face-down permanent face up, paying the cost it is turned up for. It keeps its
    /// timestamp, and abilities that watch for it trigger.
    fn turn_face_up(
        &mut self,
        player: PlayerId,
        card: ObjectId,
        mana_cost: bool,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let object = self.object(card).ok_or(Illegal)?;
        let found = self.face_up_costs(object).into_iter();
        let (_, cost, effects) = found
            .into_iter()
            .find(|(by, ..)| *by == mana_cost)
            .ok_or(Illegal)?;
        let costs = std::slice::from_ref(&cost);
        let base = self.mana_of(costs);
        let (way, _) = self.settle_cost(player, None, &base, costs, card, chooser)?;
        self.pay(player, card, &way.mana, way.life, costs, chooser)?;
        let object = self.object_mut(card).ok_or(Illegal)?;
        (object.veil, object.face_down) = (None, false);
        object.copiable = Arc::clone(&object.printed);
        self.run(&effects, &Ctx::of(card, player), chooser);
        self.about_object(card, &|look, ctx, trigger| {
            matches!(trigger, Trigger::TurnedFaceUp { what } if look.picks(ctx, what, Target::Object(card)))
        });
        Ok(())
    }

    /// The card's number when it is a commander.
    fn commander(&self, id: ObjectId) -> Option<u32> {
        let card = self.object(id)?.card?;
        self.commanders.contains_key(&card).then_some(card)
    }

    /// The abilities a player could activate now: every one, or only the mana abilities.
    fn abilities(&self, player: PlayerId, only_mana: bool) -> Vec<Choice> {
        let look = self.look();
        let own_time = self.own_time(player);
        let mut options = Vec::new();
        let zones = [
            Zone::Hand,
            Zone::Graveyard,
            Zone::Exile,
            Zone::Command,
            Zone::Sideboard,
        ];
        let elsewhere = zones.into_iter().flat_map(|zone| self.zone(zone, player));
        for source in self.battlefield.iter().chain(elsewhere).copied() {
            let (Some(chars), Some(object)) = (look.of(source), self.object(source)) else {
                continue;
            };
            let holds = if object.zone == Zone::Battlefield {
                chars.controller == player
            } else {
                object.owner == player
            };
            for (number, ability) in chars.abilities.iter().enumerate().filter(|_| holds) {
                if let Ability::Activated {
                    cost,
                    targets,
                    zone,
                    sorcery,
                    once_per_turn,
                    condition,
                    ..
                } = &**ability
                    && *zone == object.zone
                    && condition
                        .as_ref()
                        .is_none_or(|condition| look.holds(&Ctx::of(source, player), condition))
                    && (ability.is_mana() || !only_mana)
                    && (own_time || !(*sorcery || cost.loyalty.is_some()))
                    && !((cost.loyalty.is_some() || *once_per_turn) && object.used)
                    && self.players[player].actions >= (self.rules.actions)(&chars, Some(ability))
                {
                    let costs = std::slice::from_ref(cost);
                    if self.can_pay(player, source, None, &self.mana_of(costs), costs)
                        && self.targets_exist(&Ctx::of(source, player), targets)
                    {
                        options.push(Choice::Activate {
                            source,
                            ability: number,
                        });
                    }
                }
            }
        }
        options
    }

    /// Do what a player chose to do with priority.
    pub fn act(
        &mut self,
        player: PlayerId,
        action: &Choice,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let before = self.clone();
        // A card played or cast as its other face shows that face from the start.
        if let Choice::PlayLand { card, back } | Choice::Cast { card, back, .. } = action
            && let Some(object) = self.object_mut(*card)
        {
            object.transformed = *back;
        }
        let done = match action {
            Choice::PlayLand { card, .. } => self.play_land(player, *card, chooser),
            Choice::Cast {
                card,
                alternative,
                fused,
                ..
            } => self.cast(player, *card, alternative.as_deref(), *fused, chooser),
            Choice::Activate { source, ability } => {
                self.activate(player, *source, *ability, chooser)
            }
            Choice::TurnFaceUp { card, mana_cost } => {
                self.turn_face_up(player, *card, *mana_cost, chooser)
            }
            _ => Err(Illegal),
        };
        if done.is_err() {
            *self = before;
        }
        done
    }

    fn play_land(
        &mut self,
        player: PlayerId,
        card: ObjectId,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let name = self.name(card).ok_or(Illegal)?;
        let entering = Move {
            controller: Some(player),
            ..Move::to(card, Zone::Battlefield)
        };
        self.perform(Event::Move(entering), chooser)
            .ok_or(Illegal)?;
        self.players[player].lands_played += 1;
        self.note(player, What::PlayedLand(name));
        Ok(())
    }

    /// The costs of casting a card one way: the alternative when one is named, and every
    /// additional cost that must be paid or, with `chosen`, that the player chose to pay.
    fn costs(
        &self,
        chars: &Chars,
        alternative: Option<&str>,
        chosen: &[String],
    ) -> Option<Vec<Cost>> {
        let named = |wanted: &str| {
            chars.abilities.iter().find_map(|ability| match &**ability {
                Ability::AlternativeCost { name, cost, .. } if name == wanted => Some(cost.clone()),
                _ => None,
            })
        };
        // The printed mana cost is counted with the total; here it is a cost of nothing.
        let mut costs = vec![match alternative {
            Some(WITHOUT_PAYING) => Cost::default(),
            Some(name) => named(name)?,
            None => Cost::default(),
        }];
        for ability in chars.abilities.iter() {
            if let Ability::AdditionalCost {
                name,
                cost,
                optional,
                repeat,
            } = &**ability
            {
                let chose = chosen.iter().filter(|paid| *paid == name).count();
                let times = if *repeat || *optional { chose } else { 1 };
                costs.extend(std::iter::repeat_n(cost.clone(), times));
            }
        }
        Some(costs)
    }

    /// The mana a list of costs asks for in all.
    fn mana_of(&self, costs: &[Cost]) -> ManaCost {
        let parts = costs.iter().filter_map(|cost| cost.mana.as_deref());
        let read = parts.filter_map(|text| ManaCost::parse(text).ok());
        read.fold(ManaCost::default(), |sum, part| sum.plus(&part))
    }

    /// The mana a card costs to cast one way, before anything is chosen: its mana cost or
    /// the alternative, every additional cost, and what a commander costs for each time it
    /// was cast from the command zone before.
    fn base(
        &self,
        card: ObjectId,
        chars: &Chars,
        alternative: Option<&str>,
        costs: &[Cost],
    ) -> ManaCost {
        let printed = match alternative {
            None => chars.cost.clone().unwrap_or_default(),
            Some(_) => ManaCost::default(),
        };
        let mut base = printed.plus(&self.mana_of(costs));
        let from_command = self
            .object(card)
            .is_some_and(|object| object.zone == Zone::Command);
        if let Some(times) = self
            .commander(card)
            .and_then(|card| self.commanders.get(&card))
            && from_command
        {
            base.generic += 2 * times;
        }
        base
    }

    /// A spell's settled cost once every effect that changes costs has been counted.
    fn modified(&self, spell: ObjectId, cost: ManaCost) -> ManaCost {
        let mut total = cost;
        let look = self.look();
        let mut reductions = Vec::new();
        // The spell's own abilities that work from the stack change its cost too, wherever
        // it is as the cost is worked out.
        let own = Some(spell).filter(|spell| !self.battlefield.contains(spell));
        for id in self.battlefield.iter().copied().chain(own) {
            let Some(holder) = look.of(id) else {
                continue;
            };
            let ctx = Ctx::of(id, holder.controller);
            let works = |zone: &Zone| Some(id) != own || *zone == Zone::Stack;
            for ability in holder.abilities.iter() {
                match &**ability {
                    Ability::Static {
                        zone,
                        effect: StaticEffect::CostIncrease { spells, mana },
                        ..
                    } if works(zone) && look.matches(&ctx, spells, spell) => {
                        total = total.plus(&ManaCost::parse(mana).unwrap_or_default());
                    }
                    Ability::Static {
                        zone,
                        effect: StaticEffect::CostReduction { spells, mana, per },
                        ..
                    } if works(zone) && look.matches(&ctx, spells, spell) => {
                        let times = per.as_ref().map_or(1, |per| look.all(&ctx, per).len());
                        let less = ManaCost::parse(mana).unwrap_or_default();
                        reductions.extend(std::iter::repeat_n(less, times));
                    }
                    _ => {}
                }
            }
        }
        reductions
            .iter()
            .fold(total, |total, less| total.less(less))
    }

    /// The ways the player could pay a cost in mana and life with X as given: one for each
    /// payable way of settling its two-way symbols.
    fn payable<'a>(
        &'a self,
        player: PlayerId,
        spell: Option<ObjectId>,
        base: &'a ManaCost,
        x: u32,
        life: u32,
        tapping: Option<ObjectId>,
    ) -> impl DoubleEndedIterator<Item = Way> + 'a {
        let settle = move |first: Vec<bool>| {
            let (cost, more) = base.settled(x, &first);
            let mana = match spell {
                Some(spell) => self.modified(spell, cost),
                None => cost,
            };
            let life = life + more;
            let has = i32::try_from(life).is_ok_and(|life| self.players[player].life >= life);
            let mana_found = self.assigned(player, &mana, tapping, spell).is_some()
                || self.pitched_pays(player, spell, &mana);
            let pays = (life == 0 || has) && mana_found;
            pays.then_some(Way { first, mana, life })
        };
        base.ways().into_iter().filter_map(settle)
    }

    fn can_cast(
        &self,
        player: PlayerId,
        card: ObjectId,
        chars: &Chars,
        alternative: Option<&str>,
    ) -> bool {
        let Some(costs) = self.costs(chars, alternative, &[]) else {
            return false;
        };
        let base = self.base(card, chars, alternative, &costs);
        let ctx = Ctx::of(card, player);
        let chars = &*self.shown(chars, alternative, player);
        let open = spell_modes(chars).is_none_or(|modes| {
            let ready = |mode: &&Mode| self.targets_exist(&ctx, &mode.targets);
            modes.modes.iter().filter(ready).count() >= modes.at_least as usize
        });
        open && self.players[player].actions >= (self.rules.actions)(chars, None)
            && self.can_pay(player, card, Some(card), &base, &costs)
            && spell_steps(chars, &[])
                .iter()
                .all(|(specs, _)| self.targets_exist(&ctx, specs))
    }

    fn targets_exist(&self, ctx: &Ctx, specs: &[TargetSpec]) -> bool {
        let found = |spec: &TargetSpec| spec.optional || !self.legal_targets(ctx, spec).is_empty();
        specs.iter().all(found)
    }

    /// The objects the payer could give for one part of a cost.
    fn givable(&self, ctx: &Ctx, given: Given, pick: &Pick) -> Vec<ObjectId> {
        let look = self.look();
        let player = ctx.controller;
        let owned = |id: &ObjectId| {
            self.object(*id)
                .is_some_and(|object| object.owner == player)
        };
        let held = |id: &ObjectId| look.of(*id).is_some_and(|chars| chars.controller == player);
        let untapped = |id: &ObjectId| self.object(*id).is_some_and(|object| !object.tapped);
        let passes = |id: &ObjectId| look.matches(ctx, &pick.filter, *id);
        match given {
            Given::Discard => {
                let hand = self.players[player].hand.iter().copied();
                hand.filter(passes).collect()
            }
            Given::Exile => {
                let zone = pick.filter.zone.unwrap_or(Zone::Graveyard);
                let cards = self.in_zone(zone);
                cards.filter(|id| owned(id) && passes(id)).collect()
            }
            Given::Tap => {
                let found = self.battlefield.iter().copied();
                found
                    .filter(|id| held(id) && untapped(id) && passes(id))
                    .collect()
            }
            Given::Return => {
                let found = self.battlefield.iter().copied();
                found.filter(|id| held(id) && passes(id)).collect()
            }
        }
    }

    /// Whether a player could pay costs: the mana with what is in the pool and what could
    /// be tapped for, and each other part with what the player has.
    fn can_pay(
        &self,
        player: PlayerId,
        source: ObjectId,
        spell: Option<ObjectId>,
        base: &ManaCost,
        costs: &[Cost],
    ) -> bool {
        let look = self.look();
        let ctx = Ctx::of(source, player);
        let object = self.object(source);
        let tapped = object.is_some_and(|object| object.tapped);
        let ready = !self.sick(source);
        let counters = |kind: &str| {
            let held = object.and_then(|object| object.counters.get(kind).copied());
            held.unwrap_or(0)
        };
        let able = costs.iter().all(|cost| {
            let offering = match &cost.sacrifice {
                Some(Selector::This) | None => true,
                Some(other) => !self.yours(&look, &ctx, other).is_empty(),
            };
            // A spell is on the stack while its costs are paid, so it cannot pay for itself.
            let given = parts(cost).into_iter().all(|(given, pick)| {
                let found = self.givable(&ctx, given, pick).into_iter();
                let found: Vec<ObjectId> = found.filter(|id| Some(*id) != spell).collect();
                match pick.power {
                    Some(power) => self.power_of(&found) >= power,
                    None => found.len() >= pick.count as usize,
                }
            });
            let removes = cost.remove_counters.as_ref();
            (!cost.tap || (!tapped && ready))
                && (!cost.untap || (tapped && ready))
                && offering
                && given
                && removes.is_none_or(|removed| counters(&removed.counter) >= removed.count)
                && cost.loyalty.is_none_or(|change| {
                    change >= 0 || counters("loyalty") >= change.unsigned_abs()
                })
        });
        let tapping = costs.iter().any(|cost| cost.tap).then_some(source);
        let life = costs.iter().map(|cost| cost.life).sum();
        able && self
            .payable(player, spell, base, 0, life, tapping)
            .next()
            .is_some()
    }

    /// The player's own permanents a selector picks out.
    fn yours(&self, look: &Look, ctx: &Ctx, selector: &Selector) -> Vec<ObjectId> {
        let found = objects(look.select(ctx, selector)).into_iter();
        let held = |id: &ObjectId| {
            look.of(*id)
                .is_some_and(|chars| chars.controller == ctx.controller)
        };
        found.filter(held).collect()
    }

    /// The players and objects a target slot may now take.
    pub fn legal_targets(&self, ctx: &Ctx, spec: &TargetSpec) -> Vec<Target> {
        let look = self.look();
        let mut found = Vec::new();
        // Nothing outside the controller's range of influence can be targeted (801.4).
        let reached = |seat: PlayerId| self.in_range(ctx.controller, seat);
        if spec.players {
            let seats = (0..self.players.len()).filter(|seat| !self.players[*seat].lost);
            found.extend(seats.filter(|seat| reached(*seat)).map(Target::Player));
        }
        if let Some(filter) = &spec.objects {
            let open = |id: &ObjectId| {
                let asks = Asks::Target {
                    source: ctx.source,
                    controller: ctx.controller,
                    target: *id,
                };
                look.of(*id).is_none_or(|chars| reached(chars.controller))
                    && (self.rules.allows)(self, asks)
            };
            let found_objects = look.all(ctx, filter).into_iter();
            found.extend(found_objects.filter(open).map(Target::Object));
        }
        found
    }

    /// Choose a target for each slot of the spell or ability `on`, which stands at `ctx`.
    /// A slot that may be left empty takes [`GONE`] when it is.
    fn choose_targets(
        &mut self,
        on: ObjectId,
        ctx: &Ctx,
        specs: &[TargetSpec],
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let mut targets = Vec::new();
        for (slot, spec) in specs.iter().enumerate() {
            let legal = self.legal_targets(ctx, spec).into_iter();
            let open = legal.filter(|target| *target != Target::Object(on));
            let mut options: Vec<Choice> = open.map(Choice::Target).collect();
            if spec.optional {
                options.push(Choice::No);
            }
            let asked = Asked::Target { of: on, slot };
            match self.ask(chooser, ctx.controller, asked, options) {
                Some(Choice::Target(target)) => targets.push(target),
                Some(Choice::No) => targets.push(GONE),
                _ => return Err(Illegal),
            }
        }
        let spell = self.spell_mut(on).ok_or(Illegal)?;
        spell.targets = targets;
        Ok(())
    }

    /// The objects a spell or ability on the stack targets become its targets: abilities
    /// that watch for that trigger.
    fn targeted(&mut self, on: ObjectId, controller: PlayerId) {
        let spell = self.object(on).and_then(|object| object.spell.as_ref());
        let targets = spell.map(|spell| spell.targets.clone()).unwrap_or_default();
        for target in objects(targets) {
            let about = About {
                object: Some(target),
                player: Some(controller),
                source: Some(on),
                amount: 0,
            };
            self.happened(about, &|look, ctx, trigger| match trigger {
                Trigger::Targeted { what, by } => {
                    look.whose(ctx, *by, controller)
                        && look.picks(ctx, what, Target::Object(target))
                }
                _ => false,
            });
        }
    }

    /// Choose how a cost's two-way symbols are paid and its X, among what can be paid.
    fn settle_cost(
        &mut self,
        player: PlayerId,
        spell: Option<ObjectId>,
        base: &ManaCost,
        costs: &[Cost],
        source: ObjectId,
        chooser: &mut dyn Chooser,
    ) -> Result<(Way, u32), Illegal> {
        let tapping = costs.iter().any(|cost| cost.tap).then_some(source);
        let life: u32 = costs.iter().map(|cost| cost.life).sum();
        let mut ways: Vec<Way> = self
            .payable(player, spell, base, 0, life, tapping)
            .collect();
        let options = (0..ways.len())
            .map(|way| Choice::Number(way as u32))
            .collect();
        let Some(Choice::Number(way)) = self.ask(chooser, player, Asked::Way, options) else {
            return Err(Illegal);
        };
        let mut way = ways.swap_remove(way as usize);
        if base.x == 0 {
            return Ok((way, 0));
        }
        let with = |game: &Game, x: u32| {
            let mut found = game.payable(player, spell, base, x, life, tapping);
            found.rfind(|other| other.first == way.first)
        };
        let mut most = 0;
        while most < X_LIMIT && with(self, most + 1).is_some() {
            most += 1;
        }
        let options = (0..=most).rev().map(Choice::Number).collect();
        let Some(Choice::Number(x)) = self.ask(chooser, player, Asked::X, options) else {
            return Err(Illegal);
        };
        if let Some(settled) = with(self, x) {
            way = settled;
        }
        Ok((way, x))
    }

    fn cast(
        &mut self,
        player: PlayerId,
        card: ObjectId,
        alternative: Option<&str>,
        fused: bool,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let chars = match self.object(card) {
            // A split card is cast as the half chosen alone, or fused as both halves.
            Some(object) if fused => Chars {
                controller: player,
                ..crate::derive::base(object)
            },
            Some(object) if object.copiable.back_kind == BackKind::Split => {
                face(object).held_by(player)
            }
            _ => self.chars(card).ok_or(Illegal)?,
        };
        let base_before = |game: &Game, costs: &[Cost]| game.base(card, &chars, alternative, costs);
        let mut paid: Vec<String> = alternative.iter().map(|name| (*name).to_owned()).collect();
        for ability in chars.abilities.iter() {
            if let Ability::AdditionalCost {
                name,
                optional,
                repeat,
                ..
            } = &**ability
            {
                let asked = Asked::Cost(name.clone());
                let yes_or_no = || vec![Choice::Yes, Choice::No];
                if *repeat {
                    // A cost paid any number of times is offered again while one more
                    // payment could be made.
                    for _ in 0..X_LIMIT {
                        let more = [paid.clone(), vec![name.clone()]].concat();
                        let affordable =
                            self.costs(&chars, alternative, &more).is_some_and(|costs| {
                                let base = base_before(self, &costs);
                                self.can_pay(player, card, Some(card), &base, &costs)
                            });
                        if !affordable
                            || self.ask(chooser, player, asked.clone(), yes_or_no())
                                != Some(Choice::Yes)
                        {
                            break;
                        }
                        paid.push(name.clone());
                    }
                } else if !optional
                    || self.ask(chooser, player, asked, yes_or_no()) == Some(Choice::Yes)
                {
                    paid.push(name.clone());
                }
            }
        }
        let costs = self.costs(&chars, alternative, &paid).ok_or(Illegal)?;
        let base = base_before(self, &costs);
        let commander = self
            .commander(card)
            .filter(|_| self.command.contains(&card));
        let veil = face_down(&chars, alternative).map(|face_down| Veil {
            face_down,
            manifested: false,
        });
        let to_stack = Move {
            controller: Some(player),
            veil,
            ..Move::to(card, Zone::Stack)
        };
        let spell = self.relocate(to_stack).ok_or(Illegal)?;
        // A fused spell's characteristics are both halves', so its own are worked out again.
        let on_stack = self
            .object_mut(spell)
            .and_then(|object| object.spell.as_mut());
        on_stack.ok_or(Illegal)?.fused = fused;
        let shown = self.shown(&chars, alternative, player).into_owned();
        let mut chosen: Vec<usize> = Vec::new();
        if let Some(modes) = spell_modes(&shown) {
            let ctx = Ctx::of(spell, player);
            if modes
                .all_with
                .as_ref()
                .is_some_and(|name| paid.contains(name))
            {
                chosen = (0..modes.modes.len()).collect();
            }
            while chosen.len() < modes.at_most as usize {
                let open = (0..modes.modes.len()).filter(|mode| {
                    !chosen.contains(mode) && self.targets_exist(&ctx, &modes.modes[*mode].targets)
                });
                let mut options: Vec<Choice> =
                    open.map(|mode| Choice::Number(mode as u32)).collect();
                if chosen.len() >= modes.at_least as usize {
                    options.push(Choice::No);
                }
                match self.ask(chooser, player, Asked::Mode, options) {
                    Some(Choice::Number(mode)) => chosen.push(mode as usize),
                    Some(Choice::No) => break,
                    _ => return Err(Illegal),
                }
            }

            chosen.sort_unstable();
        }
        let steps = spell_steps(&shown, &chosen).into_iter();
        let wanted: Vec<TargetSpec> = steps.flat_map(|(specs, _)| specs.iter().cloned()).collect();
        let (way, x) = self.settle_cost(player, Some(spell), &base, &costs, spell, chooser)?;
        let on_stack = self.spell_mut(spell).ok_or(Illegal)?;
        (on_stack.paid, on_stack.x, on_stack.modes) = (paid, x, chosen);
        self.choose_targets(spell, &Ctx::of(spell, player), &wanted, chooser)?;
        let spent = self.pay(player, spell, &way.mana, way.life, &costs, chooser)?;
        self.spell_mut(spell).ok_or(Illegal)?.spent = spent;
        self.spend_actions(player, (self.rules.actions)(&shown, None))?;
        if let Some(card) = commander {
            *self.commanders.entry(card).or_default() += 1;
        }
        self.note(player, What::Cast(chars.name.to_string()));
        let about = About {
            object: Some(spell),
            player: Some(player),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| match trigger {
            Trigger::Casts { who, what } => {
                look.whose(ctx, *who, player) && look.matches(ctx, what, spell)
            }
            _ => false,
        });
        self.cast_itself(spell, about);
        self.targeted(spell, player);
        Ok(())
    }

    fn activate(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        number: usize,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let chars = self.chars(source).ok_or(Illegal)?;
        let ability = chars.abilities.get(number).ok_or(Illegal)?;
        let Ability::Activated {
            cost,
            targets,
            effects,
            ..
        } = &**ability
        else {
            return Err(Illegal);
        };
        let costs = std::slice::from_ref(cost);
        let base = self.mana_of(costs);
        let (way, x) = self.settle_cost(player, None, &base, costs, source, chooser)?;
        let special = matches!(&**ability, Ability::Activated { special: true, .. });
        if ability.is_mana() || special {
            // A mana ability does not use the stack: it is paid for and happens at once,
            // and so does an ability that triggers on the mana being made, and so does a
            // special action.
            self.pay(player, source, &way.mana, way.life, costs, chooser)?;
            let ctx = Ctx {
                x,
                ..Ctx::of(source, player)
            };
            self.run(effects, &ctx, chooser);
            if cost.tap && !special {
                self.about_object(source, &|look, ctx, trigger| {
                    matches!(trigger, Trigger::TappedForMana { what } if look.picks(ctx, what, Target::Object(source)))
                });
                self.mana_triggers(chooser);
            }
            return Ok(());
        }
        let on_stack = Spell {
            ability: Some((source, Arc::clone(ability))),
            x,
            ..Spell::default()
        };
        let id = self.add_to_stack(player, on_stack, None);
        let ctx = Ctx {
            x,
            ..Ctx::of(source, player)
        };
        self.choose_targets(id, &ctx, targets, chooser)?;
        self.pay(player, source, &way.mana, way.life, costs, chooser)?;
        self.spend_actions(player, (self.rules.actions)(&chars, Some(ability)))?;
        if cost.loyalty.is_some()
            || matches!(
                &**ability,
                Ability::Activated {
                    once_per_turn: true,
                    ..
                }
            )
        {
            self.set_used(source, true);
        }
        self.targeted(id, player);
        Ok(())
    }

    /// Resolve at once the triggered abilities that are mana abilities.
    fn mana_triggers(&mut self, chooser: &mut dyn Chooser) {
        let waiting = std::mem::take(&mut self.waiting);
        let (mana, rest): (Vec<Waiting>, Vec<Waiting>) = waiting
            .into_iter()
            .partition(|trigger| trigger.ability.is_mana());
        self.waiting = rest;
        for trigger in mana {
            if let Ability::Triggered { effects, .. } = &*trigger.ability {
                let ctx = Ctx {
                    about: trigger.about,
                    ..Ctx::of(trigger.source, trigger.controller)
                };
                self.run(effects, &ctx, chooser);
            }
        }
    }

    /// Have a player pick objects, one at a time, until the count is reached.
    fn pick_some(
        &mut self,
        player: PlayerId,
        asked: &Asked,
        mut from: Vec<ObjectId>,
        count: u32,
        chooser: &mut dyn Chooser,
    ) -> Vec<ObjectId> {
        let mut picked = Vec::new();
        while picked.len() < count as usize && !from.is_empty() {
            let options = from.iter().map(|id| Choice::Object(*id)).collect();
            let chosen = match self.ask(chooser, player, asked.clone(), options) {
                Some(Choice::Object(id)) => id,
                _ => from[0],
            };
            from.retain(|id| *id != chosen);
            picked.push(chosen);
        }
        picked
    }

    /// The total power of creatures, counting none below nothing.
    fn power_of(&self, creatures: &[ObjectId]) -> u32 {
        let power = |id: &ObjectId| self.chars(*id).and_then(|chars| chars.power).unwrap_or(0);
        creatures
            .iter()
            .map(|id| u32::try_from(power(id)).unwrap_or(0))
            .sum()
    }

    /// Have a player pick objects, one at a time, until their total power reaches the
    /// amount.
    fn pick_power(
        &mut self,
        player: PlayerId,
        asked: &Asked,
        mut from: Vec<ObjectId>,
        power: u32,
        chooser: &mut dyn Chooser,
    ) -> Vec<ObjectId> {
        let mut picked = Vec::new();
        while self.power_of(&picked) < power && !from.is_empty() {
            let options = from.iter().map(|id| Choice::Object(*id)).collect();
            let chosen = match self.ask(chooser, player, asked.clone(), options) {
                Some(Choice::Object(id)) => id,
                _ => from[0],
            };
            from.retain(|id| *id != chosen);
            picked.push(chosen);
        }
        picked
    }

    /// Pay costs: tap or untap the source if asked, pay every part that is paid with
    /// objects, give the player the chance to activate mana abilities, then pay the mana
    /// and the life, which is the costs' own life and what their symbols are paid with.
    fn pay(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        mana: &ManaCost,
        life: u32,
        costs: &[Cost],
        chooser: &mut dyn Chooser,
    ) -> Result<Mana, Illegal> {
        let ctx = Ctx::of(source, player);
        for cost in costs.iter().filter(|cost| cost.tap || cost.untap) {
            let tapped = self.object(source).ok_or(Illegal)?.tapped;
            if tapped == cost.tap || self.sick(source) {
                return Err(Illegal);
            }
            if cost.tap {
                self.tap(source);
            } else {
                self.set_tapped(source, false);
            }
        }
        for cost in costs {
            if cost.discard_this {
                self.discard(player, source, chooser);
            }
            if cost.exile_this {
                self.move_to(source, Zone::Exile, chooser);
            }
            for (given, pick) in parts(cost) {
                let from = self.givable(&ctx, given, pick);
                let asked = match given {
                    Given::Discard => Asked::Discard,
                    Given::Exile => Asked::Give("exile"),
                    Given::Tap => Asked::Give("tap"),
                    Given::Return => Asked::Give("return"),
                };
                let picked = match pick.power {
                    Some(power) => self.pick_power(player, &asked, from, power, chooser),
                    None => self.pick_some(player, &asked, from, pick.count, chooser),
                };
                let enough = match pick.power {
                    Some(power) => self.power_of(&picked) >= power,
                    None => picked.len() >= pick.count as usize,
                };
                if !enough {
                    return Err(Illegal);
                }
                for id in picked {
                    match given {
                        Given::Discard => self.discard(player, id, chooser),
                        Given::Exile => drop(self.move_to(id, Zone::Exile, chooser)),
                        Given::Tap => drop(self.tap(id)),
                        Given::Return => drop(self.move_to(id, Zone::Hand, chooser)),
                    }
                }
            }
            let held = |game: &Game, kind: &str| {
                let counters = game.object(source).map(|object| &object.counters);
                counters
                    .and_then(|held| held.get(kind).copied())
                    .unwrap_or(0)
            };
            let mut removed: Vec<(&str, u32)> = Vec::new();
            let mut put: Vec<(&str, u32)> = Vec::new();
            removed.extend(
                cost.remove_counters
                    .as_ref()
                    .map(|c| (c.counter.as_str(), c.count)),
            );
            put.extend(
                cost.put_counters
                    .as_ref()
                    .map(|c| (c.counter.as_str(), c.count)),
            );
            match cost.loyalty {
                Some(change) if change < 0 => removed.push(("loyalty", change.unsigned_abs())),
                Some(change) => put.push(("loyalty", change.unsigned_abs())),
                None => {}
            }
            for (kind, count) in removed {
                let left = held(self, kind).checked_sub(count).ok_or(Illegal)?;
                let object = self.object_mut(source).ok_or(Illegal)?;
                object.counters.insert(kind.to_owned(), left);
                self.counters_removed(Target::Object(source), kind, count);
            }
            for (kind, count) in put {
                let event = Event::Counters {
                    on: Target::Object(source),
                    kind: kind.to_owned(),
                    count,
                };
                self.perform(event, chooser);
            }
        }
        // Mana an object given for the spell makes pays only for generic mana, so it takes
        // that part of the cost off rather than going into the pool (702.51a, 702.66a).
        let mut mana = mana.clone();
        if mana.value() > 0 {
            for _ in 0..ACTION_LIMIT {
                let mut options = vec![Choice::PayAutomatically];
                options.extend(self.abilities(player, true));
                match self.ask(chooser, player, Asked::Mana, options) {
                    Some(Choice::Activate { source, ability }) => {
                        self.activate(player, source, ability, chooser)?
                    }
                    _ => break,
                }
            }
            self.pitch(player, &mana, chooser);
            if self.players[player].mana.pays(&mana).is_none() {
                let spell = self.object(source).filter(|object| {
                    object
                        .spell
                        .as_ref()
                        .is_some_and(|spell| spell.ability.is_none())
                });
                let spell = spell.map(|object| object.id);
                let planned = self.plan(player, &mana, None, spell).ok_or(Illegal)?;
                for (object, making, made) in planned {
                    match making {
                        Making::Ability(number) => {
                            let kind = made.0.iter().position(|count| *count > 0).unwrap_or(0);
                            let mut planned = Planned {
                                kind,
                                inner: chooser,
                            };
                            self.activate(player, object, number, &mut planned)?;
                        }
                        Making::Given(give) => {
                            let given = match give {
                                Give::Tap => self.tap(object),
                                Give::Exile => self.move_to(object, Zone::Exile, chooser).is_some(),
                            };
                            if !given {
                                return Err(Illegal);
                            }
                            if pays_generic(making, &made) {
                                mana.generic = mana.generic.saturating_sub(1);
                            } else {
                                self.players[player].mana.add(&made, false);
                            }
                        }
                    }
                }
            }
        }
        if life > 0 {
            let has = i32::try_from(life).is_ok_and(|life| self.players[player].life >= life);
            if !has {
                return Err(Illegal);
            }
            self.lose_life(player, life);
        }
        for cost in costs {
            let offered = match &cost.sacrifice {
                None => None,
                Some(Selector::This) => Some(source),
                Some(other) => {
                    let yours = self.yours(&self.look(), &ctx, other);
                    let options = yours.into_iter().map(Choice::Object).collect();
                    match self.ask(chooser, player, Asked::Sacrifice, options) {
                        Some(Choice::Object(id)) => Some(id),
                        _ => return Err(Illegal),
                    }
                }
            };
            if let Some(offered) = offered {
                self.object(offered)
                    .filter(|object| object.zone == Zone::Battlefield)
                    .ok_or(Illegal)?;
                self.move_to(offered, Zone::Graveyard, chooser);
            }
        }
        let pool = self.players[player].mana;
        let left = pool.pay(&mana, &mut |held| {
            let options = held.iter().map(|kind| Choice::Mana(*kind)).collect();
            match self.ask(chooser, player, Asked::Spend, options) {
                Some(Choice::Mana(kind)) => held.iter().position(|had| *had == kind).unwrap_or(0),
                _ => 0,
            }
        });
        let left = left.ok_or(Illegal)?;
        self.players[player].mana = left;
        Ok(Mana(std::array::from_fn(|kind| {
            pool.mana.0[kind] - left.mana.0[kind]
        })))
    }

    /// The cards in a player's hand that make mana when given up, other than the one named,
    /// with the mana each makes.
    fn pitchable(&self, player: PlayerId, except: Option<ObjectId>) -> Vec<(ObjectId, u32)> {
        let hand = self.players[player]
            .hand
            .iter()
            .filter(|id| Some(**id) != except);
        let made = |id: &ObjectId| {
            let pitch = face(self.object(*id)?).pitch?;
            (pitch > 0).then_some((*id, pitch))
        };
        hand.filter_map(made).collect()
    }

    /// Whether the player's pool, with the mana every card in hand but the spell would make
    /// when given up, pays a settled cost.
    fn pitched_pays(&self, player: PlayerId, spell: Option<ObjectId>, cost: &ManaCost) -> bool {
        let pitch: u32 = self
            .pitchable(player, spell)
            .iter()
            .map(|(_, made)| made)
            .sum();
        let mut pool = self.players[player].mana;
        pool.add(&Mana::colourless(pitch), false);
        pitch > 0 && pool.pays(cost).is_some()
    }

    /// Give up cards from hand for their mana, one at a time as the player chooses, while
    /// the pool cannot pay the cost and a card is left that makes mana. A card is given up
    /// only for mana the cost needs, so the player stops as soon as the pool pays.
    fn pitch(&mut self, player: PlayerId, cost: &ManaCost, chooser: &mut dyn Chooser) {
        while self.players[player].mana.pays(cost).is_none() {
            let cards = self.pitchable(player, None);
            let options = cards.iter().map(|(id, _)| Choice::Object(*id)).collect();
            let Some(Choice::Object(card)) = self.ask(chooser, player, Asked::Pitch, options)
            else {
                return;
            };
            let made = cards
                .iter()
                .find(|(id, _)| *id == card)
                .map_or(0, |(_, made)| *made);
            if self.move_to(card, Zone::Pitch, chooser).is_some() {
                self.players[player]
                    .mana
                    .add(&Mana::colourless(made), false);
            }
        }
    }

    /// Spend action points on an action, or find the player has too few.
    fn spend_actions(&mut self, player: PlayerId, cost: u32) -> Result<(), Illegal> {
        let points = &mut self.players[player].actions;
        *points = points.checked_sub(cost).ok_or(Illegal)?;
        Ok(())
    }

    /// The objects a player could make mana with at no cost but the object itself: by
    /// tapping it, by sacrificing it, or both, with what tapping it triggers that adds mana
    /// too; and, for a spell that may be paid for so, by giving it.
    fn sources(
        &self,
        player: PlayerId,
        except: Option<ObjectId>,
        spell: Option<ObjectId>,
    ) -> Vec<Source> {
        let look = self.look();
        let mut sources = Vec::new();
        let giving = spell.map(|spell| self.giving(spell)).unwrap_or_default();
        let paying = Ctx::of(spell.unwrap_or(GONE_OBJECT), player);
        let triggers = self.mana_triggers_of(player);
        for id in self.battlefield.iter().filter(|id| Some(**id) != except) {
            let chars = &self.derived().objects[id];
            let untapped = self.object(*id).is_some_and(|object| !object.tapped);
            let ready = untapped && !self.sick(*id);
            if chars.controller == player && untapped {
                let mut ways = Vec::new();
                let mut spent = false;
                for (number, ability) in chars.abilities.iter().enumerate() {
                    if let Ability::Activated { cost, effects, .. } = &**ability
                        && ability.is_mana()
                        && matches!(cost.sacrifice, None | Some(Selector::This))
                        && *cost
                            == (Cost {
                                tap: true,
                                sacrifice: cost.sacrifice.clone(),
                                ..Cost::default()
                            })
                        && ready
                    {
                        let making = Making::Ability(number);
                        let mut add = |made| ways.push((making, made));
                        if made_by(&look, &Ctx::of(*id, player), effects, &mut add) {
                            spent |= cost.sacrifice.is_some();
                        }
                    }
                }
                ways = self.with_triggered(&look, &triggers, *id, ways);
                for (give, filter, colours) in &giving {
                    if *give == Give::Tap && look.matches(&paying, filter, *id) {
                        ways.extend(given_ways(
                            Making::Given(Give::Tap),
                            &chars.colours,
                            *colours,
                        ));
                    }
                }
                if !ways.is_empty() {
                    sources.push(Source {
                        object: *id,
                        spent,
                        snow: chars.supertypes.contains("snow"),
                        ways,
                    });
                }
            }
        }
        for (give, filter, colours) in &giving {
            if *give == Give::Exile {
                let zone = filter.zone.unwrap_or(Zone::Graveyard);
                let owned = self.zone(zone, player).iter().copied();
                let open = |id: &ObjectId| Some(*id) != spell && look.matches(&paying, filter, *id);
                for id in owned.filter(open) {
                    let shown = look.of(id).map(|chars| Arc::clone(&chars.colours));
                    let making = Making::Given(Give::Exile);
                    sources.push(Source {
                        object: id,
                        spent: true,
                        snow: false,
                        ways: given_ways(making, &shown.unwrap_or_default(), *colours),
                    });
                }
            }
        }
        sources
    }

    /// The ways a spell lets objects be given to pay for it, from its own abilities.
    fn giving(&self, spell: ObjectId) -> Vec<(Give, crate::language::Filter, bool)> {
        let Some(chars) = self.look().of(spell) else {
            return Vec::new();
        };
        let found = chars
            .abilities
            .iter()
            .filter_map(|ability| match &**ability {
                Ability::Static {
                    effect:
                        StaticEffect::PaidBy {
                            give,
                            filter,
                            colours,
                        },
                    ..
                } => Some((*give, filter.clone(), *colours)),
                _ => None,
            });
        found.collect()
    }

    /// The player's triggered mana abilities on the battlefield that trigger as a permanent
    /// is tapped for mana, each with the object it is on.
    fn mana_triggers_of(&self, player: PlayerId) -> Vec<(ObjectId, Arc<Ability>)> {
        let mut found = Vec::new();
        for (id, chars) in &self.derived().objects {
            if chars.controller == player && self.battlefield.contains(id) {
                for ability in chars.abilities.iter() {
                    if let Ability::Triggered {
                        when: Trigger::TappedForMana { .. },
                        ..
                    } = &**ability
                        && ability.is_mana()
                    {
                        found.push((*id, Arc::clone(ability)));
                    }
                }
            }
        }
        found
    }

    /// A source's ways with the mana its tapping would trigger added: each triggered mana
    /// ability that would trigger, and does nothing but add mana, adds what it would add as
    /// it resolves to every way of tapping the source for mana, one way for each choice of
    /// colour it gives.
    fn with_triggered(
        &self,
        look: &Look,
        triggers: &[(ObjectId, Arc<Ability>)],
        source: ObjectId,
        ways: Vec<(Making, Mana)>,
    ) -> Vec<(Making, Mana)> {
        let mut ways = ways;
        for (holder, ability) in triggers {
            let controller = look.of(*holder).map_or(0, |chars| chars.controller);
            let about = About {
                object: Some(source),
                player: Some(controller),
                ..About::default()
            };
            let ctx = Ctx {
                about,
                ..Ctx::of(*holder, controller)
            };
            if let Ability::Triggered {
                when: Trigger::TappedForMana { what },
                condition,
                effects,
                ..
            } = &**ability
                && look.picks(&ctx, what, Target::Object(source))
                && condition
                    .as_ref()
                    .is_none_or(|condition| look.holds(&ctx, condition))
            {
                let mut made = Vec::new();
                if made_by(look, &ctx, effects, &mut |more| made.push(more)) {
                    ways = ways
                        .iter()
                        .flat_map(|(making, mana)| {
                            made.iter().map(move |more| {
                                let mut sum = *mana;
                                sum.add(more);
                                (*making, sum)
                            })
                        })
                        .collect();
                }
            }
        }
        ways
    }

    /// A way to pay a settled mana cost: which objects to tap, by which ability, for what.
    ///
    /// Every source is tried at first, since more mana never makes a cost harder to pay;
    /// then the sources the cost can do without are left alone: first those that would be
    /// used up, then those with the most ways to be tapped, so what is kept back is the
    /// most useful.
    fn plan(
        &self,
        player: PlayerId,
        cost: &ManaCost,
        except: Option<ObjectId>,
        spell: Option<ObjectId>,
    ) -> Option<Vec<(ObjectId, Making, Mana)>> {
        let pool = self.players[player].mana;
        let (sources, mut chosen) = self.assigned(player, cost, except, spell)?;
        for at in (0..chosen.len()).rev() {
            let (mut without, mut generic) = (pool, 0);
            for (other, way) in chosen.iter().enumerate() {
                if other != at
                    && let Some((making, made)) = way
                {
                    generic += add_made(&mut without, *making, made, sources[other].snow);
                }
            }
            if pays_with(without, generic, cost) {
                chosen[at] = None;
            }
        }
        let used = sources
            .iter()
            .zip(chosen)
            .filter_map(|(source, way)| way.map(|(number, made)| (source.object, number, made)));
        Some(used.collect())
    }

    /// Whether the player could pay a settled mana cost: the sources, in the order they are
    /// tried, each with the way it would be tapped, if one would be. None are needed when
    /// the pool pays.
    fn assigned(
        &self,
        player: PlayerId,
        cost: &ManaCost,
        except: Option<ObjectId>,
        spell: Option<ObjectId>,
    ) -> Option<(Vec<Source>, Tapping)> {
        let pool = self.players[player].mana;
        if pool.pays(cost).is_some() {
            return Some((Vec::new(), Vec::new()));
        }
        let mut sources = self.sources(player, except, spell);
        sources.sort_by_key(|source| (source.spent, source.ways.len()));
        let best = |source: &Source| source.ways.iter().map(|way| way.1.total()).max();
        let most: u32 = sources.iter().filter_map(best).sum();
        if pool.total() + most < cost.value() {
            return None;
        }
        let chosen = assign(pool, 0, &sources, cost)?;
        Some((sources, chosen))
    }

    /// Give each player priority in turn until all pass in a row with nothing on the
    /// stack; when all pass with something on it, its top object resolves. Priority that
    /// would go to a player who has left the game goes to the next player in turn order.
    pub fn run_priority(&mut self, chooser: &mut dyn Chooser) {
        self.priority_from(self.active, 0, chooser);
    }

    /// Go on with the players' priority in a step from where it is: `holder` has it, and
    /// `passed` players in a row have passed before them.
    pub fn priority_from(&mut self, holder: PlayerId, passed: usize, chooser: &mut dyn Chooser) {
        let (mut holder, mut passed) = (holder, passed);
        loop {
            self.settle(chooser);
            if self.over() {
                return;
            }
            if self.players[holder].lost {
                holder = self.next_player(holder);
            }
            let options = if self.acted < ACTION_LIMIT {
                self.actions(holder)
            } else {
                vec![Choice::Pass]
            };
            self.priority = (holder, passed);
            let action = self.ask(chooser, holder, Asked::Priority, options);
            let acted = match action {
                Some(Choice::Pass) | None => false,
                Some(action) => self.act(holder, &action, chooser).is_ok(),
            };
            if acted {
                (passed, self.resolved) = (0, 0);
                self.acted += 1;
                continue;
            }
            passed += 1;
            if passed < self.players_in_order().len() {
                holder = self.next_player(holder);
            } else if self.stack.is_empty() {
                return;
            } else {
                let goes_on = (self.rules.resolve)(self, chooser);
                self.resolved += 1;
                if self.resolved > RESOLUTION_LIMIT {
                    self.draw_game();
                    return;
                }
                if !goes_on {
                    return;
                }
                passed = 0;
                holder = self.active;
            }
        }
    }

    /// Bring the game to where a player may get priority: note who controls what, perform
    /// state-based actions until none is left, and put triggered abilities on the stack,
    /// again and again until there is nothing more to do. The active player's abilities
    /// go on the stack first, then each other player's in turn order, each player choosing
    /// the order of their own.
    pub fn settle(&mut self, chooser: &mut dyn Chooser) {
        let mut rounds = 0;
        loop {
            self.note_control();
            while (self.rules.state_based_actions)(self, chooser) {
                self.note_control();
                rounds += 1;
                if rounds > RESOLUTION_LIMIT {
                    self.draw_game();
                    return;
                }
            }
            if self.waiting.is_empty() || self.over() {
                return;
            }
            let waiting = std::mem::take(&mut self.waiting);
            for player in self.players_in_order() {
                let own = waiting
                    .iter()
                    .filter(|trigger| trigger.controller == player);
                let mut own: Vec<&Waiting> = own.collect();
                while !own.is_empty() {
                    let sources = own.iter().map(|trigger| Choice::Object(trigger.source));
                    let chosen = self.ask(chooser, player, Asked::Order, sources.collect());
                    let named = |trigger: &&Waiting| Some(Choice::Object(trigger.source)) == chosen;
                    let trigger = own.remove(own.iter().position(named).unwrap_or(0));
                    self.put_trigger(trigger, chooser);
                }
            }
        }
    }

    fn put_trigger(&mut self, trigger: &Waiting, chooser: &mut dyn Chooser) {
        let Ability::Triggered { targets, .. } = &*trigger.ability else {
            return;
        };
        let (paid, x) = self.cast_with(trigger.source);
        let paid = paid.to_vec();
        let (carried, x) = match &trigger.carried {
            Some((targets, x)) => (Some(targets.clone()), *x),
            None => (None, x),
        };
        let on_stack = Spell {
            ability: Some((trigger.source, Arc::clone(&trigger.ability))),
            about: trigger.about,
            x,
            carried: carried.is_some(),
            targets: carried.clone().unwrap_or_default(),
            paid: paid.clone(),
            ..Spell::default()
        };
        let id = self.add_to_stack(trigger.controller, on_stack, None);
        let ctx = Ctx {
            about: trigger.about,
            paid: &paid,
            x,
            ..Ctx::of(trigger.source, trigger.controller)
        };
        // An ability with no legal target for a slot is removed from the stack.
        if carried.is_none() && self.choose_targets(id, &ctx, targets, chooser).is_err() {
            self.lift(id);
        } else {
            self.targeted(id, trigger.controller);
        }
    }

    /// Record a change of controller, which is when a creature's wait to attack begins and
    /// when it leaves combat.
    fn note_control(&mut self) {
        let changed: Vec<(ObjectId, PlayerId)> = self
            .battlefield
            .iter()
            .filter_map(|id| {
                let now = self.derived().objects.get(id)?.controller;
                (self.object(*id)?.held_by != now).then_some((*id, now))
            })
            .collect();
        for (id, now) in changed {
            let moment = self.tick();
            if let Some(object) = self.object_mut(id) {
                (object.held_by, object.control_since) = (now, moment);
                object.changed_hands = true;
            }
            self.leave_combat(id);
        }
    }

    /// Resolve the top object of the stack.
    pub fn resolve_top(&mut self, chooser: &mut dyn Chooser) {
        let Some(id) = self.stack.last().copied() else {
            return;
        };
        let (Some(object), Some(chars)) = (self.object(id), self.chars(id)) else {
            return;
        };
        let spell = object.spell.clone().unwrap_or_default();
        let controller = chars.controller;
        // Each part is its targets and its effects; a part's effects count its own targets.
        let mut parts: Vec<(Vec<TargetSpec>, Vec<Effect>)> = Vec::new();
        let mut condition = None;
        let source = match &spell.ability {
            Some((source, ability)) => {
                match &**ability {
                    Ability::Activated {
                        targets, effects, ..
                    } => parts.push((targets.clone(), effects.clone())),
                    Ability::Triggered {
                        targets,
                        effects,
                        condition: holds,
                        ..
                    } => {
                        parts.push((targets.clone(), effects.clone()));
                        condition = holds.clone();
                    }
                    _ => {}
                }
                *source
            }
            None => {
                let steps = spell_steps(&chars, &spell.modes).into_iter();
                parts = steps
                    .map(|(specs, effects)| (specs.to_vec(), effects.to_vec()))
                    .collect();
                id
            }
        };
        // A target that is no longer legal is left out; a spell or ability whose every
        // target has become illegal does nothing. Targets carried from the ability that
        // made a delayed one are kept as they are.
        let look_ctx = Ctx {
            about: spell.about,
            paid: &spell.paid,
            x: spell.x,
            ..Ctx::of(source, controller)
        };
        let specs = parts.iter().flat_map(|(specs, _)| specs);
        let still: Vec<bool> = specs
            .zip(&spell.targets)
            .map(|(spec, target)| self.legal_targets(&look_ctx, spec).contains(target))
            .collect();
        let chosen = spell
            .targets
            .iter()
            .filter(|target| **target != GONE)
            .count();
        let fizzled = !spell.carried && chosen > 0 && still.iter().all(|legal| !legal);
        let kept: Vec<Target> = if spell.carried {
            spell.targets.clone()
        } else {
            let judged = spell.targets.iter().zip(&still);
            judged
                .map(|(target, legal)| if *legal { *target } else { GONE })
                .collect()
        };
        let holds = condition.as_ref().is_none_or(|condition| {
            let ctx = Ctx {
                targets: &kept,
                ..look_ctx
            };
            self.look().holds(&ctx, condition)
        });
        let run = |game: &mut Game, chooser: &mut dyn Chooser| {
            let mut from = 0;
            for (specs, effects) in &parts {
                let count = if spell.carried {
                    kept.len()
                } else {
                    specs.len()
                };
                let ctx = Ctx {
                    targets: kept.get(from..from + count).unwrap_or(&[]),
                    ..look_ctx
                };
                game.run(effects, &ctx, chooser);
                from += count;
            }
        };
        self.note(controller, What::Resolved(chars.name.to_string()));
        if spell.ability.is_some() {
            self.lift(id);
            if holds && !fizzled {
                run(self, chooser);
            }
        } else if (self.rules.permanent)(&chars) && !fizzled && !spell.copy {
            let enchants = chars
                .abilities
                .iter()
                .any(|ability| matches!(&**ability, Ability::Enchant { .. }));
            let attach = kept.first().and_then(|target| target.object());
            let entering = Move {
                controller: Some(controller),
                attach: attach.filter(|_| enchants),
                veil: self.object(id).and_then(|object| object.veil),
                ..Move::to(id, Zone::Battlefield)
            };
            self.perform(Event::Move(entering), chooser);
        } else {
            let adventure = self.object(id).is_some_and(|object| {
                object.transformed && object.copiable.back_kind == BackKind::Adventure
            });
            self.resolving = Some(id);
            if !fizzled {
                run(self, chooser);
            }
            if self.stack.contains(&id) {
                if spell.copy {
                    self.lift(id);
                } else if adventure && !fizzled {
                    // An Adventure that resolves is exiled, and its owner may later cast the
                    // card from exile as what it is elsewhere.
                    let exiled = self.move_to(id, Zone::Exile, chooser);
                    let turn = self.turn;
                    if let Some(object) = exiled.and_then(|exiled| self.object_mut(exiled)) {
                        object.permit = Some(Permit { way: None, turn });
                    }
                } else {
                    self.move_to(id, Zone::Graveyard, chooser);
                }
            }
            self.resolving = None;
        }
    }

    /// A step or phase begins, unless an effect skips it: abilities that watch for it
    /// trigger. Returns whether it began.
    pub fn begin(&mut self, step: &'static str, chooser: &mut dyn Chooser) -> bool {
        (self.step, self.acted, self.resolved) = (step, 0, 0);
        if !self.happens(Event::Begin { step }, chooser) {
            return false;
        }
        let active = self.active;
        let about = About {
            player: Some(active),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| match trigger {
            Trigger::Begins { step: named, whose } => {
                named == step && look.whose(ctx, *whose, active)
            }
            _ => false,
        });
        true
    }

    /// A creature attacks: abilities that watch for it trigger.
    pub fn attacks(&mut self, attacker: ObjectId) {
        self.about_object(attacker, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Attacks { what } if look.picks(ctx, what, Target::Object(attacker)))
        });
    }

    /// A creature blocks an attacker, and the attacker becomes blocked if it was not:
    /// abilities that watch for either trigger.
    pub fn blocks(&mut self, blocker: ObjectId, attacker: ObjectId, first: bool) {
        let about = About {
            object: Some(blocker),
            source: Some(attacker),
            ..About::default()
        };
        self.happened(about, &|look, ctx, trigger| {
            matches!(trigger, Trigger::Blocks { what } if look.picks(ctx, what, Target::Object(blocker)))
        });
        if first {
            let about = About {
                object: Some(attacker),
                source: Some(blocker),
                ..About::default()
            };
            self.happened(about, &|look, ctx, trigger| {
                matches!(trigger, Trigger::Blocked { what } if look.picks(ctx, what, Target::Object(attacker)))
            });
        }
    }

    /// A player draws a card, or is marked as having tried to draw from an empty library.
    pub fn draw(&mut self, player: PlayerId, chooser: &mut dyn Chooser) {
        self.perform(Event::Draw { player }, chooser);
    }

    /// Destroy permanents at the same moment: each that can be destroyed, and that nothing
    /// regenerates or otherwise saves, goes to its owner's graveyard.
    pub fn destroy_all(
        &mut self,
        permanents: &[ObjectId],
        no_regeneration: bool,
        chooser: &mut dyn Chooser,
    ) {
        let moves = self.destroyed(permanents, no_regeneration, chooser);
        self.perform_all(moves, chooser);
    }

    /// The moves that destroying permanents comes to, once what cannot be destroyed and
    /// what is regenerated or otherwise saved has been left out.
    pub fn destroyed(
        &mut self,
        permanents: &[ObjectId],
        no_regeneration: bool,
        chooser: &mut dyn Chooser,
    ) -> Vec<Move> {
        let mut moves = Vec::new();
        for object in permanents {
            let event = Event::Destroy {
                object: *object,
                no_regeneration,
            };
            if self.battlefield.contains(object)
                && (self.rules.allows)(self, Asks::Destroy(*object))
                && self.happens(event, chooser)
            {
                moves.push(Move::to(*object, Zone::Graveyard));
            }
        }
        moves
    }

    /// The players and objects a selector picks out for an effect, the controller choosing
    /// where the selector says to choose one.
    fn pick(&self, ctx: &Ctx, selector: &Selector, chooser: &mut dyn Chooser) -> Vec<Target> {
        let found = self.look().select(ctx, selector);
        if !matches!(selector, Selector::Choose(_)) {
            return found.into_iter().filter(|target| *target != GONE).collect();
        }
        let options = objects(found).into_iter().map(Choice::Object);
        match self.ask(chooser, ctx.controller, Asked::Choose, options.collect()) {
            Some(Choice::Object(id)) => vec![Target::Object(id)],
            _ => Vec::new(),
        }
    }

    /// Offer a player a cost, named as the question names it: if they can pay it and
    /// choose to, they pay it. Returns whether it was paid.
    pub fn offer(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        cost: &Cost,
        named: &str,
        chooser: &mut dyn Chooser,
    ) -> bool {
        let costs = std::slice::from_ref(cost);
        let base = self.mana_of(costs);
        let asked = Asked::Cost(named.to_owned());
        let options = vec![Choice::Yes, Choice::No];
        if !self.can_pay(player, source, None, &base, costs)
            || self.ask(chooser, player, asked, options) != Some(Choice::Yes)
        {
            return false;
        }
        let before = self.clone();
        let paid = self
            .settle_cost(player, None, &base, costs, source, chooser)
            .and_then(|(way, _)| self.pay(player, source, &way.mana, way.life, costs, chooser))
            .map(drop);
        if paid.is_err() {
            *self = before;
        }
        paid.is_ok()
    }

    /// Do the effects of a resolving spell or ability, in order.
    pub fn run(&mut self, effects: &[Effect], ctx: &Ctx, chooser: &mut dyn Chooser) {
        for effect in effects {
            self.run_one(effect, ctx, chooser);
        }
    }

    fn run_one(&mut self, effect: &Effect, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let number = |game: &Game, amount: &Amount| {
            u32::try_from(game.look().amount(ctx, amount)).unwrap_or(0)
        };
        let chosen = |game: &Game, selector: &Selector, chooser: &mut dyn Chooser| {
            objects(game.pick(ctx, selector, chooser))
        };
        let players = |game: &Game, selector: &Selector| -> Vec<PlayerId> {
            let found = game.look().select(ctx, selector).into_iter();
            found.filter_map(Target::player).collect()
        };
        let top = |game: &Game, player: PlayerId, count: u32| -> Vec<ObjectId> {
            let library = game.players[player].library.iter().rev();
            library.take(count as usize).copied().collect()
        };
        match effect {
            Effect::Damage {
                amount,
                to,
                source,
                arcane,
            } => {
                let amount = number(self, amount);
                let named = source.as_ref().map(|source| chosen(self, source, chooser));
                let source = named.and_then(|found| found.first().copied());
                for dealt_to in self.pick(ctx, to, chooser) {
                    let event = Event::Damage {
                        source: source.unwrap_or(ctx.source),
                        to: dealt_to,
                        amount,
                        combat: false,
                        arcane: *arcane,
                    };
                    self.perform(event, chooser);
                }
            }
            Effect::CastFree { what, .. } | Effect::Cast { what, .. } => {
                let (way, back) = match effect {
                    Effect::Cast { way, .. } => (way.as_str(), false),
                    Effect::CastFree { back, .. } => (WITHOUT_PAYING, *back),
                    _ => unreachable!("matched above"),
                };
                // A card that has moved, as one an ability exiled before casting it, is found
                // where it went.
                let found = chosen(self, what, chooser).into_iter();
                let found: Vec<ObjectId> = found.filter_map(|card| self.follow(card)).collect();
                for card in found {
                    if let Some(cast) = self.cast_way(ctx.controller, card, way, back) {
                        // A spell that cannot be cast so after all stays where it is.
                        let _ = self.act(ctx.controller, &cast, chooser);
                    }
                }
            }
            Effect::Manifest {
                count,
                face_down,
                among,
            } => {
                let player = ctx.controller;
                let count = number(self, count);
                let cards = match among {
                    Some(among) => {
                        let looked = top(self, player, number(self, among));
                        let picked =
                            self.pick_some(player, &Asked::Choose, looked.clone(), count, chooser);
                        let rest = looked.into_iter().filter(|card| !picked.contains(card));
                        let rest = rest.map(|card| Move::to(card, Zone::Graveyard)).collect();
                        // The cards not manifested go to the graveyard after the rest is done.
                        (picked, rest)
                    }
                    None => (top(self, player, count), Vec::new()),
                };
                let (manifested, rest) = cards;
                for card in manifested {
                    let veil = Veil {
                        face_down: *face_down,
                        manifested: true,
                    };
                    let entering = Move {
                        controller: Some(player),
                        veil: Some(veil),
                        ..Move::to(card, Zone::Battlefield)
                    };
                    self.perform(Event::Move(entering), chooser);
                }
                self.perform_all(rest, chooser);
            }
            Effect::Emblem { abilities } => {
                let mut values = Behaviour {
                    name: "Emblem".to_owned(),
                    ..Behaviour::default()
                };
                values.abilities.clone_from(abilities);
                self.add_emblem(ctx.controller, Arc::new(values));
            }
            Effect::Designate { name, who } => {
                if let Some(player) = players(self, who).first().copied() {
                    self.designate(name, player);
                }
            }
            Effect::Level { to } => {
                let leveled = ctx.source;
                if let Some(object) = self.object_mut(leveled) {
                    object.level = *to;
                    self.about_object(leveled, &|look, ctx, trigger| {
                        matches!(trigger, Trigger::Levels { what, level } if level == to && look.picks(ctx, what, Target::Object(leveled)))
                    });
                }
            }
            Effect::Meld { with } => self.meld(ctx, with, chooser),
            Effect::Venture { dungeons } => self.venture(ctx.controller, dungeons, chooser),
            Effect::Goad { what } => {
                for id in chosen(self, what, chooser) {
                    let goading = self.object(id).is_some_and(|object| {
                        object.zone == Zone::Battlefield && !object.goaded.contains(&ctx.controller)
                    });
                    if goading && let Some(object) = self.object_mut(id) {
                        object.goaded.push(ctx.controller);
                    }
                }
            }
            Effect::Replacing {
                replacement,
                effects,
            } => {
                let number = self.tick();
                self.own.push(Own {
                    number,
                    source: ctx.source,
                    controller: ctx.controller,
                    targets: ctx.targets.to_vec(),
                    replacement: replacement.clone(),
                });
                self.run(effects, ctx, chooser);
                self.own.retain(|own| own.number != number);
            }
            Effect::Cascade { most, or_hand } => {
                let player = ctx.controller;
                // Below a mana value of 0, nothing fits and the whole library is exiled.
                let fits = match most {
                    Some(most) => Some(number(self, most)),
                    None => self.look().mana_value(ctx.source).checked_sub(1),
                };
                let mut exiled = Vec::new();
                let mut hit = None;
                while hit.is_none()
                    && let Some(card) = top(self, player, 1).pop()
                    && let Some(gone) = self.move_to(card, Zone::Exile, chooser)
                {
                    exiled.push(gone);
                    let look = self.look();
                    let nonland = look.of(gone).is_some_and(|chars| !chars.is("land"));
                    if nonland && fits.is_some_and(|most| look.mana_value(gone) <= most) {
                        hit = Some(gone);
                    }
                }
                if let Some(card) = hit {
                    let options = vec![Choice::Yes, Choice::No];
                    let cast = match self.cast_way(player, card, WITHOUT_PAYING, false) {
                        Some(cast) => {
                            self.ask(chooser, player, Asked::May, options) == Some(Choice::Yes)
                                && self.act(player, &cast, chooser).is_ok()
                        }
                        None => false,
                    };
                    if !cast && *or_hand {
                        self.move_to(card, Zone::Hand, chooser);
                    }
                }
                let still = self.zone(Zone::Exile, player);
                let mut rest: Vec<ObjectId> =
                    exiled.into_iter().filter(|id| still.contains(id)).collect();
                self.stream.shuffle(&mut rest);
                let under = |card| Move {
                    bottom: true,
                    ..Move::to(card, Zone::Library)
                };
                self.perform_all(rest.into_iter().map(under).collect(), chooser);
            }
            Effect::Intimidate { who } => {
                for player in players(self, who) {
                    let hand = self.players[player].hand.clone();
                    let count = u32::try_from(hand.len()).unwrap_or(u32::MAX);
                    if count > 0 {
                        let card = hand[self.stream.below(count) as usize];
                        self.intimidate(card, ctx, chooser);
                    }
                }
            }
            Effect::Draw { who, count } => {
                for player in players(self, who) {
                    for _ in 0..number(self, count) {
                        self.draw(player, chooser);
                    }
                }
            }
            Effect::GainLife { who, amount } => {
                let amount = number(self, amount);
                for player in players(self, who) {
                    self.perform(Event::GainLife { player, amount }, chooser);
                }
            }
            Effect::LoseLife { who, amount } => {
                let amount = number(self, amount);
                for player in players(self, who) {
                    self.lose_life(player, amount);
                }
            }
            Effect::AddMana { mana, times } => {
                let snow = self
                    .look()
                    .of(ctx.source)
                    .is_some_and(|chars| chars.supertypes.contains("snow"));
                for _ in 0..number(self, times) {
                    let made = if mana == ANY {
                        let colours = (0..5).map(Choice::Mana).collect();
                        match self.ask(chooser, ctx.controller, Asked::Colour, colours) {
                            Some(Choice::Mana(colour)) => Mana::one(colour),
                            _ => Mana::default(),
                        }
                    } else {
                        Mana::parse(mana).unwrap_or_default()
                    };
                    self.players[ctx.controller].mana.add(&made, snow);
                }
            }
            Effect::Destroy {
                what,
                no_regeneration,
            } => {
                let found = chosen(self, what, chooser);
                self.destroy_all(&found, *no_regeneration, chooser);
            }
            Effect::Exile {
                what,
                link,
                until_leaves,
                permit,
                face_down,
            } => {
                let stays = self.battlefield.contains(&ctx.source);
                if !until_leaves || stays {
                    let found = chosen(self, what, chooser).into_iter();
                    let moves = found.filter_map(|id| self.follow(id));
                    let moves = moves.map(|id| Move::to(id, Zone::Exile)).collect();
                    let exiled: Vec<ObjectId> = self
                        .perform_all(moves, chooser)
                        .into_iter()
                        .flatten()
                        .filter(|id| self.exile.contains(id))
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
            }
            Effect::Return {
                what,
                to,
                counters,
                tapped,
                under_your_control,
                bottom,
            } => {
                let found = chosen(self, what, chooser).into_iter();
                let live = found.filter_map(|id| self.follow(id));
                let elsewhere = live.filter(|id| self.object(*id).is_some_and(|o| o.zone != *to));
                let moves = elsewhere.map(|id| Move {
                    counters: counters.clone(),
                    tapped: *tapped,
                    bottom: *bottom,
                    controller: under_your_control.then_some(ctx.controller),
                    ..Move::to(id, *to)
                });
                let moves = moves.collect();
                self.perform_all(moves, chooser);
            }
            Effect::PutCounters {
                what,
                counter,
                count,
            } => {
                let count = number(self, count);
                for on in self.pick(ctx, what, chooser) {
                    let event = Event::Counters {
                        on,
                        kind: counter.clone(),
                        count,
                    };
                    self.perform(event, chooser);
                }
            }
            Effect::RemoveCounters {
                what,
                counter,
                count,
            } => {
                let count = number(self, count);
                for on in self.pick(ctx, what, chooser) {
                    let held = match on {
                        Target::Object(id) => {
                            self.object_mut(id).map(|object| &mut object.counters)
                        }
                        Target::Player(player) => Some(&mut self.players[player].counters),
                    };
                    if let Some(kind) = held.and_then(|held| held.get_mut(counter)) {
                        let removed = count.min(*kind);
                        *kind -= removed;
                        self.counters_removed(on, counter, removed);
                    }
                }
            }
            Effect::CreateTokens {
                count,
                token,
                tapped,
            } => {
                let event = Event::Tokens {
                    controller: ctx.controller,
                    count: number(self, count),
                    token: Arc::clone(token),
                    tapped: *tapped,
                };
                self.perform(event, chooser);
            }
            Effect::CopyTokens { of, count, except } => {
                let count = number(self, count);
                for original in chosen(self, of, chooser) {
                    let values = self
                        .object(original)
                        .map(|object| excepted(face(object), except));
                    if let Some(token) = values {
                        let event = Event::Tokens {
                            controller: ctx.controller,
                            count,
                            token,
                            tapped: false,
                        };
                        self.perform(event, chooser);
                    }
                }
            }
            Effect::Continuous {
                affects,
                modify,
                duration,
            } => {
                let timestamp = self.tick();
                for affected in chosen(self, affects, chooser) {
                    let look = self.look();
                    let each = ctx.with(Target::Object(affected));
                    let fixed = |amount: &Amount| Amount::Fixed(look.amount(&each, amount));
                    // What the effect does is worked out once for each object, as it begins.
                    let modify = modify.iter().map(|change| match change {
                        Modification::SetPowerToughness(power, toughness) => {
                            Modification::SetPowerToughness(fixed(power), fixed(toughness))
                        }
                        Modification::AddPowerToughness(power, toughness) => {
                            Modification::AddPowerToughness(fixed(power), fixed(toughness))
                        }
                        other => other.clone(),
                    });
                    let effect = Floating {
                        source: ctx.source,
                        controller: ctx.controller,
                        affected,
                        modify: modify.collect(),
                        duration: *duration,
                        timestamp,
                    };
                    self.add_effect(effect);
                }
            }
            Effect::Tap { what } => {
                for id in chosen(self, what, chooser) {
                    self.tap(id);
                }
            }
            Effect::Untap { what } => {
                for id in chosen(self, what, chooser) {
                    self.set_tapped(id, false);
                }
            }
            Effect::If {
                condition,
                then,
                otherwise,
            } => {
                let holds = self.look().holds(ctx, condition);
                self.run(if holds { then } else { otherwise }, ctx, chooser);
            }
            Effect::Sacrifice { who, what, count } => {
                let count = number(self, count);
                let mut moves = Vec::new();
                for player in players(self, who) {
                    let look = self.look();
                    let theirs = Ctx::of(ctx.source, player);
                    let held = |id: &ObjectId| {
                        look.of(*id).is_some_and(|chars| chars.controller == player)
                            && look.matches(&theirs, what, *id)
                    };
                    let from = self.battlefield.iter().copied().filter(held).collect();
                    let picked = self.pick_some(player, &Asked::Sacrifice, from, count, chooser);
                    moves.extend(picked.into_iter().map(|id| Move::to(id, Zone::Graveyard)));
                }
                self.perform_all(moves, chooser);
            }
            Effect::SacrificeThese { what } => {
                let look = self.look();
                let yours = |id: &ObjectId| {
                    self.battlefield.contains(id)
                        && look
                            .of(*id)
                            .is_some_and(|chars| chars.controller == ctx.controller)
                };
                let found = chosen(self, what, chooser).into_iter().filter(yours);
                let moves = found.map(|id| Move::to(id, Zone::Graveyard)).collect();
                self.perform_all(moves, chooser);
            }
            Effect::Discard { who, count, random } => {
                let count = number(self, count);
                // Each player chooses in turn order, and then they discard.
                let mut picked = Vec::new();
                for player in players(self, who) {
                    let hand = self.players[player].hand.clone();
                    let cards: Vec<ObjectId> = if *random {
                        let mut hand = hand;
                        self.stream.shuffle(&mut hand);
                        hand.into_iter().take(count as usize).collect()
                    } else {
                        self.pick_some(player, &Asked::Discard, hand, count, chooser)
                    };
                    picked.extend(cards.into_iter().map(|card| (player, card)));
                }
                for (player, card) in picked {
                    self.discard(player, card, chooser);
                }
            }
            Effect::Mill { who, count } => {
                let count = number(self, count);
                for player in players(self, who) {
                    let cards = top(self, player, count).into_iter();
                    let moves = cards.map(|card| Move::to(card, Zone::Graveyard)).collect();
                    self.perform_all(moves, chooser);
                }
            }
            Effect::Scry { count } | Effect::Surveil { count } => {
                let player = ctx.controller;
                let scry = matches!(effect, Effect::Scry { .. });
                for card in top(self, player, number(self, count)) {
                    let asked = if scry {
                        Asked::Scry(card)
                    } else {
                        Asked::Surveil(card)
                    };
                    let away = self.ask(chooser, player, asked, vec![Choice::No, Choice::Yes]);
                    match (away == Some(Choice::Yes), scry) {
                        (true, true) => self.sink(player, card),
                        (true, false) => drop(self.move_to(card, Zone::Graveyard, chooser)),
                        (false, _) => {}
                    }
                }
            }
            Effect::Search {
                filter,
                to,
                tapped,
                top: among,
                counters,
                then,
            } => {
                let player = ctx.controller;
                let library = match among {
                    Some(among) => top(self, player, number(self, among)),
                    None => self.players[player].library.clone(),
                };
                let look = self.look();
                let found = library
                    .into_iter()
                    .filter(|card| look.matches(ctx, filter, *card));
                let mut options: Vec<Choice> = found.map(Choice::Object).collect();
                options.push(Choice::No);
                if let Some(Choice::Object(card)) =
                    self.ask(chooser, player, Asked::Search, options)
                {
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
                self.shuffle_library(player);
            }
            Effect::Shuffle { who } => {
                for player in players(self, who) {
                    self.shuffle_library(player);
                }
            }
            Effect::Counter { what, unless } => {
                for id in chosen(self, what, chooser) {
                    let counterable = (self.rules.allows)(self, Asks::Counter(id));
                    let Some(object) = self
                        .object(id)
                        .filter(|object| object.zone == Zone::Stack && counterable)
                    else {
                        continue;
                    };
                    let (payer, card) = (object.controller, object.card.is_some());
                    let saved = unless
                        .as_ref()
                        .is_some_and(|cost| self.offer(payer, id, cost, "unless", chooser));
                    if !saved && card {
                        self.move_to(id, Zone::Graveyard, chooser);
                    } else if !saved {
                        self.lift(id);
                    }
                }
            }
            Effect::CopySpell { what, count } => {
                let count = number(self, count) as usize;
                let copied = chosen(self, what, chooser);
                for id in copied
                    .into_iter()
                    .flat_map(|id| std::iter::repeat_n(id, count))
                {
                    // A spell that has left the stack is copied as it last was there (707.10).
                    let Some((original, values, chars)) = self.copiable_spell(id) else {
                        continue;
                    };
                    let copy = Spell {
                        copy: true,
                        ..original.clone()
                    };
                    let copy = self.add_to_stack(ctx.controller, copy, Some(values));
                    // The copy's controller may choose new targets; a slot keeps the
                    // original's target unless another is chosen for it.
                    let steps = spell_steps(&chars, &original.modes).into_iter();
                    let wanted: Vec<TargetSpec> =
                        steps.flat_map(|(specs, _)| specs.iter().cloned()).collect();
                    let asked = Asked::Cost("new targets".to_owned());
                    let options = vec![Choice::No, Choice::Yes];
                    if !wanted.is_empty()
                        && self.ask(chooser, ctx.controller, asked, options) == Some(Choice::Yes)
                    {
                        let ctx = Ctx::of(copy, ctx.controller);
                        if self.choose_targets(copy, &ctx, &wanted, chooser).is_err()
                            && let Some(spell) = self.spell_mut(copy)
                        {
                            spell.targets = original.targets.clone();
                        }
                    }
                }
            }
            Effect::Fight { one, other } => {
                // A creature that has left the battlefield, or is no longer a creature, fights
                // no one: neither deals damage.
                let fighting = |game: &Game, id: &&ObjectId| {
                    game.battlefield.contains(id)
                        && game.chars(**id).is_some_and(|chars| chars.is("creature"))
                };
                let (one, other) = (chosen(self, one, chooser), chosen(self, other, chooser));
                if let (Some(one), Some(other)) = (
                    one.first().filter(|id| fighting(self, id)),
                    other.first().filter(|id| fighting(self, id)),
                ) {
                    let power = |game: &Game, id: &ObjectId| {
                        let power = game.chars(*id).and_then(|chars| chars.power);
                        u32::try_from(power.unwrap_or(0)).unwrap_or(0)
                    };
                    for (source, to) in [(one, other), (other, one)] {
                        let event = Event::Damage {
                            source: *source,
                            to: Target::Object(*to),
                            amount: power(self, source),
                            combat: false,
                            arcane: false,
                        };
                        self.perform(event, chooser);
                    }
                }
            }
            Effect::Attach { what, to } => {
                let host = chosen(self, to, chooser).first().copied();
                for id in chosen(self, what, chooser) {
                    if let Some(to) = host {
                        self.attach(id, to);
                    }
                }
            }
            Effect::Transform { what } => {
                for id in chosen(self, what, chooser) {
                    if (self.rules.allows)(self, Asks::Transform(id))
                        && let Some(object) = self.object_mut(id)
                        && object.copiable.back.is_some()
                        && object.copiable.back_kind == BackKind::Transforms
                    {
                        object.transformed = !object.transformed;
                    }
                }
            }
            Effect::FlipCard { what } => {
                for id in chosen(self, what, chooser) {
                    if let Some(object) = self.object_mut(id)
                        && object.copiable.back.is_some()
                        && object.copiable.back_kind == BackKind::Flips
                    {
                        object.transformed = true;
                    }
                }
            }
            Effect::Regenerate { what } => {
                for id in chosen(self, what, chooser) {
                    self.shield(ctx, Shielded::Destroy(id), Instead::Regenerate);
                }
            }
            Effect::Prevent { to, amount } => {
                let with = match amount {
                    Some(amount) => Instead::Prevent(number(self, amount)),
                    None => Instead::Nothing,
                };
                for target in self.pick(ctx, to, chooser) {
                    self.shield(ctx, Shielded::Damage(target), with.clone());
                }
            }
            Effect::Delayed {
                when,
                effects,
                this_turn,
            } => {
                let ability = Ability::Triggered {
                    when: when.clone(),
                    zone: None,
                    condition: None,
                    targets: Vec::new(),
                    effects: effects.clone(),
                };
                self.delayed.push(Delayed {
                    source: ctx.source,
                    controller: ctx.controller,
                    ability: Arc::new(ability),
                    targets: ctx.targets.to_vec(),
                    about: ctx.about,
                    x: ctx.x,
                    this_turn: *this_turn,
                });
            }
            Effect::ForEach { what, effects } => {
                for it in self.pick(ctx, what, chooser) {
                    self.run(effects, &ctx.with(it), chooser);
                }
            }
            Effect::May { effects } => {
                let options = vec![Choice::Yes, Choice::No];
                if self.ask(chooser, ctx.controller, Asked::May, options) == Some(Choice::Yes) {
                    self.run(effects, ctx, chooser);
                }
            }
            Effect::Unless {
                who,
                cost,
                effects,
                times,
            } => {
                let times = times.as_ref().map_or(1, |times| number(self, times));
                let cost = Cost {
                    mana: cost.mana.as_ref().map(|mana| mana.repeat(times as usize)),
                    life: cost.life * times,
                    ..cost.clone()
                };
                let payers = players(self, who);
                let paid = payers
                    .into_iter()
                    .any(|player| self.offer(player, ctx.source, &cost, "unless", chooser));
                if !paid {
                    self.run(effects, ctx, chooser);
                }
            }
            Effect::Flip { won, lost } => {
                let heads = self.stream.below(2) == 0;
                self.run(if heads { won } else { lost }, ctx, chooser);
            }
            Effect::Lose { who } => {
                let losing = players(self, who);
                self.lose(&losing, chooser);
            }
            // The game's rules take an attack off the stack; resolved, it does nothing.
            Effect::Attack {} => {}
            Effect::Proliferate {} => {
                let held = |game: &Game, on: Target| -> BTreeMap<String, u32> {
                    let counters = match on {
                        Target::Object(id) => game.object(id).map(|object| object.counters.clone()),
                        Target::Player(player) => Some(game.players[player].counters.clone()),
                    };
                    let counters = counters.unwrap_or_default().into_iter();
                    counters.filter(|(_, count)| *count > 0).collect()
                };
                let permanents = self.battlefield.iter().copied().map(Target::Object);
                let seats = (0..self.players.len()).filter(|seat| !self.players[*seat].lost);
                let all = permanents.chain(seats.map(Target::Player));
                let mut open: Vec<Target> = all.filter(|on| !held(self, *on).is_empty()).collect();
                let mut chosen = Vec::new();
                while !open.is_empty() {
                    let mut options: Vec<Choice> =
                        open.iter().copied().map(Choice::Target).collect();
                    options.push(Choice::No);
                    let asked = self.ask(chooser, ctx.controller, Asked::Choose, options);
                    let Some(Choice::Target(on)) = asked else {
                        break;
                    };
                    open.retain(|other| *other != on);
                    chosen.push(on);
                }
                for on in chosen {
                    for kind in held(self, on).into_keys() {
                        self.perform(Event::Counters { on, kind, count: 1 }, chooser);
                    }
                }
            }
        }
    }

    /// Casting a card one way, if the player could cast it so now apart from when it may
    /// be cast: without paying its mana cost, or for its alternative cost of that name.
    fn cast_way(&self, player: PlayerId, card: ObjectId, way: &str, back: bool) -> Option<Choice> {
        let chars = match back {
            true => self.object(card)?.copiable.back.as_ref()?.held_by(player),
            false => self.chars(card)?,
        };
        let castable = !chars.is("land") && self.can_cast(player, card, &chars, Some(way));
        castable.then(|| Choice::Cast {
            card,
            alternative: Some(way.to_owned()),
            back,
            fused: false,
        })
    }

    /// A spell of a card to copy, as it is on the stack or as it last was there: what was
    /// chosen for it, its copiable values, and its characteristics.
    fn copiable_spell(&self, id: ObjectId) -> Option<(Spell, Arc<Behaviour>, Chars)> {
        match self.object(id) {
            Some(object) => {
                let spell = object.spell.clone().filter(|_| object.card.is_some())?;
                Some((spell, Arc::clone(face(object)), self.chars(id)?))
            }
            None => {
                let known = self.last_known.get(&id)?;
                let spell = known.spell.clone();
                let spell = spell.filter(|spell| spell.ability.is_none() && !spell.copy)?;
                Some((spell, Arc::clone(&known.copiable), known.chars.clone()))
            }
        }
    }

    /// Banish a card face down until the end phase begins, when it returns to its owner's
    /// hand.
    fn intimidate(&mut self, card: ObjectId, ctx: &Ctx, chooser: &mut dyn Chooser) {
        let Some(banished) = self.move_to(card, Zone::Exile, chooser) else {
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
            targets: Vec::new(),
            effects: vec![Effect::Return {
                what: Selector::Target(0),
                to: Zone::Hand,
                counters: BTreeMap::new(),
                tapped: false,
                under_your_control: false,
                bottom: false,
            }],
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
        let held = self.command.iter().copied().find(|id| {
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
    fn meld(&mut self, ctx: &Ctx, with: &str, chooser: &mut dyn Chooser) {
        let player = ctx.controller;
        let pair = {
            let look = self.look();
            let yours = |id: &ObjectId| {
                self.object(*id)
                    .is_some_and(|object| object.owner == player)
                    && look.of(*id).is_some_and(|chars| chars.controller == player)
            };
            let melds = self.object(ctx.source).is_some_and(|object| {
                object.zone == Zone::Battlefield && object.copiable.back_kind == BackKind::Melds
            });
            let other = self.battlefield.iter().copied().find(|id| {
                *id != ctx.source && yours(id) && self.name(*id).as_deref() == Some(with)
            });
            other.filter(|_| melds && yours(&ctx.source))
        };
        let Some(pair) = pair else {
            return;
        };
        let exiled = self.perform_all(
            vec![
                Move::to(ctx.source, Zone::Exile),
                Move::to(pair, Zone::Exile),
            ],
            chooser,
        );
        let [Some(one), Some(two)] = exiled[..] else {
            return;
        };
        if !(self.exile.contains(&one) && self.exile.contains(&two)) {
            return;
        }
        let other = self.lift(two).expect("it is in exile");
        let card = other.card.expect("a card is exiled");
        self.object_mut(one).expect("it is in exile").melded = Some((card, other.printed));
        let entering = Move {
            controller: Some(player),
            transformed: true,
            ..Move::to(one, Zone::Battlefield)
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
        let held = self.command.iter().copied().find(|id| {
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
        let options = (0..dungeons.len()).map(|at| Choice::Number(at as u32));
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
    fn enter_room(&mut self, dungeon: ObjectId, room: u32) {
        if let Some(object) = self.object_mut(dungeon) {
            object.room = Some(room);
        }
        self.about_object(dungeon, &|_, ctx, trigger| {
            ctx.source == dungeon
                && matches!(trigger, Trigger::Room { room: entered, .. } if *entered == room)
        });
    }

    /// Leave a shield behind for the rest of the turn.
    fn shield(&mut self, ctx: &Ctx, shielded: Shielded, with: Instead) {
        let number = self.tick();
        self.shields.push(Shield {
            number,
            source: ctx.source,
            controller: ctx.controller,
            shielded,
            with,
        });
    }

    /// Attach one permanent to another, if the rules allow it there.
    pub fn attach(&mut self, what: ObjectId, to: ObjectId) -> bool {
        let both = self.battlefield.contains(&what) && self.battlefield.contains(&to);
        let allowed = both && what != to && (self.rules.allows)(self, Asks::Attach { what, to });
        if allowed {
            let moment = self.tick();
            let object = self.object_mut(what).expect("it is on the battlefield");
            (object.attached_to, object.timestamp) = (Some(to), moment);
        }
        allowed
    }

    /// Players lose the game at the same moment. When they are every player still in it,
    /// the game is a draw instead. In a game that goes on without them, they leave it.
    pub fn lose(&mut self, losing: &[PlayerId], chooser: &mut dyn Chooser) {
        let still = losing
            .iter()
            .copied()
            .filter(|seat| !self.players[*seat].lost);
        let losing: Vec<PlayerId> = still.collect();
        if losing.is_empty() {
            return;
        }
        let everyone = self
            .players_in_order()
            .iter()
            .all(|seat| losing.contains(seat));
        if everyone {
            self.draw_game();
            return;
        }
        for player in &losing {
            self.players[*player].lost = true;
            self.note(*player, What::Lost);
        }
        if !self.over() {
            for player in losing {
                self.leaves(player, chooser);
            }
        }
    }
}

/// What stands in a target slot that was left empty or whose target is no longer legal: no
/// object has this number.
pub const GONE: Target = Target::Object(GONE_OBJECT);

/// The number no object has.
const GONE_OBJECT: ObjectId = ObjectId(0);

/// The parts of a cost paid with objects the payer picks.
fn parts(cost: &Cost) -> Vec<(Given, &Pick)> {
    let named = [
        (Given::Discard, &cost.discard),
        (Given::Exile, &cost.exile),
        (Given::Tap, &cost.tap_others),
        (Given::Return, &cost.return_to_hand),
    ];
    let asked = named.into_iter();
    asked
        .filter_map(|(given, pick)| pick.as_ref().map(|pick| (given, pick)))
        .collect()
}

/// How a card is cast face down one way, if that way casts it so.
fn face_down(chars: &Chars, alternative: Option<&str>) -> Option<crate::language::FaceDown> {
    let wanted = alternative?;
    chars.abilities.iter().find_map(|ability| match &**ability {
        Ability::AlternativeCost {
            name, face_down, ..
        } if name == wanted => *face_down,
        _ => None,
    })
}

/// The modes of a modal spell.
fn spell_modes(chars: &Chars) -> Option<&crate::language::Modes> {
    chars.abilities.iter().find_map(|ability| match &**ability {
        Ability::Spell { modes, .. } => modes.as_ref(),
        _ => None,
    })
}

/// What a card does as a spell with the modes chosen, in the order it is done: each part's
/// targets and the effects that count them. A spell ability is a part, and so is each mode
/// chosen of it and what an Aura enchants; a fused split spell has a spell ability for each
/// half, the left first (702.102d).
fn spell_steps<'a>(chars: &'a Chars, chosen: &[usize]) -> Vec<(&'a [TargetSpec], &'a [Effect])> {
    let mut steps = Vec::new();
    for ability in chars.abilities.iter() {
        match &**ability {
            Ability::Spell {
                targets,
                effects,
                modes,
            } => {
                steps.push((&targets[..], &effects[..]));
                let picked = chosen
                    .iter()
                    .filter_map(|mode| modes.as_ref()?.modes.get(*mode));
                steps.extend(picked.map(|mode| (&mode.targets[..], &mode.effects[..])));
            }
            Ability::Enchant { target } => steps.push((std::slice::from_ref(target), &[][..])),
            _ => {}
        }
    }
    steps
}

/// The ways an object given for a spell pays: one generic mana, or with `colours` one
/// mana of one of its colours.
fn given_ways(
    making: Making,
    colours: &std::collections::BTreeSet<String>,
    coloured: bool,
) -> Vec<(Making, Mana)> {
    let mut ways = vec![(making, Mana::colourless(1))];
    if coloured {
        let kinds = crate::mana::COLOURS.iter().enumerate();
        let held = kinds.filter(|(_, colour)| colours.contains(**colour));
        ways.extend(held.map(|(kind, _)| (making, Mana::one(kind))));
    }
    ways
}

/// Whether a list of effects only adds mana; if so, hand `made` what it adds, one amount
/// for each way of choosing the colours it lets its controller choose: each `{any}` one
/// colour, the same every time the effect adds it.
fn made_by(look: &Look, ctx: &Ctx, effects: &[Effect], made: &mut dyn FnMut(Mana)) -> bool {
    let adds = |effect: &Effect| matches!(effect, Effect::AddMana { .. });
    if effects.iter().all(adds) {
        each_made(look, ctx, effects, Mana::default(), made);
    }
    effects.iter().all(adds)
}

/// Hand `made` each amount the effects, every one adding mana, add on top of `so_far`.
fn each_made(look: &Look, ctx: &Ctx, effects: &[Effect], so_far: Mana, made: &mut dyn FnMut(Mana)) {
    let Some((Effect::AddMana { mana, times }, rest)) = effects.split_first() else {
        made(so_far);
        return;
    };
    let times = u32::try_from(look.amount(ctx, times)).unwrap_or(0);
    let mut more = |one: Mana| {
        let mut sum = so_far;
        sum.add(&Mana(one.0.map(|count| count * times)));
        each_made(look, ctx, rest, sum, made);
    };
    if mana == ANY {
        (0..5).for_each(|colour| more(Mana::one(colour)));
    } else if let Ok(one) = Mana::parse(mana) {
        more(one);
    }
}

/// Whether mana a source makes is an object given for a spell paying one generic mana,
/// which pays for nothing else, not even a {C} symbol.
fn pays_generic(making: Making, made: &Mana) -> bool {
    matches!(making, Making::Given(_)) && *made == Mana::colourless(1)
}

/// Add what a source makes to a pool, and return how much of it pays only generic mana.
fn add_made(pool: &mut Pool, making: Making, made: &Mana, snow: bool) -> u32 {
    if pays_generic(making, made) {
        1
    } else {
        pool.add(made, snow);
        0
    }
}

/// Whether a pool, with this much mana besides that pays only generic mana, pays a cost.
fn pays_with(pool: Pool, generic: u32, cost: &ManaCost) -> bool {
    if generic == 0 {
        return pool.pays(cost).is_some();
    }
    let rest = ManaCost {
        generic: cost.generic.saturating_sub(generic),
        ..cost.clone()
    };
    pool.pays(&rest).is_some()
}

/// Choose a way to tap each source, or to leave it, so that the pool, with `generic` mana
/// that pays only generic mana, pays the cost.
fn assign(pool: Pool, generic: u32, sources: &[Source], cost: &ManaCost) -> Option<Tapping> {
    let Some((first, rest)) = sources.split_first() else {
        return pays_with(pool, generic, cost).then(Vec::new);
    };
    // A way is worth trying only if it adds a kind the cost names and still lacks, or,
    // failing that, as the one way tried for the rest of the cost.
    let lacks = |(making, made): &(Making, Mana)| {
        !pays_generic(*making, made)
            && (0..6).any(|at| made.0[at] > 0 && pool.mana.0[at] < cost.named.0[at])
    };
    let mut ways: Vec<&(Making, Mana)> = first.ways.iter().filter(|way| lacks(way)).collect();
    if ways.is_empty() {
        ways.extend(first.ways.first());
    }
    for (making, made) in ways {
        let mut with = pool;
        let more = add_made(&mut with, *making, made, first.snow);
        if let Some(mut chosen) = assign(with, generic + more, rest, cost) {
            chosen.insert(0, Some((*making, *made)));
            return Some(chosen);
        }
    }
    None
}
