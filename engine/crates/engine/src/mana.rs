//! Mana: the kinds, a pool of it, and a cost paid from a pool.
//!
//! A cost is written in the core's notation and read by the core's own reader,
//! [`riffle_core_math::mana_cost`], so a cost means the same to the engine as to every
//! other client. It is written as symbols in braces, `{2}{W}{U/P}`, or as a short form
//! without them, `2WW`, with letters in either case. A number is generic mana and a letter
//! names a kind. `{X}` is an amount the player chooses and `{S}` is one mana from a snow
//! source. Parts joined by slashes make a symbol that can be paid in more than one way:
//! `{W/U}` by either kind, `{2/W}` by two generic mana or the kind, and `{W/P}` or
//! `{W/U/P}` by a kind or 2 life. A cost with symbols that can be paid in more than one way
//! is settled, each symbol one way, before it is paid. On top of what the core refuses, the
//! engine refuses generic mana past [`MAX_GENERIC`].
//!
//! The kinds a cost names are the core's: [`KINDS`], and snow. A game declares which of
//! them its players' pools hold, and what a card given up to pay a cost makes, in its
//! [`Resources`].
//!
//! A behaviour writes mana as text, and [`Symbols`] reads that text once, as the behaviour is
//! read: what the interpreter pays and adds is never read again during play.

use std::fmt;
use std::ops::Deref;

use crate::word::Word;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The kinds of mana a cost can name, by their letters in the core's notation, in the
/// order every amount is kept: the five colours, then colourless. Snow, the core's `S`, is
/// no kind of its own here: it is mana of a kind that a snow source made.
pub use riffle_core_math::MANA_KINDS as KINDS;
/// The kinds that are colours, by their names in a behaviour.
pub const COLOURS: [&str; 5] = ["white", "blue", "black", "red", "green"];
const COLOURLESS: usize = 5;
/// The life paid in place of one Phyrexian mana.
pub const PHYREXIAN_LIFE: u32 = 2;
/// The most generic mana a cost, or one of its symbols, may be written with: Gleemax's
/// `{1000000}`, the largest printed.
pub const MAX_GENERIC: u32 = 1_000_000;
/// The most ways of settling a cost's symbols that are tried: every way of the first
/// symbols whose ways multiply to no more than this, each later symbol paid its first way.
const MAX_WAYS: usize = 256;

/// Amounts of mana by kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mana(pub [u32; 6]);

/// A player's mana pool: the mana in it by kind, and how much of each kind a snow source
/// made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pool {
    pub mana: Mana,
    pub snow: Mana,
}

/// The mana a game's players have, as the game declares it.
#[derive(Clone, Copy, Debug)]
pub struct Resources {
    /// The kinds a player's pool holds, by their letters in [`KINDS`], in the order a
    /// player choosing one is offered them.
    pub kinds: &'static [char],
    /// What a card given up to pay a cost makes, and where it goes; none in a game where no
    /// card is given up so.
    pub given_up: Option<GivenUp>,
}

/// A card given up to pay a cost, as Flesh and Blood's pitch is: it makes as much mana of
/// a kind as its `pitch` says, and goes to a zone.
#[derive(Clone, Copy, Debug)]
pub struct GivenUp {
    /// The kind it makes, by its letter in [`KINDS`].
    pub kind: char,
    /// The zone it goes to, by its name in a behaviour.
    pub zone: &'static str,
}

impl Resources {
    /// The kinds a game's pool holds that are colours, by place: those an effect that adds
    /// one of a colour the player chooses offers, in the order the game declares them.
    pub fn colours(&self) -> impl Iterator<Item = usize> + '_ {
        let places = self.kinds.iter().filter_map(|letter| kind(*letter));
        places.filter(|place| *place < COLOURS.len())
    }
}

/// One symbol of a cost that can be paid in more than one way: by one mana of any of its
/// kinds, by its generic mana, or, when it is Phyrexian, by 2 life. Its ways are offered
/// in that order, the kinds in the order they are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Either {
    /// The places of its kinds, the first `count` of them.
    kinds: [u8; KINDS.len()],
    count: u8,
    /// The generic mana that pays it instead; 0 when none does.
    pub generic: u32,
    /// Whether 2 life pay it instead.
    pub life: bool,
}

