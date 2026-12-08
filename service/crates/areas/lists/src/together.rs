//! Editing a list with its owner.
//!
//! The owner names someone they share a group with, who may then read the list and save new
//! versions of it. A version saved this way is a change in the owner's space like any other,
//! numbered in the owner's sequence and logged where the owner's devices pull it, so each of
//! them takes it up live, as they take up one of their own.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_core_api::{Answer, Change};
use riffle_service_changes::kinds::LIST_VERSIONS;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, UserId};
use riffle_service_notifications::{Notice, kinds};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Lists, shared};

/// Someone who edits a list with its owner.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Collaborator {
    /// Who edits the list.
    pub user_id: Uuid,
    /// `editor`.
    pub role: String,
    /// When the owner asked them.
    #[serde(with = "time::serde::rfc3339")]
    pub added_at: OffsetDateTime,
}

/// A new version of a list, made on the collaborator's device as the core makes one.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewVersion {
    /// The change, in the owner's space, that makes the version.
    #[schema(value_type = Object)]
    pub change: Change,
}

/// The answer to the change, as sync would give it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Saved {
    /// Whether the version was kept, and if not, why.
    #[schema(value_type = Object)]
    pub answer: Answer,
}

/// The people who edit one of the user's lists with them.
#[utoipa::path(get, path = "/own/{list_id}/collaborators", tag = "lists",
    params(("list_id" = String, Path, description = "The list.")),
    responses((status = 200, body = [Collaborator])))]
pub(crate) async fn list_collaborators(
    State(area): State<Lists>,
    actor: Actor,
    InPath(list_id): InPath<String>,
) -> Result<Json<Vec<Collaborator>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let collaborators = sqlx::query_as!(
        Collaborator,
        "SELECT user_id, role, added_at FROM list_collaborators WHERE space_id = $1 AND list_id = $2 \
         ORDER BY added_at",
        actor.space.0,
        list_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(collaborators))
}

/// Ask someone the user shares a group with to edit one of their readable lists with them.
/// They are told.
#[utoipa::path(put, path = "/own/{list_id}/collaborators/{user_id}", tag = "lists",
    params(("list_id" = String, Path, description = "The list."), ("user_id" = UserId, Path, description = "Who is asked."), Key),
    responses((status = 204)))]
pub(crate) async fn add_collaborator(
    State(area): State<Lists>,
    actor: Actor,
    key: Key,
    InPath((list_id, user)): InPath<(String, UserId)>,
) -> Result<Response> {
    area.public_content_on()?;
    if user == actor.user || !area.inner.social.share_a_group(actor.user, user).await? {
        return Err(Problem::not_found());
    }
    let space = actor.space;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let added = once(&mut tx, &actor, &key, (), StatusCode::NO_CONTENT, move |tx, ()| {
        Box::pin(async move {
        let list = shared::read(tx, space.0, &list_id, false)
            .await?
            .ok_or_else(Problem::not_found)?;
        sqlx::query!(
            "INSERT INTO list_collaborators (space_id, list_id, user_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
            space.0,
            list_id,
            user.0
        )
        .execute(&mut **tx)
        .await?;
        let notice = Notice {
            kind: &kinds::COLLABORATOR_ADDED,
            payload: json!({ "space_id": space, "list_id": &list_id, "name": list.name }),
        };
        riffle_service_notifications::notice(tx, user, &notice).await
    })})
    .await?;
    tx.commit().await?;
    Ok(added)
}

/// Stop someone editing one of the user's lists.
#[utoipa::path(delete, path = "/own/{list_id}/collaborators/{user_id}", tag = "lists",
    params(("list_id" = String, Path, description = "The list."), ("user_id" = UserId, Path, description = "Who edits it."), Key),
    responses((status = 204)))]
pub(crate) async fn remove_collaborator(
    State(area): State<Lists>,
    actor: Actor,
    key: Key,
    InPath((list_id, user)): InPath<(String, UserId)>,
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
            "DELETE FROM list_collaborators WHERE space_id = $1 AND list_id = $2 AND user_id = $3",
            space.0,
            list_id,
            user.0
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

/// Save a new version of a list the reader edits with its owner. Only a readable version
/// of that list is taken. Sending the same change again is safe without an idempotency key:
/// sync answers a change it already holds by its id.
#[utoipa::path(post, path = "/spaces/{space_id}/lists/{list_id}/versions", tag = "lists",
    params(("space_id" = SpaceId, Path, description = "The owner's space."), ("list_id" = String, Path, description = "The list.")),
    request_body = NewVersion, responses((status = 200, body = Saved)))]
pub(crate) async fn save_version(
    State(area): State<Lists>,
    actor: Actor,
    InPath((space, list_id)): InPath<(SpaceId, String)>,
    Body(new): Body<NewVersion>,
) -> Result<Json<Saved>> {
    area.public_content_on()?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let editor = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT FROM list_collaborators WHERE space_id = $1 AND list_id = $2 AND user_id = $3)
           AS "editor!""#,
        space.0,
        list_id,
        actor.user.0
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    if !editor {
        return Err(Problem::not_found());
    }
    let change = new.change;
    let fields: Option<Value> = change
        .payload
        .as_deref()
        .and_then(|payload| serde_json::from_str(payload).ok());
    let of_this_list = fields
        .as_ref()
        .is_some_and(|fields| fields["list_id"] == list_id.as_str());
    if change.entity != LIST_VERSIONS || change.key_id.is_some() || !of_this_list {
        return Err(Problem::invalid(
            "lists.not_a_version",
            "Only a readable new version of this list can be saved here.",
        ));
    }
    let answers = area.inner.changes.push(&actor, space, &[change]).await?;
    let answer = answers.into_iter().next().ok_or_else(Problem::not_found)?;
    Ok(Json(Saved { answer }))
}
