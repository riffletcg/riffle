//! A plain text search over entries of prose, such as rules sections and rules questions,
//! with one order on every host.
//!
//! The search and each entry's parts are folded as names are compared, and the search's
//! words are its folded text split at spaces. An entry is found when each word is somewhere
//! in one of its parts, so that `tramp` finds "Trample". The entries found are shown in this
//! order:
//!
//! 1. those with a part that is the whole search;
//! 2. then those with a part that starts with the whole search;
//! 3. then those with a part that holds every word;
//! 4. then the rest, whose words are spread over their parts.
//!
//! Within each of the first three, an entry whose earliest such part comes earlier is shown
//! first, so a heading outranks a section's text when the heading is given before it. Ties
//! keep the order the entries were given in. A search with no words finds nothing.

use riffle_core_api::{Stamp, TextEntry, TextFound, saturate};
use riffle_core_names::fold;

/// How near a part is to a search: 0 when it is the search, 1 when it starts with it, 2 when
/// it holds every word, and 3 otherwise.
fn nearness(part: &str, asked: &str, words: &[&str]) -> u8 {
    if part == asked {
        0
    } else if part.starts_with(asked) {
        1
    } else if words.iter().all(|word| part.contains(word)) {
        2
    } else {
        3
    }
}

/// The entries a search finds, by their places in the entries given, in the order they are
/// shown.
pub fn search_text(search: &str, entries: &[TextEntry]) -> TextFound {
    let asked = fold(search);
    let words: Vec<&str> = asked.split(' ').filter(|word| !word.is_empty()).collect();
    let mut found: Vec<(u8, usize, usize)> = Vec::new();
    if !words.is_empty() {
        for (at, entry) in entries.iter().enumerate() {
            let parts: Vec<String> = entry.parts.iter().map(|part| fold(part)).collect();
            let holds = |word: &&str| parts.iter().any(|part| part.contains(word));
            if words.iter().all(holds) {
                let nearest = parts
                    .iter()
                    .enumerate()
                    .map(|(place, part)| (nearness(part, &asked, &words), place))
                    .min()
                    .filter(|(nearness, _)| *nearness < 3)
                    .unwrap_or((3, 0));
                found.push((nearest.0, nearest.1, at));
            }
        }
    }
    found.sort_unstable();
    TextFound {
        stamp: Stamp::default(),
        positions: found.into_iter().map(|(_, _, at)| saturate(at)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(parts: &[&str]) -> TextEntry {
        TextEntry {
            parts: parts.iter().map(|part| (*part).to_owned()).collect(),
        }
    }

    fn found(search: &str, entries: &[TextEntry]) -> Vec<u32> {
        search_text(search, entries).positions
    }

    #[test]
    fn every_word_must_be_found_somewhere_in_the_entry() {
        let entries = [
            entry(&[
                "702.19",
                "Trample",
                "A creature with trample can deal excess damage.",
            ]),
            entry(&[
                "702.9",
                "Flying",
                "A creature with flying can't be blocked.",
            ]),
        ];
        assert_eq!(found("creature damage", &entries), [0]);
        assert_eq!(found("tramp", &entries), [0]);
        assert_eq!(found("creature", &entries), [0, 1]);
        assert_eq!(found("menace", &entries), Vec::<u32>::new());
        assert_eq!(found("  ", &entries), Vec::<u32>::new());
    }

    #[test]
    fn a_part_that_is_the_search_comes_first_then_one_that_starts_with_it() {
        let entries = [
            entry(&["1", "Rules", "Flying is a keyword."]),
            entry(&["2", "Flying creatures", ""]),
            entry(&["3", "Flying", ""]),
            entry(&["4", "Fly", "and creatures"]),
        ];
        assert_eq!(found("FLYING", &entries), [2, 1, 0]);
        assert_eq!(found("fly creatures", &entries), [1, 3]);
    }

    #[test]
    fn an_earlier_part_outranks_a_later_one_and_ties_keep_their_order() {
        let entries = [
            entry(&["5", "Combat", "Blockers are declared."]),
            entry(&["6", "Blockers", ""]),
            entry(&["7", "Declare blockers step", ""]),
            entry(&["8", "Other", "declare blockers"]),
        ];
        assert_eq!(found("declare blockers", &entries), [3, 2, 0]);
        assert_eq!(found("blockers", &entries), [1, 0, 2, 3]);
    }
}
