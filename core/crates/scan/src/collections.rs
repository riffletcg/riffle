//! Collection files read into rows: `collection.csv`, which the core writes, and the
//! collection exports of other apps.
//!
//! Each file is CSV with a header. A layout names the columns one app writes and what each
//! holds, and a file is read in the layout that fits its header: the layout that has every
//! column it needs and knows the most of the header's columns, the first listed when two
//! know as many. A header no layout fits is refused rather than guessed at. Headers are
//! compared folded, as names are, so `Set code` and `Set Code` are one column.
//!
//! A row that cannot be read is left out, with a problem for each value it could not read,
//! at `/lines/<line>`. A column the layout does not know is left out too, with a warning at
//! `/lines/1`.
//!
//! `collection.csv` is read as `core/contracts/scan/collection-csv-v0.md` writes it, every
//! value as written. Another app's values are read into the core's: its set code in
//! capitals, and its finish, condition, and language by the words that app uses. An app that
//! writes no language writes English cards.
//!
//! A row of no copies holds nothing, so in every layout it is left out and counted, not
//! refused: a count of zero, or, in another app's file, an empty count. A row of sealed
//! product is left out with a warning.
//!
//! A purchase price is read as the cost of one copy, and only where its currency is known:
//! from the file's own column, from the one currency the app writes, or from the currency
//! the person names for an app that writes none. A price of zero or none is no stated cost,
//! and a price whose currency is unknown is not read, with a warning. Market prices are never
//! read as a cost.

use std::collections::HashMap;

use riffle_core_api::{
    Code, Collection, CollectionRow, Condition, Entry, Holding, ListText, Money, NameRow, Printing,
    Problem, ProductRow, ResolvedList, Stamp,
};
use riffle_core_lists::Resolver;
use riffle_core_math::money::{PLACES, currency, decimal, written};
use riffle_core_names::fold;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::export::{Record, from_yes_or_no, records};
use crate::games::printed;

/// What a column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Field {
    LotId,
    Game,
    CardId,
    Name,
    SetCode,
    Edition,
    Number,
    ArtVariation,
    Pitch,
    Frame,
    Border,
    Promo,
    Finish,
    Language,
    Condition,
    Quantity,
    FirstSaved,
    LastChanged,
    /// Scryfall's id for the printing.
    Scryfall,
    /// TCGplayer's id for the product.
    TcgplayerProduct,
    /// TCGplayer's name for the game, such as `Magic: The Gathering`.
    ProductLine,
    /// A TCGplayer seller's condition, which also names the finish and any language but
    /// English, as `Near Mint Foil`.
    SellerCondition,
    /// What the person paid for one copy.
    UnitCost,
    /// The currency of what the person paid.
    CostCurrency,
    /// A column the layout knows and does not read, such as a price or a binder.
    Unread,
}

use Field as F;

/// The columns of `collection.csv`, in the order the contract writes them.
pub(crate) const COLLECTION: [(&str, Field); 18] = [
    ("lot_id", F::LotId),
    ("game", F::Game),
    ("card_id", F::CardId),
    ("name", F::Name),
    ("set_code", F::SetCode),
    ("edition", F::Edition),
    ("collector_number", F::Number),
    ("art_variation", F::ArtVariation),
    ("pitch", F::Pitch),
    ("frame", F::Frame),
    ("border", F::Border),
    ("promo", F::Promo),
    ("finish", F::Finish),
    ("language", F::Language),
    ("condition", F::Condition),
    ("quantity", F::Quantity),
    ("first_saved", F::FirstSaved),
    ("last_changed", F::LastChanged),
];

/// How a layout writes a copy's condition.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scale {
    /// As `collection.csv` writes it: `NM`, `LP`, `MP`, `HP`, or `DMG`.
    Contract,
    /// TCGplayer's scale, from near mint to damaged, which is the core's own.
    American,
    /// Cardmarket's scale, from mint to poor, read into the core's.
    European,
}

/// Where the currency of a layout's purchase prices comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prices {
    /// The layout has no purchase price.
    None,
    /// Each row names it, in its `CostCurrency` column.
    InColumn,
    /// The app writes every price in this one currency.
    In(&'static str),
    /// The file does not say, so the person names it.
    Named,
}

/// The columns one app writes, the fields a file must have to be read as that app's, how it
/// writes a condition, its own words for a language, which are read before the common ones,
/// and where its prices' currency comes from.
struct Layout {
    name: &'static str,
    columns: &'static [(&'static str, Field)],
    needs: &'static [Field],
    scale: Scale,
    languages: &'static [(&'static str, &'static str)],
    prices: Prices,
}

