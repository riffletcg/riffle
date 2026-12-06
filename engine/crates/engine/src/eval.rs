//! Reading the game for an ability: who and what a selector picks out, whether an object
//! passes a filter, what a counted amount comes to, and whether a condition holds.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::derive::{Chars, alone, base};
use crate::language::{
    Ability, Amount, Condition, Counted, Filter, Modification, Range, Selector, StaticEffect, Who,
    Zone,
};
use crate::state::{About, Game, ObjectId, PlayerId, Target, What};

/// Where an ability stands as it asks: the object it is on, who controls it, and what was
/// chosen for it.
#[derive(Clone, Copy, Debug)]
pub struct Ctx<'a> {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub targets: &'a [Target],
    /// What the event that triggered the ability, or that it replaces, was about.
    pub about: About,
    /// The alternative and additional costs paid for the spell that asks.
    pub paid: &'a [String],
    /// The value chosen for X.
    pub x: u32,
    /// The object or player an effect is now being worked out for.
    pub it: Option<Target>,
}

impl Ctx<'static> {
    pub fn of(source: ObjectId, controller: PlayerId) -> Self {
        Self {
            source,
            controller,
            targets: &[],
            about: About::default(),
            paid: &[],
            x: 0,
            it: None,
        }
    }
}

impl Ctx<'_> {
    /// The same place, with an object to work an effect out for.
    pub fn with(self, it: Target) -> Self {
        Self {
            it: Some(it),
            ..self
        }
    }
}

/// The objects among players and objects.
pub fn objects(found: Vec<Target>) -> Vec<ObjectId> {
    found.into_iter().filter_map(Target::object).collect()
}

/// The game with one set of characteristics for what is on the battlefield and the stack:
/// the finished ones, or the ones part-way through the layers.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub game: &'a Game,
    pub chars: &'a BTreeMap<ObjectId, Chars>,
    /// Read objects out of view as printed, without their own defining abilities.
    pub(crate) plain: bool,
}

impl<'a> Look<'a> {
    pub fn over(game: &'a Game, chars: &'a BTreeMap<ObjectId, Chars>) -> Self {
        Self {
            game,
            chars,
            plain: false,
        }
    }

