//! Abilities: what an item can do, and what doing it costs.

use std::sync::Arc;

use serde_json::Value;

use super::{Condition, Effect, Filter, Modification, Replacement, Selector, Trigger, Who, Zone};
use super::{hand, one};
use crate::is_zero;
use crate::mana::{ManaCost, Symbols};
use crate::word::Word;

grammar! {

/// One ability.
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ability {
    /// A word the game's rules give meaning to, such as `haste` or `flash`, with what the
    /// word is followed by: a cost (`ward {2}`, `equip {1}`), a number (`toxic 1`), or
    /// what it is from or of (`protection` from red, a kind of landwalk).
    Keyword {
        keyword: Word,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cost: Option<Cost>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amount: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<Filter>,
    },
    /// What an instant or sorcery does as it resolves. With modes, the modes chosen as it
    /// is cast add their targets after these and their effects after these.
    Spell {
        #[serde(default)]
        targets: Vec<TargetSpec>,
        #[serde(default)]
        effects: Vec<Effect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        modes: Option<Modes>,
    },
    /// What a permanent spell targets as it is cast and is attached to as it resolves.
    Enchant { target: TargetSpec },
    /// "Cost: effect." It is a mana ability when it has no target and could add mana.
    Activated {
        cost: Cost,
        #[serde(default)]
        targets: Vec<TargetSpec>,
        effects: Vec<Effect>,
        /// The zone the object is in when the ability may be activated.
        #[serde(default)]
        zone: Zone,
        /// Only when its controller could cast a sorcery: in Flesh and Blood, an action
        /// ability.
        #[serde(default)]
        sorcery: bool,
        /// At most once each turn.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        once_per_turn: bool,
        /// Only while this holds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        condition: Option<Condition>,
        /// A special action (116): once its cost is paid it is done at once, without using
        /// the stack.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        special: bool,
    },
    /// "When, whenever, or at": put on the stack the next time a player would get priority.
    /// One that triggers on mana being made and only adds mana resolves at once instead.
    Triggered {
        when: Trigger,
        /// The zone the object must be in for the ability to trigger, where it works from
        /// another zone than the battlefield: suspend from exile, an emblem from the command
        /// zone. Unless said, it works from the battlefield, and an object that has moved
        /// out of view is also asked about its own move.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        zone: Option<Zone>,
        /// An "if" checked both when the event happens and as the ability resolves.
        #[serde(default)]
        condition: Option<Condition>,
        /// A condition that is part of the trigger event, checked only when the event
        /// happens (603.2), as training's other attacking creature of greater power is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        event_condition: Option<Condition>,
        #[serde(default)]
        targets: Vec<TargetSpec>,
        effects: Vec<Effect>,
    },
    /// An ability that is simply true while the object is in the zone it works from.
    Static {
        /// Where the ability works; the battlefield unless said.
        #[serde(default)]
        zone: Zone,
        /// Whether it defines the object's own characteristics, and so works everywhere
        /// and applies before other effects of its layer.
        #[serde(default)]
        characteristic_defining: bool,
        #[serde(default)]
        condition: Option<Condition>,
        effect: StaticEffect,
    },
    /// A cost that may be paid in place of the mana cost, perhaps from another zone.
    AlternativeCost {
        name: String,
        cost: Cost,
        /// The zone the spell is cast from this way. A cost of the hand may be paid
        /// wherever else the card may be cast from, as from the command zone or by a
        /// keyword's leave (118.9), unless `hand_only`; a cost of another zone gives leave
        /// to cast the card from there.
        #[serde(default = "hand")]
        from: Zone,
        /// The cost may be paid only for a card cast from a hand, as its ability says
        /// "from your hand": warp's (702.185a).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hand_only: bool,
        /// Only for a card that an effect has given leave to be cast this way, from the turn
        /// the leave begins (`permit` on exiling), or that an effect casts this way as it
        /// resolves; never otherwise.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        permitted: bool,
        /// Only when its controller could cast a sorcery, whatever the card's type.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sorcery: bool,
        /// The spell is cast face down (708), as a nameless 2/2 creature.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face_down: Option<FaceDown>,
    },
    /// Leave to cast the card from a zone other than a hand, paying the cost in addition
    /// to its others, as retrace and jump-start give (702.81a, 702.133a). It is no cost in
    /// place of the mana cost: an alternative cost not tied to a zone may be paid with it.
    /// A spell cast by the leave was cast with its name.
    CastFrom {
        name: String,
        from: Zone,
        cost: Cost,
    },
    /// A cost paid on top of whichever cost is paid: required, or chosen as the spell is
    /// cast.
    AdditionalCost {
        name: String,
        cost: Cost,
        #[serde(default)]
        optional: bool,
        /// It may be paid any number of times, as replicate's is.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        repeat: bool,
    },
    /// As a spell that passes the filter is cast, its controller may reveal this card from
    /// their hand and pay this cost too, and the spell gets this card's effects after its
    /// own; the card stays in the hand (702.47).
    Splice { onto: Filter, cost: Cost },
    /// A cost its controller may pay, while it is a face-down permanent, to turn it face up
    /// as a special action (116.2b): morph's and disguise's.
    TurnFaceUp {
        cost: Cost,
        /// What happens as it is turned face up this way, as megamorph's +1/+1 counter.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        effects: Vec<Effect>,
    },
}

/// How a card is face down (708): a nameless 2/2 creature with no other characteristics,
/// and with ward {2} for one that was cloaked or cast disguised.
#[derive(Copy, Default, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FaceDown {
    #[default]
    Plain,
    Ward,
}

