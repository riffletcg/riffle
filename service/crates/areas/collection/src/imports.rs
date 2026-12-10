//! Matching the rows of a file a person is importing against the catalog.
//!
//! The device reads the file and sends its rows; the service says which item each names in
//! the current release, which name more than one, and which name none. Nothing is kept here:
//! the person checks the report, and their device makes the lots, the transaction that counts
//! them, and the import and its rows, which it syncs as it does every other kind.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::request::{Body, bounded};
use riffle_service_kernel::{Actor, Problem, Result};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::Collection;

/// The most rows one request may send.
pub const MOST_ROWS: usize = 5000;

/// The most letters a row's name, or the game's, has.
const MOST_NAME: usize = 200;

/// The rows of a file being imported.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ToImport {
    /// The game the file is of, as the catalog names it.
    #[schema(max_length = 200)]
    pub game: String,
    /// The file's rows, five thousand at most.
    #[schema(max_items = 5000)]
    pub rows: Vec<Imported>,
}

/// One row of a file, as the device read it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Imported {
    /// The name the row gives, in any language the release holds.
    #[schema(max_length = 200)]
    pub name: String,
    /// How many copies the row counts.
    pub quantity: u32,
}

/// What a row matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Match {
    /// One item.
    Matched,
    /// More than one item: the person chooses.
    Ambiguous,
    /// No item of the release.
    Unmatched,
}

/// A row and what it matched.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Matched {
    /// The row as it was sent.
    pub row: Imported,
    /// Whether its name is one item, several, or none.
    #[serde(rename = "match")]
    pub matched: Match,
    /// The items the row's name is, in the order of their ids.
    pub item_ids: Vec<String>,
}

/// The report on a file's rows, with how many of each kind there were.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Report {
    /// The release the rows were matched against.
    pub release: String,
    /// How many rows matched one item.
    pub matched: usize,
    /// How many rows matched more than one.
    pub ambiguous: usize,
    /// How many rows matched none.
    pub unmatched: usize,
    /// Each row, in the file's order, with what it matched.
    pub rows: Vec<Matched>,
}

/// Match a file's rows against the current release by their names, in any language the
/// release holds.
#[utoipa::path(
    post,
    path = "/imports",
    tag = "collection",
    request_body = ToImport,
    responses((status = 200, body = Report))
)]
pub(crate) async fn match_rows(
    State(area): State<Collection>,
    _actor: Actor,
    Body(file): Body<ToImport>,
) -> Result<Json<Report>> {
    if file.rows.len() > MOST_ROWS {
        return Err(
            Problem::invalid("collection.import_too_large", "The file has too many rows.")
                .with("most", MOST_ROWS),
        );
    }
    bounded("game", &file.game, MOST_NAME)?;
    for row in &file.rows {
        bounded("name", &row.name, MOST_NAME)?;
    }
    let catalog = &area.inner.catalog;
    let release = catalog.served(&riffle_service_catalog::SEARCH).await?;
    let folded: Vec<String> = file
        .rows
        .iter()
        .map(|row| riffle_core_names::fold(&row.name))
        .collect();
    let named = catalog.items_named_each(&file.game, &folded).await?;
    let mut rows = Vec::with_capacity(file.rows.len());
    for (row, folded) in file.rows.into_iter().zip(&folded) {
        let item_ids = named.get(folded).cloned().unwrap_or_default();
        let matched = match item_ids.len() {
            0 => Match::Unmatched,
            1 => Match::Matched,
            _ => Match::Ambiguous,
        };
        rows.push(Matched {
            row,
            matched,
            item_ids,
        });
    }
    let count = |kind| rows.iter().filter(|row| row.matched == kind).count();
    Ok(Json(Report {
        release,
        matched: count(Match::Matched),
        ambiguous: count(Match::Ambiguous),
        unmatched: count(Match::Unmatched),
        rows,
    }))
}
