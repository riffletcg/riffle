//! Magic's rules text read into behaviours.
//!
//! Magic's rules text is written in templates: "Draw a card.", "~ deals 3 damage to any
//! target.", "When ~ enters, you gain 3 life." The parser reads a card's text one line at
//! a time, as the abilities are printed, and each line by the templates it knows. A line
//! it cannot read is reported with the card and never guessed at, and a card with any
//! such line gets no behaviour: a behaviour that does part of what a card says would play
//! a different card. What a card says of itself is read by its name, by "this", or by the
//! kind of object it is ("this creature").
//!
//! Reminder text, in parentheses, is left out, since the rules give the keyword its
//! meaning. What comes out is a behaviour document whose source is `parsed` and whose
//! status is `written`; whether it executes and passes scenarios is measured apart. For a
//! release, a card with a line the parser cannot read gets a document whose source is
//! `needs_engine_change`, with the lines it could not read beside it.

#![forbid(unsafe_code)]

use std::sync::Arc;

use riffle_engine::Word;
use riffle_engine::language::{
    self, Ability as Written, Amount, Behaviour, Cost, Document, Effect, Filter, Modification,
    Selector, Source, Status, TargetSpec, Trigger, Who, Zone,
};
use riffle_engine::mana::Symbols;
use serde::{Deserialize, Deserializer, Serialize};

/// The parser's version, which every behaviour it writes names.
pub const VERSION: &str = "0.1.0";

/// A card as a catalog gives it: one face's printed values and its rules text.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Card {
    pub name: String,
    #[serde(default, alias = "cost")]
    pub mana_cost: Option<String>,
    #[serde(default, deserialize_with = "text_or_null")]
    pub type_line: String,
    #[serde(default, alias = "rules_text")]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
}

/// A card as a release holds it: its document, which names the parser's version and the
/// lines the parser could not read, with the two also beside it, where the release step
/// reads them.
#[derive(Debug, Serialize)]
pub struct Released {
    pub parser_version: &'static str,
    /// The lines not read, which make the document's source `needs_engine_change`.
    pub unread: Vec<String>,
    pub document: Document,
}

/// Read a card for a release: its parsed behaviour, or, when a line does not read, a
/// document whose source is `needs_engine_change`, named for the lines.
pub fn released(card: &Card, item_id: &str) -> Released {
    let document =
        parse(card, item_id).unwrap_or_else(|unread| needs_engine_change(card, item_id, unread));
    Released {
        parser_version: VERSION,
        unread: document.unread.clone(),
        document,
    }
}

/// The document for a card the language cannot yet express: its name, no abilities, and
/// the lines not read, so a run that reads it refuses it rather than playing a card that
/// does nothing.
fn needs_engine_change(card: &Card, item_id: &str, unread: Vec<String>) -> Document {
    let mut behaviour = Behaviour::default();
    behaviour.name.clone_from(&card.name);
    let mut document = written(item_id, Source::NeedsEngineChange, behaviour);
    document.unread = unread;
    document
}

/// A document the parser wrote, of the behaviour, from the source given.
fn written(item_id: &str, source: Source, behaviour: Behaviour) -> Document {
    Document {
        language_version: language::VERSION.to_owned(),
        item_id: item_id.to_owned(),
        face: 0,
        source,
        status: Status::Written,
        carried: false,
        tests: Vec::new(),
        parser_version: Some(VERSION.to_owned()),
        unread: Vec::new(),
        behaviour: Arc::new(behaviour),
    }
}

