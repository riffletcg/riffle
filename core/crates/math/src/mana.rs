//! Magic's mana costs as they are written, read into the cost [`castable`](crate::castable)
//! takes.
//!
//! A cost is written as symbols in braces, `{2}{W}{U/P}`, or as a short form without them,
//! `2WW`. A number is generic mana. `W`, `U`, `B`, `R`, and `G` are the colours, `C` is
//! colourless mana, and `S` is mana from a snow source; each is a kind a source makes. `X`
//! is an amount the player chooses, counted apart. Parts joined by slashes make a symbol that
//! can be paid in more than one way: `{W/U}` by either colour, `{2/W}` by two generic mana or
//! the colour, and `{W/P}` or `{W/U/P}` by a colour or two life. Letters may be in either
//! case, and spaces between symbols are ignored.

use std::collections::HashMap;

use riffle_core_api::{Code, Cost, Hybrid, ManaCost, Problem, Stamp};

/// The kinds of mana a source makes and a cost names, by their letters: the five colours,
/// then colourless. A symbol may name one alone or as a part of a hybrid symbol.
pub const MANA_KINDS: [char; 6] = ['W', 'U', 'B', 'R', 'G', 'C'];
/// The letter for mana from a snow source, which a symbol may name alone but never as a part
/// of a hybrid symbol.
pub const SNOW: char = 'S';

/// What a cost is read into as its symbols are read.
#[derive(Default)]
struct Reading {
    kinds: HashMap<String, u32>,
    generic: u32,
    hybrid: Vec<Hybrid>,
    x: u32,
}

impl Reading {
    /// Read one symbol, written without its braces. Gives false when it is no symbol.
    fn symbol(&mut self, written: &str) -> bool {
        let parts: Vec<String> = written
            .split('/')
            .map(|part| part.trim().to_uppercase())
            .collect();
        match parts.as_slice() {
            [one] => self.alone(one),
            parts => self.hybrid(parts),
        }
    }

    fn alone(&mut self, part: &str) -> bool {
        if let Some(number) = generic(part) {
            self.generic = self.generic.saturating_add(number);
        } else if part == "X" {
            self.x = self.x.saturating_add(1);
        } else if letter(part).is_some_and(|kind| kind == SNOW || MANA_KINDS.contains(&kind)) {
            *self.kinds.entry(part.to_owned()).or_default() += 1;
        } else {
            return false;
        }
        true
    }

    /// Read the parts of a symbol joined by slashes: kinds, each once, and at most one
    /// number above zero and one `P`. A symbol needs a kind.
    fn hybrid(&mut self, parts: &[String]) -> bool {
        let mut symbol = Hybrid {
            kinds: Vec::new(),
            generic: 0,
            life: false,
        };
        for part in parts {
            match generic(part) {
                Some(number) if number > 0 && symbol.generic == 0 => symbol.generic = number,
                None if part == "P" && !symbol.life => symbol.life = true,
                None if letter(part).is_some_and(|kind| MANA_KINDS.contains(&kind))
                    && !symbol.kinds.contains(part) =>
                {
                    symbol.kinds.push(part.clone());
                }
                _ => return false,
            }
        }
        if symbol.kinds.is_empty() {
            return false;
        }
        self.hybrid.push(symbol);
        true
    }
}

/// A run of digits as a number of generic mana; a number past the largest a `u32` holds is
/// that largest.
fn generic(part: &str) -> Option<u32> {
    (!part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| part.parse().unwrap_or(u32::MAX))
}

/// The letter a part of a symbol is, when it is one letter.
fn letter(part: &str) -> Option<char> {
    let mut letters = part.chars();
    letters.next().filter(|_| letters.next().is_none())
}

