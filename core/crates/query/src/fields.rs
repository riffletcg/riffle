//! The fields a search expression can name: the shared ones, and each game's own.

use std::sync::LazyLock;

/// The games the core knows, by code.
pub const GAMES: &[&str] = &["mtg", "fab", "swl", "wh40k", "hs"];

/// How a field's values are compared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Folded text: `:` finds the value inside it, `=` compares the whole.
    Text,
    /// One or several folded words: `:` and `=` find the value among them.
    Keyword,
    /// A number, compared in order.
    Number,
    /// Words with an order, lowest first, each with the spellings it accepts.
    Ordered(&'static [&'static [&'static str]]),
    /// A set of single-letter colours, each with its name. `:` means "at least these" unless
    /// `within` is set, where it means "no others than these".
    Colors {
        /// The letters of the game's colours, each with its name.
        letters: &'static [(char, &'static str)],
        /// Whether `:` means "no others than these".
        within: bool,
    },
    /// A legality by format, and by market when the value says `format@market`: the row's
    /// status must be one of these.
    Legality(&'static [&'static str]),
    /// A price in one currency, compared as an exact decimal.
    Price(&'static str),
    /// A date, compared in order; a year or a year and month stands for its whole span.
    Date,
    /// A yes-or-no column, asked about by its word, as `is:promo` asks whether `promo` is
    /// true.
    Flag(&'static str),
}

impl Kind {
    /// Whether the field compares its values folded, as names are compared.
    pub(crate) fn folds(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Keyword | Self::Ordered(_) | Self::Colors { .. }
        )
    }
}

/// A field: the names it is written by, the column of a row it reads, and how it compares.
#[derive(Debug, PartialEq)]
pub struct Field {
    /// The names the field is written by; errors name it by the first.
    pub names: &'static [&'static str],
    /// The column of a row the field reads.
    pub column: &'static str,
    /// How the field's values are compared.
    pub kind: Kind,
}

const fn field(names: &'static [&'static str], column: &'static str, kind: Kind) -> Field {
    Field {
        names,
        column,
        kind,
    }
}

const SHARED: &[Field] = &[
    field(&["name", "n"], "name", Kind::Text),
    field(&["text", "o", "oracle"], "text", Kind::Text),
    field(&["type", "t"], "type", Kind::Text),
    field(&["cost"], "cost", Kind::Number),
    field(&["color", "colour", "c"], "colors", Kind::Keyword),
    field(&["faction"], "faction", Kind::Keyword),
    field(&["set", "s", "e", "edition"], "set", Kind::Keyword),
    field(&["number", "cn"], "number", Kind::Keyword),
    field(&["rarity", "r"], "rarity", Kind::Keyword),
    field(&["finish"], "finishes", Kind::Keyword),
    field(&["lang", "language"], "lang", Kind::Keyword),
    field(
        &["format", "f", "legal"],
        "legalities",
        Kind::Legality(&["legal", "restricted"]),
    ),
    field(&["banned"], "legalities", Kind::Legality(&["banned"])),
    field(
        &["restricted"],
        "legalities",
        Kind::Legality(&["restricted"]),
    ),
    field(&["usd"], "prices", Kind::Price("usd")),
    field(&["eur"], "prices", Kind::Price("eur")),
    field(&["tix"], "prices", Kind::Price("tix")),
    field(&["otag", "tag"], "tags", Kind::Keyword),
    field(&["art", "atag", "arttag"], "art_tags", Kind::Keyword),
    field(&["component"], "component", Kind::Keyword),
    field(&["date", "year"], "date", Kind::Date),
    field(&["section"], "section", Kind::Keyword),
    field(&["count"], "count", Kind::Number),
];

const MTG_COLORS: &[(char, &str)] = &[
    ('w', "white"),
    ('u', "blue"),
    ('b', "black"),
    ('r', "red"),
    ('g', "green"),
];

