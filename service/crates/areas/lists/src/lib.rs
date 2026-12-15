//! The lists area: folders, lists, the versions a list is saved as, and the items a person
//! makes, all synced from a person's devices; the ways a list is shared; and what other
//! people do with a shared list.
//!
//! What a device saves arrives through sync, sealed unless its owner let the service read
//! that kind of row. A readable version's text is the core's list text, the stored form of
//! every list, and is read into its lines when it is kept, each matched to an item of the
//! current release. Only a readable row can be shared: a list by a secret link, with a
//! group, or with anyone, and an item of a person's making with a group or with anyone.
//! Whatever another person will see passes moderation's check first, and a decision made
//! there is carried out here.
//!
//! Editing a list with its owner and suggesting changes to it put people's words in front of
//! each other, so they stay off until the content policy and the copyright agent are in
//! place.

#![forbid(unsafe_code)]

mod custom;
mod shared;
mod suggestions;
mod together;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::from_fn;
use riffle_service_catalog::Catalog;
use riffle_service_changes::kinds::LIST_VERSIONS;
use riffle_service_changes::{Changes, Placed, Refusal, Synced, columns, row_changed};
use riffle_service_consented::{self as consented, Feed, Shared};
use riffle_service_flags::{Flags, PUBLIC_CONTENT_OFF};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::InQuery;
use riffle_service_kernel::{
    Actor, Database, Moderated, Result, Shown, SpaceId, Tx, UserData, UserId, db,
};
use riffle_service_limits::Limiter;
use riffle_service_moderation::Moderation;
use riffle_service_outbox::{Consumer, Event};
use riffle_service_social::Social;
use serde_json::{Value, json};
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use custom::SharedItem;
pub use shared::{Link, SharedEntry, SharedList, SharedVersion};
pub use suggestions::{NewSuggestion, SuggestionView};
pub use together::Collaborator;

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "lists";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The most of a user's own lists read at once, newest first.
pub const MOST_OWN_LISTS: i64 = 25;

/// The items a person makes, beside the catalog's.
pub const CUSTOM_ITEMS: &str = "custom_items";

/// The kinds of row the area syncs.
const ENTITIES: &[&str] = &["folders", "lists", LIST_VERSIONS, CUSTOM_ITEMS];

/// The kinds of shown text the area holds.
pub const LIST: &str = "lists.list";
pub const CUSTOM_ITEM: &str = "lists.custom_item";
pub const SUGGESTION: &str = "lists.suggestion";

/// The refusal of a shared row whose group the owner is not in.
pub const GROUP_UNKNOWN: &str = "lists.group_unknown";
/// The refusal of a shared row whose text an account too new may not post.
pub const TEXT_REFUSED: &str = "lists.text_refused";

/// The lists area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Lists {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    catalog: Catalog,
    social: Social,
    moderation: Moderation,
    changes: Changes,
    feed: Option<Feed>,
    flags: Flags,
}

/// The areas the lists area calls, and what it is configured with.
pub struct Using {
    /// Matches a version's lines to items.
    pub catalog: Catalog,
    /// Says which groups a person is in.
    pub social: Social,
    /// Checks every text another person will see.
    pub moderation: Moderation,
    /// Keeps a version a collaborator saves, as sync keeps one.
    pub changes: Changes,
    /// The consented feed, when this copy keeps one.
    pub feed: Option<Feed>,
    /// The flags this copy runs with.
    pub flags: Flags,
}

