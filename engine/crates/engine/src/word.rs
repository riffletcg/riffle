//! Words: the names of types, subtypes, supertypes, colours, keywords, and counters.
//!
//! The rules ask of these names more than of anything else: whether a permanent is a
//! creature, whether it has haste, how many loyalty counters it has. Each name is kept once
//! for the whole program, the first time it is read, so that two words are the same word
//! exactly when they are kept in the same place, and comparing them compares two addresses
//! rather than two strings letter by letter. Words are ordered by their letters, so every
//! set and map of them keeps the order a string would.
//!
//! A name kept once is kept for as long as the program runs. There are a few thousand such
//! names in every game together, so this costs little. That holds only while the names
//! come from behaviours and rules text, which bound them: text a person gives, such as a
//! player's name or a deck's name, is never made a word, since nothing would bound how many
//! such names a long-running host keeps. Code that holds such text keeps it as a `String`.

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Every word kept so far.
static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

/// A name the rules compare often, kept once for the whole program.
#[derive(Clone, Copy)]
pub struct Word(&'static str);

impl Word {
    /// The word with these letters, kept the first time it is asked for.
    ///
    /// Finding a word takes a lock, so code that names a word it compares often names it
    /// with [`word!`](crate::word!), which finds it once.
    pub fn new(text: &str) -> Self {
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        match kept.get(text) {
            Some(held) => Word(held),
            None => {
                let held: &'static str = Box::leak(text.into());
                kept.insert(held);
                Word(held)
            }
        }
    }

    pub fn as_str(&self) -> &'static str {
        self.0
    }
}

/// The word with these letters, found the first time this line runs and at no cost after.
#[macro_export]
macro_rules! word {
    ($text:expr) => {{
        static WORD: ::std::sync::LazyLock<$crate::Word> =
            ::std::sync::LazyLock::new(|| $crate::Word::new($text));
        *WORD
    }};
}

/// The words of a list of letters, found the first time this line runs and at no cost
/// after.
#[macro_export]
macro_rules! words {
    ($texts:expr) => {{
        static WORDS: ::std::sync::LazyLock<Vec<$crate::Word>> = ::std::sync::LazyLock::new(|| {
            $texts.iter().map(|text| $crate::Word::new(text)).collect()
        });
        WORDS.as_slice()
    }};
}

impl PartialEq for Word {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Word {}

impl PartialOrd for Word {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Word {
    fn cmp(&self, other: &Self) -> Ordering {
        if self == other {
            Ordering::Equal
        } else {
            self.0.cmp(other.0)
        }
    }
}

impl Hash for Word {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl PartialEq<str> for Word {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for Word {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<Word> for &str {
    fn eq(&self, other: &Word) -> bool {
        *self == other.0
    }
}

impl Deref for Word {
    type Target = str;

    fn deref(&self) -> &str {
        self.0
    }
}

impl Borrow<str> for Word {
    fn borrow(&self) -> &str {
        self.0
    }
}

impl AsRef<str> for Word {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl From<&str> for Word {
    fn from(text: &str) -> Self {
        Word::new(text)
    }
}

impl From<String> for Word {
    fn from(text: String) -> Self {
        Word::new(&text)
    }
}

impl From<&String> for Word {
    fn from(text: &String) -> Self {
        Word::new(text)
    }
}

impl From<Word> for String {
    fn from(word: Word) -> Self {
        word.0.to_owned()
    }
}

impl Default for Word {
    fn default() -> Self {
        word!("")
    }
}

impl fmt::Debug for Word {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self.0, f)
    }
}

impl fmt::Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for Word {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for Word {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<str>>::deserialize(deserializer)?;
        Ok(Word::new(&text))
    }
}

/// A word is text in a schema, as it is in a behaviour.
#[cfg(feature = "schema")]
impl schemars::JsonSchema for Word {
    fn inline_schema() -> bool {
        String::inline_schema()
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        String::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

/// A set of words, in the order of their letters, as a set of strings would be.
///
/// The sets the rules read most, an object's types and colours, hold a word or two, so a
/// short sorted list keeps them: asking whether one holds a word compares a few addresses.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Words(Vec<Word>);

impl Words {
    pub fn contains<Q: ?Sized>(&self, word: &Q) -> bool
    where
        Word: PartialEq<Q>,
    {
        self.0.iter().any(|held| held == word)
    }

    /// Add a word; returns whether it was not held already.
    pub fn insert(&mut self, word: Word) -> bool {
        let place = self.0.binary_search(&word);
        if let Err(place) = place {
            self.0.insert(place, word);
        }
        place.is_err()
    }

    /// Take a word out; returns whether it was held.
    pub fn remove(&mut self, word: &Word) -> bool {
        let place = self.0.binary_search(word);
        if let Ok(place) = place {
            self.0.remove(place);
        }
        place.is_ok()
    }

    pub fn retain(&mut self, keep: impl FnMut(&Word) -> bool) {
        self.0.retain(keep);
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Word> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl FromIterator<Word> for Words {
    fn from_iter<I: IntoIterator<Item = Word>>(words: I) -> Self {
        let mut held: Vec<Word> = words.into_iter().collect();
        held.sort_unstable();
        held.dedup();
        Words(held)
    }
}

impl Extend<Word> for Words {
    fn extend<I: IntoIterator<Item = Word>>(&mut self, words: I) {
        for word in words {
            self.insert(word);
        }
    }
}

impl<'a> IntoIterator for &'a Words {
    type Item = &'a Word;
    type IntoIter = std::slice::Iter<'a, Word>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_set().entries(&self.0).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_kept_once_and_ordered_by_its_letters() {
        let creature = Word::new("creature");
        assert_eq!(creature, Word::new(&String::from("creature")));
        assert_eq!(creature, word!("creature"));
        assert!(std::ptr::eq(creature.as_str(), word!("creature").as_str()));
        assert_ne!(creature, Word::new("land"));
        let words: BTreeSet<Word> = ["land", "artifact", "creature"].map(Word::new).into();
        let letters: Vec<&str> = words.iter().map(Word::as_str).collect();
        assert_eq!(letters, ["artifact", "creature", "land"]);
        assert!(words.contains("creature"));
        let read: Word = serde_json::from_str("\"land\"").unwrap();
        assert_eq!(read, Word::new("land"));
        assert_eq!(serde_json::to_string(&read).unwrap(), "\"land\"");
    }

    #[test]
    fn words_keep_the_order_and_the_letters_of_a_set_of_strings() {
        let mut words: Words = ["land", "artifact", "land"]
            .map(Word::new)
            .into_iter()
            .collect();
        assert!(words.insert(Word::new("creature")));
        assert!(!words.insert(Word::new("land")));
        assert!(words.remove(&Word::new("artifact")));
        assert!(!words.remove(&Word::new("artifact")));
        let letters: Vec<&str> = words.iter().map(Word::as_str).collect();
        assert_eq!(letters, ["creature", "land"]);
        assert!(words.contains("land") && words.contains(&word!("creature")));
        assert_eq!(format!("{words:?}"), r#"{"creature", "land"}"#);
    }
}
