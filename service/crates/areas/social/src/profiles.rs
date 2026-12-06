//! Profiles: the handle and the name a person shows.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::page::MAX_PAGE_SIZE;
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, UserId, problem};
use riffle_service_moderation::Verdict;
use riffle_service_outbox::publish;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{PROFILE, Social};

/// The avatars a profile may show. Users' own pictures are not shown to others.
const AVATARS: &[&str] = &[
    "plain", "sun", "moon", "leaf", "wave", "flame", "stone", "star",
];

/// A profile as its owner writes it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewProfile {
    /// Three to thirty letters, digits, `_`, `-`, or `.`.
    pub handle: String,
    pub display_name: String,
    #[serde(default)]
    pub bio: String,
    pub avatar: Option<String>,
    /// Whether anyone may see the profile.
    #[serde(default)]
    pub public: bool,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ProfileView {
    pub user_id: UserId,
    pub handle: String,
    pub display_name: String,
    pub bio: String,
    pub avatar: String,
    pub public: bool,
    /// `shown`, `held` while the check looks at it, or `hidden` by a decision. Only the
    /// owner ever sees a profile that is not shown.
    pub state: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// A handle in the one form it is stored and compared in.
fn handle(written: &str) -> Result<String> {
    let handle = riffle_core_names::handle(written);
    let fits = (3..=30).contains(&handle.chars().count())
        && handle
            .chars()
            .all(|letter| letter.is_alphanumeric() || matches!(letter, '_' | '-' | '.'));
    if fits {
        Ok(handle)
    } else {
        Err(Problem::invalid(
            "social.handle_invalid",
            "A handle is 3 to 30 letters, digits, or _ - .",
        ))
    }
}

fn bounded(field: &str, value: &str, most: usize) -> Result<String> {
    let value = value.trim();
    if value.chars().count() > most
        || value
            .chars()
            .any(|letter| letter.is_control() && letter != '\n')
    {
        return Err(Problem::invalid(
            "request.field_malformed",
            "A field is not in the form it must take.",
        )
        .with("field", field));
    }
    Ok(value.to_owned())
}

/// Tell whoever indexes public content what a profile now shows, or that it shows nothing.
pub(crate) async fn announce(tx: &mut PgConnection, user: UserId) -> Result<()> {
    let profile = sqlx::query!(
        r#"SELECT handle, display_name, bio, public AND state = 'shown' AS "visible!" FROM profiles
           WHERE user_id = $1"#,
        user.0
    )
    .fetch_one(&mut *tx)
    .await?;
    let payload = serde_json::json!({
        "user_id": user,
        "handle": profile.handle,
        "display_name": profile.display_name,
        "bio": profile.bio,
        "visible": profile.visible,
    });
    Ok(publish(tx, "social.profile_changed", Some(user), &payload).await?)
}

/// The profile with a handle, as a viewer may see it: public and shown, or their own, and
/// not one they have blocked.
pub(crate) async fn find(
    area: &Social,
    viewer: Option<&Actor>,
    written: &str,
) -> Result<Option<ProfileView>> {
    let handle = riffle_core_names::handle(written);
    let mut tx = match viewer {
        Some(viewer) => area.inner.db.acting_as(viewer).await?,
        None => area.inner.db.begin().await?,
    };
    let found = sqlx::query_as!(
        ProfileView,
        "SELECT user_id, handle, display_name, bio, avatar, public, state, created_at FROM profiles \
         WHERE handle = $1",
        handle
    )
    .fetch_optional(&mut *tx)
    .await?;
    match (found, viewer) {
        (Some(profile), Some(viewer))
            if area
                .inner
                .moderation
                .has_blocked(viewer.user, profile.user_id)
                .await? =>
        {
            Ok(None)
        }
        (found, _) => Ok(found),
    }
}

/// The user's own profile.
#[utoipa::path(get, path = "/profile", tag = "social", responses((status = 200, body = ProfileView)))]
pub(crate) async fn read_own(
    State(area): State<Social>,
    actor: Actor,
) -> Result<Json<ProfileView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query_as!(
        ProfileView,
        "SELECT user_id, handle, display_name, bio, avatar, public, state, created_at FROM profiles \
         WHERE user_id = $1",
        actor.user.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .map(Json)
    .ok_or_else(Problem::not_found)
}

/// Make or replace the user's own profile. Its words pass the automatic check first, and a
/// profile the check holds is not shown to anyone else until a person has looked.
#[utoipa::path(
    put,
    path = "/profile",
    tag = "social",
    request_body = NewProfile,
    responses((status = 200, body = ProfileView))
)]
pub(crate) async fn write_own(
    State(area): State<Social>,
    actor: Actor,
    Body(body): Body<NewProfile>,
) -> Result<Json<ProfileView>> {
    let handle = handle(&body.handle)?;
    let display_name = bounded("display_name", &body.display_name, 60)?;
    let bio = bounded("bio", &body.bio, 1000)?;
    let avatar = body.avatar.as_deref().unwrap_or(AVATARS[0]);
    if display_name.is_empty() || !AVATARS.contains(&avatar) {
        let field = if display_name.is_empty() {
            "display_name"
        } else {
            "avatar"
        };
        return Err(Problem::invalid(
            "request.field_malformed",
            "A field is not in the form it must take.",
        )
        .with("field", field));
    }
    let text = format!("{display_name}\n{bio}");
    let state = match area
        .inner
        .moderation
        .check(actor.user, PROFILE, actor.user.0, &text)
        .await?
    {
        Verdict::Shown => "shown",
        Verdict::Held => "held",
    };
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let written = sqlx::query_as!(
        ProfileView,
        "INSERT INTO profiles (user_id, handle, display_name, bio, avatar, public, state) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (user_id) DO UPDATE SET handle = EXCLUDED.handle, display_name = EXCLUDED.display_name, \
             bio = EXCLUDED.bio, avatar = EXCLUDED.avatar, public = EXCLUDED.public, \
             state = CASE WHEN profiles.state = 'hidden' THEN 'hidden' ELSE EXCLUDED.state END \
         RETURNING user_id, handle, display_name, bio, avatar, public, state, created_at",
        actor.user.0,
        handle,
        display_name,
        bio,
        avatar,
        body.public,
        state
    )
    .fetch_one(&mut *tx)
    .await;
    if written.as_ref().is_err_and(problem::is_unique_violation) {
        return Err(Problem::conflict(
            "social.handle_taken",
            "Someone has this handle.",
        ));
    }
    let written = written?;
    announce(&mut tx, actor.user).await?;
    tx.commit().await?;
    Ok(Json(written))
}

