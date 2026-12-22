//! Effects: what a spell or ability does as it resolves, and what a continuous effect
//! changes.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{
    Ability, Amount, Behaviour, Condition, Cost, FaceDown, Filter, Replacement, Selector, Trigger,
};
use super::{Zone, defending_player, hand, one_card, this, you};
use crate::mana::{Made, Symbols};
use crate::word::Word;

grammar! {

/// One change a continuous effect makes. The kind of change decides the layer it is applied
/// in, and so its order among every other effect. An amount that names `it` is worked out
/// for each affected object. An effect on a player makes the changes a player can have:
/// gaining a keyword, such as protection, and a life total that can't change.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Modification {
    /// The affected object is controlled by this player.
    Control(Selector),
    /// The object's name is this one: as an exception of a copy, its own name, which a copy
    /// of it copies too (707.9b).
    Name(String),
    /// One word of the object's text and type line is read as another: a colour word, a
    /// land type, or a creature type.
    ChangeText { from: Word, to: Word },
    /// The object's land types become these: it loses its other land types and the
    /// abilities its own text gave it.
    SetLandTypes(Vec<Word>),
    /// The object's types become these, and it keeps no other.
    SetTypes(Vec<Word>),
    AddTypes(Vec<Word>),
    /// The object's subtypes become these; it keeps only its land types beside them.
    SetSubtypes(Vec<Word>),
    AddSubtypes(Vec<Word>),
    AddSupertypes(Vec<Word>),
    SetColours(Vec<Word>),
    AddColours(Vec<Word>),
    /// The object is the colour chosen for the object the effect comes from, as well as its
    /// other colours (105.3).
    AddChosenColour,
    LoseAllAbilities,
    /// The object loses the keywords named.
    Lose(Vec<Word>),
    Gain(Vec<Arc<Ability>>),
    /// The object can't gain the keywords named: an effect that would give it one gives it
    /// none, though it keeps one it has apart from such effects (Flesh and Blood's 6.3.7).
    CantGain(Vec<Word>),
    /// Power and toughness as the object's own text defines them.
    DefinePowerToughness(Amount, Amount),
    /// Base power and toughness are set to these.
    SetPowerToughness(Amount, Amount),
    /// Power and toughness are changed by these.
    AddPowerToughness(Amount, Amount),
    SwitchPowerToughness,
    /// Defense is changed by this: Flesh and Blood's modified defense.
    AddDefense(Amount),
    /// The affected player's life total can't change (119.7, 119.8): they neither gain nor
    /// lose life, damage dealt to them takes none away, and they can pay no life.
    LifeCantChange,
}

/// How long a continuous effect from a spell or ability lasts.
#[derive(Copy, Default, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Duration {
    #[default]
    EndOfTurn,
    /// For as long as the object that made it stays on the battlefield.
    WhileOnBattlefield,
    /// Until the controller's next turn begins.
    UntilYourNextTurn,
    Forever,
}

