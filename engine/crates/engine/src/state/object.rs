//! Objects: what each is, what is kept of one that has left, and making, moving, and finding them.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use super::About;
use super::{Game, ObjectId, PlayerId, Target};
use crate::derive::Chars;
use crate::language::{Ability, Behaviour, FaceDown, Zone};
use crate::mana::Mana;
use crate::word::Word;

/// What was chosen as a spell or ability was put on the stack.
#[derive(Clone, Debug, Default)]
pub struct Spell {
    /// For an ability on the stack: the object it came from, and the ability.
    pub ability: Option<(ObjectId, Arc<Ability>)>,
    pub targets: Vec<Target>,
    /// The names of the alternative and additional costs that were paid.
    pub paid: Vec<String>,
    /// What the event that triggered the ability was about.
    pub about: About,
    /// The value chosen for X.
    pub x: u32,
    /// The modes chosen, by their places.
    pub modes: Vec<usize>,
    /// Whether this is a copy of a spell, which is no card.
    pub copy: bool,
    /// Whether the targets were fixed by what made the ability, and none is chosen anew.
    pub carried: bool,
    /// The mana spent to cast the spell, by kind.
    pub spent: Mana,
    /// Whether a split card was cast as both its halves (702.102).
    pub fused: bool,
    /// The objects given to pay its costs, as they were.
    pub given: Vec<ObjectId>,
    /// The cards spliced onto it, whose effects it gets after its own (702.47).
    pub spliced: Vec<Arc<Behaviour>>,
}

/// How a face-down spell or permanent is face down, and so how it may be turned face up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Veil {
    pub face_down: FaceDown,
    /// Whether it was manifested or cloaked, and so may be turned face up for its mana cost
    /// if it is a creature card.
    pub manifested: bool,
}

/// Leave to cast a card from where it is: for the alternative cost of a name, or for its
/// mana cost when none is named, from a turn on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permit {
    pub way: Option<String>,
    pub turn: u32,
}

/// What few objects ever have: kept out of [`Object`] itself, which every copy of a game
/// copies.
#[derive(Clone, Debug, Default)]
pub struct Rare {
    /// For a permanent that phased out indirectly, with what it was attached to, which it
    /// phases in with (702.26g).
    pub phased_with: Option<ObjectId>,
    /// The creature this card haunts, from exile (702.55).
    pub haunting: Option<ObjectId>,
    /// The attackers it must block this combat if able (509.1c).
    pub must_block: Vec<ObjectId>,
    /// The card name chosen for it (201.3).
    pub named: Option<String>,
    /// The colour chosen for it as it entered (105.3, 614.12a).
    pub colour: Option<Word>,
    /// For an Aura that returned a card and was attached to it, the permanent the card
    /// became, which is all it may enchant from then on.
    pub follows: Option<ObjectId>,
    /// The marks it has, such as monstrous.
    pub marks: Vec<String>,
    /// The band it attacks in, named by the first creature of the band (702.22).
    pub band: Option<ObjectId>,
    /// Whether no player owns it, as no one owns a Flesh and Blood macro (1.5.1a): it is kept
    /// with the player who controls it, and no filter finds it to be theirs.
    pub unowned: bool,
}

static NOTHING_RARE: Rare = Rare {
    phased_with: None,
    haunting: None,
    must_block: Vec::new(),
    named: None,
    colour: None,
    follows: None,
    marks: Vec::new(),
    band: None,
    unowned: false,
};

