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
//! status is `written`; whether it executes and passes scenarios is measured apart.

#![forbid(unsafe_code)]

use riffle_engine::language::{self, Document, Source, Status};
use serde::Deserialize;
use serde_json::{Value, json};

/// The parser's version, which every behaviour it writes names.
pub const VERSION: &str = "0.1.0";

/// A card as a catalog gives it: one face's printed values and its rules text.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Card {
    pub name: String,
    #[serde(default, alias = "cost")]
    pub mana_cost: Option<String>,
    #[serde(default)]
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
    let mut behaviour = json!({
        "name": card.name,
        "types": types,
    });
    let cost = card.mana_cost.as_deref().filter(|cost| !cost.is_empty());
    if let Some(cost) = cost {
        behaviour["cost"] = json!(cost);
    }
    if !supertypes.is_empty() {
        behaviour["supertypes"] = json!(supertypes);
    }
    if !subtypes.is_empty() {
        behaviour["subtypes"] = json!(subtypes);
    }
    for (field, value) in [
        ("power", &card.power),
        ("toughness", &card.toughness),
        ("loyalty", &card.loyalty),
    ] {
        match value.as_deref().map(str::parse::<i32>) {
            Some(Ok(number)) => behaviour[field] = json!(number),
            Some(Err(_)) => {
                unread.push(format!("{field} {}", value.as_deref().unwrap_or_default()))
            }
            None => {}
        }
    }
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
        abilities.insert(0, spell_ability.written("spell"));
    }
    if !unread.is_empty() {
        return Err(unread);
    }
    behaviour["abilities"] = json!(abilities);
    let document = json!({
        "language_version": language::VERSION,
        "item_id": item_id,
        "source": "parsed",
        "status": "written",
        "behaviour": behaviour,
    });
    language::read(&document.to_string()).map_err(|problem| vec![problem])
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

