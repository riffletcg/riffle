//! The core's words for its codes: a code's message in a language, filled in with the code's
//! parameters.
//!
//! The messages are the files `core/messages/<language>.json`, each message in ICU
//! MessageFormat. They are built into the core, so every host says a code in the same words
//! whether or not its platform formats MessageFormat. This reads the part of the form the
//! messages use: a parameter by its name; `select` on a parameter's value; `plural`, with
//! exact values such as `=0`, the language's plural forms, and `#` for the number; and ICU's
//! quoting, where two apostrophes are one and an apostrophe before a brace quotes the text up
//! to the next. A number is written as English writes one, grouped in thousands, with at most
//! three decimal places.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::Value;

/// The language the messages are written in, which every other falls back to, code by code.
const SOURCE: &str = "en";

/// Every language's message file, by its language.
const FILES: [(&str, &str); 1] = [(SOURCE, include_str!("../../../messages/en.json"))];

type Messages = HashMap<String, String>;

fn languages() -> &'static HashMap<&'static str, Messages> {
    static READ: OnceLock<HashMap<&'static str, Messages>> = OnceLock::new();
    READ.get_or_init(|| {
        let read = |text| serde_json::from_str(text).expect("a message file holds texts by code");
        FILES
            .iter()
            .map(|(language, text)| (*language, read(text)))
            .collect()
    })
}

/// The words for a code and its parameters in a language, such as `en` or `en-GB`.
///
/// A language the core has no words in is read as the language its tag narrows, `en-GB` as
/// `en`, and a code a language has no words for is said in English. A code the core has no
/// words for at all is given as it is, so nothing a result says is lost. A parameter a message
/// names and the code was not given is shown as its name in braces.
pub fn message(code: &str, params: &HashMap<String, Value>, language: &str) -> String {
    let languages = languages();
    let mut tag = language;
    let pattern = loop {
        let found = languages.get(tag).and_then(|messages| messages.get(code));
        match (found, tag.rfind('-')) {
            (Some(pattern), _) => break Some(pattern),
            (None, Some(end)) => tag = &tag[..end],
            (None, None) => break languages[SOURCE].get(code),
        }
    };
    match pattern {
        Some(pattern) => {
            let mut words = String::new();
            Filling { params }.message(pattern, 0, None, &mut words);
            words
        }
        None => code.to_owned(),
    }
}

/// A message's parameters, to fill its pattern with.
struct Filling<'a> {
    params: &'a HashMap<String, Value>,
}

impl Filling<'_> {
    /// Write a pattern from a place up to the brace that closes it, or to its end, and give
    /// where it stopped. Inside a plural form, `#` is the number, written.
    fn message(&self, text: &str, mut at: usize, number: Option<&str>, out: &mut String) -> usize {
        while let Some(character) = text[at..].chars().next() {
            match character {
                '}' => return at,
                '{' => at = self.argument(text, at + 1, out),
                '#' if number.is_some() => {
                    out.push_str(number.unwrap_or_default());
                    at += 1;
                }
                '\'' => at = quoted(text, at, number.is_some(), out),
                _ => {
                    out.push(character);
                    at += character.len_utf8();
                }
            }
        }
        at
    }

    /// Write an argument from just after its opening brace, and give the place after its
    /// closing brace: a parameter shown as it is, or the words a `select` or a `plural`
    /// chooses by it.
    fn argument(&self, text: &str, at: usize, out: &mut String) -> usize {
        let (name, mut at) = word(text, at);
        let value = self.params.get(name);
        if !text[at..].starts_with(',') {
            match value {
                Some(value) => out.push_str(&shown(value)),
                None => out.push_str(&format!("{{{name}}}")),
            }
            return at + 1;
        }
        let kind;
        (kind, at) = word(text, at + 1);
        let counting = kind == "plural";
        let mut forms: Vec<(&str, usize)> = Vec::new();
        if text[at..].starts_with(',') {
            at += 1;
            loop {
                let (key, next) = word(text, at);
                if key.is_empty() {
                    at = next;
                    break;
                }
                // The form's words start after its opening brace, and are read here only to
                // find where they end.
                let start = next + 1;
                let mut skipped = String::new();
                let number = counting.then_some("");
                at = self.message(text, start, number, &mut skipped) + 1;
                forms.push((key, start));
            }
        }
        let chosen = match (kind, value) {
            ("plural", Some(value)) => number(value).and_then(|count| {
                let exact = format!("={}", plain(count));
                let form = (forms.iter()).find(|(key, _)| *key == exact || *key == category(count));
                form.map(|(_, start)| (*start, Some(written(count))))
            }),
            ("select", Some(value)) => {
                let key = selected(value);
                let form = forms.iter().find(|(each, _)| *each == key);
                form.map(|(_, start)| (*start, None))
            }
            _ => None,
        };
        let other = || {
            let form = forms.iter().find(|(key, _)| *key == "other");
            form.map(|(_, start)| (*start, value.and_then(number).map(written)))
        };
        match chosen.or_else(other) {
            Some((start, count)) => {
                let count = counting.then(|| count.unwrap_or_default());
                self.message(text, start, count.as_deref(), out);
            }
            None if forms.is_empty() => out.push_str(&value.map(shown).unwrap_or_default()),
            None => {}
        }
        // The closing brace of the argument, after its last form.
        text[at..].find('}').map_or(text.len(), |end| at + end + 1)
    }
}

/// A name, a kind, or a form's key: the text up to a comma, a brace, or a space, with the
/// spaces around it left out. Gives the text and the place after the spaces that follow it.
fn word(text: &str, at: usize) -> (&str, usize) {
    let start = at + (text[at..].len() - text[at..].trim_start().len());
    let length = text[start..]
        .find(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}'))
        .unwrap_or(text.len() - start);
    let end = start + length;
    let after = end + (text[end..].len() - text[end..].trim_start().len());
    (&text[start..end], after)
}

