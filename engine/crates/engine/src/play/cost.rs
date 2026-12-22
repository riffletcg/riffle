//! Costs: what casting or activating costs, whether it can be paid, and paying it.

use super::sources::{Making, Means, Planned, pays_generic};
use super::{ACTION_LIMIT, Illegal, WITHOUT_PAYING, X_LIMIT};
use crate::choice::{Asked, Choice, Chooser};
use crate::derive::{Chars, face};
use crate::eval::{Ctx, Look, objects};
use crate::event::Event;
use crate::language::{Ability, Cost, Filter, Give, Pick, Selector, StaticEffect, Zone};
use crate::mana::{Mana, ManaCost, kind};
use crate::state::{Game, ObjectId, PlayerId, Target};
use crate::word::Word;

/// One way to pay a cost: which way each symbol that can be paid more than one way is
/// paid, the mana that comes to, and the life.
pub(super) struct Way {
    pub(super) chosen: Vec<u8>,
    pub(super) mana: ManaCost,
    pub(super) life: u32,
}

/// The parts of a cost paid with objects the payer picks.
#[derive(Clone, Copy)]
pub(super) enum Given {
    Discard,
    Exile,
    Tap,
    Return,
}

impl Game {
    /// The leave a card is cast by from where it is, by its name: a keyword's leave to cast
    /// it from that zone, as retrace's and jump-start's are, unless the way it is cast
    /// gives leave itself, as flashback's cost and an effect that casts it do.
    pub(super) fn leave(
        &self,
        card: ObjectId,
        chars: &Chars,
        alternative: Option<&str>,
    ) -> Option<String> {
        let zone = self.object(card)?.zone;
        let own_leave = chars.abilities.iter().any(|ability| match &**ability {
            Ability::AlternativeCost { name, from, .. } => {
                Some(name.as_str()) == alternative && *from == zone
            }
            _ => false,
        });
        if own_leave || alternative == Some(WITHOUT_PAYING) {
            return None;
        }
        chars.abilities.iter().find_map(|ability| match &**ability {
            Ability::CastFrom { name, from, .. } if *from == zone => Some(name.clone()),
            _ => None,
        })
    }

