//! A list as an experiment reads it: each line matched to a catalog item, and what makes a
//! list's deck one that no run takes, whatever its cards' behaviours, which coverage says
//! before a run is asked for.

use riffle_core_api::ResolvedEntry;
use riffle_engine::{Played, Problem, Role};
use serde_json::json;

use crate::catalog::Catalog;

/// Whether a list's section is its main one, which is the deck, or a part of it.
pub(crate) fn main(section: &str) -> bool {
    section == "main" || section.starts_with("main/")
}

/// Whether a section is played beside the main one, such as Flesh and Blood's hero,
/// weapons, and equipment, which start in the arena.
pub(crate) fn beside(played: &Played, section: &str) -> bool {
    matches!(played.role(section), Some(Role::Beside | Role::Hero))
}

/// Whether a section is the hero's.
pub(crate) fn hero(played: &Played, section: &str) -> bool {
    matches!(played.role(section), Some(Role::Hero))
}

/// Whether a section holds cards outside the game, which a game deals into its sideboard
/// zone, such as a sideboard, Magic's companion, and Flesh and Blood's inventory.
pub(crate) fn outside(played: &Played, section: &str) -> bool {
    matches!(played.role(section), Some(Role::Outside))
}

/// Refuse a list with no card in its main section.
pub(crate) fn list_empty<'a>(
    mut sections: impl Iterator<Item = (&'a str, u32)>,
) -> Option<Problem> {
    let deck = sections.any(|(section, count)| main(section) && count > 0);
    (!deck).then(|| Problem::new("run.list_empty", &[]))
}

/// Refuse a list of a game with a hero unless it names exactly one.
pub(crate) fn heroes<'a>(
    played: &Played,
    sections: impl Iterator<Item = (&'a str, u32)>,
) -> Option<Problem> {
    let led = (played.sections.iter()).any(|section| matches!(section.role, Role::Hero));
    let named = sections.filter(|(section, _)| hero(played, section));
    let count: u32 = named.map(|(_, count)| count).sum();
    (led && count != 1).then(|| Problem::new("run.heroes_invalid", &[("heroes", json!(count))]))
}

/// A list's lines, each matched to the catalog's item when there is one.
pub(crate) struct List {
    lines: Vec<ResolvedEntry>,
}

impl List {
    /// Read a list of a game against a catalog, refusing one the core finds a problem in.
    pub fn read(game: &str, text: &str, catalog: &Catalog) -> Result<Self, Problem> {
        let read = riffle_core_lists::parse(game, text);
        let resolved = riffle_core_lists::resolve(&read, &catalog.names, &catalog.products, None);
        if let Some(problem) = resolved.problems.first() {
            let params = [("path", json!(problem.path)), ("code", json!(problem.code))];
            return Err(Problem::new("run.list_invalid", &params));
        }
        Ok(Self {
            lines: resolved.entries,
        })
    }

    /// Each line's section and count.
    pub fn sections(&self) -> impl Iterator<Item = (&str, u32)> {
        (self.lines.iter()).map(|line| (line.entry.section.as_str(), line.entry.count))
    }

    /// The items of the sections chosen, with their counts, in the list's order; a line that
    /// matched no item is refused.
    pub fn items(&self, chosen: impl Fn(&str) -> bool) -> Result<Vec<(String, u32)>, Problem> {
        let mut items = Vec::new();
        for line in self.lines.iter().filter(|line| chosen(&line.entry.section)) {
            let Some(item) = &line.item_id else {
                let params = [
                    ("line", json!(line.entry.line)),
                    ("name", json!(line.entry.name)),
                ];
                return Err(Problem::new("run.item_unknown", &params));
            };
            items.push((item.clone(), line.entry.count));
        }
        Ok(items)
    }
}
