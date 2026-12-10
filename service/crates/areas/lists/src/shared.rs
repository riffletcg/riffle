//! Lists others may read: public ones, ones shared with a group, ones shared by a secret
//! link, and ones their owner edits with someone.
//!
//! Row-level security decides who sees what. A list is in the answer only when its owner
//! reads it, it is public, the reader is in the group it is shared with or edits it with its
//! owner, or the request presents a link to it, and never while moderation holds or hides
//! it; its versions and their lines follow their list. Every read of another person's list
//! is public content, refused while its flag is off.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, UserId, secret};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::Lists;

/// A list as others see it, with its latest version when one is asked for.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SharedList {
    /// The space of the list's owner.
    pub space_id: Uuid,
    /// The list's id in its owner's space.
    pub list_id: String,
    /// The id moderation knows the list by, to report it with, while it is shown to others.
    pub shown_id: Option<Uuid>,
    /// Its name, up to two hundred letters.
    pub name: String,
    /// The game it is for, as the catalog names it.
    pub game: String,
    /// `deck`, `army`, or `cube`.
    pub kind: Option<String>,
    /// The format it is built for, as the core names formats.
    pub format: Option<String>,
    /// `private` (seen by its owner and whoever edits it with them), `link`, `group`, or
    /// `public`.
    pub visibility: String,
    /// The group it is shared with, when it is.
    pub group_id: Option<Uuid>,
    /// When its last change was kept.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// Whether search engines may index its page: it is public, and its owner has not asked
    /// them not to. A page that shows it sends `noindex` when this is false.
    pub search_indexing: bool,
    /// Its latest readable version, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<SharedVersion>,
}

/// One saved version of a list: its text in the core's list format, and its lines.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SharedVersion {
    /// The version's id in its owner's space.
    pub version_id: String,
    /// The list in the core's list text, as it was written.
    pub text: String,
    /// When its owner saved it, as their device said.
    #[serde(with = "time::serde::rfc3339::option")]
    pub saved_at: Option<OffsetDateTime>,
    /// The text's lines, as the core read them.
    pub entries: Vec<SharedEntry>,
}

/// One line of a version, with the item its name matched in the release it was read
/// against.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SharedEntry {
    /// The line of the text it was read from, from one.
    pub line: i32,
    /// How many copies.
    pub count: i32,
    /// The name as the line gives it.
    pub name: String,
    /// The section it is in, such as `main` or `sideboard`.
    pub section: String,
    /// The one item its name is, when exactly one item is.
    pub item_id: Option<String>,
}

/// A secret link to a list, shown once.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Link {
    /// The link's secret, which reads the list.
    pub token: String,
    /// The path that reads the list with it.
    pub path: String,
}

/// Which public lists to show.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicAsked {
    /// Only lists of this game.
    pub game: Option<String>,
    /// Only lists of this owner.
    pub owner: Option<UserId>,
}

/// The prefix of a list link's token.
const LINK: &str = "rfl_list";

struct ListRow {
    space_id: Uuid,
    row_id: String,
    shown_id: Option<Uuid>,
    name: Option<String>,
    game: Option<String>,
    kind: Option<String>,
    format: Option<String>,
    visibility: Option<String>,
    group_id: Option<Uuid>,
    updated_at: OffsetDateTime,
}

impl ListRow {
    fn shown(self) -> SharedList {
        SharedList {
            space_id: self.space_id,
            list_id: self.row_id,
            shown_id: self.shown_id,
            name: self.name.unwrap_or_default(),
            game: self.game.unwrap_or_default(),
            kind: self.kind,
            format: self.format,
            visibility: self.visibility.unwrap_or_default(),
            group_id: self.group_id,
            updated_at: self.updated_at,
            search_indexing: false,
            version: None,
        }
    }
}

/// The list the transaction may read, with its latest version, if it may read one.
pub(crate) async fn read(
    tx: &mut PgConnection,
    space: Uuid,
    list_id: &str,
    shared_only: bool,
) -> Result<Option<SharedList>> {
    let found = sqlx::query_as!(
        ListRow,
        "SELECT space_id, row_id, shown_as(space_id, 'lists', row_id) AS shown_id, name, game, kind, format, \
         visibility, group_id, updated_at FROM lists \
         WHERE space_id = $1 AND row_id = $2 AND key_id IS NULL \
         AND (NOT $3 OR visibility IN ('link', 'public'))",
        space,
        list_id,
        shared_only
    )
    .fetch_optional(&mut *tx)
    .await?;
    let mut read = with_versions(tx, space, found.into_iter().collect()).await?;
    Ok(read.pop())
}