/// One thing a spell or ability does as it resolves.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    /// Deal damage, the object the ability is on being its source unless one is named.
    Damage {
        amount: Amount,
        to: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<Selector>,
        /// Flesh and Blood's arcane damage, which arcane barrier can prevent.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        arcane: bool,
    },
    Draw {
        #[serde(default = "you")]
        who: Selector,
        #[serde(default = "one_card")]
        count: Amount,
    },
    GainLife {
        #[serde(default = "you")]
        who: Selector,
        amount: Amount,
    },
    LoseLife {
        who: Selector,
        amount: Amount,
    },
    /// Add mana to the controller's pool: symbols in braces, or `{any}` for one mana of a
    /// colour the controller chooses; the whole of it as many times as said.
    AddMana {
        mana: Symbols<Made>,
        #[serde(default = "one_card")]
        times: Amount,
    },
    Destroy {
        what: Selector,
        /// "It can't be regenerated."
        #[serde(default)]
        no_regeneration: bool,
    },
    /// Exile objects. With `link`, the object the ability is on remembers what it exiled
    /// under that name. With `until_leaves`, the cards return to where they were when the
    /// object the ability is on leaves the battlefield. With `permit`, each card's owner may
    /// cast it from exile for the alternative cost of that name from the next turn on, as
    /// foretell and plot allow. With `face_down`, the cards are exiled face down.
    Exile {
        what: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        #[serde(default)]
        until_leaves: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        permit: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        face_down: bool,
    },
    /// Put cards from where they are into another zone: onto the battlefield, into a hand,
    /// or on a library, under their owners' control unless said.
    Return {
        what: Selector,
        #[serde(default)]
        to: Zone,
        #[serde(default)]
        counters: BTreeMap<Word, u32>,
        #[serde(default)]
        tapped: bool,
        #[serde(default)]
        under_your_control: bool,
        /// To the bottom of a library, not the top.
        #[serde(default)]
        bottom: bool,
        /// Onto the battlefield attacking what the object this selects attacks, or last
        /// attacked, as ninjutsu puts a creature in (702.49).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attacking: Option<Selector>,
        /// The object the ability is on, an Aura on the battlefield, is attached to the
        /// permanent the card becomes, and from then on enchants only that permanent, as
        /// Animate Dead's does. With the Aura gone from the battlefield, nothing returns.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        attach: bool,
    },
    /// Put counters on objects or give them to players.
    PutCounters {
        what: Selector,
        counter: Word,
        #[serde(default = "one_card")]
        count: Amount,
    },
    RemoveCounters {
        what: Selector,
        counter: Word,
        #[serde(default = "one_card")]
        count: Amount,
    },
    CreateTokens {
        #[serde(default = "one_card")]
        count: Amount,
        token: Arc<Behaviour>,
        #[serde(default)]
        tapped: bool,
        /// The counters each token enters with, as an Incubator token does (701.53).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        counters: BTreeMap<Word, u32>,
        /// What happens to each token made, which the effects name as `it`, as living
        /// weapon attaches its Equipment to the Germ (702.92a).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Effect>,
    },
    /// Create tokens that are copies of an object.
    CopyTokens {
        of: Selector,
        #[serde(default = "one_card")]
        count: Amount,
        #[serde(default)]
        except: Vec<Modification>,
    },
    /// Start a continuous effect on the objects and players selected now.
    Continuous {
        affects: Selector,
        modify: Vec<Modification>,
        #[serde(default)]
        duration: Duration,
    },
    Tap {
        what: Selector,
    },
    Untap {
        what: Selector,
    },
    /// Do the effects only if the condition holds as the ability resolves.
    If {
        condition: Condition,
        then: Vec<Effect>,
        #[serde(default)]
        otherwise: Vec<Effect>,
    },
    /// Each selected player sacrifices permanents of their choice that pass the filter.
    Sacrifice {
        #[serde(default = "you")]
        who: Selector,
        #[serde(default)]
        what: Filter,
        #[serde(default = "one_card")]
        count: Amount,
    },
    /// The controller sacrifices the selected permanents, those of them the controller
    /// controls.
    SacrificeThese {
        what: Selector,
    },
    /// Each selected player discards cards; then the effects are done once for each card
    /// discarded, which they name as `it`, as conniving reads the card (701.50).
    Discard {
        who: Selector,
        #[serde(default = "one_card")]
        count: Amount,
        #[serde(default)]
        random: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Effect>,
    },
    /// Put cards from the top of a library into its owner's graveyard.
    Mill {
        who: Selector,
        count: Amount,
    },
    /// Look at cards from the top of a library, the controller's unless said, and put any
    /// of them on the bottom: scry, and with another player's library, fateseal (701.29).
    Scry {
        count: Amount,
        #[serde(default = "you", skip_serializing_if = "Selector::is_you")]
        of: Selector,
    },
    /// Look at cards from the top of the library and put any of them into the graveyard.
    Surveil {
        count: Amount,
    },
    /// Search the controller's library for a card that passes the filter, put it where
    /// said, and shuffle.
    Search {
        filter: Filter,
        #[serde(default = "hand")]
        to: Zone,
        #[serde(default)]
        tapped: bool,
        /// Only among this many cards from the top of the library.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        top: Option<Amount>,
        /// The counters the card is put onto the battlefield with.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        counters: BTreeMap<Word, u32>,
        /// What happens to the card found, which the effects name as `it`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Effect>,
    },
    Shuffle {
        #[serde(default = "you")]
        who: Selector,
    },
    /// Counter a spell or ability, unless its controller pays a cost when one is given.
    Counter {
        what: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unless: Option<Cost>,
    },
    /// Copy a spell, as many times as said; its controller may choose new targets for
    /// each copy.
    CopySpell {
        what: Selector,
        #[serde(default = "one_card")]
        count: Amount,
    },
    /// Each of two creatures deals damage equal to its power to the other.
    Fight {
        one: Selector,
        other: Selector,
    },
    Attach {
        what: Selector,
        to: Selector,
    },
    Transform {
        what: Selector,
    },
    /// Turn a flip card's permanent so that its flipped half is up, for good.
    FlipCard {
        what: Selector,
    },
    /// The next time each selected permanent would be destroyed this turn, it regenerates.
    Regenerate {
        what: Selector,
    },
    /// Prevent damage that would be dealt this turn to what is selected: the next damage up
    /// to the amount, or all of it when no amount is given.
    Prevent {
        to: Selector,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amount: Option<Amount>,
    },
    /// Make a triggered ability that triggers once, the next time its event happens. It
    /// keeps the targets and the event of the ability that made it.
    Delayed {
        when: Trigger,
        effects: Vec<Effect>,
        /// Whether it is forgotten when the turn ends without its event.
        #[serde(default)]
        this_turn: bool,
    },
    /// Do the effects once for each object or player selected, which they name as `it`.
    ForEach {
        what: Selector,
        effects: Vec<Effect>,
    },
    /// The controller may do the effects.
    May {
        effects: Vec<Effect>,
    },
    /// Do the effects unless the selected player pays the cost, as many times over as
    /// `times` says when it is given.
    Unless {
        who: Selector,
        cost: Cost,
        effects: Vec<Effect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        times: Option<Amount>,
    },
    /// Flip a coin (705). With `call`, the controller calls it as it is flipped and wins
    /// the flip when the call is right; otherwise heads wins. Abilities that watch a player
    /// win or lose a flip trigger.
    Flip {
        #[serde(default)]
        won: Vec<Effect>,
        #[serde(default)]
        lost: Vec<Effect>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        call: bool,
    },
    /// The selected players lose the game.
    Lose {
        who: Selector,
    },
    /// The controller chooses any number of permanents and players that have counters,
    /// and gives each one more counter of each kind it already has.
    Proliferate {},
    /// The controller casts each selected card without paying its mana cost (118.9), from
    /// wherever it is and whatever its type, as the effect resolves. A card that cannot be
    /// cast so stays where it is.
    CastFree {
        what: Selector,
        /// Cast it showing its other face, as a defeated Siege is.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        back: bool,
    },
    /// The controller casts each selected card for its alternative cost of this name, from
    /// wherever it is and whatever its type, as the effect resolves: madness and suspend.
    Cast { what: Selector, way: String },
    /// Put the top cards of the controller's library onto the battlefield face down, each a
    /// 2/2 creature its controller may turn face up for its mana cost if it is a creature
    /// card: manifest (701.40), and with ward {2}, cloak (701.58).
    Manifest {
        #[serde(default = "one_card")]
        count: Amount,
        #[serde(default)]
        face_down: FaceDown,
        /// Look at this many cards from the top and manifest `count` of them, the controller
        /// choosing; the rest are put into the graveyard: manifest dread (701.62).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        among: Option<Amount>,
    },
    /// The controller gets an emblem with these abilities (114): an object in the command
    /// zone that is no card, works from there, and stays for the rest of the game. Its
    /// abilities say they work from the command zone.
    Emblem { abilities: Vec<Arc<Ability>> },
    /// The selected player takes the designation of this name from whoever has it, as
    /// Magic's monarch (726). The game's rules give a designation as an emblem with its
    /// abilities, which one player has at a time.
    Designate {
        name: String,
        #[serde(default = "you")]
        who: Selector,
    },
    /// This permanent's level becomes this number (717.2a).
    Level { to: u32 },
    /// Exile this permanent and the one of the pair named that the controller owns and
    /// controls, and meld them: they enter the battlefield as one permanent, showing the
    /// melded face this card holds (701.42). With no such pair, nothing happens.
    Meld { with: String },
    /// The controller ventures into the dungeon (701.49): with none of theirs in the command
    /// zone, they bring in one of the dungeons named, which the game's rules give, and put
    /// its venture marker on its top room; otherwise the marker moves to the next room, the
    /// controller choosing where an arrow forks. From a bottommost room, the dungeon is
    /// completed and a new one is brought in.
    Venture { dungeons: Vec<String> },
    /// Goad the selected creatures (701.15): until the controller's next turn, each attacks
    /// each combat if able, and a player other than a goading player if able.
    Goad { what: Selector },
    /// Do the effects with a replacement effect of their own, which is applied to the
    /// events they make before any other (614.15): a self-replacement effect.
    Replacing {
        replacement: Replacement,
        effects: Vec<Effect>,
    },
    /// Exile cards from the top of the controller's library until a nonland card is
    /// exiled whose mana value is at most `most`, or less than the object the ability is
    /// on when no amount is given. The controller may cast it without paying its mana
    /// cost; with `or_hand`, one not cast is put into their hand. The other exiled cards go
    /// on the bottom of the library in a random order: cascade (702.85) and discover
    /// (701.57).
    Cascade {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<Amount>,
        #[serde(default)]
        or_hand: bool,
    },
    /// The object the ability is on attacks, as the game's rules have it: in Flesh and
    /// Blood the ability is an attack-proxy, and its source becomes the attack of a new
    /// chain link.
    Attack {},
    /// Each selected player banishes a card at random from their hand face down, and it
    /// returns to their hand as the end phase begins: Flesh and Blood's intimidate. The
    /// player the object the ability is on attacks unless said.
    Intimidate {
        #[serde(default = "defending_player")]
        who: Selector,
    },
    /// The controller gives up cards of their choice from hand for the mana they make, as
    /// a card is given up to pay a cost: Flesh and Blood's pitch (8.5.44). Unless they
    /// have as many such cards as the count, they give up none (8.5.44a).
    Pitch {
        #[serde(default = "one_card")]
        count: Amount,
    },
    /// Reveal the selected cards where they are (701.20): every player knows what each is
    /// while it stays there. Then do the effects once for each card revealed, which they
    /// name as `it`.
    Reveal {
        what: Selector,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<Effect>,
    },
    /// Look at the top cards of the controller's library, revealing them with `reveal`.
    /// With `pick`, the controller chooses one that passes the filter and the effects are
    /// done for it; otherwise they are done for each card in turn, the top one first. The
    /// effects name the card as `it`. The cards still in the library among them are then
    /// put on its bottom in a random order: hideaway (702.75) and ripple (702.60).
    Look {
        count: Amount,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reveal: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pick: Option<Filter>,
        then: Vec<Effect>,
    },
    /// Exchange two things between what the two selectors pick out (701.12): the control
    /// of two permanents, two players' life totals, or the zones of two cards. When the
    /// exchange cannot be made whole, none of it is.
    Exchange {
        one: Selector,
        other: Selector,
        of: Exchanged,
    },
    /// End the turn (725.2): every object on the stack is exiled, every creature leaves
    /// combat, and the turn goes on with its cleanup step.
    EndTurn {},
    /// Each player in turn order from the controller votes for one of the options
    /// (701.38). Each option's effects are done once for each vote it got; with `most`,
    /// only those of the options with the most votes are done, each once.
    Vote {
        options: BTreeMap<String, Vec<Effect>>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        most: bool,
    },
    /// The selected permanents phase out (702.26), with what is attached to them.
    PhaseOut { what: Selector },
    /// Each selected creature blocks the object this one picks out this combat if able,
    /// as provoke has it do (702.39).
    MustBlock {
        what: Selector,
        #[serde(default = "this", skip_serializing_if = "Selector::is_this")]
        blocks: Selector,
    },
    /// For the rest of the game the controller can't cast spells, and at the beginning of
    /// each of their upkeeps they put a copy of this spell on the stack and may choose new
    /// targets for it (702.50).
    Epic {},
    /// The card the object the ability is on became, in a graveyard, is exiled haunting the
    /// creature selected (702.55).
    Haunt { creature: Selector },
    /// The controller chooses a card name, which the object the ability is on keeps and
    /// filters with `named` read (201.3).
    NameCard {},
    /// The controller chooses one of the lists of effects as the effect resolves, and does
    /// it: learning (701.48) and enduring (701.63) are such choices.
    OneOf { options: Vec<Vec<Effect>> },
    /// It becomes day, or night (732.2).
    Daytime { day: bool },
    /// The controller clashes with an opponent they choose (701.30): each reveals the top
    /// card of their library and may put it on the bottom, and the controller wins when
    /// their card's mana value is higher than the other's. The effects happen if they win.
    Clash {
        #[serde(default)]
        won: Vec<Effect>,
    },
    /// Give the selected permanents a mark, or with `remove` take it away: a designation a
    /// permanent has until it leaves, such as monstrous (701.37) or renowned (702.112).
    Mark {
        what: Selector,
        mark: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remove: bool,
    },
    /// The controller controls each selected player during that player's next turn (724):
    /// they make every decision the player would make, and see what the player sees.
    ControlTurn { who: Selector },
    /// The game restarts (728): it ends, and a new one begins at once among the players
    /// still in it, the controller going first. The cards this object exiled under the name
    /// `keep` stay out of the new game (728.5); once its players have kept their hands, those
    /// that pass `enter`, or all of them when it is not given, are put onto the battlefield
    /// under the controller's control, and the rest stay in exile.
    Restart {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keep: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        enter: Option<Filter>,
    },
}