/// The modes of a modal spell, and how many of them its controller chooses.
#[serde(deny_unknown_fields)]
pub struct Modes {
    #[serde(default = "one")]
    pub at_least: u32,
    #[serde(default = "one")]
    pub at_most: u32,
    pub modes: Vec<Mode>,
    /// The name of an additional cost that, once its controller chooses to pay it, has
    /// every mode chosen, as entwine does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_with: Option<String>,
}

/// One mode. Its effects count its own targets from zero.
#[serde(deny_unknown_fields)]
pub struct Mode {
    #[serde(default)]
    pub targets: Vec<TargetSpec>,
    pub effects: Vec<Effect>,
}

/// What a static ability does.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StaticEffect {
    /// Changes the characteristics or the controller of the objects it affects.
    Continuous {
        affects: Selector,
        modify: Vec<Modification>,
    },
    /// Watches for an event and changes it before it happens.
    Replacement(Replacement),
    /// Makes spells cost more.
    CostIncrease {
        spells: Filter,
        mana: Symbols<ManaCost>,
    },
    /// Makes spells cost less, never below nothing: once, or once for each object that
    /// passes `per`. A spell's own reduction works from the stack, as affinity does.
    CostReduction {
        spells: Filter,
        mana: Symbols<ManaCost>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        per: Option<Filter>,
    },
    /// Stops players from casting spells and from activating abilities that are not mana
    /// abilities.
    NoSpellsOrAbilities,
    /// Lets its owner cast the card from their library while they search it, as an effect
    /// resolves (Panglacial Wurm). It works from the library.
    CastWhileSearching,
    /// Stops the players named, measured from the object's controller, from casting spells.
    NoSpells {
        #[serde(default)]
        who: Option<Who>,
    },
    /// Lets the spell's cost be paid in part with objects of its controller's that pass the
    /// filter, each given as said paying for one generic mana or, with `colours`, for one
    /// mana of one of its colours: convoke (702.51) and improvise tap them, delve (702.66)
    /// exiles them. It works on the spell as it is cast.
    PaidBy {
        give: Give,
        #[serde(default)]
        filter: Filter,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        colours: bool,
    },
}

/// How an object is given to pay for mana.
#[derive(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Give {
    Tap,
    Exile,
}

