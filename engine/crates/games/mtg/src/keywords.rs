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

use riffle_engine::language::{Ability, Behaviour, Cost, FaceDown, Filter};
use riffle_engine::{Asks, Chars, Chooser, Ctx, Event, Game, ObjectId, Target, What};
use serde_json::{Value, json};

/// The abilities a keyword stands for, written in the behaviour language. `cost` is the
/// keyword's cost, `amount` its number, and `filter` the quality it names; `instant` says
/// whether the card may be cast at an instant's time.
fn stands_for(keyword: &str, cost: &Value, amount: u32, filter: &Value, instant: bool) -> Value {
    let pump = |what: &str, by: i64| json!({"continuous": {"affects": what, "modify": [{"add_power_toughness": [by, by]}]}});
    let returns = |counter: &str| {
        json!([{
            "kind": "triggered",
            "when": {"moves": {"what": "this", "from": "battlefield", "to": "graveyard"}},
            "condition": {"counters": {"of": "this", "counter": counter, "at_most": 0}},
            "effects": [{"return": {"what": "this", "to": "battlefield", "counters": {counter: 1}}}],
        }])
    };
    let enters_with = |counter: &str| {
        json!({
            "kind": "static",
            "effect": {"replacement": {
                "event": {"move": {"what": "this", "to": "battlefield"}},
                "with": {"counters": {"kind": counter, "count": amount}},
            }},
        })
    };
    let your_upkeep = json!({"begins": {"step": "upkeep", "whose": "you"}});
    let attaches = |kind: &str| {
        json!([{
            "kind": "activated",
            "cost": cost,
            "targets": [{"objects": {"types": [kind], "controller": "you"}}],
            "effects": [{"attach": {"what": "this", "to": {"target": 0}}}],
            "sorcery": true,
        }])
    };
    match keyword {
        "ward" => json!([{
            "kind": "triggered",
            "when": {"targeted": {"what": "this", "by": "opponent"}},
            "effects": [{"counter": {"what": "event_source", "unless": cost}}],
        }]),
        "equip" => attaches("creature"),
        "fortify" => attaches("land"),
        "cycling" => {
            let mut cost = cost.clone();
            cost["discard_this"] = json!(true);
            json!([{"kind": "activated", "cost": cost, "zone": "hand", "effects": [{"draw": {}}]}])
        }
        "flashback" => json!([
            {"kind": "alternative_cost", "name": "flashback", "cost": cost, "from": "graveyard"},
            {
                "kind": "static",
                "zone": "stack",
                "condition": {"cast_with": "flashback"},
                "effect": {"replacement": {
                    "event": {"move": {"what": "this", "from": "stack"}},
                    "with": {"zone": "exile"},
                }},
            },
        ]),
        "kicker" => json!([
            {"kind": "additional_cost", "name": "kicker", "cost": cost, "optional": true},
        ]),
        "prowess" => json!([{
            "kind": "triggered",
            "when": {"casts": {"who": "you", "what": {"not_types": ["creature"]}}},
            "effects": [pump("this", 1)],
        }]),
        "undying" => returns("+1/+1"),
        "persist" => returns("-1/-1"),
        "exalted" => json!([{
            "kind": "triggered",
            "when": {"attacks": {"what": {"each": {"types": ["creature"], "controller": "you"}}}},
            "condition": {"is": {
                "amount": {"count": {"attacking": true}},
                "at_most": 1,
            }},
            "effects": [pump("event_object", 1)],
        }]),
        "annihilator" => json!([{
            "kind": "triggered",
            "when": {"attacks": {"what": "this"}},
            "effects": [{"sacrifice": {"who": "defending_player", "count": amount}}],
        }]),
        "afterlife" => json!([{
            "kind": "triggered",
            "when": {"moves": {"what": "this", "from": "battlefield", "to": "graveyard"}},
            "effects": [{"create_tokens": {"count": amount, "token": {
                "name": "Spirit",
                "colours": ["white", "black"],
                "types": ["creature"],
                "subtypes": ["spirit"],
                "power": 1,
                "toughness": 1,
                "abilities": [{"kind": "keyword", "keyword": "flying"}],
            }}}],
        }]),
        "bushido" => json!([
            {
                "kind": "triggered",
                "when": {"blocks": {"what": "this"}},
                "effects": [pump("this", i64::from(amount))],
            },
            {
                "kind": "triggered",
                "when": {"blocked": {"what": "this"}},
                "effects": [pump("this", i64::from(amount))],
            },
        ]),
        "battle cry" => json!([{
            "kind": "triggered",
            "when": {"attacks": {"what": "this"}},
            "effects": [{"continuous": {
                "affects": {"each": {"types": ["creature"], "attacking": true, "other": true}},
                "modify": [{"add_power_toughness": [1, 0]}],
            }}],
        }]),
        "afflict" => json!([{
            "kind": "triggered",
            "when": {"blocked": {"what": "this"}},
            "effects": [{"lose_life": {"who": "defending_player", "amount": amount}}],
        }]),
        "poisonous" => json!([{
            "kind": "triggered",
            "when": {"damage": {"source": "this", "to": "players", "combat": true}},
            "effects": [{"put_counters": {"what": "event_player", "counter": "poison", "count": amount}}],
        }]),
        "evolve" => {
            let bigger = |part: &str| {
                json!({"is": {
                    "amount": {part: "event_object"},
                    "at_least": {"sum": [{part: "this"}, 1]},
                }})
            };
            json!([{
                "kind": "triggered",
                "when": {"moves": {
                    "what": {"each": {"types": ["creature"], "controller": "you", "other": true}},
                    "to": "battlefield",
                }},
                "condition": {"any": [bigger("power"), bigger("toughness")]},
                "effects": [{"put_counters": {"what": "this", "counter": "+1/+1"}}],
            }])
        }
        "split second" => json!([
            {"kind": "static", "zone": "stack", "effect": "no_spells_or_abilities"},
        ]),
        "buyback" => json!([
            {"kind": "additional_cost", "name": "buyback", "cost": cost, "optional": true},
            {
                "kind": "static",
                "zone": "stack",
                "condition": {"all": [{"cast_with": "buyback"}, "resolving"]},
                "effect": {"replacement": {
                    "event": {"move": {"what": "this", "from": "stack", "to": "graveyard"}},
                    "with": {"zone": "hand"},
                }},
            },
        ]),
        "evoke" => json!([
            {"kind": "alternative_cost", "name": "evoke", "cost": cost},
            {
                "kind": "triggered",
                "when": {"moves": {"what": "this", "to": "battlefield"}},
                "condition": {"cast_with": "evoke"},
                "effects": [{"sacrifice_these": {"what": "this"}}],
            },
        ]),
        "entwine" => json!([
            {"kind": "additional_cost", "name": "entwine", "cost": cost, "optional": true},
        ]),
        "affinity" => {
            let mut per = filter.clone();
            per["controller"] = json!("you");
            json!([{
                "kind": "static",
                "zone": "stack",
                "effect": {"cost_reduction": {"spells": {"not": {"other": true}}, "mana": "{1}", "per": per}},
            }])
        }
        "fading" => json!([enters_with("fade"), {
            "kind": "triggered",
            "when": your_upkeep,
            "effects": [{"if": {
                "condition": {"counters": {"of": "this", "counter": "fade", "at_least": 1}},
                "then": [{"remove_counters": {"what": "this", "counter": "fade"}}],
                "otherwise": [{"sacrifice_these": {"what": "this"}}],
            }}],
        }]),
        "modular" => json!([enters_with("+1/+1"), {
            "kind": "triggered",
            "when": {"moves": {"what": "this", "from": "battlefield", "to": "graveyard"}},
            "targets": [{"objects": {"types": ["artifact"], "not": {"not_types": ["creature"]}}}],
            "effects": [{"may": {"effects": [{"put_counters": {
                "what": {"target": 0},
                "counter": "+1/+1",
                "count": {"counters": {"of": "this", "counter": "+1/+1"}},
            }}]}}],
        }]),
        "graft" => json!([enters_with("+1/+1"), {
            "kind": "triggered",
            "when": {"moves": {"what": {"each": {"types": ["creature"], "other": true}}, "to": "battlefield"}},
            "condition": {"counters": {"of": "this", "counter": "+1/+1", "at_least": 1}},
            "effects": [{"may": {"effects": [
                {"remove_counters": {"what": "this", "counter": "+1/+1"}},
                {"put_counters": {"what": "event_object", "counter": "+1/+1"}},
            ]}}],
        }]),
        "bloodthirst" => {
            let mut ability = enters_with("+1/+1");
            ability["condition"] = json!({"damaged": {"who": "opponent"}});
            json!([ability])
        }
        "flanking" => json!([{
            "kind": "triggered",
            "when": {"blocks": {"what": {"each": {"types": ["creature"], "not_keywords": ["flanking"]}}}},
            "condition": {"matches": {"what": "event_source", "filter": {"not": {"other": true}}}},
            "effects": [pump("event_object", -1)],
        }]),
        "rampage" => {
            let beyond = json!({"sum": [{"count": {"types": ["creature"], "blocks": "this"}}, -1]});
            let by = json!({"times": [beyond, amount]});
            json!([{
                "kind": "triggered",
                "when": {"blocked": {"what": "this"}},
                "effects": [{"continuous": {"affects": "this", "modify": [{"add_power_toughness": [by, by]}]}}],
            }])
        }
        "dredge" => {
            let library = json!({"count": {"zone": "library", "owner": "you"}});
            json!([{
                "kind": "static",
                "zone": "graveyard",
                "condition": {"is": {"amount": library, "at_least": amount}},
                "effect": {"replacement": {
                    "event": {"draw": {"who": "you"}},
                    "with": {"effects": [
                        {"may": {"effects": [
                            {"mill": {"who": "you", "count": amount}},
                            {"return": {"what": "this", "to": "hand"}},
                        ]}},
                        {"if": {
                            "condition": {"matches": {"what": "this", "filter": {"zone": "graveyard"}}},
                            "then": [{"draw": {}}],
                        }},
                    ]},
                }},
            }])
        }
        "vanishing" => json!([
            enters_with("time"),
            {
                "kind": "triggered",
                "when": your_upkeep,
                "condition": {"counters": {"of": "this", "counter": "time", "at_least": 1}},
                "effects": [{"remove_counters": {"what": "this", "counter": "time"}}],
            },
            {
                "kind": "triggered",
                "when": {"counters_removed": {"what": "this", "counter": "time", "last": true}},
                "effects": [{"sacrifice_these": {"what": "this"}}],
            },
        ]),
        "cumulative upkeep" => json!([{
            "kind": "triggered",
            "when": your_upkeep,
            "effects": [
                {"put_counters": {"what": "this", "counter": "age"}},
                {"unless": {
                    "who": "you",
                    "cost": cost,
                    "times": {"counters": {"of": "this", "counter": "age"}},
                    "effects": [{"sacrifice_these": {"what": "this"}}],
                }},
            ],
        }]),
        "crew" => json!([{
            "kind": "activated",
            "cost": {"tap_others": {"power": amount, "filter": {"types": ["creature"]}}},
            "effects": [{"continuous": {"affects": "this", "modify": [{"add_types": ["creature"]}]}}],
        }]),
        "storm" => json!([{
            "kind": "triggered",
            "when": {"cast_this": {}},
            "effects": [{"copy_spell": {"what": "event_object", "count": "event_amount"}}],
        }]),
        "cascade" => json!([{
            "kind": "triggered",
            "when": {"cast_this": {}},
            "effects": [{"cascade": {}}],
        }]),
        "madness" => json!([
            {"kind": "alternative_cost", "name": "madness", "cost": cost, "from": "exile", "permitted": true},
            {
                "kind": "static",
                "zone": "hand",
                "effect": {"replacement": {"event": {"discard": {"what": "this"}}, "with": {"zone": "exile"}}},
            },
            {
                "kind": "triggered",
                "zone": "exile",
                "when": {"discards": {"what": "this"}},
                "effects": [
                    {"may": {"effects": [{"cast": {"what": "this", "way": "madness"}}]}},
                    still_exiled(json!([{"return": {"what": "this", "to": "graveyard"}}])),
                ],
            },
        ]),
        "foretell" => json!([
            {
                "kind": "activated",
                "zone": "hand",
                "special": true,
                "condition": "your_turn",
                "cost": {"mana": "{2}"},
                "effects": [{"exile": {"what": "this", "permit": "foretell", "face_down": true}}],
            },
            {"kind": "alternative_cost", "name": "foretell", "cost": cost, "from": "exile", "permitted": true},
        ]),
        "plot" => json!([
            {
                "kind": "activated",
                "zone": "hand",
                "special": true,
                "sorcery": true,
                "cost": cost,
                "effects": [{"exile": {"what": "this", "permit": "plot"}}],
            },
            {
                "kind": "alternative_cost",
                "name": "plot",
                "cost": {},
                "from": "exile",
                "permitted": true,
                "sorcery": true,
            },
        ]),
        "suspend" => json!([
            {
                "kind": "activated",
                "zone": "hand",
                "special": true,
                "sorcery": !instant,
                "cost": cost,
                "effects": [{"return": {"what": "this", "to": "exile", "counters": {"time": amount}}}],
            },
            {
                "kind": "triggered",
                "zone": "exile",
                "when": your_upkeep,
                "condition": {"counters": {"of": "this", "counter": "time", "at_least": 1}},
                "effects": [{"remove_counters": {"what": "this", "counter": "time"}}],
            },
            {
                "kind": "triggered",
                "zone": "exile",
                "when": {"counters_removed": {"what": "this", "counter": "time", "last": true}},
                "effects": [{"may": {"effects": [{"cast": {"what": "this", "way": "suspend"}}]}}],
            },
            {"kind": "alternative_cost", "name": "suspend", "cost": {}, "from": "exile", "permitted": true},
            {
                "kind": "static",
                "condition": {"all": [{"cast_with": "suspend"}, "control_kept"]},
                "effect": {"continuous": {
                    "affects": "this",
                    "modify": [{"gain": [{"kind": "keyword", "keyword": "haste"}]}],
                }},
            },
        ]),
        "morph" | "megamorph" | "disguise" => {
            let counter = json!([{"put_counters": {"what": "this", "counter": "+1/+1"}}]);
            json!([
                {
                    "kind": "alternative_cost",
                    "name": keyword,
                    "cost": {"mana": "{3}"},
                    "face_down": if keyword == "disguise" { "ward" } else { "plain" },
                },
                {
                    "kind": "turn_face_up",
                    "cost": cost,
                    "effects": if keyword == "megamorph" { counter } else { json!([]) },
                },
            ])
        }
        "class level" => {
            let below = i64::from(amount) - 1;
            json!([{
                "kind": "activated",
                "cost": cost,
                "sorcery": true,
                "condition": {"is": {"amount": {"level": "this"}, "at_least": below, "at_most": below}},
                "effects": [{"level": {"to": amount}}],
            }])
        }
        "replicate" => json!([
            {"kind": "additional_cost", "name": "replicate", "cost": cost, "optional": true, "repeat": true},
            {
                "kind": "triggered",
                "when": {"cast_this": {}},
                "effects": [{"copy_spell": {"what": "event_object", "count": {"paid": "replicate"}}}],
            },
        ]),
        "improvise" => json!([{
            "kind": "static",
            "zone": "stack",
            "effect": {"paid_by": {"give": "tap", "filter": {"types": ["artifact"]}}},
        }]),
        "companion" => json!([{
            "kind": "activated",
            "zone": "sideboard",
            "special": true,
            "sorcery": true,
            "condition": {"permitted": COMPANION},
            "cost": {"mana": "{3}"},
            "effects": [{"return": {"what": "this", "to": "hand"}}],
        }]),
        "daybound" => json!([{
            "kind": "static",
            "condition": "night",
            "effect": {"replacement": {
                "event": {"move": {"what": "this", "to": "battlefield"}},
                "with": "transformed",
            }},
        }]),
        "convoke" => json!([{
            "kind": "static",
            "zone": "stack",
            "effect": {"paid_by": {"give": "tap", "filter": {"types": ["creature"]}, "colours": true}},
        }]),
        "delve" => json!([{
            "kind": "static",
            "zone": "stack",
            "effect": {"paid_by": {"give": "exile", "filter": {"zone": "graveyard"}}},
        }]),
        "sunburst" => {
            let enters = |kind: &str, counter: &str| {
                let filter = json!({kind: ["creature"]});
                json!({
                    "kind": "static",
                    "condition": {"matches": {"what": "this", "filter": filter}},
                    "effect": {"replacement": {
                        "event": {"move": {"what": "this", "to": "battlefield"}},
                        "with": {"counters": {"kind": counter, "count": "colours_spent"}},
                    }},
                })
            };
            json!([enters("types", "+1/+1"), enters("not_types", "charge")])
        }
        _ => Value::Null,
    }
}

