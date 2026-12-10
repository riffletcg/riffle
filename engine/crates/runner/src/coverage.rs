//! What a list needs that the engine lacks: each card of the list with the status of its
//! behaviour, read from a behaviours release's manifest, so that what the engine cannot
//! play is known before anything is played; and what a run would refuse the list for.

use riffle_engine::Problem;
use riffle_engine::language::Status;
use riffle_engine::library::Manifest;
use serde::Serialize;

use crate::catalog::{Catalog, built_from};
use crate::list::{heroes, list_empty};

/// Each card of a list, with how far its behaviour is trusted.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Coverage {
    pub cards: Vec<Card>,
    /// The lowest status of any card: none when a card has no behaviour or matched no item.
    pub lowest: Option<Status>,
    /// Whether a game can be played with the list: every card has a behaviour, and no run
    /// would refuse its deck.
    pub playable: bool,
    /// What the core found wrong with the list's lines, by its codes.
    pub list_problems: Vec<riffle_core_api::Problem>,
    /// What a run would refuse the list's deck for, whatever its cards' behaviours: that it
    /// has no main deck, or, in a game with a hero such as Flesh and Blood, not exactly
    /// one hero.
    pub refusals: Vec<Problem>,
}

/// One line of a list, with its item and its behaviour's status.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Card {
    pub line: u32,
    pub name: String,
    pub section: String,
    pub count: u32,
    /// The catalog's item, when the line matched one.
    pub item_id: Option<String>,
    /// The behaviour's status, when the item has a behaviour.
    pub status: Option<Status>,
}

/// The coverage of a list of the manifest's game from a behaviours release's manifest,
/// which must have been built from the catalog release the catalog names.
pub fn coverage(list: &str, catalog: &Catalog, manifest: &Manifest) -> Result<Coverage, Problem> {
    built_from(manifest, &catalog.release()?)?;
    let game = manifest.game.as_str();
    let read = riffle_core_lists::parse(game, list);
    let resolved = riffle_core_lists::resolve(&read, &catalog.names, &catalog.products, None);
    let cards: Vec<Card> = (resolved.entries.into_iter())
        .map(|found| Card {
            status: (found.item_id.as_ref()).and_then(|item| manifest.items.get(item).copied()),
            line: found.entry.line,
            name: found.entry.name,
            section: found.entry.section,
            count: found.entry.count,
            item_id: found.item_id,
        })
        .collect();
    let sections = || cards.iter().map(|card| (card.section.as_str(), card.count));
    let led = crate::played(game).and_then(|played| heroes(&played, sections()));
    let refusals: Vec<Problem> = [list_empty(sections()), led]
        .into_iter()
        .flatten()
        .collect();
    Ok(Coverage {
        playable: refusals.is_empty() && cards.iter().all(|card| card.status.is_some()),
        lowest: cards.iter().map(|card| card.status).min().flatten(),
        cards,
        list_problems: resolved.problems,
        refusals,
    })
}
