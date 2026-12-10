//! A game the engine plays, as everything beside its rules reads it.
//!
//! The engine plays a game from its [`Rules`] alone. What runs experiments on a game, deals
//! it to a learner, or offers it on a page also needs to know what a list of it holds, who
//! can pilot it, what a goldfish game of it can be asked, and how its opening hand is
//! dealt. Each game's crate says so once, in a [`Played`], and one registry lists them.

use std::sync::Arc;

use crate::environment::Encoding;
use crate::goldfish::Outcome;
use crate::language::Behaviour;
use crate::policy::Known;
use crate::problem::Problem;
use crate::rng::Stream;
use crate::state::{Game, Rules};

/// A game the engine plays: its rules, and what the runner, the bindings, and the website
/// need to know of it.
#[derive(Clone, Copy, Debug)]
pub struct Played {
    pub rules: &'static Rules,
    /// The pilots its seats may be played by beside the engine's own policies.
    pub pilots: &'static [Known],
    /// The sections of a list it reads beyond the main deck, which is `main` and its parts.
    pub sections: &'static [Section],
    /// The outcomes a goldfish game of it can be asked about, by [`Outcome::kind`].
    pub outcomes: &'static [&'static str],
    pub hand: Hand,
    /// Whether a player may mulligan their opening hand, and so whether a pilot takes a
    /// mulligan table.
    pub mulligan: bool,
    /// How a learner observes a seat of it; none for a game no learner plays.
    pub encoding: Option<&'static Encoding>,
    /// The deck rules of its formats; none for a game whose formats are only recorded.
    pub legal: Option<fn(&str, &Cards) -> Legality>,
}

/// A section of a list, and what a game does with its cards.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub name: &'static str,
    pub role: Role,
}

/// A deck with commanders: its commanders, and the rest of the deck.
pub type Commanded = (Vec<Arc<Behaviour>>, Vec<Arc<Behaviour>>);

/// How a game of decks with commanders is dealt.
pub type DealCommanders = fn(&[Commanded], Stream) -> Game;

/// What a game with commanders needs: how it is dealt, and whether cards may be one deck's
/// commanders together, which one card always may.
#[derive(Clone, Copy, Debug)]
pub struct Commanders {
    pub deal: DealCommanders,
    /// Whether the cards may be one deck's commanders together, given two or more.
    pub together: fn(&[Arc<Behaviour>]) -> bool,
    /// The most commanders a deck may have.
    pub most: usize,
}

/// What a game does with a section's cards.
#[derive(Clone, Copy, Debug)]
pub enum Role {
    /// They start the game in play beside the deck: Flesh and Blood's weapons and
    /// equipment.
    Beside,
    /// The one card a played list leads with, beside the deck, whose intellect is the
    /// hand's size when the game has [`Hand::Intellect`]: Flesh and Blood's hero. A list that
    /// is played names exactly one.
    Hero,
    /// A Commander deck's commanders, which start in the command zone: one, or as many as
    /// the game allows that may be commanders together. A game of such decks is dealt as
    /// the game says.
    Commander(Commanders),
    /// They are outside the game, and are dealt into the sideboard zone.
    Outside,
}

impl Role {
    /// The role's name, as the bindings list it.
    pub fn name(&self) -> &'static str {
        match self {
            Role::Beside => "beside",
            Role::Hero => "hero",
            Role::Commander(_) => "commander",
            Role::Outside => "outside",
        }
    }
}

/// How a game deals the opening hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// This many cards, then one drawn each turn but the first player's first, which the
    /// core's exact draws and mulligans count.
    Dealt(u32),
    /// As many cards as the hero's intellect, drawn up to again as each turn ends.
    Intellect,
}

/// A deck's cards by what their sections are, as a format's deck rules read them.
#[derive(Clone, Debug, Default)]
pub struct Cards {
    /// The cards of the main deck.
    pub main: Vec<Arc<Behaviour>>,
    /// The hero, when the game has one and the list names it.
    pub hero: Option<Arc<Behaviour>>,
    /// The cards played beside the deck.
    pub beside: Vec<Arc<Behaviour>>,
}

/// What a format's deck rules say of a deck.
#[derive(Clone, Debug, PartialEq)]
pub enum Legality {
    Legal,
    /// The rules it breaks, each as a problem.
    Illegal(Vec<Problem>),
    /// The format is not one the game knows; these are the codes of those it does.
    FormatUnknown(Vec<&'static str>),
}

impl Played {
    /// A game played from its rules alone: a main deck and a sideboard, no pilot of its
    /// own, a hand of seven with no mulligan, every outcome but lands, no learner's
    /// encoding, and no deck rules.
    pub const fn of(rules: &'static Rules) -> Self {
        Self {
            rules,
            pilots: &[],
            sections: &[Section {
                name: "sideboard",
                role: Role::Outside,
            }],
            outcomes: &["damage", "cast"],
            hand: Hand::Dealt(7),
            mulligan: false,
            encoding: None,
            legal: None,
        }
    }

    /// The game's code, as lists and releases name it.
    pub fn game(&self) -> &'static str {
        self.rules.game
    }

    /// What the game does with a section's cards; nothing for a section it does not read.
    pub fn role(&self, section: &str) -> Option<Role> {
        let found = self.sections.iter().find(|held| held.name == section);
        found.map(|section| section.role)
    }

    /// How the game deals decks with commanders, and which cards may be commanders
    /// together, when it has commanders.
    pub fn commander(&self) -> Option<Commanders> {
        self.sections.iter().find_map(|section| match section.role {
            Role::Commander(commanders) => Some(commanders),
            _ => None,
        })
    }

    /// Whether a goldfish game of it can be asked about the outcome.
    pub fn watches(&self, outcome: &Outcome) -> bool {
        self.outcomes.contains(&outcome.kind())
    }
}

impl From<&'static Rules> for Played {
    /// A game played from its rules alone.
    fn from(rules: &'static Rules) -> Self {
        Self::of(rules)
    }
}