/// What a cost asks for. Every part named is paid.
#[derive(Default)]
#[serde(default, deny_unknown_fields)]
pub struct Cost {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana: Option<Symbols<ManaCost>>,
    /// Tap the object the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tap: bool,
    /// Untap the object the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub untap: bool,
    /// Sacrifice what is selected: `this`, or one of the payer's permanents chosen with
    /// `choose`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sacrifice: Option<Selector>,
    #[serde(skip_serializing_if = "is_zero")]
    pub life: u32,
    /// Discard cards from the payer's hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discard: Option<Pick>,
    /// Discard the card the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub discard_this: bool,
    /// Exile the card the ability is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exile_this: bool,
    /// Exile the payer's cards from the zone the filter names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exile: Option<Pick>,
    /// Tap untapped permanents the payer controls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_others: Option<Pick>,
    /// Return permanents the payer controls to their owners' hands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_to_hand: Option<Pick>,
    /// Remove counters from the object the ability is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remove_counters: Option<Counters>,
    /// Put counters on the object the ability is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put_counters: Option<Counters>,
    /// Add this many loyalty counters, or remove them when it is negative. A cost in
    /// loyalty makes the ability a loyalty ability.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<i32>,
    /// Behold an object that passes the filter (701.4): choose a permanent the payer
    /// controls, or reveal a card from their hand, that passes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behold: Option<Filter>,
}

/// A number of the payer's objects, chosen by the payer from those that pass the filter.
#[serde(deny_unknown_fields)]
pub struct Pick {
    #[serde(default = "one")]
    pub count: u32,
    /// Objects are picked until their total power is at least this, whatever their count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<u32>,
    /// Objects are picked until their total mana value is at least this, whatever their
    /// count, as collecting evidence has it (701.59).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_value: Option<u32>,
    #[serde(default)]
    pub filter: Filter,
}

/// A number of counters of a kind.
#[serde(deny_unknown_fields)]
pub struct Counters {
    pub counter: Word,
    #[serde(default = "one")]
    pub count: u32,
}

/// What a spell or ability may target, chosen as it is put on the stack.
#[derive(Default)]
#[serde(default, deny_unknown_fields)]
pub struct TargetSpec {
    /// Whether a player may be the target.
    pub players: bool,
    /// The objects that may be the target; none when absent.
    pub objects: Option<Filter>,
    /// "Up to one": the slot may be left without a target.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
}

}

impl Ability {
    /// A keyword with nothing after it.
    pub fn keyword_of(word: Word) -> Self {
        Ability::Keyword {
            keyword: word,
            cost: None,
            amount: None,
            filter: None,
        }
    }

    /// A triggered ability with no target or condition, working from the battlefield.
    pub fn triggered(when: Trigger, effects: Vec<Effect>) -> Self {
        Ability::Triggered {
            when,
            zone: None,
            condition: None,
            event_condition: None,
            targets: Vec::new(),
            effects,
        }
    }

    /// An activated ability with no target or condition, working from the battlefield at
    /// any time its controller has priority.
    pub fn activated(cost: Cost, effects: Vec<Effect>) -> Self {
        Ability::Activated {
            cost,
            targets: Vec::new(),
            effects,
            zone: Zone::BATTLEFIELD,
            sorcery: false,
            once_per_turn: false,
            condition: None,
            special: false,
        }
    }

    /// A static ability with no condition, working from the battlefield.
    pub fn static_ability(effect: StaticEffect) -> Self {
        Ability::Static {
            zone: Zone::BATTLEFIELD,
            characteristic_defining: false,
            condition: None,
            effect,
        }
    }

    /// An alternative cost of the name, paid to cast the card from the hand.
    pub fn alternative_cost(name: &str, cost: Cost) -> Self {
        Ability::AlternativeCost {
            name: name.to_owned(),
            cost,
            from: Zone::HAND,
            hand_only: false,
            permitted: false,
            sorcery: false,
            face_down: None,
        }
    }

    /// An additional cost of the name, which the caster may choose to pay once.
    pub fn optional_cost(name: &str, cost: Cost) -> Self {
        Ability::AdditionalCost {
            name: name.to_owned(),
            cost,
            optional: true,
            repeat: false,
        }
    }

    /// The ability, working from the zone: an activated, triggered, or static ability, or
    /// an alternative cost cast from it.
    pub fn works_from(mut self, zone: Zone) -> Self {
        match &mut self {
            Ability::Activated { zone: at, .. }
            | Ability::Static { zone: at, .. }
            | Ability::AlternativeCost { from: at, .. } => *at = zone,
            Ability::Triggered { zone: at, .. } => *at = Some(zone),
            _ => panic!("{self:?} works from no zone of its own"),
        }
        self
    }