impl Lists {
    /// The area over a database.
    pub fn new(database: &DatabaseSettings, using: Using) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        let Using {
            catalog,
            social,
            moderation,
            changes,
            feed,
            flags,
        } = using;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                catalog,
                social,
                moderation,
                changes,
                feed,
                flags,
            }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/lists`.
    pub fn router(&self) -> OpenApiRouter {
        // The listing limit holds the routes above its layer: the public lists alone.
        OpenApiRouter::new()
            .routes(routes!(shared::list_public))
            .route_layer(from_fn(riffle_service_limits::listing))
            .routes(routes!(shared::read_shared))
            .routes(routes!(shared::read_linked))
            .routes(routes!(shared::make_link, shared::remove_links))
            .routes(routes!(custom::read_item))
            .routes(routes!(together::list_collaborators))
            .routes(routes!(
                together::add_collaborator,
                together::remove_collaborator
            ))
            .routes(routes!(together::save_version))
            .routes(routes!(suggestions::list_suggestions, suggestions::suggest))
            .routes(routes!(suggestions::answer))
            .routes(routes!(consented_feed))
            .with_state(self.clone())
    }

    /// A transaction that reads as someone signed out sees, or as a signed-in user does,
    /// with the groups they are in.
    async fn reading(&self, actor: Option<&Actor>) -> Result<Tx> {
        let Some(actor) = actor else {
            return Ok(self.inner.db.begin().await?);
        };
        let mut tx = self.inner.db.acting_as(actor).await?;
        self.inner.social.enter_groups(&mut tx, actor.user).await?;
        Ok(tx)
    }

    /// One of a user's own readable lists, as they see it, unless moderation holds or hides
    /// it: what a stream overlay shows of it.
    pub async fn shown_list(&self, owner: UserId, list_id: &str) -> Result<Option<SharedList>> {
        let mut tx = self.inner.db.acting(owner, owner.into()).await?;
        let held = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT FROM moderated WHERE space_id = $1 AND entity = 'lists' AND row_id = $2
               AND state <> 'shown') AS "held!""#,
            owner.0,
            list_id
        )
        .fetch_one(&mut *tx)
        .await?;
        if held {
            return Ok(None);
        }
        shared::read(&mut tx, owner.0, list_id, false).await
    }

    /// A user's newest readable lists, at most [`MOST_OWN_LISTS`], with their latest versions:
    /// what a model may be given of their lists when they ask it something.
    pub async fn own_lists(&self, owner: UserId) -> Result<Vec<SharedList>> {
        let mut tx = self.inner.db.acting(owner, owner.into()).await?;
        shared::own(&mut tx, owner.0, MOST_OWN_LISTS).await
    }

    /// The latest version of a list as the reader may read it, to be kept as it stands now,
    /// as an event keeps a list submitted to it.
    pub async fn submitted(
        &self,
        reader: &Actor,
        space: SpaceId,
        list_id: &str,
    ) -> Result<Option<SharedVersion>> {
        let mut tx = self.reading(Some(reader)).await?;
        let list = shared::read(&mut tx, space.0, list_id, false).await?;
        Ok(list.and_then(|list| list.version))
    }

    /// Refuse a request for public content while the flag that holds it back is off: the
    /// overlays area asks this too.
    pub fn public_content_on(&self) -> Result<()> {
        self.inner.flags.public_content_on()
    }

    /// Refuse a read of what is in a space while public content is off, unless the reader
    /// owns the space: the switch hides content from others, never from its owner.
    fn public_content_for(&self, reader: Option<&Actor>, space: SpaceId) -> Result<()> {
        if reader.is_some_and(|reader| reader.space == space) {
            Ok(())
        } else {
            self.public_content_on()
        }
    }

    /// Read a readable version's text into its lines, each matched to the one item of the
    /// current release its name is, if there is one, and share it with Riffle's database
    /// when its owner shares lists. A version whose game or text is not text is not in its
    /// entity's shape.
    async fn read_entries(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Refusal> {
        let (Some(game), Some(text)) = (fields["game"].as_str(), fields["text"].as_str()) else {
            return Ok(Err(riffle_service_changes::ROW_MALFORMED));
        };
        let read = riffle_core_lists::parse(game, text);
        let folded: Vec<String> = read
            .entries
            .iter()
            .map(|entry| riffle_core_names::fold(&entry.name))
            .collect();
        // Every line's name is matched in one statement, and only once a release is served.
        let named = if self.inner.catalog.current().await?.is_some() {
            self.inner.catalog.items_named_each(game, &folded).await?
        } else {
            HashMap::new()
        };
        let mut lines = Entries::default();
        for (entry, folded) in read.entries.into_iter().zip(&folded) {
            let (Ok(line), Ok(count)) = (i32::try_from(entry.line), i32::try_from(entry.count))
            else {
                return Ok(Err(riffle_service_changes::ROW_MALFORMED));
            };
            let item = match named.get(folded).map(Vec::as_slice) {
                Some([only]) => Some(only.clone()),
                _ => None,
            };
            lines.line.push(line);
            lines.count.push(count);
            lines.name.push(entry.name);
            lines.section.push(entry.section);
            lines.item_id.push(item);
            lines.set_code.push(entry.set_code);
            lines.collector_number.push(entry.collector_number);
            lines.finish.push(entry.finish);
        }
        if let Some(feed) = &self.inner.feed {
            let shared = json!({
                "game_id": game,
                "kind": fields["kind"],
                "format": fields["format"],
                "entries": (0..lines.line.len()).map(|line| json!({
                    "count": lines.count[line],
                    "name": lines.name[line],
                    "section": lines.section[line],
                    "item_id": lines.item_id[line],
                })).collect::<Vec<_>>(),
            });
            // A list is its owner's to share, whoever saved this version of it.
            feed.share(tx, &consented::LIST, UserId(placed.space.0), &shared)
                .await?;
        }
        sqlx::query!(
            "INSERT INTO list_entries (space_id, version_id, line, count, name, section, item_id, set_code, \
             collector_number, finish) \
             SELECT $1, $2, * FROM UNNEST($3::integer[], $4::integer[], $5::text[], $6::text[], $7::text[], \
             $8::text[], $9::text[], $10::text[])",
            placed.space.0,
            placed.row_id,
            &lines.line,
            &lines.count,
            &lines.name,
            &lines.section,
            &lines.item_id as &[Option<String>],
            &lines.set_code as &[Option<String>],
            &lines.collector_number as &[Option<String>],
            &lines.finish as &[Option<String>],
        )
        .execute(tx)
        .await?;
        Ok(Ok(()))
    }

    /// Put a row others will see before moderation, and keep what it said beside the row.
    /// A row hidden by a decision stays hidden whatever its next version says.
    async fn check_shown(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Refusal> {
        let visibility = fields["visibility"].as_str().unwrap_or("private");
        if visibility == "private" {
            return Ok(Ok(()));
        }
        if placed.entity == CUSTOM_ITEMS && self.public_content_on().is_err() {
            return Ok(Err(PUBLIC_CONTENT_OFF));
        }
        if visibility == "group" {
            let group = fields["group_id"].as_str().and_then(|id| id.parse().ok());
            let groups = self.inner.social.groups_of(placed.user).await?;
            if !group.is_some_and(|group| groups.contains(&group)) {
                return Ok(Err(GROUP_UNKNOWN));
            }
        }
        let text = [&fields["name"], &fields["faces"]]
            .iter()
            .filter(|value| !value.is_null())
            .map(|value| {
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let kind = if placed.entity == CUSTOM_ITEMS {
            CUSTOM_ITEM
        } else {
            LIST
        };
        let shown_id = sqlx::query_scalar!(
            "SELECT shown_id FROM moderated WHERE space_id = $1 AND entity = $2 AND row_id = $3",
            placed.space.0,
            placed.entity,
            placed.row_id
        )
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_else(Uuid::now_v7);
        let visibility = match self
            .inner
            .moderation
            .gate(&mut *tx, placed.user, kind, shown_id, &text)
            .await
        {
            Ok(visibility) => visibility,
            Err(problem) if problem.status() == StatusCode::BAD_REQUEST => {
                return Ok(Err(TEXT_REFUSED));
            }
            Err(problem) => return Err(problem),
        };
        sqlx::query!(
            "INSERT INTO moderated (shown_id, space_id, entity, row_id, author_id, text, state) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (space_id, entity, row_id) DO UPDATE SET text = EXCLUDED.text, \
                 state = CASE WHEN moderated.state = 'hidden' THEN 'hidden' ELSE EXCLUDED.state END",
            shown_id,
            placed.space.0,
            placed.entity,
            placed.row_id,
            placed.user.0,
            text,
            visibility.as_str()
        )
        .execute(tx)
        .await?;
        Ok(Ok(()))
    }
}

/// A version's lines, column by column, as one statement writes them.
#[derive(Default)]
struct Entries {
    line: Vec<i32>,
    count: Vec<i32>,
    name: Vec<String>,
    section: Vec<String>,
    item_id: Vec<Option<String>>,
    set_code: Vec<Option<String>>,
    collector_number: Vec<Option<String>>,
    finish: Vec<Option<String>>,
}

/// The saved versions of lists people chose to share with Riffle's database, for the
/// platform's read-only token.
#[utoipa::path(get, path = "/consented", tag = "lists", params(PageRequest),
    responses((status = 200, body = Page<Shared>)))]
async fn consented_feed(
    State(area): State<Lists>,
    headers: HeaderMap,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<Shared>>> {
    let page =
        riffle_service_consented::serve(area.inner.feed.as_ref(), &area.inner.db, &headers, &page);
    Ok(Json(page.await?))
}

#[async_trait]
impl Synced for Lists {
    fn area(&self) -> &'static str {
        AREA
    }

    fn entities(&self) -> &'static [&'static str] {
        ENTITIES
    }

    fn database(&self) -> &Database {
        &self.inner.db
    }

    async fn write_readable(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Refusal> {
        if matches!(placed.entity, "lists" | CUSTOM_ITEMS) {
            let checked = self.check_shown(tx, placed, fields).await?;
            if checked.is_err() {
                return Ok(checked);
            }
        }
        let written = columns(tx, placed, fields).await?;
        if written.is_err() || placed.entity != LIST_VERSIONS {
            return Ok(written);
        }
        self.read_entries(tx, placed, fields).await
    }

    /// A list's event, and each of its versions', names the cards in its latest readable
    /// version, so that search finds a public list by what is in it, and says whether
    /// moderation lets the list be shown.
    async fn about(
        &self,
        tx: &mut PgConnection,
        placed: &Placed<'_>,
        fields: &Value,
    ) -> Result<Option<Value>> {
        let list_id = match placed.entity {
            "lists" => Some(placed.row_id),
            LIST_VERSIONS => fields["list_id"].as_str(),
            _ => None,
        };
        let Some(list_id) = list_id else {
            return Ok(None);
        };
        let state = sqlx::query_scalar!(
            "SELECT state FROM moderated WHERE space_id = $1 AND entity = 'lists' AND row_id = $2",
            placed.space.0,
            list_id
        )
        .fetch_optional(&mut *tx)
        .await?;
        about_list(tx, placed.space, list_id, state.as_deref())
            .await
            .map(Some)
    }
}

#[async_trait]
impl UserData for Lists {
    fn area(&self) -> &'static str {
        AREA
    }

    /// Every row the user's devices saved, sealed ones as their ciphertext, which only the
    /// user's own keys open; the links the user made; who edits their lists with them; and
    /// the suggestions they sent and were sent.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'folders', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM folders r WHERE space_id = $1),
                'lists', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM lists r WHERE space_id = $1),
                'list_versions', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM list_versions r WHERE space_id = $1),
                'custom_items', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM custom_items r WHERE space_id = $1),
                'list_links', (SELECT coalesce(jsonb_agg(jsonb_build_object('list_id', list_id,
                    'created_at', created_at) ORDER BY created_at), '[]') FROM list_links WHERE space_id = $1),
                'list_collaborators', (SELECT coalesce(jsonb_agg(to_jsonb(r) ORDER BY added_at), '[]')
                    FROM list_collaborators r WHERE space_id = $1 OR user_id = $1),
                'suggestions', (SELECT coalesce(jsonb_agg(to_jsonb(r) ORDER BY created_at), '[]')
                    FROM suggestions r WHERE space_id = $1 OR author_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        for statement in [
            "DELETE FROM outbox WHERE user_id = $1",
            "DELETE FROM idempotency_keys WHERE user_id = $1",
            "DELETE FROM suggestions WHERE author_id = $1 OR space_id = $1",
            "DELETE FROM list_collaborators WHERE user_id = $1",
        ] {
            sqlx::query(statement)
                .bind(user.0)
                .execute(&mut *erasure)
                .await?;
        }
        let tables = [
            "moderated",
            "list_collaborators",
            "list_entries",
            "list_links",
            "list_versions",
            "lists",
            "folders",
            CUSTOM_ITEMS,
        ];
        if let Some(feed) = &self.inner.feed {
            feed.erase(erasure, user).await?;
        }
        riffle_service_changes::erase(erasure, SpaceId::from(user), &tables).await
    }
}

/// Deletes the lists a person shared when they stop sharing them.
#[async_trait]
impl Consumer for Lists {
    fn name(&self) -> &'static str {
        "lists.withdraw"
    }

    async fn consume(&self, event: &Event) -> Result<()> {
        consented::withdraw(self.inner.feed.as_ref(), &self.inner.db, event).await
    }
}

#[async_trait]
impl Moderated for Lists {
    fn kinds(&self) -> &'static [&'static str] {
        &[LIST, CUSTOM_ITEM, SUGGESTION]
    }

    async fn shown(&self, kind: &str, id: Uuid) -> Result<Option<Shown>> {
        let mut tx = self.inner.db.moderating().await?;
        let found = if kind == SUGGESTION {
            sqlx::query!(
                r#"SELECT author_id AS "author!", note AS "text!" FROM suggestions WHERE suggestion_id = $1"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text))
        } else {
            sqlx::query!(
                r#"SELECT author_id AS "author!", text AS "text!" FROM moderated WHERE shown_id = $1"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text))
        };
        Ok(found.map(|(author, text)| Shown {
            author: UserId(author),
            text,
        }))
    }

    async fn hide(&self, kind: &str, id: Uuid) -> Result<()> {
        self.moderate(kind, id, "hidden").await
    }

    async fn restore(&self, kind: &str, id: Uuid) -> Result<()> {
        self.moderate(kind, id, "shown").await
    }

    /// A removed suggestion is deleted. A list or an item belongs to its owner's devices,
    /// which the service cannot change, so a removed one stays hidden from everyone else.
    async fn remove(&self, kind: &str, id: Uuid) -> Result<()> {
        if kind != SUGGESTION {
            return self.moderate(kind, id, "hidden").await;
        }
        let mut tx = self.inner.db.moderating().await?;
        sqlx::query!("DELETE FROM suggestions WHERE suggestion_id = $1", id)
            .execute(&mut *tx)
            .await?;
        Ok(tx.commit().await?)
    }
}

impl Lists {
    /// Set what moderation lets others see of a thing. A list's change is told as its
    /// owner's devices' changes are, so that search drops a hidden list and finds a list
    /// shown again.
    async fn moderate(&self, kind: &str, id: Uuid, state: &str) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        if kind == SUGGESTION {
            sqlx::query!(
                "UPDATE suggestions SET moderation = $2 WHERE suggestion_id = $1",
                id,
                state
            )
            .execute(&mut *tx)
            .await?;
        } else {
            let moderated = sqlx::query!(
                "UPDATE moderated SET state = $2 WHERE shown_id = $1 RETURNING space_id, entity, row_id",
                id,
                state
            )
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(list) = moderated.filter(|row| row.entity == "lists") {
                let space = SpaceId(list.space_id);
                db::act(&mut tx, UserId(space.0), space).await?;
                let fields = sqlx::query_scalar!(
                    r#"SELECT to_jsonb(l) - 'space_id' - 'row_id' - 'version' - 'number' - 'updated_at'
                           - 'key_id' - 'ciphertext' AS "fields!"
                       FROM lists l WHERE space_id = $1 AND row_id = $2 AND ciphertext IS NULL"#,
                    space.0,
                    list.row_id
                )
                .fetch_optional(&mut *tx)
                .await?;
                if let Some(fields) = fields {
                    let about = about_list(&mut tx, space, &list.row_id, Some(state)).await?;
                    let readable = (fields, Some(about));
                    row_changed(&mut tx, space, "lists", &list.row_id, Some(&readable)).await?;
                }
            }
        }
        Ok(tx.commit().await?)
    }
}

/// What a list's event says about it beside its fields: the names of the cards in its latest
/// readable version, and whether moderation lets it be shown.
async fn about_list(
    tx: &mut PgConnection,
    space: SpaceId,
    list_id: &str,
    state: Option<&str>,
) -> Result<Value> {
    let names = shared::names(tx, space.0, list_id).await?;
    Ok(json!({ "names": names, "shown": state.is_none_or(|state| state == "shown") }))
}