/// Read a mana cost as it is written. Every symbol that cannot be read is a problem, and a
/// cost with one has no value.
pub fn mana_cost(text: &str) -> ManaCost {
    let mut reading = Reading::default();
    let mut unread = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let (written, symbol, after) = if first == '{' {
            match rest.find('}') {
                Some(end) => (&rest[..=end], &rest[1..end], &rest[end + 1..]),
                None => (rest, rest, ""),
            }
        } else if first.is_ascii_digit() {
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            (&rest[..end], &rest[..end], &rest[end..])
        } else {
            let end = first.len_utf8();
            (&rest[..end], &rest[..end], &rest[end..])
        };
        // An opening brace never closed is no symbol, whatever follows it.
        let closed = first != '{' || written.ends_with('}');
        if !(closed && reading.symbol(symbol)) {
            let params = [("symbol", written.into())];
            unread.push(Problem::new(Code::MathCostUnreadable, "", &params));
        }
        rest = after.trim_start();
    }
    let cost = unread.is_empty().then_some(Cost {
        kinds: reading.kinds,
        generic: reading.generic,
        hybrid: reading.hybrid,
    });
    ManaCost {
        stamp: Stamp::new(None),
        cost,
        x: reading.x,
        problems: unread,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Cost {
        let read = mana_cost(text);
        assert!(read.problems.is_empty(), "{text}: {:?}", read.problems);
        read.cost.unwrap()
    }

    fn kinds(pairs: &[(&str, u32)]) -> HashMap<String, u32> {
        pairs
            .iter()
            .map(|(kind, count)| ((*kind).to_owned(), *count))
            .collect()
    }

    fn hybrid(kinds: &[&str], generic: u32, life: bool) -> Hybrid {
        Hybrid {
            kinds: kinds.iter().map(|kind| (*kind).to_owned()).collect(),
            generic,
            life,
        }
    }

    #[test]
    fn braces_and_the_short_form_read_alike() {
        let cost = read("{1}{R}{R}");
        assert_eq!((cost.kinds, cost.generic), (kinds(&[("R", 2)]), 1));
        assert_eq!(read("1rr"), read("{1}{R}{R}"));
        assert_eq!(read(" {10} {c} s ").generic, 10);
        assert_eq!(read("").generic, 0);
    }

    #[test]
    fn hybrid_and_phyrexian_symbols_keep_every_way_of_paying() {
        let cost = read("{W/U}{2/b}{G/P}{R/W/P}");
        assert_eq!(
            cost.hybrid,
            [
                hybrid(&["W", "U"], 0, false),
                hybrid(&["B"], 2, false),
                hybrid(&["G"], 0, true),
                hybrid(&["R", "W"], 0, true),
            ]
        );
        assert!(cost.kinds.is_empty());
    }

    #[test]
    fn every_kind_is_named_alone_and_in_a_hybrid_symbol_but_snow_only_alone() {
        for kind in MANA_KINDS.map(String::from) {
            assert_eq!(read(&format!("{{{kind}}}")).kinds, kinds(&[(&kind, 1)]));
            assert_eq!(
                read(&format!("{{{kind}/2}}")).hybrid,
                [hybrid(&[&kind], 2, false)]
            );
        }
        assert_eq!(read(&format!("{{{SNOW}}}")).kinds, kinds(&[("S", 1)]));
        assert!(mana_cost(&format!("{{{SNOW}/W}}")).cost.is_none());
    }

    #[test]
    fn x_is_counted_apart() {
        let read = mana_cost("{X}{X}{R}");
        assert_eq!(read.x, 2);
        assert_eq!(read.cost.unwrap().kinds, kinds(&[("R", 1)]));
    }

    #[test]
    fn what_is_no_symbol_is_a_problem_for_each_symbol() {
        let read = mana_cost("{W/W}{2/P}{Q}{1/2/W}{½}{R");
        assert!(read.cost.is_none());
        let symbols: Vec<_> = read
            .problems
            .iter()
            .map(|problem| problem.params["symbol"].as_text().unwrap())
            .collect();
        assert_eq!(symbols, ["{W/W}", "{2/P}", "{Q}", "{1/2/W}", "{½}", "{R"]);
        assert_eq!(read.problems[0].code, "math.cost_unreadable");
    }
}
