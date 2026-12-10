//! What the lines of text read from a card say about its printing: its set's code, its
//! collector number, and its language.
//!
//! Each game prints them its own way. The readings are only offered to the decision, which
//! takes a reading its index does not hold as not read, so a line misread as a code costs
//! nothing. The lines are compared in capitals, with the spaces at their ends removed.

use riffle_core_api::Signals;

/// The code, number, and language that the lines of a card of a game show, each absent
/// when no line shows it. A game whose printed text is not read gives nothing.
pub fn read_printed(game: &str, lines: &[String]) -> Signals {
    let lines: Vec<String> = lines
        .iter()
        .map(|line| line.trim().to_uppercase())
        .collect();
    let first = |find: fn(&str) -> Option<(&str, &str)>| {
        let found = lines.iter().find_map(|line| find(line));
        found.map(|(one, other)| (one.to_owned(), other.to_owned()))
    };
    let mut signals = Signals {
        code: None,
        number: None,
        language: None,
    };
    match game {
        "fab" => (signals.code, signals.number) = first(card_id).unzip(),
        "mtg" => {
            signals.number = first(collector_number).map(|(number, _)| number);
            let (code, language) = first(set_and_language).unzip();
            signals.code = code;
            signals.language = language.map(|language| catalog_language(&language));
        }
        _ => {}
    }
    signals
}

/// A Flesh and Blood card id, such as `WTR001`: a set code of three letters or digits,
/// with a letter among them, and a number of three digits.
fn card_id(line: &str) -> Option<(&str, &str)> {
    words(line).map(|(word, _)| word).find_map(|word| {
        let fits = word.len() == 6
            && word.is_ascii()
            && word[..3].bytes().all(capital_or_digit)
            && word[..3].bytes().any(|byte| byte.is_ascii_uppercase())
            && word[3..].bytes().all(|byte| byte.is_ascii_digit());
        fits.then(|| word.split_at(3))
    })
}

/// Magic's collector number over its set's total, such as `0123/0281`, or a line that is
/// the number alone, beside a rarity letter or not, such as `R 0123`.
fn collector_number(line: &str) -> Option<(&str, &str)> {
    let over_total = words(line).find_map(|(number, rest)| {
        let total = rest.strip_prefix('/').map(leading_word)?;
        (digits(number, 1..=4) && digits(total, 1..=4)).then_some((number, total))
    });
    over_total.or_else(|| {
        let rarity = |part: &&str| part.len() == 1 && "CURMSLTP".contains(*part);
        let mut parts: Vec<&str> = line.split(' ').collect();
        if parts.len() > 1 && parts.first().is_some_and(rarity) {
            parts.remove(0);
        }
        if parts.len() > 1 && parts.last().is_some_and(rarity) {
            parts.pop();
        }
        match parts[..] {
            [number] if digits(number, 3..=4) => Some((number, "")),
            _ => None,
        }
    })
}

/// Magic's set code and language, such as `MH3 • EN`.
fn set_and_language(line: &str) -> Option<(&str, &str)> {
    words(line).find_map(|(code, rest)| {
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        let rest = rest.strip_prefix(['•', '·', '*'])?;
        let language = leading_word(rest.strip_prefix(' ').unwrap_or(rest));
        let fits = (3..=5).contains(&code.len())
            && code.bytes().all(capital_or_digit)
            && (2..=3).contains(&language.len())
            && language.bytes().all(|byte| byte.is_ascii_uppercase());
        fits.then_some((code, language))
    })
}

/// The catalog's code for a language Magic prints under another code.
fn catalog_language(printed: &str) -> String {
    let catalog = match printed {
        "JP" => "ja",
        "KR" => "ko",
        "CS" => "zhs",
        "CT" => "zht",
        "SP" => "es",
        other => return other.to_lowercase(),
    };
    catalog.to_owned()
}

/// The words of a line, each with the text after it. A word is a run of letters, digits,
/// and underscores, as a regular expression's word boundaries divide a line.
fn words(line: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = line;
    std::iter::from_fn(move || {
        let start = rest.find(in_word)?;
        let word = leading_word(&rest[start..]);
        rest = &rest[start + word.len()..];
        Some((word, rest))
    })
}

/// The word a text starts with, empty when it starts with anything else.
fn leading_word(text: &str) -> &str {
    &text[..text.find(|letter| !in_word(letter)).unwrap_or(text.len())]
}

fn in_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn capital_or_digit(byte: u8) -> bool {
    byte.is_ascii_uppercase() || byte.is_ascii_digit()
}

fn digits(word: &str, length: std::ops::RangeInclusive<usize>) -> bool {
    length.contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_digit())
}
