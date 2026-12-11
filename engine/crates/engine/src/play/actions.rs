//! What a player with priority may do, and doing it.

use std::borrow::Cow;
use std::sync::Arc;

use super::Illegal;
use super::cast::face_down;
use super::sources::Means;
use crate::choice::{Choice, Chooser};
use crate::derive::Chars;
use crate::eval::Ctx;
use crate::event::{Event, Move};
use crate::language::{Ability, BackKind, Cost, Effect, StaticEffect, Trigger, Zone};
use crate::state::{Asks, Game, ObjectId, PlayerId, Target, What};

impl Game {
    /// Whether an effect now stops spells and abilities that are not mana abilities; and
    /// whether one stops the player from casting spells (702.50a).
    pub(super) fn silenced(&self, player: PlayerId) -> (bool, bool) {
        let look = self.look();
        let mut found = (false, false);
        for (id, chars) in &self.derived().objects {
            let zone = self.object(*id).map(|object| object.zone);
            for ability in chars.abilities.iter() {
                if let Ability::Static {
                    zone: works,
                    effect,
                    ..
                } = &**ability
                    && Some(*works) == zone
                {
                    match effect {
                        StaticEffect::NoSpellsOrAbilities => found = (true, true),
                        StaticEffect::NoSpells { who } => {
                            let ctx = Ctx::of(*id, chars.controller);
                            found.1 |= look.whose(&ctx, *who, player);
                        }
                        _ => {}
                    }
                }
            }
        }
        found
    }

    /// Whether a creature came under its controller's control since that player's turn
    /// began, and so cannot attack or pay a cost by tapping or untapping.
    pub fn sick(&self, id: ObjectId) -> bool {
        let (Some(object), Some(chars)) = (self.object(id), self.derived().objects.get(&id)) else {
            return false;
        };
        chars.is(word!("creature"))
            && !chars.has_keyword(word!("haste"))
            && object.control_since > self.player(chars.controller).turn_began
    }

    /// Whether the player could now cast a sorcery: in Flesh and Blood, take an action.
    pub fn own_time(&self, player: PlayerId) -> bool {
        player == self.active && self.stack().is_empty() && (self.rules.main_phase)(self)
    }