/// A profile by its handle. It needs no account to read a public one.
#[utoipa::path(
    get,
    path = "/profiles/{handle}",
    tag = "social",
    params(("handle" = String, Path, description = "The profile's handle.")),
    responses((status = 200, body = ProfileView))
)]
pub(crate) async fn read_profile(
    State(area): State<Social>,
    viewer: Option<Actor>,
    InPath(handle): InPath<String>,
) -> Result<Json<ProfileView>> {
    find(&area, viewer.as_ref(), &handle)
        .await?
        .map(Json)
        .ok_or_else(Problem::not_found)
}

/// The name a person chose to show others.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Name {
    pub user_id: UserId,
    pub handle: String,
    pub display_name: String,
}

/// Whose names to read.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Named {
    /// Account ids, separated by commas: as many as a page holds.
    pub ids: String,
}

/// The ids a query names, if it names them in the form the route takes.
fn ids(named: &str) -> Result<Vec<Uuid>> {
    let ids: Option<Vec<Uuid>> = named.split(',').map(|id| id.trim().parse().ok()).collect();
    match ids {
        Some(ids) if ids.len() as i64 <= MAX_PAGE_SIZE => Ok(ids),
        _ => Err(Problem::invalid(
            "social.ids_malformed",
            "Account ids are named separated by commas, a hundred at most.",
        )),
    }
}

/// The names of people, each as the reader may see it: a profile that is public and shown,
/// or the reader's own, and not of anyone the reader has blocked. Whoever has no such
/// profile is left out, so an account id alone never leads to anything about its owner.
#[utoipa::path(
    get,
    path = "/names",
    tag = "social",
    params(Named),
    responses((status = 200, body = [Name]))
)]
pub(crate) async fn read_names(
    State(area): State<Social>,
    actor: Actor,
    InQuery(named): InQuery<Named>,
) -> Result<Json<Vec<Name>>> {
    let ids = ids(&named.ids)?;
    let blocked: Vec<Uuid> = area
        .inner
        .moderation
        .blocked_by(actor.user)
        .await?
        .into_iter()
        .map(|user| user.0)
        .collect();
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let names = sqlx::query_as!(
        Name,
        "SELECT user_id, handle, display_name FROM profiles \
         WHERE user_id = ANY ($1) AND user_id <> ALL ($2) ORDER BY user_id",
        &ids,
        &blocked
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(names))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_read_from_commas_and_held_to_a_page() {
        let two = format!("{}, {}", Uuid::nil(), Uuid::max());
        assert_eq!(ids(&two).unwrap(), [Uuid::nil(), Uuid::max()]);
        let many = vec![Uuid::nil().to_string(); 101].join(",");
        for refused in ["", "not-an-id", &many] {
            assert_eq!(
                ids(refused).unwrap_err().code,
                "social.ids_malformed",
                "{refused}"
            );
        }
    }

    #[test]
    fn a_handle_is_folded_and_held_to_its_letters_and_length() {
        assert_eq!(handle("  Lim-Dul.99 ").unwrap(), "lim-dul.99");
        assert_eq!(handle("ＦＵＬＬ").unwrap(), "full");
        for refused in ["ab", "has space", "semi;colon", &"x".repeat(31)] {
            assert_eq!(
                handle(refused).unwrap_err().code,
                "social.handle_invalid",
                "{refused}"
            );
        }
    }
}
