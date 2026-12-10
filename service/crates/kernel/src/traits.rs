//! What every area implements so that one request can reach all of them without any area
//! depending on another: the binary collects the implementations and hands them to the area
//! that carries the request out.

use std::sync::{Arc, OnceLock, Weak};

use async_trait::async_trait;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Actor, Result, UserId};

/// Export and erasure of what an area holds of one user.
#[async_trait]
pub trait UserData: Send + Sync {
    /// The area's name, which is also its schema's.
    fn area(&self) -> &'static str;

    /// Everything the area holds of the user: shared rows as their fields, and private rows
    /// as the ciphertext only the user's devices can read.
    async fn export(&self, user: UserId) -> Result<Value>;

    /// Erase what the user added. Every area's part runs on the one connection given, inside
    /// one transaction as the erasure role, so an account is erased whole or not at all.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()>;
}

/// A text one user wrote that others can see.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub author: UserId,
    pub text: String,
}

/// Hiding and restoring a text an area shows to other people.
#[async_trait]
pub trait Moderated: Send + Sync {
    /// The kinds of resource whose shown text the area holds, such as `social.comment`.
    fn kinds(&self) -> &'static [&'static str];

    /// The text and who wrote it, if there is such a resource.
    async fn shown(&self, kind: &str, id: Uuid) -> Result<Option<Shown>>;

    /// Stop showing the text.
    async fn hide(&self, kind: &str, id: Uuid) -> Result<()>;

    /// Show the text again.
    async fn restore(&self, kind: &str, id: Uuid) -> Result<()>;

    /// Delete the text.
    async fn remove(&self, kind: &str, id: Uuid) -> Result<()>;
}

/// The implementations the binary hands an area once every area exists.
///
/// They are held without keeping them alive: the areas handed over hold, in turn, the area
/// they are handed to, and a strong hold both ways would keep every area and its database
/// connections alive after the service that built them is gone. The binary keeps them alive.
pub struct Wired<T: ?Sized>(OnceLock<Vec<Weak<T>>>);

impl<T: ?Sized> Wired<T> {
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    /// Hand the implementations over. The binary does this once.
    pub fn set(&self, implementations: &[Arc<T>]) {
        let held = implementations.iter().map(Arc::downgrade).collect();
        self.0.set(held).expect("an area is wired once");
    }

    /// The implementations handed over, while the service that built them runs.
    pub fn get(&self) -> Vec<Arc<T>> {
        self.0
            .get()
            .map(|held| held.iter().filter_map(Weak::upgrade).collect())
            .unwrap_or_default()
    }
}

impl<T: ?Sized> Default for Wired<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a viewer may see a resource.
#[async_trait]
pub trait Visible: Send + Sync {
    /// The kinds of resource the area answers for.
    fn kinds(&self) -> &'static [&'static str];

    /// Whether the viewer, or someone signed out, may see the resource.
    async fn visible(&self, viewer: Option<&Actor>, kind: &str, id: Uuid) -> Result<bool>;
}
