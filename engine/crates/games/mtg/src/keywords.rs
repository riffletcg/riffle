//! What the keyword abilities mean: the abilities some stand for, what others forbid, and
//! what damage does when its source or the object it is dealt to has one.
//!
//! A keyword on a card is one word, with a cost, a number, or a quality where the word
//! takes one. Keywords that are checked when something is about to happen (flying when
//! blockers are declared, hexproof when a target is chosen, lifelink when damage is dealt)
//! are read where that happens. The others stand for ordinary abilities, which are written
//! here in the behaviour language and added to every object that has the keyword.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use crate::state::State;
use riffle_engine::Word;
use riffle_engine::language::{
    Ability, Amount, Behaviour, Condition, Cost, Counted, Effect, Exchanged, FaceDown, Filter,
    Give, Instead, Modification, Pick, Range, Replaced, Replacement, Selector, StaticEffect,
    TargetSpec, Trigger, Who, Zone,
};
use riffle_engine::mana::ManaCost;
use riffle_engine::word;
use riffle_engine::words;
use riffle_engine::{Asks, Chars, Chooser, Ctx, Event, Game, ObjectId, Target, What};

/// A keyword on an object, with what follows it and the object's characteristics.
struct Written<'a> {
    keyword: &'a str,
    /// The keyword's cost; nothing to pay where it has none.
    cost: Cost,
    /// The keyword's number: 1 where it has none.
    amount: u32,
    /// The quality the keyword names; every object where it names none.
    filter: Filter,
    chars: &'a Chars,
}

impl Written<'_> {
    /// The keyword's number as an amount.
    fn number(&self) -> Amount {
        whole(self.amount)
    }
}

/// What a keyword stands for.
type Stands = fn(&Written) -> Vec<Ability>;