    /// An object's characteristics: as computed, or its own where no effect reaches, or as
    /// it last was when it has left.
    pub fn of(&self, id: ObjectId) -> Option<Cow<'a, Chars>> {
        let object = self.game.object(id);
        // Only an object on the battlefield or the stack, or one that has left since the
        // characteristics were computed, can have computed characteristics.
        let viewed =
            object.is_none_or(|object| matches!(object.zone, Zone::Battlefield | Zone::Stack));
        if viewed && let Some(chars) = self.chars.get(&id) {
            return Some(Cow::Borrowed(chars));
        }
        if let Some(object) = object {
            if self.plain {
                return Some(Cow::Owned(base(object)));
            }
            return Some(alone(self, object));
        }
        let known = self.game.last_known.get(&id)?;
        Some(Cow::Borrowed(&known.chars))
    }

    fn zone(&self, id: ObjectId) -> Zone {
        self.game
            .object(id)
            .map_or(Zone::Battlefield, |object| object.zone)
    }

    /// The counters of a kind on an object, as it is or as it last was.
    pub fn counters(&self, id: ObjectId, kind: &str) -> u32 {
        let live = self.game.object(id).map(|object| &object.counters);
        let held = live.or_else(|| self.game.last_known.get(&id).map(|known| &known.counters));
        held.and_then(|counters| counters.get(kind).copied())
            .unwrap_or(0)
    }

    /// An object's mana value: on the stack, with the value chosen for X.
    pub fn mana_value(&self, id: ObjectId) -> u32 {
        let spell = self
            .game
            .object(id)
            .and_then(|object| object.spell.as_ref());
        let x = spell.map_or(0, |spell| spell.x);
        self.of(id)
            .and_then(|chars| chars.cost.as_ref().map(|cost| cost.value_with(x)))
            .unwrap_or(0)
    }

    fn is(&self, ctx: &Ctx, who: Who, player: PlayerId) -> bool {
        (who == Who::You) == (player == ctx.controller)
    }

    /// Whether a player is the one a trigger or a replacement names.
    pub fn whose(&self, ctx: &Ctx, who: Option<Who>, player: PlayerId) -> bool {
        who.is_none_or(|who| self.is(ctx, who, player))
    }

    fn within(&self, ctx: &Ctx, range: &Option<Range>, number: i64) -> bool {
        let Some(range) = range else {
            return true;
        };
        let bound =
            |amount: &Option<Amount>| amount.as_ref().map(|a| i64::from(self.amount(ctx, a)));
        bound(&range.at_least).is_none_or(|least| number >= least)
            && bound(&range.at_most).is_none_or(|most| number <= most)
    }

    pub fn matches(&self, ctx: &Ctx, filter: &Filter, id: ObjectId) -> bool {
        let Some(chars) = self.of(id) else {
            return false;
        };
        let any = |wanted: &[String], held: &dyn Fn(&String) -> bool| {
            wanted.is_empty() || wanted.iter().any(held)
        };
        let none = |unwanted: &[String], held: &dyn Fn(&String) -> bool| !unwanted.iter().any(held);
        let object = self.game.object(id);
        let status = |wanted: Option<bool>, held: &dyn Fn(&crate::state::Object) -> bool| {
            wanted.is_none_or(|wanted| object.is_some_and(held) == wanted)
        };
        let size = |number: Option<i32>| i64::from(number.unwrap_or(0));
        filter.zone.is_none_or(|zone| zone == self.zone(id))
            && any(&filter.types, &|kind| chars.types.contains(kind))
            && none(&filter.not_types, &|kind| chars.types.contains(kind))
            && any(&filter.subtypes, &|kind| chars.subtypes.contains(kind))
            && any(&filter.supertypes, &|kind| chars.supertypes.contains(kind))
            && none(&filter.not_supertypes, &|kind| {
                chars.supertypes.contains(kind)
            })
            && any(&filter.colours, &|colour| chars.colours.contains(colour))
            && none(&filter.not_colours, &|colour| {
                chars.colours.contains(colour)
            })
            && filter.keywords.iter().all(|word| chars.has_keyword(word))
            && none(&filter.not_keywords, &|word| chars.has_keyword(word))
            && self.whose(ctx, filter.controller, chars.controller)
            && filter
                .owner
                .is_none_or(|who| self.owner(id).is_some_and(|owner| self.is(ctx, who, owner)))
            && !(filter.other && id == ctx.source)
            && filter
                .name
                .as_ref()
                .is_none_or(|name| **name == *chars.name)
            && status(filter.tapped, &|object| object.tapped)
            && status(filter.attacking, &|object| object.attacking.is_some())
            && status(filter.blocking, &|object| !object.blocking.is_empty())
            && filter.blocks.as_ref().is_none_or(|attackers| {
                let attackers = self.select(ctx, attackers);
                object.is_some_and(|object| {
                    let blocked = object.blocking.iter();
                    blocked
                        .copied()
                        .any(|id| attackers.contains(&Target::Object(id)))
                })
            })
            && status(filter.token, &|object| object.token)
            && filter.attached_to.as_ref().is_none_or(|host| {
                let hosts = self.select(ctx, host);
                object
                    .and_then(|object| object.attached_to)
                    .is_some_and(|held| hosts.contains(&Target::Object(held)))
            })
            && self.within(ctx, &filter.power, size(chars.power))
            && self.within(ctx, &filter.toughness, size(chars.toughness))
            && (filter.mana_value.is_none()
                || self.within(ctx, &filter.mana_value, i64::from(self.mana_value(id))))
            && filter
                .counter
                .as_ref()
                .is_none_or(|kind| self.counters(id, kind) > 0)
            && filter
                .not
                .as_ref()
                .is_none_or(|not| !self.matches(ctx, not, id))
    }

    /// Every object in the filter's zone, the battlefield unless it names one, that passes.
    pub fn all(&self, ctx: &Ctx, filter: &Filter) -> Vec<ObjectId> {
        let zone = filter.zone.unwrap_or(Zone::Battlefield);
        let held = self.game.in_zone(zone);
        held.filter(|id| self.matches(ctx, filter, *id)).collect()
    }

    pub fn select(&self, ctx: &Ctx, selector: &Selector) -> Vec<Target> {
        let objects = |ids: Vec<ObjectId>| ids.into_iter().map(Target::Object).collect();
        let of = |inner: &Selector, owner: bool| {
            let found = self.select(ctx, inner).into_iter();
            let players = found.filter_map(|target| match target {
                Target::Player(player) => Some(player),
                Target::Object(id) if owner => self.owner(id),
                Target::Object(id) => self.of(id).map(|chars| chars.controller),
            });
            players.map(Target::Player).collect()
        };
        // Players are picked out in turn order from the active player, the order in which
        // they make the choices an effect asks of each of them. What is out of the
        // controller's range of influence is not picked out (801.10).
        let reached = |seat: PlayerId| self.game.in_range(ctx.controller, seat);
        let seats = |keep: &dyn Fn(PlayerId) -> bool| {
            let all = self.game.players_in_order().into_iter();
            let kept = all.filter(|seat| keep(*seat) && reached(*seat));
            kept.map(Target::Player).collect()
        };
        match selector {
            Selector::This => vec![Target::Object(ctx.source)],
            Selector::You => vec![Target::Player(ctx.controller)],
            Selector::Opponents => seats(&|seat| seat != ctx.controller),
            Selector::Players => seats(&|_| true),
            Selector::Target(slot) => ctx.targets.get(*slot).copied().into_iter().collect(),
            Selector::Attached => {
                let live = self
                    .game
                    .object(ctx.source)
                    .map(|object| object.attached_to);
                let known = self.game.last_known.get(&ctx.source);
                let held = live.unwrap_or_else(|| known.and_then(|known| known.attached_to));
                objects(held.into_iter().collect())
            }
            Selector::EventObject => objects(ctx.about.object.into_iter().collect()),
            Selector::EventSource => objects(ctx.about.source.into_iter().collect()),
            Selector::EventPlayer => ctx.about.player.map(Target::Player).into_iter().collect(),
            Selector::It => ctx.it.into_iter().collect(),
            Selector::Defending => {
                let attacked = self
                    .game
                    .object(ctx.source)
                    .and_then(|object| object.attacking);
                attacked.into_iter().collect()
            }
            Selector::DefendingPlayer => {
                let attacked = self
                    .game
                    .object(ctx.source)
                    .and_then(|object| object.attacking);
                let player =
                    attacked.and_then(|attacked| (self.game.rules.defending)(self.game, attacked));
                player.map(Target::Player).into_iter().collect()
            }
            Selector::Linked(name) => {
                let live = self.game.object(ctx.source).map(|object| &object.linked);
                let known = self
                    .game
                    .last_known
                    .get(&ctx.source)
                    .map(|known| &known.linked);
                let held = live.or(known).and_then(|linked| linked.get(name));
                objects(held.cloned().unwrap_or_default())
            }
            Selector::Each(filter) | Selector::Choose(filter) => {
                let mut found = self.all(ctx, filter);
                if self.game.range.is_some() {
                    let held =
                        |id: &ObjectId| self.of(*id).is_some_and(|chars| reached(chars.controller));
                    found.retain(held);
                }
                objects(found)
            }
            Selector::ControllerOf(inner) => of(inner, false),
            Selector::OwnerOf(inner) => of(inner, true),
            Selector::Top(inner) => {
                let players = self
                    .select(ctx, inner)
                    .into_iter()
                    .filter_map(Target::player);
                let library = |player: PlayerId| self.game.players[player].library.last().copied();
                objects(players.filter_map(library).collect())
            }
        }
    }

    /// Whether a selector picks a given player or object out. A filter is put to the
    /// object itself, wherever it is.
    pub fn picks(&self, ctx: &Ctx, selector: &Selector, target: Target) -> bool {
        match (selector, target) {
            (Selector::Each(filter) | Selector::Choose(filter), Target::Object(id)) => {
                self.matches(ctx, filter, id)
            }
            _ => self.select(ctx, selector).contains(&target),
        }
    }

    pub fn owner(&self, id: ObjectId) -> Option<PlayerId> {
        let live = self.game.object(id).map(|object| object.owner);
        live.or_else(|| self.game.last_known.get(&id).map(|known| known.owner))
    }

    /// The one player a selector names, if it names one.
    pub fn player(&self, ctx: &Ctx, selector: &Selector) -> Option<PlayerId> {
        self.select(ctx, selector)
            .into_iter()
            .find_map(Target::player)
    }

    pub fn amount(&self, ctx: &Ctx, amount: &Amount) -> i32 {
        let count = |number: usize| i32::try_from(number).unwrap_or(i32::MAX);
        let counted = match amount {
            Amount::Fixed(number) => return *number,
            Amount::Counted(counted) => &**counted,
        };
        let over = |selector: &Selector, value: &dyn Fn(ObjectId) -> i64| -> i32 {
            let found = objects(self.select(ctx, selector)).into_iter();
            i32::try_from(found.map(value).sum::<i64>()).unwrap_or(i32::MAX)
        };
        let size = |number: Option<i32>| i64::from(number.unwrap_or(0));
        match counted {
            Counted::Count(filter) => count(self.all(ctx, filter).len()),
            Counted::ManaValue(selector) => over(selector, &|id| i64::from(self.mana_value(id))),
            Counted::Power(selector) => over(selector, &|id| {
                size(self.of(id).and_then(|chars| chars.power))
            }),
            Counted::Toughness(selector) => over(selector, &|id| {
                size(self.of(id).and_then(|chars| chars.toughness))
            }),
            Counted::Counters { of, counter } => {
                let held = self.select(ctx, of).into_iter().map(|target| match target {
                    Target::Object(id) => self.counters(id, counter),
                    Target::Player(player) => {
                        let counters = &self.game.players[player].counters;
                        counters.get(counter).copied().unwrap_or(0)
                    }
                });
                count(held.sum::<u32>() as usize)
            }
            Counted::Life(selector) => self
                .player(ctx, selector)
                .map_or(0, |player| self.game.players[player].life),
            Counted::X => i32::try_from(ctx.x).unwrap_or(i32::MAX),
            Counted::ColoursSpent => {
                let spell = self.game.cast_as(ctx.source);
                let spent = spell.map(|spell| spell.spent).unwrap_or_default();
                count((0..5).filter(|kind| spent.0[*kind] > 0).count())
            }
            Counted::EventAmount => ctx.about.amount,
            Counted::Level(selector) => over(selector, &|id| {
                let level = self.game.object(id).map_or(0, |object| object.level);
                i64::from(level.max(1))
            }),
            Counted::Paid(name) => count(ctx.paid.iter().filter(|paid| *paid == name).count()),
            Counted::Sum(parts) => parts.iter().map(|part| self.amount(ctx, part)).sum(),
            Counted::Minus(inner) => -self.amount(ctx, inner),
            Counted::Times(inner, by) => self.amount(ctx, inner).saturating_mul(*by),
            Counted::Least { each, value } => {
                let found = self.all(ctx, each).into_iter();
                let each = found.map(|id| self.amount(&ctx.with(Target::Object(id)), value));
                each.min().unwrap_or(0)
            }
        }
    }

    pub fn holds(&self, ctx: &Ctx, condition: &Condition) -> bool {
        match condition {
            Condition::CastWith(name) => ctx.paid.contains(name),
            Condition::Counters {
                of,
                counter,
                at_least,
                at_most,
            } => self.select(ctx, of).into_iter().all(|target| match target {
                Target::Object(id) => {
                    let held = self.counters(id, counter);
                    held >= *at_least && at_most.is_none_or(|most| held <= most)
                }
                Target::Player(_) => false,
            }),
            Condition::Controls { filter, at_least } => {
                let yours = Filter {
                    controller: Some(Who::You),
                    ..filter.clone()
                };
                self.all(ctx, &yours).len() >= *at_least as usize
            }
            Condition::Is {
                amount,
                at_least,
                at_most,
            } => {
                let range = Some(Range {
                    at_least: at_least.clone(),
                    at_most: at_most.clone(),
                });
                self.within(ctx, &range, i64::from(self.amount(ctx, amount)))
            }
            Condition::Matches { what, filter } => {
                let found = objects(self.select(ctx, what));
                !found.is_empty() && found.iter().all(|id| self.matches(ctx, filter, *id))
            }
            Condition::YourTurn => self.game.active == ctx.controller,
            Condition::Resolving => self.game.resolving == Some(ctx.source),
            Condition::Damaged { who } => self.game.history.iter().any(|happened| {
                happened.turn == self.game.turn
                    && matches!(happened.what, What::Damaged(_))
                    && self.whose(ctx, *who, happened.player)
            }),
            Condition::LastAttack { names } => {
                let chain = self.game.chain.iter().rev();
                let last = chain.copied().find(|id| *id != ctx.source);
                let name = last.and_then(|id| self.game.name(id));
                name.is_some_and(|name| names.contains(&name))
            }
            Condition::Permitted(name) => self.game.object(ctx.source).is_some_and(|object| {
                object
                    .permit
                    .as_ref()
                    .is_some_and(|permit| permit.way.as_ref() == Some(name))
            }),
            Condition::ControlKept => self
                .game
                .object(ctx.source)
                .is_some_and(|object| !object.changed_hands),
            Condition::Day => self.game.day == Some(true),
            Condition::Night => self.game.day == Some(false),
            Condition::Not(inner) => !self.holds(ctx, inner),
            Condition::All(parts) => parts.iter().all(|part| self.holds(ctx, part)),
            Condition::Any(parts) => parts.iter().any(|part| self.holds(ctx, part)),
        }
    }
}