#[derive(Clone, Debug)]
pub struct Object {
    pub id: ObjectId,
    /// The card's number, kept through every zone. A token or an ability has none.
    pub card: Option<u32>,
    pub owner: PlayerId,
    /// Who controls the object before any effect says otherwise.
    pub controller: PlayerId,
    pub zone: Zone,
    /// What the card is printed with.
    pub printed: Arc<Behaviour>,
    /// The values a copy of this object would take: the printed ones, unless the object
    /// entered as a copy of another or has transformed.
    pub copiable: Arc<Behaviour>,
    /// When the object entered its zone or was last attached, for ordering effects.
    pub timestamp: u64,
    /// Who was last seen to control it, with every effect counted, and since when.
    pub held_by: PlayerId,
    pub control_since: u64,
    pub tapped: bool,
    pub damage: u32,
    /// Whether a source with deathtouch has dealt it damage since the rules last checked.
    pub deathtouched: bool,
    pub counters: BTreeMap<Word, u32>,
    /// The permanent, card, or player it is attached to.
    pub attached_to: Option<Target>,
    /// The player or permanent it is attacking.
    pub attacking: Option<Target>,
    /// The attackers it is blocking.
    pub blocking: Vec<ObjectId>,
    /// Whether, as an attacker, it has been blocked.
    pub blocked: bool,
    /// Whether it has dealt combat damage in this combat's first combat damage step.
    pub struck: bool,
    /// Whether it is a token.
    pub token: bool,
    /// Whether it shows its other face.
    pub transformed: bool,
    /// Whether it is face down: private to every player but its owner and controller.
    pub face_down: bool,
    /// Whether it has been revealed where it is: every player knows what it is while it
    /// stays this object, or, in a library, until the library is shuffled (701.20).
    pub revealed: bool,
    /// For a face-down spell or permanent, which shows the values the game's rules give
    /// such a thing in place of its own: how it is face down.
    pub veil: Option<Veil>,
    /// Leave its owner has to cast it from where it is: an Adventurer card exiled as its
    /// Adventure resolved, a foretold card, a plotted card.
    pub permit: Option<Permit>,
    /// Whether a loyalty ability of it has been activated this turn.
    pub used: bool,
    /// Its level, which a Class's abilities read; 0 when it has none (717.2).
    pub level: u32,
    /// The card it was melded with, and that card's printed values: a melded permanent is
    /// one object that two cards make (713.6).
    pub melded: Option<(u32, Arc<Behaviour>)>,
    /// For a dungeon, the room its venture marker is in.
    pub room: Option<u32>,
    /// The players who goaded it, until each one's next turn (701.15).
    pub goaded: Vec<PlayerId>,
    /// Whether it has phased out: it is treated as though it does not exist (702.26).
    pub phased_out: bool,
    /// What few objects ever have, apart, so that copying a game stays cheap.
    pub rare: Option<Box<Rare>>,
    /// Whether a player other than the one who controlled it as it became this spell or
    /// permanent has controlled it since.
    pub changed_hands: bool,
    /// The object this card was in the zone it came from.
    pub previous: Option<ObjectId>,
    /// The cards abilities of this object exiled, by the name each pair of abilities
    /// shares.
    pub linked: BTreeMap<String, Vec<ObjectId>>,
    pub spell: Option<Spell>,
    /// Its characteristics where no other object's effects reach, once worked out, for an
    /// object whose own abilities define none of them. Forgotten when the object changes.
    pub(crate) own: OnceLock<Chars>,
}

impl Object {
    /// What few objects ever have, all of it nothing unless set.
    pub fn rare(&self) -> &Rare {
        self.rare.as_deref().unwrap_or(&NOTHING_RARE)
    }

    /// What few objects ever have, to change.
    pub fn rare_mut(&mut self) -> &mut Rare {
        self.rare.get_or_insert_with(Box::default)
    }
}

/// An object as it last was on the battlefield or the stack.
#[derive(Clone, Debug)]
pub struct Known {
    pub chars: Chars,
    pub owner: PlayerId,
    pub counters: BTreeMap<Word, u32>,
    pub linked: BTreeMap<String, Vec<ObjectId>>,
    /// What was chosen for it, when it was a spell or an ability on the stack, and the
    /// values a copy of it would take.
    pub spell: Option<Spell>,
    pub copiable: Arc<Behaviour>,
    pub attached_to: Option<Target>,
    /// The player or permanent it was attacking.
    pub attacking: Option<Target>,
    pub token: bool,
}

/// The objects of a game, each found by its number at once.
///
/// An object's number is its place in `places`, which holds where the object is kept in
/// `kept`. Numbers are never used again, so `places` grows by one for each object a game
/// makes, while `kept` holds only the objects that exist.
///
/// A copy of a game shares every object with the game it was copied from until one of the
/// two changes it, so copying a game to undo an action or to search from it copies no
/// object the copy does not change.
#[derive(Clone, Debug, Default)]
pub(super) struct Objects {
    kept: Vec<Arc<Object>>,
    places: Vec<Option<u32>>,
}

