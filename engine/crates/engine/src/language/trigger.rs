//! Triggers and replacements: the events an ability watches for, and what replaces them.

use super::{Amount, Effect, Filter, Modification, Selector, Who, Zone};
use crate::word::Word;

grammar! {

/// An event watched for, and what happens in its place.
#[serde(deny_unknown_fields)]
pub struct Replacement {
    pub event: Replaced,
    pub with: Instead,
}

/// The events a replacement or prevention effect can watch for.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Replaced {
    /// Damage: from a source matching the filter, to what the selector picks out, and
    /// combat damage or not, each only where given.
    Damage {
        #[serde(default)]
        source: Option<Filter>,
        #[serde(default)]
        to: Option<Selector>,
        #[serde(default)]
        combat: Option<bool>,
    },
    /// Tokens that would be created under a player's control.
    Tokens {
        #[serde(default)]
        controller: Option<Who>,
    },
    /// An object that would move between zones.
    Move {
        what: Selector,
        #[serde(default)]
        from: Option<Zone>,
        #[serde(default)]
        to: Option<Zone>,
    },
    /// A card a player would discard.
    Discard { what: Selector },
    /// A card a player would draw.
    Draw {
        #[serde(default)]
        who: Option<Who>,
    },
    /// Life a player would gain.
    GainLife {
        #[serde(default)]
        who: Option<Who>,
    },
    /// Counters that would be put on what the selector picks out.
    Counters {
        on: Selector,
        #[serde(default)]
        counter: Option<Word>,
    },
    /// An object that would be destroyed.
    Destroy { what: Selector },
    /// A permanent that would untap as its controller's untap step has it do.
    Untap { what: Selector },
    /// A step or phase that would begin.
    Begin {
        step: String,
        #[serde(default)]
        whose: Option<Who>,
    },
}

/// What a replacement makes of the event.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Instead {
    /// The amount or the count is multiplied.
    Times(u32),
    /// The amount or the count is changed by this much, never below nothing.
    Plus(i32),
    /// The object goes to this zone.
    Zone(Zone),
    /// The object enters tapped.
    Tapped,
    /// The object enters showing its other face.
    Transformed,
    /// The object enters with counters, the number worked out as it enters.
    Counters { kind: Word, count: Amount },
    /// The object's controller may have it enter as a copy of an object matching the
    /// filter, with the changes named, which become part of what it is a copy of.
    CopyOf {
        filter: Filter,
        #[serde(default)]
        except: Vec<Modification>,
    },
    /// The object's controller chooses a colour as it enters, which the permanent keeps
    /// (614.1c, 614.12a), as Painter's Servant has its controller do.
    ChooseColour,
    /// The event does not happen: the damage is prevented, the step is skipped, the
    /// permanent stays tapped.
    Nothing,
    /// Up to this much of the damage is prevented, and the effect is used up as it is.
    Prevent(u32),
    /// The permanent is not destroyed: it is tapped, its damage is removed, and it leaves
    /// combat.
    Regenerate,
    /// These effects happen in place of the event.
    Effects(Vec<Effect>),
}

/// What makes a triggered ability trigger.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Trigger {
    /// An object moves between zones. An ability that watches something leave the
    /// battlefield sees the game as it was just before.
    Moves {
        what: Selector,
        #[serde(default)]
        from: Option<Zone>,
        #[serde(default)]
        to: Option<Zone>,
    },
    /// This spell is cast: an ability of the spell itself, which triggers on the stack. The
    /// event's amount is the number of spells cast before it this turn.
    CastThis {},
    /// A player casts a spell.
    Casts {
        #[serde(default)]
        who: Option<Who>,
        #[serde(default)]
        what: Filter,
    },
    /// A step or phase begins.
    Begins {
        step: String,
        #[serde(default)]
        whose: Option<Who>,
    },
    /// A creature attacks.
    Attacks { what: Selector },
    /// A creature blocks.
    Blocks { what: Selector },
    /// An attacking creature becomes blocked.
    Blocked { what: Selector },
    /// Damage is dealt: by a source, to something, and combat damage or not, each only
    /// where given.
    Damage {
        #[serde(default)]
        source: Option<Selector>,
        #[serde(default)]
        to: Option<Selector>,
        #[serde(default)]
        combat: Option<bool>,
    },
    GainsLife {
        #[serde(default)]
        who: Option<Who>,
    },
    LosesLife {
        #[serde(default)]
        who: Option<Who>,
    },
    Draws {
        #[serde(default)]
        who: Option<Who>,
    },
    /// A player discards a card: one the selector picks out, where given. The card that
    /// was discarded is asked too, wherever it went.
    Discards {
        #[serde(default)]
        who: Option<Who>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        what: Option<Selector>,
    },
    /// A face-down permanent is turned face up.
    TurnedFaceUp { what: Selector },
    /// A permanent's level becomes this number: a Class's level (717).
    Levels { what: Selector, level: u32 },
    /// A player takes the designation of this name, such as the initiative, even one they
    /// already have.
    Takes {
        name: String,
        #[serde(default)]
        who: Option<Who>,
    },
    /// The venture marker on this dungeon moves into its room of this number, the top room
    /// being 0. The ability is the room: `next` lists the rooms its arrows lead to, and a
    /// room with none is a bottommost room (309.4).
    Room {
        room: u32,
        #[serde(default)]
        next: Vec<u32>,
    },
    /// A permanent becomes tapped.
    Tapped { what: Selector },
    /// A permanent is tapped for mana.
    TappedForMana { what: Selector },
    /// An object becomes the target of a spell or ability, one a player named controls.
    Targeted {
        what: Selector,
        #[serde(default)]
        by: Option<Who>,
    },
    /// Counters are put on an object.
    CountersPut {
        what: Selector,
        #[serde(default)]
        counter: Option<Word>,
        /// The object had fewer counters of the kind than this and now has at least this
        /// many, as a Saga's chapter asks of its lore counters.
        #[serde(default)]
        reaching: Option<u32>,
    },
    /// A player flips a coin and wins the flip, or loses it, where said (705).
    Flips {
        #[serde(default)]
        who: Option<Who>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        won: Option<bool>,
    },
    /// A permanent is given a mark, as one becomes monstrous (701.37) or is exerted
    /// (701.43).
    Marked { what: Selector, mark: String },
    /// An attacking creature is not blocked once blockers are declared.
    Unblocked { what: Selector },
    /// Counters are removed from an object; with `last`, the last of their kind on it.
    CountersRemoved {
        what: Selector,
        #[serde(default)]
        counter: Option<Word>,
        #[serde(default)]
        last: bool,
    },
}

}