/// What working out a static ability's continuous effect reads of the game, beyond the
/// characteristics, counters, and zones of the objects on the battlefield and the stack.
///
/// It follows what `Look` does for a static ability, whose context has no targets, no
/// event, and nothing paid, and it errs on the side of reading more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// Whether objects are tapped, attacking, or blocking.
    pub status: bool,
    /// Whether mana values, which read the X chosen for a spell.
    pub chosen: bool,
    /// Whether anything else: objects in other zones, players, the turn, or what has
    /// happened.
    pub beyond: bool,
}

impl std::ops::BitOr for Reads {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self {
            status: self.status || other.status,
            chosen: self.chosen || other.chosen,
            beyond: self.beyond || other.beyond,
        }
    }
}

impl Reads {
    const NOTHING: Self = Self {
        status: false,
        chosen: false,
        beyond: false,
    };
    const STATUS: Self = Self {
        status: true,
        ..Self::NOTHING
    };
    const CHOSEN: Self = Self {
        chosen: true,
        ..Self::NOTHING
    };
    const BEYOND: Self = Self {
        beyond: true,
        ..Self::NOTHING
    };

    /// What a static ability's continuous effect reads; nothing for any other ability.
    pub fn of(ability: &Ability) -> Self {
        let Ability::Static {
            condition,
            effect: StaticEffect::Continuous { affects, modify },
            ..
        } = ability
        else {
            return Self::NOTHING;
        };
        let change = |change: &Modification| match change {
            Modification::Control(who) => Self::selector(who),
            Modification::DefinePowerToughness(power, toughness)
            | Modification::SetPowerToughness(power, toughness)
            | Modification::AddPowerToughness(power, toughness) => {
                Self::amount(power) | Self::amount(toughness)
            }
            _ => Self::NOTHING,
        };
        let changes = modify.iter().map(change).fold(Self::NOTHING, |a, b| a | b);
        let condition = condition.as_ref().map_or(Self::NOTHING, Self::condition);
        changes | condition | Self::selector(affects)
    }

