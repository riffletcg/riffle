//! Name, seed, and handle normalisation, defined once.
//!
//! Three forms of a string, each for one job:
//!
//! - [`fold`] is the form names are compared in: two names are the same name when their
//!   folded forms are equal.
//! - [`seed`] is the form a printed name takes inside an identifier's seed. It is fixed for
//!   good by the first release that uses it.
//! - [`handle`] is the form a player's handle takes before it is made into a pseudonym.
//!
//! All three depend only on the Unicode tables compiled into the crate, so a native build and
//! a WebAssembly build give the same string.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Fold a name for comparison: compatibility forms unified, case folded, accents and other
/// combining marks removed, typographic quotes and dashes made plain, and space trimmed and
/// collapsed.
///
/// "Lim-Dul's", "Lim-Dûl’s", and a full-width spelling fold to one string.
pub fn fold(name: &str) -> String {
    if name.is_ascii() {
        ascii_fold(name)
    } else {
        unicode_fold(name)
    }
}

/// Fold text that is all ASCII, which has no compatibility forms, marks, or typographic
/// punctuation, and whose case folds to its lower case: the same string [`unicode_fold`]
/// gives, a few times sooner.
fn ascii_fold(name: &str) -> String {
    let mut folded = collapse_spaces(name);
    folded.make_ascii_lowercase();
    folded
}

fn unicode_fold(name: &str) -> String {
    let decomposed: String = name.nfkd().collect();
    let folded = caseless::default_case_fold_str(&decomposed);
    // Case folding can itself produce marks and compatibility forms, so decompose again.
    let bare = folded.nfkd().filter(|c| !is_combining_mark(*c));
    let plain: String = bare.nfkc().map(plain_punctuation).collect();
    collapse_spaces(&plain)
}

/// The keyboard's quote or hyphen for a typographic one, which is what a name gains when it
/// is copied from a page that sets its text.
fn plain_punctuation(c: char) -> char {
    match c {
        '‘' | '’' | 'ʼ' | '′' => '\'',
        '“' | '”' | '″' => '"',
        '‐' | '‑' | '‒' | '–' | '—' | '−' => '-',
        other => other,
    }
}

/// Normalise a printed name for a seed: compatibility forms unified, case folded, everything
/// but letters, digits, marks, and spaces removed, and space trimmed and collapsed.
pub fn seed(name: &str) -> String {
    let kept: String = case_fold(name)
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || is_combining_mark(*c))
        .collect();
    // Removing a character can leave marks out of canonical order, so compose again.
    collapse_spaces(&kept.nfkc().collect::<String>())
}

/// Normalise a player's handle: compatibility forms unified, case folded, and space trimmed
/// and collapsed. Punctuation stays, because it tells handles apart.
pub fn handle(handle: &str) -> String {
    collapse_spaces(&case_fold(handle))
}

/// NFKC and case folding together, stable under repetition.
fn case_fold(text: &str) -> String {
    let composed: String = text.nfkc().collect();
    caseless::default_case_fold_str(&composed).nfkc().collect()
}

fn collapse_spaces(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !collapsed.is_empty() {
            collapsed.push(' ');
        }
        collapsed.push_str(word);
    }
    collapsed
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_name_folds_the_same_with_or_without_its_accent_and_at_any_width() {
        assert_eq!(fold("Lim-Dûl"), "lim-dul");
        assert_eq!(fold("Lim-Dul"), "lim-dul");
        assert_eq!(fold("Ｌｉｍ－Ｄûｌ"), "lim-dul");
        assert_eq!(fold("LIM-DU\u{302}L"), "lim-dul");
        assert_eq!(fold("Lim–Dûl’s"), "lim-dul's");
    }

    #[test]
    fn folding_keeps_punctuation_and_collapses_space() {
        assert_eq!(fold("  Fire  //\u{a0}Ice "), "fire // ice");
        assert_eq!(fold("Urza's Saga"), "urza's saga");
    }

    #[test]
    fn folding_unifies_case_beyond_ascii() {
        assert_eq!(fold("STRASSE"), fold("Straße"));
        assert_eq!(fold("ΣΊΣΥΦΟΣ"), fold("σίσυφος"));
    }

    #[test]
    fn a_seed_drops_punctuation_and_keeps_letters_of_every_script() {
        assert_eq!(seed("Bravo, Showstopper"), "bravo showstopper");
        assert_eq!(seed("Command and Conquer!"), "command and conquer");
        assert_eq!(seed("Lim-Dûl's Vault"), "limdûls vault");
        assert_eq!(seed("ジェイス・ベレレン"), "ジェイスベレレン");
        assert_eq!(seed("T-47 Airspeeder"), "t47 airspeeder");
    }

    #[test]
    fn a_seed_keeps_marks_in_canonical_order_when_punctuation_between_them_goes() {
        let name = "\u{1e026}¡\u{1714}";
        assert_eq!(seed(&seed(name)), seed(name));
    }

    #[test]
    fn a_handle_folds_case_and_width_and_keeps_its_punctuation() {
        assert_eq!(handle(" Mr_Example-99 "), "mr_example-99");
        assert_eq!(handle("ＰＬＡＹＥＲ"), "player");
    }

    proptest! {
        #[test]
        fn every_form_is_stable_when_applied_twice(text in "\\PC*") {
            prop_assert_eq!(fold(&fold(&text)), fold(&text));
            prop_assert_eq!(seed(&seed(&text)), seed(&text));
            prop_assert_eq!(handle(&handle(&text)), handle(&text));
        }

        #[test]
        fn the_ascii_shortcut_folds_as_the_unicode_fold_does(
            text in prop_oneof!["[\\x00-\\x7f]*", any::<String>()],
        ) {
            prop_assert_eq!(fold(&text), unicode_fold(&text));
        }
    }
}