impl Objects {
    pub(super) fn place(&self, id: ObjectId) -> Option<usize> {
        let place = self.places.get(id.0 as usize).copied().flatten()?;
        Some(place as usize)
    }

    pub(super) fn get(&self, id: ObjectId) -> Option<&Object> {
        self.place(id).map(|place| &*self.kept[place])
    }

    pub(super) fn get_mut(&mut self, id: ObjectId) -> Option<&mut Object> {
        self.place(id)
            .map(|place| Arc::make_mut(&mut self.kept[place]))
    }

    /// Every object, in the order of their numbers.
    pub(super) fn iter(&self) -> impl Iterator<Item = &Object> {
        self.places
            .iter()
            .flatten()
            .map(|place| &*self.kept[*place as usize])
    }

    pub(super) fn len(&self) -> usize {
        self.kept.len()
    }

    pub(super) fn insert(&mut self, object: Object) {
        let number = object.id.0 as usize;
        if self.places.len() <= number {
            self.places.resize(number + 1, None);
        }
        self.places[number] = u32::try_from(self.kept.len()).ok();
        self.kept.push(Arc::new(object));
    }

    pub(super) fn remove(&mut self, id: ObjectId) -> Option<Object> {
        let place = self.places.get_mut(id.0 as usize)?.take()? as usize;
        let object = self.kept.swap_remove(place);
        if let Some(moved) = self.kept.get(place) {
            self.places[moved.id.0 as usize] = u32::try_from(place).ok();
        }
        Some(Arc::unwrap_or_clone(object))
    }
}

impl Game {
    /// A new object in no zone yet.
    pub(super) fn make(
        &mut self,
        owner: PlayerId,
        card: Option<u32>,
        printed: Arc<Behaviour>,
    ) -> Object {
        self.next_object += 1;
        let now = self.tick();
        Object {
            id: ObjectId(self.next_object),
            card,
            owner,
            controller: owner,
            zone: Zone::LIBRARY,
            copiable: Arc::clone(&printed),
            printed,
            timestamp: now,
            held_by: owner,
            control_since: now,
            tapped: false,
            damage: 0,
            deathtouched: false,
            counters: BTreeMap::new(),
            attached_to: None,
            attacking: None,
            blocking: Vec::new(),
            blocked: false,
            struck: false,
            token: false,
            transformed: false,
            face_down: false,
            revealed: false,
            veil: None,
            permit: None,
            used: false,
            level: 0,
            melded: None,
            room: None,
            goaded: Vec::new(),
            phased_out: false,
            rare: None,
            changed_hands: false,
            previous: None,
            linked: BTreeMap::new(),
            spell: None,
            own: OnceLock::new(),
        }
    }

    /// The colour chosen for an object as it entered (105.3).
    pub fn chosen_colour(&self, id: ObjectId) -> Option<Word> {
        self.object(id)?.rare().colour
    }

    pub(super) fn place(&mut self, mut object: Object, zone: Zone) -> ObjectId {
        self.touch_in(Some(zone));
        let id = object.id;
        object.zone = zone;
        object.own = OnceLock::new();
        self.zone_mut(zone, object.owner).push(id);
        self.count_elsewhere(&object, 1);
        self.objects.insert(object);
        id
    }

    /// Whether an object is in exile, the command zone, or a graveyard, and has an ability
    /// that may work from there.
    pub(super) fn works_elsewhere(&self, object: &Object) -> bool {
        matches!(object.zone, Zone::EXILE | Zone::COMMAND | Zone::GRAVEYARD)
            && object.printed.works_elsewhere(self.rules.keywords)
    }

    /// Count an object that comes into its zone, or with `-1` leaves it.
    pub(super) fn count_elsewhere(&mut self, object: &Object, change: i32) {
        if self.works_elsewhere(object) {
            self.elsewhere = self.elsewhere.saturating_add_signed(change);
        }
    }

    /// Count again the objects with abilities that work outside the battlefield, after the
    /// cards in the zones were dealt again.
    pub(crate) fn recount_elsewhere(&mut self) {
        self.elsewhere = self.counted_elsewhere();
    }

