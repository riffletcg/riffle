//! Mana: the kinds, a pool of it, and a cost paid from a pool.
//!
//! A cost is read from symbols in braces. A number is generic mana and a letter names a
//! kind. `{X}` is an amount the player chooses, `{S}` is one mana from a snow source,
//! `{W/U}` is one mana of either kind, `{2/W}` is two generic mana or one of the kind, and
//! `{W/P}` is one mana of the kind or 2 life. A cost with symbols that can be paid in more
//! than one way is settled, each symbol one way, before it is paid.

/// The kinds of mana, in the order every amount is kept: the five colours, then colourless.
pub const KINDS: [char; 6] = ['W', 'U', 'B', 'R', 'G', 'C'];
/// The kinds that are colours, by their names in a behaviour.
pub const COLOURS: [&str; 5] = ["white", "blue", "black", "red", "green"];
const COLOURLESS: usize = 5;
/// The life paid in place of one Phyrexian mana.
pub const PHYREXIAN_LIFE: u32 = 2;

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

/// One symbol of a cost that can be paid in two ways. The first way is the first named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Either {
    /// One mana of either kind.
    Hybrid(usize, usize),
    /// One mana of the kind, or two generic mana.
    Twobrid(usize),
    /// One mana of the kind, or 2 life.
    Phyrexian(usize),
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

/// The place of a kind's letter in [`KINDS`].
pub fn kind(letter: char) -> Option<usize> {
    KINDS.iter().position(|known| *known == letter)
}

/// The symbols between braces in a cost or in mana to add: `{2}{G}` gives `2` and `G`, and
/// then `None` if what is left is not in braces.
fn symbols(text: &str) -> impl Iterator<Item = Option<&str>> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let left = rest.filter(|left| !left.is_empty())?;
        let inside = left.strip_prefix('{').and_then(|open| open.split_once('}'));
        rest = inside.map(|(_, after)| after);
        Some(inside.map(|(symbol, _)| symbol))
    })
}