/// The keywords that stand for abilities, each with the abilities it stands for.
static STANDING: &[(&str, Stands)] = &[
    ("ward", |word| {
        let targeted = Trigger::Targeted {
            what: Selector::This,
            by: Some(Who::Opponent),
        };
        let counter = Effect::Counter {
            what: Selector::EventSource,
            unless: Some(word.cost.clone()),
        };
        vec![Ability::triggered(targeted, vec![counter])]
    }),
    ("equip", |word| attaches(word, "creature")),
    ("fortify", |word| attaches(word, "land")),
    ("cycling", |word| {
        let cost = Cost {
            discard_this: true,
            ..word.cost.clone()
        };
        vec![Ability::activated(cost, vec![Effect::draw_a_card()]).works_from(Zone::HAND)]
    }),
    ("flashback", |word| {
        vec![
            Ability::alternative_cost("flashback", word.cost.clone()).works_from(Zone::GRAVEYARD),
            exiled_leaving_stack("flashback"),
        ]
    }),
    ("kicker", |word| {
        vec![Ability::optional_cost("kicker", word.cost.clone())]
    }),
    ("entwine", |word| {
        vec![Ability::optional_cost("entwine", word.cost.clone())]
    }),
    ("prowess", |_| {
        let noncreature = Filter {
            not_types: vec![word!("creature")],
            ..Filter::default()
        };
        let casts = Trigger::Casts {
            who: Some(Who::You),
            what: noncreature,
        };
        vec![Ability::triggered(casts, vec![pump(Selector::This, 1, 1)])]
    }),
    ("undying", |_| returns("+1/+1")),
    ("persist", |_| returns("-1/-1")),
    ("exalted", |_| {
        let yours = Filter {
            controller: Some(Who::You),
            ..creature()
        };
        let attacking = Filter {
            attacking: Some(true),
            ..Filter::default()
        };
        let alone = Condition::Is {
            amount: Amount::counted(Counted::Count(attacking)),
            at_least: None,
            at_most: Some(1.into()),
        };
        let attacks = Trigger::Attacks {
            what: Selector::Each(yours),
        };
        vec![Ability::triggered(attacks, vec![pump(Selector::EventObject, 1, 1)]).only_if(alone)]
    }),
    ("annihilator", |word| {
        let sacrifice = Effect::Sacrifice {
            who: Selector::DefendingPlayer,
            what: Filter::default(),
            count: word.number(),
        };
        vec![Ability::triggered(attacks(), vec![sacrifice])]
    }),
    ("afterlife", |word| {
        let mut spirit = token("Spirit", &["white", "black"], &["creature"], "spirit");
        spirit.abilities = vec![Arc::new(Ability::keyword_of(word!("flying")))];
        let create = Effect::create_tokens(word.number(), spirit);
        vec![Ability::triggered(dies(), vec![create])]
    }),
    ("bushido", |word| {
        let blocks = Trigger::Blocks {
            what: Selector::This,
        };
        [blocks, blocked()]
            .map(|when| {
                Ability::triggered(
                    when,
                    vec![pump(Selector::This, word.number(), word.number())],
                )
            })
            .into()
    }),
    ("battle cry", |_| {
        let others = Filter {
            attacking: Some(true),
            other: true,
            ..creature()
        };
        let pumped = pump(Selector::Each(others), 1, 0);
        vec![Ability::triggered(attacks(), vec![pumped])]
    }),
    ("afflict", |word| {
        let lose = Effect::LoseLife {
            who: Selector::DefendingPlayer,
            amount: word.number(),
        };
        vec![Ability::triggered(blocked(), vec![lose])]
    }),
    ("poisonous", |word| {
        let poison = Effect::put_counters(Selector::EventPlayer, "poison", word.number());
        vec![Ability::triggered(hits_a_player(), vec![poison])]
    }),
    ("evolve", |_| {
        let bigger = |part: fn(Selector) -> Counted| Condition::Is {
            amount: Amount::counted(part(Selector::EventObject)),
            at_least: Some(Amount::counted(Counted::Sum(vec![
                Amount::counted(part(Selector::This)),
                1.into(),
            ]))),
            at_most: None,
        };
        let others = Filter {
            controller: Some(Who::You),
            other: true,
            ..creature()
        };
        let bigger = Condition::Any(vec![bigger(Counted::Power), bigger(Counted::Toughness)]);
        vec![Ability::triggered(arrives(Selector::Each(others)), vec![grown(1)]).only_if(bigger)]
    }),
    ("split second", |_| {
        vec![Ability::static_ability(StaticEffect::NoSpellsOrAbilities).works_from(Zone::STACK)]
    }),
    ("buyback", |word| {
        let to_graveyard = Replaced::Move {
            what: Selector::This,
            from: Some(Zone::STACK),
            to: Some(Zone::GRAVEYARD),
        };
        let resolving = Condition::All(vec![cast_with("buyback"), Condition::Resolving]);
        vec![
            Ability::optional_cost("buyback", word.cost.clone()),
            Ability::static_ability(replaces(to_graveyard, Instead::Zone(Zone::HAND)))
                .works_from(Zone::STACK)
                .only_if(resolving),
        ]
    }),
    ("evoke", |word| {
        vec![
            Ability::alternative_cost("evoke", word.cost.clone()),
            Ability::triggered(this_enters(), vec![sacrificed()]).only_if(cast_with("evoke")),
        ]
    }),
    ("affinity", |word| {
        let per = Filter {
            controller: Some(Who::You),
            ..word.filter.clone()
        };
        let reduction = StaticEffect::CostReduction {
            spells: itself(),
            mana: ManaCost::generic(1).into(),
            per: Some(per),
        };
        vec![Ability::static_ability(reduction).works_from(Zone::STACK)]
    }),
    ("fading", |word| {
        let fades = Effect::If {
            condition: has_counter("fade"),
            then: vec![Effect::remove_counter(Selector::This, "fade")],
            otherwise: vec![sacrificed()],
        };
        vec![
            enters_with("fade", word.number()),
            Ability::triggered(your_upkeep(), vec![fades]),
        ]
    }),
    ("modular", |word| {
        let artifact_creature = Filter {
            not: Some(Box::new(Filter {
                not_types: vec![word!("creature")],
                ..Filter::default()
            })),
            ..Filter::of_type("artifact")
        };
        let counters = Amount::counted(Counted::Counters {
            of: Selector::This,
            counter: word!("+1/+1"),
        });
        let moved = Effect::put_counters(Selector::Target(0), "+1/+1", counters);
        vec![
            enters_with("+1/+1", word.number()),
            Ability::triggered(dies(), vec![may(vec![moved])])
                .targeting(TargetSpec::objects(artifact_creature)),
        ]
    }),
    ("graft", |word| {
        let others = Filter {
            other: true,
            ..creature()
        };
        let moved = may(vec![
            Effect::remove_counter(Selector::This, "+1/+1"),
            Effect::put_counters(Selector::EventObject, "+1/+1", 1.into()),
        ]);
        vec![
            enters_with("+1/+1", word.number()),
            Ability::triggered(arrives(Selector::Each(others)), vec![moved])
                .only_if(has_counter("+1/+1")),
        ]
    }),
    ("bloodthirst", |word| {
        let damaged = Condition::Damaged {
            who: Some(Who::Opponent),
        };
        vec![enters_with("+1/+1", word.number()).only_if(damaged)]
    }),
    ("flanking", |_| {
        let unflanked = Filter {
            not_keywords: vec![word!("flanking")],
            ..creature()
        };
        let blocks = Trigger::Blocks {
            what: Selector::Each(unflanked),
        };
        let blocking_this = Condition::Matches {
            what: Selector::EventSource,
            filter: itself(),
        };
        let shrunk = pump(Selector::EventObject, -1, -1);
        vec![Ability::triggered(blocks, vec![shrunk]).only_if(blocking_this)]
    }),
    ("rampage", |word| {
        let blockers = Filter {
            blocks: Some(Box::new(Selector::This)),
            ..creature()
        };
        let beyond = Amount::counted(Counted::Sum(vec![
            Amount::counted(Counted::Count(blockers)),
            (-1).into(),
        ]));
        let by = Amount::counted(Counted::Times(beyond, signed(word.amount)));
        vec![Ability::triggered(
            blocked(),
            vec![pump(Selector::This, by.clone(), by)],
        )]
    }),
    ("dredge", |word| {
        let library = Filter {
            zone: Some(Zone::LIBRARY),
            owner: Some(Who::You),
            ..Filter::default()
        };
        let enough = Condition::Is {
            amount: Amount::counted(Counted::Count(library)),
            at_least: Some(word.number()),
            at_most: None,
        };
        let mill = Effect::Mill {
            who: Selector::You,
            count: word.number(),
        };
        let dredged = Instead::Effects(vec![
            may(vec![mill, Effect::return_to(Selector::This, Zone::HAND)]),
            still_in(Zone::GRAVEYARD, vec![Effect::draw_a_card()]),
        ]);
        let draw = Replaced::Draw {
            who: Some(Who::You),
        };
        vec![
            Ability::static_ability(replaces(draw, dredged))
                .works_from(Zone::GRAVEYARD)
                .only_if(enough),
        ]
    }),
    ("vanishing", |word| {
        let [upkeep, last] = ticking(sacrificed());
        vec![enters_with("time", word.number()), upkeep, last]
    }),
    ("cumulative upkeep", |word| {
        let ages = Amount::counted(Counted::Counters {
            of: Selector::This,
            counter: word!("age"),
        });
        let pay = Effect::Unless {
            who: Selector::You,
            cost: word.cost.clone(),
            effects: vec![sacrificed()],
            times: Some(ages),
        };
        let aged = Effect::put_counters(Selector::This, "age", 1.into());
        vec![Ability::triggered(your_upkeep(), vec![aged, pay])]
    }),
    ("crew", |word| {
        let crew = Pick {
            power: Some(word.amount),
            ..pick(1, creature())
        };
        let cost = Cost {
            tap_others: Some(crew),
            ..Cost::default()
        };
        let becomes = Modification::AddTypes(vec![word!("creature")]);
        let crewed = Effect::continuous(Selector::This, vec![becomes]);
        vec![Ability::activated(cost, vec![crewed])]
    }),
    ("storm", |_| {
        vec![copied(Amount::counted(Counted::EventAmount))]
    }),
    ("cascade", |_| {
        let cascade = Effect::Cascade {
            most: None,
            or_hand: false,
        };
        vec![Ability::triggered(Trigger::CastThis {}, vec![cascade])]
    }),
    ("madness", |word| {
        let discard = Replaced::Discard {
            what: Selector::This,
        };
        let discards = Trigger::Discards {
            who: None,
            what: Some(Selector::This),
        };
        let cast = may(vec![Effect::Cast {
            what: Selector::This,
            way: "madness".to_owned(),
        }]);
        let left = still_in(
            Zone::EXILE,
            vec![Effect::return_to(Selector::This, Zone::GRAVEYARD)],
        );
        vec![
            cast_from_exile("madness", word.cost.clone()),
            Ability::static_ability(replaces(discard, Instead::Zone(Zone::EXILE)))
                .works_from(Zone::HAND),
            Ability::triggered(discards, vec![cast, left]).works_from(Zone::EXILE),
        ]
    }),
    ("foretell", |word| {
        vec![
            Ability::activated(mana(2), vec![exiled_with_leave("foretell", true)])
                .works_from(Zone::HAND)
                .as_special()
                .only_if(Condition::YourTurn),
            cast_from_exile("foretell", word.cost.clone()),
        ]
    }),
    ("plot", |word| {
        vec![
            Ability::activated(word.cost.clone(), vec![exiled_with_leave("plot", false)])
                .works_from(Zone::HAND)
                .as_special()
                .as_sorcery(),
            cast_from_exile("plot", Cost::default()).as_sorcery(),
        ]
    }),
    ("suspend", |word| {
        let instant = word.chars.is(word!("instant")) || word.chars.has_keyword(word!("flash"));
        let exile = Ability::activated(
            word.cost.clone(),
            vec![this_with(Zone::EXILE, "time", word.amount)],
        )
        .works_from(Zone::HAND)
        .as_special();
        let cast = may(vec![Effect::Cast {
            what: Selector::This,
            way: "suspend".to_owned(),
        }]);
        let [upkeep, last] = ticking(cast);
        let kept = Condition::All(vec![cast_with("suspend"), Condition::ControlKept]);
        vec![
            if instant { exile } else { exile.as_sorcery() },
            upkeep.works_from(Zone::EXILE),
            last.works_from(Zone::EXILE),
            cast_from_exile("suspend", Cost::default()),
            Ability::static_ability(haste_and(Vec::new())).only_if(kept),
        ]
    }),
    ("morph", face_down_cost),
    ("megamorph", face_down_cost),
    ("disguise", face_down_cost),
    ("class level", |word| {
        let below = Amount::from(signed(word.amount) - 1);
        let level = Condition::Is {
            amount: Amount::counted(Counted::Level(Selector::This)),
            at_least: Some(below.clone()),
            at_most: Some(below),
        };
        let raised = Effect::Level { to: word.amount };
        vec![
            Ability::activated(word.cost.clone(), vec![raised])
                .as_sorcery()
                .only_if(level),
        ]
    }),
    ("replicate", |word| {
        vec![repeated(word), copied(paid("replicate"))]
    }),
    ("improvise", |_| {
        paid_by(Give::Tap, Filter::of_type("artifact"), false)
    }),
    ("companion", |_| {
        vec![
            Ability::activated(mana(3), vec![Effect::return_to(Selector::This, Zone::HAND)])
                .works_from(Zone::SIDEBOARD)
                .as_special()
                .as_sorcery()
                .only_if(Condition::Permitted(COMPANION.to_owned())),
        ]
    }),
    ("daybound", |_| {
        vec![
            Ability::static_ability(replaces(entering(), Instead::Transformed))
                .only_if(Condition::Night),
        ]
    }),
    ("convoke", |_| paid_by(Give::Tap, creature(), true)),
    ("delve", |_| {
        let graveyard = Filter {
            zone: Some(Zone::GRAVEYARD),
            ..Filter::default()
        };
        paid_by(Give::Exile, graveyard, false)
    }),
    ("sunburst", |_| {
        let enters = |filter: Filter, counter: &str| {
            let counters = Instead::Counters {
                kind: Word::new(counter),
                count: Amount::counted(Counted::ColoursSpent),
            };
            let what = Condition::Matches {
                what: Selector::This,
                filter,
            };
            Ability::static_ability(replaces(entering(), counters)).only_if(what)
        };
        let noncreature = Filter {
            not_types: vec![word!("creature")],
            ..Filter::default()
        };
        vec![enters(creature(), "+1/+1"), enters(noncreature, "charge")]
    }),
    ("level up", |word| {
        let levelled = Effect::put_counters(Selector::This, "level", 1.into());
        vec![Ability::activated(word.cost.clone(), vec![levelled]).as_sorcery()]
    }),
    ("changeling", |_| {
        let every = creature_types().map(Word::new).collect();
        defines(Modification::AddSubtypes(every))
    }),
    ("devoid", |_| defines(Modification::SetColours(Vec::new()))),
    ("soulshift", |word| {
        let spirit = Filter {
            zone: Some(Zone::GRAVEYARD),
            owner: Some(Who::You),
            subtypes: vec![word!("spirit")],
            mana_value: Some(Range {
                at_least: None,
                at_most: Some(word.number()),
            }),
            ..Filter::default()
        };
        let returned = may(vec![Effect::return_to(Selector::Target(0), Zone::HAND)]);
        vec![Ability::triggered(dies(), vec![returned]).targeting(TargetSpec::objects(spirit))]
    }),
    ("transmute", |word| {
        let cost = Cost {
            discard_this: true,
            ..word.cost.clone()
        };
        // The card's mana value as it was in the hand, before it was discarded.
        let same = with_mana_value(Filter::default(), whole(word.chars.mana_value()));
        vec![
            Ability::activated(cost, vec![Effect::search(same, Zone::HAND)])
                .works_from(Zone::HAND)
                .as_sorcery(),
        ]
    }),
    ("transfigure", |word| {
        let cost = Cost {
            sacrifice: Some(Selector::This),
            ..word.cost.clone()
        };
        let same = Amount::counted(Counted::ManaValue(Selector::This));
        let found = Effect::search(with_mana_value(creature(), same), Zone::BATTLEFIELD);
        vec![Ability::activated(cost, vec![found]).as_sorcery()]
    }),
    ("recover", |word| {
        let yours = Filter {
            owner: Some(Who::You),
            ..creature()
        };
        let died = Trigger::Moves {
            what: Selector::Each(yours),
            from: Some(Zone::BATTLEFIELD),
            to: Some(Zone::GRAVEYARD),
        };
        let pay = Effect::Unless {
            who: Selector::You,
            cost: word.cost.clone(),
            effects: vec![Effect::exile(Selector::This)],
            times: None,
        };
        let returned = still_in(
            Zone::GRAVEYARD,
            vec![Effect::return_to(Selector::This, Zone::HAND)],
        );
        vec![Ability::triggered(died, vec![pay, returned]).works_from(Zone::GRAVEYARD)]
    }),
    ("reinforce", |word| {
        let cost = Cost {
            discard_this: true,
            ..word.cost.clone()
        };
        let counters = Effect::put_counters(Selector::Target(0), "+1/+1", word.number());
        vec![
            Ability::activated(cost, vec![counters])
                .works_from(Zone::HAND)
                .targeting(TargetSpec::objects(creature())),
        ]
    }),
    ("absorb", |word| {
        let damage = Replaced::Damage {
            source: None,
            to: Some(Selector::This),
            combat: None,
        };
        vec![Ability::static_ability(replaces(
            damage,
            Instead::Prevent(word.amount),
        ))]
    }),
    ("conspire", |word| {
        // A colourless spell shares a colour with no creature, so its conspire cost can never
        // be paid.
        if word.chars.colours.is_empty() {
            return Vec::new();
        }
        let sharing = Filter {
            colours: word.chars.colours.iter().cloned().collect(),
            ..creature()
        };
        let cost = Cost {
            tap_others: Some(pick(2, sharing)),
            ..Cost::default()
        };
        vec![
            Ability::optional_cost("conspire", cost),
            copied(1.into()).only_if(cast_with("conspire")),
        ]
    }),
    ("champion", |word| {
        let championed = Filter {
            controller: Some(Who::You),
            other: true,
            ..word.filter.clone()
        };
        let linked = Selector::Linked("champion".to_owned());
        let exile = Effect::Exile {
            what: Selector::Choose(championed),
            link: Some("champion".to_owned()),
            until_leaves: false,
            permit: None,
            face_down: false,
        };
        let kept = Effect::If {
            condition: Condition::Matches {
                what: linked.clone(),
                filter: Filter::default(),
            },
            then: Vec::new(),
            otherwise: vec![sacrificed()],
        };
        let leaves = Trigger::Moves {
            what: Selector::This,
            from: Some(Zone::BATTLEFIELD),
            to: None,
        };
        vec![
            Ability::triggered(this_enters(), vec![may(vec![exile]), kept]),
            Ability::triggered(leaves, vec![Effect::return_to(linked, Zone::BATTLEFIELD)]),
        ]
    }),
    ("provoke", |_| {
        let theirs = Filter {
            controller: Some(Who::Opponent),
            ..creature()
        };
        let provoked = may(vec![
            Effect::Untap {
                what: Selector::Target(0),
            },
            Effect::MustBlock {
                what: Selector::Target(0),
                blocks: Selector::This,
            },
        ]);
        let target = TargetSpec {
            optional: true,
            ..TargetSpec::objects(theirs)
        };
        vec![Ability::triggered(attacks(), vec![provoked]).targeting(target)]
    }),
    ("frenzy", |word| {
        let unblocked = Trigger::Unblocked {
            what: Selector::This,
        };
        vec![Ability::triggered(
            unblocked,
            vec![pump(Selector::This, word.number(), 0)],
        )]
    }),
    ("gravestorm", |_| {
        vec![copied(Amount::counted(Counted::ToGraveyards))]
    }),
    ("echo", |word| {
        let pay = Effect::Unless {
            who: Selector::You,
            cost: word.cost.clone(),
            effects: vec![sacrificed()],
            times: None,
        };
        vec![
            Ability::triggered(your_upkeep(), vec![mark("echo"), pay])
                .only_if(Condition::Not(Box::new(marked("echo")))),
        ]
    }),
    ("monstrosity", |word| {
        let monstrous = Effect::If {
            condition: Condition::Not(Box::new(marked("monstrous"))),
            then: vec![grown(word.number()), mark("monstrous")],
            otherwise: Vec::new(),
        };
        vec![Ability::activated(word.cost.clone(), vec![monstrous])]
    }),
    ("amplify", |word| {
        // Every card that may be revealed is: amplify's counters are the most it can give.
        let sharing = Filter {
            zone: Some(Zone::HAND),
            owner: Some(Who::You),
            shares_subtype: Some(Box::new(Selector::This)),
            ..creature()
        };
        let counters = Instead::Counters {
            kind: word!("+1/+1"),
            count: Amount::counted(Counted::Times(
                Amount::counted(Counted::Count(sharing)),
                signed(word.amount),
            )),
        };
        vec![Ability::static_ability(replaces(entering(), counters))]
    }),
    ("haunt", |word| {
        let when = if word.chars.is(word!("creature")) {
            dies()
        } else {
            Trigger::Moves {
                what: Selector::This,
                from: Some(Zone::STACK),
                to: Some(Zone::GRAVEYARD),
            }
        };
        let haunt = Effect::Haunt {
            creature: Selector::Target(0),
        };
        vec![Ability::triggered(when, vec![haunt]).targeting(TargetSpec::objects(creature()))]
    }),
    ("ripple", |word| {
        let same_name = Filter {
            same_name: Some(Box::new(Selector::This)),
            ..Filter::default()
        };
        let cast = Effect::If {
            condition: Condition::Matches {
                what: Selector::It,
                filter: same_name,
            },
            then: vec![may(vec![Effect::CastFree {
                what: Selector::It,
                back: false,
            }])],
            otherwise: Vec::new(),
        };
        let look = Effect::Look {
            count: word.number(),
            reveal: true,
            pick: None,
            then: vec![cast],
        };
        vec![Ability::triggered(
            Trigger::CastThis {},
            vec![may(vec![look])],
        )]
    }),
    ("hideaway", |word| {
        let exile = Effect::Exile {
            what: Selector::It,
            link: Some("hideaway".to_owned()),
            until_leaves: false,
            permit: None,
            face_down: true,
        };
        let look = Effect::Look {
            count: word.number(),
            reveal: false,
            pick: Some(Filter::default()),
            then: vec![exile],
        };
        vec![Ability::triggered(this_enters(), vec![look])]
    }),
    ("aura swap", |word| {
        let aura = Filter {
            zone: Some(Zone::HAND),
            owner: Some(Who::You),
            subtypes: vec![word!("aura")],
            ..Filter::default()
        };
        let swap = Effect::Exchange {
            one: Selector::This,
            other: Selector::Choose(aura),
            of: Exchanged::Zones,
        };
        vec![Ability::activated(word.cost.clone(), vec![swap])]
    }),
    ("ninjutsu", |word| {
        let unblocked = Filter {
            attacking: Some(true),
            blocked: Some(false),
            ..creature()
        };
        let cost = Cost {
            return_to_hand: Some(pick(1, unblocked)),
            ..word.cost.clone()
        };
        let after_blocks = ["declare_blockers", "combat_damage", "end_of_combat"]
            .map(|step| Condition::Step(step.to_owned()));
        let put = Effect::Return {
            what: Selector::This,
            to: Zone::BATTLEFIELD,
            counters: BTreeMap::new(),
            tapped: true,
            under_your_control: false,
            bottom: false,
            attacking: Some(Selector::Given),
            attach: false,
        };
        vec![
            Ability::activated(cost, vec![put])
                .works_from(Zone::HAND)
                .only_if(Condition::Any(after_blocks.into())),
        ]
    }),
    ("dash", |word| {
        let returned = Effect::return_to(Selector::This, Zone::HAND);
        hasty("dash", word, Vec::new(), returned)
    }),
    ("blitz", |word| {
        let draws = Ability::triggered(dies(), vec![Effect::draw_a_card()]);
        hasty("blitz", word, vec![draws], sacrificed())
    }),
    ("outlast", |word| {
        let cost = Cost {
            tap: true,
            ..word.cost.clone()
        };
        vec![Ability::activated(cost, vec![grown(1)]).as_sorcery()]
    }),
    ("renown", |word| {
        let renowned = vec![grown(word.number()), mark("renowned")];
        vec![
            Ability::triggered(hits_a_player(), renowned)
                .only_if(Condition::Not(Box::new(marked("renowned")))),
        ]
    }),
    ("ingest", |_| {
        let top = Selector::Top(Box::new(Selector::EventPlayer));
        vec![Ability::triggered(
            hits_a_player(),
            vec![Effect::exile(top)],
        )]
    }),
    ("fabricate", |word| {
        let servo = token("Servo", &[], &["artifact", "creature"], "servo");
        let servos = Effect::create_tokens(word.number(), servo);
        // A permanent no longer on the battlefield can't have counters put on it, so its
        // controller creates the Servos.
        let choice = Effect::If {
            condition: on_battlefield(),
            then: vec![Effect::OneOf {
                options: vec![vec![grown(word.number())], vec![servos.clone()]],
            }],
            otherwise: vec![servos],
        };
        vec![Ability::triggered(this_enters(), vec![choice])]
    }),
    ("mentor", |_| {
        let lesser = Filter {
            attacking: Some(true),
            power: Some(Range {
                at_least: None,
                at_most: Some(own_power(-1)),
            }),
            ..creature()
        };
        let counter = Effect::put_counters(Selector::Target(0), "+1/+1", 1.into());
        vec![Ability::triggered(attacks(), vec![counter]).targeting(TargetSpec::objects(lesser))]
    }),
    ("training", |_| {
        let greater = Filter {
            attacking: Some(true),
            other: true,
            power: Some(Range {
                at_least: Some(own_power(1)),
                at_most: None,
            }),
            ..creature()
        };
        let beside = Condition::Controls {
            filter: greater,
            at_least: 1,
        };
        vec![Ability::triggered(attacks(), vec![grown(1)]).on_event(beside)]
    }),
    ("decayed", |_| {
        let end_of_combat = Effect::Delayed {
            when: Trigger::Begins {
                step: "end_of_combat".to_owned(),
                whose: None,
            },
            effects: vec![sacrificed()],
            this_turn: true,
        };
        vec![
            Ability::keyword_of(word!("can't block")),
            Ability::triggered(attacks(), vec![end_of_combat]),
        ]
    }),
    ("casualty", |word| {
        let strong = Filter {
            power: Some(Range {
                at_least: Some(word.number()),
                at_most: None,
            }),
            ..creature()
        };
        vec![
            Ability::optional_cost("casualty", sacrificing(strong)),
            copied(1.into()).only_if(cast_with("casualty")),
        ]
    }),
    ("squad", |word| {
        let copies = Effect::CopyTokens {
            of: Selector::This,
            count: paid("squad"),
            except: Vec::new(),
        };
        vec![
            repeated(word),
            Ability::triggered(this_enters(), vec![copies]).only_if(cast_with("squad")),
        ]
    }),
    ("bargain", |_| {
        // An artifact, an enchantment, or a token: not a nontoken that is neither.
        let neither = Filter {
            not_types: vec![word!("artifact"), word!("enchantment")],
            token: Some(false),
            ..Filter::default()
        };
        let offered = Filter {
            not: Some(Box::new(neither)),
            ..Filter::default()
        };
        vec![Ability::optional_cost("bargain", sacrificing(offered))]
    }),
    ("offspring", |word| {
        let small = Modification::SetPowerToughness(1.into(), 1.into());
        let copy = Effect::CopyTokens {
            of: Selector::This,
            count: 1.into(),
            except: vec![small],
        };
        vec![
            Ability::optional_cost("offspring", word.cost.clone()),
            Ability::triggered(this_enters(), vec![copy]).only_if(cast_with("offspring")),
        ]
    }),
    ("escape", |word| {
        vec![Ability::alternative_cost("escape", word.cost.clone()).works_from(Zone::GRAVEYARD)]
    }),
    ("scavenge", |word| {
        let cost = Cost {
            exile_this: true,
            ..word.cost.clone()
        };
        // The power of the card exiled, as it was in the graveyard.
        let power = Amount::from(word.chars.power.unwrap_or(0));
        let counters = Effect::put_counters(Selector::Target(0), "+1/+1", power);
        vec![
            Ability::activated(cost, vec![counters])
                .works_from(Zone::GRAVEYARD)
                .as_sorcery()
                .targeting(TargetSpec::objects(creature())),
        ]
    }),
    ("retrace", |word| {
        vec![cast_discarding(word, Filter::of_type("land"))]
    }),
    ("jump-start", |word| {
        vec![
            cast_discarding(word, Filter::default()),
            exiled_leaving_stack("jump-start"),
        ]
    }),
    ("warp", |word| {
        let exiled = Effect::Exile {
            what: Selector::This,
            link: None,
            until_leaves: false,
            permit: Some(WARPED.to_owned()),
            face_down: false,
        };
        let [cost, end] = until_end("warp", word, exiled);
        vec![
            cost.from_hand_only(),
            end,
            cast_from_exile(WARPED, mana_cost(word)),
        ]
    }),
    ("ravenous", |_| {
        let x = Amount::counted(Counted::X);
        let five = Condition::Is {
            amount: x.clone(),
            at_least: Some(5.into()),
            at_most: None,
        };
        vec![
            enters_with("+1/+1", x),
            Ability::triggered(this_enters(), vec![Effect::draw_a_card()]).only_if(five),
        ]
    }),
    ("unearth", |word| {
        let exiled = Effect::Delayed {
            when: Trigger::Begins {
                step: "end".to_owned(),
                whose: None,
            },
            effects: vec![Effect::exile(Selector::This)],
            this_turn: false,
        };
        let returned = vec![
            Effect::return_to(Selector::This, Zone::BATTLEFIELD),
            mark(UNEARTHED),
            exiled,
        ];
        let leaving = Replaced::Move {
            what: Selector::This,
            from: Some(Zone::BATTLEFIELD),
            to: None,
        };
        vec![
            Ability::activated(word.cost.clone(), returned)
                .works_from(Zone::GRAVEYARD)
                .as_sorcery(),
            Ability::static_ability(haste_and(Vec::new())).only_if(marked(UNEARTHED)),
            Ability::static_ability(replaces(leaving, Instead::Zone(Zone::EXILE)))
                .only_if(marked(UNEARTHED)),
        ]
    }),
    ("living weapon", |_| {
        let mut germ = token("Phyrexian Germ", &["black"], &["creature"], "phyrexian");
        germ.subtypes.push(word!("germ"));
        (germ.power, germ.toughness) = (Some(0), Some(0));
        armed(germ)
    }),
    ("for mirrodin!", |_| {
        let mut rebel = token("Rebel", &["red"], &["creature"], "rebel");
        (rebel.power, rebel.toughness) = (Some(2), Some(2));
        armed(rebel)
    }),
    ("job select", |_| {
        armed(token("Hero", &[], &["creature"], "hero"))
    }),
    ("living metal", |_| {
        let creature = Modification::AddTypes(vec![word!("creature")]);
        vec![changes_this(creature).only_if(Condition::YourTurn)]
    }),
    ("impending", |word| {
        let other_types = word.chars.types.iter().copied();
        let not_creature = other_types.filter(|kind| *kind != word!("creature"));
        let waiting = Condition::All(vec![cast_with("impending"), has_counter("time")]);
        let your_end = Trigger::Begins {
            step: "end".to_owned(),
            whose: Some(Who::You),
        };
        let tick = Effect::remove_counter(Selector::This, "time");
        vec![
            Ability::alternative_cost("impending", word.cost.clone()),
            enters_with("time", word.number()).only_if(cast_with("impending")),
            changes_this(Modification::SetTypes(not_creature.collect())).only_if(waiting.clone()),
            Ability::triggered(your_end, vec![tick]).only_if(waiting),
        ]
    }),
];