/// One way of paying a symbol that can be paid in more than one way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// One mana of the kind at this place.
    Kind(usize),
    /// This much generic mana.
    Generic(u32),
    /// 2 life.
    Life,
}

impl Either {
    /// A symbol paid by one mana of any of the kinds at these places, by `generic` mana,
    /// or by 2 life with `life`. Kinds past the number [`KINDS`] holds are dropped.
    pub fn new(kinds: &[usize], generic: u32, life: bool) -> Self {
        let mut either = Self {
            kinds: [0; KINDS.len()],
            count: 0,
            generic,
            life,
        };
        for (at, place) in either.kinds.iter_mut().zip(kinds) {
            *at = u8::try_from(*place).unwrap_or(u8::MAX);
            either.count += 1;
        }
        either
    }

    /// The places of the kinds that pay it, in the order they are written.
    pub fn kinds(&self) -> impl Iterator<Item = usize> + '_ {
        self.kinds[..usize::from(self.count)]
            .iter()
            .map(|place| usize::from(*place))
    }

    /// Every way it can be paid, the first way first.
    pub fn ways(&self) -> impl Iterator<Item = Way> + '_ {
        let generic = (self.generic > 0).then_some(Way::Generic(self.generic));
        let life = self.life.then_some(Way::Life);
        self.kinds().map(Way::Kind).chain(generic).chain(life)
    }

    fn count_ways(&self) -> usize {
        usize::from(self.count) + usize::from(self.generic > 0) + usize::from(self.life)
    }

    /// What it adds to a mana value: its generic mana, or one where that is less.
    fn value(&self) -> u32 {
        self.generic.max(1)
    }
}

/// A mana cost.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManaCost {
    pub generic: u32,
    pub named: Mana,
    /// Mana that only a snow source's mana pays.
    pub snow: u32,
    /// How many times `{X}` appears.
    pub x: u32,
    pub either: Vec<Either>,
}

/// The word for one mana of a colour the player chooses, which mana an effect adds may be.
pub const ANY: &str = "{any}";

/// Mana an effect adds: of the kinds its symbols name, or one of a colour the player
/// chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    Kinds(Mana),
    AnyColour,
}

/// Mana symbols as a behaviour writes them, read once: the text, which is how they are
/// written back, and what it means. The text is kept because the same cost may be written
/// in more than one way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Symbols<T> {
    text: String,
    read: T,
}

/// What mana symbols can be read as.
pub trait FromSymbols: Sized {
    /// Read the symbols, or say why they cannot be.
    fn from_symbols(text: &str) -> Result<Self, String>;
}

impl<T: FromSymbols> Symbols<T> {
    /// Read symbols written as text.
    pub fn new(text: impl Into<String>) -> Result<Self, String> {
        let text = text.into();
        let read = T::from_symbols(&text)?;
        Ok(Self { text, read })
    }
}

impl<T> Symbols<T> {
    /// The symbols as written.
    pub fn text(&self) -> &str {
        &self.text
    }
}

impl<T> Deref for Symbols<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.read
    }
}

impl From<ManaCost> for Symbols<ManaCost> {
    fn from(cost: ManaCost) -> Self {
        Self {
            text: cost.to_string(),
            read: cost,
        }
    }
}

impl<T> Serialize for Symbols<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

impl<'de, T: FromSymbols> Deserialize<'de> for Symbols<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(text).map_err(serde::de::Error::custom)
    }
}

