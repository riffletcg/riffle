//! Characteristics: what each object is once every continuous effect has been applied.
//!
//! Effects are applied in layers, in a fixed order: who controls an object, then the words
//! of its text, its types, its colours, its abilities, and its power and toughness, the last
//! in four steps.
//! Within a layer an effect from an ability that defines its own object's characteristics
//! goes first; otherwise the oldest goes first, except that an effect waits for any other
//! whose application would change whether it exists, what it applies to, or what it does.
//! An effect that has begun to apply keeps applying to the same objects in later layers
//! even if the ability behind it is removed on the way.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::eval::{Ctx, Look, Reads};
use crate::language::{
    Ability, Amount, BackKind, Behaviour, Duration, Modification, Selector, StaticEffect, Zone,
    reworded,
};
use crate::mana::ManaCost;
use crate::state::{Game, Object, ObjectId, PlayerId, Target};
use crate::word::{Word, Words};

/// What an object is, for every rule that asks.
///
/// The name, the sets, and the abilities are shared with the behaviour they came from
/// until an effect changes them, so the characteristics of an object nothing has changed
/// are worked out without copying anything.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chars {
    pub name: Arc<str>,
    pub cost: Option<ManaCost>,
    pub colours: Arc<Words>,
    pub supertypes: Arc<Words>,
    pub types: Arc<Words>,
    pub subtypes: Arc<Words>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// What the object adds to the defense of a chain link it defends, in Flesh and Blood.
    pub defense: Option<i32>,
    pub abilities: Arc<Vec<Arc<Ability>>>,
    pub controller: PlayerId,
}

impl Chars {
    /// Whether it has this card type.
    pub fn is(&self, kind: Word) -> bool {
        self.types.iter().any(|held| *held == kind)
    }

    /// Whether it has this subtype.
    pub fn is_a(&self, kind: Word) -> bool {
        self.subtypes.iter().any(|held| *held == kind)
    }

    /// Whether it has this supertype.
    pub fn is_super(&self, kind: Word) -> bool {
        self.supertypes.iter().any(|held| *held == kind)
    }

    pub fn has_keyword(&self, word: Word) -> bool {
        self.abilities
            .iter()
            .any(|ability| ability.keyword() == Some(word))
    }

    pub fn mana_value(&self) -> u32 {
        self.cost.as_ref().map_or(0, ManaCost::value)
    }

    /// The names it has: one, or a split card's two (709.4).
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.name.split(SPLIT_NAME)
    }

    /// Whether it has this name, as one of a split card's two names or as the whole.
    pub fn named(&self, name: &str) -> bool {
        *self.name == *name || self.names().any(|held| held == name)
    }

    /// Whether it has a name the other has (201.2).
    pub fn shares_name(&self, other: &Chars) -> bool {
        self.names()
            .any(|name| !name.is_empty() && other.named(name))
    }
}

/// What a split card's two names are written with between them, outside the stack.
pub const SPLIT_NAME: &str = " // ";

/// The characteristics of every object on the battlefield and the stack.
#[derive(Clone, Debug, Default)]
pub struct Derived {
    pub objects: BTreeMap<ObjectId, Chars>,
    /// What the static abilities that make effects read beyond the characteristics of the
    /// objects in view. When they read nothing more, only a change to those objects or to
    /// the effects resolved spells and abilities left behind can change any of this.
    pub reads: Reads,
    /// The static effects that reach objects out of view as well.
    pub reach: Vec<Reach>,
}

/// A static effect that reaches objects out of view, as Painter's Servant's colour reaches
/// every card in every zone: the characteristics an object has there take it.
#[derive(Clone, Debug)]
pub struct Reach {
    source: ObjectId,
    controller: PlayerId,
    ability: Arc<Ability>,
}

/// The order effects are applied in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Control,
    Text,
    Type,
    Colour,
    Ability,
    Define,
    Set,
    Modify,
    Switch,
}

const LAYERS: [Layer; 9] = [
    Layer::Control,
    Layer::Text,
    Layer::Type,
    Layer::Colour,
    Layer::Ability,
    Layer::Define,
    Layer::Set,
    Layer::Modify,
    Layer::Switch,
];