/// The mark of a permanent unearth returned, which has haste and is exiled when it would
/// leave the battlefield.
const UNEARTHED: &str = "unearthed";

/// The name of the leave a card exiled by warp has to be cast from exile for its mana cost
/// from the next turn on.
const WARPED: &str = "warped";

/// A number as an amount, the most an amount can be where it is more.
fn whole(number: u32) -> Amount {
    Amount::Fixed(signed(number))
}

/// A number as a signed one, the most one can be where it is more.
fn signed(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

/// A cost of this much generic mana.
fn mana(generic: u32) -> Cost {
    Cost {
        mana: Some(ManaCost::generic(generic).into()),
        ..Cost::default()
    }
}

/// Creatures.
fn creature() -> Filter {
    Filter::of_type("creature")
}

/// The object the ability is on, and no other.
fn itself() -> Filter {
    Filter {
        not: Some(Box::new(Filter {
            other: true,
            ..Filter::default()
        })),
        ..Filter::default()
    }
}

/// A number of the payer's objects that pass the filter.
fn pick(count: u32, filter: Filter) -> Pick {
    Pick {
        count,
        power: None,
        mana_value: None,
        filter,
    }
}

/// The condition that the spell was cast for the cost of the name.
fn cast_with(name: &str) -> Condition {
    Condition::CastWith(name.to_owned())
}

/// The condition that the permanent has at least one counter of the kind.
fn has_counter(counter: &str) -> Condition {
    Condition::Counters {
        of: Selector::This,
        counter: Word::new(counter),
        at_least: 1,
        at_most: None,
    }
}

/// The condition that the permanent has the mark.
fn marked(mark: &str) -> Condition {
    Condition::Matches {
        what: Selector::This,
        filter: Filter {
            marked: Some(mark.to_owned()),
            ..Filter::default()
        },
    }
}

/// Give the permanent the mark.
fn mark(mark: &str) -> Effect {
    Effect::Mark {
        what: Selector::This,
        mark: mark.to_owned(),
        remove: false,
    }
}

/// The controller sacrifices the permanent.
fn sacrificed() -> Effect {
    Effect::SacrificeThese {
        what: Selector::This,
    }
}

/// The controller may do the effects.
fn may(effects: Vec<Effect>) -> Effect {
    Effect::May { effects }
}

/// Exile the card from the hand with leave to cast it for the alternative cost of the name.
fn exiled_with_leave(name: &str, face_down: bool) -> Effect {
    Effect::Exile {
        what: Selector::This,
        link: None,
        until_leaves: false,
        permit: Some(name.to_owned()),
        face_down,
    }
}

/// Put the card into the zone with this many counters of the kind.
fn this_with(zone: Zone, counter: &str, count: u32) -> Effect {
    Effect::Return {
        what: Selector::This,
        to: zone,
        counters: BTreeMap::from([(Word::new(counter), count)]),
        tapped: false,
        under_your_control: false,
        bottom: false,
        attacking: None,
        attach: false,
    }
}

/// Give objects power and toughness until the end of the turn.
fn pump(what: Selector, power: impl Into<Amount>, toughness: impl Into<Amount>) -> Effect {
    let by = Modification::AddPowerToughness(power.into(), toughness.into());
    Effect::continuous(what, vec![by])
}

/// The permanent has haste, and the abilities more.
fn haste_and(more: Vec<Ability>) -> StaticEffect {
    let haste = std::iter::once(Ability::keyword_of(word!("haste")));
    StaticEffect::Continuous {
        affects: Selector::This,
        modify: vec![Modification::Gain(
            haste.chain(more).map(Arc::new).collect(),
        )],
    }
}

/// A replacement of the event.
fn replaces(event: Replaced, with: Instead) -> StaticEffect {
    StaticEffect::Replacement(Replacement { event, with })
}

/// The event of the permanent entering the battlefield, as a replacement watches for it.
fn entering() -> Replaced {
    Replaced::Move {
        what: Selector::This,
        from: None,
        to: Some(Zone::BATTLEFIELD),
    }
}

/// The event of what is selected entering the battlefield.
fn arrives(what: Selector) -> Trigger {
    Trigger::Moves {
        what,
        from: None,
        to: Some(Zone::BATTLEFIELD),
    }
}

/// The event of this permanent entering the battlefield.
fn this_enters() -> Trigger {
    arrives(Selector::This)
}

/// The event of this permanent being put into a graveyard from the battlefield.
fn dies() -> Trigger {
    Trigger::Moves {
        what: Selector::This,
        from: Some(Zone::BATTLEFIELD),
        to: Some(Zone::GRAVEYARD),
    }
}

/// "When this Equipment enters, create the token, then attach this Equipment to it":
/// living weapon, For Mirrodin!, and job select.
fn armed(token: Behaviour) -> Vec<Ability> {
    let attach = Effect::Attach {
        what: Selector::This,
        to: Selector::It,
    };
    let create = Effect::CreateTokens {
        count: 1.into(),
        token: Arc::new(token),
        tapped: false,
        counters: BTreeMap::new(),
        then: vec![attach],
    };
    vec![Ability::triggered(this_enters(), vec![create])]
}

/// A static ability by which the permanent changes itself.
fn changes_this(change: Modification) -> Ability {
    Ability::static_ability(StaticEffect::Continuous {
        affects: Selector::This,
        modify: vec![change],
    })
}

/// Put this many +1/+1 counters on the permanent.
fn grown(count: impl Into<Amount>) -> Effect {
    Effect::put_counters(Selector::This, "+1/+1", count.into())
}

/// The permanent's power, changed by this much.
fn own_power(by: i32) -> Amount {
    Amount::counted(Counted::Sum(vec![
        Amount::counted(Counted::Power(Selector::This)),
        by.into(),
    ]))
}

/// The condition that the permanent is still on the battlefield.
fn on_battlefield() -> Condition {
    Condition::Matches {
        what: Selector::This,
        filter: Filter {
            zone: Some(Zone::BATTLEFIELD),
            ..Filter::default()
        },
    }
}

/// A cost of sacrificing a permanent of the payer's that passes the filter.
fn sacrificing(filter: Filter) -> Cost {
    Cost {
        sacrifice: Some(Selector::Choose(filter)),
        ..Cost::default()
    }
}

/// The card's mana cost, as a cost to pay.
fn mana_cost(word: &Written) -> Cost {
    Cost {
        mana: word.chars.cost.clone().map(Into::into),
        ..Cost::default()
    }
}

/// The number of times the spell was cast with the additional cost of the name paid.
fn paid(name: &str) -> Amount {
    Amount::counted(Counted::Paid(name.to_owned()))
}

/// The keyword's cost as an additional cost that may be paid any number of times:
/// replicate and squad.
fn repeated(word: &Written) -> Ability {
    Ability::AdditionalCost {
        name: word.keyword.to_owned(),
        cost: word.cost.clone(),
        optional: true,
        repeat: true,
    }
}

/// A token's values: its name, colours, types, one subtype, and 1/1.
fn token(name: &str, colours: &[&str], types: &[&str], subtype: &str) -> Behaviour {
    let mut values = Behaviour::default();
    values.name = name.to_owned();
    values.colours = Some(colours.iter().map(|colour| Word::new(colour)).collect());
    values.types = types.iter().map(|kind| Word::new(kind)).collect();
    values.subtypes = vec![Word::new(subtype)];
    (values.power, values.toughness) = (Some(1), Some(1));
    values
}

/// Leave to cast the card from its owner's graveyard, discarding a card that passes the
/// filter in addition to its other costs: retrace and jump-start.
fn cast_discarding(word: &Written, filter: Filter) -> Ability {
    Ability::CastFrom {
        name: word.keyword.to_owned(),
        from: Zone::GRAVEYARD,
        cost: Cost {
            discard: Some(pick(1, filter)),
            ..Cost::default()
        },
    }
}

/// "If this spell was cast for the cost of the name, exile it as it leaves the stack":
/// flashback and jump-start.
fn exiled_leaving_stack(name: &str) -> Ability {
    let leaving = Replaced::Move {
        what: Selector::This,
        from: Some(Zone::STACK),
        to: None,
    };
    Ability::static_ability(replaces(leaving, Instead::Zone(Zone::EXILE)))
        .works_from(Zone::STACK)
        .only_if(cast_with(name))
}

/// The event of this creature dealing combat damage to a player.
fn hits_a_player() -> Trigger {
    Trigger::Damage {
        source: Some(Selector::This),
        to: Some(Selector::Players),
        combat: Some(true),
    }
}

/// The event of this creature attacking.
fn attacks() -> Trigger {
    Trigger::Attacks {
        what: Selector::This,
    }
}

/// The event of this creature becoming blocked.
fn blocked() -> Trigger {
    Trigger::Blocked {
        what: Selector::This,
    }
}

/// The event of the controller's upkeep beginning.
fn your_upkeep() -> Trigger {
    Trigger::Begins {
        step: "upkeep".to_owned(),
        whose: Some(Who::You),
    }
}

/// An alternative cost that gives the permanent haste, and abilities more,
/// and does something to it at the beginning of the next end step: dash and blitz.
fn hasty(name: &str, word: &Written, more: Vec<Ability>, at_end: Effect) -> Vec<Ability> {
    let [cost, end] = until_end(name, word, at_end);
    vec![
        cost,
        Ability::static_ability(haste_and(more)).only_if(cast_with(name)),
        end,
    ]
}

/// An alternative cost, and something done to the permanent at the beginning of the next
/// end step when the spell was cast for it: dash, blitz, and warp.
fn until_end(name: &str, word: &Written, at_end: Effect) -> [Ability; 2] {
    let end = Effect::Delayed {
        when: Trigger::Begins {
            step: "end".to_owned(),
            whose: None,
        },
        effects: vec![at_end],
        this_turn: false,
    };
    [
        Ability::alternative_cost(name, word.cost.clone()),
        Ability::triggered(this_enters(), vec![end]).only_if(cast_with(name)),
    ]
}

/// "When this dies, if it had no counters of the kind, return it with one": undying and
/// persist.
fn returns(counter: &str) -> Vec<Ability> {
    let none = Condition::Counters {
        of: Selector::This,
        counter: Word::new(counter),
        at_least: 0,
        at_most: Some(0),
    };
    let back = this_with(Zone::BATTLEFIELD, counter, 1);
    vec![Ability::triggered(dies(), vec![back]).only_if(none)]
}

/// "This enters with this many counters of the kind."
fn enters_with(counter: &str, count: Amount) -> Ability {
    let counters = Instead::Counters {
        kind: Word::new(counter),
        count,
    };
    Ability::static_ability(replaces(entering(), counters))
}

/// "At the beginning of your upkeep, remove a time counter from this. When the last is
/// removed, do the effect": vanishing, and suspend from exile.
fn ticking(then: Effect) -> [Ability; 2] {
    let last = Trigger::CountersRemoved {
        what: Selector::This,
        counter: Some(word!("time")),
        last: true,
    };
    let tick = Effect::remove_counter(Selector::This, "time");
    [
        Ability::triggered(your_upkeep(), vec![tick]).only_if(has_counter("time")),
        Ability::triggered(last, vec![then]),
    ]
}

/// "When you cast this spell, copy it this many times": storm, gravestorm, replicate, and
/// conspire.
fn copied(count: Amount) -> Ability {
    let copy = Effect::CopySpell {
        what: Selector::EventObject,
        count,
    };
    Ability::triggered(Trigger::CastThis {}, vec![copy])
}

/// An alternative cost paid to cast the card from exile, for one an effect has given leave.
fn cast_from_exile(name: &str, cost: Cost) -> Ability {
    Ability::AlternativeCost {
        name: name.to_owned(),
        cost,
        from: Zone::EXILE,
        hand_only: false,
        permitted: true,
        sorcery: false,
        face_down: None,
    }
}

/// The spell's cost may be paid in part with the controller's objects that pass the
/// filter: convoke, improvise, and delve.
fn paid_by(give: Give, filter: Filter, colours: bool) -> Vec<Ability> {
    let paid = StaticEffect::PaidBy {
        give,
        filter,
        colours,
    };
    vec![Ability::static_ability(paid).works_from(Zone::STACK)]
}

/// "Cost: attach this to target permanent of the kind you control. Activate only as a
/// sorcery": equip and fortify.
fn attaches(word: &Written, kind: &str) -> Vec<Ability> {
    let yours = Filter {
        controller: Some(Who::You),
        ..Filter::of_type(kind)
    };
    let attach = Effect::Attach {
        what: Selector::This,
        to: Selector::Target(0),
    };
    vec![
        Ability::activated(word.cost.clone(), vec![attach])
            .targeting(TargetSpec::objects(yours))
            .as_sorcery(),
    ]
}

/// Morph, megamorph, and disguise: cast the card face down for {3}, and turn it face up
/// for the keyword's cost, megamorph's with a +1/+1 counter.
fn face_down_cost(word: &Written) -> Vec<Ability> {
    let face_down = if word.keyword == "disguise" {
        FaceDown::Ward
    } else {
        FaceDown::Plain
    };
    vec![
        Ability::AlternativeCost {
            name: word.keyword.to_owned(),
            cost: mana(3),
            from: Zone::HAND,
            hand_only: false,
            permitted: false,
            sorcery: false,
            face_down: Some(face_down),
        },
        Ability::TurnFaceUp {
            cost: word.cost.clone(),
            effects: if word.keyword == "megamorph" {
                vec![grown(1)]
            } else {
                Vec::new()
            },
        },
    ]
}

/// A characteristic-defining ability that changes the object's own characteristics.
fn defines(change: Modification) -> Vec<Ability> {
    vec![Ability::Static {
        zone: Zone::BATTLEFIELD,
        characteristic_defining: true,
        condition: None,
        effect: StaticEffect::Continuous {
            affects: Selector::This,
            modify: vec![change],
        },
    }]
}

/// A filter with this mana value.
fn with_mana_value(filter: Filter, value: Amount) -> Filter {
    Filter {
        mana_value: Some(Range {
            at_least: Some(value.clone()),
            at_most: Some(value),
        }),
        ..filter
    }
}

/// Do the effects if the card the ability is on is still in the zone.
fn still_in(zone: Zone, then: Vec<Effect>) -> Effect {
    let there = Filter {
        zone: Some(zone),
        ..Filter::default()
    };
    Effect::If {
        condition: Condition::Matches {
            what: Selector::This,
            filter: there,
        },
        then,
        otherwise: Vec::new(),
    }
}

/// Every creature type (205.3m): one word each, but for Time Lord.
const CREATURE_TYPES: &str = "\
advisor aenar aetherborn alien ally andorian android angel antelope ape archer archon \
armadillo army artificer assassin assembly-worker astartes atog aurochs avatar azra \
badger bajoran balloon barbarian bard basilisk bat bear beast beaver beeble beholder \
berserker betazoid bird bison blinkmoth boar bolian borg brikar bringer brushwagg \
caitian camarid camel capybara cardassian caribou carrier cat centaur child chimera \
citizen cleric clown cockatrice construct coward coyote crab crocodile c’tan custodes \
cyberman cyclops dalek dauthi demigod demon denobulan deserter detective devil \
dinosaur djinn doctor dog dragon drake dreadnought drix drone druid dryad dwarf \
echidna edosian efreet egg el-aurian elder eldrazi elemental elephant elf elk \
employee eternal excalbian eye faerie ferengi ferret fish flagbearer fox fractal frog \
fungus gamer gamma gargoyle germ giant giraffe gith glimmer gnoll gnome goat goblin \
god golem gorgon gorn graveborn gremlin griffin guest hag halfling hamster harpy \
hedgehog hellion hero hippo hippogriff hirogen homarid homunculus horror horse human \
hydra hyena illusion illyrian imp incarnation inhuman inkling inquisitor insect \
jackal jellyfish jem’hadar juggernaut kangaroo kavu kelpien kirin kithkin klingon \
knight kobold kor kraken kree kwejian llama lamia lammasu lanthanite leech lemur \
leviathan lhurgoyf licid lizard lobster manticore masticore medusan melkotian \
mercenary merfolk metathran minion minotaur mite mole monger mongoose monk monkey \
moogle moonfolk mount mouse mutant myr mystic na’kuhl nautilus necron nephilim \
nightmare nightstalker ninja noble noggle nomad nymph ocampa octopus officer ogre \
ooze orb orc orgg orion otter ouphe ox oyster pangolin peasant pegasus pentavite \
performer pest phelddagrif phoenix phyrexian pilot pincher pirate plant platypus \
porcupine possum praetor primarch prism processor q qu rabbit raccoon ranger rat \
rebel reflection rhino rigger robot rogue romulan sable salamander samurai sand \
saproling satyr scarecrow scientist scion scorpion scout sculpture seal serf serpent \
servo shade shaman shapeshifter shark sheep shi’ar siren skeleton skrull skunk slith \
sliver sloth slug snail snake soldier soltari sorcerer spawn specter spellshaper \
sphinx spider spike spirit splinter sponge spy squid squirrel starfish surrakar \
survivor symbiote synth talaxian talosian tamarian tellarite tentacle tetravite \
thalakos tholian thopter thrull tiefling tosk toy treefolk tribble trill trilobite \
triskelavite troll turtle tyranid unicorn utrom vampire varmint vau-n’akat vedalken \
villain volver vorta vulcan wall walrus warlock warrior weasel weird werewolf whale \
wizard wolf wolverine wombat worm wraith wurm xindi yeti zombie zubera";

/// Every creature type, as a subtype is written.
fn creature_types() -> impl Iterator<Item = &'static str> {
    CREATURE_TYPES.split_whitespace().chain(["time lord"])
}