    /// The costs of casting a card one way: the alternative when one is named, the cost of
    /// the leave it is cast by, and every additional cost that must be paid or, with
    /// `chosen`, that the player chose to pay. The leave's name is among those chosen.
    pub(super) fn costs(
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
            let chose = |name: &String| chosen.iter().filter(|paid| *paid == name).count();
            match &**ability {
                Ability::AdditionalCost {
                    name,
                    cost,
                    optional,
                    repeat,
                } => {
                    let times = if *repeat || *optional { chose(name) } else { 1 };
                    costs.extend(std::iter::repeat_n(cost.clone(), times));
                }
                Ability::CastFrom { name, cost, .. } if chose(name) > 0 => {
                    costs.push(cost.clone());
                }
                _ => {}
            }
        }
        Some(costs)
    }

    /// The mana a list of costs asks for in all.
    pub(super) fn mana_of(&self, costs: &[Cost]) -> ManaCost {
        let parts = costs.iter().filter_map(|cost| cost.mana.as_deref());
        parts.fold(ManaCost::default(), |sum, part| sum.plus(part))
    }

    /// The mana a card costs to cast one way, before anything is chosen: its mana cost or
    /// the alternative, every additional cost, and what a commander costs for each time it
    /// was cast from the command zone before.
    pub(super) fn base(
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
            .is_some_and(|object| object.zone == Zone::COMMAND);
        if let Some(times) = self
            .commander(card)
            .and_then(|card| self.extra().commander_casts(card))
            && from_command
        {
            base.generic += 2 * times;
        }
        base
    }

    /// A spell's settled cost once every effect that changes costs has been counted.
    pub(super) fn modified(&self, spell: ObjectId, cost: ManaCost) -> ManaCost {
        let mut total = cost;
        let look = self.look();
        let mut reductions = Vec::new();
        // The spell's own abilities that work from the stack change its cost too, wherever
        // it is as the cost is worked out.
        let own = Some(spell).filter(|spell| !self.battlefield().contains(spell));
        for id in self.battlefield().iter().copied().chain(own) {
            let Some(holder) = look.of(id) else {
                continue;
            };
            let ctx = Ctx::of(id, holder.controller);
            let works = |zone: &Zone| Some(id) != own || *zone == Zone::STACK;
            for ability in holder.abilities.iter() {
                match &**ability {
                    Ability::Static {
                        zone,
                        effect: StaticEffect::CostIncrease { spells, mana },
                        ..
                    } if works(zone) && look.matches(&ctx, spells, spell) => {
                        total = total.plus(mana);
                    }
                    Ability::Static {
                        zone,
                        effect: StaticEffect::CostReduction { spells, mana, per },
                        ..
                    } if works(zone) && look.matches(&ctx, spells, spell) => {
                        let times = per.as_ref().map_or(1, |per| look.all(&ctx, per).len());
                        reductions.extend(std::iter::repeat_n((**mana).clone(), times));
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
    /// payable way of settling its symbols that can be paid more than one way.
    pub(super) fn payable<'a>(
        &'a self,
        means: &'a Means,
        spell: Option<ObjectId>,
        base: &'a ManaCost,
        x: u32,
        life: u32,
        tapping: Option<ObjectId>,
    ) -> impl DoubleEndedIterator<Item = Way> + 'a {
        let player = means.player;
        let settle = move |chosen: Vec<u8>| {
            let (cost, more) = base.settled(x, &chosen);
            let mana = match spell {
                Some(spell) => self.modified(spell, cost),
                None => cost,
            };
            let life = life + more;
            let mana_found = self.assigned(means, &mana, tapping, spell).is_some()
                || self.pitched_pays(player, spell, &mana);
            let pays = self.can_pay_life(player, life) && mana_found;
            pays.then_some(Way { chosen, mana, life })
        };
        base.ways().filter_map(settle)
    }

    /// The objects the payer could give for one part of a cost.
    pub(super) fn givable(&self, ctx: &Ctx, given: Given, pick: &Pick) -> Vec<ObjectId> {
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
                let hand = self.player(player).hand.iter().copied();
                hand.filter(passes).collect()
            }
            Given::Exile => {
                let zone = pick.filter.zone.unwrap_or(Zone::GRAVEYARD);
                let cards = self.in_zone(zone);
                cards.filter(|id| owned(id) && passes(id)).collect()
            }
            Given::Tap => {
                let found = self.battlefield().iter().copied();
                found
                    .filter(|id| held(id) && untapped(id) && passes(id))
                    .collect()
            }
            Given::Return => {
                let found = self.battlefield().iter().copied();
                found.filter(|id| held(id) && passes(id)).collect()
            }
        }
    }

    /// Whether a player could pay costs: the mana with what is in the pool and what could
    /// be tapped for, and each other part with what the player has.
    pub(super) fn can_pay(
        &self,
        means: &Means,
        source: ObjectId,
        spell: Option<ObjectId>,
        base: &ManaCost,
        costs: &[Cost],
    ) -> bool {
        let player = means.player;
        let look = self.look();
        let ctx = Ctx::of(source, player);
        let object = self.object(source);
        let tapped = object.is_some_and(|object| object.tapped);
        let ready = !self.sick(source);
        let counters = |kind: Word| {
            let held = object.and_then(|object| object.counters.get(&kind).copied());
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
                self.enough(pick, &found)
            });
            let beholds = cost.behold.as_ref();
            let removes = cost.remove_counters.as_ref();
            (!cost.tap || (!tapped && ready))
                && (!cost.untap || (tapped && ready))
                && offering
                && given
                && beholds.is_none_or(|filter| !self.beholdable(&ctx, filter).is_empty())
                && removes.is_none_or(|removed| counters(removed.counter) >= removed.count)
                && cost.loyalty.is_none_or(|change| {
                    change >= 0 || counters(word!("loyalty")) >= change.unsigned_abs()
                })
        });
        let tapping = costs.iter().any(|cost| cost.tap).then_some(source);
        let life = costs.iter().map(|cost| cost.life).sum();
        able && self
            .payable(means, spell, base, 0, life, tapping)
            .next()
            .is_some()
    }

    /// The player's own permanents a selector picks out.
    pub(super) fn yours(&self, look: &Look, ctx: &Ctx, selector: &Selector) -> Vec<ObjectId> {
        let found = objects(look.select(ctx, selector)).into_iter();
        let held = |id: &ObjectId| {
            look.of(*id)
                .is_some_and(|chars| chars.controller == ctx.controller)
        };
        found.filter(held).collect()
    }

    /// Choose how a cost's symbols that can be paid more than one way are paid, and its X,
    /// among what can be paid.
    pub(super) fn settle_cost(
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
        // Nothing changes the game while the cost is settled, so every check shares the
        // player's sources.
        let means = Means::of(player);
        let mut ways: Vec<Way> = self
            .payable(&means, spell, base, 0, life, tapping)
            .collect();
        let options = (0..ways.len())
            .map(|way| Choice::Number(crate::saturate(way)))
            .collect();
        let Some(Choice::Number(way)) = self.ask(chooser, player, Asked::Way, options) else {
            return Err(Illegal);
        };
        let mut way = ways.swap_remove(way as usize);
        if base.x == 0 {
            return Ok((way, 0));
        }
        let with = |game: &Game, x: u32| {
            let mut found = game.payable(&means, spell, base, x, life, tapping);
            found.rfind(|other| other.chosen == way.chosen)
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

    /// Have a player pick objects, one at a time, until the count is reached.
    pub(super) fn pick_some(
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

    /// What objects picked by a total come to: their power, or their mana value, as the
    /// pick totals them, counting none below nothing.
    pub(super) fn total_of(&self, pick: &Pick, objects: &[ObjectId]) -> u32 {
        let look = self.look();
        let each = |id: &ObjectId| match pick.power {
            Some(_) => look.of(*id).and_then(|chars| chars.power).unwrap_or(0),
            None => i32::try_from(look.mana_value(*id)).unwrap_or(i32::MAX),
        };
        objects
            .iter()
            .map(|id| u32::try_from(each(id)).unwrap_or(0))
            .sum()
    }

    /// Whether objects are enough to pay a pick: their total reaches the pick's, or their
    /// count its count.
    pub(super) fn enough(&self, pick: &Pick, objects: &[ObjectId]) -> bool {
        match pick.power.or(pick.mana_value) {
            Some(total) => self.total_of(pick, objects) >= total,
            None => objects.len() >= pick.count as usize,
        }
    }

    /// Have a player pick objects, one at a time, until they are enough for the pick.
    pub(super) fn pick_enough(
        &mut self,
        player: PlayerId,
        asked: &Asked,
        mut from: Vec<ObjectId>,
        pick: &Pick,
        chooser: &mut dyn Chooser,
    ) -> Vec<ObjectId> {
        let mut picked = Vec::new();
        while !self.enough(pick, &picked) && !from.is_empty() {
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
    /// objects or counters, give the player the chance to activate mana abilities, then pay
    /// the life, which is the costs' own life and what their symbols are paid with, make
    /// the sacrifices, and pay the mana. Returns the mana spent and the objects given.
    pub(super) fn pay(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        mana: &ManaCost,
        life: u32,
        costs: &[Cost],
        chooser: &mut dyn Chooser,
    ) -> Result<(Mana, Vec<ObjectId>), Illegal> {
        let mut given = Vec::new();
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
            given.extend(self.pay_given(player, source, cost, chooser)?);
            self.pay_counters(source, cost, chooser)?;
        }
        let mana = self.make_mana(player, source, mana, chooser)?;
        if !self.can_pay_life(player, life) {
            return Err(Illegal);
        }
        self.lose_life(player, life);
        for cost in costs {
            given.extend(self.pay_sacrifice(player, source, cost, chooser)?);
        }
        let pool = self.player(player).mana;
        let left = pool.pay(&mana, &mut |held| {
            let options = held.iter().map(|kind| Choice::Mana(*kind)).collect();
            match self.ask(chooser, player, Asked::Spend, options) {
                Some(Choice::Mana(kind)) => held.iter().position(|had| *had == kind).unwrap_or(0),
                _ => 0,
            }
        });
        let left = left.ok_or(Illegal)?;
        *self.pool_mut(player) = left;
        let spent = Mana(std::array::from_fn(|kind| {
            pool.mana.0[kind] - left.mana.0[kind]
        }));
        Ok((spent, given))
    }

    /// Pay the parts of a cost paid with cards and permanents: discarding or exiling the
    /// card the ability is on, and each part paid with objects the payer picks. Returns the
    /// objects picked.
    fn pay_given(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        cost: &Cost,
        chooser: &mut dyn Chooser,
    ) -> Result<Vec<ObjectId>, Illegal> {
        let mut given = Vec::new();
        let ctx = Ctx::of(source, player);
        if cost.discard_this {
            self.discard(player, source, chooser);
        }
        if cost.exile_this {
            self.move_to(source, Zone::EXILE, chooser);
        }
        for (given_as, pick) in parts(cost) {
            let from = self.givable(&ctx, given_as, pick);
            let asked = match given_as {
                Given::Discard => Asked::Discard,
                Given::Exile => Asked::Give("exile"),
                Given::Tap => Asked::Give("tap"),
                Given::Return => Asked::Give("return"),
            };
            let picked = self.pick_enough(player, &asked, from, pick, chooser);
            if !self.enough(pick, &picked) {
                return Err(Illegal);
            }
            given.extend(&picked);
            for id in picked {
                match given_as {
                    Given::Discard => self.discard(player, id, chooser),
                    Given::Exile => drop(self.move_to(id, Zone::EXILE, chooser)),
                    Given::Tap => drop(self.tap(id)),
                    Given::Return => drop(self.move_to(id, Zone::HAND, chooser)),
                }
            }
        }
        if let Some(filter) = &cost.behold {
            let options = self
                .beholdable(&ctx, filter)
                .into_iter()
                .map(Choice::Object);
            match self.ask(chooser, player, Asked::Choose, options.collect()) {
                Some(Choice::Object(id)) => {
                    self.set_revealed(id, true);
                    given.push(id);
                }
                _ => return Err(Illegal),
            }
        }
        Ok(given)
    }

    /// What a player may behold for a cost (701.4): their permanents and the cards in their
    /// hand that pass the filter.
    pub(super) fn beholdable(&self, ctx: &Ctx, filter: &Filter) -> Vec<ObjectId> {
        let look = self.look();
        let yours = |id: &ObjectId| {
            look.of(*id)
                .is_some_and(|chars| chars.controller == ctx.controller)
                && look.matches(ctx, filter, *id)
        };
        let held = self
            .battlefield()
            .iter()
            .chain(&self.player(ctx.controller).hand);
        held.copied().filter(yours).collect()
    }

    /// Pay the parts of a cost paid with counters on the object the ability is on: those
    /// removed, those put on it, and its loyalty.
    fn pay_counters(
        &mut self,
        source: ObjectId,
        cost: &Cost,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let held = |game: &Game, kind: Word| {
            let counters = game.object(source).map(|object| &object.counters);
            counters
                .and_then(|held| held.get(&kind).copied())
                .unwrap_or(0)
        };
        let mut removed: Vec<(Word, u32)> = Vec::new();
        let mut put: Vec<(Word, u32)> = Vec::new();
        removed.extend(cost.remove_counters.as_ref().map(|c| (c.counter, c.count)));
        put.extend(cost.put_counters.as_ref().map(|c| (c.counter, c.count)));
        let loyalty = word!("loyalty");
        match cost.loyalty {
            Some(change) if change < 0 => removed.push((loyalty, change.unsigned_abs())),
            Some(change) => put.push((loyalty, change.unsigned_abs())),
            None => {}
        }
        for (kind, count) in removed {
            let left = held(self, kind).checked_sub(count).ok_or(Illegal)?;
            let object = self.object_mut(source).ok_or(Illegal)?;
            object.counters.insert(kind, left);
            self.counters_removed(Target::Object(source), kind, count);
        }
        for (kind, count) in put {
            let event = Event::Counters {
                on: Target::Object(source),
                kind,
                count,
            };
            self.perform(event, chooser);
        }
        Ok(())
    }

    /// Give the player the chance to activate mana abilities, give up cards for mana, and,
    /// if the pool still cannot pay, make what the cost needs by a plan. Mana an object
    /// given for the spell makes pays only for generic mana, so it takes that part of the
    /// cost off rather than going into the pool (702.51a, 702.66a). Returns the mana the
    /// pool is left to pay.
    fn make_mana(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        mana: &ManaCost,
        chooser: &mut dyn Chooser,
    ) -> Result<ManaCost, Illegal> {
        let mut mana = mana.clone();
        if mana.value() == 0 {
            return Ok(mana);
        }
        for _ in 0..ACTION_LIMIT {
            let mut options = vec![Choice::PayAutomatically];
            options.extend(self.abilities(&Means::of(player), true));
            match self.ask(chooser, player, Asked::Mana, options) {
                Some(Choice::Activate { source, ability }) => {
                    self.activate(player, source, ability, chooser)?;
                }
                _ => break,
            }
        }
        self.pitch(player, &mana, chooser);
        if self.player(player).mana.pays(&mana).is_some() {
            return Ok(mana);
        }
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
                        Give::Exile => self.move_to(object, Zone::EXILE, chooser).is_some(),
                    };
                    if !given {
                        return Err(Illegal);
                    }
                    if pays_generic(making, &made) {
                        mana.generic = mana.generic.saturating_sub(1);
                    } else {
                        self.pool_mut(player).add(&made, false);
                    }
                }
            }
        }
        Ok(mana)
    }

    /// Sacrifice what a cost asks for: the object the ability is on, or one of the payer's
    /// permanents they choose. Returns what was sacrificed.
    fn pay_sacrifice(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        cost: &Cost,
        chooser: &mut dyn Chooser,
    ) -> Result<Option<ObjectId>, Illegal> {
        let offered = match &cost.sacrifice {
            None => return Ok(None),
            Some(Selector::This) => source,
            Some(other) => {
                let ctx = Ctx::of(source, player);
                let yours = self.yours(&self.look(), &ctx, other);
                let options = yours.into_iter().map(Choice::Object).collect();
                match self.ask(chooser, player, Asked::Sacrifice, options) {
                    Some(Choice::Object(id)) => id,
                    _ => return Err(Illegal),
                }
            }
        };
        self.object(offered)
            .filter(|object| object.zone == Zone::BATTLEFIELD)
            .ok_or(Illegal)?;
        self.move_to(offered, Zone::GRAVEYARD, chooser);
        Ok(Some(offered))
    }

    /// The kind of mana a card given up to pay a cost makes in this game, and the zone it
    /// goes to; none in a game where no card is given up so.
    fn given_up(&self) -> Option<(usize, Zone)> {
        let given = self.rules.resources.given_up?;
        Some((kind(given.kind)?, self.rules.zones.named(given.zone)?))
    }

    /// The cards in a player's hand that make mana when given up, other than the one named,
    /// with the mana each makes.
    pub(super) fn pitchable(
        &self,
        player: PlayerId,
        except: Option<ObjectId>,
    ) -> Vec<(ObjectId, u32)> {
        if self.given_up().is_none() {
            return Vec::new();
        }
        let hand = self
            .player(player)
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
    pub(super) fn pitched_pays(
        &self,
        player: PlayerId,
        spell: Option<ObjectId>,
        cost: &ManaCost,
    ) -> bool {
        let Some((kind, _)) = self.given_up() else {
            return false;
        };
        let pitch: u32 = self
            .pitchable(player, spell)
            .iter()
            .map(|(_, made)| made)
            .sum();
        let mut pool = self.player(player).mana;
        pool.add(&Mana::of(kind, pitch), false);
        pitch > 0 && pool.pays(cost).is_some()
    }

    /// Give up cards from hand for their mana, one at a time as the player chooses, while
    /// the pool cannot pay the cost and a card is left that makes mana. A card is given up
    /// only for mana the cost needs, so the player stops as soon as the pool pays.
    pub(super) fn pitch(&mut self, player: PlayerId, cost: &ManaCost, chooser: &mut dyn Chooser) {
        while self.player(player).mana.pays(cost).is_none() {
            let cards = self.pitchable(player, None);
            let options = cards.iter().map(|(id, _)| Choice::Object(*id)).collect();
            let Some(Choice::Object(card)) = self.ask(chooser, player, Asked::Pitch, options)
            else {
                return;
            };
            self.give_up(player, &cards, card, chooser);
        }
    }

    /// Give up one of the cards `pitchable` found: it goes to its zone, and its player gets
    /// the mana it makes.
    pub(super) fn give_up(
        &mut self,
        player: PlayerId,
        cards: &[(ObjectId, u32)],
        card: ObjectId,
        chooser: &mut dyn Chooser,
    ) {
        let Some((kind, zone)) = self.given_up() else {
            return;
        };
        let made = cards
            .iter()
            .find(|(id, _)| *id == card)
            .map_or(0, |(_, made)| *made);
        if self.move_to(card, zone, chooser).is_some() {
            self.pool_mut(player).add(&Mana::of(kind, made), false);
        }
    }

    /// Spend action points on an action, or find the player has too few.
    pub(super) fn spend_actions(&mut self, player: PlayerId, cost: u32) -> Result<(), Illegal> {
        let points = self.actions_mut(player);
        *points = points.checked_sub(cost).ok_or(Illegal)?;
        Ok(())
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
        if !self.can_pay(&Means::of(player), source, None, &base, costs)
            || self.ask(chooser, player, asked, options) != Some(Choice::Yes)
        {
            return false;
        }
        let paid = self.undoing(|game| {
            let (way, _) = game.settle_cost(player, None, &base, costs, source, chooser)?;
            game.pay(player, source, &way.mana, way.life, costs, chooser)
        });
        paid.is_ok()
    }
}

/// The parts of a cost paid with objects the payer picks.
pub(super) fn parts(cost: &Cost) -> Vec<(Given, &Pick)> {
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