fn layer(change: &Modification) -> Layer {
    match change {
        Modification::Control(_) => Layer::Control,
        // A name set apart from copying is set where text is changed; a copy's own name is
        // part of what it copies, before every layer.
        Modification::ChangeText { .. } | Modification::Name(_) => Layer::Text,
        Modification::SetLandTypes(_)
        | Modification::SetTypes(_)
        | Modification::AddTypes(_)
        | Modification::SetSubtypes(_)
        | Modification::AddSubtypes(_)
        | Modification::AddSupertypes(_) => Layer::Type,
        Modification::SetColours(_)
        | Modification::AddColours(_)
        | Modification::AddChosenColour => Layer::Colour,
        // A life total that can't change is a player's, and changes no object.
        Modification::LoseAllAbilities
        | Modification::Lose(_)
        | Modification::Gain(_)
        | Modification::CantGain(_)
        | Modification::LifeCantChange => Layer::Ability,
        Modification::DefinePowerToughness(..) => Layer::Define,
        Modification::SetPowerToughness(..) => Layer::Set,
        Modification::AddPowerToughness(..) | Modification::AddDefense(_) => Layer::Modify,
        Modification::SwitchPowerToughness => Layer::Switch,
    }
}

/// The characteristics a behaviour's values give, before any effect and under no one's
/// control.
pub(crate) fn printed(from: &Behaviour) -> Chars {
    let cost = from.cost.as_deref().cloned();
    let colours = match (&from.colours, &cost) {
        (Some(named), _) => named.clone(),
        (None, Some(cost)) => cost.colours(),
        (None, None) => Vec::new(),
    };
    let set = |words: &[Word]| Arc::new(words.iter().copied().collect());
    Chars {
        name: from.name.as_str().into(),
        cost,
        colours: Arc::new(colours.into_iter().collect()),
        supertypes: set(&from.supertypes),
        types: set(&from.types),
        subtypes: set(&from.subtypes),
        power: from.power,
        toughness: from.toughness,
        defense: from
            .defense
            .map(|defense| i32::try_from(defense).unwrap_or(i32::MAX)),
        abilities: Arc::new(from.abilities.clone()),
        controller: 0,
    }
}

/// The values a copy of an object would take: the face it shows of its copiable values.
pub(crate) fn face(object: &Object) -> &Arc<Behaviour> {
    let back = object.copiable.back.as_ref();
    back.filter(|_| object.transformed)
        .unwrap_or(&object.copiable)
}

/// The values a copy takes: those copied, with the changes the copying effect names, which
/// become part of what the copy is. A copy has no other face.
pub(crate) fn excepted(values: &Arc<Behaviour>, except: &[Modification]) -> Arc<Behaviour> {
    let mut copy = Behaviour {
        back: None,
        worked: Default::default(),
        ..(**values).clone()
    };
    let add = |held: &mut Vec<Word>, more: &[Word]| {
        for word in more {
            if !held.contains(word) {
                held.push(*word);
            }
        }
    };
    for change in except {
        match change {
            Modification::Name(name) => copy.name.clone_from(name),
            Modification::SetTypes(types) => copy.types = types.clone(),
            Modification::AddTypes(types) => add(&mut copy.types, types),
            Modification::SetSubtypes(types) => copy.subtypes = types.clone(),
            Modification::AddSubtypes(types) => add(&mut copy.subtypes, types),
            Modification::AddSupertypes(types) => add(&mut copy.supertypes, types),
            Modification::SetColours(colours) => copy.colours = Some(colours.clone()),
            Modification::AddColours(colours) => {
                let mut held: Vec<Word> = values.chars().colours.iter().copied().collect();
                add(&mut held, colours);
                copy.colours = Some(held);
            }
            Modification::LoseAllAbilities => copy.abilities.clear(),
            Modification::Gain(abilities) => copy.abilities.extend(abilities.iter().cloned()),
            Modification::SetPowerToughness(Amount::Fixed(power), Amount::Fixed(toughness)) => {
                (copy.power, copy.toughness) = (Some(*power), Some(*toughness));
            }
            _ => {}
        }
    }
    Arc::new(copy)
}