/// ManaBox's collection export. The columns are those of the exports the platform has read
/// since 2026-09, and of ManaBox's own import and export guide; Signed and Proxy came later
/// than the rest. Its conditions are written as `near_mint`, `light_played`, and so on, on
/// Cardmarket's scale, and its languages as codes such as `zh_CN`. Each row names the
/// currency of its purchase price.
const MANABOX: Layout = Layout {
    name: "manabox",
    columns: &[
        ("Binder Name", F::Unread),
        ("Binder Type", F::Unread),
        ("Name", F::Name),
        ("Set code", F::SetCode),
        ("Set name", F::Unread),
        ("Collector number", F::Number),
        ("Foil", F::Finish),
        ("Rarity", F::Unread),
        ("Quantity", F::Quantity),
        ("ManaBox ID", F::Unread),
        ("Scryfall ID", F::Scryfall),
        ("Purchase price", F::UnitCost),
        ("Misprint", F::Unread),
        ("Altered", F::Unread),
        ("Signed", F::Unread),
        ("Condition", F::Condition),
        ("Language", F::Language),
        ("Proxy", F::Unread),
        ("Purchase price currency", F::CostCurrency),
        ("Added", F::Unread),
    ],
    needs: &[F::Name, F::SetCode],
    scale: Scale::European,
    languages: &[],
    prices: Prices::InColumn,
};

/// Moxfield's collection export, written after Deckbox's: `Edition` is the set's code in
/// lower case, and conditions are Deckbox's words, such as `Good (Lightly Played)`, or their
/// short forms. The header is the one Moxfield's import help gives, which real exports
/// quoted on forums match. Its purchase price names no currency, which is an account setting.
const MOXFIELD: Layout = Layout {
    name: "moxfield",
    columns: &[
        ("Count", F::Quantity),
        ("Tradelist Count", F::Unread),
        ("Name", F::Name),
        ("Edition", F::SetCode),
        ("Condition", F::Condition),
        ("Language", F::Language),
        ("Foil", F::Finish),
        ("Tags", F::Unread),
        ("Last Modified", F::Unread),
        ("Collector Number", F::Number),
        ("Alter", F::Unread),
        ("Proxy", F::Unread),
        ("Purchase Price", F::UnitCost),
    ],
    needs: &[F::Quantity, F::Name, F::SetCode],
    scale: Scale::American,
    languages: &[],
    prices: Prices::Named,
};

/// Archidekt's collection export. Archidekt lets a person choose the columns; these are its
/// usual ones, as real exports posted by its users name them. Its languages are its own
/// codes, `JP`, `KR`, `CS` for Simplified Chinese, and `CT` for Traditional Chinese, and its
/// purchase price names no currency.
const ARCHIDEKT: Layout = Layout {
    name: "archidekt",
    columns: &[
        ("Quantity", F::Quantity),
        ("Name", F::Name),
        ("Finish", F::Finish),
        ("Condition", F::Condition),
        ("Date Added", F::Unread),
        ("Language", F::Language),
        ("Purchase Price", F::UnitCost),
        ("Tags", F::Unread),
        ("Edition Name", F::Unread),
        ("Edition Code", F::SetCode),
        ("Multiverse Id", F::Unread),
        ("Scryfall ID", F::Scryfall),
        ("MTGO ID", F::Unread),
        ("Collector Number", F::Number),
    ],
    needs: &[F::Quantity, F::Name, F::SetCode],
    scale: Scale::American,
    languages: &[
        ("jp", "ja"),
        ("kr", "ko"),
        ("cs", "zh-Hans"),
        ("ct", "zh-Hant"),
    ],
    prices: Prices::Named,
};

/// Dragon Shield Card Manager's export, whose first line may be `sep=,`, quoted or not, and
/// whose last row may hold no count. Its conditions are written as `NearMint`,
/// `LightPlayed`, and so on, on Cardmarket's scale, and named foils, such as `Surge Foil`,
/// in `Printing`. The header is that of a real export posted on Archidekt's forum. What the
/// person paid is in US dollars, as are the TCGplayer prices beside it.
const DRAGON_SHIELD: Layout = Layout {
    name: "dragon_shield",
    columns: &[
        ("Folder Name", F::Unread),
        ("Quantity", F::Quantity),
        ("Trade Quantity", F::Unread),
        ("Card Name", F::Name),
        ("Set Code", F::SetCode),
        ("Set Name", F::Unread),
        ("Card Number", F::Number),
        ("Condition", F::Condition),
        ("Printing", F::Finish),
        ("Language", F::Language),
        ("Price Bought", F::UnitCost),
        ("Date Bought", F::Unread),
        ("LOW", F::Unread),
        ("MID", F::Unread),
        ("MARKET", F::Unread),
    ],
    needs: &[F::Quantity, F::Name, F::SetCode],
    scale: Scale::European,
    languages: &[],
    prices: Prices::In("USD"),
};

