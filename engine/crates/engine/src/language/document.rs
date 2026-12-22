//! A behaviour document: the behaviour, where it came from, and how far it is trusted.

use std::sync::{Arc, OnceLock};

use super::{Ability, StaticEffect, Zone};
use crate::derive::Chars;
use crate::mana::{ManaCost, Symbols};
use crate::word::Word;

/// The version of the language these types define.
pub const VERSION: &str = "0.5.0";

grammar! {

/// One item's behaviour as a release holds it: the behaviour, and how far it is trusted.
#[serde(deny_unknown_fields)]
pub struct Document {
    pub language_version: String,
    pub item_id: String,
    #[serde(default)]
    pub face: u8,
    pub source: Source,
    pub status: Status,
    /// The last tested behaviour, carried over a rewording that cannot yet be read.
    #[serde(default)]
    pub carried: bool,
    /// The scenarios this behaviour passes.
    #[serde(default)]
    pub tests: Vec<String>,
    /// The version of the parser that wrote the document; none for one written by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parser_version: Option<String>,
    /// The lines of the item's text the parser could not read, which make the source
    /// `needs_engine_change`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<String>,
    pub behaviour: Arc<Behaviour>,
}

/// Where a behaviour came from.
#[derive(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Parsed,
    #[serde(rename = "hand-written")]
    HandWritten,
    /// The language cannot yet express the item.
    NeedsEngineChange,
}

/// How far a behaviour is trusted, lowest first.
#[derive(Copy, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// It exists: a parser produced it or a person wrote it.
    #[serde(alias = "parsed")]
    Written,
    /// The interpreter accepts it.
    Executes,
    /// It passes a scenario.
    Tested,
}

/// The values an object is printed with, and its abilities.
#[derive(Default)]
#[serde(deny_unknown_fields)]
pub struct Behaviour {
    pub name: String,
    /// Flesh and Blood's traits, printed under the name: identities that add no rules of
    /// their own (2.13.3), which an effect may name a group of cards by (2.13.4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<Word>,
    /// The mana cost, in the core's notation: symbols in braces, such as `{1}{G}`,
    /// `{X}{R}`, `{W/U}`, `{2/W}`, `{G/P}`, `{W/U/P}`, and `{S}`, or the short form without
    /// them, `1G`, with letters in either case. An item with none has no cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(regex(pattern = r"^\s*(?:(?:\{\s*(?:[0-9]+|[WUBRGCXSwubrgcxs]|(?:(?:[0-9]+|[Pp])\s*/\s*)*[WUBRGCwubrgc](?:\s*/\s*(?:[0-9]+|[WUBRGCwubrgc]|[Pp]))+|(?:(?:[0-9]+|[Pp])\s*/\s*)+[WUBRGCwubrgc](?:\s*/\s*(?:[0-9]+|[WUBRGCwubrgc]|[Pp]))*)\s*\}|[0-9]+|[WUBRGCXSwubrgcxs])\s*)*$")))]
    pub cost: Option<Symbols<ManaCost>>,
    /// The colours, where the cost does not give them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colours: Option<Vec<Word>>,
    /// Flesh and Blood's metatypes, printed before the supertypes (2.6.3): each the
    /// moniker of the only hero whose card-pool may hold the card (2.6.6). No effect gives
    /// or takes one away (2.6.5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metatypes: Vec<Word>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supertypes: Vec<Word>,
    pub types: Vec<Word>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<Word>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<i32>,
    /// The loyalty counters a planeswalker enters with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<u32>,
    /// The defense counters a battle enters with in Magic; in Flesh and Blood, what the
    /// card adds to the defense of a chain link it defends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defense: Option<u32>,
    /// The generic mana a card in hand makes when it is given up to pay a cost: Flesh and
    /// Blood's pitch, its resource points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<u32>,
    /// The life a player starts the game with when this card is their hero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<u32>,
    /// The number of cards a player whose hero this is draws up to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intellect: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<Arc<Ability>>,
    /// The other face of a double-faced card, which the permanent has once transformed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Arc<Behaviour>>,
    /// What the other face is to the card: a face it transforms into unless said.
    #[serde(default, skip_serializing_if = "BackKind::transforms")]
    pub back_kind: BackKind,
    #[serde(skip)]
    pub(crate) worked: Worked,
}

/// What a card's other face is to it.
#[derive(Copy, Default, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BackKind {
    /// The face a double-faced permanent transforms into.
    #[default]
    Transforms,
    /// A face a modal double-faced card may be cast or played as instead of its front.
    Modal,
    /// The half a flip card's permanent shows once it is flipped. It repeats the card's
    /// mana cost, which the flipped permanent keeps.
    Flips,
    /// An Adventurer card's Adventure: an instant or sorcery it may be cast as from a hand.
    Adventure,
    /// A split card's second half. Either half may be cast from a hand; everywhere but on
    /// the stack the card has both halves' characteristics together, but for its name,
    /// which is its first half's.
    Split,
    /// The half of a melded permanent's face this card holds: the whole face is written on
    /// the card of the pair whose ability melds them, and the permanent shows it once they
    /// are melded (713).
    Melds,
}

}

impl BackKind {
    fn transforms(&self) -> bool {
        *self == BackKind::Transforms
    }
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Written => "written",
            Status::Executes => "executes",
            Status::Tested => "tested",
        }
    }
}

/// What a behaviour's values come to as characteristics, and whether a card with them may
/// trigger from outside the battlefield, worked out on first use. Equal behaviours come to
/// the same, so it takes no part in comparing or printing them: a behaviour shared by games
/// on several threads is worked out whenever one of them first asks.
#[derive(Clone, Default)]
pub(crate) struct Worked {
    chars: OnceLock<Chars>,
    elsewhere: OnceLock<bool>,
    zones: OnceLock<Vec<Zone>>,
}

