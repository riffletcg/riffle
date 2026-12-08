//! Mana sources: the mana a player could make, and a plan for making what a cost needs.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::sync::Arc;

use super::GONE_OBJECT;
use crate::choice::{Asked, Choice, Chooser, Decision};
use crate::eval::{Ctx, Look};
use crate::language::{Ability, Cost, Effect, Filter, Give, Selector, StaticEffect, Trigger, Zone};
use crate::mana::{COLOURS, Made, Mana, ManaCost, Pool};
use crate::state::{About, Game, ObjectId, PlayerId, Target};
use crate::word::Words;

/// The mana one object can make by itself: each way, as how it is made and what it adds.
#[derive(Clone)]
pub(super) struct Source {
    object: ObjectId,
    /// Whether making the mana uses the object up.
    spent: bool,
    snow: bool,
    ways: Vec<(Making, Mana)>,
}

/// How an object makes mana towards a cost: by its numbered mana ability, or by being
/// given for a spell that may be paid for so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Making {
    Ability(usize),
    Given(Give),
}

/// For each source in the order they are tried, the way it is tapped, if it is.
pub(super) type Tapping = Vec<Option<(Making, Mana)>>;

/// The ways a spell lets objects be given to pay for it: how each is given, which objects
/// may be, and whether one pays for a mana of its colours.
type Giving = Vec<(Give, Filter, bool)>;

/// What a player could pay with at one moment. Their mana sources are found the first time
/// a check of what they could pay for asks, and kept for every later check while the game
/// stays as it is, such as the check of each card in their hand as their actions are
/// listed.
pub(super) struct Means {
    pub(super) player: PlayerId,
    sources: OnceCell<Vec<Source>>,
}

impl Means {
    pub(super) fn of(player: PlayerId) -> Self {
        Self {
            player,
            sources: OnceCell::new(),
        }
    }
}

