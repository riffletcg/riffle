//! Pages of a list, by cursor.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use crate::Problem;

/// The most rows one page holds.
pub const MAX_PAGE_SIZE: i64 = 100;

/// Which page of a list a request asks for.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageRequest {
    /// How many rows to return, at most 100. The default is 50.
    #[param(minimum = 1, maximum = 100)]
    pub page_size: Option<i64>,
    /// The `next_page_token` of the page before, for the page after it.
    pub page_token: Option<String>,
}

impl PageRequest {
    /// The number of rows to return.
    pub fn size(&self) -> i64 {
        self.page_size.unwrap_or(50).clamp(1, MAX_PAGE_SIZE)
    }

    /// The position the page starts after, if the request names one.
    pub fn after<T: for<'de> Deserialize<'de>>(&self) -> Result<Option<T>, Problem> {
        let Some(token) = &self.page_token else {
            return Ok(None);
        };
        URL_SAFE_NO_PAD
            .decode(token)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .map(Some)
            .ok_or_else(|| {
                Problem::invalid(
                    "request.page_token_invalid",
                    "The page token is not one this list gave.",
                )
            })
    }
}

/// One page of a list.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Present when there are more rows: send it as `page_token` for the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_page_token: Option<String>,
}

impl<T> Page<T> {
    /// A page from one row more than was asked for: the extra row says there is a next page,
    /// which starts after the position of the last row kept.
    pub fn new<P: Serialize>(mut items: Vec<T>, size: i64, position: impl Fn(&T) -> P) -> Self {
        let size: usize = riffle_core_api::saturate(size);
        let more = items.len() > size;
        items.truncate(size);
        let next_page_token = match (more, items.last()) {
            (true, Some(last)) => {
                let position =
                    serde_json::to_vec(&position(last)).expect("a position is plain data");
                Some(URL_SAFE_NO_PAD.encode(position))
            }
            _ => None,
        };
        Self {
            items,
            next_page_token,
        }
    }
}