    pub(super) fn counted_elsewhere(&self) -> u32 {
        let counted = self
            .objects
            .iter()
            .filter(|object| self.works_elsewhere(object));
        crate::saturate(counted.count())
    }

    /// Whether any object outside the battlefield has an ability that works where it is.
    pub(crate) fn any_elsewhere(&self) -> bool {
        self.elsewhere > 0
    }

    /// Put a new card into a zone, as when a game is set up. No event happens.
    pub fn add_card(&mut self, owner: PlayerId, behaviour: Arc<Behaviour>, zone: Zone) -> ObjectId {
        self.next_card += 1;
        let mut object = self.make(owner, Some(self.next_card), behaviour);
        if zone == Zone::BATTLEFIELD {
            (self.rules.enters)(&object.printed, &mut object.counters);
        }
        self.place(object, zone)
    }

    /// Put a player's cards outside the game into their sideboard (400.11), as a game is
    /// dealt, after the decks: a sideboard and a companion, which a companion's reveal, a
    /// wish, or learning may bring in.
    pub fn deal_sideboard(&mut self, owner: PlayerId, cards: &[Arc<Behaviour>]) {
        for card in cards {
            self.add_card(owner, Arc::clone(card), Zone::SIDEBOARD);
        }
    }

    /// Put an emblem, an object that is no card, into the command zone under a player's
    /// control.
    pub(crate) fn add_emblem(&mut self, owner: PlayerId, values: Arc<Behaviour>) -> ObjectId {
        let emblem = self.make(owner, None, values);
        self.place(emblem, Zone::COMMAND)
    }

    /// Put an object that is no card and that no player owns onto the battlefield under a
    /// player's control, as a Flesh and Blood macro is put into the arena (1.5.1). Once it
    /// leaves the battlefield it is gone, as a macro is removed from the game (1.5.3).
    pub fn add_unowned(&mut self, controller: PlayerId, values: Arc<Behaviour>) -> ObjectId {
        let mut object = self.make(controller, None, values);
        object.rare_mut().unowned = true;
        self.place(object, Zone::BATTLEFIELD)
    }

    /// A token about to enter the battlefield, in no zone yet.
    pub(crate) fn make_token(&mut self, owner: PlayerId, behaviour: Arc<Behaviour>) -> Object {
        let mut token = self.make(owner, None, behaviour);
        token.token = true;
        token
    }

    /// Keep an object that is in no zone yet where events can ask about it.
    pub(crate) fn hold(&mut self, object: Object) -> ObjectId {
        let id = object.id;
        self.held.push(id);
        self.objects.insert(object);
        id
    }

    /// Whether an object is in no zone yet.
    pub(crate) fn is_held(&self, id: ObjectId) -> bool {
        self.held.contains(&id)
    }

    /// The costs a spell was cast with and its X: of a spell on the stack, of the
    /// permanent it became, or of either as it last was.
    pub fn cast_with(&self, id: ObjectId) -> (&[String], u32) {
        self.cast_as(id)
            .map_or((&[], 0), |spell| (&spell.paid, spell.x))
    }

    /// What was chosen for a spell: on the stack, of the permanent it became, or of either
    /// as it last was.
    pub fn cast_as(&self, id: ObjectId) -> Option<&Spell> {
        let object = self.objects.get(id);
        if let Some(spell) = object.and_then(|object| object.spell.as_ref()) {
            return Some(spell);
        }
        let was = object.and_then(|object| object.previous).unwrap_or(id);
        self.last_known
            .get(&was)
            .and_then(|known| known.spell.as_ref())
    }

    /// Put an ability, or a copy of a spell with the values given, on the stack as an
    /// object of its own.
    pub(crate) fn add_to_stack(
        &mut self,
        controller: PlayerId,
        spell: Spell,
        values: Option<Arc<Behaviour>>,
    ) -> ObjectId {
        let about = values.unwrap_or_else(|| {
            // A card that has moved on since, as an unearthed one has, gives its name as it
            // now is.
            let named = |source: ObjectId| {
                let now = || self.follow(source).and_then(|now| self.name(now));
                self.name(source).or_else(now)
            };
            let name = spell
                .ability
                .as_ref()
                .and_then(|(source, _)| named(*source));
            Arc::new(Behaviour {
                name: format!("ability of {}", name.unwrap_or_default()),
                ..Behaviour::default()
            })
        });
        let mut object = self.make(controller, None, about);
        object.spell = Some(spell);
        self.place(object, Zone::STACK)
    }