    fn all<T>(parts: &[T], reads: fn(&T) -> Self) -> Self {
        parts.iter().map(reads).fold(Self::NOTHING, |a, b| a | b)
    }

    fn maybe<T>(part: Option<&T>, reads: fn(&T) -> Self) -> Self {
        part.map_or(Self::NOTHING, reads)
    }

    fn selector(selector: &Selector) -> Self {
        match selector {
            Selector::This
            | Selector::You
            | Selector::Target(_)
            | Selector::EventObject
            | Selector::EventPlayer
            | Selector::EventSource
            | Selector::It => Self::NOTHING,
            Selector::Defending => Self::STATUS,
            Selector::Opponents
            | Selector::Players
            | Selector::Attached
            | Selector::DefendingPlayer
            | Selector::Linked(_)
            | Selector::Top(_) => Self::BEYOND,
            Selector::Each(filter) | Selector::Choose(filter) => Self::gathered(filter),
            Selector::ControllerOf(inner) | Selector::OwnerOf(inner) => Self::selector(inner),
        }
    }

    /// What gathering the objects that pass a filter reads: its zone, and the filter.
    fn gathered(filter: &Filter) -> Self {
        let zone = filter.zone.unwrap_or(Zone::Battlefield);
        let elsewhere = !matches!(zone, Zone::Battlefield | Zone::Stack);
        let zone = if elsewhere {
            Self::BEYOND
        } else {
            Self::NOTHING
        };
        zone | Self::filter(filter)
    }