/// Symbols are text in a schema, as they are in a behaviour.
#[cfg(feature = "schema")]
impl<T> schemars::JsonSchema for Symbols<T> {
    fn inline_schema() -> bool {
        String::inline_schema()
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        String::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl FromSymbols for ManaCost {
    fn from_symbols(text: &str) -> Result<Self, String> {
        Self::parse(text)
    }
}

impl FromSymbols for Made {
    fn from_symbols(text: &str) -> Result<Self, String> {
        if text == ANY {
            Ok(Made::AnyColour)
        } else {
            Mana::parse(text).map(Made::Kinds)
        }
    }
}

/// The place of a kind's letter in [`KINDS`].
pub fn kind(letter: char) -> Option<usize> {
    KINDS.iter().position(|known| *known == letter)
}

/// The place of a kind the core names, as its letter.
fn kind_named(letter: &str) -> Result<usize, String> {
    let mut letters = letter.chars();
    let one = letters.next().filter(|_| letters.next().is_none());
    one.and_then(kind)
        .ok_or_else(|| format!("{letter} is a kind of mana the engine does not know"))
}

/// The sum of amounts, held at `u32::MAX` rather than overflowing. Costs are added
/// together and raised by effects without bound, and an amount that large is already more
/// than any game holds, so holding it there keeps every comparison the same.
fn sum(amounts: impl IntoIterator<Item = u32>) -> u32 {
    amounts.into_iter().fold(0, u32::saturating_add)
}

impl Mana {
    /// Read mana of named kinds, such as `{G}` or `{C}{C}`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let cost = ManaCost::parse(text)?;
        if cost
            == (ManaCost {
                named: cost.named,
                ..ManaCost::default()
            })
        {
            Ok(cost.named)
        } else {
            Err(format!("{text} names mana that is not of one kind"))
        }
    }

    /// This much mana of the kind at a place.
    pub fn of(kind: usize, amount: u32) -> Self {
        let mut made = Self::default();
        made.0[kind] = amount;
        made
    }

    /// An amount of colourless mana.
    pub fn colourless(amount: u32) -> Self {
        Self::of(COLOURLESS, amount)
    }

    /// One mana of a kind.
    pub fn one(kind: usize) -> Self {
        Self::of(kind, 1)
    }

    pub fn total(&self) -> u32 {
        sum(self.0)
    }

    pub fn add(&mut self, other: &Mana) {
        for (have, more) in self.0.iter_mut().zip(other.0) {
            *have = sum([*have, more]);
        }
    }
}

impl Pool {
    pub fn total(&self) -> u32 {
        self.mana.total()
    }

    /// Add mana; `snow` says a snow source made it.
    pub fn add(&mut self, made: &Mana, snow: bool) {
        self.mana.add(made);
        if snow {
            self.snow.add(made);
        }
    }

    /// Take one mana of a kind, a snow one only when asked for or when no other is left.
    fn take(&mut self, kind: usize, snow: bool) -> Option<()> {
        self.mana.0[kind] = self.mana.0[kind].checked_sub(1)?;
        if snow || self.snow.0[kind] > self.mana.0[kind] {
            self.snow.0[kind] = self.snow.0[kind].checked_sub(1)?;
        }
        Some(())
    }

    /// What is left of this pool after paying a settled cost, or `None` when it cannot pay.
    ///
    /// Snow mana is paid first and each named kind with its own. For each mana of the
    /// generic part, `pick` is given the kinds the pool still holds and answers with the
    /// place of one; the kinds are listed colourless first and then fullest first, so the
    /// first place spends last the kinds a later cost is likeliest to name.
    pub fn pay(&self, cost: &ManaCost, pick: &mut dyn FnMut(&[usize]) -> usize) -> Option<Pool> {
        let mut left = *self;
        for _ in 0..cost.snow {
            // The snow mana least wanted by the named part of the cost.
            let spare =
                |kind: &usize| i64::from(left.mana.0[*kind]) - i64::from(cost.named.0[*kind]);
            let from = (0..KINDS.len())
                .filter(|kind| left.snow.0[*kind] > 0)
                .max_by_key(spare)?;
            left.take(from, true)?;
        }
        for (kind, wanted) in cost.named.0.into_iter().enumerate() {
            for _ in 0..wanted {
                left.take(kind, false)?;
            }
        }
        for _ in 0..cost.generic {
            let mut held: Vec<usize> = (0..KINDS.len())
                .filter(|kind| left.mana.0[*kind] > 0)
                .collect();
            held.sort_by_key(|kind| (*kind != COLOURLESS, std::cmp::Reverse(left.mana.0[*kind])));
            let from = *held.get(pick(&held).min(held.len().checked_sub(1)?))?;
            left.take(from, false)?;
        }
        Some(left)
    }