/// The name of the leave a revealed companion has to be put into its owner's hand.
pub(crate) const COMPANION: &str = "companion";

/// A keyword ability and the abilities it stands for.
type Stood = (Arc<Ability>, Vec<Arc<Ability>>);

/// How many keyword abilities' expansions are kept before they are all forgotten.
const STOOD_LIMIT: usize = 4096;

thread_local! {
    /// What each keyword ability met so far stands for. An entry keeps the keyword ability
    /// it was made for, so its place in memory names it for as long as the entry is kept.
    static STOOD: RefCell<BTreeMap<usize, Stood>> = const { RefCell::new(BTreeMap::new()) };
}

/// The abilities a keyword ability on an object stands for, or none when it stands for
/// none.
fn stands_for(ability: &Ability, chars: &Chars) -> Option<Vec<Arc<Ability>>> {
    let Ability::Keyword {
        keyword,
        cost,
        amount,
        filter,
    } = ability
    else {
        return None;
    };
    let (_, write) = STANDING
        .iter()
        .find(|(word, _)| *word == keyword.as_str())?;
    let word = Written {
        keyword,
        cost: cost.clone().unwrap_or_default(),
        amount: amount.unwrap_or(1),
        filter: filter.clone().unwrap_or_default(),
        chars,
    };
    Some(write(&word).into_iter().map(Arc::new).collect())
}