/// An object's characteristics before any effect: its copiable values.
pub(crate) fn base(object: &Object) -> Chars {
    let mut chars = face(object).held_by(object.controller);
    // A transformed or flipped permanent's mana value is that of its front face, and a
    // melded permanent's is the total of its two cards' front faces (713.5c).
    if object.transformed
        && matches!(
            object.copiable.back_kind,
            BackKind::Transforms | BackKind::Flips | BackKind::Melds
        )
    {
        chars.cost.clone_from(&object.copiable.chars().cost);
        if let Some((_, other)) = &object.melded {
            let both = chars.cost.clone().unwrap_or_default();
            chars.cost = Some(both.plus(&other.chars().cost.clone().unwrap_or_default()));
        }
    }
    // A split card has both halves' characteristics together everywhere but on the stack,
    // where it is the half that was cast, or both halves when it was cast fused.
    let fused = object.spell.as_ref().is_some_and(|spell| spell.fused);
    let split =
        object.copiable.back_kind == BackKind::Split && (object.zone != Zone::STACK || fused);
    if let Some(right) = object.copiable.back.as_ref().filter(|_| split) {
        let right = right.chars();
        let join = |left: &Arc<Words>, right: &Arc<Words>| {
            Arc::new(left.iter().chain(right.iter()).copied().collect())
        };
        chars.cost = match (&chars.cost, &right.cost) {
            (Some(left), Some(right)) => Some(left.plus(right)),
            (left, right) => left.clone().or(right.clone()),
        };
        chars.name = format!("{}{SPLIT_NAME}{}", chars.name, right.name).into();
        chars.colours = join(&chars.colours, &right.colours);
        chars.types = join(&chars.types, &right.types);
        chars.subtypes = join(&chars.subtypes, &right.subtypes);
        chars.abilities = Arc::new([&chars.abilities[..], &right.abilities[..]].concat());
    }
    chars
}

/// An object's characteristics where no other object's effects reach: its copiable values
/// and what its own characteristic-defining abilities make of them, counted against the
/// game as `look` sees it.
///
/// Without such abilities they depend on the object alone, and are kept with it.
pub(crate) fn alone<'a>(look: &Look<'a>, object: &'a Object) -> Cow<'a, Chars> {
    if let Some(own) = object.own.get() {
        return Cow::Borrowed(own);
    }
    let mut chars = base(object);
    stand_for(look.game, &mut chars, true);
    let abilities = Arc::clone(&chars.abilities);
    let defining = abilities.iter().filter(|ability| defines(ability));
    let made = defining.filter_map(|ability| continuous(ability));
    let mut changes: Vec<&Modification> = made.flat_map(|(_, modify)| modify).collect();
    changes.sort_by_key(|change| layer(change));
    // Other objects out of view are read as printed, so two such objects counting each
    // other cannot ask about each other for ever.
    let plain = Look {
        plain: true,
        ..*look
    };
    let ctx = Ctx::of(object.id, object.controller).with(Target::Object(object.id));
    for change in &changes {
        let numbers = Numbers::read(&plain, &ctx, change);
        change_one(look.game, &mut chars, change, &numbers);
    }
    stand_for(look.game, &mut chars, false);
    if changes.is_empty() {
        Cow::Borrowed(object.own.get_or_init(|| chars))
    } else {
        Cow::Owned(chars)
    }
}

/// The characteristics an object out of view has with the static effects that reach it
/// there, applied in the order of their layers (613.1, 613.7).
pub(crate) fn reached<'a>(look: &Look<'a>, object: &Object, own: Cow<'a, Chars>) -> Cow<'a, Chars> {
    // Whether an effect reaches an object is read from what the object is alone, so that
    // reading it cannot ask about the effect again.
    let alone = Look {
        reach: &[],
        ..*look
    };
    let at = Target::Object(object.id);
    let mut changes: Vec<(Ctx, &Modification)> = Vec::new();
    for reach in look.reach {
        if let Some((affects, modify)) = continuous(&reach.ability) {
            let ctx = Ctx::of(reach.source, reach.controller);
            if alone.picks(&ctx, affects, at) {
                changes.extend(modify.iter().map(|change| (ctx.with(at), change)));
            }
        }
    }
    if changes.is_empty() {
        return own;
    }
    changes.sort_by_key(|(_, change)| layer(change));
    let mut chars = own.into_owned();
    for (ctx, change) in changes {
        change_one(
            look.game,
            &mut chars,
            change,
            &Numbers::read(&alone, &ctx, change),
        );
    }
    Cow::Owned(chars)
}

/// The static effects among those found that reach objects in every zone.
fn reaching(found: &[Pending]) -> Vec<Reach> {
    let reaches = |effect: &Pending| {
        let ability = effect.ability.as_ref()?;
        match continuous(ability)? {
            (Selector::Each(filter), _) if filter.anywhere => Some(Reach {
                source: effect.source,
                controller: effect.controller,
                ability: Arc::clone(ability),
            }),
            _ => None,
        }
    };
    found.iter().filter_map(reaches).collect()
}