/// Do the effects if the card the ability is on is still in exile.
fn still_exiled(then: Value) -> Value {
    json!({"if": {
        "condition": {"matches": {"what": "this", "filter": {"zone": "exile"}}},
        "then": then,
    }})
}

/// The name of the leave a revealed companion has to be put into its owner's hand.
pub(crate) const COMPANION: &str = "companion";

/// The keywords that stand for abilities.
const STANDING: [&str; 49] = [
    "ward",
    "equip",
    "fortify",
    "cycling",
    "flashback",
    "kicker",
    "prowess",
    "undying",
    "persist",
    "exalted",
    "annihilator",
    "afterlife",
    "bushido",
    "battle cry",
    "afflict",
    "evolve",
    "poisonous",
    "split second",
    "buyback",
    "evoke",
    "entwine",
    "affinity",
    "fading",
    "modular",
    "graft",
    "bloodthirst",
    "flanking",
    "rampage",
    "dredge",
    "vanishing",
    "cumulative upkeep",
    "crew",
    "storm",
    "cascade",
    "madness",
    "foretell",
    "plot",
    "suspend",
    "morph",
    "disguise",
    "convoke",
    "delve",
    "sunburst",
    "megamorph",
    "class level",
    "replicate",
    "improvise",
    "companion",
    "daybound",
];