/// The keywords that stand for abilities, as words.
fn standing() -> &'static [Word] {
    words!(STANDING.iter().map(|(word, _)| word).collect::<Vec<_>>())
}

/// The abilities an object's keywords stand for.
pub(crate) fn expand(chars: &Chars, more: &mut Vec<Arc<Ability>>) {
    for ability in chars.abilities.iter() {
        let standing = ability
            .keyword()
            .is_some_and(|keyword| standing().contains(&keyword));
        if standing {
            STOOD.with(|stood| {
                let mut stood = stood.borrow_mut();
                let place = Arc::as_ptr(ability) as usize;
                if stood.len() > STOOD_LIMIT && !stood.contains_key(&place) {
                    stood.clear();
                }
                let (_, made) = stood.entry(place).or_insert_with(|| {
                    let made = stands_for(ability, chars).unwrap_or_default();
                    (Arc::clone(ability), made)
                });
                more.extend(made.iter().cloned());
            });
        }
    }
}

/// The qualities an object has protection from, or a kind of land it walks through.
pub(crate) fn qualities(chars: &Chars, word: Word) -> impl Iterator<Item = &Filter> {
    keyed(chars.abilities.iter(), word)
}

/// The qualities the keyword names among some abilities.
fn keyed<'a>(
    abilities: impl Iterator<Item = &'a Arc<Ability>>,
    word: Word,
) -> impl Iterator<Item = &'a Filter> {
    abilities.filter_map(move |ability| match &**ability {
        Ability::Keyword {
            keyword,
            filter: Some(filter),
            ..
        } if *keyword == word => Some(filter),
        _ => None,
    })
}