/// Whether an ability defines its own object's characteristics.
fn defines(ability: &Ability) -> bool {
    matches!(
        ability,
        Ability::Static {
            characteristic_defining: true,
            ..
        }
    )
}

/// Whether a static ability a keyword stands for applies before the layer that adds and
/// removes abilities: one that defines its object's characteristics, or one whose every
/// change comes in an earlier layer, as living metal's type does.
fn early(ability: &Ability) -> bool {
    defines(ability)
        || continuous(ability)
            .is_some_and(|(_, modify)| modify.iter().all(|change| layer(change) < Layer::Ability))
}

/// Give an object the abilities its keywords stand for: with `early`, those whose effects
/// apply before the layer that adds and removes abilities, so they are given before the
/// layers begin, and one that defines characteristics applies in its layer before any other
/// effect there as its object's own do (604.3, 613.3); without, the rest, which it has from
/// the layer that adds and removes abilities on, where keywords an effect gave it stand for
/// theirs too. An early effect keeps applying when a later layer takes the keyword away
/// (613.6), and a keyword an effect gives stands for none, its layers having passed.
/// Returns whether a static ability was given.
fn stand_for(game: &Game, chars: &mut Chars, early: bool) -> bool {
    let mut more = Vec::new();
    (game.rules.keywords)(chars, &mut more);
    more.retain(|ability| self::early(ability) == early);
    let statics = more
        .iter()
        .any(|ability| matches!(**ability, Ability::Static { .. }));
    if !more.is_empty() {
        Arc::make_mut(&mut chars.abilities).append(&mut more);
    }
    statics
}

/// What a static ability that makes a continuous effect selects and does.
fn continuous(ability: &Ability) -> Option<(&Selector, &[Modification])> {
    match ability {
        Ability::Static {
            effect: StaticEffect::Continuous { affects, modify },
            ..
        } => Some((affects, modify)),
        _ => None,
    }
}

/// One continuous effect waiting to be applied in a layer.
#[derive(Clone)]
struct Pending<'a> {
    source: ObjectId,
    controller: PlayerId,
    timestamp: u64,
    defining: bool,
    /// The ability a static effect comes from; a spell's or ability's effect has none.
    ability: Option<Arc<Ability>>,
    /// What an effect a resolved spell or ability left behind does. A static effect's is
    /// read from its ability.
    floating: &'a [Modification],
    /// The objects affected, once the effect has begun to apply or where it was fixed
    /// from the start.
    fixed: Option<Vec<ObjectId>>,
}

impl Pending<'_> {
    /// What tells the effect from every other: its source, the ability it comes from by
    /// address (none for an effect a resolved spell or ability left behind), and its
    /// timestamp.
    fn key(&self) -> (ObjectId, usize, u64) {
        let ability = self
            .ability
            .as_ref()
            .map_or(0, |ability| Arc::as_ptr(ability) as usize);
        (self.source, ability, self.timestamp)
    }

    fn ctx(&self) -> Ctx<'static> {
        Ctx::of(self.source, self.controller)
    }

    fn modify(&self) -> &[Modification] {
        let made = self.ability.as_deref().and_then(continuous);
        made.map_or(self.floating, |(_, modify)| modify)
    }

    /// Whether the ability behind the effect is still there to make it.
    fn exists(&self, game: &Game, chars: &BTreeMap<ObjectId, Chars>) -> bool {
        let Some(ability) = &self.ability else {
            return true;
        };
        let held = chars.get(&self.source).is_some_and(|source| {
            source
                .abilities
                .iter()
                .any(|other| Arc::ptr_eq(other, ability))
        });
        let holds = match &**ability {
            Ability::Static {
                condition: Some(condition),
                ..
            } => {
                let (paid, x) = game.cast_with(self.source);
                let ctx = Ctx {
                    paid,
                    x,
                    ..self.ctx()
                };
                Look::over(game, chars).holds(&ctx, condition)
            }
            _ => true,
        };
        held && holds
    }

    fn affected(&self, game: &Game, chars: &BTreeMap<ObjectId, Chars>) -> Vec<ObjectId> {
        if let Some(fixed) = &self.fixed {
            return fixed.clone();
        }
        let (selector, _) = self
            .ability
            .as_deref()
            .and_then(continuous)
            .expect("an effect that is not fixed selects");
        let found = Look::over(game, chars).select(&self.ctx(), selector);
        let objects = found.into_iter().filter_map(Target::object);
        objects.filter(|id| chars.contains_key(id)).collect()
    }

    fn in_layer(&self, at: Layer) -> impl Iterator<Item = &Modification> {
        self.modify()
            .iter()
            .filter(move |change| layer(change) == at)
    }

    fn apply(
        &self,
        game: &Game,
        chars: &mut BTreeMap<ObjectId, Chars>,
        at: Layer,
        to: &[ObjectId],
    ) {
        for change in self.in_layer(at) {
            apply(game, chars, &self.ctx(), change, to);
        }
    }
}