impl Mana {
    /// Read mana of named kinds, such as `{G}` or `{C}{C}`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let cost = ManaCost::parse(text)?;
        if cost == cost.plain() && cost.generic == 0 {
            Ok(cost.named)
        } else {
            Err(format!("{text} names mana that is not of one kind"))
        }
    }

    /// An amount of colourless mana.
    pub fn colourless(amount: u32) -> Self {
        let mut made = Self::default();
        made.0[COLOURLESS] = amount;
        made
    }

    /// One mana of a kind.
    pub fn one(kind: usize) -> Self {
        let mut made = Self::default();
        made.0[kind] = 1;
        made
    }

    pub fn total(&self) -> u32 {
        self.0.iter().sum()
    }

    pub fn add(&mut self, other: &Mana) {
        for (have, more) in self.0.iter_mut().zip(other.0) {
            *have += more;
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
    /// Read a cost written as symbols in braces.
    pub fn parse(text: &str) -> Result<Self, String> {
        if symbols(text).any(|symbol| symbol.is_none()) {
            return Err(format!("{text} is not mana symbols"));
        }
        let mut cost = Self::default();
        for symbol in symbols(text).flatten() {
            let unknown = || format!("{{{symbol}}} is not a mana symbol the engine knows");
            let letter = |part: &str| {
                let mut letters = part.chars();
                letters
                    .next()
                    .filter(|_| letters.next().is_none())
                    .and_then(kind)
            };
            match (
                symbol.parse::<u32>(),
                letter(symbol),
                symbol.split_once('/'),
            ) {
                (Ok(number), ..) => cost.generic += number,
                (_, Some(at), _) => cost.named.0[at] += 1,
                (_, _, Some((first, second))) => {
                    let either = match (letter(first), letter(second), first, second) {
                        (Some(one), Some(other), ..) => Either::Hybrid(one, other),
                        (None, Some(one), "2", _) => Either::Twobrid(one),
                        (Some(one), None, _, "P") => Either::Phyrexian(one),
                        _ => return Err(unknown()),
                    };
                    cost.either.push(either);
                }
                _ if symbol == "X" => cost.x += 1,
                _ if symbol == "S" => cost.snow += 1,
                _ => return Err(unknown()),
            }
        }
        Ok(cost)
    }

    /// The mana value, with each `{X}` counted as `x`: a symbol that can be paid two ways
    /// counts as its larger way, and a Phyrexian symbol as one.
    pub fn value_with(&self, x: u32) -> u32 {
        let either: u32 = self
            .either
            .iter()
            .map(|symbol| {
                if matches!(symbol, Either::Twobrid(_)) {
                    2
                } else {
                    1
                }
            })
            .sum();
        self.generic + self.named.total() + self.snow + either + self.x * x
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

    /// The cost with X chosen and each two-way symbol paid one way, the first way where
    /// `first` says so; and the life the Phyrexian symbols paid with life come to.
    pub fn settled(&self, x: u32, first: &[bool]) -> (ManaCost, u32) {
        let mut cost = self.plain();
        cost.generic += self.x * x;
        let mut life = 0;
        for (place, symbol) in self.either.iter().enumerate() {
            let first = first.get(place).copied().unwrap_or(true);
            match (*symbol, first) {
                (
                    Either::Hybrid(kind, _) | Either::Twobrid(kind) | Either::Phyrexian(kind),
                    true,
                )
                | (Either::Hybrid(_, kind), false) => cost.named.0[kind] += 1,
                (Either::Twobrid(_), false) => cost.generic += 2,
                (Either::Phyrexian(_), false) => life += PHYREXIAN_LIFE,
            }
        }
        (cost, life)
    }

    /// Every way to settle the two-way symbols, the all-first way first.
    pub fn ways(&self) -> Vec<Vec<bool>> {
        let count = self.either.len().min(8);
        let all = 0..1u32 << count;
        all.map(|bits| (0..count).map(|place| bits >> place & 1 == 0).collect())
            .collect()
    }

    pub fn plus(&self, other: &ManaCost) -> ManaCost {
        let mut sum = self.clone();
        sum.generic += other.generic;
        sum.named.add(&other.named);
        sum.snow += other.snow;
        sum.x += other.x;
        sum.either.extend(&other.either);
        sum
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
    pub fn colours(&self) -> Vec<String> {
        let mut held = self.named;
        for symbol in &self.either {
            match *symbol {
                Either::Hybrid(one, other) => {
                    held.0[one] += 1;
                    held.0[other] += 1;
                }
                Either::Twobrid(one) | Either::Phyrexian(one) => held.0[one] += 1,
            }
        }
        let coloured = COLOURS.iter().zip(held.0).filter(|(_, count)| *count > 0);
        coloured.map(|(name, _)| (*name).to_owned()).collect()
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
        // Off the stack X is 0; a two-way symbol counts as its larger way.
        assert_eq!((read.value(), read.value_with(3)), (5, 11));
        assert_eq!(read.colours(), ["white", "blue", "black", "green"]);
        let (first, life) = read.settled(1, &[true, true, true]);
        assert_eq!((first, life), (cost("{2}{W}{B}{G}{S}"), 0));
        let (second, life) = read.settled(0, &[false, false, false]);
        assert_eq!((second, life), (cost("{2}{U}{S}"), 2));
        assert_eq!(read.ways().len(), 8);
    }

    #[test]
    fn a_symbol_the_engine_does_not_know_is_refused() {
        assert!(ManaCost::parse("{Q}{R}").is_err());
        assert!(ManaCost::parse("{W/U/P}").is_err());
        assert!(ManaCost::parse("2G").is_err());
        assert!(Mana::parse("{1}").is_err());
        assert!(Mana::parse("{X}").is_err());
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
    }
}