    /// The name of an object, as it is or as it last was: of the face it shows.
    pub fn name(&self, id: ObjectId) -> Option<String> {
        let live = self
            .objects
            .get(id)
            .map(|object| crate::derive::face(object).name.clone());
        live.or_else(|| {
            self.last_known
                .get(&id)
                .map(|known| known.chars.name.to_string())
        })
    }

    /// Take an object out of the game's zones and return it.
    pub(crate) fn lift(&mut self, id: ObjectId) -> Option<Object> {
        self.touch_in(self.objects.get(id).map(|object| object.zone));
        let object = self.objects.remove(id)?;
        self.phased.retain(|held| *held != id);
        if self.held.contains(&id) {
            self.held.retain(|held| *held != id);
        } else {
            self.zone_mut(object.zone, object.owner)
                .retain(|held| *held != id);
            self.count_elsewhere(&object, -1);
        }
        Some(object)
    }

    /// Put a lifted object into a zone as the new object it becomes there.
    ///
    /// A card keeps its number and its printed values and nothing else. A token, an
    /// ability, or a copy of a spell that leaves its zone is gone, and `None` is returned.
    pub(crate) fn land(&mut self, old: Object, zone: Zone, bottom: bool) -> Option<ObjectId> {
        let card = old.card?;
        let new = self.land_card(old.owner, card, old.printed, zone, bottom);
        if let Some(object) = self.objects.get_mut(new) {
            object.previous = Some(old.id);
        }
        Some(new)
    }

    /// Put a card into a zone as a new object, with nothing but its number and its printed
    /// values.
    pub(crate) fn land_card(
        &mut self,
        owner: PlayerId,
        card: u32,
        printed: Arc<Behaviour>,
        zone: Zone,
        bottom: bool,
    ) -> ObjectId {
        let mut new = self.make(owner, Some(card), printed);
        if zone == Zone::STACK {
            new.spell = Some(Spell::default());
        }
        if bottom {
            let id = new.id;
            new.zone = zone;
            self.zone_mut(zone, new.owner).insert(0, id);
            self.count_elsewhere(&new, 1);
            self.objects.insert(new);
            self.touch_in(Some(zone));
            id
        } else {
            self.place(new, zone)
        }
    }

    /// Put an object that is in no zone onto the battlefield as it is.
    pub(crate) fn enter(&mut self, object: Object) -> ObjectId {
        self.place(object, Zone::BATTLEFIELD)
    }

    /// The object a card became when it left the zone where it was the given object, if
    /// it has not moved again since; or the object itself while it is still there.
    pub fn follow(&self, id: ObjectId) -> Option<ObjectId> {
        if self.objects.get(id).is_some() {
            return Some(id);
        }
        let next = self
            .objects
            .iter()
            .find(|object| object.previous == Some(id));
        next.map(|object| object.id)
    }

    /// Reveal a card where it is, so that every player knows what it is from now on (701.20),
    /// or forget where it is. No continuous effect reads it.
    pub fn set_revealed(&mut self, id: ObjectId, revealed: bool) {
        if let Some(object) = self.objects.get_mut(id) {
            object.revealed = revealed;
        }
    }

    /// Put a card of a player's library on its bottom. It stays the same object.
    pub(crate) fn sink(&mut self, player: PlayerId, card: ObjectId) {
        let library = &mut self.player_mut(player).library;
        if let Some(place) = library.iter().position(|held| *held == card) {
            library.remove(place);
            library.insert(0, card);
        }
    }

    /// Put a player's library in a random order, drawn from the game's stream.
    pub fn shuffle_library(&mut self, player: PlayerId) {
        let mut library = std::mem::take(&mut self.player_mut(player).library);
        self.stream.shuffle(&mut library);
        // Where a revealed card now is in the library is known to no one.
        for id in &library {
            if self.objects.get(*id).is_some_and(|object| object.revealed)
                && let Some(object) = self.objects.get_mut(*id)
            {
                object.revealed = false;
            }
        }
        self.players[player].library = library;
    }
}