/// A keyword ability and the abilities it stands for.
type Stood = (Arc<Ability>, Vec<Arc<Ability>>);

thread_local! {
    /// What each keyword ability met so far stands for. An entry keeps the keyword ability
    /// it was made for, so its place in memory names it for as long as the entry is kept.
    static STOOD: RefCell<BTreeMap<usize, Stood>> = const { RefCell::new(BTreeMap::new()) };
}

/// The abilities an object's keywords stand for.
pub(crate) fn expand(chars: &Chars, more: &mut Vec<Arc<Ability>>) {
    for ability in chars.abilities.iter() {
        if let Ability::Keyword {
            keyword,
            cost,
            amount,
            filter,
        } = &**ability
            && STANDING.contains(&keyword.as_str())
        {
            STOOD.with(|stood| {
                let mut stood = stood.borrow_mut();
                let place = Arc::as_ptr(ability) as usize;
                if stood.len() > 4096 && !stood.contains_key(&place) {
                    stood.clear();
                }
                let (_, made) = stood.entry(place).or_insert_with(|| {
                    let cost = serde_json::to_value(cost.clone().unwrap_or_default());
                    let filter = serde_json::to_value(filter).unwrap_or_default();
                    let instant = chars.is("instant") || chars.has_keyword("flash");
                    let written = stands_for(
                        keyword,
                        &cost.unwrap_or_default(),
                        amount.unwrap_or(1),
                        &filter,
                        instant,
                    );
                    let read: Vec<Ability> = serde_json::from_value(written).unwrap_or_default();
                    (
                        Arc::clone(ability),
                        read.into_iter().map(Arc::new).collect(),
                    )
                });
                more.extend(made.iter().cloned());
            });
        }
    }
}

