//! Zones: where a card or another object is, named as a behaviour names it.
//!
//! The engine has eight zones of its own, the ones its interpreter moves objects through:
//! each player's library, hand, graveyard, and sideboard, and the battlefield, the stack,
//! exile, and the command zone, which the players share. A game declares any other zone
//! it has in its rules, such as Flesh and Blood's pitch and arsenal, and each player has
//! one of each such zone. A behaviour names a zone by its name, so the language has no
//! list of zones: a game's own rules say which zones it has, and refuse a behaviour that
//! names another.
//!
//! A zone's name is kept once for the whole program, the first time it is read, as a
//! [`Word`](crate::Word) is, and a zone is its place among the names kept, so comparing
//! two zones compares two numbers. The engine's own zones have the first places, and can
//! be named in a `match`.

use std::cell::RefCell;
use std::fmt;
use std::sync::{PoisonError, RwLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A zone: where a card or another object is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Zone(u8);

/// The names of the engine's own zones, in the order of their places.
const OWN: [&str; 8] = [
    "library",
    "hand",
    "battlefield",
    "graveyard",
    "stack",
    "exile",
    "command",
    "sideboard",
];

/// The names of the zones games declare, each kept once, in the order first read; each
/// one's place is after the engine's own.
static DECLARED: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

thread_local! {
    /// The zones written so far, while the zones something names are being found.
    static NOTED: RefCell<Option<Vec<Zone>>> = const { RefCell::new(None) };
}

impl Zone {
    pub const LIBRARY: Zone = Zone(0);
    pub const HAND: Zone = Zone(1);
    pub const BATTLEFIELD: Zone = Zone(2);
    pub const GRAVEYARD: Zone = Zone(3);
    pub const STACK: Zone = Zone(4);
    pub const EXILE: Zone = Zone(5);
    pub const COMMAND: Zone = Zone(6);
    /// The cards a player has outside the game, such as a sideboard (400.11). It is no zone
    /// of the game's, and only a rule or an effect that brings a card in reaches it.
    pub const SIDEBOARD: Zone = Zone(7);
    /// The engine's own zones, in the order they are checked.
    pub const OWN: [Zone; 8] = [
        Zone::LIBRARY,
        Zone::HAND,
        Zone::BATTLEFIELD,
        Zone::GRAVEYARD,
        Zone::STACK,
        Zone::EXILE,
        Zone::COMMAND,
        Zone::SIDEBOARD,
    ];

    /// The zone with this name, kept the first time it is asked for. A name is lowercase
    /// letters, digits, and underscores, beginning with a letter, and a program keeps at
    /// most 256 names of zones.
    pub fn new(name: &str) -> Result<Zone, String> {
        let own = OWN.iter().position(|own| *own == name);
        if let Some(place) = own.and_then(|place| u8::try_from(place).ok()) {
            return Ok(Zone(place));
        }
        let mut letters = name.bytes();
        let written = letters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            && letters.all(|letter| {
                letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == b'_'
            });
        if !written {
            return Err(format!(
                "{name:?} is not the name of a zone: a zone is named in lowercase letters, digits, \
                 and underscores, beginning with a letter"
            ));
        }
        let found = |declared: &[&str]| declared.iter().position(|held| *held == name);
        let place = {
            let declared = DECLARED.read().unwrap_or_else(PoisonError::into_inner);
            found(&declared)
        };
        let place = match place {
            Some(place) => place,
            None => {
                let mut declared = DECLARED.write().unwrap_or_else(PoisonError::into_inner);
                found(&declared).unwrap_or_else(|| {
                    declared.push(Box::leak(name.into()));
                    declared.len() - 1
                })
            }
        };
        u8::try_from(OWN.len() + place)
            .map(Zone)
            .map_err(|_| format!("{name} is one zone more than the 256 a program keeps"))
    }

    /// The zone's name, as a behaviour names it.
    pub fn name(self) -> &'static str {
        let place = usize::from(self.0);
        OWN.get(place).copied().unwrap_or_else(|| {
            let declared = DECLARED.read().unwrap_or_else(PoisonError::into_inner);
            declared[place - OWN.len()]
        })
    }

    /// Whether the players share the zone, rather than each having one of it.
    pub fn shared(self) -> bool {
        matches!(
            self,
            Zone::BATTLEFIELD | Zone::STACK | Zone::EXILE | Zone::COMMAND
        )
    }

    /// Whether the zone is one of the engine's own, rather than one a game declares.
    pub fn own(self) -> bool {
        usize::from(self.0) < OWN.len()
    }
}

