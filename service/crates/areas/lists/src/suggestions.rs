//! Suggestions: cards to add to a list and cards to cut, with a note, sent to its owner by
//! someone who can read it. The owner accepts or declines each; accepting one changes
//! nothing by itself, since the owner's devices make the next version.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, InPath, bounded};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, UserId};
use riffle_service_moderation::Visibility;
use riffle_service_notifications::{Notice, kinds};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Lists, SUGGESTION, shared};

/// The most cards one suggestion adds or cuts.
const MOST_CARDS: usize = 100;
/// The most letters a suggested card's name has.
const MOST_CARD_NAME: usize = 200;
/// The most letters a suggestion's note has.
const MOST_NOTE: usize = 2000;

/// A card a suggestion adds or cuts.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Card {
    /// How many copies, one or more.
    pub count: u32,
    /// The card's name, up to two hundred letters.
    #[schema(max_length = 200)]
    pub name: String,
}

/// A suggestion to send.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewSuggestion {
    /// Cards to add. Adds and cuts together are a hundred cards at most.
    #[serde(default)]
    pub adds: Vec<Card>,
    /// Cards to cut.
    #[serde(default)]
    pub cuts: Vec<Card>,
    /// What the suggestion says, up to two thousand letters.
    #[serde(default)]
    #[schema(max_length = 2000)]
    pub note: String,
}

/// A suggestion, as its author and the list's owner see it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SuggestionView {
    /// The suggestion's id.
    pub suggestion_id: Uuid,
    /// Who sent it.
    pub author_id: Uuid,
    /// The cards it adds.
    #[schema(value_type = Vec<Card>)]
    pub adds: serde_json::Value,
    /// The cards it cuts.
    #[schema(value_type = Vec<Card>)]
    pub cuts: serde_json::Value,
    /// What it says.
    pub note: String,
    /// `open`, `accepted`, or `declined`.
    pub state: String,
    /// `shown`, or `held` while it waits for moderation, which only its author sees.
    pub moderation: String,
    /// When it was sent.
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
    params(("space_id" = SpaceId, Path, description = "The list's space."), ("list_id" = String, Path, description = "The list."), Key),
    request_body = NewSuggestion, responses((status = 201, body = SuggestionView)))]
pub(crate) async fn suggest(
    State(area): State<Lists>,
    actor: Actor,
    key: Key,
    InPath((space, list_id)): InPath<(SpaceId, String)>,
    Body(new): Body<NewSuggestion>,
) -> Result<Response> {
    area.public_content_on()?;
    let (note, text) = written(&new)?;
    if space.0 == actor.space.0 {
        return Err(Problem::not_found());
    }
    let list = {
        let mut tx = area.reading(Some(&actor)).await?;
        shared::read(&mut tx, space.0, &list_id, false)
            .await?
            .ok_or_else(Problem::not_found)?
    };
    let (user, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let made = once(&mut tx, &actor, &key, new, StatusCode::CREATED, move |tx, new| {
        Box::pin(async move {
        let suggestion_id = Uuid::now_v7();
        let visibility = moderation
            .gate(tx, user, SUGGESTION, suggestion_id, &text)
            .await?;
        let suggestion = sqlx::query_as!(
            SuggestionView,
            "INSERT INTO suggestions (suggestion_id, space_id, list_id, author_id, adds, cuts, note, moderation) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             RETURNING suggestion_id, author_id, adds, cuts, note, state, moderation, created_at",
            suggestion_id,
            space.0,
            list_id,
            user.0,
            json!(new.adds),
            json!(new.cuts),
            note,
            visibility.as_str()
        )
        .fetch_one(&mut **tx)
        .await?;
        if visibility == Visibility::Shown {
            let notice = Notice {
                kind: &kinds::LIST_SUGGESTED,
                payload: json!({ "list_id": &list_id, "suggestion_id": suggestion_id, "name": list.name }),
            };
            riffle_service_notifications::notice(tx, UserId(space.0), &notice).await?;
        }
        Ok(suggestion)
    })})
    .await?;
    tx.commit().await?;
    Ok(made)
}

/// The note of a suggestion, trimmed, and the text moderation reads, once the suggestion is
/// known to be well formed.
fn written(new: &NewSuggestion) -> Result<(String, String)> {
    let cards: Vec<&Card> = new.adds.iter().chain(&new.cuts).collect();
    let note = new.note.trim();
    let well_formed = cards.len() <= MOST_CARDS
        && !(cards.is_empty() && note.is_empty())
        && cards.iter().all(|card| card.count > 0);
    if !well_formed {
        return Err(Problem::invalid(
            "lists.suggestion_malformed",
            "A suggestion adds or cuts up to a hundred named cards, or says something.",
        ));
    }
    if !note.is_empty() {
        bounded("note", note, MOST_NOTE)?;
    }
    let names = cards
        .iter()
        .map(|card| bounded("name", &card.name, MOST_CARD_NAME))
        .collect::<Result<Vec<_>>>()?;
    Ok((note.to_owned(), format!("{note}\n{}", names.join("\n"))))
}

/// Accept or decline a suggestion on one of the reader's lists.
#[utoipa::path(put, path = "/suggestions/{suggestion_id}/state", tag = "lists",
    params(("suggestion_id" = Uuid, Path, description = "The suggestion."), Key),
    request_body = Answer, responses((status = 200, body = SuggestionView)))]
pub(crate) async fn answer(
    State(area): State<Lists>,
    actor: Actor,
    key: Key,
    InPath(suggestion_id): InPath<Uuid>,
    Body(answer): Body<Answer>,
) -> Result<Response> {
    area.public_content_on()?;
    if !matches!(answer.state.as_str(), "accepted" | "declined") {
        return Err(Problem::invalid(
            "lists.answer_unknown",
            "A suggestion is accepted or declined.",
        ));
    }
    let own_space = actor.space;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let answered = once(
        &mut tx,
        &actor,
        &key,
        answer,
        StatusCode::OK,
        move |tx, answer| {
            Box::pin(async move {
                sqlx::query_as!(
                    SuggestionView,
                    "UPDATE suggestions SET state = $3 WHERE suggestion_id = $1 AND space_id = $2 \
             RETURNING suggestion_id, author_id, adds, cuts, note, state, moderation, created_at",
                    suggestion_id,
                    own_space.0,
                    answer.state
                )
                .fetch_optional(&mut **tx)
                .await?
                .ok_or_else(Problem::not_found)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(answered)
}