/// The qualities an object has protection from, or a kind of land it walks through.
pub(crate) fn qualities<'a>(chars: &'a Chars, word: &'a str) -> impl Iterator<Item = &'a Filter> {
    chars
        .abilities
        .iter()
        .filter_map(move |ability| match &**ability {
            Ability::Keyword {
                keyword,
                filter: Some(filter),
                ..
            } if keyword == word => Some(filter),
            _ => None,
        })
}

/// Whether an object has protection from another.
pub(crate) fn protected(game: &Game, object: ObjectId, from: ObjectId) -> bool {
    let Some(chars) = game.chars(object) else {
        return false;
    };
    let ctx = Ctx::of(object, chars.controller);
    let look = game.look();
    qualities(&chars, "protection").any(|quality| look.matches(&ctx, quality, from))
}

/// The number after a keyword an object has, added up over every instance.
pub(crate) fn amount(chars: &Chars, word: &str) -> u32 {
    let held = chars
        .abilities
        .iter()
        .filter_map(|ability| match &**ability {
            Ability::Keyword {
                keyword, amount, ..
            } if keyword == word => Some(amount.unwrap_or(1)),
            _ => None,
        });
    held.sum()
}

/// What the rules forbid because of what an object is.
pub(crate) fn allows(game: &Game, asks: Asks) -> bool {
    let has =
        |id: ObjectId, word: &str| game.chars(id).is_some_and(|chars| chars.has_keyword(word));
    match asks {
        Asks::Target {
            source,
            controller,
            target,
        } => {
            let theirs = game
                .chars(target)
                .is_some_and(|chars| chars.controller != controller);
            !has(target, "shroud")
                && !(has(target, "hexproof") && theirs)
                && !protected(game, target, source)
        }
        Asks::Destroy(id) => !has(id, "indestructible"),
        Asks::Counter(id) => !has(id, "can't be countered"),
        // Day and night alone transform a permanent with daybound or nightbound (702.145b,
        // 702.145e).
        Asks::Transform(id) => !has(id, "daybound") && !has(id, "nightbound"),
        Asks::Damage { source, to } => !protected(game, to, source),
        Asks::Attach { what, to } => {
            let (Some(chars), Some(host)) = (game.chars(what), game.chars(to)) else {
                return false;
            };
            let ctx = Ctx::of(what, chars.controller);
            let enchants = chars.abilities.iter().find_map(|ability| match &**ability {
                Ability::Enchant { target } => Some(target),
                _ => None,
            });
            let fits = match enchants {
                Some(spec) => {
                    let wanted = spec.objects.as_ref();
                    wanted.is_some_and(|filter| game.look().matches(&ctx, filter, to))
                }
                None if chars.subtypes.contains("equipment") => host.is("creature"),
                None if chars.subtypes.contains("fortification") => host.is("land"),
                None => false,
            };
            fits && !chars.is("creature") && !protected(game, to, what)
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
        kind: kind.to_owned(),
        count,
    };
    match to {
        Target::Player(player) => {
            if by.has_keyword("infect") {
                game.perform(counters(to, "poison", amount), chooser);
            } else {
                game.lose_life(player, amount);
            }
            let toxic = self::amount(&by, "toxic");
            if combat && toxic > 0 {
                game.perform(counters(to, "poison", toxic), chooser);
            }
            let commander = game.object(source).and_then(|object| object.card);
            if let Some(card) =
                commander.filter(|card| combat && game.commanders.contains_key(card))
            {
                *game.players[player]
                    .commander_damage
                    .entry(card)
                    .or_default() += amount;
            }
            game.note(player, What::Damaged(amount));
        }
        Target::Object(id) => {
            let Some(chars) = game.chars(id) else {
                return;
            };
            for (kind, counter) in [("planeswalker", "loyalty"), ("battle", "defense")] {
                if chars.is(kind)
                    && let Some(object) = game.object_mut(id)
                    && let Some(held) = object.counters.get_mut(counter)
                {
                    let removed = amount.min(*held);
                    *held -= removed;
                    game.counters_removed(to, counter, removed);
                }
            }
            if chars.is("creature") {
                if by.has_keyword("wither") || by.has_keyword("infect") {
                    game.perform(counters(to, "-1/-1", amount), chooser);
                } else if let Some(object) = game.object(id) {
                    let marked = object.damage.saturating_add(amount);
                    let deathtouched = object.deathtouched || by.has_keyword("deathtouch");
                    game.set_damage(id, marked, deathtouched);
                }
            }
        }
    }
    if by.has_keyword("lifelink") {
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
            values.types = vec!["creature".to_owned()];
            (values.power, values.toughness) = (Some(2), Some(2));
            values.abilities = abilities;
            Arc::new(values)
        };
        let ward = Ability::Keyword {
            keyword: "ward".to_owned(),
            cost: Some(Cost {
                mana: Some("{2}".to_owned()),
                ..Cost::default()
            }),
            amount: None,
            filter: None,
        };
        [hidden(Vec::new()), hidden(vec![Arc::new(ward)])]
    });
    Arc::clone(&HIDDEN[usize::from(kind == FaceDown::Ward)])
}