/// The numbers, the player, and the colour a change names, read before anything is
/// changed, so one object's change cannot alter what the next object gets.
struct Numbers {
    pair: (i32, i32),
    player: Option<PlayerId>,
    colour: Option<Word>,
}

impl Numbers {
    fn read(look: &Look, ctx: &Ctx, change: &Modification) -> Self {
        let pair = match change {
            Modification::DefinePowerToughness(power, toughness)
            | Modification::SetPowerToughness(power, toughness)
            | Modification::AddPowerToughness(power, toughness) => {
                (look.amount(ctx, power), look.amount(ctx, toughness))
            }
            Modification::AddDefense(defense) => (look.amount(ctx, defense), 0),
            _ => (0, 0),
        };
        let player = match change {
            Modification::Control(who) => look.player(ctx, who),
            _ => None,
        };
        let colour = match change {
            Modification::AddChosenColour => look.game.chosen_colour(ctx.source),
            _ => None,
        };
        Self {
            pair,
            player,
            colour,
        }
    }
}

/// Make one change to one object.
fn change_one(game: &Game, object: &mut Chars, change: &Modification, numbers: &Numbers) {
    let (power, toughness) = numbers.pair;
    match change {
        Modification::Control(_) => object.controller = numbers.player.unwrap_or(object.controller),
        Modification::SetLandTypes(types) => {
            let subtypes = Arc::make_mut(&mut object.subtypes);
            subtypes.retain(|subtype| !game.extra().land_types().contains(&subtype.as_str()));
            subtypes.extend(types.iter().cloned());
            object.abilities = Arc::default();
        }
        Modification::ChangeText { from, to } => {
            if object.subtypes.contains(from) {
                let subtypes = Arc::make_mut(&mut object.subtypes);
                subtypes.remove(from);
                subtypes.insert(*to);
            }
            object.abilities = Arc::new(reworded(&object.abilities, from, to));
        }
        Modification::SetTypes(types) => object.types = Arc::new(types.iter().cloned().collect()),
        Modification::AddTypes(types) => {
            Arc::make_mut(&mut object.types).extend(types.iter().cloned())
        }
        Modification::SetSubtypes(types) => {
            let subtypes = Arc::make_mut(&mut object.subtypes);
            subtypes.retain(|subtype| game.extra().land_types().contains(&subtype.as_str()));
            subtypes.extend(types.iter().cloned());
        }
        Modification::AddSubtypes(types) => {
            Arc::make_mut(&mut object.subtypes).extend(types.iter().cloned())
        }
        Modification::AddSupertypes(types) => {
            Arc::make_mut(&mut object.supertypes).extend(types.iter().cloned())
        }
        Modification::SetColours(colours) => {
            object.colours = Arc::new(colours.iter().cloned().collect())
        }
        Modification::AddColours(colours) => {
            Arc::make_mut(&mut object.colours).extend(colours.iter().cloned())
        }
        Modification::AddChosenColour => {
            if let Some(colour) = numbers.colour {
                Arc::make_mut(&mut object.colours).insert(colour);
            }
        }
        Modification::Name(name) => object.name = name.as_str().into(),
        // What an object can't gain is read once its layer is done; see `bar`.
        Modification::LifeCantChange | Modification::CantGain(_) => {}
        Modification::LoseAllAbilities => object.abilities = Arc::default(),
        Modification::Lose(words) => {
            let lost = |ability: &Arc<Ability>| {
                ability.keyword().is_some_and(|word| words.contains(&word))
            };
            if object.abilities.iter().any(lost) {
                Arc::make_mut(&mut object.abilities).retain(|ability| !lost(ability));
            }
        }
        Modification::Gain(abilities) => {
            Arc::make_mut(&mut object.abilities).extend(abilities.iter().cloned())
        }
        Modification::DefinePowerToughness(..) | Modification::SetPowerToughness(..) => {
            (object.power, object.toughness) = (Some(power), Some(toughness));
        }
        Modification::AddPowerToughness(..) => {
            object.power = object.power.map(|had| had + power);
            object.toughness = object.toughness.map(|had| had + toughness);
        }
        Modification::SwitchPowerToughness => {
            (object.power, object.toughness) = (object.toughness, object.power);
        }
        Modification::AddDefense(_) => object.defense = object.defense.map(|had| had + power),
    }
}

