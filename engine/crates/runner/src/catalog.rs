//! A catalog release as the engine reads it for now: one file of names and products, which
//! a list is matched against, and the rows search expressions run over.
//!
//! A catalog may name the release it was read from, by its dataset, version, and manifest's
//! digest, all three together. Coverage needs that name, since a behaviours release must
//! have been built from the catalog release it is read with. A run takes a catalog that
//! names none, and knows it by the digest of its own text: a file cannot carry its own
//! digest, so the repository's fixtures are named that way.

use riffle_core_api::{NameRow, ProductRow, Row};
use riffle_core_query::Query;
use riffle_engine::Problem;
use riffle_engine::library::{Built, Manifest};
use serde::Deserialize;
use serde_json::json;

use crate::definition;
use crate::record::sha256;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    #[serde(default)]
    dataset: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    manifest_sha256: Option<String>,
    pub names: Vec<NameRow>,
    #[serde(default)]
    pub products: Vec<ProductRow>,
    /// The rows of the items a run matches search expressions against.
    #[serde(default)]
    pub rows: Vec<Row>,
}

/// A catalog that cannot be read, with the error or the parts of its name it lacks.
fn invalid(params: &[(&'static str, serde_json::Value)]) -> Problem {
    Problem::new("run.catalog_invalid", params)
}

impl Catalog {
    /// Read a catalog from its JSON.
    pub fn read(text: &str) -> Result<Self, Problem> {
        serde_json::from_str(text).map_err(|error| invalid(&[("error", json!(error.to_string()))]))
    }

    /// The parts of the name of the release the catalog was read from.
    fn parts(&self) -> [(&'static str, &Option<String>); 3] {
        [
            ("dataset", &self.dataset),
            ("version", &self.version),
            ("manifest_sha256", &self.manifest_sha256),
        ]
    }

    /// The release the catalog names, if it names one; a name with a part missing is
    /// refused.
    pub fn named(&self) -> Result<Option<Built>, Problem> {
        match self.parts().map(|(_, part)| part.clone()) {
            [Some(dataset), Some(version), Some(manifest_sha256)] => Ok(Some(Built {
                dataset,
                version,
                manifest_sha256,
            })),
            [None, None, None] => Ok(None),
            _ => Err(self.unnamed()),
        }
    }

    /// The refusal of a catalog that does not name its release in full.
    fn unnamed(&self) -> Problem {
        let missing: Vec<&str> = (self.parts().iter())
            .filter(|(_, part)| part.is_none())
            .map(|(name, _)| *name)
            .collect();
        invalid(&[("missing", json!(missing))])
    }

    /// The release the catalog names, which coverage needs.
    pub fn release(&self) -> Result<Built, Problem> {
        self.named()?.ok_or_else(|| self.unnamed())
    }

    /// The release a run read: the one the catalog names, which must be the one the
    /// definition names; or else the definition's, named by the digest of `text`.
    pub fn read_as(&self, named: &definition::Catalog, text: &str) -> Result<Built, Problem> {
        let Some(release) = self.named()? else {
            return Ok(Built {
                dataset: named.dataset.clone(),
                version: named.version.clone(),
                manifest_sha256: sha256(text.as_bytes()),
            });
        };
        if (release.dataset.as_str(), release.version.as_str())
            != (named.dataset.as_str(), named.version.as_str())
        {
            let params = [
                (
                    "named",
                    json!({"dataset": named.dataset, "version": named.version}),
                ),
                ("catalog", json!(release)),
            ];
            return Err(Problem::new("run.catalog_mismatch", &params));
        }
        Ok(release)
    }

    /// The row search expressions are matched against for an item.
    pub(crate) fn row(&self, item: &str) -> Result<&Row, Problem> {
        let found = self.rows.iter().find(|row| row.id == item);
        found.ok_or_else(|| Problem::new("run.catalog_row_missing", &[("item_id", json!(item))]))
    }
}

/// Refuse a behaviours release unless it was built from the catalog release given.
pub fn built_from(manifest: &Manifest, catalog: &Built) -> Result<(), Problem> {
    if manifest.built_from == *catalog {
        return Ok(());
    }
    let params = [
        ("built_from", json!(manifest.built_from)),
        ("catalog", json!(catalog)),
    ];
    Err(Problem::new("run.release_mismatch", &params))
}

/// Parse a search expression.
pub(crate) fn search(game: &str, expression: &str) -> Result<Query, Problem> {
    riffle_core_query::parse(game, expression).map_err(|errors| {
        let codes: Vec<&str> = errors.iter().map(|error| error.code.as_str()).collect();
        let params = [("expression", json!(expression)), ("codes", json!(codes))];
        Problem::new("run.search_invalid", &params)
    })
}
