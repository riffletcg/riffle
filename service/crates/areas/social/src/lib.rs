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

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::middleware::from_fn;
use riffle_service_flags::{Flag, Flags};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, Tx, UserData, UserId, Visible, Wired, db,
};
use riffle_service_limits::{Limiter, listing};
use riffle_service_moderation::Moderation;
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::macros::date;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use graph::{CommentView, CommentsOn, Likes, NewComment};
pub use groups::{Archetype, Gauntlet, GroupView, Member, NewGroup};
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

/// The kinds of shown text the area holds: a profile's name and words, a comment, a group's
/// name, and what a group tests against.
pub const PROFILE: &str = "social.profile";
pub const COMMENT: &str = "social.comment";
pub const GROUP: &str = "social.group";
pub const GAUNTLET: &str = "social.gauntlet";

/// The social area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Social {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    moderation: Moderation,
    flags: Flags,
    visible: Wired<dyn Visible>,
}

impl Social {
    /// The area over a database.
    pub fn new(
        database: &DatabaseSettings,
        moderation: Moderation,
        flags: Flags,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                moderation,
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

    /// The area's routes, to be served under `/v1/social`. Reading who follows whom, likes,
    /// and comments lists other people's content, so those reads are held to the listing
    /// limit as well (ADR 0037).
    pub fn router(&self) -> OpenApiRouter {
        let listings = OpenApiRouter::new()
            .routes(routes!(graph::list_following))
            .routes(routes!(graph::list_followers))
            .routes(routes!(graph::read_likes, graph::like, graph::unlike))
            .routes(routes!(graph::list_comments, graph::comment))
            .route_layer(from_fn(listing));
        OpenApiRouter::new()
            .routes(routes!(profiles::read_own, profiles::write_own))
            .routes(routes!(profiles::read_profile))
            .routes(routes!(profiles::read_names))
            .routes(routes!(graph::follow, graph::unfollow))
            .merge(listings)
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

    /// The handles of the users' profiles that are public and shown, by user, as a reader
    /// may see them: never of anyone the reader blocked or whose account staff closed. For
    /// someone signed out, only the closed accounts are left out.
    pub async fn public_handles(
        &self,
        users: &[UserId],
        reader: Option<UserId>,
    ) -> Result<BTreeMap<UserId, String>> {
        if users.is_empty() {
            return Ok(BTreeMap::new());
        }
        let users: Vec<Uuid> = users.iter().map(|user| user.0).collect();
        let hidden = self.inner.moderation.hidden_from(reader).await?;
        let mut tx = self.viewing(None).await?;
        let shown = sqlx::query!(
            "SELECT user_id, handle FROM profiles WHERE user_id = ANY ($1) AND user_id <> ALL ($2)",
            &users,
            &hidden
        )
        .fetch_all(&mut *tx)
        .await?;
        Ok(shown
            .into_iter()
            .map(|row| (UserId(row.user_id), row.handle))
            .collect())
    }

    /// Of the owners named, those who asked search engines not to index their profile and
    /// public lists.
    pub async fn unindexed(&self, owners: &[Uuid]) -> Result<Vec<Uuid>> {
        Ok(sqlx::query_scalar!(
            r#"SELECT unindexed AS "user_id!" FROM unindexed($1)"#,
            owners
        )
        .fetch_all(self.inner.db.pool())
        .await?)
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

    /// Let a transaction read as a member of the groups a user is in, so that the policies
    /// that show a row to its group's members show it. The areas that keep rows for a group
    /// read them through this.
    pub async fn enter_groups(&self, tx: &mut PgConnection, user: UserId) -> Result<()> {
        let groups = self.groups_of(user).await?;
        Ok(db::in_groups(tx, &groups).await?)
    }

    /// A transaction acting for the viewer, or for nobody when no one is signed in: row-level
    /// security then shows what the viewer may see.
    async fn viewing(&self, viewer: Option<&Actor>) -> Result<Tx> {
        Ok(match viewer {
            Some(viewer) => self.inner.db.acting_as(viewer).await?,
            None => self.inner.db.begin().await?,
        })
    }

    /// Refuse unless the viewer, or someone signed out, may see the thing a like or a comment
    /// is about.
    async fn can_see(&self, viewer: Option<&Actor>, kind: &str, id: Uuid) -> Result<()> {
        let holder = self
            .inner
            .visible
            .get()
            .into_iter()
            .find(|area| area.kinds().contains(&kind))
            .ok_or_else(|| {
                Problem::invalid("social.kind_unknown", "There is no such kind of thing.")
            })?;
        if holder.visible(viewer, kind, id).await? {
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
        let mut tx = self.viewing(viewer).await?;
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
        match found {
            Some(author) => Ok(!self
                .inner
                .moderation
                .hides(viewer.map(|viewer| viewer.user), UserId(author))
                .await?),
            None => Ok(false),
        }
    }
}

#[async_trait]
impl Moderated for Social {
    fn kinds(&self) -> &'static [&'static str] {
        &[PROFILE, COMMENT, GROUP, GAUNTLET]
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
            GROUP => sqlx::query!(
                r#"SELECT owner_id AS "author!", name AS "text!" FROM playgroups WHERE group_id = $1"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text)),
            // Only a group's owner writes its gauntlets.
            GAUNTLET => sqlx::query!(
                r#"SELECT p.owner_id AS "author!", g.format || E'\n' || coalesce(
                       (SELECT string_agg(a ->> 'name', E'\n') FROM jsonb_array_elements(g.archetypes) a), ''
                   ) AS "text!"
                   FROM gauntlets g JOIN playgroups p USING (group_id) WHERE g.gauntlet_id = $1"#,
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

    /// A removed comment or gauntlet is deleted. A removed profile keeps its handle, which
    /// others may have followed, and loses the words that were removed; a group whose name was
    /// removed keeps its members and is called by its kind.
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
            GROUP => {
                sqlx::query!(
                    "UPDATE playgroups SET moderation = 'shown', \
                     name = CASE kind WHEN 'playgroup' THEN 'Playgroup' ELSE 'Testing team' END \
                     WHERE group_id = $1",
                    id
                )
                .execute(&mut *tx)
                .await?;
            }
            GAUNTLET => {
                sqlx::query!("DELETE FROM gauntlets WHERE gauntlet_id = $1", id)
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
            GROUP => {
                sqlx::query!(
                    "UPDATE playgroups SET moderation = $2 WHERE group_id = $1",
                    id,
                    state
                )
                .execute(&mut *tx)
                .await?;
            }
            GAUNTLET => {
                sqlx::query!(
                    "UPDATE gauntlets SET moderation = $2 WHERE gauntlet_id = $1",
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
        Ok(db::delete_owned(
            erasure,
            &["likes", "profiles", "outbox", "idempotency_keys"],
            user,
        )
        .await?)
    }
}
