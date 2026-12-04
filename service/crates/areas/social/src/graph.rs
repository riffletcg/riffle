//! Following, likes, and comments.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use riffle_service_moderation::Verdict;
use riffle_service_notifications::Notice;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{COMMENT, COMMENTS, PROFILE, Social};

/// Follow a user who has a profile the follower can see.
#[utoipa::path(
    put,
    path = "/follows/{user_id}",
    tag = "social",
    params(("user_id" = UserId, Path, description = "The user to follow.")),
    responses((status = 204))
)]
pub(crate) async fn follow(
    State(area): State<Social>,
    actor: Actor,
    InPath(followed): InPath<UserId>,
) -> Result<StatusCode> {
    if followed == actor.user {
        return Err(Problem::invalid("social.own", "This is your own."));
    }
    area.can_see(&actor, PROFILE, followed.0).await?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let added = sqlx::query!(
        "INSERT INTO follows (follower_id, followed_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        actor.user.0,
        followed.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if added.rows_affected() == 1 {
        let notice = Notice {
            kind: "social.followed",
            payload: serde_json::json!({ "follower_id": actor.user }),
            summary: "Someone followed you on Riffle.".to_owned(),
        };
        area.inner.notifications.notify(followed, &notice).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Stop following a user.
#[utoipa::path(
    delete,
    path = "/follows/{user_id}",
    tag = "social",
    params(("user_id" = UserId, Path, description = "The user to stop following.")),
    responses((status = 204))
)]
pub(crate) async fn unfollow(
    State(area): State<Social>,
    actor: Actor,
    InPath(followed): InPath<UserId>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "DELETE FROM follows WHERE follower_id = $1 AND followed_id = $2",
        actor.user.0,
        followed.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Everyone the user follows.
#[utoipa::path(get, path = "/following", tag = "social", responses((status = 200, body = [UserId])))]
pub(crate) async fn list_following(
    State(area): State<Social>,
    actor: Actor,
) -> Result<Json<Vec<UserId>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let followed = sqlx::query_scalar!(
        "SELECT followed_id FROM follows WHERE follower_id = $1 ORDER BY created_at, followed_id",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(followed.into_iter().map(UserId).collect()))
}

/// Everyone who follows the user.
#[utoipa::path(get, path = "/followers", tag = "social", responses((status = 200, body = [UserId])))]
pub(crate) async fn list_followers(
    State(area): State<Social>,
    actor: Actor,
) -> Result<Json<Vec<UserId>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let followers = sqlx::query_scalar!(
        "SELECT follower_id FROM follows WHERE followed_id = $1 ORDER BY created_at, follower_id",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(followers.into_iter().map(UserId).collect()))
}

/// How many people like a thing, and whether the viewer is one of them.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Likes {
    pub count: i64,
    pub liked: bool,
}

/// The likes on a thing.
#[utoipa::path(
    get,
    path = "/likes/{kind}/{target_id}",
    tag = "social",
    params(
        ("kind" = String, Path, description = "The kind of thing, such as `social.profile`."),
        ("target_id" = Uuid, Path, description = "The thing.")
    ),
    responses((status = 200, body = Likes))
)]
pub(crate) async fn read_likes(
    State(area): State<Social>,
    viewer: Option<Actor>,
    InPath((kind, target_id)): InPath<(String, Uuid)>,
) -> Result<Json<Likes>> {
    let viewer = viewer.map(|viewer| viewer.user.0);
    let likes = sqlx::query_as!(
        Likes,
        r#"SELECT count(*) AS "count!", coalesce(bool_or(user_id = $3), false) AS "liked!"
           FROM likes WHERE kind = $1 AND target_id = $2"#,
        kind,
        target_id,
        viewer
    )
    .fetch_one(area.inner.db.pool())
    .await?;
    Ok(Json(likes))
}