/// Whether an object, or a player, has protection from an object. A player has the
/// protection the lasting effects on them give (702.16).
pub(crate) fn protected(game: &Game, protects: Target, from: ObjectId) -> bool {
    let protection = word!("protection");
    match protects {
        Target::Object(object) => game.chars(object).is_some_and(|chars| {
            let ctx = Ctx::of(object, chars.controller);
            let look = game.look();
            qualities(&chars, protection).any(|quality| look.matches(&ctx, quality, from))
        }),
        // Most players have no protection, so the characteristics are read only for one
        // who has.
        Target::Player(player) => {
            let ctx = Ctx::of(from, player);
            let gained = game.on_player(player).filter_map(|change| match change {
                Modification::Gain(abilities) => Some(abilities.iter()),
                _ => None,
            });
            let mut qualities = keyed(gained.flatten(), protection).peekable();
            qualities.peek().is_some() && {
                let look = game.look();
                qualities.any(|quality| look.matches(&ctx, quality, from))
            }
        }
    }
}

/// The number after a keyword an object has, added up over every instance.
pub(crate) fn amount(chars: &Chars, word: Word) -> u32 {
    let held = chars
        .abilities
        .iter()
        .filter_map(|ability| match &**ability {
            Ability::Keyword {
                keyword, amount, ..
            } if *keyword == word => Some(amount.unwrap_or(1)),
            _ => None,
        });
    held.sum()
}

