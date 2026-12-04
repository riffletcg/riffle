//! Suggestions: cards to add to a list and cards to cut, with a note, sent to its owner by
//! someone who can read it. The owner accepts or declines each; accepting one changes
//! nothing by itself, since the owner's devices make the next version.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, UserId};
use riffle_service_moderation::Verdict;
use riffle_service_notifications::Notice;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Lists, SUGGESTED, SUGGESTION, shared};

/// The most cards one suggestion adds or cuts.
const MOST_CARDS: usize = 100;

/// A card a suggestion adds or cuts.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Card {
    pub count: u32,
    pub name: String,
}

/// A suggestion to send.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewSuggestion {
    #[serde(default)]
    pub adds: Vec<Card>,
    #[serde(default)]
    pub cuts: Vec<Card>,
    #[serde(default)]
    pub note: String,
}

/// A suggestion, as its author and the list's owner see it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SuggestionView {
    pub suggestion_id: Uuid,
    pub author_id: Uuid,
    #[schema(value_type = Vec<Card>)]
    pub adds: serde_json::Value,
    #[schema(value_type = Vec<Card>)]
    pub cuts: serde_json::Value,
    pub note: String,
    /// `open`, `accepted`, or `declined`.
    pub state: String,
    /// `shown`, or `held` while it waits for moderation, which only its author sees.
    pub moderation: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// The owner's answer to a suggestion.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = SuggestionAnswer)]
pub struct Answer {
    /// `accepted` or `declined`.
    pub state: String,
}

/// The suggestions on a list: every one, to its owner; one's own, to anyone else.
#[utoipa::path(get, path = "/spaces/{space_id}/lists/{list_id}/suggestions", tag = "lists",
    params(("space_id" = SpaceId, Path, description = "The list's space."), ("list_id" = String, Path, description = "The list.")),
    responses((status = 200, body = [SuggestionView])))]
pub(crate) async fn list_suggestions(
    State(area): State<Lists>,
    actor: Actor,
    InPath((space, list_id)): InPath<(SpaceId, String)>,
) -> Result<Json<Vec<SuggestionView>>> {
    area.public_content_on()?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let suggestions = sqlx::query_as!(
        SuggestionView,
        "SELECT suggestion_id, author_id, adds, cuts, note, state, moderation, created_at FROM suggestions \
         WHERE space_id = $1 AND list_id = $2 ORDER BY created_at",
        space.0,
        list_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(suggestions))
}

/// Suggest changes to someone else's list the reader can read. Its owner is told, once the
/// suggestion passes moderation.
#[utoipa::path(post, path = "/spaces/{space_id}/lists/{list_id}/suggestions", tag = "lists",
    params(("space_id" = SpaceId, Path, description = "The list's space."), ("list_id" = String, Path, description = "The list.")),
    request_body = NewSuggestion, responses((status = 201, body = SuggestionView)))]
pub(crate) async fn suggest(
    State(area): State<Lists>,
    actor: Actor,
    InPath((space, list_id)): InPath<(SpaceId, String)>,
    Body(new): Body<NewSuggestion>,
) -> Result<(StatusCode, Json<SuggestionView>)> {
    area.public_content_on()?;
    let cards = new.adds.iter().chain(&new.cuts);
    let well_formed = new.adds.len() + new.cuts.len() <= MOST_CARDS
        && !(new.adds.is_empty() && new.cuts.is_empty() && new.note.trim().is_empty())
        && new.note.chars().count() <= 2000
        && cards
            .clone()
            .all(|card| card.count > 0 && !card.name.trim().is_empty());
    if !well_formed {
        return Err(Problem::invalid(
            "lists.suggestion_malformed",
            "A suggestion adds or cuts up to a hundred named cards, or says something.",
        ));
    }
    if space.0 == actor.space.0 {
        return Err(Problem::not_found());
    }
    let list = {
        let mut tx = area.reading(Some(&actor)).await?;
        shared::read(&mut tx, space.0, &list_id, false)
            .await?
            .ok_or_else(Problem::not_found)?
    };
    let suggestion_id = Uuid::now_v7();
    let names: Vec<&str> = cards.map(|card| card.name.as_str()).collect();
    let text = format!("{}\n{}", new.note, names.join("\n"));
    let verdict = area
        .inner
        .moderation
        .check(actor.user, SUGGESTION, suggestion_id, &text)
        .await?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let suggestion = sqlx::query_as!(
        SuggestionView,
        "INSERT INTO suggestions (suggestion_id, space_id, list_id, author_id, adds, cuts, note, moderation) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING suggestion_id, author_id, adds, cuts, note, state, moderation, created_at",
        suggestion_id,
        space.0,
        list_id,
        actor.user.0,
        json!(new.adds),
        json!(new.cuts),
        new.note.trim(),
        if verdict == Verdict::Held {
            "held"
        } else {
            "shown"
        }
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    if verdict == Verdict::Shown {
        let notice = Notice {
            kind: SUGGESTED,
            payload: json!({ "list_id": list_id, "suggestion_id": suggestion_id }),
            summary: format!("Someone suggested changes to your list {}.", list.name),
        };
        area.inner
            .notifications
            .notify(UserId(space.0), &notice)
            .await?;
    }
    Ok((StatusCode::CREATED, Json(suggestion)))
}

/// Accept or decline a suggestion on one of the reader's lists.
#[utoipa::path(put, path = "/suggestions/{suggestion_id}/state", tag = "lists",
    params(("suggestion_id" = Uuid, Path, description = "The suggestion.")),
    request_body = Answer, responses((status = 200, body = SuggestionView)))]
pub(crate) async fn answer(
    State(area): State<Lists>,
    actor: Actor,
    InPath(suggestion_id): InPath<Uuid>,
    Body(answer): Body<Answer>,
) -> Result<Json<SuggestionView>> {
    area.public_content_on()?;
    if !matches!(answer.state.as_str(), "accepted" | "declined") {
        return Err(Problem::invalid(
            "lists.answer_unknown",
            "A suggestion is accepted or declined.",
        ));
    }
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let suggestion = sqlx::query_as!(
        SuggestionView,
        "UPDATE suggestions SET state = $3 WHERE suggestion_id = $1 AND space_id = $2 \
         RETURNING suggestion_id, author_id, adds, cuts, note, state, moderation, created_at",
        suggestion_id,
        actor.space.0,
        answer.state
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    tx.commit().await?;
    Ok(Json(suggestion))
}