/// The zone with this name, found the first time this line runs and at no cost after: how
/// code names a zone a game declares. A name that is not a zone's is a fault in that code.
#[macro_export]
macro_rules! zone {
    ($name:expr) => {{
        static ZONE: ::std::sync::LazyLock<$crate::Zone> = ::std::sync::LazyLock::new(|| {
            $crate::Zone::new($name).unwrap_or_else(|error| panic!("{error}"))
        });
        *ZONE
    }};
}

/// The zones named in what `write` writes, each once, in the order first written.
pub(crate) fn noted(write: impl FnOnce()) -> Vec<Zone> {
    NOTED.with(|noted| noted.replace(Some(Vec::new())));
    write();
    NOTED.with(RefCell::take).unwrap_or_default()
}

impl Default for Zone {
    fn default() -> Self {
        Zone::BATTLEFIELD
    }
}

impl fmt::Debug for Zone {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Serialize for Zone {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        NOTED.with(|noted| {
            if let Some(zones) = noted.borrow_mut().as_mut()
                && !zones.contains(self)
            {
                zones.push(*self);
            }
        });
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for Zone {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = <std::borrow::Cow<str>>::deserialize(deserializer)?;
        Zone::new(&name).map_err(serde::de::Error::custom)
    }
}

/// A zone is its name in a schema, as it is in a behaviour.
#[cfg(feature = "schema")]
impl schemars::JsonSchema for Zone {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Zone".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A zone, by its name: one of the engine's own (library, hand, battlefield, \
                graveyard, stack, exile, command, sideboard) or one the item's game declares, such \
                as Flesh and Blood's pitch and arsenal.",
            "type": "string",
            "pattern": "^[a-z][a-z0-9_]*$"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engines_own_zones_are_found_by_name_and_keep_their_places() {
        for zone in Zone::OWN {
            assert_eq!(Zone::new(zone.name()), Ok(zone));
            assert!(zone.own());
        }
        assert_eq!(Zone::new("battlefield"), Ok(Zone::default()));
        assert!(Zone::BATTLEFIELD.shared() && !Zone::HAND.shared());
    }

    #[test]
    fn a_zone_a_game_declares_is_kept_once_after_the_engines_own() {
        let pitch = Zone::new("test_pitch").unwrap();
        assert_eq!(Zone::new("test_pitch"), Ok(pitch));
        assert!(!pitch.own() && !pitch.shared());
        assert_eq!(pitch.name(), "test_pitch");
        assert_eq!(serde_json::to_string(&pitch).unwrap(), r#""test_pitch""#);
        let read: Zone = serde_json::from_str(r#""test_pitch""#).unwrap();
        assert_eq!(read, pitch);
    }

    #[test]
    fn a_name_not_written_as_a_zone_is_refused() {
        for name in ["", "Attic", "the attic", "1st", "_hidden", "attic!"] {
            assert!(Zone::new(name).is_err(), "{name:?}");
        }
        assert!(serde_json::from_str::<Zone>(r#""Exile""#).is_err());
    }

    #[test]
    fn the_zones_written_are_noted_each_once() {
        let zones = [Zone::HAND, Zone::EXILE, Zone::HAND];
        let noted = noted(|| drop(serde_json::to_string(&zones)));
        assert_eq!(noted, [Zone::HAND, Zone::EXILE]);
        // Nothing is noted when nothing asks.
        assert_eq!(serde_json::to_string(&Zone::HAND).unwrap(), r#""hand""#);
    }
}