/// What an exchange swaps.
#[derive(Copy, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Exchanged {
    /// The control of two permanents.
    Control,
    /// Two players' life totals.
    Life,
    /// The zones of two cards: each goes where the other was, as aura swap has it.
    Zones,
}

}

impl Effect {
    /// Draw a card.
    pub fn draw_a_card() -> Self {
        Effect::Draw {
            who: Selector::You,
            count: Amount::Fixed(1),
        }
    }

    /// Put what is selected into the zone, as nothing more is said.
    pub fn return_to(what: Selector, to: Zone) -> Self {
        Effect::Return {
            what,
            to,
            counters: BTreeMap::new(),
            tapped: false,
            under_your_control: false,
            bottom: false,
            attacking: None,
            attach: false,
        }
    }

    /// Put counters of the kind on what is selected.
    pub fn put_counters(what: Selector, counter: &str, count: Amount) -> Self {
        Effect::PutCounters {
            what,
            counter: Word::new(counter),
            count,
        }
    }

    /// Remove a counter of the kind from what is selected.
    pub fn remove_counter(what: Selector, counter: &str) -> Self {
        Effect::RemoveCounters {
            what,
            counter: Word::new(counter),
            count: Amount::Fixed(1),
        }
    }

    /// Change what is selected until the end of the turn.
    pub fn continuous(affects: Selector, modify: Vec<Modification>) -> Self {
        Effect::Continuous {
            affects,
            modify,
            duration: Duration::EndOfTurn,
        }
    }