    /// The same, with every generic mana paid from the first kind offered.
    pub fn pays(&self, cost: &ManaCost) -> Option<Pool> {
        self.pay(cost, &mut |_| 0)
    }
}

impl ManaCost {
    /// A cost of this much generic mana and nothing else.
    pub fn generic(amount: u32) -> Self {
        Self {
            generic: amount,
            ..Self::default()
        }
    }

    /// Read a cost as the core reads it, with no more than [`MAX_GENERIC`] generic mana in
    /// the cost or in any one symbol.
    pub fn parse(text: &str) -> Result<Self, String> {
        let read = riffle_core_math::mana_cost(text);
        let Some(core) = read.cost else {
            let symbol = (read.problems.first())
                .and_then(|problem| problem.params.get("symbol"))
                .and_then(|symbol| symbol.as_text());
            return Err(match symbol {
                Some(symbol) => format!("{symbol} is not a mana symbol"),
                None => format!("{text} is not mana symbols"),
            });
        };
        let generic_parts =
            std::iter::once(core.generic).chain(core.hybrid.iter().map(|symbol| symbol.generic));
        if generic_parts
            .into_iter()
            .any(|generic| generic > MAX_GENERIC)
        {
            return Err(format!("{text} is more than {MAX_GENERIC} generic mana"));
        }
        let mut cost = Self {
            generic: core.generic,
            x: read.x,
            ..Self::default()
        };
        for (letter, count) in &core.kinds {
            if letter.chars().eq([riffle_core_math::SNOW]) {
                cost.snow = *count;
            } else {
                cost.named.0[kind_named(letter)?] = *count;
            }
        }
        for symbol in &core.hybrid {
            let kinds: Result<Vec<usize>, String> = symbol
                .kinds
                .iter()
                .map(|letter| kind_named(letter))
                .collect();
            cost.either
                .push(Either::new(&kinds?, symbol.generic, symbol.life));
        }
        Ok(cost)
    }

    /// The mana value, with each `{X}` counted as `x`: a symbol that can be paid more than
    /// one way counts as its generic mana, or as one where that is less. It is held at
    /// `u32::MAX`, as [`ManaCost::plus`] is.
    pub fn value_with(&self, x: u32) -> u32 {
        let either = self.either.iter().map(Either::value);
        let plain = [
            self.generic,
            self.named.total(),
            self.snow,
            self.x.saturating_mul(x),
        ];
        sum(plain.into_iter().chain(either))
    }

    /// The mana value of the cost anywhere but on the stack, where X is 0.
    pub fn value(&self) -> u32 {
        self.value_with(0)
    }

    /// The part of the cost that can be paid only one way.
    pub fn plain(&self) -> ManaCost {
        ManaCost {
            x: 0,
            either: Vec::new(),
            ..self.clone()
        }
    }

    /// The cost with X chosen and each symbol that can be paid more than one way paid the
    /// way `chosen` gives by its place, the first way where it gives none; and the life the
    /// Phyrexian symbols paid with life come to.
    pub fn settled(&self, x: u32, chosen: &[u8]) -> (ManaCost, u32) {
        let mut cost = self.plain();
        cost.generic = sum([cost.generic, self.x.saturating_mul(x)]);
        let mut life = 0;
        for (place, symbol) in self.either.iter().enumerate() {
            let way = usize::from(chosen.get(place).copied().unwrap_or(0));
            match symbol.ways().nth(way).or_else(|| symbol.ways().next()) {
                Some(Way::Kind(kind)) => cost.named.add(&Mana::one(kind)),
                Some(Way::Generic(generic)) => cost.generic = sum([cost.generic, generic]),
                Some(Way::Life) => life = sum([life, PHYREXIAN_LIFE]),
                None => {}
            }
        }
        (cost, life)
    }