const MTG: &[Field] = &[
    field(
        &["color", "colour", "c"],
        "colors",
        Kind::Colors {
            letters: MTG_COLORS,
            within: false,
        },
    ),
    field(
        &["identity", "id", "ci"],
        "color_identity",
        Kind::Colors {
            letters: MTG_COLORS,
            within: true,
        },
    ),
    field(&["mv", "cmc", "manavalue"], "mana_value", Kind::Number),
    field(&["mana", "m"], "mana_cost", Kind::Text),
    field(&["power", "pow"], "power", Kind::Number),
    field(&["toughness", "tou"], "toughness", Kind::Number),
    field(&["loyalty", "loy"], "loyalty", Kind::Number),
    field(&["frame"], "frame", Kind::Keyword),
    field(&["border"], "border", Kind::Keyword),
    field(&["is"], "promo", Kind::Flag("promo")),
    field(
        &["rarity", "r"],
        "rarity",
        Kind::Ordered(&[
            &["common", "c"],
            &["uncommon", "u"],
            &["rare", "r"],
            &["mythic", "m"],
        ]),
    ),
];

const FAB: &[Field] = &[
    field(&["pitch", "p"], "pitch", Kind::Number),
    field(&["class"], "classes", Kind::Keyword),
    field(&["talent"], "talents", Kind::Keyword),
    field(&["power", "pow"], "power", Kind::Number),
    field(&["defense", "def"], "defense", Kind::Number),
];

const SWL: &[Field] = &[field(&["rank"], "rank", Kind::Keyword)];

const HS: &[Field] = &[field(&["class"], "classes", Kind::Keyword)];

/// The fields a game adds to the shared ones, or `None` for a game the core does not know.
fn own(game: &str) -> Option<&'static [Field]> {
    match game {
        "mtg" => Some(MTG),
        "fab" => Some(FAB),
        "swl" => Some(SWL),
        "hs" => Some(HS),
        "wh40k" => Some(&[]),
        _ => None,
    }
}

/// Whether the core knows a game.
pub fn knows(game: &str) -> bool {
    own(game).is_some()
}

/// Find the field a name means in a game: the game's own field first, then the shared one.
pub fn find(game: &str, name: &str) -> Option<&'static Field> {
    let lower = name.to_ascii_lowercase();
    own(game)?
        .iter()
        .chain(SHARED)
        .find(|field| field.names.contains(&lower.as_str()))
}

/// Every field a game's searches can name, its own first; a shared field that one of the
/// game's own replaces is left out. This is the list the query contract publishes.
pub fn all(game: &str) -> Option<impl Iterator<Item = &'static Field>> {
    let own = own(game)?;
    let replaced = |shared: &&Field| {
        let names = |mine: &Field| mine.names.iter().any(|name| shared.names.contains(name));
        own.iter().any(names)
    };
    let shared = SHARED.iter().filter(move |field| !replaced(field));
    Some(own.iter().chain(shared))
}

/// Every column that a field of some game compares folded, each once.
pub(crate) fn folded_columns() -> &'static [&'static str] {
    static COLUMNS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
        let mut columns: Vec<&'static str> = GAMES
            .iter()
            .filter_map(|game| all(game))
            .flatten()
            .filter(|field| field.kind.folds())
            .map(|field| field.column)
            .collect();
        columns.sort_unstable();
        columns.dedup();
        columns
    });
    &COLUMNS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_game_in_the_list_has_fields_and_no_other_does() {
        for game in GAMES {
            assert!(knows(game), "{game} is listed and has no fields");
        }
        assert!(!knows("chess"));
    }

    #[test]
    fn a_game_s_own_field_wins_over_the_shared_one_of_the_same_name() {
        assert!(matches!(
            find("mtg", "c").unwrap().kind,
            Kind::Colors { .. }
        ));
        assert_eq!(find("fab", "c").unwrap().kind, Kind::Keyword);
        assert_eq!(find("mtg", "MV").unwrap().column, "mana_value");
        assert!(find("fab", "mv").is_none());
    }
}