impl PartialEq for Worked {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Worked {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Worked")
    }
}

impl Behaviour {
    /// The characteristics these values give, before any effect and under no one's
    /// control.
    pub(crate) fn chars(&self) -> &Chars {
        self.worked
            .chars
            .get_or_init(|| crate::derive::printed(self))
    }

    /// Whether a card with these values has, on either face and with what its keywords
    /// stand for, a triggered ability that works from a zone other than the battlefield, or
    /// a replacement effect that works from a graveyard, as dredge's does.
    pub(crate) fn works_elsewhere(&self, keywords: fn(&Chars, &mut Vec<Arc<Ability>>)) -> bool {
        *self.worked.elsewhere.get_or_init(|| {
            let faces = std::iter::once(self).chain(self.back.as_deref());
            faces.into_iter().any(|face| {
                let chars = face.chars();
                let mut abilities = chars.abilities.to_vec();
                keywords(chars, &mut abilities);
                abilities.iter().any(|ability| match &**ability {
                    Ability::Triggered {
                        zone: Some(zone), ..
                    } => *zone != Zone::BATTLEFIELD,
                    Ability::Static {
                        zone: Zone::GRAVEYARD,
                        effect: StaticEffect::Replacement(_),
                        ..
                    } => true,
                    _ => false,
                })
            })
        })
    }

    /// The zones the behaviour names, on either face, each once: what a game's own rules
    /// check that it has.
    pub fn zones(&self) -> &[Zone] {
        self.worked.zones.get_or_init(|| {
            super::noted(|| {
                // Writing a behaviour cannot fail: every part of it is JSON.
                drop(serde_json::to_writer(std::io::sink(), self));
            })
        })
    }

    /// The characteristics these values give, before any effect, under a player's control.
    pub(crate) fn held_by(&self, controller: crate::state::PlayerId) -> Chars {
        Chars {
            controller,
            ..self.chars().clone()
        }
    }

    /// A copy that shares nothing with this one. Threads that play with one copy all
    /// count their references to it in the same place and wait on one another to do so;
    /// a thread with a copy of its own waits on no one.
    pub fn unshared(&self) -> Self {
        let written = serde_json::to_value(self).expect("a behaviour is JSON");
        serde_json::from_value(written).expect("a behaviour reads back")
    }
}

/// Whether a document written in a version of the language reads in this one: the same
/// major version at the same or a lower minor version, and at the same minor version the
/// same or a lower patch. Every change within a major version adds a type, a variant, or an
/// optional field, so what an older minor version wrote still means the same.
///
/// The owner has yet to settle whether a reader should ask for the exact version instead;
/// this is the one place that rule is kept.
pub fn accepts(version: &str) -> bool {
    let parts = |written: &str| -> Option<(u32, u32, u32)> {
        let mut numbers = written.split('.').map(|part| part.parse().ok());
        let read = (numbers.next()??, numbers.next()??, numbers.next()??);
        numbers.next().is_none().then_some(read)
    };
    match (parts(version), parts(VERSION)) {
        (Some((major, minor, patch)), Some((ours, our_minor, our_patch))) => {
            major == ours && (minor, patch) <= (our_minor, our_patch)
        }
        _ => false,
    }
}

/// Read a behaviour document from its JSON, in a version of the language this one
/// [`accepts`]. Its mana symbols are read as it is, so a document the interpreter cannot
/// pay or add the mana of is refused here.
pub fn read(json: &str) -> Result<Document, String> {
    let document: Document = serde_json::from_str(json).map_err(|error| {
        // A document that does not read is named by its item, where that much reads.
        let named = serde_json::from_str::<serde_json::Value>(json).ok();
        match named.as_ref().and_then(|value| value["item_id"].as_str()) {
            Some(item) => format!("{item}: {error}"),
            None => error.to_string(),
        }
    })?;
    if !accepts(&document.language_version) {
        let version = &document.language_version;
        return Err(format!(
            "{} is written in language {version}, which {VERSION} does not read",
            document.item_id
        ));
    }
    Ok(document)
}

/// The behaviour document's JSON Schema, as `engine/contracts/behaviours/behaviour.schema.json`
/// holds it: written from these types, for the one version of the language they define, which
/// is the version a document is written in.
#[cfg(feature = "schema")]
pub fn schema() -> serde_json::Value {
    let id = "https://riffle.gg/contracts/engine/behaviours/behaviour.schema.json";
    let mut schema = crate::schema::contract::<Document>(id, "Behaviour document");
    schema["properties"]["language_version"] = serde_json::json!({"const": VERSION});
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_same_major_version_up_to_this_one() {
        assert!(accepts(VERSION));
        assert!(accepts("0.1.0"));
        assert!(accepts("0.4.9"));
        assert!(!accepts("0.5.1"));
        assert!(!accepts("0.6.0"));
        assert!(!accepts("1.0.0"));
        assert!(!accepts("0.4"));
        assert!(!accepts("0.5.0.0"));
        assert!(!accepts("zero"));
    }

    #[test]
    fn a_document_in_a_later_version_is_refused_by_name() {
        let document = |version: &str| {
            format!(
                r#"{{"language_version": "{version}", "item_id": "test-card", "source": "hand-written",
                    "status": "written", "behaviour": {{"name": "Test Card", "types": ["instant"]}}}}"#
            )
        };
        read(&document("0.1.0")).expect("an earlier minor version reads");
        let refused = read(&document("0.6.0")).expect_err("a later version is refused");
        assert!(
            refused.starts_with("test-card is written in language 0.6.0"),
            "{refused}"
        );
    }
}