    /// Every way to settle the symbols that can be paid more than one way, as the place of
    /// each symbol's way, the all-first way first and the first symbol's way changing
    /// fastest. Past [`MAX_WAYS`] ways, the later symbols are paid their first way.
    pub fn ways(&self) -> impl DoubleEndedIterator<Item = Vec<u8>> + use<> {
        let mut radices = Vec::new();
        let mut total = 1;
        for symbol in &self.either {
            let ways = symbol.count_ways().max(1);
            if total * ways > MAX_WAYS {
                break;
            }
            total *= ways;
            radices.push(ways);
        }
        (0..total).map(move |mut number| {
            let digits = radices.iter().map(|radix| {
                let digit = number % radix;
                number /= radix;
                u8::try_from(digit).unwrap_or(u8::MAX)
            });
            digits.collect()
        })
    }

    /// This cost and another together, each amount held at `u32::MAX` rather than
    /// overflowing: the engine adds costs as effects raise them, and a cost that large is
    /// already more than any pool pays.
    pub fn plus(&self, other: &ManaCost) -> ManaCost {
        let mut both = self.clone();
        both.generic = sum([self.generic, other.generic]);
        both.named.add(&other.named);
        both.snow = sum([self.snow, other.snow]);
        both.x = sum([self.x, other.x]);
        both.either.extend(&other.either);
        both
    }

    /// This cost paid a number of times over, each amount held at `u32::MAX` as
    /// [`ManaCost::plus`] holds it.
    pub fn times(&self, times: u32) -> ManaCost {
        let count = usize::try_from(times).unwrap_or(usize::MAX);
        ManaCost {
            generic: self.generic.saturating_mul(times),
            named: Mana(self.named.0.map(|count| count.saturating_mul(times))),
            snow: self.snow.saturating_mul(times),
            x: self.x.saturating_mul(times),
            either: self.either.repeat(count),
        }
    }

    /// This cost made cheaper by another: each named kind and the generic part are
    /// reduced, none below nothing.
    pub fn less(&self, other: &ManaCost) -> ManaCost {
        let mut left = self.clone();
        left.generic = left.generic.saturating_sub(other.generic);
        for (have, fewer) in left.named.0.iter_mut().zip(other.named.0) {
            *have = have.saturating_sub(fewer);
        }
        left
    }