/// Read a card into a behaviour document, or say which lines of its text were not read.
pub fn parse(card: &Card, item_id: &str) -> Result<Document, Vec<String>> {
    const CARD_TYPES: [&str; 9] = [
        "artifact",
        "battle",
        "creature",
        "enchantment",
        "instant",
        "kindred",
        "land",
        "planeswalker",
        "sorcery",
    ];
    if card.name.contains(" // ") || card.type_line.contains("//") {
        return Err(vec!["a card of more than one face".to_owned()]);
    }
    let mut unread = Vec::new();
    let (supertypes, types, subtypes) = type_line(&card.type_line);
    if types.is_empty()
        || types
            .iter()
            .any(|kind| !CARD_TYPES.contains(&kind.as_str()))
    {
        unread.push(format!("the type line {}", card.type_line));
    }
    let mut behaviour = Behaviour::default();
    behaviour.name.clone_from(&card.name);
    behaviour.types = words(&types);
    behaviour.supertypes = words(&supertypes);
    behaviour.subtypes = words(&subtypes);
    if let Some(cost) = card.mana_cost.as_deref().filter(|cost| !cost.is_empty()) {
        match Symbols::new(cost) {
            Ok(read) => behaviour.cost = Some(read),
            Err(_) => unread.push(format!("the mana cost {cost}")),
        }
    }
    behaviour.power = printed("power", card.power.as_deref(), &mut unread);
    behaviour.toughness = printed("toughness", card.toughness.as_deref(), &mut unread);
    behaviour.loyalty = printed("loyalty", card.loyalty.as_deref(), &mut unread);
    let spell = types
        .iter()
        .any(|kind| kind == "instant" || kind == "sorcery");
    let text = without_reminders(card.oracle_text.as_deref().unwrap_or_default());
    let mut abilities = Vec::new();
    let mut spell_ability = Ability::default();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let said = selfless(line, &card.name);
        let read = match keywords(&said) {
            Some(words) => Some(words),
            None if spell => spell_ability.sentences(&said).map(|()| Vec::new()),
            None => ability(&said).map(|one| vec![one]),
        };
        match read {
            Some(read) => abilities.extend(read),
            None => unread.push(line.to_owned()),
        }
    }
    if spell {
        abilities.insert(0, spell_ability.spell());
    }
    if !unread.is_empty() {
        return Err(unread);
    }
    behaviour.abilities = abilities.into_iter().map(Arc::new).collect();
    Ok(written(item_id, Source::Parsed, behaviour))
}

/// A printed number, if the card has one; one that does not read is noted as unread.
fn printed<T: std::str::FromStr>(
    field: &str,
    text: Option<&str>,
    unread: &mut Vec<String>,
) -> Option<T> {
    let text = text?;
    let read = text.parse().ok();
    if read.is_none() {
        unread.push(format!("{field} {text}"));
    }
    read
}

/// Words of the language, from text.
fn words(texts: &[impl AsRef<str>]) -> Vec<Word> {
    texts.iter().map(|text| Word::new(text.as_ref())).collect()
}

/// A parsed document as the release keeps it: the source, the status it has reached, and
/// the scenarios it passes.
pub fn with_status(mut document: Document, status: Status, tests: Vec<String>) -> Document {
    document.source = Source::Parsed;
    document.status = status;
    document.tests = tests;
    document
}

/// The supertypes, card types, and subtypes of a type line, in lower case.
fn type_line(line: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    const SUPERTYPES: [&str; 5] = ["basic", "legendary", "snow", "world", "ongoing"];
    let (before, after) = line.split_once('—').unwrap_or((line, ""));
    let words =
        |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_lowercase).collect() };
    let (supertypes, types) = words(before)
        .into_iter()
        .partition(|word| SUPERTYPES.contains(&word.as_str()));
    (supertypes, types, words(after))
}

/// The text without reminder text, which is in parentheses.
fn without_reminders(text: &str) -> String {
    let mut kept = String::new();
    let mut depth = 0u32;
    for character in text.chars() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => kept.push(character),
            _ => {}
        }
    }
    kept
}

/// Text that may be given as null, read as empty.
fn text_or_null<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Option::<String>::deserialize(deserializer).map(Option::unwrap_or_default)
}

/// A line in lower case with every way the card names itself written `~`: its name, and
/// a legendary card's short name before the comma.
fn selfless(line: &str, name: &str) -> String {
    let short = name.split_once(", ").map(|(short, _)| short);
    let mut said = line.to_owned();
    for own in [Some(name), short].into_iter().flatten() {
        if !own.is_empty() {
            said = said.replace(own, "~");
        }
    }
    let mut said = said.to_lowercase();
    for kind in [
        "this creature",
        "this artifact",
        "this enchantment",
        "this land",
        "this spell",
        "this permanent",
    ] {
        said = said.replace(kind, "~");
    }
    said.trim_end_matches('.').to_owned()
}