    /// Search the library for a card that passes the filter and put it into the zone.
    pub fn search(filter: Filter, to: Zone) -> Self {
        Effect::Search {
            filter,
            to,
            tapped: false,
            top: None,
            counters: BTreeMap::new(),
            then: Vec::new(),
        }
    }

    /// Destroy what is selected; it may be regenerated.
    pub fn destroy(what: Selector) -> Self {
        Effect::Destroy {
            what,
            no_regeneration: false,
        }
    }

    /// Counter what is selected, with no cost to pay instead.
    pub fn counter(what: Selector) -> Self {
        Effect::Counter { what, unless: None }
    }

    /// The object the ability is on deals the damage to what is selected.
    pub fn damage(amount: Amount, to: Selector) -> Self {
        Effect::Damage {
            amount,
            to,
            source: None,
            arcane: false,
        }
    }

    /// Create the tokens, untapped and with no counters.
    pub fn create_tokens(count: Amount, token: Behaviour) -> Self {
        Effect::CreateTokens {
            count,
            token: Arc::new(token),
            tapped: false,
            counters: BTreeMap::new(),
            then: Vec::new(),
        }
    }

    /// Add the mana, once.
    pub fn add_mana(mana: Symbols<Made>) -> Self {
        Effect::AddMana {
            mana,
            times: one_card(),
        }
    }

    /// Exile what is selected, with nothing more said.
    pub fn exile(what: Selector) -> Self {
        Effect::Exile {
            what,
            link: None,
            until_leaves: false,
            permit: None,
            face_down: false,
        }
    }
}