/// The TCGplayer app's collection export. `Product ID` is TCGplayer's id for the product.
/// The header is the default one MTGGoldfish's import help shows, with the optional
/// columns other converters have met. Its prices are market prices, never a cost.
const TCGPLAYER_APP: Layout = Layout {
    name: "tcgplayer_app",
    columns: &[
        ("Quantity", F::Quantity),
        ("Name", F::Name),
        ("Simple Name", F::Unread),
        ("Set", F::Unread),
        ("Card Number", F::Number),
        ("Set Code", F::SetCode),
        ("Printing", F::Finish),
        ("Condition", F::Condition),
        ("Language", F::Language),
        ("Rarity", F::Unread),
        ("Product ID", F::TcgplayerProduct),
        ("SKU", F::Unread),
        ("Price", F::Unread),
        ("Price Each", F::Unread),
        ("External ID", F::Unread),
    ],
    needs: &[F::Quantity, F::Name, F::TcgplayerProduct],
    scale: Scale::American,
    languages: &[],
    prices: Prices::None,
};

/// A TCGplayer seller's inventory export, whose header a real export confirms; a Pro seller's
/// has two columns more, and columns are matched by name, so their order does not matter. It
/// names a set only by its name, so its rows have no set code and are matched by name.
/// `TCGplayer Id` is the id of a product in one condition, which a release does not publish,
/// so it is not read. Its condition names the finish too, and any language but English after
/// ` - `, which is read where it appears; `Unopened` marks sealed product.
const TCGPLAYER_SELLER: Layout = Layout {
    name: "tcgplayer_seller",
    columns: &[
        ("TCGplayer Id", F::Unread),
        ("Product Line", F::ProductLine),
        ("Set Name", F::Unread),
        ("Product Name", F::Name),
        ("Title", F::Unread),
        ("Number", F::Number),
        ("Rarity", F::Unread),
        ("Condition", F::SellerCondition),
        ("TCG Market Price", F::Unread),
        ("TCG Direct Low", F::Unread),
        ("TCG Low Price With Shipping", F::Unread),
        ("TCG Low Price", F::Unread),
        ("Total Quantity", F::Quantity),
        ("Add to Quantity", F::Unread),
        ("TCG Marketplace Price", F::Unread),
        ("Photo URL", F::Unread),
        ("My Store Reserve Quantity", F::Unread),
        ("My Store Price", F::Unread),
    ],
    needs: &[F::ProductLine, F::Name, F::Quantity, F::SellerCondition],
    scale: Scale::American,
    languages: &[],
    prices: Prices::None,
};

/// `collection.csv`, every column of which a file must have but the frame, border, and promo,
/// which a file written before them lacks.
const CONTRACT: Layout = Layout {
    name: "collection_csv",
    columns: &COLLECTION,
    needs: &[
        F::LotId,
        F::Game,
        F::CardId,
        F::Name,
        F::SetCode,
        F::Edition,
        F::Number,
        F::ArtVariation,
        F::Pitch,
        F::Finish,
        F::Language,
        F::Condition,
        F::Quantity,
        F::FirstSaved,
        F::LastChanged,
    ],
    scale: Scale::Contract,
    languages: &[],
    prices: Prices::None,
};

/// Every layout, in the order a tie is broken in.
const LAYOUTS: [&Layout; 7] = [
    &CONTRACT,
    &MANABOX,
    &MOXFIELD,
    &ARCHIDEKT,
    &DRAGON_SHIELD,
    &TCGPLAYER_APP,
    &TCGPLAYER_SELLER,
];

/// Words for a condition, folded and with everything but letters and digits taken out, and
/// the condition each names on TCGplayer's scale. Deckbox's words, which Moxfield writes,
/// are among them: `Good (Lightly Played)` is lightly played, and `Played` moderately played.
const AMERICAN: [(&str, Condition); 17] = [
    ("m", Condition::NearMint),
    ("mint", Condition::NearMint),
    ("nm", Condition::NearMint),
    ("nearmint", Condition::NearMint),
    ("lp", Condition::LightlyPlayed),
    ("lightlyplayed", Condition::LightlyPlayed),
    ("sp", Condition::LightlyPlayed),
    ("slightlyplayed", Condition::LightlyPlayed),
    ("goodlightlyplayed", Condition::LightlyPlayed),
    ("mp", Condition::ModeratelyPlayed),
    ("moderatelyplayed", Condition::ModeratelyPlayed),
    ("played", Condition::ModeratelyPlayed),
    ("hp", Condition::HeavilyPlayed),
    ("heavilyplayed", Condition::HeavilyPlayed),
    ("d", Condition::Damaged),
    ("damaged", Condition::Damaged),
    ("poor", Condition::Damaged),
];