/// Make one change to the objects it affects.
fn apply(
    game: &Game,
    chars: &mut BTreeMap<ObjectId, Chars>,
    ctx: &Ctx,
    change: &Modification,
    to: &[ObjectId],
) {
    let look = Look::over(game, chars);
    let read = |id: &ObjectId| Numbers::read(&look, &ctx.with(Target::Object(*id)), change);
    let numbers: Vec<Numbers> = to.iter().map(read).collect();
    for (id, numbers) in to.iter().zip(&numbers) {
        if let Some(object) = chars.get_mut(id) {
            change_one(game, object, change, numbers);
        }
    }
}

/// The static effects the objects in view make, as the view now stands.
fn statics(game: &Game, chars: &BTreeMap<ObjectId, Chars>) -> Vec<Pending<'static>> {
    let mut found = Vec::new();
    for (id, object) in chars {
        let Some(held) = game.object(*id) else {
            continue;
        };
        for ability in object.abilities.iter() {
            if let Ability::Static {
                zone,
                characteristic_defining,
                effect: StaticEffect::Continuous { .. },
                ..
            } = &**ability
                && (*zone == held.zone || *characteristic_defining)
            {
                found.push(Pending {
                    source: *id,
                    controller: object.controller,
                    timestamp: held.timestamp,
                    defining: *characteristic_defining,
                    ability: Some(Arc::clone(ability)),
                    floating: &[],
                    fixed: None,
                });
            }
        }
    }
    found
}

/// The effects resolved spells and abilities left behind that still last.
fn floating(game: &Game) -> Vec<Pending<'_>> {
    // An effect on a player changes no object's characteristics.
    let on_objects = game
        .effects()
        .iter()
        .filter(|effect| effect.affected.object().is_some());
    let lasting = on_objects.filter(|effect| {
        let source_stays = game
            .object(effect.source)
            .is_some_and(|source| source.zone == Zone::BATTLEFIELD);
        effect.duration != Duration::WhileOnBattlefield || source_stays
    });
    let pending = lasting.map(|effect| Pending {
        source: effect.source,
        controller: effect.controller,
        timestamp: effect.timestamp,
        defining: false,
        ability: None,
        floating: &effect.modify,
        fixed: effect.affected.object().map(|id| vec![id]),
    });
    pending.collect()
}

/// Whether applying `other` first would change whether `effect` exists, what it applies
/// to, or what it does there.
fn depends(
    game: &Game,
    chars: &BTreeMap<ObjectId, Chars>,
    at: Layer,
    effect: &Pending,
    other: &Pending,
) -> bool {
    if effect.defining != other.defining {
        return false;
    }
    let outcome = |view: &BTreeMap<ObjectId, Chars>| {
        let exists = effect.exists(game, view);
        let affected = effect.affected(game, view);
        let mut after = view.clone();
        effect.apply(game, &mut after, at, &affected);
        let changed: Vec<_> = affected.iter().map(|id| after.get(id).cloned()).collect();
        (exists, affected, changed)
    };
    let mut with_other = chars.clone();
    other.apply(game, &mut with_other, at, &other.affected(game, chars));
    let (exists, affected, changed) = outcome(chars);
    let (exists_after, affected_after, changed_after) = outcome(&with_other);
    // What the effect does is compared on the objects the other effect left alone, so that
    // two effects changing the same value do not each seem to depend on the other.
    let untouched = |id: &ObjectId| chars.get(id) == with_other.get(id);
    let does = |ids: &[ObjectId], results: &[Option<Chars>]| -> Vec<Option<Chars>> {
        let kept = ids.iter().zip(results).filter(|(id, _)| untouched(id));
        kept.map(|(_, result)| result.clone()).collect()
    };
    exists != exists_after
        || affected != affected_after
        || does(&affected, &changed) != does(&affected_after, &changed_after)
}