/// The user's newest readable lists, at most `most`, each with its latest version.
pub(crate) async fn own(tx: &mut PgConnection, space: Uuid, most: i64) -> Result<Vec<SharedList>> {
    let found = sqlx::query_as!(
        ListRow,
        "SELECT space_id, row_id, shown_as(space_id, 'lists', row_id) AS shown_id, name, game, kind, format, \
         visibility, group_id, updated_at FROM lists \
         WHERE space_id = $1 AND key_id IS NULL ORDER BY number DESC LIMIT $2",
        space,
        most
    )
    .fetch_all(&mut *tx)
    .await?;
    with_versions(tx, space, found).await
}

/// The names of the cards in a list's latest readable version, each once, in order.
pub(crate) async fn names(
    tx: &mut PgConnection,
    space: Uuid,
    list_id: &str,
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT DISTINCT name AS "name!" FROM list_entries WHERE space_id = $1 AND version_id = (
               SELECT row_id FROM list_versions WHERE space_id = $1 AND list_id = $2 AND key_id IS NULL
               ORDER BY number DESC LIMIT 1)
           ORDER BY 1"#,
        space,
        list_id
    )
    .fetch_all(tx)
    .await?)
}

/// Lists of one space with the latest readable version of each and its lines, read in two
/// statements however many lists there are.
async fn with_versions(
    tx: &mut PgConnection,
    space: Uuid,
    found: Vec<ListRow>,
) -> Result<Vec<SharedList>> {
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = found.iter().map(|list| list.row_id.clone()).collect();
    let latest = sqlx::query!(
        r#"SELECT DISTINCT ON (list_id) list_id AS "list_id!", row_id, text AS "text!", saved_at
           FROM list_versions WHERE space_id = $1 AND list_id = ANY($2) AND key_id IS NULL
           ORDER BY list_id, number DESC"#,
        space,
        &ids
    )
    .fetch_all(&mut *tx)
    .await?;
    let version_ids: Vec<String> = latest
        .iter()
        .map(|version| version.row_id.clone())
        .collect();
    let mut entries: HashMap<String, Vec<SharedEntry>> = HashMap::new();
    let lines = sqlx::query!(
        "SELECT version_id, line, count, name, section, item_id FROM list_entries \
         WHERE space_id = $1 AND version_id = ANY($2) ORDER BY version_id, line",
        space,
        &version_ids
    )
    .fetch_all(&mut *tx)
    .await?;
    for line in lines {
        entries
            .entry(line.version_id)
            .or_default()
            .push(SharedEntry {
                line: line.line,
                count: line.count,
                name: line.name,
                section: line.section,
                item_id: line.item_id,
            });
    }
    let mut versions: HashMap<String, SharedVersion> = latest
        .into_iter()
        .map(|version| {
            let shared = SharedVersion {
                entries: entries.remove(&version.row_id).unwrap_or_default(),
                version_id: version.row_id,
                text: version.text,
                saved_at: version.saved_at,
            };
            (version.list_id, shared)
        })
        .collect();
    Ok(found
        .into_iter()
        .map(|list| SharedList {
            version: versions.remove(&list.row_id),
            ..list.shown()
        })
        .collect())
}

/// Say of each list whether search engines may index it: it is public, and its owner has not
/// asked them not to.
async fn mark_indexing(area: &Lists, lists: &mut [SharedList]) -> Result<()> {
    let public = |list: &SharedList| list.visibility == "public";
    let owners: Vec<Uuid> = lists
        .iter()
        .filter(|list| public(list))
        .map(|list| list.space_id)
        .collect();
    let unindexed = area.inner.social.unindexed(&owners).await?;
    for list in lists {
        list.search_indexing = public(list) && !unindexed.contains(&list.space_id);
    }
    Ok(())
}

