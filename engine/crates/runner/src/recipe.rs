//! A cube and its pack recipe, read for the engine to deal by.
//!
//! The cube is the experiment's list: each card of its main section is one card of the
//! cube, and the cube's items are numbered in the order the list first names them. The
//! recipe is the `packs` part of a format document, which the engine reads
//! ([`Recipe::read`]): a sheet's `where` expression is matched here against the catalog's
//! row of each item of the cube.
//!
//! Only the `packs` part of the document is acted on. The list is not checked against the
//! format's sections, pool, or limits.

use riffle_core_lists::format;
use riffle_engine::Problem;
use riffle_engine::draft::Recipe;
use serde::Serialize;
use serde_json::json;

use crate::catalog::{Catalog, search};
use crate::definition::Experiment;
use crate::record::sha256;

/// The format document a recipe was read from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReadFormat {
    pub format: String,
    pub version: String,
    pub sha256: String,
}

pub(crate) struct Cube {
    /// The id of each item of the cube, by its number.
    pub items: Vec<String>,
    pub recipe: Recipe,
    pub format: ReadFormat,
}

/// Read the recipe of a format document for the cube whose cards `deck` lists.
pub(crate) fn read(
    experiment: &Experiment,
    document: &str,
    deck: &[(String, u32)],
    catalog: &Catalog,
) -> Result<Cube, Problem> {
    let read = format::read(document).map_err(|problem| {
        let path = Some(problem.path.as_str()).filter(|path| !path.is_empty());
        let params = [
            ("path", json!(path.unwrap_or("/"))),
            ("code", json!(problem.code)),
        ];
        Problem::new("run.format_invalid", &params)
    })?;
    let format = read.format;
    if format.game != experiment.game {
        let params = [
            ("format", json!(format.format)),
            ("game", json!(format.game)),
            ("plays", json!(experiment.game)),
        ];
        return Err(Problem::new("run.format_game", &params));
    }
    if experiment
        .format
        .as_ref()
        .is_some_and(|named| *named != format.format)
    {
        let params = [
            ("named", json!(experiment.format)),
            ("format", json!(format.format)),
        ];
        return Err(Problem::new("run.format_mismatch", &params));
    }
    let packs = format
        .packs
        .ok_or_else(|| Problem::new("run.recipe_missing", &[("format", json!(format.format))]))?;

    let mut cube: Vec<(&str, u32)> = Vec::new();
    for (item, count) in deck {
        match cube.iter_mut().find(|(known, _)| known == item) {
            Some((_, copies)) => *copies += count,
            None => cube.push((item, *count)),
        }
    }
    let searched = |_: &str, expression: &str| {
        let query = search(&format.game, expression)?;
        (cube.iter())
            .map(|(item, _)| Ok(query.matches(catalog.row(item)?)))
            .collect()
    };
    let recipe = Recipe::read(&packs, &cube, searched)?;
    Ok(Cube {
        items: cube.iter().map(|(item, _)| (*item).to_owned()).collect(),
        recipe,
        format: ReadFormat {
            format: format.format,
            version: format.version,
            sha256: sha256(document.as_bytes()),
        },
    })
}