/// What the rules forbid because of what an object is.
pub(crate) fn allows(game: &Game, asks: Asks) -> bool {
    let has =
        |id: ObjectId, word: Word| game.chars(id).is_some_and(|chars| chars.has_keyword(word));
    match asks {
        Asks::Target {
            source,
            controller,
            target: Target::Object(target),
        } => {
            let theirs = game
                .chars(target)
                .is_some_and(|chars| chars.controller != controller);
            !(has(target, word!("shroud"))
                || (has(target, word!("hexproof")) && theirs)
                || protected(game, Target::Object(target), source))
        }
        Asks::Target { source, target, .. } => !protected(game, target, source),
        Asks::Destroy(id) => !has(id, word!("indestructible")),
        Asks::Counter(id) => !has(id, word!("can't be countered")),
        // A detained permanent's activated abilities can't be activated (701.35a).
        Asks::Activate(id) => game
            .derived()
            .objects
            .get(&id)
            .is_none_or(|chars| !chars.has_keyword(word!("can't activate"))),
        // Day and night alone transform a permanent with daybound or nightbound (702.145b,
        // 702.145e).
        Asks::Transform(id) => !has(id, word!("daybound")) && !has(id, word!("nightbound")),
        // An instant or a sorcery that would be put onto the battlefield stays where it is
        // (304.4, 307.4).
        Asks::Enter { what, back } => game.object(what).is_none_or(|object| {
            let values = object.copiable.back.as_ref().filter(|_| back);
            let values = values.unwrap_or(&object.copiable);
            !values
                .types
                .iter()
                .any(|kind| kind == "instant" || kind == "sorcery")
        }),
        Asks::Damage { source, to } => !protected(game, to, source),
        Asks::Attach { what, to } => {
            let Some(chars) = game.chars(what) else {
                return false;
            };
            let enchants = chars.abilities.iter().find_map(|ability| match &**ability {
                Ability::Enchant { target } => Some(target),
                _ => None,
            });
            let to = match to {
                Target::Object(to) => to,
                // Only an Aura whose enchant ability names players is attached to a player,
                // and never to one with protection from it (303.4, 702.16c).
                Target::Player(player) => {
                    return enchants.is_some_and(|spec| spec.players)
                        && !game.player(player).lost
                        && !protected(game, Target::Player(player), what);
                }
            };
            let Some(host) = game.chars(to) else {
                return false;
            };
            let ctx = Ctx::of(what, chars.controller);
            let wanted = enchants.and_then(|spec| spec.objects.as_ref());
            // An Aura that returned a card to the battlefield and was attached to it may
            // enchant only the permanent the card became, as Animate Dead does.
            let follows = game.object(what).and_then(|object| object.rare().follows);
            // What is attached to something is attached to a permanent, unless its enchant
            // ability names another zone, as Animate Dead's names a graveyard (303.4a).
            let zone = wanted
                .and_then(|filter| filter.zone)
                .filter(|_| follows.is_none());
            let there = match zone {
                Some(zone) => game.object(to).is_some_and(|host| host.zone == zone),
                None => game.battlefield().contains(&to),
            };
            let fits = match enchants {
                Some(_) if follows.is_some() => follows == Some(to),
                Some(_) => wanted.is_some_and(|filter| game.look().matches(&ctx, filter, to)),
                None if chars.is_a(word!("equipment")) => host.is(word!("creature")),
                None if chars.is_a(word!("fortification")) => host.is(word!("land")),
                None => false,
            };
            there
                && fits
                && !chars.is(word!("creature"))
                && !protected(game, Target::Object(to), what)
        }
    }
}

