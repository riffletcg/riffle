//! Playgroups and testing teams: who is in them, and the decks a team tests against.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Social;

/// A group to make.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewGroup {
    pub name: String,
    /// `playgroup` or `testing_team`.
    pub kind: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Member {
    pub user_id: UserId,
    /// `owner` or `member`.
    pub role: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GroupView {
    pub group_id: Uuid,
    pub owner_id: UserId,
    pub name: String,
    pub kind: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Present when one group is read, and left out of the list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
}

/// What a group tests against in one format.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Gauntlet {
    pub format: String,
    /// The archetypes, as the group names them.
    #[schema(value_type = Vec<Object>)]
    pub archetypes: Value,
}

struct GroupRow {
    group_id: Uuid,
    owner_id: Uuid,
    name: String,
    kind: String,
    created_at: OffsetDateTime,
}

impl GroupRow {
    fn with(self, members: Vec<Member>) -> GroupView {
        GroupView {
            group_id: self.group_id,
            owner_id: UserId(self.owner_id),
            name: self.name,
            kind: self.kind,
            created_at: self.created_at,
            members,
        }
    }
}

fn malformed(field: &str) -> Problem {
    Problem::invalid(
        "request.field_malformed",
        "A field is not in the form it must take.",
    )
    .with("field", field)
}

/// The groups the user is in.
#[utoipa::path(get, path = "/playgroups", tag = "social", responses((status = 200, body = [GroupView])))]
pub(crate) async fn list_groups(
    State(area): State<Social>,
    actor: Actor,
) -> Result<Json<Vec<GroupView>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let groups = sqlx::query_as!(
        GroupRow,
        "SELECT group_id, owner_id, name, kind, created_at FROM playgroups ORDER BY group_id"
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(
        groups
            .into_iter()
            .map(|group| group.with(Vec::new()))
            .collect(),
    ))
}

/// Make a group, which its maker owns and is the first member of.
#[utoipa::path(
    post,
    path = "/playgroups",
    tag = "social",
    request_body = NewGroup,
    responses((status = 201, body = GroupView))
)]
pub(crate) async fn create_group(
    State(area): State<Social>,
    actor: Actor,
    Body(body): Body<NewGroup>,
) -> Result<Response> {
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 80 || area.inner.moderation.holds_word(name) {
        return Err(malformed("name"));
    }
    if !matches!(body.kind.as_str(), "playgroup" | "testing_team") {
        return Err(malformed("kind"));
    }
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let group = sqlx::query_as!(
        GroupRow,
        "INSERT INTO playgroups (group_id, owner_id, name, kind) VALUES ($1, $2, $3, $4) \
         RETURNING group_id, owner_id, name, kind, created_at",
        Uuid::now_v7(),
        actor.user.0,
        name,
        body.kind
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO group_members (group_id, user_id, role) VALUES ($1, $2, 'owner')",
        group.group_id,
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let owner = Member {
        user_id: actor.user,
        role: "owner".to_owned(),
    };
    Ok((StatusCode::CREATED, Json(group.with(vec![owner]))).into_response())
}

/// One group and its members, for a member.
#[utoipa::path(
    get,
    path = "/playgroups/{group_id}",
    tag = "social",
    params(("group_id" = Uuid, Path, description = "The group.")),
    responses((status = 200, body = GroupView))
)]
pub(crate) async fn read_group(
    State(area): State<Social>,
    actor: Actor,
    InPath(group_id): InPath<Uuid>,
) -> Result<Json<GroupView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let group = sqlx::query_as!(
        GroupRow,
        "SELECT group_id, owner_id, name, kind, created_at FROM playgroups WHERE group_id = $1",
        group_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    let members = sqlx::query!(
        "SELECT user_id, role FROM group_members WHERE group_id = $1 ORDER BY joined_at, user_id",
        group_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let members = members
        .into_iter()
        .map(|row| Member {
            user_id: UserId(row.user_id),
            role: row.role,
        })
        .collect();
    Ok(Json(group.with(members)))
}

/// Delete a group one owns, with its members and gauntlets.
#[utoipa::path(
    delete,
    path = "/playgroups/{group_id}",
    tag = "social",
    params(("group_id" = Uuid, Path, description = "The group.")),
    responses((status = 204))
)]
pub(crate) async fn delete_group(
    State(area): State<Social>,
    actor: Actor,
    InPath(group_id): InPath<Uuid>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let deleted = sqlx::query!(
        "DELETE FROM playgroups WHERE group_id = $1 AND owner_id = $2",
        group_id,
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if deleted.rows_affected() == 0 {
        Err(Problem::not_found())
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

/// Add a member to a group one owns. Someone who has blocked the owner cannot be added.
#[utoipa::path(
    put,
    path = "/playgroups/{group_id}/members/{user_id}",
    tag = "social",
    params(
        ("group_id" = Uuid, Path, description = "The group."),
        ("user_id" = UserId, Path, description = "The user to add.")
    ),
    responses((status = 204))
)]
pub(crate) async fn add_member(
    State(area): State<Social>,
    actor: Actor,
    InPath((group_id, member)): InPath<(Uuid, UserId)>,
) -> Result<StatusCode> {
    if area
        .inner
        .moderation
        .has_blocked(member, actor.user)
        .await?
    {
        return Err(Problem::not_found());
    }
    let mut tx = area.inner.db.acting_as(&actor).await?;
    // Row-level security lets only the group's owner write a member: for anyone else the
    // owner's check fails and no row is written.
    let added = sqlx::query!(
        "INSERT INTO group_members (group_id, user_id, role) \
         SELECT group_id, $2, 'member' FROM playgroups WHERE group_id = $1 AND owner_id = $3 \
         ON CONFLICT DO NOTHING",
        group_id,
        member.0,
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    let owns = added.rows_affected() == 1
        || sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT FROM playgroups WHERE group_id = $1 AND owner_id = $2) AS "owns!""#,
            group_id,
            actor.user.0
        )
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    if owns {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Problem::not_found())
    }
}