/// Words for a condition on Cardmarket's scale, which has seven grades to the core's five:
/// mint and near mint are near mint, excellent is lightly played, good and light played
/// are moderately played, played is heavily played, and poor is damaged, as Cardmarket's
/// own table of rough equivalents gives them (help.cardmarket.com, "Card Condition").
const EUROPEAN: [(&str, Condition); 14] = [
    ("mt", Condition::NearMint),
    ("mint", Condition::NearMint),
    ("nm", Condition::NearMint),
    ("nearmint", Condition::NearMint),
    ("ex", Condition::LightlyPlayed),
    ("excellent", Condition::LightlyPlayed),
    ("gd", Condition::ModeratelyPlayed),
    ("good", Condition::ModeratelyPlayed),
    ("lp", Condition::ModeratelyPlayed),
    ("lightplayed", Condition::ModeratelyPlayed),
    ("pl", Condition::HeavilyPlayed),
    ("played", Condition::HeavilyPlayed),
    ("po", Condition::Damaged),
    ("poor", Condition::Damaged),
];

/// Words for a language, folded and with everything but letters and digits taken out, and
/// its IETF tag: Scryfall's codes and MTGJSON's names, as the platform reads them from
/// those sources, ManaBox's codes, and the tags themselves.
const LANGUAGES: [(&str, &str); 40] = [
    ("en", "en"),
    ("english", "en"),
    ("es", "es"),
    ("spanish", "es"),
    ("fr", "fr"),
    ("french", "fr"),
    ("de", "de"),
    ("german", "de"),
    ("it", "it"),
    ("italian", "it"),
    ("pt", "pt"),
    ("portuguese", "pt"),
    ("ptbr", "pt-BR"),
    ("portuguesebrazil", "pt-BR"),
    ("ja", "ja"),
    ("japanese", "ja"),
    ("ko", "ko"),
    ("korean", "ko"),
    ("ru", "ru"),
    ("russian", "ru"),
    ("zhs", "zh-Hans"),
    ("zhcn", "zh-Hans"),
    ("zhhans", "zh-Hans"),
    ("chinesesimplified", "zh-Hans"),
    ("simplifiedchinese", "zh-Hans"),
    ("zht", "zh-Hant"),
    ("zhtw", "zh-Hant"),
    ("zhhant", "zh-Hant"),
    ("chinesetraditional", "zh-Hant"),
    ("traditionalchinese", "zh-Hant"),
    ("he", "he"),
    ("hebrew", "he"),
    ("la", "la"),
    ("latin", "la"),
    ("grc", "grc"),
    ("ancientgreek", "grc"),
    ("ar", "ar"),
    ("arabic", "ar"),
    ("ph", "art-x-phyrexian"),
    ("phyrexian", "art-x-phyrexian"),
];

/// Words for a finish of a game, folded and with everything but letters and digits taken
/// out, and the finish as `collection.csv` names it. No word is a normal copy. A Magic
/// finish not listed reads by its words, as [`finish`] says.
fn finishes(game: &str) -> &'static [(&'static str, &'static str)] {
    match game {
        "fab" => &[
            ("", "normal"),
            ("normal", "normal"),
            ("nonfoil", "normal"),
            ("rainbowfoil", "rainbow-foil"),
            ("coldfoil", "cold-foil"),
        ],
        _ => &[
            ("", "normal"),
            ("normal", "normal"),
            ("nonfoil", "normal"),
            ("false", "normal"),
            ("foil", "foil"),
            ("true", "foil"),
            ("etched", "etched"),
            ("etchedfoil", "etched"),
        ],
    }
}

/// A finish of a game by the words an app writes for it. For Magic, a word not listed that
/// holds `etched` is etched and one that holds `foil` is foil, so that named foils such as
/// `Surge Foil` and `Oilslick Foil` read as foil.
fn finish(game: &str, word: &str) -> Option<&'static str> {
    look_up(finishes(game), word).or_else(|| {
        let key = key(word);
        match game {
            "fab" => None,
            _ if key.contains("etched") => Some("etched"),
            _ if key.contains("foil") => Some("foil"),
            _ => None,
        }
    })
}

/// TCGplayer's names for the games the core reads, folded as [`key`] folds a word.
const PRODUCT_LINES: [(&str, &str); 3] = [
    ("magicthegathering", "mtg"),
    ("fleshandblood", "fab"),
    ("fleshandbloodtcg", "fab"),
];

