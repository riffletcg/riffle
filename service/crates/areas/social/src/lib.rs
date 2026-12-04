//! The social area: the names people show each other, following, likes, comments, and the
//! groups people play and test in.
//!
//! The name a person shows lives here and not with their account, so nothing public leads
//! back to an address. Every text another person can see passes moderation's check before
//! it is shown, and a decision made there is carried out here through `Moderated`.

#![forbid(unsafe_code)]

mod graph;
mod groups;
mod profiles;

use std::sync::Arc;

use async_trait::async_trait;
use riffle_service_flags::{Flag, Flags};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, UserData, UserId, Visible, Wired, db,
};
use riffle_service_limits::Limiter;
use riffle_service_moderation::Moderation;
use riffle_service_notifications::Notifications;
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::macros::date;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use graph::{CommentView, Likes, NewComment};
pub use groups::{Gauntlet, GroupView, Member, NewGroup};
pub use profiles::{Name, NewProfile, ProfileView};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "social";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// Comments put users' words in front of other users, so they stay off until the content
/// policy and a named copyright agent are in place.
pub const COMMENTS: Flag = Flag {
    name: "social.comments",
    since: date!(2026 - 12 - 02),
};

/// The kinds of shown text the area holds.
pub const PROFILE: &str = "social.profile";
pub const COMMENT: &str = "social.comment";

/// The social area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Social {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    moderation: Moderation,
    notifications: Notifications,
    flags: Flags,
    visible: Wired<dyn Visible>,
}