    fn filter(filter: &Filter) -> Self {
        let status = filter.tapped.is_some()
            || filter.attacking.is_some()
            || filter.blocking.is_some()
            || filter.blocks.is_some();
        let status = if status { Self::STATUS } else { Self::NOTHING };
        let chosen = if filter.mana_value.is_some() {
            Self::CHOSEN
        } else {
            Self::NOTHING
        };
        let selectors = [&filter.blocks, &filter.attached_to]
            .map(|selector| Self::maybe(selector.as_deref(), Self::selector));
        let ranges = [&filter.power, &filter.toughness, &filter.mana_value]
            .map(|range| Self::maybe(range.as_ref(), Self::range));
        status
            | chosen
            | Self::all(&selectors, |reads| *reads)
            | Self::all(&ranges, |reads| *reads)
            | Self::maybe(filter.not.as_deref(), Self::filter)
    }

    fn range(range: &Range) -> Self {
        Self::maybe(range.at_least.as_ref(), Self::amount)
            | Self::maybe(range.at_most.as_ref(), Self::amount)
    }

    fn amount(amount: &Amount) -> Self {
        let Amount::Counted(counted) = amount else {
            return Self::NOTHING;
        };
        match &**counted {
            Counted::Count(filter) => Self::gathered(filter),
            Counted::ManaValue(selector) => Self::CHOSEN | Self::selector(selector),
            Counted::Power(selector) | Counted::Toughness(selector) | Counted::Level(selector) => {
                Self::selector(selector)
            }
            // A player's counters are read as well as an object's.
            Counted::Counters {
                of: Selector::This, ..
            } => Self::NOTHING,
            Counted::Counters { .. } | Counted::Life(_) => Self::BEYOND,
            Counted::X | Counted::EventAmount | Counted::ColoursSpent | Counted::Paid(_) => {
                Self::NOTHING
            }
            Counted::Sum(parts) => Self::all(parts, Self::amount),
            Counted::Minus(inner) | Counted::Times(inner, _) => Self::amount(inner),
            Counted::Least { each, value } => Self::gathered(each) | Self::amount(value),
        }
    }

