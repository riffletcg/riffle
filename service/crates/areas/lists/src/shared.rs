//! Lists others may read: public ones, ones shared with a group, ones shared by a secret
//! link, and ones their owner edits with someone.
//!
//! Row-level security decides who sees what. A list is in the answer only when its owner
//! reads it, it is public, the reader is in the group it is shared with or edits it with its
//! owner, or the request presents a link to it, and never while moderation holds or hides
//! it; its versions and their lines follow their list.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, secret};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::Lists;

/// A list as others see it, with its latest version when one is asked for.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SharedList {
    pub space_id: Uuid,
    pub list_id: String,
    pub name: String,
    pub game: String,
    pub kind: Option<String>,
    pub format: Option<String>,
    /// `private` (seen by its owner and whoever edits it with them), `link`, `group`, or
    /// `public`.
    pub visibility: String,
    /// The group it is shared with, when it is.
    pub group_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<SharedVersion>,
}

/// One saved version of a list: its text in the core's list format, and its lines.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SharedVersion {
    pub version_id: String,
    pub text: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub saved_at: Option<OffsetDateTime>,
    pub entries: Vec<SharedEntry>,
}

/// One line of a version, with the item its name matched in the release it was read
/// against.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SharedEntry {
    pub line: i32,
    pub count: i32,
    pub name: String,
    pub section: String,
    pub item_id: Option<String>,
}

/// A secret link to a list, shown once.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Link {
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
}

/// The prefix of a list link's token.
const LINK: &str = "rfl_list";

struct ListRow {
    space_id: Uuid,
    row_id: String,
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
            name: self.name.unwrap_or_default(),
            game: self.game.unwrap_or_default(),
            kind: self.kind,
            format: self.format,
            visibility: self.visibility.unwrap_or_default(),
            group_id: self.group_id,
            updated_at: self.updated_at,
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
        "SELECT space_id, row_id, name, game, kind, format, visibility, group_id, updated_at FROM lists \
         WHERE space_id = $1 AND row_id = $2 AND key_id IS NULL \
         AND (NOT $3 OR visibility IN ('link', 'public'))",
        space,
        list_id,
        shared_only
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let latest = sqlx::query!(
        r#"SELECT row_id, text AS "text!", saved_at FROM list_versions
           WHERE space_id = $1 AND list_id = $2 AND key_id IS NULL ORDER BY number DESC LIMIT 1"#,
        space,
        list_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let version = match latest {
        Some(latest) => {
            let entries = sqlx::query_as!(
                SharedEntry,
                "SELECT line, count, name, section, item_id FROM list_entries \
                 WHERE space_id = $1 AND version_id = $2 ORDER BY line",
                space,
                latest.row_id
            )
            .fetch_all(&mut *tx)
            .await?;
            Some(SharedVersion {
                version_id: latest.row_id,
                text: latest.text,
                saved_at: latest.saved_at,
                entries,
            })
        }
        None => None,
    };
    Ok(Some(SharedList {
        version,
        ..found.shown()
    }))
}

/// Public lists, newest first.
#[utoipa::path(
    get,
    path = "/public",
    tag = "lists",
    params(PublicAsked, PageRequest),
    responses((status = 200, body = Page<SharedList>))
)]
pub(crate) async fn list_public(
    State(area): State<Lists>,
    InQuery(asked): InQuery<PublicAsked>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<SharedList>>> {
    let after: Option<(OffsetDateTime, Uuid, String)> = page.after()?;
    let (at, space, row) = after.map_or((None, None, None), |(at, space, row)| {
        (Some(at), Some(space), Some(row))
    });
    let mut tx = area.inner.db.begin().await?;
    let rows = sqlx::query_as!(
        ListRow,
        "SELECT space_id, row_id, name, game, kind, format, visibility, group_id, updated_at FROM lists \
         WHERE visibility = 'public' AND ($1::text IS NULL OR game = $1) \
         AND ($2::timestamptz IS NULL OR (updated_at, space_id, row_id) < ($2, $3, $4)) \
         ORDER BY updated_at DESC, space_id DESC, row_id DESC LIMIT $5",
        asked.game,
        at,
        space,
        row,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    let lists = rows.into_iter().map(ListRow::shown).collect();
    Ok(Json(Page::new(lists, page.size(), |list: &SharedList| {
        (list.updated_at, list.space_id, list.list_id.clone())
    })))
}

/// A list the reader may read, with its latest version: their own, a public one, one shared
/// with a group they are in, or one they edit with its owner.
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
    let mut tx = area.reading(actor.as_ref()).await?;
    let list = read(&mut tx, space.0, &list_id, false).await?;
    list.map(Json).ok_or_else(Problem::not_found)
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
    let mut tx = area.inner.db.presenting(&secret::digest(&token)).await?;
    let linked =
        sqlx::query!("SELECT space_id, list_id FROM list_links WHERE digest = kernel.presented()")
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(Problem::not_found)?;
    let list = read(&mut tx, linked.space_id, &linked.list_id, true).await?;
    list.map(Json).ok_or_else(Problem::not_found)
}

/// Make a secret link to one of the user's lists, which must be readable and shared by link
/// or with anyone. The token is shown only now.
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
    params(("list_id" = String, Path, description = "The list.")),
    responses((status = 204))
)]
pub(crate) async fn remove_links(
    State(area): State<Lists>,
    actor: Actor,
    InPath(list_id): InPath<String>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "DELETE FROM list_links WHERE space_id = $1 AND list_id = $2",
        actor.space.0,
        list_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
