//! The order a search's answer is shown in: the items whose name is the name asked for first,
//! then those whose name starts with it, then the rest, each by folded name and then by id.
//!
//! The order reads only the search and the names the core folds, so the service and every
//! device that searches on its own give one order to one search. It knows no misspellings
//! and no nicknames: a name near the one asked for, but not starting with it, is among the
//! rest.

use std::borrow::Cow;

use riffle_core_api::{NamedItem, Ordered, Stamp};
use riffle_core_names::fold;

use crate::parse::{Expr, Operand, Operator, Query};

/// Where an item stands in a search's answer, the least first: how near its name is to the
/// name asked for (0 when it is that name, 1 when it starts with it, 2 otherwise), its folded
/// name, and its id, which keeps two items of one name apart.
pub type Place<'a> = (u8, &'a str, &'a str);

impl Query {
    /// The name the search asks for, folded as names are compared: its words that ask for a
    /// name, in order, unless a word is under a negation or among alternatives. None when no
    /// word asks for a name.
    pub fn asked_name(&self) -> Option<String> {
        let parts = match &self.expr {
            Expr::And(parts) => parts.as_slice(),
            other => std::slice::from_ref(other),
        };
        let words: Vec<&str> = parts
            .iter()
            .filter_map(|part| match part {
                Expr::Term(term)
                    if term.field.column == "name"
                        && matches!(term.operator, Operator::Has | Operator::Equal) =>
                {
                    match &term.operand {
                        Operand::Text(word) => Some(word.as_str()),
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect();
        (!words.is_empty()).then(|| words.join(" "))
    }
}

/// Where an item stands in the answer to a search that asks for a name, if it asks for one,
/// given the item's own name folded and its id.
pub fn place<'a>(asked: Option<&str>, folded: &'a str, id: &'a str) -> Place<'a> {
    let nearness = match asked {
        Some(asked) if folded == asked => 0,
        Some(asked) if folded.starts_with(asked) => 1,
        _ => 2,
    };
    (nearness, folded, id)
}

/// The ids of a search's items in the order its answer shows them, given the name the search
/// asks for, folded, if it asks for one, and each item's own name.
pub fn order(asked: Option<&str>, items: &[NamedItem]) -> Ordered {
    let folded = items
        .iter()
        .map(|item| (fold(&item.name).into(), item.id.as_str()));
    Ordered {
        stamp: Stamp::default(),
        ids: sorted(asked, folded),
    }
}

/// The ids of items in the order a search's answer shows them, given the name the search asks
/// for, folded, if it asks for one, and each item's own name, folded, with its id.
pub(crate) fn sorted<'a>(
    asked: Option<&str>,
    items: impl Iterator<Item = (Cow<'a, str>, &'a str)>,
) -> Vec<String> {
    let items: Vec<(Cow<str>, &str)> = items.collect();
    let mut places: Vec<Place> = (items.iter())
        .map(|(folded, id)| place(asked, folded, id))
        .collect();
    places.sort_unstable();
    places.into_iter().map(|(_, _, id)| id.to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn asked(text: &str) -> Option<String> {
        parse("mtg", text).expect("the text reads").asked_name()
    }

    #[test]
    fn the_name_asked_for_is_the_words_that_ask_for_a_name() {
        assert_eq!(
            asked("Lightning Bolt t:instant").as_deref(),
            Some("lightning bolt")
        );
        assert_eq!(
            asked("!\"Lightning Bolt\"").as_deref(),
            Some("lightning bolt")
        );
        assert_eq!(asked("n:ring").as_deref(), Some("ring"));
        assert_eq!(asked("-bolt t:instant"), None);
        assert_eq!(asked("bolt or shock"), None);
        assert_eq!(asked("name!=bolt"), None);
        assert_eq!(asked("t:instant"), None);
        assert_eq!(asked(""), None);
    }

    #[test]
    fn the_name_asked_for_comes_first_then_names_that_start_with_it() {
        let mut places = [
            place(Some("bolt"), "lightning bolt", "a"),
            place(Some("bolt"), "bolt of lightning", "b"),
            place(Some("bolt"), "bolt", "d"),
            place(Some("bolt"), "bolt", "c"),
            place(Some("bolt"), "boltt", "e"),
        ];
        places.sort_unstable();
        let ids: Vec<&str> = places.iter().map(|(_, _, id)| *id).collect();
        assert_eq!(ids, ["c", "d", "b", "e", "a"]);
        assert_eq!(place(None, "bolt", "c"), (2, "bolt", "c"));
    }
}
