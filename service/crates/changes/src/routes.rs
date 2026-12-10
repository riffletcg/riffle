//! The routes a device syncs through, under `/v1/sync/{space_id}`.
//!
//! Asking what a space holds answers a space whose account was erased as erased, signed in or
//! not, since erasure ends every session: a device that was away when it happened learns of
//! it there and empties itself. Anything else needs the space's own signed-in user, or a
//! member of the staff of the store a business space is, and a token made for both lists and
//! the collection, since sync carries both. A push is refused
//! signed out before its body is read or the database asked anything.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::response::sse::Event;
use riffle_core_api::{Answer, Change, EntityDigest, PullKind, Pulled};
use riffle_service_channel as live;
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId};
use serde::{Deserialize, Serialize};
use tokio_stream::StreamExt;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::{Changes, topic};

/// What a device sends.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Sent {
    /// The changes, in the order they were made, as the core's contract gives them.
    #[schema(value_type = Vec<Object>)]
    pub changes: Vec<Change>,
}

/// The answer to each change, in the order sent.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Pushed {
    #[schema(value_type = Vec<Object>)]
    pub answers: Vec<Answer>,
}

/// The digest of each entity's rows when the space stands at a number.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Digests {
    pub number: u64,
    #[schema(value_type = Vec<Object>)]
    pub entities: Vec<EntityDigest>,
}

/// What a device asks for.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Asked {
    /// The number of the last checkpoint the device applied.
    #[serde(default)]
    pub after: u64,
    /// Present to ask for every row of the space as it stands, in place of the changes.
    pub snapshot: Option<String>,
}

impl Changes {
    /// The routes, to be served under `/v1/sync`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(pull, push))
            .routes(routes!(digests))
            .routes(routes!(stream))
            .with_state(self.clone())
    }
}

/// The signed-in user who may sync the space, holding what a sync needs.
async fn owner(
    changes: &Changes,
    actor: Option<Actor>,
    space: SpaceId,
    writes: bool,
) -> Result<Actor> {
    held(
        changes,
        actor.ok_or_else(Problem::unauthenticated)?,
        space,
        writes,
    )
    .await
}

/// The user, when they may sync the space and hold what a sync needs.
async fn held(changes: &Changes, actor: Actor, space: SpaceId, writes: bool) -> Result<Actor> {
    if !changes.may_sync(&actor, space).await? {
        return Err(Problem::not_found());
    }
    let right = if writes { "write" } else { "read" };
    for area in ["lists", "collection"] {
        let scope = format!("{area}:{right}");
        if !actor.allows(&scope) {
            return Err(Problem::new(
                StatusCode::FORBIDDEN,
                "request.scope_required",
                "This token was not made for this.",
            )
            .with("scope", scope));
        }
    }
    Ok(actor)
}

/// Send changes, each answered in the order sent: accepted with its number and version,
/// stale with the row as it stands, gone, refused with a code, refused until the client is
/// updated, or erased. Sending a change again gets its first answer.
#[utoipa::path(
    post,
    path = "/{space_id}/changes",
    tag = "sync",
    params(("space_id" = SpaceId, Path, description = "The space.")),
    request_body = Sent,
    responses((status = 200, body = Pushed))
)]
async fn push(
    State(changes): State<Changes>,
    actor: Actor,
    InPath(space): InPath<SpaceId>,
    Body(sent): Body<Sent>,
) -> Result<Json<Pushed>> {
    let actor = held(&changes, actor, space, true).await?;
    let answers = changes.push(&actor, space, &sent.changes).await?;
    Ok(Json(Pushed { answers }))
}

/// What the space holds since a checkpoint, or the whole space with `snapshot`.
#[utoipa::path(
    get,
    path = "/{space_id}/changes",
    tag = "sync",
    params(("space_id" = SpaceId, Path, description = "The space."), Asked),
    responses((status = 200, body = Object))
)]
async fn pull(
    State(changes): State<Changes>,
    actor: Option<Actor>,
    InPath(space): InPath<SpaceId>,
    InQuery(asked): InQuery<Asked>,
) -> Result<Json<Pulled>> {
    if changes.erased(space).await? {
        return Ok(Json(Pulled {
            kind: PullKind::Erased,
            number: 0,
            changes: Vec::new(),
        }));
    }
    let actor = owner(&changes, actor, space, false).await?;
    let pulled = match asked.snapshot {
        Some(_) => changes.snapshot(&actor, space).await?,
        None => changes.pull(&actor, space, asked.after).await?,
    };
    Ok(Json(pulled))
}

/// The digest of each entity's rows, and the number the space stands at, for a device to
/// hold its own against after a checkpoint.
#[utoipa::path(
    get,
    path = "/{space_id}/digests",
    tag = "sync",
    params(("space_id" = SpaceId, Path, description = "The space.")),
    responses((status = 200, body = Digests))
)]
async fn digests(
    State(changes): State<Changes>,
    actor: Option<Actor>,
    InPath(space): InPath<SpaceId>,
) -> Result<Json<Digests>> {
    if changes.erased(space).await? {
        return Err(Problem::new(
            StatusCode::GONE,
            "sync.erased",
            "The account was erased.",
        ));
    }
    let actor = owner(&changes, actor, space, false).await?;
    let digests = changes
        .digests(&actor, space)
        .await?
        .ok_or_else(Problem::not_found)?;
    Ok(Json(digests))
}

/// The number the space reaches each time a change is accepted, as server-sent events. The
/// change log is the durable copy: a device that misses one pulls what it lacks.
#[utoipa::path(
    get,
    path = "/{space_id}/stream",
    tag = "sync",
    params(("space_id" = SpaceId, Path, description = "The space.")),
    responses((status = 200, content_type = "text/event-stream", body = String))
)]
async fn stream(
    State(changes): State<Changes>,
    actor: Option<Actor>,
    InPath(space): InPath<SpaceId>,
) -> Result<Response> {
    owner(&changes, actor, space, false).await?;
    let numbers = live::follow(changes.inner.channel.as_ref(), "sync", &topic(space))?;
    Ok(live::stream(numbers.map(|number| {
        Event::default().event("number").data(number.to_string())
    })))
}