    /// The ability, working only while the condition holds: an activated, triggered, or
    /// static ability.
    pub fn only_if(mut self, condition: Condition) -> Self {
        match &mut self {
            Ability::Activated { condition: at, .. }
            | Ability::Triggered { condition: at, .. }
            | Ability::Static { condition: at, .. } => *at = Some(condition),
            _ => panic!("{self:?} has no condition"),
        }
        self
    }

    /// The alternative cost, which may be paid only for a card cast from a hand.
    pub fn from_hand_only(mut self) -> Self {
        match &mut self {
            Ability::AlternativeCost { hand_only, .. } => *hand_only = true,
            _ => panic!("{self:?} is no alternative cost"),
        }
        self
    }

    /// The triggered ability, triggering only when the condition holds as the event
    /// happens, and not checked again as it resolves.
    pub fn on_event(mut self, condition: Condition) -> Self {
        match &mut self {
            Ability::Triggered {
                event_condition, ..
            } => *event_condition = Some(condition),
            _ => panic!("{self:?} is not triggered"),
        }
        self
    }

    /// The ability, with one more target: an activated or triggered ability.
    pub fn targeting(mut self, target: TargetSpec) -> Self {
        match &mut self {
            Ability::Activated { targets, .. } | Ability::Triggered { targets, .. } => {
                targets.push(target);
            }
            _ => panic!("{self:?} has no targets"),
        }
        self
    }

    /// The ability, used only when its controller could cast a sorcery: an activated
    /// ability or an alternative cost.
    pub fn as_sorcery(mut self) -> Self {
        match &mut self {
            Ability::Activated { sorcery, .. } | Ability::AlternativeCost { sorcery, .. } => {
                *sorcery = true;
            }
            _ => panic!("{self:?} has no timing of its own"),
        }
        self
    }

    /// The activated ability, as a special action.
    pub fn as_special(mut self) -> Self {
        match &mut self {
            Ability::Activated { special, .. } => *special = true,
            _ => panic!("{self:?} is no activated ability"),
        }
        self
    }

    /// Whether this is a mana ability: an activated ability without a target that could
    /// add mana and costs no loyalty, or a triggered one that triggers on mana being made
    /// and could add mana.
    pub fn is_mana(&self) -> bool {
        let adds = |effects: &[Effect]| effects.iter().any(|e| matches!(e, Effect::AddMana { .. }));
        match self {
            Ability::Activated {
                cost,
                targets,
                effects,
                ..
            } => targets.is_empty() && cost.loyalty.is_none() && adds(effects),
            Ability::Triggered {
                when: Trigger::TappedForMana { .. },
                targets,
                effects,
                ..
            } => targets.is_empty() && adds(effects),
            _ => false,
        }
    }

    /// The keyword, when the ability is one.
    pub fn keyword(&self) -> Option<Word> {
        match self {
            Ability::Keyword { keyword, .. } => Some(*keyword),
            _ => None,
        }
    }
}

impl TargetSpec {
    /// A target among the objects that pass the filter.
    pub fn objects(filter: Filter) -> Self {
        TargetSpec {
            objects: Some(filter),
            ..TargetSpec::default()
        }
    }
}

/// The abilities with one word of their text read as another: every colour, type, and
/// subtype an ability names that is the first word becomes the second.
pub(crate) fn reworded(abilities: &[Arc<Ability>], from: &str, to: &str) -> Vec<Arc<Ability>> {
    fn swap(value: &mut Value, from: &str, to: &str) {
        match value {
            Value::String(text) if text == from => *text = to.to_owned(),
            Value::Array(items) => items.iter_mut().for_each(|inner| swap(inner, from, to)),
            Value::Object(fields) => {
                for (name, inner) in fields.iter_mut() {
                    // Names and mana are not words of the kinds a text change may alter.
                    if !matches!(
                        name.as_str(),
                        "name" | "mana" | "keyword" | "kind" | "counter"
                    ) {
                        swap(inner, from, to);
                    }
                }
            }
            _ => {}
        }
    }
    let reword = |ability: &Arc<Ability>| {
        let mut written = serde_json::to_value(ability).expect("an ability is JSON");
        swap(&mut written, from, to);
        serde_json::from_value(written).map_or_else(|_| Arc::clone(ability), Arc::new)
    };
    abilities.iter().map(reword).collect()
}
