//! What Flesh and Blood's rules keep in a game beside the state every game shares.

use std::sync::Arc;

use riffle_engine::{Extension, Game, ObjectId};

/// Flesh and Blood's own state in a game: the combat chain, and the attacks waiting to
/// join it.
#[derive(Clone, Debug, Default)]
pub struct Combat {
    /// The attacks of the combat chain, in the order they were made; the last is the one
    /// being fought.
    pub chain: Vec<ObjectId>,
    /// The attack of the active chain link as the link began. It stays the link's attack
    /// when it leaves the arena and the chain, so that the link has no attack and its go
    /// again is read from what it last was.
    pub active: Option<ObjectId>,
    /// The attacks waiting to join the chain, in the order they left the stack.
    pub queue: Vec<ObjectId>,
}

impl Combat {
    /// The state as a game is dealt: no combat.
    pub(crate) fn dealt(_players: usize) -> Arc<dyn Extension> {
        Arc::new(Self::default())
    }

    pub(crate) fn of(game: &Game) -> &Self {
        game.extension()
    }

    /// The combat, to change. An effect may read the last attack on the chain.
    pub(crate) fn of_mut(game: &mut Game) -> &mut Self {
        game.extension_mut()
    }
}

impl Extension for Combat {
    fn chain(&self) -> &[ObjectId] {
        &self.chain
    }

    /// An attack that has left the arena is off the chain and out of the queue.
    fn keep_in_play(&mut self, battlefield: &[ObjectId]) {
        self.chain.retain(|id| battlefield.contains(id));
        self.queue.retain(|id| battlefield.contains(id));
    }
}