/// Public lists, newest first, without those of anyone the reader has blocked or staff closed.
#[utoipa::path(
    get,
    path = "/public",
    tag = "lists",
    params(PublicAsked, PageRequest),
    responses((status = 200, body = Page<SharedList>))
)]
pub(crate) async fn list_public(
    State(area): State<Lists>,
    reader: Option<Actor>,
    InQuery(asked): InQuery<PublicAsked>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<SharedList>>> {
    area.public_content_on()?;
    let hidden = area
        .inner
        .moderation
        .hidden_from(reader.map(|reader| reader.user))
        .await?;
    let after: Option<(OffsetDateTime, Uuid, String)> = page.after()?;
    let (at, space, row) = after.map_or((None, None, None), |(at, space, row)| {
        (Some(at), Some(space), Some(row))
    });
    let mut tx = area.inner.db.begin().await?;
    let rows = sqlx::query_as!(
        ListRow,
        "SELECT space_id, row_id, shown_as(space_id, 'lists', row_id) AS shown_id, name, game, kind, format, \
         visibility, group_id, updated_at FROM lists \
         WHERE visibility = 'public' AND ($1::text IS NULL OR game = $1) \
         AND ($2::timestamptz IS NULL OR (updated_at, space_id, row_id) < ($2, $3, $4)) \
         AND ($6::uuid IS NULL OR space_id = $6) AND space_id <> ALL ($7) \
         ORDER BY updated_at DESC, space_id DESC, row_id DESC LIMIT $5",
        asked.game,
        at,
        space,
        row,
        page.size() + 1,
        asked.owner.map(|owner| owner.0),
        &hidden
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut lists: Vec<SharedList> = rows.into_iter().map(ListRow::shown).collect();
    mark_indexing(&area, &mut lists).await?;
    Ok(Json(Page::new(lists, page.size(), |list: &SharedList| {
        (list.updated_at, list.space_id, list.list_id.clone())
    })))
}

/// A list the reader may read, with its latest version: their own, a public one, one shared
/// with a group they are in, or one they edit with its owner. While public content is closed,
/// only its owner reads it.
#[utoipa::path(
    get,
    path = "/spaces/{space_id}/lists/{list_id}",
    tag = "lists",
    params(
        ("space_id" = SpaceId, Path, description = "The space the list is in."),
        ("list_id" = String, Path, description = "The list."),
    ),
    responses((status = 200, body = SharedList))
)]
pub(crate) async fn read_shared(
    State(area): State<Lists>,
    actor: Option<Actor>,
    InPath((space, list_id)): InPath<(SpaceId, String)>,
) -> Result<Json<SharedList>> {
    area.public_content_for(actor.as_ref(), space)?;
    let mut tx = area.reading(actor.as_ref()).await?;
    let list = read(&mut tx, space.0, &list_id, false).await?;
    indexed(&area, list).await
}

/// A list read for a page, marked whether search engines may index it, or nothing found.
async fn indexed(area: &Lists, list: Option<SharedList>) -> Result<Json<SharedList>> {
    let mut list = list.ok_or_else(Problem::not_found)?;
    mark_indexing(area, std::slice::from_mut(&mut list)).await?;
    Ok(Json(list))
}

/// The list a secret link is to, with its latest version.
#[utoipa::path(
    get,
    path = "/linked/{token}",
    tag = "lists",
    params(("token" = String, Path, description = "The link's token.")),
    responses((status = 200, body = SharedList))
)]
pub(crate) async fn read_linked(
    State(area): State<Lists>,
    InPath(token): InPath<String>,
) -> Result<Json<SharedList>> {
    area.public_content_on()?;
    let mut tx = area.inner.db.presenting(&secret::digest(&token)).await?;
    let linked =
        sqlx::query!("SELECT space_id, list_id FROM list_links WHERE digest = kernel.presented()")
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(Problem::not_found)?;
    let list = read(&mut tx, linked.space_id, &linked.list_id, true).await?;
    indexed(&area, list).await
}

/// Make a secret link to one of the user's lists, which must be readable and shared by link
/// or with anyone. The token is shown only now.
///
/// This write takes no idempotency key, since keeping its answer to repeat would keep the
/// token itself where only its digest is kept. Sending it again makes a second link, and
/// removing the list's links stops both.
#[utoipa::path(
    post,
    path = "/own/{list_id}/links",
    tag = "lists",
    params(("list_id" = String, Path, description = "The list.")),
    responses((status = 201, body = Link))
)]
pub(crate) async fn make_link(
    State(area): State<Lists>,
    actor: Actor,
    InPath(list_id): InPath<String>,
) -> Result<(StatusCode, Json<Link>)> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let shareable = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT FROM lists WHERE space_id = $1 AND row_id = $2) AS "found!""#,
        actor.space.0,
        list_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if !shareable {
        return Err(Problem::not_found());
    }
    if read(&mut tx, actor.space.0, &list_id, true)
        .await?
        .is_none()
    {
        return Err(Problem::conflict(
            "lists.not_shareable",
            "Only a list the service can read, shared by link or with anyone, can have a link.",
        ));
    }
    let token = secret::generate(LINK);
    sqlx::query!(
        "INSERT INTO list_links (digest, space_id, list_id) VALUES ($1, $2, $3)",
        secret::digest(&token),
        actor.space.0,
        list_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let path = format!("/v1/lists/linked/{token}");
    Ok((StatusCode::CREATED, Json(Link { token, path })))
}

/// Stop every link to one of the user's lists from working.
#[utoipa::path(
    delete,
    path = "/own/{list_id}/links",
    tag = "lists",
    params(("list_id" = String, Path, description = "The list."), Key),
    responses((status = 204))
)]
pub(crate) async fn remove_links(
    State(area): State<Lists>,
    actor: Actor,
    key: Key,
    InPath(list_id): InPath<String>,
) -> Result<Response> {
    let space = actor.space;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let removed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "DELETE FROM list_links WHERE space_id = $1 AND list_id = $2",
                    space.0,
                    list_id
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(removed)
}
