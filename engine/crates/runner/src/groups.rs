//! Groups of cards, each named and given as a search expression. A card holds its groups
//! as one bit to a group, in the order of the groups' names, so a group is counted with a
//! shift and a mask.

use std::collections::BTreeMap;

use riffle_engine::Problem;
use serde_json::json;

use crate::catalog::{Catalog, search};

/// The most groups an experiment may name: one to each bit of a card's groups.
pub const MOST: usize = u32::BITS as usize;

/// Whether a card's groups hold this group.
pub(crate) fn has(groups: u32, group: usize) -> bool {
    groups >> group & 1 == 1
}

/// How many of these cards are in a group.
pub(crate) fn held(cards: &[u32], group: usize) -> u32 {
    let count = cards.iter().filter(|card| has(**card, group)).count();
    riffle_engine::saturate(count)
}

/// For each item, the named groups the catalog's row of it matches.
pub(crate) fn memberships(
    game: &str,
    groups: &BTreeMap<String, String>,
    items: &[&str],
    catalog: &Catalog,
) -> Result<Vec<u32>, Problem> {
    if groups.is_empty() || groups.len() > MOST {
        let params = [("groups", json!(groups.len())), ("most", json!(MOST))];
        return Err(Problem::new("run.groups_invalid", &params));
    }
    let mut memberships = vec![0u32; items.len()];
    for (bit, expression) in groups.values().enumerate() {
        let query = search(game, expression)?;
        for (item, groups) in items.iter().zip(&mut memberships) {
            if query.matches(catalog.row(item)?) {
                *groups |= 1 << bit;
            }
        }
    }
    Ok(memberships)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_counted_in_each_group_it_holds() {
        let cards = [0b01, 0b11, 0b10, 0b00];
        assert_eq!(
            (held(&cards, 0), held(&cards, 1), held(&cards, 2)),
            (2, 2, 0)
        );
        assert!(has(1 << (MOST - 1), MOST - 1));
    }
}
