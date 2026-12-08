//! Following, likes, and comments.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use riffle_service_notifications::{Notice, kinds};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{COMMENT, COMMENTS, PROFILE, Social};

/// The most letters a comment has.
const COMMENT_MOST: usize = 4000;

/// Follow a user who has a profile the follower can see. They are told.
#[utoipa::path(
    put,
    path = "/follows/{user_id}",
    tag = "social",
    params(("user_id" = UserId, Path, description = "The user to follow."), Key),
    responses((status = 204))
)]
pub(crate) async fn follow(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath(followed): InPath<UserId>,
) -> Result<Response> {
    if followed == actor.user {
        return Err(Problem::invalid("social.own", "This is your own."));
    }
    area.can_see(Some(&actor), PROFILE, followed.0).await?;
    let follower = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let followed_now = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                let added = sqlx::query!(
                    "INSERT INTO follows (follower_id, followed_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    follower.0,
                    followed.0
                )
                .execute(&mut **tx)
                .await?;
                if added.rows_affected() == 1 {
                    let notice = Notice {
                        kind: &kinds::FOLLOWED,
                        payload: serde_json::json!({ "follower_id": follower }),
                    };
                    riffle_service_notifications::notice(tx, followed, &notice).await?;
                }
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(followed_now)
}

/// Stop following a user.
#[utoipa::path(
    delete,
    path = "/follows/{user_id}",
    tag = "social",
    params(("user_id" = UserId, Path, description = "The user to stop following."), Key),
    responses((status = 204))
)]
pub(crate) async fn unfollow(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath(followed): InPath<UserId>,
) -> Result<Response> {
    let follower = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let unfollowed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "DELETE FROM follows WHERE follower_id = $1 AND followed_id = $2",
                    follower.0,
                    followed.0
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(unfollowed)
}

/// One person in a list of who follows whom, with when the following began.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Follow {
    /// The person followed, or following.
    pub user_id: UserId,
    /// When the following began.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// Where a page of follows starts: after this moment and person.
type FollowPosition = (OffsetDateTime, Uuid);

fn position(follow: &Follow) -> FollowPosition {
    (follow.created_at, follow.user_id.0)
}

/// Everyone the user follows, longest followed first.
#[utoipa::path(
    get,
    path = "/following",
    tag = "social",
    params(PageRequest),
    responses((status = 200, body = Page<Follow>))
)]
pub(crate) async fn list_following(
    State(area): State<Social>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<Follow>>> {
    let (at, after) = page.after::<FollowPosition>()?.unzip();
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let followed = sqlx::query_as!(
        Follow,
        r#"SELECT followed_id AS "user_id: UserId", created_at FROM follows
           WHERE follower_id = $1
             AND ($2::timestamptz IS NULL OR (created_at, followed_id) > ($2, $3))
           ORDER BY created_at, followed_id LIMIT $4"#,
        actor.user.0,
        at,
        after,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(followed, page.size(), position)))
}

/// Everyone who follows the user, longest following first.
#[utoipa::path(
    get,
    path = "/followers",
    tag = "social",
    params(PageRequest),
    responses((status = 200, body = Page<Follow>))
)]
pub(crate) async fn list_followers(
    State(area): State<Social>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<Follow>>> {
    let (at, after) = page.after::<FollowPosition>()?.unzip();
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let followers = sqlx::query_as!(
        Follow,
        r#"SELECT follower_id AS "user_id: UserId", created_at FROM follows
           WHERE followed_id = $1
             AND ($2::timestamptz IS NULL OR (created_at, follower_id) > ($2, $3))
           ORDER BY created_at, follower_id LIMIT $4"#,
        actor.user.0,
        at,
        after,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(followers, page.size(), position)))
}

/// How many people like a thing, and whether the viewer is one of them.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Likes {
    /// How many like it.
    pub count: i64,
    /// Whether the viewer does; never, for someone signed out.
    pub liked: bool,
}

/// The likes on a thing the viewer may see. It needs no account to read those on something
/// public.
#[utoipa::path(
    get,
    path = "/likes/{kind}/{target_id}",
    tag = "social",
    params(
        ("kind" = String, Path, description = "The kind of thing, such as `social.profile` or `events.event`."),
        ("target_id" = Uuid, Path, description = "The thing.")
    ),
    responses((status = 200, body = Likes))
)]
pub(crate) async fn read_likes(
    State(area): State<Social>,
    viewer: Option<Actor>,
    InPath((kind, target_id)): InPath<(String, Uuid)>,
) -> Result<Json<Likes>> {
    area.can_see(viewer.as_ref(), &kind, target_id).await?;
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
        ("target_id" = Uuid, Path, description = "The thing."),
        Key
    ),
    responses((status = 204))
)]
pub(crate) async fn like(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath((kind, target_id)): InPath<(String, Uuid)>,
) -> Result<Response> {
    area.can_see(Some(&actor), &kind, target_id).await?;
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let liked = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "INSERT INTO likes (user_id, kind, target_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
                    user.0,
                    kind,
                    target_id
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(liked)
}

