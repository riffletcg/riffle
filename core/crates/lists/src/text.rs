//! List text to entries: every shape people paste, read by one parser.
//!
//! The grammar is defined by its vectors, in `core/contracts/list-text/`. A game is read as
//! a list of cards or as a points list of units, by what the game's components are.

mod cards;
mod units;

use riffle_core_api::{Code, Entry, ListText, Problem, Stamp, Value};

/// How a game's list text is read.
pub(crate) enum Dialect {
    Cards(&'static cards::Shapes),
    Units,
}

/// The dialect of a game, or `None` for a game the core does not know.
pub(crate) fn dialect(game: &str) -> Option<Dialect> {
    match game {
        "mtg" => Some(Dialect::Cards(&cards::MTG)),
        "fab" => Some(Dialect::Cards(&cards::FAB)),
        "hs" => Some(Dialect::Cards(&cards::PLAIN)),
        "swl" | "wh40k" => Some(Dialect::Units),
        _ => None,
    }
}

/// Read list text for a game. Every line becomes an entry, part of an entry, a section
/// change, or a problem; none is dropped without a trace except comments and blank lines.
pub fn parse(game: &str, text: &str) -> ListText {
    let mut list = Reading::default();
    // A byte-order mark is what a Windows editor leaves at the start of a file.
    let text = text.trim_start_matches('\u{feff}');
    match dialect(game) {
        Some(Dialect::Cards(shapes)) => cards::read(shapes, text, &mut list),
        Some(Dialect::Units) => units::read(text, &mut list),
        None => list.problem(Code::ListUnknownGame, 0, &[("game", game.into())]),
    }
    ListText {
        stamp: Stamp::new(None),
        game: game.to_owned(),
        title: list.title,
        entries: list.entries,
        problems: list.problems,
    }
}

/// What a parse has gathered so far.
#[derive(Default)]
pub(crate) struct Reading {
    pub title: Option<String>,
    pub entries: Vec<Entry>,
    pub problems: Vec<Problem>,
}

impl Reading {
    /// Record a problem with a line; line 0 is the text as a whole.
    pub fn problem(&mut self, code: Code, line: u32, params: &[(&str, Value)]) {
        let path = if line == 0 {
            String::new()
        } else {
            format!("/lines/{line}")
        };
        self.problems.push(Problem::new(code, path, params));
    }
}

/// An entry with nothing but its place, count, and name.
pub(crate) fn entry(line: u32, input: &str, count: u32, name: &str, section: &str) -> Entry {
    Entry {
        line,
        input: input.to_owned(),
        count,
        name: name.to_owned(),
        section: section.to_owned(),
        qualifier: None,
        set_code: None,
        collector_number: None,
        finish: None,
        points: None,
        options: Vec::new(),
        tags: Vec::new(),
        external_id: None,
        edition: None,
        art_variation: None,
    }
}

/// Split a leading count from a line: `4 Name`, `4x Name`, or `4× Name`. A line with no
/// count is one copy. Fails when the digits are too many to be a count, or when a count is
/// all the line holds.
pub(crate) fn leading_count(line: &str) -> Result<(u32, &str), Code> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = &line[digits..];
    let marked = after.strip_prefix(['x', 'X', '×']).unwrap_or(after);
    if digits > 0 && marked.is_empty() {
        return Err(Code::ListUnreadableLine);
    }
    if digits == 0 || !marked.starts_with(char::is_whitespace) {
        return Ok((1, line));
    }
    let count = line[..digits]
        .parse()
        .map_err(|_| Code::ListCountTooLarge)?;
    Ok((count, marked.trim_start()))
}

/// Whether a line is a comment: `#`, `//`, or anything holding a web address.
pub(crate) fn comment(line: &str) -> Option<&str> {
    if line.contains("://") {
        return Some("");
    }
    let body = line.strip_prefix("//").or_else(|| line.strip_prefix('#'))?;
    Some(body.trim())
}

/// Split a trailing group in the given brackets from a line: `Name (M3C)` gives `Name` and
/// `M3C`.
pub(crate) fn trailing_group(line: &str, open: char, close: char) -> Option<(&str, &str)> {
    let inside = line.strip_suffix(close)?;
    let start = inside.rfind(open)?;
    Some((line[..start].trim_end(), &inside[start + open.len_utf8()..]))
}