/// Answers the questions a planned mana payment raises, and passes on every other.
pub(super) struct Planned<'a> {
    pub(super) kind: usize,
    pub(super) inner: &'a mut dyn Chooser,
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
    /// The objects a player could make mana with at no cost but the object itself: by
    /// tapping it, by sacrificing it, or both, with what tapping it triggers that adds mana
    /// too; and, for a spell that may be paid for so, by giving it. They are in the order
    /// they are tried: first those that are not used up, and the fewer ways one has, the
    /// sooner.
    fn sources(&self, player: PlayerId, spell: Option<ObjectId>, giving: &Giving) -> Vec<Source> {
        let look = self.look();
        let mut sources = Vec::new();
        let paying = Ctx::of(spell.unwrap_or(GONE_OBJECT), player);
        let triggers = self.mana_triggers_of(player);
        for id in self.battlefield() {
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
                for (give, filter, colours) in giving {
                    if *give == Give::Tap && look.matches(&paying, filter, *id) {
                        ways.extend(given_ways(
                            self,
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
                        snow: chars.is_super(word!("snow")),
                        ways,
                    });
                }
            }
        }
        for (give, filter, colours) in giving {
            if *give == Give::Exile {
                let zone = filter.zone.unwrap_or(Zone::GRAVEYARD);
                let owned = self.zone(zone, player).iter().copied();
                let open = |id: &ObjectId| Some(*id) != spell && look.matches(&paying, filter, *id);
                for id in owned.filter(open) {
                    let shown = look.of(id).map(|chars| Arc::clone(&chars.colours));
                    let making = Making::Given(Give::Exile);
                    sources.push(Source {
                        object: id,
                        spent: true,
                        snow: false,
                        ways: given_ways(self, making, &shown.unwrap_or_default(), *colours),
                    });
                }
            }
        }
        sources.sort_by_key(|source| (source.spent, source.ways.len()));
        sources
    }

    /// The ways a spell lets objects be given to pay for it, from its own abilities.
    fn giving(&self, spell: ObjectId) -> Giving {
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
    pub(super) fn mana_triggers_of(&self, player: PlayerId) -> Vec<(ObjectId, Arc<Ability>)> {
        let mut found = Vec::new();
        for (id, chars) in &self.derived().objects {
            if chars.controller == player && self.battlefield().contains(id) {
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
    pub(super) fn with_triggered(
        &self,
        look: &Look,
        triggers: &[(ObjectId, Arc<Ability>)],
        source: ObjectId,
        ways: Vec<(Making, Mana)>,
    ) -> Vec<(Making, Mana)> {
        let mut ways = ways;
        // A holder that has left is controlled by whoever last controlled it.
        let held = triggers.iter().filter_map(|(holder, ability)| {
            let controller = look.of(*holder)?.controller;
            Some((holder, ability, controller))
        });
        for (holder, ability, controller) in held {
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
    pub(super) fn plan(
        &self,
        player: PlayerId,
        cost: &ManaCost,
        except: Option<ObjectId>,
        spell: Option<ObjectId>,
    ) -> Option<Vec<(ObjectId, Making, Mana)>> {
        let pool = self.player(player).mana;
        let means = Means::of(player);
        let (sources, mut chosen) = self.assigned(&means, cost, except, spell)?;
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

    /// Whether the player could pay a settled mana cost without the source `except`: the
    /// sources, in the order they are tried, each with the way it would be tapped, if one
    /// would be. None are needed when the pool pays.
    pub(super) fn assigned<'m>(
        &self,
        means: &'m Means,
        cost: &ManaCost,
        except: Option<ObjectId>,
        spell: Option<ObjectId>,
    ) -> Option<(Cow<'m, [Source]>, Tapping)> {
        let player = means.player;
        let pool = self.player(player).mana;
        if pool.pays(cost).is_some() {
            return Some((Cow::Borrowed(&[]), Vec::new()));
        }
        // A spell that lets objects be given to pay for it has sources of its own; every
        // other cost shares the player's.
        let giving = spell.map(|spell| self.giving(spell)).unwrap_or_default();
        let sources = if giving.is_empty() {
            let shared = means
                .sources
                .get_or_init(|| self.sources(player, None, &giving));
            Cow::Borrowed(shared.as_slice())
        } else {
            Cow::Owned(self.sources(player, spell, &giving))
        };
        let best = |source: &Source| source.ways.iter().map(|way| way.1.total()).max();
        let open = sources
            .iter()
            .filter(|source| Some(source.object) != except);
        let most: u32 = open.filter_map(best).sum();
        if pool.total().saturating_add(most) < cost.value() {
            return None;
        }
        let chosen = assign(pool, 0, &sources, except, cost)?;
        Some((sources, chosen))
    }
}

/// The ways an object given for a spell pays: one generic mana, or with `colours` one
/// mana of one of its colours.
pub(super) fn given_ways(
    game: &Game,
    making: Making,
    colours: &Words,
    coloured: bool,
) -> Vec<(Making, Mana)> {
    let mut ways = vec![(making, Mana::colourless(1))];
    if coloured {
        let kinds = game.rules.resources.colours();
        let held = kinds.filter(|kind| colours.contains(COLOURS[*kind]));
        ways.extend(held.map(|kind| (making, Mana::one(kind))));
    }
    ways
}

/// Whether a list of effects only adds mana; if so, hand `made` what it adds, one amount
/// for each way of choosing the colours it lets its controller choose: each `{any}` one
/// colour, the same every time the effect adds it.
pub(super) fn made_by(
    look: &Look,
    ctx: &Ctx,
    effects: &[Effect],
    made: &mut dyn FnMut(Mana),
) -> bool {
    let adds = |effect: &Effect| matches!(effect, Effect::AddMana { .. });
    if effects.iter().all(adds) {
        each_made(look, ctx, effects, Mana::default(), made);
    }
    effects.iter().all(adds)
}

/// Hand `made` each amount the effects, every one adding mana, add on top of `so_far`.
pub(super) fn each_made(
    look: &Look,
    ctx: &Ctx,
    effects: &[Effect],
    so_far: Mana,
    made: &mut dyn FnMut(Mana),
) {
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
    match **mana {
        Made::Kinds(one) => more(one),
        Made::AnyColour => {
            (look.game.rules.resources.colours()).for_each(|colour| more(Mana::one(colour)))
        }
    }
}

/// Whether mana a source makes is an object given for a spell paying one generic mana,
/// which pays for nothing else, not even a {C} symbol.
pub(super) fn pays_generic(making: Making, made: &Mana) -> bool {
    matches!(making, Making::Given(_)) && *made == Mana::colourless(1)
}

/// Add what a source makes to a pool, and return how much of it pays only generic mana.
pub(super) fn add_made(pool: &mut Pool, making: Making, made: &Mana, snow: bool) -> u32 {
    if pays_generic(making, made) {
        1
    } else {
        pool.add(made, snow);
        0
    }
}

/// Whether a pool, with this much mana besides that pays only generic mana, pays a cost.
pub(super) fn pays_with(pool: Pool, generic: u32, cost: &ManaCost) -> bool {
    if generic == 0 {
        return pool.pays(cost).is_some();
    }
    let rest = ManaCost {
        generic: cost.generic.saturating_sub(generic),
        ..cost.clone()
    };
    pool.pays(&rest).is_some()
}

/// Choose a way to tap each source but `except`, or to leave it, so that the pool, with
/// `generic` mana that pays only generic mana, pays the cost.
fn assign(
    pool: Pool,
    generic: u32,
    sources: &[Source],
    except: Option<ObjectId>,
    cost: &ManaCost,
) -> Option<Tapping> {
    let Some((first, rest)) = sources.split_first() else {
        return pays_with(pool, generic, cost).then(Vec::new);
    };
    if Some(first.object) == except {
        let mut chosen = assign(pool, generic, rest, except, cost)?;
        chosen.insert(0, None);
        return Some(chosen);
    }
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
        if let Some(mut chosen) = assign(with, generic + more, rest, except, cost) {
            chosen.insert(0, Some((*making, *made)));
            return Some(chosen);
        }
    }
    None
}
