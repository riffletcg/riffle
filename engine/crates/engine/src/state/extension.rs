//! What a game's own rules keep in a game beside the state every game shares.

use std::any::Any;
use std::fmt::Debug;
use std::sync::Arc;

use super::{Game, ObjectId, PlayerId};

/// The state a game's own rules keep in each game, such as Magic's commanders and time of
/// day or Flesh and Blood's combat chain.
///
/// Each game's crate has a type of its own, which its rules make as a game is dealt
/// ([`Rules::extension`](super::Rules::extension)) and read and change through
/// [`Game::extension`] and [`Game::extension_mut`]. The engine reads and changes it only
/// through the methods below, for what its behaviour language and its shared rules ask;
/// a game that has no such thing leaves each as it is, and answers as a game without it.
pub trait Extension: Any + Debug + Send + Sync + Copied {
    /// Whether it is day (`Some(true)`), night (`Some(false)`), or neither (732).
    fn day(&self) -> Option<bool> {
        None
    }

    /// Make it day, or night, as an effect says (732).
    fn set_day(&mut self, _day: bool) {}

    /// Whether the game limits how far each player's range of influence reaches (801).
    fn limits_range(&self) -> bool {
        false
    }

    /// Whether a player is within another's range of influence (801.2).
    fn in_range(&self, _game: &Game, _player: PlayerId, _other: PlayerId) -> bool {
        true
    }

    /// The attacks of a combat that is a chain of attacks, in the order they were made;
    /// the last is the one being fought.
    fn chain(&self) -> &[ObjectId] {
        &[]
    }

    /// How often a card that is a commander has been cast from the command zone; nothing
    /// for a card that is not one.
    fn commander_casts(&self, _card: u32) -> Option<u32> {
        None
    }

    /// Count a cast of a commander from the command zone.
    fn cast_commander(&mut self, _card: u32) {}

    /// Whether a player may play a land now, as far as the lands they have played this
    /// turn go (305.2).
    fn may_play_land(&self, _player: PlayerId) -> bool {
        false
    }

    /// Count a land a player has played.
    fn played_land(&mut self, _player: PlayerId) {}

    /// Forget the combat an effect has ended by ending the turn (725.2).
    fn end_turn(&mut self) {}

    /// Forget every object kept that is no longer on the battlefield, which is as given.
    fn keep_in_play(&mut self, _battlefield: &[ObjectId]) {}

    /// The subtypes a land may have, which an effect that sets land types replaces.
    fn land_types(&self) -> &'static [&'static str] {
        &[]
    }
}

/// A copy of an extension, which a game that shares its extension with a copy of itself
/// makes before it changes it.
pub trait Copied {
    fn copied(&self) -> Arc<dyn Extension>;
}

impl<T: Extension + Clone> Copied for T {
    fn copied(&self) -> Arc<dyn Extension> {
        Arc::new(self.clone())
    }
}

/// The extension of a game whose rules keep nothing of their own.
impl Extension for () {}

/// An extension held by this game alone, copied first if a copy of the game shares it.
pub(super) fn unique(extension: &mut Arc<dyn Extension>) -> &mut dyn Extension {
    if Arc::get_mut(extension).is_none() {
        *extension = extension.copied();
    }
    Arc::get_mut(extension).expect("a fresh copy is held once")
}

impl Game {
    /// The state the game's own rules keep, as their own type.
    ///
    /// # Panics
    ///
    /// When the game's rules keep another type.
    pub fn extension<T: Extension>(&self) -> &T {
        let held: &dyn Any = &*self.extension;
        held.downcast_ref()
            .expect("the extension is of the type its rules keep")
    }

    /// The same, to change. Only an effect that reads beyond the objects in view could
    /// notice, so the characteristics are forgotten whenever one does.
    ///
    /// # Panics
    ///
    /// When the game's rules keep another type.
    pub fn extension_mut<T: Extension>(&mut self) -> &mut T {
        let held: &mut dyn Any = self.extra_mut();
        held.downcast_mut()
            .expect("the extension is of the type its rules keep")
    }

    /// The state the game's own rules keep, as the engine reads it.
    pub(crate) fn extra(&self) -> &dyn Extension {
        &*self.extension
    }

    /// The same, to change.
    pub(crate) fn extra_mut(&mut self) -> &mut dyn Extension {
        self.touch_unread();
        unique(&mut self.extension)
    }

    /// The combat chain: the attacks of a combat that is a chain of attacks, in the order
    /// they were made, the last being the one fought.
    pub fn chain(&self) -> &[ObjectId] {
        self.extension.chain()
    }

    /// Whether a player is within another's range of influence (801.2). A player is always
    /// in their own range.
    pub fn in_range(&self, player: PlayerId, other: PlayerId) -> bool {
        self.reach(player)(other)
    }

    /// Whether each other player is within a player's range of influence, for asking of
    /// many: whether the game limits the range is asked of its rules once.
    pub fn reach(&self, player: PlayerId) -> impl Fn(PlayerId) -> bool + '_ {
        let limited = self.extension.limits_range();
        move |other| !limited || self.extension.in_range(self, player, other)
    }

    /// Take every object no longer on the battlefield out of what the game's rules keep,
    /// such as the combat chain. An effect may read the last attack on the chain.
    pub(crate) fn keep_in_play(&mut self) {
        unique(&mut self.extension).keep_in_play(&self.battlefield);
        self.touch_unread();
    }
}