/// Like a thing the user can see.
#[utoipa::path(
    put,
    path = "/likes/{kind}/{target_id}",
    tag = "social",
    params(
        ("kind" = String, Path, description = "The kind of thing."),
        ("target_id" = Uuid, Path, description = "The thing.")
    ),
    responses((status = 204))
)]
pub(crate) async fn like(
    State(area): State<Social>,
    actor: Actor,
    InPath((kind, target_id)): InPath<(String, Uuid)>,
) -> Result<StatusCode> {
    area.can_see(&actor, &kind, target_id).await?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "INSERT INTO likes (user_id, kind, target_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        actor.user.0,
        kind,
        target_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Take a like back.
#[utoipa::path(
    delete,
    path = "/likes/{kind}/{target_id}",
    tag = "social",
    params(
        ("kind" = String, Path, description = "The kind of thing."),
        ("target_id" = Uuid, Path, description = "The thing.")
    ),
    responses((status = 204))
)]
pub(crate) async fn unlike(
    State(area): State<Social>,
    actor: Actor,
    InPath((kind, target_id)): InPath<(String, Uuid)>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "DELETE FROM likes WHERE user_id = $1 AND kind = $2 AND target_id = $3",
        actor.user.0,
        kind,
        target_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A comment to add.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewComment {
    pub kind: String,
    pub target_id: Uuid,
    pub body: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CommentView {
    pub comment_id: Uuid,
    pub author_id: UserId,
    pub body: String,
    /// `shown`, or for its author alone `held` or `hidden`.
    pub state: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// Which thing's comments to read.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CommentsOn {
    pub kind: String,
    pub target_id: Uuid,
}

impl Social {
    fn comments_on(&self) -> Result<()> {
        if self.inner.flags.is_on(&COMMENTS) {
            Ok(())
        } else {
            Err(Problem::new(
                StatusCode::NOT_FOUND,
                "social.comments_off",
                "Comments are not open yet.",
            ))
        }
    }
}

/// The comments on a thing, oldest first, without those of anyone the viewer has blocked.
#[utoipa::path(
    get,
    path = "/comments",
    tag = "social",
    params(CommentsOn, PageRequest),
    responses((status = 200, body = Page<CommentView>))
)]
pub(crate) async fn list_comments(
    State(area): State<Social>,
    viewer: Option<Actor>,
    InQuery(on): InQuery<CommentsOn>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<CommentView>>> {
    area.comments_on()?;
    let blocked: Vec<Uuid> = match &viewer {
        Some(viewer) => area
            .inner
            .moderation
            .blocked_by(viewer.user)
            .await?
            .into_iter()
            .map(|user| user.0)
            .collect(),
        None => Vec::new(),
    };
    let mut tx = match &viewer {
        Some(viewer) => area.inner.db.acting_as(viewer).await?,
        None => area.inner.db.begin().await?,
    };
    let comments = sqlx::query_as!(
        CommentView,
        "SELECT comment_id, author_id, body, state, created_at FROM comments \
         WHERE kind = $1 AND target_id = $2 AND ($3::uuid IS NULL OR comment_id > $3) \
           AND author_id <> ALL ($4) \
         ORDER BY comment_id LIMIT $5",
        on.kind,
        on.target_id,
        page.after::<Uuid>()?,
        &blocked,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(comments, page.size(), |comment| {
        comment.comment_id
    })))
}

/// Comment on a thing the user can see. The words pass the automatic check first; a
/// comment the check holds is shown to nobody but its author until a person has looked.
#[utoipa::path(
    post,
    path = "/comments",
    tag = "social",
    request_body = NewComment,
    responses((status = 201, body = CommentView))
)]
pub(crate) async fn comment(
    State(area): State<Social>,
    actor: Actor,
    Body(body): Body<NewComment>,
) -> Result<Response> {
    area.comments_on()?;
    let text = body.body.trim();
    if text.is_empty() || text.chars().count() > 4000 {
        return Err(Problem::invalid(
            "request.field_malformed",
            "A field is not in the form it must take.",
        )
        .with("field", "body"));
    }
    area.can_see(&actor, &body.kind, body.target_id).await?;
    let comment_id = Uuid::now_v7();
    let state = match area
        .inner
        .moderation
        .check(actor.user, COMMENT, comment_id, text)
        .await?
    {
        Verdict::Shown => "shown",
        Verdict::Held => "held",
    };
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let added = sqlx::query_as!(
        CommentView,
        "INSERT INTO comments (comment_id, author_id, kind, target_id, body, state) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING comment_id, author_id, body, state, created_at",
        comment_id,
        actor.user.0,
        body.kind,
        body.target_id,
        text,
        state
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(added)).into_response())
}

/// Delete one's own comment.
#[utoipa::path(
    delete,
    path = "/comments/{comment_id}",
    tag = "social",
    params(("comment_id" = Uuid, Path, description = "The comment.")),
    responses((status = 204))
)]
pub(crate) async fn delete_comment(
    State(area): State<Social>,
    actor: Actor,
    InPath(comment_id): InPath<Uuid>,
) -> Result<StatusCode> {
    area.comments_on()?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let deleted = sqlx::query!(
        "DELETE FROM comments WHERE comment_id = $1 AND author_id = $2",
        comment_id,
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