/// A word folded, with everything but letters and digits taken out, so that `Near Mint`,
/// `near_mint`, and `NearMint` are one word.
fn key(word: &str) -> String {
    fold(word).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The value a table gives a word, by its key.
fn look_up<T: Copy>(table: &[(&str, T)], word: &str) -> Option<T> {
    let key = key(word);
    table
        .iter()
        .find_map(|(each, value)| (*each == key).then_some(*value))
}

/// The layout that fits a header, and the field of each of its columns.
fn layout_of(header: &[String]) -> Option<(&'static Layout, Vec<Option<Field>>)> {
    let mut best: Option<(&Layout, Vec<Option<Field>>, usize)> = None;
    for layout in LAYOUTS {
        let fields: Vec<Option<Field>> = header
            .iter()
            .map(|column| {
                let column = fold(column);
                layout
                    .columns
                    .iter()
                    .find_map(|(name, field)| (fold(name) == column).then_some(*field))
            })
            .collect();
        let fits = layout
            .needs
            .iter()
            .all(|need| fields.contains(&Some(*need)));
        let known = fields.iter().flatten().count();
        if fits && best.as_ref().is_none_or(|(_, _, most)| known > *most) {
            best = Some((layout, fields, known));
        }
    }
    best.map(|(layout, fields, _)| (layout, fields))
}

/// One record of a file, by the fields of its columns, with the problems found reading it.
struct Cells<'a> {
    path: String,
    values: HashMap<Field, (&'a str, &'a str)>,
    problems: Vec<Problem>,
}

impl<'a> Cells<'a> {
    fn new(record: &'a Record, header: &'a [String], fields: &[Option<Field>]) -> Self {
        let mut values = HashMap::new();
        for ((column, field), value) in header.iter().zip(fields).zip(&record.fields) {
            if let Some(field) = field {
                values
                    .entry(*field)
                    .or_insert((column.as_str(), value.trim()));
            }
        }
        Self {
            path: format!("/lines/{}", record.line),
            values,
            problems: Vec::new(),
        }
    }

    /// Whether the layout has a column for a field.
    fn has(&self, field: Field) -> bool {
        self.values.contains_key(&field)
    }

    /// A field's value, or none when it is empty or the file has no column for it.
    fn text(&self, field: Field) -> Option<&'a str> {
        self.values
            .get(&field)
            .map(|(_, value)| *value)
            .filter(|value| !value.is_empty())
    }

    /// A field's value, with a problem when it is empty.
    fn needed(&mut self, field: Field) -> Option<&'a str> {
        let value = self.text(field);
        if value.is_none() {
            let column = self.values.get(&field).map_or("", |(column, _)| *column);
            let params = [("column", column.into())];
            let problem = Problem::new(Code::CollectionValueMissing, &self.path, &params);
            self.problems.push(problem);
        }
        value
    }

    /// A problem with a field's value.
    fn unreadable(&mut self, field: Field) {
        let (column, value) = self.values.get(&field).copied().unwrap_or_default();
        let params = [("column", column.into()), ("value", value.into())];
        let problem = Problem::new(Code::CollectionValueUnreadable, &self.path, &params);
        self.problems.push(problem);
    }

    /// A field's value read, with a problem when it is there and cannot be read.
    fn read<T>(&mut self, field: Field, read: impl FnOnce(&str) -> Option<T>) -> Option<T> {
        let value = read(self.text(field).unwrap_or_default());
        if value.is_none() {
            self.unreadable(field);
        }
        value
    }

    /// A field's value read when it is there, with a problem when it cannot be read.
    fn optional<T>(&mut self, field: Field, read: impl FnOnce(&str) -> Option<T>) -> Option<T> {
        self.text(field).and_then(|_| self.read(field, read))
    }
}

