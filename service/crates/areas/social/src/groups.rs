//! Playgroups and testing teams: who is in them, and the decks a team tests against.
//!
//! A group's name and its gauntlets are shown to its members, so each passes moderation, and
//! one the check holds is seen by the group's owner alone until a person has looked.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, InPath, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{GAUNTLET, GROUP, Social};

/// The most letters a group's name has.
const NAME_MOST: usize = 80;

/// The most letters a format's name has.
const FORMAT_MOST: usize = 60;

/// The most archetypes one gauntlet names, and the most letters each name has.
const ARCHETYPES_MOST: usize = 100;
const ARCHETYPE_MOST: usize = 80;

/// A group to make.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewGroup {
    /// The group's name, up to eighty letters, shown to its members.
    #[schema(min_length = 1, max_length = 80)]
    pub name: String,
    /// `playgroup` or `testing_team`.
    pub kind: String,
}

/// A member of a group.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Member {
    /// The member's account.
    pub user_id: UserId,
    /// `owner` or `member`.
    pub role: String,
}

/// A group, as its members see it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GroupView {
    /// The group's id.
    pub group_id: Uuid,
    /// The member who made it, and may change it.
    pub owner_id: UserId,
    /// Its name.
    pub name: String,
    /// `playgroup` or `testing_team`.
    pub kind: String,
    /// `shown`, or `held` while the name waits for moderation or `hidden` by a decision,
    /// which only the owner sees.
    pub moderation: String,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Present when one group is read, and left out of the list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
}

/// One deck a group tests against.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Archetype {
    /// The archetype, as the group names it, up to eighty letters.
    #[schema(min_length = 1, max_length = 80)]
    pub name: String,
}

/// What a group tests against in one format.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Gauntlet {
    /// The format, such as `modern`.
    pub format: String,
    /// The archetypes, a hundred at most.
    #[schema(value_type = Vec<Archetype>)]
    pub archetypes: Value,
    /// `shown`, or `held` while it waits for moderation or `hidden` by a decision, which
    /// only the group's owner sees.
    pub moderation: String,
}

struct GroupRow {
    group_id: Uuid,
    owner_id: Uuid,
    name: String,
    kind: String,
    moderation: String,
    created_at: OffsetDateTime,
}

impl GroupRow {
    fn with(self, members: Vec<Member>) -> GroupView {
        GroupView {
            group_id: self.group_id,
            owner_id: UserId(self.owner_id),
            name: self.name,
            kind: self.kind,
            moderation: self.moderation,
            created_at: self.created_at,
            members,
        }
    }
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
        "SELECT group_id, owner_id, name, kind, moderation, created_at FROM playgroups ORDER BY group_id"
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

/// Make a group, which its maker owns and is the first member of. Its name passes moderation
/// before the members see it.
#[utoipa::path(
    post,
    path = "/playgroups",
    tag = "social",
    params(Key),
    request_body = NewGroup,
    responses((status = 201, body = GroupView))
)]
pub(crate) async fn create_group(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    Body(new): Body<NewGroup>,
) -> Result<Response> {
    let name = bounded("name", &new.name, NAME_MOST)?.to_owned();
    if !matches!(new.kind.as_str(), "playgroup" | "testing_team") {
        return Err(Problem::field_malformed("kind"));
    }
    let (owner, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let made = once(
        &mut tx,
        &actor,
        &key,
        new,
        StatusCode::CREATED,
        move |tx, new| {
            Box::pin(async move {
                let group_id = Uuid::now_v7();
                let state = moderation
                    .gate(tx, owner, GROUP, group_id, &name)
                    .await?
                    .as_str();
                let group = sqlx::query_as!(
                    GroupRow,
                    "INSERT INTO playgroups (group_id, owner_id, name, kind, moderation) \
                     VALUES ($1, $2, $3, $4, $5) \
                     RETURNING group_id, owner_id, name, kind, moderation, created_at",
                    group_id,
                    owner.0,
                    name,
                    new.kind,
                    state
                )
                .fetch_one(&mut **tx)
                .await?;
                sqlx::query!(
                    "INSERT INTO group_members (group_id, user_id, role) VALUES ($1, $2, 'owner')",
                    group_id,
                    owner.0
                )
                .execute(&mut **tx)
                .await?;
                let member = Member {
                    user_id: owner,
                    role: "owner".to_owned(),
                };
                Ok(group.with(vec![member]))
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(made)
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
        "SELECT group_id, owner_id, name, kind, moderation, created_at FROM playgroups WHERE group_id = $1",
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
    params(("group_id" = Uuid, Path, description = "The group."), Key),
    responses((status = 204))
)]
pub(crate) async fn delete_group(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath(group_id): InPath<Uuid>,
) -> Result<Response> {
    let owner = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let deleted = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                let deleted = sqlx::query!(
                    "DELETE FROM playgroups WHERE group_id = $1 AND owner_id = $2",
                    group_id,
                    owner.0
                )
                .execute(&mut **tx)
                .await?;
                if deleted.rows_affected() == 0 {
                    Err(Problem::not_found())
                } else {
                    Ok(())
                }
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(deleted)
}

/// Add a member to a group one owns. Someone who has blocked the owner cannot be added.
#[utoipa::path(
    put,
    path = "/playgroups/{group_id}/members/{user_id}",
    tag = "social",
    params(
        ("group_id" = Uuid, Path, description = "The group."),
        ("user_id" = UserId, Path, description = "The user to add."),
        Key
    ),
    responses((status = 204))
)]
pub(crate) async fn add_member(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath((group_id, member)): InPath<(Uuid, UserId)>,
) -> Result<Response> {
    if area
        .inner
        .moderation
        .has_blocked(member, actor.user)
        .await?
    {
        return Err(Problem::not_found());
    }
    let owner = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let added = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                // Row-level security lets only the group's owner write a member: for anyone
                // else the owner's check fails and no row is written.
                let added = sqlx::query!(
                    "INSERT INTO group_members (group_id, user_id, role) \
                     SELECT group_id, $2, 'member' FROM playgroups WHERE group_id = $1 AND owner_id = $3 \
                     ON CONFLICT DO NOTHING",
                    group_id,
                    member.0,
                    owner.0
                )
                .execute(&mut **tx)
                .await?;
                let owns = added.rows_affected() == 1
                    || sqlx::query_scalar!(
                        r#"SELECT EXISTS (SELECT FROM playgroups WHERE group_id = $1 AND owner_id = $2) AS "owns!""#,
                        group_id,
                        owner.0
                    )
                    .fetch_one(&mut **tx)
                    .await?;
                if owns {
                    Ok(())
                } else {
                    Err(Problem::not_found())
                }
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(added)
}

/// Remove a member from a group one owns, or leave a group oneself. The owner stays.
#[utoipa::path(
    delete,
    path = "/playgroups/{group_id}/members/{user_id}",
    tag = "social",
    params(
        ("group_id" = Uuid, Path, description = "The group."),
        ("user_id" = UserId, Path, description = "The member to remove."),
        Key
    ),
    responses((status = 204))
)]
pub(crate) async fn remove_member(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath((group_id, member)): InPath<(Uuid, UserId)>,
) -> Result<Response> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let removed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                let removed = sqlx::query!(
                    "DELETE FROM group_members WHERE group_id = $1 AND user_id = $2 AND role <> 'owner'",
                    group_id,
                    member.0
                )
                .execute(&mut **tx)
                .await?;
                if removed.rows_affected() == 0 {
                    Err(Problem::not_found())
                } else {
                    Ok(())
                }
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(removed)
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
        "SELECT format, archetypes, moderation FROM gauntlets WHERE group_id = $1 ORDER BY format",
        group_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(gauntlets))
}

