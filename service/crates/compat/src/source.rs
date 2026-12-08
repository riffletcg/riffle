//! What the adapters read: the release being served, through the areas that serve it.

use std::collections::HashMap;
use std::sync::Arc;

use riffle_service_catalog::{Catalog, Searchable, Set};
use riffle_service_kernel::Result;
use riffle_service_market::{Market, SellPrice};

/// The release data the adapters answer from.
#[async_trait::async_trait]
pub trait Source: Send + Sync {
    /// The search rows of a game, a row a printing with its item's columns and its own, and
    /// the release they were read from.
    async fn rows(&self, game: &str) -> Result<(String, Arc<Searchable>)>;

    /// A game's sets.
    async fn sets(&self, game: &str) -> Result<Vec<Set>>;

    /// The picture of each of these printings that has one, by its product.
    async fn pictures(&self, game: &str, products: &[String]) -> Result<HashMap<String, String>>;

    /// What each of these products sells for at a vendor, in a currency, by finish.
    async fn prices(
        &self,
        game: &str,
        vendor: &str,
        currency: &str,
        products: &[String],
    ) -> Result<Vec<SellPrice>>;
}

/// The release the service is serving, read through the catalog and market areas.
pub struct Live {
    pub catalog: Catalog,
    pub market: Market,
}

#[async_trait::async_trait]
impl Source for Live {
    async fn rows(&self, game: &str) -> Result<(String, Arc<Searchable>)> {
        self.catalog.search_rows(game).await
    }

    async fn sets(&self, game: &str) -> Result<Vec<Set>> {
        Ok(self.catalog.sets(game).await?.1)
    }

    async fn pictures(&self, game: &str, products: &[String]) -> Result<HashMap<String, String>> {
        self.catalog.pictures(game, products).await
    }

    async fn prices(
        &self,
        game: &str,
        vendor: &str,
        currency: &str,
        products: &[String],
    ) -> Result<Vec<SellPrice>> {
        self.market
            .sell_prices(game, vendor, currency, products)
            .await
    }
}