/// A whole number of copies, as written with digits alone.
fn count(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// A lot's id: any UUID (RFC 9562), of any version, written in lower case with hyphens.
/// The core makes version 7 ids, and reads no more from an id than that it is one.
fn lot_id(text: &str) -> Option<String> {
    Uuid::parse_str(text)
        .ok()
        .map(|id| id.hyphenated().to_string())
}

/// A time in RFC 3339, as the contract writes one.
fn time(text: &str) -> Option<String> {
    OffsetDateTime::parse(text, &Rfc3339)
        .ok()
        .map(|_| text.to_owned())
}

/// A Flesh and Blood card's pitch: 1, 2, or 3.
fn pitch(text: &str) -> Option<u32> {
    count(text).filter(|pitch| (1..=3).contains(pitch))
}

/// What a row's copies are: their printing, finish, and condition.
type Copies = (Printing, String, Option<Condition>);

/// A row of `collection.csv`, its values as written.
fn contract_copies(cells: &mut Cells) -> Option<Copies> {
    let game = cells
        .needed(F::Game)
        .and_then(|game| cells.read(F::Game, |_| printed(game).map(|_| game)));
    // Flesh and Blood prints a card id and an edition; Magic prints neither.
    let fab = game == Some("fab");
    let card_id = if fab {
        cells.needed(F::CardId)
    } else {
        cells.text(F::CardId)
    };
    let edition = if fab {
        cells.needed(F::Edition)
    } else {
        cells.text(F::Edition)
    };
    let name = cells.needed(F::Name);
    let set_code = cells.needed(F::SetCode);
    let pitch = cells.optional(F::Pitch, pitch);
    let language = cells.needed(F::Language);
    let finish = cells.needed(F::Finish);
    let condition = cells.optional(F::Condition, |code| {
        Condition::ALL
            .into_iter()
            .find(|condition| condition.code() == code)
    });
    let printing = Printing {
        game: game?.to_owned(),
        card_id: card_id.map(str::to_owned),
        name: name?.to_owned(),
        set_code: set_code?.to_owned(),
        edition: edition.map(str::to_owned),
        collector_number: cells.text(F::Number).map(str::to_owned),
        art_variation: cells.text(F::ArtVariation).map(str::to_owned),
        pitch,
        language: language?.to_owned(),
        frame: cells.text(F::Frame).map(str::to_owned),
        border: cells.text(F::Border).map(str::to_owned),
        promo: cells.optional(F::Promo, from_yes_or_no),
    };
    Some((printing, finish?.to_owned(), condition))
}

/// A TCGplayer seller's condition: the condition, then the finish, if it is not the normal
/// one, then ` - ` and the language, if it is not English.
fn seller_condition(game: &str, text: &str) -> Option<(Condition, &'static str, &'static str)> {
    let (rest, language) = match text.rsplit_once(" - ") {
        Some((rest, language)) => (rest, look_up(&LANGUAGES, language)?),
        None => (text, "en"),
    };
    let words = fold(rest);
    // The fewest first words that name a condition, with the rest naming a finish.
    let split = words.match_indices(' ').find_map(|(at, _)| {
        let condition = look_up(&AMERICAN, &words[..at])?;
        Some((condition, finish(game, &words[at + 1..])?))
    });
    let (condition, finish) = match split {
        Some(split) => split,
        None => (look_up(&AMERICAN, &words)?, "normal"),
    };
    Some((condition, finish, language))
}

/// A row of another app's file, its values read into the core's.
fn app_copies(layout: &Layout, cells: &mut Cells) -> Option<Copies> {
    let game = if cells.has(F::ProductLine) {
        let line = cells.needed(F::ProductLine);
        line.and_then(|line| cells.read(F::ProductLine, |_| look_up(&PRODUCT_LINES, line)))?
    } else {
        "mtg"
    };
    let name = cells.needed(F::Name);
    let set_code = if cells.has(F::SetCode) {
        cells.needed(F::SetCode).map(str::to_uppercase)
    } else {
        Some(String::new())
    };
    let (condition, finish, language) = if cells.has(F::SellerCondition) {
        let read = cells
            .needed(F::SellerCondition)
            .and_then(|text| cells.read(F::SellerCondition, |_| seller_condition(game, text)));
        (
            read.map(|read| read.0),
            read.map(|read| read.1),
            read.map(|read| read.2),
        )
    } else {
        let scale: &[(&str, Condition)] = if layout.scale == Scale::European {
            &EUROPEAN
        } else {
            &AMERICAN
        };
        let condition = cells.optional(F::Condition, |word| look_up(scale, word));
        let finish = cells.read(F::Finish, |word| finish(game, word));
        let language = match cells.text(F::Language) {
            Some(_) => cells.read(F::Language, |word| {
                look_up(layout.languages, word).or_else(|| look_up(&LANGUAGES, word))
            }),
            None => Some("en"),
        };
        (condition, finish, language)
    };
    let printing = Printing {
        game: game.to_owned(),
        card_id: None,
        name: name?.to_owned(),
        set_code: set_code?,
        edition: None,
        collector_number: cells.text(F::Number).map(str::to_owned),
        art_variation: None,
        pitch: None,
        language: language?.to_owned(),
        frame: None,
        border: None,
        promo: None,
    };
    Some((printing, finish?.to_owned(), condition))
}

/// The identifier a row gives its printing: Scryfall's id first, then TCGplayer's.
fn external_id(cells: &mut Cells) -> Option<String> {
    let scryfall = cells
        .text(F::Scryfall)
        .map(|id| format!("scryfall:{}", id.to_lowercase()));
    let product = cells.optional(F::TcgplayerProduct, |id| {
        count(id).map(|_| format!("tcgplayer:{id}"))
    });
    scryfall.or(product)
}

/// What became of a record.
enum Read {
    Row(Box<CollectionRow>),
    /// It holds no copies, which is no problem.
    Empty,
    /// It is left out, with the problems that say why.
    Left,
}

/// The cost of one copy a row states; none when it states no price, a price of zero, or no
/// currency, and with a problem when the price or its currency cannot be read. Whether a
/// price was left unread for want of a currency is noted in `unpriced`.
fn unit_cost(
    layout: &Layout,
    cells: &mut Cells,
    named: Option<&str>,
    unpriced: &mut bool,
) -> Option<Money> {
    let price = cells.read(F::UnitCost, |text| match text {
        "" => Some(0),
        text => decimal(text, PLACES).filter(|amount| *amount >= 0),
    })?;
    let code = match layout.prices {
        Prices::None => None,
        Prices::In(code) => Some(code.to_owned()),
        Prices::Named => named.map(str::to_owned),
        Prices::InColumn => cells.optional(F::CostCurrency, |text| {
            Some(text.to_uppercase()).filter(|code| currency(code))
        }),
    };
    match (price, code) {
        (0, _) => None,
        (_, None) => {
            *unpriced = true;
            None
        }
        (price, Some(currency)) => Some(Money {
            amount: written(price),
            currency,
        }),
    }
}

/// A record read: a row, or no copies, or left out with its problems. A row of sealed
/// product is left out with a warning.
fn row(
    layout: &Layout,
    cells: &mut Cells,
    line: u32,
    named: Option<&str>,
    unpriced: &mut bool,
) -> Read {
    let contract = layout.scale == Scale::Contract;
    let quantity = match cells.text(F::Quantity) {
        Some(_) => cells.read(F::Quantity, count),
        // A file with no column for the count holds one copy a row.
        None if !cells.has(F::Quantity) => Some(1),
        // Another app's row with no count holds no copies, as the last row of some files does.
        None if !contract => return Read::Empty,
        None => {
            cells.needed(F::Quantity);
            None
        }
    };
    if quantity == Some(0) {
        return Read::Empty;
    }
    let condition = cells.text(F::SellerCondition).or(cells.text(F::Condition));
    if condition.is_some_and(|condition| key(condition) == "unopened") {
        let name = cells.text(F::Name).unwrap_or_default();
        let params = [("name", name.into())];
        let problem = Problem::new(Code::CollectionSealedSkipped, &cells.path, &params);
        cells.problems.push(problem);
        return Read::Left;
    }
    let copies = if contract {
        contract_copies(cells)
    } else {
        app_copies(layout, cells)
    };
    let external_id = external_id(cells);
    let unit_cost = if cells.has(F::UnitCost) {
        unit_cost(layout, cells, named, unpriced)
    } else {
        None
    };
    let (lot_id, first_saved, last_changed) = if contract {
        let mut read = |field, value: fn(&str) -> Option<String>| {
            cells.needed(field).and_then(|_| cells.read(field, value))
        };
        (
            read(F::LotId, lot_id),
            read(F::FirstSaved, time),
            read(F::LastChanged, time),
        )
    } else {
        (None, None, None)
    };
    match (copies, quantity) {
        (Some((printing, finish, condition)), Some(quantity)) if cells.problems.is_empty() => {
            Read::Row(Box::new(CollectionRow {
                line,
                holding: Holding {
                    printing,
                    finish,
                    condition,
                },
                quantity,
                unit_cost,
                external_id,
                lot_id,
                first_saved,
                last_changed,
            }))
        }
        _ => Read::Left,
    }
}

/// Read a collection file: `collection.csv`, or another app's collection export, in the
/// layout that fits its header. The currency named is that of the purchase prices of an app
/// whose file does not say; a code that is not a currency's is refused with a problem, and
/// no price is read in it.
pub fn read_collection(text: &str, currency_named: Option<&str>) -> Collection {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = records(text).into_iter().peekable();
    // Dragon Shield names the separator on a line of its own before the header.
    if let Some(Ok(first)) = records.peek()
        && first.fields.join(",") == "sep=,"
    {
        records.next();
    }
    let header = match records.next() {
        Some(Ok(header)) => header,
        Some(Err(_)) | None => Record {
            line: 1,
            fields: Vec::new(),
        },
    };
    let header_line = format!("/lines/{}", header.line);
    let Some((layout, fields)) = layout_of(&header.fields) else {
        let params = [("header", header.fields.join(",").into())];
        return Collection {
            problems: vec![Problem::new(Code::CollectionLayoutUnknown, "", &params)],
            ..Collection::default()
        };
    };
    let mut problems: Vec<Problem> = header
        .fields
        .iter()
        .zip(&fields)
        .filter(|(_, field)| field.is_none())
        .map(|(column, _)| {
            let params = [("column", column.trim().into())];
            Problem::new(Code::CollectionColumnUnknown, &header_line, &params)
        })
        .collect();
    let named = currency_named.filter(|code| currency(code));
    if let Some(code) = currency_named.filter(|_| named.is_none()) {
        let params = [("value", code.into())];
        let code = Code::LedgerCurrencyInvalid;
        problems.push(Problem::new(code, "/currency", &params));
    }
    let (mut rows, mut skipped_empty, mut unpriced) = (Vec::new(), 0_u32, false);
    for record in records {
        match record {
            Ok(record) if record.fields.len() == header.fields.len() => {
                let mut cells = Cells::new(&record, &header.fields, &fields);
                match row(layout, &mut cells, record.line, named, &mut unpriced) {
                    Read::Row(row) => rows.push(*row),
                    Read::Empty => skipped_empty += 1,
                    Read::Left => {}
                }
                problems.append(&mut cells.problems);
            }
            Ok(record) => {
                let params = [
                    ("count", record.fields.len().into()),
                    ("expected", header.fields.len().into()),
                ];
                let path = format!("/lines/{}", record.line);
                problems.push(Problem::new(Code::CollectionFieldCount, path, &params));
            }
            Err(line) => {
                let path = format!("/lines/{line}");
                problems.push(Problem::new(Code::CollectionUnclosedQuote, path, &[]));
            }
        }
    }
    if unpriced {
        let column = (header.fields.iter().zip(&fields))
            .find_map(|(column, field)| (*field == Some(F::UnitCost)).then_some(column.trim()));
        let params = [("column", column.unwrap_or_default().into())];
        let code = Code::CollectionCurrencyUnknown;
        problems.push(Problem::new(code, &header_line, &params));
    }
    Collection {
        stamp: Stamp::default(),
        layout: Some(layout.name.to_owned()),
        rows,
        skipped_empty,
        problems,
    }
}

/// A Flesh and Blood pitch as the colour a list names it by.
pub(crate) fn pitch_colour(pitch: u32) -> Option<String> {
    let colour = ["red", "yellow", "blue"].get(usize::try_from(pitch).ok()?.checked_sub(1)?)?;
    Some((*colour).to_owned())
}

/// A row as a line of a list: its copies, its name and pitch, its set and number, and the
/// edition and art variation that tell its printing from others of that number.
fn entry(row: &CollectionRow) -> Entry {
    let (holding, printing) = (&row.holding, &row.holding.printing);
    let set_code = Some(printing.set_code.clone()).filter(|code| !code.is_empty());
    let qualifier = printing.pitch.and_then(pitch_colour);
    let mut input = format!("{} {}", row.quantity, printing.name);
    if let Some(colour) = &qualifier {
        input.push_str(&format!(" ({colour})"));
    }
    if let Some(set_code) = &set_code {
        input.push_str(&format!(" ({set_code})"));
    }
    if let Some(number) = &printing.collector_number {
        input.push_str(&format!(" {number}"));
    }
    Entry {
        line: row.line,
        input,
        count: row.quantity,
        name: printing.name.clone(),
        section: "collection".to_owned(),
        qualifier,
        set_code,
        collector_number: printing.collector_number.clone(),
        finish: Some(holding.finish.clone()).filter(|finish| finish != "normal"),
        points: None,
        options: Vec::new(),
        tags: Vec::new(),
        external_id: row.external_id.clone(),
        edition: printing.edition.clone(),
        art_variation: printing.art_variation.clone(),
    }
}

/// Match a collection's rows of a game against the names and products of a release, made
/// ready in a resolver, as a list's lines are matched: by the identifier a row gives, then
/// by its set and number, edition, and art variation, then by its name and pitch.
///
/// The result has one entry for each of the game's rows, in order, and each entry's `line`
/// is its row's, which joins the two. An entry's `input` is its row written as a line of a
/// list, such as `4 Sol Ring (C21) 263`.
pub fn match_collection(
    collection: &Collection,
    game: &str,
    resolver: &Resolver<impl AsRef<[NameRow]>, impl AsRef<[ProductRow]>>,
    release: Option<String>,
) -> ResolvedList {
    let rows = collection.rows.iter();
    let list = ListText {
        stamp: Stamp::default(),
        game: game.to_owned(),
        title: None,
        entries: rows
            .filter(|row| row.holding.printing.game == game)
            .map(entry)
            .collect(),
        problems: Vec::new(),
    };
    resolver.resolve(&list, release)
}