    /// Everything the player may do with priority, passing first.
    pub fn actions(&self, player: PlayerId) -> Vec<Choice> {
        let mut options = vec![Choice::Pass];
        if self.player(player).lost {
            return options;
        }
        let look = self.look();
        let means = Means::of(player);
        let (silenced, barred) = self.silenced(player);
        let own_time = self.own_time(player);
        let timely = |chars: &Chars| (self.rules.timely)(self, player, chars);
        // A card is cast from where the rules or an effect allow: the engine's own zones,
        // then each zone of the game's own its rules let a player play from.
        let own = [Zone::HAND, Zone::GRAVEYARD, Zone::EXILE, Zone::COMMAND];
        let hands = self.rules.zones.hands().iter().copied();
        let declared = hands.filter(|zone| !own.contains(zone));
        for zone in own.into_iter().chain(declared) {
            let held = self.zone(zone, player).iter().filter(|_| !silenced);
            for card in held.filter(|card| self.object(**card).is_some_and(|c| c.owner == player)) {
                let (Some(object), Some(chars)) = (self.object(*card), look.of(*card)) else {
                    continue;
                };
                // A modal double-faced card and a split card may be cast as their other face
                // or half from wherever they may be cast, and an Adventurer card from a hand
                // (709.3, 712.11, 715.3).
                let other =
                    object
                        .copiable
                        .back
                        .as_ref()
                        .filter(|_| match object.copiable.back_kind {
                            BackKind::Modal | BackKind::Split => true,
                            BackKind::Adventure => zone == Zone::HAND,
                            _ => false,
                        });
                let other = other.map(|back| Cow::Owned(back.held_by(player)));
                // A split card is cast as one half alone.
                let split = object.copiable.back_kind == BackKind::Split;
                let chars = if split {
                    Cow::Owned(object.copiable.held_by(player))
                } else {
                    chars
                };
                let commander = zone == Zone::COMMAND && self.commander(*card).is_some();
                let permitted = |way: Option<&str>| {
                    object.permit.as_ref().is_some_and(|permit| {
                        permit.way.as_deref() == way && self.turn >= permit.turn
                    })
                };
                // A keyword may give leave to cast the card from where it is, as retrace does
                // from the graveyard. Wherever the card may be cast from, an alternative cost
                // of the hand may be paid there too, unless only from a hand (118.9).
                let in_hand = self.rules.zones.hands().contains(&zone);
                let leave = !in_hand
                    && chars.abilities.iter().any(|ability| {
                        matches!(&**ability, Ability::CastFrom { from, .. } if *from == zone)
                    });
                let castable = in_hand || commander || permitted(None) || leave;
                // A split card with fuse may be cast from a hand as both its halves.
                let fused =
                    !barred && split && zone == Zone::HAND && chars.has_keyword(word!("fuse")) && {
                        let both = crate::derive::base(object);
                        timely(&both) && self.can_cast(&means, *card, &both, None)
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
                    if chars.is(word!("land")) {
                        if zone == Zone::HAND && own_time && self.extra().may_play_land(player) {
                            options.push(Choice::PlayLand { card: *card, back });
                        }
                    } else if !barred {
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
                                    hand_only,
                                    permitted: needs,
                                    sorcery,
                                    ..
                                } if (*from == zone
                                    || *from == Zone::HAND && castable && !hand_only)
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
                                && self.can_cast(&means, *card, &chars, alternative.as_deref())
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
        options.extend(self.abilities(&means, silenced));
        options.extend(self.turnings(&means));
        options
    }

    /// The characteristics a card is cast with one way: a face-down spell's, when the way
    /// casts it face down, and its own otherwise.
    pub(super) fn shown<'c>(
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
    pub(super) fn turnings(&self, means: &Means) -> Vec<Choice> {
        let player = means.player;
        let mut options = Vec::new();
        for card in self.battlefield().iter().copied() {
            let held = self
                .derived()
                .objects
                .get(&card)
                .is_some_and(|chars| chars.controller == player);
            if let Some(object) = self.object(card).filter(|_| held) {
                for (mana_cost, cost, _) in self.face_up_costs(object) {
                    let costs = std::slice::from_ref(&cost);
                    if self.can_pay(means, card, None, &self.mana_of(costs), costs) {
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
    pub(super) fn face_up_costs(
        &self,
        object: &crate::state::Object,
    ) -> Vec<(bool, Cost, Vec<Effect>)> {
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
        if veil.manifested && real.is(word!("creature")) {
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
    pub(super) fn turn_face_up(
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
    pub(super) fn commander(&self, id: ObjectId) -> Option<u32> {
        let card = self.object(id)?.card?;
        self.extra().commander_casts(card).map(|_| card)
    }

    /// The abilities a player could activate now: every one, or only the mana abilities.
    pub(super) fn abilities(&self, means: &Means, only_mana: bool) -> Vec<Choice> {
        let player = means.player;
        let look = self.look();
        let own_time = self.own_time(player);
        let mut options = Vec::new();
        let zones = [
            Zone::HAND,
            Zone::GRAVEYARD,
            Zone::EXILE,
            Zone::COMMAND,
            Zone::SIDEBOARD,
        ];
        let elsewhere = zones.into_iter().flat_map(|zone| self.zone(zone, player));
        for source in self.battlefield().iter().chain(elsewhere).copied() {
            let (Some(chars), Some(object)) = (look.of(source), self.object(source)) else {
                continue;
            };
            let holds = if object.zone == Zone::BATTLEFIELD {
                chars.controller == player
            } else {
                object.owner == player
            };
            let allowed = holds && (self.rules.allows)(self, Asks::Activate(source));
            for (number, ability) in chars.abilities.iter().enumerate().filter(|_| allowed) {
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
                    && self.player(player).actions >= (self.rules.actions)(&chars, Some(ability))
                {
                    let costs = std::slice::from_ref(cost);
                    if self.can_pay(means, source, None, &self.mana_of(costs), costs)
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
        self.undoing(|game| {
            // A card played or cast as its other face shows that face from the start.
            if let Choice::PlayLand { card, back } | Choice::Cast { card, back, .. } = action
                && let Some(object) = game.object_mut(*card)
            {
                object.transformed = *back;
            }
            match action {
                Choice::PlayLand { card, .. } => game.play_land(player, *card, chooser),
                Choice::Cast {
                    card,
                    alternative,
                    fused,
                    ..
                } => game.cast(player, *card, alternative.as_deref(), *fused, chooser),
                Choice::Activate { source, ability } => {
                    game.activate(player, *source, *ability, chooser)
                }
                Choice::TurnFaceUp { card, mana_cost } => {
                    game.turn_face_up(player, *card, *mana_cost, chooser)
                }
                _ => Err(Illegal),
            }
        })
    }

    pub(super) fn play_land(
        &mut self,
        player: PlayerId,
        card: ObjectId,
        chooser: &mut dyn Chooser,
    ) -> Result<(), Illegal> {
        let name = self.name(card).ok_or(Illegal)?;
        let entering = Move {
            controller: Some(player),
            ..Move::to(card, Zone::BATTLEFIELD)
        };
        self.perform(Event::Move(entering), chooser)
            .ok_or(Illegal)?;
        self.extra_mut().played_land(player);
        self.note(player, What::PlayedLand(name));
        Ok(())
    }
}