/// Remove a member from a group one owns, or leave a group oneself. The owner stays.
#[utoipa::path(
    delete,
    path = "/playgroups/{group_id}/members/{user_id}",
    tag = "social",
    params(
        ("group_id" = Uuid, Path, description = "The group."),
        ("user_id" = UserId, Path, description = "The member to remove.")
    ),
    responses((status = 204))
)]
pub(crate) async fn remove_member(
    State(area): State<Social>,
    actor: Actor,
    InPath((group_id, member)): InPath<(Uuid, UserId)>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let removed = sqlx::query!(
        "DELETE FROM group_members WHERE group_id = $1 AND user_id = $2 AND role <> 'owner'",
        group_id,
        member.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if removed.rows_affected() == 0 {
        Err(Problem::not_found())
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

/// A group's gauntlets, for a member.
#[utoipa::path(
    get,
    path = "/playgroups/{group_id}/gauntlets",
    tag = "social",
    params(("group_id" = Uuid, Path, description = "The group.")),
    responses((status = 200, body = [Gauntlet]))
)]
pub(crate) async fn list_gauntlets(
    State(area): State<Social>,
    actor: Actor,
    InPath(group_id): InPath<Uuid>,
) -> Result<Json<Vec<Gauntlet>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let gauntlets = sqlx::query_as!(
        Gauntlet,
        "SELECT format, archetypes FROM gauntlets WHERE group_id = $1 ORDER BY format",
        group_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(gauntlets))
}

/// Set what a group one owns tests against in a format.
#[utoipa::path(
    put,
    path = "/playgroups/{group_id}/gauntlets/{format}",
    tag = "social",
    params(
        ("group_id" = Uuid, Path, description = "The group."),
        ("format" = String, Path, description = "The format, such as `modern`.")
    ),
    request_body = Vec<Object>,
    responses((status = 204))
)]
pub(crate) async fn write_gauntlet(
    State(area): State<Social>,
    actor: Actor,
    InPath((group_id, format)): InPath<(Uuid, String)>,
    Body(archetypes): Body<Vec<Value>>,
) -> Result<StatusCode> {
    if archetypes.len() > 100 || format.is_empty() || format.len() > 60 {
        return Err(malformed("archetypes"));
    }
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let written = sqlx::query!(
        "INSERT INTO gauntlets (group_id, format, archetypes) \
         SELECT group_id, $2, $3 FROM playgroups WHERE group_id = $1 AND owner_id = $4 \
         ON CONFLICT (group_id, format) DO UPDATE SET archetypes = EXCLUDED.archetypes",
        group_id,
        format,
        Value::Array(archetypes),
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if written.rows_affected() == 0 {
        Err(Problem::not_found())
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}