    fn condition(condition: &Condition) -> Self {
        match condition {
            // A permit, a change of control, and day or night forget the characteristics as
            // they change.
            Condition::CastWith(_)
            | Condition::Permitted(_)
            | Condition::ControlKept
            | Condition::Day
            | Condition::Night => Self::NOTHING,
            Condition::Counters { of, .. } => Self::selector(of),
            Condition::Controls { filter, .. } => Self::gathered(filter),
            Condition::Is {
                amount,
                at_least,
                at_most,
            } => {
                Self::amount(amount)
                    | Self::maybe(at_least.as_ref(), Self::amount)
                    | Self::maybe(at_most.as_ref(), Self::amount)
            }
            Condition::Matches { what, filter } => Self::selector(what) | Self::filter(filter),
            Condition::YourTurn
            | Condition::Resolving
            | Condition::Damaged { .. }
            | Condition::LastAttack { .. } => Self::BEYOND,
            Condition::Not(inner) => Self::condition(inner),
            Condition::All(parts) | Condition::Any(parts) => Self::all(parts, Self::condition),
        }
    }
}

impl Game {
    /// The game with its finished characteristics.
    pub fn look(&self) -> Look<'_> {
        Look::over(self, &self.derived().objects)
    }

    /// An object's characteristics, as it is or as it last was.
    pub fn chars(&self, id: ObjectId) -> Option<Chars> {
        self.look().of(id).map(Cow::into_owned)
    }
}