/// What damage that is dealt does.
///
/// Damage to a player is lost life, or poison counters from a source with infect. Damage
/// to a planeswalker or a battle removes that many loyalty or defense counters. Damage to
/// a creature is marked on it, or is -1/-1 counters from a source with wither or infect.
/// A source with lifelink has its controller gain that much life, and one with toxic gives
/// a player it deals combat damage to that many more poison counters.
pub(crate) fn damage(
    game: &mut Game,
    chooser: &mut dyn Chooser,
    source: ObjectId,
    to: Target,
    amount: u32,
    combat: bool,
    _: bool,
) {
    let by = game.chars(source).unwrap_or_default();
    let counters = |on: Target, kind: &str, count: u32| Event::Counters {
        on,
        kind: Word::new(kind),
        count,
    };
    match to {
        Target::Player(player) => {
            if by.has_keyword(word!("infect")) {
                game.perform(counters(to, "poison", amount), chooser);
            } else {
                game.lose_life(player, amount);
            }
            let toxic = self::amount(&by, word!("toxic"));
            if combat && toxic > 0 {
                game.perform(counters(to, "poison", toxic), chooser);
            }
            let commander = game.object(source).and_then(|object| object.card);
            if let Some(card) = commander.filter(|card| combat && State::of(game).commands(*card)) {
                State::of_mut(game).dealt_by_commander(player, card, amount);
            }
            game.note(player, What::Damaged(amount));
        }
        Target::Object(id) => {
            let Some(chars) = game.chars(id) else {
                return;
            };
            let kinds = [
                (word!("planeswalker"), word!("loyalty")),
                (word!("battle"), word!("defense")),
            ];
            for (kind, counter) in kinds {
                if chars.is(kind)
                    && let Some(object) = game.object_mut(id)
                    && let Some(held) = object.counters.get_mut(&counter)
                {
                    let removed = amount.min(*held);
                    *held -= removed;
                    game.counters_removed(to, counter, removed);
                }
            }
            if chars.is(word!("creature")) {
                if by.has_keyword(word!("wither")) || by.has_keyword(word!("infect")) {
                    game.perform(counters(to, "-1/-1", amount), chooser);
                } else if let Some(object) = game.object(id) {
                    let marked = object.damage.saturating_add(amount);
                    let deathtouched = object.deathtouched || by.has_keyword(word!("deathtouch"));
                    game.set_damage(id, marked, deathtouched);
                }
            }
        }
    }
    if by.has_keyword(word!("lifelink")) {
        let event = Event::GainLife {
            player: by.controller,
            amount,
        };
        game.perform(event, chooser);
    }
}

/// The values a face-down spell or permanent has (708.2): a 2/2 creature with no name,
/// mana cost, colour, subtype, or ability, but ward {2} when it was cloaked or cast
/// disguised.
pub(crate) fn face_down(kind: FaceDown) -> Arc<Behaviour> {
    static HIDDEN: LazyLock<[Arc<Behaviour>; 2]> = LazyLock::new(|| {
        let hidden = |abilities: Vec<Arc<Ability>>| {
            let mut values = Behaviour::default();
            values.types = vec![word!("creature")];
            (values.power, values.toughness) = (Some(2), Some(2));
            values.abilities = abilities;
            Arc::new(values)
        };
        let ward = Ability::Keyword {
            keyword: word!("ward"),
            cost: Some(mana(2)),
            amount: None,
            filter: None,
        };
        [hidden(Vec::new()), hidden(vec![Arc::new(ward)])]
    });
    Arc::clone(&HIDDEN[usize::from(kind == FaceDown::Ward)])
}

/// What the rules bring into the game by name: the emblem that stands for a designation a
/// player can take, or a dungeon, whose rooms are read from `dungeons.json`.
///
/// Two rooms of Dungeon of the Mad Mage are written as near as the language allows: the
/// cards Runestone Caverns exiles cannot then be played, and Mad Wizard's Lair lets a card
/// cast free come from anywhere in the hand, not only the three just drawn.
///
/// The monarch (726) draws a card as their end step begins, and stops being the monarch
/// when a creature deals combat damage to them, its controller becoming the monarch. The
/// player with the initiative (727) ventures into Undercity as they take it and as their
/// upkeep begins, and loses it the same way.
pub(crate) fn designation(name: &str) -> Option<Arc<Behaviour>> {
    static NAMED: LazyLock<BTreeMap<String, Arc<Behaviour>>> = LazyLock::new(|| {
        let made = |name: &str, abilities: Vec<Ability>| {
            let mut values = Behaviour::default();
            values.name = name.to_owned();
            values.abilities = abilities.into_iter().map(Arc::new).collect();
            Arc::new(values)
        };
        let from_command = |when: Trigger, effects: Vec<Effect>| {
            Ability::triggered(when, effects).works_from(Zone::COMMAND)
        };
        let taken_by_damage = |name: &str| {
            let damage = Trigger::Damage {
                source: Some(Selector::Each(creature())),
                to: Some(Selector::You),
                combat: Some(true),
            };
            let taken = Effect::Designate {
                name: name.to_owned(),
                who: Selector::ControllerOf(Box::new(Selector::EventSource)),
            };
            from_command(damage, vec![taken])
        };
        let undercity = || {
            vec![Effect::Venture {
                dungeons: vec!["Undercity".to_owned()],
            }]
        };
        let your_end = Trigger::Begins {
            step: "end".to_owned(),
            whose: Some(Who::You),
        };
        let monarch = vec![
            from_command(your_end, vec![Effect::draw_a_card()]),
            taken_by_damage("monarch"),
        ];
        let takes = Trigger::Takes {
            name: "initiative".to_owned(),
            who: Some(Who::You),
        };
        let initiative = vec![
            from_command(takes, undercity()),
            from_command(your_upkeep(), undercity()),
            taken_by_damage("initiative"),
        ];
        let dungeons: Vec<Behaviour> =
            serde_json::from_str(include_str!("dungeons.json")).expect("the dungeons read");
        let mut named = BTreeMap::from([
            ("monarch".to_owned(), made("monarch", monarch)),
            ("initiative".to_owned(), made("initiative", initiative)),
        ]);
        named.extend(
            dungeons
                .into_iter()
                .map(|values| (values.name.clone(), Arc::new(values))),
        );
        named
    });
    NAMED.get(name).cloned()
}

/// What a permanent enters the battlefield with from its printed values alone: a
/// planeswalker's loyalty, a battle's defense, and a Saga's first lore counter.
pub(crate) fn enters(values: &Behaviour, counters: &mut BTreeMap<Word, u32>) {
    let mut put = |kind: Word, count: u32| *counters.entry(kind).or_default() += count;
    if let Some(loyalty) = values.loyalty {
        put(word!("loyalty"), loyalty);
    }
    if let Some(defense) = values.defense {
        put(word!("defense"), defense);
    }
    if values.subtypes.contains(&word!("saga")) {
        put(word!("lore"), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every keyword that stands for abilities stands for at least one, with whatever cost,
    /// number, and quality it is given.
    #[test]
    fn every_standing_keyword_reads() {
        let chars = Chars {
            colours: Arc::new([word!("red")].into_iter().collect()),
            ..Chars::default()
        };
        for (keyword, _) in STANDING {
            let ability = Ability::Keyword {
                keyword: Word::new(keyword),
                cost: Some(mana(1)),
                amount: Some(2),
                filter: Some(Filter::default()),
            };
            let made = stands_for(&ability, &chars).expect("the keyword is in the table");
            assert!(!made.is_empty(), "{keyword} stands for no ability");
        }
    }
}
