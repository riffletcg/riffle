//! Matching the rows of a file a person is importing against the catalog.
//!
//! The device reads the file and sends its rows; the service says which item each names in
//! the current release, which name more than one, and which name none. Nothing is kept: the
//! person checks the report, and their device makes the lots and the transaction that
//! counts them.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::request::Body;
use riffle_service_kernel::{Actor, Problem, Result};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::Collection;

/// The most rows one request may send.
pub const MOST_ROWS: usize = 5000;

/// The rows of a file being imported.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ToImport {
    /// The game the file is of, as the catalog names it.
    pub game: String,
    pub rows: Vec<Imported>,
}

/// One row of a file, as the device read it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Imported {
    pub name: String,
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
    pub row: Imported,
    #[serde(rename = "match")]
    pub matched: Match,
    pub item_ids: Vec<String>,
}

/// The report on a file's rows, with how many of each kind there were.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Report {
    pub release: String,
    pub matched: usize,
    pub ambiguous: usize,
    pub unmatched: usize,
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
                .with("most", MOST_ROWS as u64),
        );
    }
    let catalog = &area.inner.catalog;
    let release = catalog.served(&riffle_service_catalog::SEARCH).await?;
    let mut rows = Vec::with_capacity(file.rows.len());
    for row in file.rows {
        let item_ids = catalog
            .items_named(&file.game, &riffle_core_names::fold(&row.name))
            .await?;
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