/// The place in `waiting` of the effect to apply next.
fn next(game: &Game, chars: &BTreeMap<ObjectId, Chars>, at: Layer, waiting: &[&Pending]) -> usize {
    let defining = waiting.iter().any(|effect| effect.defining);
    // Where the game's rules say so, an effect that takes abilities away goes before every
    // effect that gives one, so that it takes away none another effect gave (6.3.6).
    let alike = |i: &usize| waiting[*i].defining == defining;
    let removing = |i: &usize| waiting[*i].in_layer(at).any(removes);
    let first = game.rules.interactions.removals_first
        && (0..waiting.len()).any(|i| alike(&i) && removing(&i));
    let group: Vec<usize> = (0..waiting.len())
        .filter(|i| alike(i) && (!first || removing(i)))
        .collect();
    let free: Vec<usize> = if group.len() < 2 {
        group.clone()
    } else {
        let waits = |i: &usize| {
            group
                .iter()
                .any(|j| i != j && depends(game, chars, at, waiting[*i], waiting[*j]))
        };
        group.iter().copied().filter(|i| !waits(i)).collect()
    };
    // Effects that all wait on one another are applied in the order they began.
    let from = if free.is_empty() { group } else { free };
    from.into_iter()
        .min_by_key(|i| waiting[*i].timestamp)
        .expect("something is waiting")
}

/// Apply in one layer, in order, each waiting effect that changes something there, and
/// return the static effects that began to apply, each with the objects it began on.
fn apply_layer<'a>(
    game: &Game,
    chars: &mut BTreeMap<ObjectId, Chars>,
    at: Layer,
    mut waiting: Vec<&Pending<'a>>,
) -> Vec<Pending<'a>> {
    waiting.retain(|effect| effect.in_layer(at).next().is_some());
    // The abilities each object had before the layer, which are all an effect that says
    // an object can't gain a keyword lets it keep of that keyword.
    let barring = waiting.iter().any(|effect| effect.in_layer(at).any(bars));
    let before: BTreeMap<ObjectId, Arc<Vec<Arc<Ability>>>> = if barring {
        let held = chars.iter();
        held.map(|(id, object)| (*id, Arc::clone(&object.abilities)))
            .collect()
    } else {
        BTreeMap::new()
    };
    let mut barred = Vec::new();
    let mut started = Vec::new();
    while !waiting.is_empty() {
        let effect = waiting.remove(next(game, chars, at, &waiting));
        let fixed = effect.fixed.is_some() && effect.ability.is_some();
        if fixed || effect.exists(game, chars) {
            let affected = effect.affected(game, chars);
            effect.apply(game, chars, at, &affected);
            for change in effect.in_layer(at) {
                if let Modification::CantGain(words) = change {
                    barred.push((affected.clone(), words.clone()));
                }
            }
            if !fixed && effect.ability.is_some() {
                started.push(Pending {
                    fixed: Some(affected),
                    ..effect.clone()
                });
            }
        }
    }
    bar(chars, &before, &barred);
    started
}

/// Whether a change says an object can't gain something.
fn bars(change: &Modification) -> bool {
    matches!(change, Modification::CantGain(_))
}

/// Take from each object that can't gain a keyword every instance of it it gained in the
/// layer, keeping those it had before: an effect that says a property can't be added
/// applies before every effect that would add it (6.3.1, 6.3.7).
fn bar(
    chars: &mut BTreeMap<ObjectId, Chars>,
    before: &BTreeMap<ObjectId, Arc<Vec<Arc<Ability>>>>,
    barred: &[(Vec<ObjectId>, Vec<Word>)],
) {
    for (affected, words) in barred {
        for id in affected {
            if let (Some(object), Some(had)) = (chars.get_mut(id), before.get(id)) {
                let gained = |ability: &Arc<Ability>| {
                    ability.keyword().is_some_and(|word| words.contains(&word))
                        && !had.iter().any(|held| Arc::ptr_eq(held, ability))
                };
                if object.abilities.iter().any(gained) {
                    Arc::make_mut(&mut object.abilities).retain(|ability| !gained(ability));
                }
            }
        }
    }
}

/// Whether a change takes abilities away.
fn removes(change: &Modification) -> bool {
    matches!(
        change,
        Modification::Lose(_) | Modification::LoseAllAbilities
    )
}