/// What the rules bring into the game by name: the emblem that stands for a designation a
/// player can take, or a dungeon.
///
/// The monarch (726) draws a card as their end step begins, and stops being the monarch
/// when a creature deals combat damage to them, its controller becoming the monarch. The
/// player with the initiative (727) ventures into Undercity as they take it and as their
/// upkeep begins, and loses it the same way.
pub(crate) fn designation(name: &str) -> Option<Arc<Behaviour>> {
    static NAMED: LazyLock<BTreeMap<&str, Arc<Behaviour>>> = LazyLock::new(|| {
        let made = |name: &str, types: &[&str], abilities: Value| {
            let mut values = Behaviour::default();
            values.name = name.to_owned();
            values.types = types.iter().map(|kind| (*kind).to_owned()).collect();
            values.abilities = serde_json::from_value(abilities).expect("the abilities read");
            Arc::new(values)
        };
        let taken_by_damage = |name: &str| {
            json!({
                "kind": "triggered",
                "zone": "command",
                "when": {"damage": {"source": {"each": {"types": ["creature"]}}, "to": "you", "combat": true}},
                "effects": [{"designate": {"name": name, "who": {"controller_of": "event_source"}}}],
            })
        };
        let undercity = json!([{"venture": {"dungeons": ["Undercity"]}}]);
        let monarch = json!([
            {
                "kind": "triggered",
                "zone": "command",
                "when": {"begins": {"step": "end", "whose": "you"}},
                "effects": [{"draw": {}}],
            },
            taken_by_damage("monarch"),
        ]);
        let initiative = json!([
            {
                "kind": "triggered",
                "zone": "command",
                "when": {"takes": {"name": "initiative", "who": "you"}},
                "effects": undercity,
            },
            {
                "kind": "triggered",
                "zone": "command",
                "when": {"begins": {"step": "upkeep", "whose": "you"}},
                "effects": undercity,
            },
            taken_by_damage("initiative"),
        ]);
        let room = |room: u32, next: &[u32], targets: Value, effects: Value| {
            json!({
                "kind": "triggered",
                "zone": "command",
                "when": {"room": {"room": room, "next": next}},
                "targets": targets,
                "effects": effects,
            })
        };
        let creature = json!([{"objects": {"types": ["creature"]}}]);
        let token = |values: Value| json!([{"create_tokens": {"token": values}}]);
        let treasure = json!({
            "name": "Treasure",
            "types": ["artifact"],
            "subtypes": ["treasure"],
            "abilities": [{
                "kind": "activated",
                "cost": {"tap": true, "sacrifice": "this"},
                "effects": [{"add_mana": {"mana": "{any}"}}],
            }],
        });
        let skeleton = json!({
            "name": "Skeleton",
            "colours": ["black"],
            "types": ["creature"],
            "subtypes": ["skeleton"],
            "power": 4,
            "toughness": 1,
            "abilities": [{"kind": "keyword", "keyword": "menace"}],
        });
        let hexproof = json!({"continuous": {
            "affects": "it",
            "modify": [{"gain": [{"kind": "keyword", "keyword": "hexproof"}]}],
            "duration": "until_your_next_turn",
        }});
        let undercity_rooms = json!([
            room(
                0,
                &[1, 2],
                json!([]),
                json!([{"search": {"filter": {"supertypes": ["basic"], "types": ["land"]}}}])
            ),
            room(
                1,
                &[3, 4],
                creature.clone(),
                json!([{"put_counters": {"what": {"target": 0}, "counter": "+1/+1", "count": 2}}])
            ),
            room(2, &[4, 5], json!([]), json!([{"scry": {"count": 2}}])),
            room(
                3,
                &[6],
                json!([{"players": true}]),
                json!([{"lose_life": {"who": {"target": 0}, "amount": 5}}])
            ),
            room(
                4,
                &[6, 7],
                creature,
                json!([{"goad": {"what": {"target": 0}}}])
            ),
            room(5, &[7], json!([]), token(treasure)),
            room(6, &[8], json!([]), json!([{"draw": {}}])),
            room(7, &[8], json!([]), token(skeleton)),
            room(
                8,
                &[],
                json!([]),
                json!([{"search": {
                    "filter": {"types": ["creature"]},
                    "to": "battlefield",
                    "top": 10,
                    "counters": {"+1/+1": 3},
                    "then": [hexproof],
                }}])
            ),
        ]);
        BTreeMap::from([
            ("monarch", made("monarch", &[], monarch)),
            ("initiative", made("initiative", &[], initiative)),
            (
                "Undercity",
                made("Undercity", &["dungeon"], undercity_rooms),
            ),
        ])
    });
    NAMED.get(name).cloned()
}

/// What a permanent enters the battlefield with from its printed values alone: a
/// planeswalker's loyalty, a battle's defense, and a Saga's first lore counter.
pub(crate) fn enters(values: &Behaviour, counters: &mut BTreeMap<String, u32>) {
    let mut put = |kind: &str, count: u32| *counters.entry(kind.to_owned()).or_default() += count;
    if let Some(loyalty) = values.loyalty {
        put("loyalty", loyalty);
    }
    if let Some(defense) = values.defense {
        put("defense", defense);
    }
    if values.subtypes.iter().any(|subtype| subtype == "saga") {
        put("lore", 1);
    }
}