/// The words a line of keywords is made of, each with what follows it.
fn keywords(line: &str) -> Option<Vec<Written>> {
    const PLAIN: [&str; 20] = [
        "flying",
        "first strike",
        "double strike",
        "deathtouch",
        "defender",
        "haste",
        "hexproof",
        "indestructible",
        "lifelink",
        "menace",
        "reach",
        "trample",
        "vigilance",
        "flash",
        "shroud",
        "intimidate",
        "fear",
        "prowess",
        "infect",
        "wither",
    ];
    let word = |part: &str| -> Option<Written> {
        if PLAIN.contains(&part) {
            return Some(Written::keyword_of(Word::new(part)));
        }
        let colour = part.strip_prefix("protection from ").and_then(colour)?;
        Some(Written::Keyword {
            keyword: Word::new("protection"),
            cost: None,
            amount: None,
            filter: Some(Filter {
                colours: words(&[colour]),
                ..Filter::default()
            }),
        })
    };
    line.split(", ").map(str::trim).map(word).collect()
}

fn colour(word: &str) -> Option<&'static str> {
    ["white", "blue", "black", "red", "green"]
        .into_iter()
        .find(|colour| *colour == word)
}

fn number(word: &str) -> Option<i32> {
    const WORDS: [&str; 11] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    match word {
        "a" | "an" => Some(1),
        _ => (WORDS.iter().position(|named| *named == word))
            .and_then(|place| i32::try_from(place).ok())
            .or_else(|| word.parse().ok()),
    }
}

/// An ability's targets and effects as they are read, sentence by sentence.
#[derive(Default)]
struct Ability {
    targets: Vec<TargetSpec>,
    effects: Vec<Effect>,
}

impl Ability {
    /// Read the sentences of a line; nothing is kept from a line that is not read whole.
    fn sentences(&mut self, line: &str) -> Option<()> {
        let (targets, effects) = (self.targets.len(), self.effects.len());
        let read = line
            .split(". ")
            .try_for_each(|sentence| self.effect(sentence.trim_end_matches('.')));
        if read.is_none() {
            self.targets.truncate(targets);
            self.effects.truncate(effects);
        }
        read
    }

    /// The instant's or sorcery's ability these make.
    fn spell(self) -> Written {
        Written::Spell {
            targets: self.targets,
            effects: self.effects,
            modes: None,
        }
    }

    /// Who or what a phrase picks out: a target, which takes the next slot, or a selector.
    fn chosen(&mut self, phrase: &str) -> Option<Selector> {
        let fixed = match phrase {
            "~" | "it" => Some(Selector::This),
            "you" => Some(Selector::You),
            "each opponent" => Some(Selector::Opponents),
            "each player" => Some(Selector::Players),
            _ => None,
        };
        if fixed.is_some() {
            return fixed;
        }
        if let Some(objects) = phrase
            .strip_prefix("each ")
            .or_else(|| phrase.strip_prefix("all "))
        {
            return Some(Selector::Each(filter(objects.trim_end_matches('s'))?));
        }
        let wanted = phrase.strip_prefix("target ")?;
        let spec = match wanted {
            "any target" | "creature or player" => TargetSpec {
                players: true,
                ..TargetSpec::objects(of_types(&["creature", "planeswalker", "battle"]))
            },
            "player" => TargetSpec {
                players: true,
                ..TargetSpec::default()
            },
            _ => TargetSpec::objects(filter(wanted)?),
        };
        Some(self.target(spec))
    }

    /// The selector of a target the ability gains, in the next slot.
    fn target(&mut self, spec: TargetSpec) -> Selector {
        self.targets.push(spec);
        Selector::Target(self.targets.len() - 1)
    }

