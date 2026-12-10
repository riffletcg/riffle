//! Items a person made, as others may read them: a homebrew card, or a real card with art of
//! the person's own. They arrive through sync like a list does, and are shared with a group
//! or with anyone the same way.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::request::InPath;
use riffle_service_kernel::{Actor, Problem, Result, SpaceId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Lists;

/// An item a person made, as others see it. It is legal in no official format, and its
/// rules, when it is based on a catalog item, are that item's.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SharedItem {
    /// The space of the person who made it.
    pub space_id: Uuid,
    /// The item's id in its maker's space.
    pub item_id: String,
    /// The game it is for, as the catalog names it.
    pub game_id: String,
    /// What kind of game piece it is, in the game's own words, such as `card`.
    pub component: String,
    /// The catalog item whose rules it keeps, for art of the person's own on a real card.
    pub based_on_item_id: Option<String>,
    /// Its name, up to two hundred letters.
    pub name: String,
    /// Each face's name, cost, type, and text, in the game's own fields.
    #[schema(value_type = Vec<Object>)]
    pub faces: Value,
    /// What it costs to play, in the game's own fields.
    #[schema(value_type = Option<Object>)]
    pub costs: Option<Value>,
    /// `private`, `group`, or `public`.
    pub visibility: String,
    /// The group it is shared with, when it is.
    pub group_id: Option<Uuid>,
    /// When its last change was kept.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// An item of someone's making the reader may read: their own, a public one, or one shared
/// with a group they are in. While public content is closed, only its owner reads it.
#[utoipa::path(
    get,
    path = "/spaces/{space_id}/custom-items/{item_id}",
    tag = "lists",
    params(
        ("space_id" = SpaceId, Path, description = "The space the item is in."),
        ("item_id" = String, Path, description = "The item."),
    ),
    responses((status = 200, body = SharedItem))
)]
pub(crate) async fn read_item(
    State(area): State<Lists>,
    actor: Option<Actor>,
    InPath((space, item_id)): InPath<(SpaceId, String)>,
) -> Result<Json<SharedItem>> {
    area.public_content_for(actor.as_ref(), space)?;
    let mut tx = area.reading(actor.as_ref()).await?;
    let item = sqlx::query_as!(
        SharedItem,
        r#"SELECT space_id, row_id AS item_id, game_id AS "game_id!", component AS "component!",
                  based_on_item_id, name AS "name!", faces AS "faces!", costs,
                  visibility AS "visibility!", group_id, updated_at
           FROM custom_items WHERE space_id = $1 AND row_id = $2 AND key_id IS NULL"#,
        space.0,
        item_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    item.map(Json).ok_or_else(Problem::not_found)
}
