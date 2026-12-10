//! A behaviours release in memory: the behaviour of each item, by the item's id, and the
//! catalog release the behaviours were built from.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::language::{self, Behaviour, Document, Status};
use crate::state::Rules;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The release a behaviours release was built from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Built {
    pub dataset: String,
    pub version: String,
    pub manifest_sha256: String,
}

/// Where a build ran, in the shape a release manifest gives it: the container image by
/// digest, the threads, the system, and the code at its tag and commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub image: String,
    pub threads: u32,
    pub platform: Platform,
    pub code: Code,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lockfile_sha256: Option<String>,
    /// Each library the build used, by name, with its version.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub engines: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    pub os: String,
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    pub repository: String,
    pub tag: String,
    pub commit: String,
}

/// What a behaviours release says of itself.
///
/// A release that a build made names the build, when it ran, and where; the platform's
/// release step publishes only such a release. The behaviours kept in the repository are
/// the source a build starts from, and name none of the three.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Always `behaviours`; the game is named apart.
    pub dataset: String,
    pub game: String,
    pub language_version: String,
    pub built_from: Built,
    /// The release's version, when it is a release the platform published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The build's time and commit, as `YYYYMMDDTHHMMSSZ-<commit>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_id: Option<String>,
    /// When the build ran, in UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<Environment>,
    /// Each item's status, so that a list's coverage is known without reading every
    /// document.
    pub items: BTreeMap<String, Status>,
}

/// What the engine reads of the platform's release manifest of a behaviours release: the
/// release, the build, and the releases it was built from.
#[derive(Deserialize)]
struct Published {
    dataset: String,
    version: String,
    build_id: String,
    #[serde(default)]
    created: Option<String>,
    built_from: Vec<Source>,
    #[serde(default)]
    coverage: Option<Covers>,
}

/// A release that another was built from, as the platform's manifest names it.
#[derive(Deserialize)]
struct Source {
    dataset: String,
    version: String,
    #[serde(default)]
    manifest_sha256: Option<String>,
}

#[derive(Deserialize)]
struct Covers {
    /// The games the release holds behaviours for, each with its shares by status.
    #[serde(default)]
    behaviours: Option<BTreeMap<String, Value>>,
}

#[derive(Clone, Debug)]
pub struct Library {
    pub manifest: Manifest,
    documents: BTreeMap<String, Document>,
}