/// Take a like back.
#[utoipa::path(
    delete,
    path = "/likes/{kind}/{target_id}",
    tag = "social",
    params(
        ("kind" = String, Path, description = "The kind of thing."),
        ("target_id" = Uuid, Path, description = "The thing."),
        Key
    ),
    responses((status = 204))
)]
pub(crate) async fn unlike(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath((kind, target_id)): InPath<(String, Uuid)>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let unliked = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "DELETE FROM likes WHERE user_id = $1 AND kind = $2 AND target_id = $3",
                    user.0,
                    kind,
                    target_id
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(unliked)
}

/// A comment to add.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewComment {
    /// The kind of thing commented on, such as `social.profile` or `events.event`.
    pub kind: String,
    /// The thing commented on.
    pub target_id: Uuid,
    /// What the comment says, up to four thousand letters.
    #[schema(max_length = 4000)]
    pub body: String,
}

/// A comment, as its readers see it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CommentView {
    /// The comment's id.
    pub comment_id: Uuid,
    /// Who wrote it.
    pub author_id: UserId,
    /// What it says.
    pub body: String,
    /// `shown`, or for its author alone `held` or `hidden`.
    pub state: String,
    /// When it was written.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// Which thing's comments to read.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CommentsOn {
    /// The kind of thing, such as `social.profile` or `events.event`.
    pub kind: String,
    /// The thing.
    pub target_id: Uuid,
}

impl Social {
    fn comments_on(&self) -> Result<()> {
        self.inner.flags.require(
            &COMMENTS,
            "social.comments_off",
            "Comments are not open yet.",
        )
    }
}

/// The comments on a thing the viewer may see, oldest first, without those of anyone the
/// viewer has blocked or whose account staff closed.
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
    area.can_see(viewer.as_ref(), &on.kind, on.target_id)
        .await?;
    let hidden = area
        .inner
        .moderation
        .hidden_from(viewer.as_ref().map(|viewer| viewer.user))
        .await?;
    let mut tx = area.viewing(viewer.as_ref()).await?;
    let comments = sqlx::query_as!(
        CommentView,
        "SELECT comment_id, author_id, body, state, created_at FROM comments \
         WHERE kind = $1 AND target_id = $2 AND ($3::uuid IS NULL OR comment_id > $3) \
           AND author_id <> ALL ($4) \
         ORDER BY comment_id LIMIT $5",
        on.kind,
        on.target_id,
        page.after::<Uuid>()?,
        &hidden,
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
    params(Key),
    request_body = NewComment,
    responses((status = 201, body = CommentView))
)]
pub(crate) async fn comment(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    Body(new): Body<NewComment>,
) -> Result<Response> {
    area.comments_on()?;
    let text = bounded("body", &new.body, COMMENT_MOST)?.to_owned();
    area.can_see(Some(&actor), &new.kind, new.target_id).await?;
    let (author, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let added = once(
        &mut tx,
        &actor,
        &key,
        new,
        StatusCode::CREATED,
        move |tx, new| {
            Box::pin(async move {
                let comment_id = Uuid::now_v7();
                let state = moderation
                    .gate(tx, author, COMMENT, comment_id, &text)
                    .await?
                    .as_str();
                Ok(sqlx::query_as!(
                    CommentView,
                    "INSERT INTO comments (comment_id, author_id, kind, target_id, body, state) \
                     VALUES ($1, $2, $3, $4, $5, $6) \
                     RETURNING comment_id, author_id, body, state, created_at",
                    comment_id,
                    author.0,
                    new.kind,
                    new.target_id,
                    text,
                    state
                )
                .fetch_one(&mut **tx)
                .await?)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(added)
}

/// Delete one's own comment.
#[utoipa::path(
    delete,
    path = "/comments/{comment_id}",
    tag = "social",
    params(("comment_id" = Uuid, Path, description = "The comment."), Key),
    responses((status = 204))
)]
pub(crate) async fn delete_comment(
    State(area): State<Social>,
    actor: Actor,
    key: Key,
    InPath(comment_id): InPath<Uuid>,
) -> Result<Response> {
    area.comments_on()?;
    let author = actor.user;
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
                    "DELETE FROM comments WHERE comment_id = $1 AND author_id = $2",
                    comment_id,
                    author.0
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