/// A line in lower case with every way the card names itself written `~`.
fn selfless(line: &str, name: &str) -> String {
    let mut said = line.replace(name, "~");
    if let Some((short, _)) = name.split_once(", ") {
        said = said.replace(short, "~");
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
fn keywords(line: &str) -> Option<Vec<Value>> {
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
    let word = |part: &str| -> Option<Value> {
        if PLAIN.contains(&part) {
            return Some(json!({"kind": "keyword", "keyword": part}));
        }
        let colour = part.strip_prefix("protection from ").and_then(colour)?;
        Some(json!({"kind": "keyword", "keyword": "protection", "filter": {"colours": [colour]}}))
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
            .map(|place| place as i32)
            .or_else(|| word.parse().ok()),
    }
}

/// An ability's targets and effects as they are read, sentence by sentence.
#[derive(Default)]
struct Ability {
    targets: Vec<Value>,
    effects: Vec<Value>,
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

    fn written(self, kind: &str) -> Value {
        let mut ability = json!({"kind": kind, "effects": self.effects});
        if !self.targets.is_empty() {
            ability["targets"] = json!(self.targets);
        }
        ability
    }

    /// Who or what a phrase picks out: a target, which takes the next slot, or a selector.
    fn chosen(&mut self, phrase: &str) -> Option<Value> {
        let fixed = match phrase {
            "~" | "it" => Some(json!("this")),
            "you" => Some(json!("you")),
            "each opponent" => Some(json!("opponents")),
            "each player" => Some(json!("players")),
            _ => None,
        };
        if fixed.is_some() {
            return fixed;
        }
        if let Some(objects) = phrase
            .strip_prefix("each ")
            .or_else(|| phrase.strip_prefix("all "))
        {
            return Some(json!({"each": filter(objects.trim_end_matches('s'))?}));
        }
        let wanted = phrase.strip_prefix("target ")?;
        let spec = match wanted {
            "any target" | "creature or player" => {
                json!({"players": true, "objects": {"types": ["creature", "planeswalker", "battle"]}})
            }
            "player" => json!({"players": true}),
            _ => json!({"objects": filter(wanted)?}),
        };
        self.targets.push(spec);
        Some(json!({"target": self.targets.len() - 1}))
    }

    fn effect(&mut self, sentence: &str) -> Option<()> {
        let sentence = sentence.replace("any target", "target any target");
        let words: Vec<&str> = sentence.split_whitespace().collect();
        let effect = match words.as_slice() {
            ["draw", count, "card" | "cards"] => json!({"draw": {"count": number(count)?}}),
            ["you", "gain", amount, "life"] => json!({"gain_life": {"amount": number(amount)?}}),
            ["scry", count] => json!({"scry": {"count": number(count)?}}),
            ["surveil", count] => json!({"surveil": {"count": number(count)?}}),
            ["destroy", rest @ ..] => json!({"destroy": {"what": self.chosen(&rest.join(" "))?}}),
            ["exile", rest @ ..] => json!({"exile": {"what": self.chosen(&rest.join(" "))?}}),
            ["tap", rest @ ..] => json!({"tap": {"what": self.chosen(&rest.join(" "))?}}),
            ["untap", rest @ ..] => json!({"untap": {"what": self.chosen(&rest.join(" "))?}}),
            ["counter", "target", "spell"] => {
                let spell = filter("spell")?;
                self.targets.push(json!({"objects": spell}));
                json!({"counter": {"what": {"target": self.targets.len() - 1}}})
            }
            ["create", count, power_toughness, rest @ ..] => {
                self.tokens(count, power_toughness, rest)?
            }
            _ => self.phrased(&sentence)?,
        };
        self.effects.push(effect);
        Some(())
    }

    /// The effects whose subject or object is a phrase of several words.
    fn phrased(&mut self, sentence: &str) -> Option<Value> {
        if let Some((who, rest)) = sentence.split_once(" deals ") {
            let (amount, to) = rest.split_once(" damage to ")?;
            if who != "~" {
                return None;
            }
            return Some(json!({"damage": {"amount": number(amount)?, "to": self.chosen(to)?}}));
        }
        if let Some((who, rest)) = sentence
            .split_once(" loses ")
            .or_else(|| sentence.split_once(" lose "))
        {
            let amount = number(rest.strip_suffix(" life")?)?;
            return Some(json!({"lose_life": {"who": self.chosen(who)?, "amount": amount}}));
        }
        if let Some(what) = sentence
            .strip_prefix("return ")
            .and_then(|rest| rest.strip_suffix(" to its owner's hand"))
        {
            return Some(json!({"return": {"what": self.chosen(what)?, "to": "hand"}}));
        }
        if let Some((what, change)) = sentence.split_once(" gets ") {
            let change = change.strip_suffix(" until end of turn")?;
            let (power, toughness) = change.split_once('/')?;
            let signed = |text: &str| text.strip_prefix('+').unwrap_or(text).parse::<i32>().ok();
            let modify = json!([{"add_power_toughness": [signed(power)?, signed(toughness)?]}]);
            return Some(json!({"continuous": {"affects": self.chosen(what)?, "modify": modify}}));
        }
        let put = sentence.strip_prefix("put ")?;
        let (counters, on) = put.split_once(" on ")?;
        let (count, kind) = counters.split_once(' ')?;
        let kind = kind
            .strip_suffix(" counters")
            .or_else(|| kind.strip_suffix(" counter"))?;
        Some(
            json!({"put_counters": {"what": self.chosen(on)?, "counter": kind, "count": number(count)?}}),
        )
    }

    /// "Create two 1/1 white Soldier creature tokens."
    fn tokens(&self, count: &str, power_toughness: &str, rest: &[&str]) -> Option<Value> {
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
        Some(json!({"create_tokens": {"count": number(count)?, "token": {
            "name": name.into_iter().collect::<String>(),
            "colours": colours?,
            "types": ["creature"],
            "subtypes": [subtype],
            "power": power.parse::<i32>().ok()?,
            "toughness": toughness.parse::<i32>().ok()?,
        }}}))
    }
}

/// The objects a phrase such as "creature", "artifact or enchantment", or "nonland
/// permanent" names.
fn filter(phrase: &str) -> Option<Value> {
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
        "permanent" => return Some(json!({})),
        "nonland permanent" => return Some(json!({"not_types": ["land"]})),
        "spell" => {
            return Some(
                json!({"zone": "stack", "types": TYPES.iter().filter(|kind| **kind != "land").collect::<Vec<_>>()}),
            );
        }
        _ => {}
    }
    let named: Option<Vec<&str>> = (phrase.split(" or ").flat_map(|part| part.split(", ")))
        .map(|kind| TYPES.iter().copied().find(|known| *known == kind))
        .collect();
    Some(json!({"types": named?}))
}

/// One line of a permanent's text: a triggered ability, or an activated one.
fn ability(line: &str) -> Option<Value> {
    const TRIGGERS: [(&str, &str); 6] = [
        (
            "when ~ enters the battlefield, ",
            r#"{"moves": {"what": "this", "to": "battlefield"}}"#,
        ),
        (
            "when ~ enters, ",
            r#"{"moves": {"what": "this", "to": "battlefield"}}"#,
        ),
        ("whenever ~ attacks, ", r#"{"attacks": {"what": "this"}}"#),
        (
            "when ~ dies, ",
            r#"{"moves": {"what": "this", "from": "battlefield", "to": "graveyard"}}"#,
        ),
        (
            "at the beginning of your upkeep, ",
            r#"{"begins": {"step": "upkeep", "whose": "you"}}"#,
        ),
        (
            "whenever you cast an instant or sorcery spell, ",
            r#"{"casts": {"who": "you", "what": {"types": ["instant", "sorcery"]}}}"#,
        ),
    ];
    for (opening, when) in TRIGGERS {
        if let Some(rest) = line.strip_prefix(opening) {
            let mut read = Ability::default();
            read.sentences(rest)?;
            let mut written = read.written("triggered");
            written["when"] = serde_json::from_str(when).ok()?;
            return Some(written);
        }
    }
    let (cost, rest) = line.split_once(": ")?;
    let mut paid = json!({});
    for part in cost.split(", ") {
        match part {
            "{t}" => paid["tap"] = json!(true),
            _ if part.starts_with('{') && part.ends_with('}') => {
                paid["mana"] = json!(part.to_uppercase())
            }
            _ => return None,
        }
    }
    let mut read = Ability::default();
    if let Some(mana) = rest
        .strip_prefix("add ")
        .filter(|mana| mana.starts_with('{'))
    {
        read.effects
            .push(json!({"add_mana": {"mana": mana.to_uppercase()}}));
    } else {
        read.sentences(rest)?;
    }
    let mut written = read.written("activated");
    written["cost"] = paid;
    Some(written)
}