impl Social {
    /// The area over a database.
    pub fn new(
        database: &DatabaseSettings,
        moderation: Moderation,
        notifications: Notifications,
        flags: Flags,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                moderation,
                notifications,
                flags,
                visible: Wired::new(),
            }),
        })
    }

    /// Hand the area every area's answer to "may this user see this", its own included,
    /// so a like or a comment lands only on what its writer can see. The binary calls this
    /// once.
    pub fn wire_visible(&self, areas: &[Arc<dyn Visible>]) {
        self.inner.visible.set(areas);
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/social`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(profiles::read_own, profiles::write_own))
            .routes(routes!(profiles::read_profile))
            .routes(routes!(profiles::read_names))
            .routes(routes!(graph::follow, graph::unfollow))
            .routes(routes!(graph::list_following))
            .routes(routes!(graph::list_followers))
            .routes(routes!(graph::read_likes, graph::like, graph::unlike))
            .routes(routes!(graph::list_comments, graph::comment))
            .routes(routes!(graph::delete_comment))
            .routes(routes!(groups::list_groups, groups::create_group))
            .routes(routes!(groups::read_group, groups::delete_group))
            .routes(routes!(groups::add_member, groups::remove_member))
            .routes(routes!(groups::list_gauntlets))
            .routes(routes!(groups::write_gauntlet))
            .with_state(self.clone())
    }

    /// The user a handle belongs to, if their profile is one the viewer may see.
    pub async fn user_with_handle(
        &self,
        viewer: Option<&Actor>,
        handle: &str,
    ) -> Result<Option<UserId>> {
        Ok(profiles::find(self, viewer, handle)
            .await?
            .map(|profile| profile.user_id))
    }

    /// The groups a user is in.
    pub async fn groups_of(&self, user: UserId) -> Result<Vec<Uuid>> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        Ok(sqlx::query_scalar!(
            "SELECT group_id FROM group_members WHERE user_id = $1 ORDER BY group_id",
            user.0
        )
        .fetch_all(&mut *tx)
        .await?)
    }

    /// Whether two people are in some group together.
    pub async fn share_a_group(&self, one: UserId, other: UserId) -> Result<bool> {
        let mut tx = self.inner.db.acting(one, one.into()).await?;
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT FROM group_members mine JOIN group_members theirs USING (group_id)
                WHERE mine.user_id = $1 AND theirs.user_id = $2
            ) AS "shared!""#,
            one.0,
            other.0
        )
        .fetch_one(&mut *tx)
        .await?)
    }

    /// Refuse unless the viewer may see the thing a like or a comment is about.
    async fn can_see(&self, viewer: &Actor, kind: &str, id: Uuid) -> Result<()> {
        let holder = self
            .inner
            .visible
            .get()
            .into_iter()
            .find(|area| area.kinds().contains(&kind))
            .ok_or_else(|| {
                Problem::invalid("social.kind_unknown", "There is no such kind of thing.")
            })?;
        if holder.visible(Some(viewer), kind, id).await? {
            Ok(())
        } else {
            Err(Problem::not_found())
        }
    }
}

#[async_trait]
impl Visible for Social {
    fn kinds(&self) -> &'static [&'static str] {
        &[PROFILE, COMMENT]
    }

    async fn visible(&self, viewer: Option<&Actor>, kind: &str, id: Uuid) -> Result<bool> {
        // Row-level security is the answer: a row the viewer may not see is not there.
        let mut tx = match viewer {
            Some(viewer) => self.inner.db.acting_as(viewer).await?,
            None => self.inner.db.begin().await?,
        };
        let found = match kind {
            PROFILE => {
                sqlx::query_scalar!(
                    r#"SELECT user_id AS "author!" FROM profiles WHERE user_id = $1"#,
                    id
                )
                .fetch_optional(&mut *tx)
                .await?
            }
            COMMENT => {
                sqlx::query_scalar!(
                    r#"SELECT author_id AS "author!" FROM comments WHERE comment_id = $1"#,
                    id
                )
                .fetch_optional(&mut *tx)
                .await?
            }
            _ => None,
        };
        match (found, viewer) {
            (Some(author), Some(viewer)) => Ok(!self
                .inner
                .moderation
                .has_blocked(viewer.user, UserId(author))
                .await?),
            (found, _) => Ok(found.is_some()),
        }
    }
}

#[async_trait]
impl Moderated for Social {
    fn kinds(&self) -> &'static [&'static str] {
        &[PROFILE, COMMENT]
    }

    async fn shown(&self, kind: &str, id: Uuid) -> Result<Option<Shown>> {
        let mut tx = self.inner.db.moderating().await?;
        let found = match kind {
            PROFILE => sqlx::query!(
                r#"SELECT user_id AS "author!", display_name || E'\n' || bio AS "text!" FROM profiles
                   WHERE user_id = $1"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text)),
            COMMENT => sqlx::query!(
                r#"SELECT author_id AS "author!", body AS "text!" FROM comments WHERE comment_id = $1"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text)),
            _ => None,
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

    /// A removed comment is deleted. A removed profile keeps its handle, which others may
    /// have followed, and loses the words that were removed.
    async fn remove(&self, kind: &str, id: Uuid) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        match kind {
            PROFILE => {
                sqlx::query!(
                    "UPDATE profiles SET display_name = handle, bio = '', state = 'shown' WHERE user_id = $1",
                    id
                )
                .execute(&mut *tx)
                .await?;
                profiles::announce(&mut tx, UserId(id)).await?;
            }
            COMMENT => {
                sqlx::query!("DELETE FROM comments WHERE comment_id = $1", id)
                    .execute(&mut *tx)
                    .await?;
            }
            _ => {}
        }
        Ok(tx.commit().await?)
    }
}

impl Social {
    async fn moderate(&self, kind: &str, id: Uuid, state: &str) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        match kind {
            PROFILE => {
                sqlx::query!(
                    "UPDATE profiles SET state = $2 WHERE user_id = $1",
                    id,
                    state
                )
                .execute(&mut *tx)
                .await?;
                profiles::announce(&mut tx, UserId(id)).await?;
            }
            COMMENT => {
                sqlx::query!(
                    "UPDATE comments SET state = $2 WHERE comment_id = $1",
                    id,
                    state
                )
                .execute(&mut *tx)
                .await?;
            }
            _ => {}
        }
        Ok(tx.commit().await?)
    }
}

#[async_trait]
impl UserData for Social {
    fn area(&self) -> &'static str {
        AREA
    }

    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'profile', (SELECT to_jsonb(p) - 'user_id' FROM profiles p WHERE user_id = $1),
                'following', (SELECT coalesce(jsonb_agg(followed_id), '[]') FROM follows WHERE follower_id = $1),
                'followers', (SELECT coalesce(jsonb_agg(follower_id), '[]') FROM follows WHERE followed_id = $1),
                'likes', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'target_id', target_id,
                        'created_at', created_at)), '[]') FROM likes WHERE user_id = $1),
                'comments', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'target_id', target_id,
                        'body', body, 'state', state, 'created_at', created_at)), '[]')
                    FROM comments WHERE author_id = $1),
                'playgroups', (SELECT coalesce(jsonb_agg(jsonb_build_object('group_id', g.group_id,
                        'name', g.name, 'kind', g.kind, 'role', m.role)), '[]')
                    FROM group_members m JOIN playgroups g USING (group_id) WHERE m.user_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    /// Everything the user wrote or did goes, and so do the groups they own, with their
    /// members and gauntlets.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        for statement in [
            "DELETE FROM follows WHERE $1 IN (follower_id, followed_id)",
            "DELETE FROM comments WHERE author_id = $1",
            "DELETE FROM gauntlets WHERE group_id IN (SELECT group_id FROM playgroups WHERE owner_id = $1)",
            "DELETE FROM group_members WHERE user_id = $1 \
                 OR group_id IN (SELECT group_id FROM playgroups WHERE owner_id = $1)",
            "DELETE FROM playgroups WHERE owner_id = $1",
        ] {
            sqlx::query(statement)
                .bind(user.0)
                .execute(&mut *erasure)
                .await?;
        }
        Ok(db::delete_owned(erasure, &["likes", "profiles", "outbox"], user).await?)
    }
}