    fn effect(&mut self, sentence: &str) -> Option<()> {
        let sentence = sentence.replace("any target", "target any target");
        let words: Vec<&str> = sentence.split_whitespace().collect();
        let effect = match words.as_slice() {
            ["draw", count, "card" | "cards"] => Effect::Draw {
                who: Selector::You,
                count: amount(count)?,
            },
            ["you", "gain", gained, "life"] => Effect::GainLife {
                who: Selector::You,
                amount: amount(gained)?,
            },
            ["scry", count] => Effect::Scry {
                count: amount(count)?,
                of: Selector::You,
            },
            ["surveil", count] => Effect::Surveil {
                count: amount(count)?,
            },
            ["destroy", rest @ ..] => Effect::destroy(self.chosen(&rest.join(" "))?),
            ["exile", rest @ ..] => Effect::exile(self.chosen(&rest.join(" "))?),
            ["tap", rest @ ..] => Effect::Tap {
                what: self.chosen(&rest.join(" "))?,
            },
            ["untap", rest @ ..] => Effect::Untap {
                what: self.chosen(&rest.join(" "))?,
            },
            ["counter", "target", "spell"] => {
                let spell = TargetSpec::objects(filter("spell")?);
                Effect::counter(self.target(spell))
            }
            ["create", count, power_toughness, rest @ ..] => tokens(count, power_toughness, rest)?,
            _ => self.phrased(&sentence)?,
        };
        self.effects.push(effect);
        Some(())
    }

    /// The effects whose subject or object is a phrase of several words.
    fn phrased(&mut self, sentence: &str) -> Option<Effect> {
        if let Some((who, rest)) = sentence.split_once(" deals ") {
            let (dealt, to) = rest.split_once(" damage to ")?;
            if who != "~" {
                return None;
            }
            return Some(Effect::damage(amount(dealt)?, self.chosen(to)?));
        }
        if let Some((who, rest)) = sentence
            .split_once(" loses ")
            .or_else(|| sentence.split_once(" lose "))
        {
            let lost = amount(rest.strip_suffix(" life")?)?;
            return Some(Effect::LoseLife {
                who: self.chosen(who)?,
                amount: lost,
            });
        }
        if let Some(what) = sentence
            .strip_prefix("return ")
            .and_then(|rest| rest.strip_suffix(" to its owner's hand"))
        {
            return Some(Effect::return_to(self.chosen(what)?, Zone::HAND));
        }
        if let Some((what, change)) = sentence.split_once(" gets ") {
            let change = change.strip_suffix(" until end of turn")?;
            let (power, toughness) = change.split_once('/')?;
            let signed = |text: &str| {
                let number = text.strip_prefix('+').unwrap_or(text).parse::<i32>().ok();
                number.map(Amount::Fixed)
            };
            let modify = vec![Modification::AddPowerToughness(
                signed(power)?,
                signed(toughness)?,
            )];
            return Some(Effect::continuous(self.chosen(what)?, modify));
        }
        let put = sentence.strip_prefix("put ")?;
        let (counters, on) = put.split_once(" on ")?;
        let (count, kind) = counters.split_once(' ')?;
        let kind = kind
            .strip_suffix(" counters")
            .or_else(|| kind.strip_suffix(" counter"))?;
        Some(Effect::put_counters(self.chosen(on)?, kind, amount(count)?))
    }
}

/// A number of the text as an amount.
fn amount(word: &str) -> Option<Amount> {
    number(word).map(Amount::Fixed)
}

/// "Create two 1/1 white Soldier creature tokens."
fn tokens(count: &str, power_toughness: &str, rest: &[&str]) -> Option<Effect> {
    let (power, toughness) = power_toughness.split_once('/')?;
    let [colours @ .., subtype, "creature", "token" | "tokens"] = rest else {
        return None;
    };
    let colours: Option<Vec<&str>> = colours
        .iter()
        .filter(|word| **word != "and")
        .map(|word| colour(word))
        .collect();
    let mut name: Vec<char> = subtype.chars().collect();
    name[0] = name[0].to_ascii_uppercase();
    let mut token = Behaviour::default();
    token.name = name.into_iter().collect();
    token.colours = Some(words(&colours?));
    token.types = words(&["creature"]);
    token.subtypes = words(&[subtype]);
    token.power = Some(power.parse().ok()?);
    token.toughness = Some(toughness.parse().ok()?);
    Some(Effect::create_tokens(amount(count)?, token))
}