impl Library {
    /// Read a release from its manifest and its documents, each as JSON. A document the
    /// interpreter does not accept is refused, with its item named.
    pub fn from_json<'a>(
        manifest: &str,
        documents: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(manifest).map_err(|error| format!("manifest: {error}"))?;
        let documents = read(documents)?;
        let statuses: BTreeMap<String, Status> = documents
            .iter()
            .map(|(item, document)| (item.clone(), document.status))
            .collect();
        if statuses != manifest.items {
            return Err("the manifest's statuses are not the documents'".to_owned());
        }
        Ok(Self {
            manifest,
            documents,
        })
    }

    /// Read a release of one game as the platform publishes it: the platform's release
    /// manifest, which names the catalog release the behaviours were built from, and the
    /// documents of any of its items, each as JSON. The release is known by those
    /// documents alone, so it holds the items read and no others.
    pub fn from_release<'a>(
        release: &str,
        game: &str,
        documents: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, String> {
        let published: Published =
            serde_json::from_str(release).map_err(|error| format!("manifest: {error}"))?;
        if published.dataset != "behaviours" {
            return Err(format!(
                "the release is of {}, not of behaviours",
                published.dataset
            ));
        }
        let games = published.coverage.and_then(|coverage| coverage.behaviours);
        if games.is_some_and(|games| !games.contains_key(game)) {
            return Err(format!("the release holds no behaviours for {game}"));
        }
        let catalog = published
            .built_from
            .into_iter()
            .find(|source| source.dataset == "catalog")
            .and_then(|source| {
                Some(Built {
                    manifest_sha256: source.manifest_sha256?,
                    dataset: source.dataset,
                    version: source.version,
                })
            })
            .ok_or("the release names no catalog release by its manifest's digest")?;
        let documents = read(documents)?;
        let manifest = Manifest {
            dataset: published.dataset,
            game: game.to_owned(),
            language_version: language::VERSION.to_owned(),
            built_from: catalog,
            version: Some(published.version),
            build_id: Some(published.build_id),
            created: published.created,
            environment: None,
            items: documents
                .iter()
                .map(|(item, document)| (item.clone(), document.status))
                .collect(),
        };
        Ok(Self {
            manifest,
            documents,
        })
    }

    /// Read a release from a folder: `manifest.json`, and one document to a file beside it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(folder: &std::path::Path) -> Result<Self, String> {
        let text = |path: &std::path::Path| {
            std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
        };
        let listed =
            std::fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        let mut paths: Vec<_> = listed
            .filter_map(|entry| Some(entry.ok()?.path()))
            .collect();
        paths.sort();
        let is_document = |path: &&std::path::PathBuf| {
            path.extension()
                .is_some_and(|extension| extension == "json")
                && path.file_name().is_some_and(|name| name != "manifest.json")
        };
        let documents: Result<Vec<String>, String> = paths
            .iter()
            .filter(is_document)
            .map(|path| text(path))
            .collect();
        let documents = documents?;
        Self::from_json(
            &text(&folder.join("manifest.json"))?,
            documents.iter().map(String::as_str),
        )
    }

    /// Whether a game can play every behaviour in the release: none names a zone the
    /// game does not have. One that does is refused, with its item named.
    pub fn played_by(&self, rules: &Rules) -> Result<(), String> {
        let lacking = self.documents.values().find_map(|document| {
            let zone = rules.lacks(&document.behaviour)?;
            Some(format!(
                "{} names the zone {zone}, which {} does not have",
                document.item_id, rules.game
            ))
        });
        lacking.map_or(Ok(()), Err)
    }

    /// The release with a document in place of the one for the same item, or added to it.
    pub fn with(mut self, document: Document) -> Self {
        self.manifest
            .items
            .insert(document.item_id.clone(), document.status);
        self.documents.insert(document.item_id.clone(), document);
        self
    }

    pub fn get(&self, item_id: &str) -> Option<&Document> {
        self.documents.get(item_id)
    }

    /// The behaviour of the item with this name, for setting up a game by names.
    pub fn named(&self, name: &str) -> Option<Arc<Behaviour>> {
        let found = self
            .documents
            .values()
            .find(|document| document.behaviour.name == name);
        found.map(|document| Arc::clone(&document.behaviour))
    }

    pub fn documents(&self) -> impl Iterator<Item = &Document> {
        self.documents.values()
    }

    /// The items of a list that are below a status, each with the status it has; an item
    /// with no behaviour at all has none.
    pub fn below<'a>(
        &self,
        items: impl IntoIterator<Item = &'a str>,
        required: Status,
    ) -> Vec<(String, Option<Status>)> {
        let mut lacking = BTreeMap::new();
        for item in items {
            let status = self.get(item).map(|document| document.status);
            if status.is_none_or(|status| status < required) {
                lacking.insert(item.to_owned(), status);
            }
        }
        lacking.into_iter().collect()
    }

    /// The cards of a deck, one behaviour to a card, in the order of the list. An item
    /// without a behaviour is left out.
    pub fn deck<'a>(
        &self,
        entries: impl IntoIterator<Item = (&'a str, u32)>,
    ) -> Vec<Arc<Behaviour>> {
        let mut deck = Vec::new();
        for (item, count) in entries {
            if let Some(document) = self.get(item) {
                deck.extend((0..count).map(|_| Arc::clone(&document.behaviour)));
            }
        }
        deck
    }
}

/// Read behaviour documents, each by its item; one the interpreter does not accept is
/// refused, with its item named.
fn read<'a>(
    documents: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeMap<String, Document>, String> {
    let read: Result<Vec<Document>, String> = documents.into_iter().map(language::read).collect();
    Ok(read?
        .into_iter()
        .map(|document| (document.item_id.clone(), document))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENT: &str = r#"{"language_version": "0.2.0", "item_id": "312d8960", "source": "hand-written",
        "status": "tested", "behaviour": {"name": "Lightning Bolt", "types": ["instant"]}}"#;

    #[test]
    fn a_release_a_build_made_names_the_build_and_the_items_statuses() {
        let manifest = r#"{"dataset": "behaviours", "game": "mtg", "language_version": "0.2.0",
            "built_from": {"dataset": "catalog", "version": "0.20261201.0", "manifest_sha256": "ab"},
            "build_id": "20261202T130000Z-c0ffeec", "created": "2026-12-02T13:00:00Z",
            "environment": {"image": "riffle@sha256:00", "threads": 1,
                "platform": {"os": "Linux", "arch": "x86_64"},
                "code": {"repository": "https://github.com/riffletcg/riffle", "tag": "engine/v0.1.0", "commit": "c0ffee"}},
            "items": {"312d8960": "tested"}}"#;
        let library = Library::from_json(manifest, [DOCUMENT]).expect("the release reads");
        assert_eq!(
            library.manifest.build_id.as_deref(),
            Some("20261202T130000Z-c0ffeec")
        );
        assert_eq!(
            library.manifest.environment.unwrap().code.tag,
            "engine/v0.1.0"
        );

        let unlisted = manifest.replace(r#""312d8960": "tested""#, r#""312d8960": "executes""#);
        let refused = Library::from_json(&unlisted, [DOCUMENT]).expect_err("the statuses differ");
        assert!(refused.contains("not the documents'"), "{refused}");
    }
}