/// Compute every characteristic from the state.
pub(crate) fn compute(game: &Game) -> Derived {
    // Emblems work from the command zone, and their static abilities apply from there.
    let emblems = game.command().iter().filter(|id| {
        game.object(**id)
            .is_some_and(|object| object.card.is_none())
    });
    let visible = game.battlefield().iter().chain(game.stack()).chain(emblems);
    let mut chars: BTreeMap<ObjectId, Chars> = visible
        .filter_map(|id| game.object(*id).map(|object| (*id, base(object))))
        .collect();
    for object in chars.values_mut() {
        stand_for(game, object, true);
    }
    // The effects that have begun to apply, each with the objects it began on.
    let mut begun: Vec<Pending> = Vec::new();
    let lasting = floating(game);
    let mut reads = Reads::default();
    let mut reach = Vec::new();
    for at in LAYERS {
        let found = statics(game, &chars);
        if at == Layer::Switch {
            reach = reaching(&found);
        }
        let mut waiting: Vec<&Pending> = begun.iter().collect();
        let mut known: BTreeSet<_> = begun.iter().map(Pending::key).collect();
        for effect in &found {
            reads = reads
                | effect
                    .ability
                    .as_deref()
                    .map_or(Reads::default(), Reads::of);
            if known.insert(effect.key()) {
                waiting.push(effect);
            }
        }
        waiting.extend(&lasting);
        let mut started = apply_layer(game, &mut chars, at, waiting);
        let mut statics_read = false;
        if at == Layer::Type {
            for object in chars.values_mut() {
                let more = (game.rules.intrinsic)(object);
                if !more.is_empty() {
                    Arc::make_mut(&mut object.abilities).extend(more);
                }
            }
        }
        if at == Layer::Ability {
            for object in chars.values_mut() {
                statics_read |= stand_for(game, object, false);
            }
        }
        // A static ability a keyword stands for that adds or removes abilities applies
        // after the others of the layer, since it exists only once the keywords are read.
        if at == Layer::Ability && statics_read {
            let later = statics(game, &chars);
            let fresh: Vec<&Pending> = later
                .iter()
                .filter(|effect| !known.contains(&effect.key()))
                .collect();
            let made = fresh.iter().filter_map(|effect| effect.ability.as_deref());
            reads = made.fold(reads, |reads, ability| reads | Reads::of(ability));
            started.extend(apply_layer(game, &mut chars, at, fresh));
        }
        begun.append(&mut started);
        if at == Layer::Set {
            counters(game, &mut chars);
        }
    }
    Derived {
        objects: chars,
        reads,
        reach,
    }
}

/// Counters that change a number of the object's, which count among the effects that
/// modify: Magic's `+1/+1` and `-1/-1`, which change power and toughness, and Flesh and
/// Blood's, a number and the property it changes, such as `+1 power` or `-1 defense`.
fn counters(game: &Game, chars: &mut BTreeMap<ObjectId, Chars>) {
    for (id, object) in chars.iter_mut() {
        let Some(held) = game.object(*id).map(|held| &held.counters) else {
            continue;
        };
        for (kind, count) in held {
            let count = i32::try_from(*count).unwrap_or(i32::MAX);
            let (power, toughness, defense) = match kind.as_str() {
                "+1/+1" => (count, count, 0),
                "-1/-1" => (-count, -count, 0),
                named => match named
                    .split_once(' ')
                    .map(|(by, what)| (by.parse::<i32>(), what))
                {
                    Some((Ok(by), "power")) => (by * count, 0, 0),
                    Some((Ok(by), "defense")) => (0, 0, by * count),
                    _ => (0, 0, 0),
                },
            };
            object.power = object.power.map(|had| had + power);
            object.toughness = object.toughness.map(|had| had + toughness);
            object.defense = object.defense.map(|had| had + defense);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(ability: &Arc<Ability>, timestamp: u64) -> Pending<'static> {
        Pending {
            source: ObjectId(1),
            controller: 0,
            timestamp,
            defining: false,
            ability: Some(Arc::clone(ability)),
            floating: &[],
            fixed: None,
        }
    }

    #[test]
    fn two_effects_whose_pointer_and_timestamp_mix_alike_have_different_keys() {
        let flying: Ability = serde_json::from_str(r#"{"kind": "keyword", "keyword": "flying"}"#)
            .expect("the ability reads");
        let (one, two) = (Arc::new(flying.clone()), Arc::new(flying));
        let address = |ability: &Arc<Ability>| Arc::as_ptr(ability) as u64;
        // The timestamps differ exactly as the two addresses do.
        let later = address(&one) ^ address(&two) ^ 3;
        assert_ne!(effect(&one, 3).key(), effect(&two, later).key());
    }
}
