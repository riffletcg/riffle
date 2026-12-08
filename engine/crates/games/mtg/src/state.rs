//! What Magic's rules keep in a game beside the state every game shares.

use std::collections::BTreeMap;
use std::sync::Arc;

use riffle_engine::{Extension, Game, PlayerId};

/// Magic's own state in a game: its commanders, the lands played this turn, the time of
/// day, the range of influence, and whether combat has had its first damage step.
///
/// A game and the copies it makes to go back to share the state until one changes it, so
/// the rules change it only when what they set differs from what it holds.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The cards that are commanders, and how often each has been cast from the command
    /// zone.
    commanders: BTreeMap<u32, u32>,
    /// The combat damage each commander has dealt each player, by the player's seat and the
    /// commander's card.
    commander_damage: BTreeMap<(PlayerId, u32), u32>,
    /// The lands each player has played this turn, by seat.
    lands_played: Vec<u32>,
    /// Whether it is day, night, or neither (732): `Some(true)` for day.
    day: Option<bool>,
    /// How many seats away each player's range of influence reaches, when the game limits
    /// it (801); every player is in range of every other otherwise.
    range: Option<usize>,
    /// The players in the game as the turn began, in seat order, for the range of influence.
    seated: Vec<PlayerId>,
    /// Whether this combat has had the first of two combat damage steps.
    pub(crate) struck_first: bool,
}

/// The subtypes a land may have, which an effect that sets land types replaces.
const LAND_TYPES: [&str; 16] = [
    "plains",
    "island",
    "swamp",
    "mountain",
    "forest",
    "cave",
    "desert",
    "gate",
    "lair",
    "locus",
    "mine",
    "power-plant",
    "sphere",
    "tower",
    "town",
    "urza's",
];

impl State {
    /// Magic's state as a game of this many players is dealt.
    pub(crate) fn dealt(players: usize) -> Arc<dyn Extension> {
        Arc::new(Self {
            lands_played: vec![0; players],
            ..Self::default()
        })
    }

    pub(crate) fn of(game: &Game) -> &Self {
        game.extension()
    }

    pub(crate) fn of_mut(game: &mut Game) -> &mut Self {
        game.extension_mut()
    }

    /// Whether the card is a commander.
    pub(crate) fn commands(&self, card: u32) -> bool {
        self.commanders.contains_key(&card)
    }

    /// Whether the game has commanders.
    pub(crate) fn has_commanders(&self) -> bool {
        !self.commanders.is_empty()
    }

    /// Take on what a restarted game keeps of the game before (728.1): its commanders, none
    /// yet cast, and how far the range of influence reaches.
    pub(crate) fn restarted_from(&mut self, before: &Self) {
        self.commanders = before.commanders.keys().map(|card| (*card, 0)).collect();
        self.range = before.range;
    }

    /// Make the card a commander, not yet cast.
    pub(crate) fn add_commander(&mut self, card: u32) {
        self.commanders.insert(card, 0);
    }

    /// Count combat damage a commander has dealt a player.
    pub(crate) fn dealt_by_commander(&mut self, player: PlayerId, card: u32, amount: u32) {
        *self.commander_damage.entry((player, card)).or_default() += amount;
    }

    /// The most combat damage any one commander has dealt the player.
    pub(crate) fn most_commander_damage(&self, player: PlayerId) -> u32 {
        let dealt = self
            .commander_damage
            .range((player, 0)..=(player, u32::MAX));
        dealt.map(|(_, dealt)| *dealt).max().unwrap_or(0)
    }

    /// Begin a player's turn: they have played no land in it.
    pub(crate) fn begin_turn(game: &mut Game, player: PlayerId) {
        if Self::of(game).lands_played[player] > 0 {
            Self::of_mut(game).lands_played[player] = 0;
        }
    }

    /// Note whether this combat has had its first combat damage step.
    pub(crate) fn strike_first(game: &mut Game, struck: bool) {
        if Self::of(game).struck_first != struck {
            Self::of_mut(game).struck_first = struck;
        }
    }

    pub(crate) fn set_range(&mut self, range: Option<usize>) {
        self.range = range;
    }

    /// Make it day, night, or neither, as the game's rules have it become (732).
    pub(crate) fn set_time(&mut self, day: Option<bool>) {
        self.day = day;
    }

    /// Settle who is in whose range of influence for the turn beginning (801.2c): the seats
    /// of the players then in the game.
    pub(crate) fn seat_range(game: &mut Game) {
        if Self::of(game).range.is_some() {
            let seated = game.players_in_order();
            Self::of_mut(game).seated = seated;
        }
    }
}

impl Extension for State {
    fn day(&self) -> Option<bool> {
        self.day
    }

    fn set_day(&mut self, day: bool) {
        self.day = Some(day);
    }

    fn limits_range(&self) -> bool {
        self.range.is_some()
    }

    /// A player is in another's range when they are at most the range of seats away,
    /// counted either way round the table among the players in the game as the turn began,
    /// or now if no turn has.
    fn in_range(&self, game: &Game, player: PlayerId, other: PlayerId) -> bool {
        let Some(range) = self.range else {
            return true;
        };
        let now;
        let seats = if self.seated.is_empty() {
            now = game.players_in_order();
            &now
        } else {
            &self.seated
        };
        let place = |seat| seats.iter().position(|held| *held == seat);
        let (Some(one), Some(two)) = (place(player), place(other)) else {
            return player == other;
        };
        let apart = one.abs_diff(two);
        apart.min(seats.len() - apart) <= range
    }

    fn commander_casts(&self, card: u32) -> Option<u32> {
        self.commanders.get(&card).copied()
    }

    fn cast_commander(&mut self, card: u32) {
        *self.commanders.entry(card).or_default() += 1;
    }

    /// A player may play one land each turn (305.2).
    fn may_play_land(&self, player: PlayerId) -> bool {
        self.lands_played[player] == 0
    }

    fn played_land(&mut self, player: PlayerId) {
        self.lands_played[player] += 1;
    }

    fn end_turn(&mut self) {
        self.struck_first = false;
    }

    fn land_types(&self) -> &'static [&'static str] {
        &LAND_TYPES
    }
}