/// ICU's quoting at an apostrophe: two are one apostrophe, and one before a brace, or before
/// `#` in a plural form, quotes the text up to the next apostrophe. Any other is itself.
/// Gives the place after what was read.
fn quoted(text: &str, at: usize, counting: bool, out: &mut String) -> usize {
    let rest = &text[at + 1..];
    if rest.starts_with('\'') {
        out.push('\'');
        return at + 2;
    }
    if rest.starts_with(['{', '}']) || (counting && rest.starts_with('#')) {
        let end = rest.find('\'').unwrap_or(rest.len());
        out.push_str(&rest[..end]);
        return (at + 1 + end + 1).min(text.len());
    }
    out.push('\'');
    at + 1
}

/// A parameter as a sentence shows it.
fn shown(value: &Value) -> String {
    match value {
        Value::Boolean(flag) => flag.to_string(),
        Value::Integer(_) | Value::Number(_) => number(value).map(written).unwrap_or_default(),
        Value::Text(text) => text.clone(),
        Value::Texts(texts) => texts.join(", "),
        Value::Map(map) => {
            let mut pairs: Vec<String> = map
                .iter()
                .map(|(key, each)| format!("{key}: {each}"))
                .collect();
            pairs.sort();
            pairs.join(", ")
        }
    }
}

/// The value a `select` chooses its words by.
fn selected(value: &Value) -> String {
    match value {
        Value::Integer(whole) => whole.to_string(),
        Value::Number(number) => plain(*number),
        _ => shown(value),
    }
}

/// A parameter as a number: a number, or text that is one.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(whole) => Some(*whole as f64),
        Value::Number(number) => Some(*number),
        Value::Text(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// The plural form of a number in English: `one` for exactly one, and `other` for any other.
#[allow(clippy::float_cmp, reason = "only exactly one takes the form `one`")]
fn category(number: f64) -> &'static str {
    if number == 1.0 { "one" } else { "other" }
}

/// A number with no grouping, as an exact value such as `=0` is written.
fn plain(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{number:.0}")
    } else {
        number.to_string()
    }
}

/// A number as English writes one: grouped in thousands by commas, rounded to at most three
/// decimal places, with no trailing zeros.
fn written(number: f64) -> String {
    if !number.is_finite() {
        return if number.is_nan() {
            "NaN"
        } else if number > 0.0 {
            "∞"
        } else {
            "-∞"
        }
        .to_owned();
    }
    let rounded = format!("{:.3}", number.abs());
    let rounded = rounded.trim_end_matches('0').trim_end_matches('.');
    let (whole, fraction) = rounded.split_once('.').unwrap_or((rounded, ""));
    let mut grouped = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if !fraction.is_empty() {
        grouped = format!("{grouped}.{fraction}");
    }
    if number < 0.0 && grouped != "0" {
        grouped.insert(0, '-');
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(pattern: &str, params: &[(&str, Value)]) -> String {
        let params = params
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()));
        let params = params.collect();
        let mut words = String::new();
        Filling { params: &params }.message(pattern, 0, None, &mut words);
        words
    }

    #[test]
    fn a_plural_takes_an_exact_value_before_its_form_and_writes_the_number() {
        let pattern = "{n, plural, =0 {none} one {# copy} other {# copies}} left";
        assert_eq!(filled(pattern, &[("n", Value::Integer(0))]), "none left");
        assert_eq!(filled(pattern, &[("n", Value::Integer(1))]), "1 copy left");
        assert_eq!(
            filled(pattern, &[("n", Value::Integer(1234))]),
            "1,234 copies left"
        );
        assert_eq!(
            filled(pattern, &[("n", Value::Text("2".into()))]),
            "2 copies left"
        );
    }

    #[test]
    fn a_select_falls_back_to_other_and_may_nest_arguments() {
        let pattern = "{what, select, row {the row} other {the “{what}”}} of {name}";
        let row = [
            ("what", Value::Text("row".into())),
            ("name", Value::Text("A".into())),
        ];
        assert_eq!(filled(pattern, &row), "the row of A");
        let key = [
            ("what", Value::Text("key".into())),
            ("name", Value::Text("B".into())),
        ];
        assert_eq!(filled(pattern, &key), "the “key” of B");
    }

    #[test]
    fn apostrophes_quote_syntax_and_are_letters_otherwise() {
        let pattern = "The card's '{file}' and it''s {name}; '#' {n, plural, other {'#' is #}}";
        let params = [
            ("name", Value::Text("Sol".into())),
            ("n", Value::Integer(3)),
        ];
        assert_eq!(
            filled(pattern, &params),
            "The card's {file} and it's Sol; '#' # is 3"
        );
    }

    #[test]
    fn values_are_shown_as_a_sentence_shows_them() {
        assert_eq!(written(0.333_333), "0.333");
        assert_eq!(written(-1_234_567.5), "-1,234,567.5");
        assert_eq!(written(-0.0001), "0");
        let texts = Value::Texts(vec!["red".into(), "blue".into()]);
        assert_eq!(filled("{a} {b}", &[("a", texts)]), "red, blue {b}");
    }

    #[test]
    fn a_language_falls_back_to_the_one_it_narrows_and_then_to_english() {
        let params = HashMap::from([("game".to_owned(), Value::Text("chess".into()))]);
        let english = message("list.unknown_game", &params, "en");
        assert_eq!(english, "Riffle does not know the game “chess”.");
        assert_eq!(message("list.unknown_game", &params, "en-GB"), english);
        assert_eq!(message("list.unknown_game", &params, "xx"), english);
        assert_eq!(message("no.such_code", &params, "en"), "no.such_code");
    }
}