/// Set what a group one owns tests against in a format. It passes moderation before the
/// members see it.
#[utoipa::path(
    put,
    path = "/playgroups/{group_id}/gauntlets/{format}",
    tag = "social",
    params(
        ("group_id" = Uuid, Path, description = "The group."),
        ("format" = String, Path, description = "The format, such as `modern`, up to sixty letters."),
        Key
    ),
    request_body = Vec<Archetype>,
    responses((status = 204))
)]
pub(crate) async fn write_gauntlet(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath((group_id, format)): InPath<(Uuid, String)>,
    Body(archetypes): Body<Vec<Archetype>>,
) -> Result<Response> {
    let format = bounded("format", &format, FORMAT_MOST)?.to_owned();
    if archetypes.len() > ARCHETYPES_MOST {
        return Err(Problem::field_malformed("archetypes").with("items_most", ARCHETYPES_MOST));
    }
    let names = archetypes
        .iter()
        .map(|archetype| bounded("name", &archetype.name, ARCHETYPE_MOST).map(str::to_owned))
        .collect::<Result<Vec<_>>>()?;
    let text = [format.clone()]
        .into_iter()
        .chain(names.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n");
    let stored: Value = names
        .into_iter()
        .map(|name| serde_json::json!({ "name": name }))
        .collect();
    let (owner, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let written = once(
        &mut tx,
        &actor,
        &key,
        archetypes,
        StatusCode::NO_CONTENT,
        move |tx, _archetypes| {
            Box::pin(async move {
                let found = sqlx::query!(
                    r#"SELECT (SELECT gauntlet_id FROM gauntlets WHERE group_id = $1 AND format = $2) AS gauntlet_id,
                              EXISTS (SELECT FROM playgroups WHERE group_id = $1 AND owner_id = $3) AS "owned!""#,
                    group_id,
                    format,
                    owner.0
                )
                .fetch_one(&mut **tx)
                .await?;
                if !found.owned {
                    return Err(Problem::not_found());
                }
                // A gauntlet keeps its id through its versions, so a decision about one
                // reaches the next.
                let gauntlet_id = found.gauntlet_id.unwrap_or_else(Uuid::now_v7);
                let state = moderation
                    .gate(tx, owner, GAUNTLET, gauntlet_id, &text)
                    .await?
                    .as_str();
                sqlx::query!(
                    "INSERT INTO gauntlets (gauntlet_id, group_id, format, archetypes, moderation) \
                     VALUES ($1, $2, $3, $4, $5) \
                     ON CONFLICT (group_id, format) DO UPDATE SET archetypes = EXCLUDED.archetypes, \
                         moderation = CASE WHEN gauntlets.moderation = 'hidden' THEN 'hidden' \
                                           ELSE EXCLUDED.moderation END",
                    gauntlet_id,
                    group_id,
                    format,
                    stored,
                    state
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(written)
}
