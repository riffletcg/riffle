//! What a list needs that the engine lacks: each card of the list with the status of its
//! behaviour, read from a behaviours release's manifest, so that what the engine cannot
//! play is known before anything is played.

use riffle_core_api::{NameRow, ProductRow};
use riffle_engine::Problem;
use riffle_engine::language::Status;
use riffle_engine_mtg::{Built, Manifest};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A catalog release, by its name, version, and manifest's digest, with the tables a list
/// is matched against.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub dataset: String,
    pub version: String,
    pub manifest_sha256: String,
    pub names: Vec<NameRow>,
    #[serde(default)]
    pub products: Vec<ProductRow>,
}

/// Each card of a list, with how far its behaviour is trusted.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Coverage {
    pub cards: Vec<Card>,
    /// The lowest status of any card: none when a card has no behaviour or matched no item.
    pub lowest: Option<Status>,
    /// Whether every card has a behaviour, so that a game can be played with the list.
    pub playable: bool,
    /// What the core found wrong with the list's lines, by its codes.
    pub problems: Vec<riffle_core_api::Problem>,
}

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

/// The coverage of a list from a behaviours release's manifest, which must have been built
/// from the catalog release given.
pub fn coverage(
    game: &str,
    list: &str,
    catalog: &Catalog,
    manifest: &Manifest,
) -> Result<Coverage, Problem> {
    let release = Built {
        dataset: catalog.dataset.clone(),
        version: catalog.version.clone(),
        manifest_sha256: catalog.manifest_sha256.clone(),
    };
    if manifest.built_from != release || manifest.game != game {
        let params = [
            ("built_from", json!(manifest.built_from)),
            ("catalog", json!(release)),
            ("game", json!(game)),
        ];
        return Err(Problem::new("engine.release_mismatch", &params));
    }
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
    let lowest = cards.iter().map(|card| card.status).min().flatten();
    Ok(Coverage {
        playable: !cards.is_empty() && cards.iter().all(|card| card.status.is_some()),
        lowest,
        cards,
        problems: resolved.problems,
    })
}