/// The objects of the types named.
fn of_types(types: &[&str]) -> Filter {
    Filter {
        types: words(types),
        ..Filter::default()
    }
}

/// The objects a phrase such as "creature", "artifact or enchantment", or "nonland
/// permanent" names.
fn filter(phrase: &str) -> Option<Filter> {
    const TYPES: [&str; 8] = [
        "artifact",
        "battle",
        "creature",
        "enchantment",
        "land",
        "planeswalker",
        "instant",
        "sorcery",
    ];
    match phrase {
        "permanent" => return Some(Filter::default()),
        "nonland permanent" => {
            return Some(Filter {
                not_types: words(&["land"]),
                ..Filter::default()
            });
        }
        "spell" => {
            let spells: Vec<&str> = TYPES.into_iter().filter(|kind| *kind != "land").collect();
            return Some(Filter {
                zone: Some(Zone::STACK),
                ..of_types(&spells)
            });
        }
        _ => {}
    }
    let listed = phrase.replace(", or ", ", ");
    let named: Option<Vec<&str>> = (listed.split(" or ").flat_map(|part| part.split(", ")))
        .map(|kind| TYPES.iter().copied().find(|known| *known == kind))
        .collect();
    Some(of_types(&named?))
}

/// One line of a permanent's text: a triggered ability, or an activated one.
fn ability(line: &str) -> Option<Written> {
    let enters = || Trigger::Moves {
        what: Selector::This,
        from: None,
        to: Some(Zone::BATTLEFIELD),
    };
    // Each opening of a triggered ability, with what it triggers on.
    type Opening = (&'static str, fn() -> Trigger);
    let triggers: [Opening; 6] = [
        ("when ~ enters the battlefield, ", enters),
        ("when ~ enters, ", enters),
        ("whenever ~ attacks, ", || Trigger::Attacks {
            what: Selector::This,
        }),
        ("when ~ dies, ", || Trigger::Moves {
            what: Selector::This,
            from: Some(Zone::BATTLEFIELD),
            to: Some(Zone::GRAVEYARD),
        }),
        ("at the beginning of your upkeep, ", || Trigger::Begins {
            step: "upkeep".to_owned(),
            whose: Some(Who::You),
        }),
        ("whenever you cast an instant or sorcery spell, ", || {
            Trigger::Casts {
                who: Some(Who::You),
                what: of_types(&["instant", "sorcery"]),
            }
        }),
    ];
    for (opening, when) in triggers {
        if let Some(rest) = line.strip_prefix(opening) {
            let mut read = Ability::default();
            read.sentences(rest)?;
            let written = Written::triggered(when(), read.effects);
            return Some(read.targets.into_iter().fold(written, Written::targeting));
        }
    }
    let (paid, rest) = line.split_once(": ")?;
    let mut cost = Cost::default();
    for part in paid.split(", ") {
        match part {
            "{t}" => cost.tap = true,
            _ if part.starts_with('{') => cost.mana = Some(symbols(part)?),
            _ => return None,
        }
    }
    let mut read = Ability::default();
    if let Some(mana) = rest
        .strip_prefix("add ")
        .filter(|mana| mana.starts_with('{'))
    {
        read.effects.push(Effect::add_mana(symbols(mana)?));
    } else {
        read.sentences(rest)?;
    }
    let written = Written::activated(cost, read.effects);
    Some(read.targets.into_iter().fold(written, Written::targeting))
}

/// Mana symbols in upper case, if the engine reads them.
fn symbols<T: riffle_engine::mana::FromSymbols>(text: &str) -> Option<Symbols<T>> {
    Symbols::new(text.to_uppercase()).ok()
}