    /// The names of the colours the cost's symbols hold.
    pub fn colours(&self) -> Vec<Word> {
        let mut held = self.named;
        for symbol in &self.either {
            symbol.kinds().for_each(|kind| held.add(&Mana::one(kind)));
        }
        let coloured = COLOURS.iter().zip(held.0).filter(|(_, count)| *count > 0);
        coloured.map(|(name, _)| Word::new(name)).collect()
    }
}

/// A cost written as symbols: each `{X}`, the generic mana, each symbol that can be paid
/// more than one way, each snow symbol, and each named kind in the order of [`KINDS`]. A
/// cost of nothing is written as nothing.
impl fmt::Display for ManaCost {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for _ in 0..self.x {
            f.write_str("{X}")?;
        }
        if self.generic > 0 {
            write!(f, "{{{}}}", self.generic)?;
        }
        for symbol in &self.either {
            let generic = (symbol.generic > 0).then(|| symbol.generic.to_string());
            let kinds = symbol.kinds().map(|kind| KINDS[kind].to_string());
            let life = symbol.life.then(|| "P".to_owned());
            let parts: Vec<String> = generic.into_iter().chain(kinds).chain(life).collect();
            write!(f, "{{{}}}", parts.join("/"))?;
        }
        for _ in 0..self.snow {
            f.write_str("{S}")?;
        }
        for (letter, count) in KINDS.iter().zip(self.named.0) {
            for _ in 0..count {
                write!(f, "{{{letter}}}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cost(text: &str) -> ManaCost {
        ManaCost::parse(text).unwrap()
    }

    fn pool(mana: [u32; 6]) -> Pool {
        Pool {
            mana: Mana(mana),
            snow: Mana::default(),
        }
    }

    #[test]
    fn a_cost_is_read_from_its_symbols() {
        let read = cost("{2}{G}{G}");
        assert_eq!((read.generic, read.named.0[4], read.value()), (2, 2, 4));
        assert_eq!(cost("").value(), 0);
        assert_eq!(read.colours(), ["green"]);
    }

    #[test]
    fn x_hybrid_phyrexian_and_snow_symbols_are_read_and_valued() {
        let read = cost("{X}{X}{W/U}{2/B}{G/P}{S}");
        assert_eq!((read.x, read.snow, read.either.len()), (2, 1, 3));
        // Off the stack X is 0; a symbol paid more than one way counts as its larger way.
        assert_eq!((read.value(), read.value_with(3)), (5, 11));
        assert_eq!(read.colours(), ["white", "blue", "black", "green"]);
        let (first, life) = read.settled(1, &[0, 0, 0]);
        assert_eq!((first, life), (cost("{2}{W}{B}{G}{S}"), 0));
        let (second, life) = read.settled(0, &[1, 1, 1]);
        assert_eq!((second, life), (cost("{2}{U}{S}"), 2));
        assert_eq!(read.ways().count(), 8);
    }

    #[test]
    fn the_engine_reads_every_cost_the_core_reads_as_the_core_reads_it() {
        assert_eq!(cost("2ww"), cost("{2}{W}{W}"));
        assert_eq!(cost(" {1} r {g/w} "), cost("{1}{R}{G/W}"));
        // A three-part Phyrexian symbol is paid by either kind or by life.
        let three = cost("{W/U/P}");
        let ways: Vec<Vec<u8>> = three.ways().collect();
        assert_eq!(ways, [[0], [1], [2]]);
        assert_eq!(three.settled(0, &[1]), (cost("{U}"), 0));
        assert_eq!(
            three.settled(0, &[2]),
            (ManaCost::default(), PHYREXIAN_LIFE)
        );
        // Any number of generic mana may pay for a kind, and the symbol is worth the number.
        let three_or_green = cost("{3/G}");
        assert_eq!(three_or_green.value(), 3);
        assert_eq!(three_or_green.settled(0, &[1]).0, cost("{3}"));
        // A symbol's ways are its kinds in the order written, then generic mana, then life.
        let either = cost("{G/W}").either[0];
        let ways: Vec<Way> = either.ways().collect();
        assert_eq!(ways, [Way::Kind(4), Way::Kind(0)]);
    }

    #[test]
    fn what_the_core_refuses_the_engine_refuses() {
        for written in ["{Q}{R}", "{W/W}", "{2/P}", "{1}{R", "{S/G}", "1/2"] {
            assert!(ManaCost::parse(written).is_err(), "{written}");
        }
        let refused = ManaCost::parse("{W/W}").unwrap_err();
        assert_eq!(refused, "{W/W} is not a mana symbol");
        assert!(Mana::parse("{1}").is_err());
        assert!(Mana::parse("{X}").is_err());
        assert!(Mana::parse("{S}").is_err());
        assert_eq!(Mana::parse("{C}{c}").unwrap(), Mana::colourless(2));
    }

    #[test]
    fn generic_mana_past_the_largest_printed_is_refused() {
        // Gleemax's cost.
        assert_eq!(cost("{1000000}").generic, MAX_GENERIC);
        for written in [
            "{1000000}{1}",
            "{1000001}",
            "1000001",
            "{2147483648}",
            "{4294967295}{1}",
            "{99999999999999999999}",
            "{1000001/W}",
        ] {
            assert!(ManaCost::parse(written).is_err(), "{written}");
        }
    }

    #[test]
    fn ways_past_the_most_tried_pay_the_later_symbols_their_first_way() {
        assert_eq!(cost(&"{W/U}".repeat(9)).ways().count(), MAX_WAYS);
        assert_eq!(cost(&"{W/U/P}".repeat(6)).ways().count(), 243);
        let first = cost(&"{W/U}".repeat(9)).ways().next().unwrap();
        assert_eq!(first, [0; 8]);
    }

    #[test]
    fn sums_too_large_to_hold_saturate() {
        let huge = ManaCost {
            generic: 2_147_483_648,
            x: u32::MAX,
            ..cost("{W}{2/U}")
        };
        assert_eq!(huge.plus(&huge).generic, u32::MAX);
        assert_eq!(huge.value_with(2), u32::MAX);
        assert_eq!(huge.settled(2, &[1]).0.generic, u32::MAX);
    }

    #[test]
    fn a_pool_pays_named_kinds_with_their_own_and_generic_with_colourless_first() {
        let held = pool([0, 0, 0, 1, 2, 1]);
        assert_eq!(held.pays(&cost("{1}{G}")), Some(pool([0, 0, 0, 1, 1, 0])));
        assert_eq!(held.pays(&cost("{2}{R}")), Some(pool([0, 0, 0, 0, 1, 0])));
        assert_eq!(held.pays(&cost("{U}")), None);
        assert_eq!(held.pays(&cost("{5}")), None);
        // Colourless is a kind of its own: coloured mana does not pay for it.
        assert_eq!(pool([0, 0, 0, 2, 0, 0]).pays(&cost("{C}")), None);
    }

    #[test]
    fn the_payer_chooses_which_mana_pays_the_generic_part() {
        let held = pool([1, 0, 0, 1, 0, 0]);
        // The kinds offered are white and red, in that order; the second is red.
        let left = held.pay(&cost("{1}"), &mut |kinds| {
            assert_eq!(kinds, [0, 3]);
            1
        });
        assert_eq!(left, Some(pool([1, 0, 0, 0, 0, 0])));
    }

    #[test]
    fn snow_mana_pays_a_snow_symbol_and_other_mana_does_not() {
        let mut held = pool([0, 0, 0, 0, 1, 0]);
        assert_eq!(held.pays(&cost("{S}")), None);
        held.add(&Mana::one(4), true);
        let left = held.pays(&cost("{S}{G}")).unwrap();
        assert_eq!((left.total(), left.snow.total()), (0, 0));
        // Mana that is not snow is spent first where either would do.
        let left = held.pays(&cost("{G}")).unwrap();
        assert_eq!((left.total(), left.snow.total()), (1, 1));
    }

    #[test]
    fn costs_add_and_reduce() {
        assert_eq!(cost("{1}{W}").plus(&cost("{1}")), cost("{2}{W}"));
        assert_eq!(cost("{1}{W}").less(&cost("{3}")), cost("{W}"));
        assert_eq!(cost("{1}{W/P}").times(3), cost("{3}{W/P}{W/P}{W/P}"));
    }

    #[test]
    fn a_cost_is_written_as_symbols_that_read_back_as_it() {
        for written in [
            "{X}{2}{W/U}{2/B}{G/P}{W/U/P}{3/G}{S}{W}{W}{C}",
            "{1000000}",
            "",
        ] {
            assert_eq!(cost(written).to_string(), written);
        }
    }

    #[test]
    fn symbols_are_read_once_and_written_back_as_they_were_written() {
        let read: Symbols<ManaCost> = serde_json::from_str(r#""{G}{1}""#).unwrap();
        assert_eq!((read.text(), &*read), ("{G}{1}", &cost("{1}{G}")));
        assert_eq!(serde_json::to_string(&read).unwrap(), r#""{G}{1}""#);
        let short: Symbols<ManaCost> = serde_json::from_str(r#""1g""#).unwrap();
        assert_eq!((short.text(), &*short), ("1g", &cost("{1}{G}")));
        let any: Symbols<Made> = serde_json::from_str(r#""{any}""#).unwrap();
        assert_eq!(*any, Made::AnyColour);
        assert!(serde_json::from_str::<Symbols<Made>>(r#""{1}""#).is_err());
        assert!(serde_json::from_str::<Symbols<ManaCost>>(r#""{Q}""#).is_err());
    }

    #[test]
    fn a_game_offers_the_colours_its_pool_holds() {
        let magic = Resources {
            kinds: &KINDS,
            given_up: None,
        };
        assert_eq!(magic.colours().collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        let colourless = Resources {
            kinds: &['C'],
            given_up: None,
        };
        assert_eq!(colourless.colours().count(), 0);
    }
}
