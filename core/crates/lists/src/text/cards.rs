//! Lists of cards: a count, a name, and sometimes a printing, under section headers.

use riffle_core_api::{Code, Entry, saturate};
use riffle_core_names::fold;

use super::{Reading, comment, entry, leading_count, trailing_group};

/// What a card game adds to the shared line shapes.
pub(crate) struct Shapes {
    /// Header spellings, folded, and the section each starts.
    sections: &'static [(&'static str, &'static str)],
    /// Keys of `Key: value` lines that name entries, the section they go to, and whether the
    /// value is several names separated by commas.
    keyed: &'static [(&'static str, &'static str, bool)],
    /// Words in parentheses after a name that tell two items of one name apart.
    qualifiers: &'static [&'static str],
    /// The section a sideboard's cards go to: a `Sideboard` header, an `SB:` line, or the
    /// cards after a blank line in a list with no headers.
    sideboard: &'static str,
}

/// Keys of `Key: value` lines that describe the list and name no entry.
const ABOUT_KEYS: &[&str] = &["name", "title", "format", "class", "author", "date"];

const MAIN: &str = "main";
const SIDEBOARD: &str = "sideboard";
const COMMANDER: &str = "commander";
/// The section an export uses for facts about the list itself, such as its name.
const ABOUT: &str = "about";

pub(crate) const PLAIN: Shapes = Shapes {
    sections: &[
        ("deck", MAIN),
        ("main", MAIN),
        ("mainboard", MAIN),
        ("maindeck", MAIN),
        ("main deck", MAIN),
        ("sideboard", SIDEBOARD),
        ("side", SIDEBOARD),
        ("maybeboard", "maybeboard"),
        ("maybe", "maybeboard"),
        ("considering", "maybeboard"),
        ("about", ABOUT),
    ],
    keyed: &[],
    qualifiers: &[],
    sideboard: SIDEBOARD,
};

pub(crate) const MTG: Shapes = Shapes {
    sections: &[
        ("commander", COMMANDER),
        ("commanders", COMMANDER),
        ("companion", "companion"),
        ("tokens", "tokens"),
        ("attractions", "attractions"),
        ("stickers", "stickers"),
    ],
    keyed: &[],
    qualifiers: &[],
    sideboard: SIDEBOARD,
};

pub(crate) const FAB: Shapes = Shapes {
    sections: &[
        ("hero", "hero"),
        ("weapons", "weapons"),
        ("equipment", "equipment"),
        ("inventory", "inventory"),
    ],
    keyed: &[
        ("hero", "hero", false),
        ("weapon", "weapons", true),
        ("weapons", "weapons", true),
        ("equipment", "equipment", true),
    ],
    qualifiers: &["red", "yellow", "blue"],
    // A Flesh and Blood list's sideboard is its inventory: the cards a player may bring in
    // between games (Tournament Rules and Policy 3.3).
    sideboard: "inventory",
};

impl Shapes {
    fn section(&self, header: &str) -> Option<&'static str> {
        let header = fold(header);
        let found = self
            .sections
            .iter()
            .chain(PLAIN.sections)
            .find(|(spelling, _)| *spelling == header);
        found.map(|&(_, section)| match section {
            SIDEBOARD => self.sideboard,
            named => named,
        })
    }

    fn qualifies(&self, word: &str) -> bool {
        self.qualifiers.contains(&fold(word).as_str())
    }
}

pub(crate) fn read(shapes: &Shapes, text: &str, list: &mut Reading) {
    let mut section = MAIN.to_owned();
    let mut saw_header = false;
    let mut saw_main = false;
    for (index, raw) in text.lines().enumerate() {
        let number = saturate(index + 1);
        let line = raw.trim();
        if line.is_empty() {
            // A list with no headers puts its sideboard after a blank line.
            if saw_main && !saw_header {
                section = shapes.sideboard.to_owned();
            }
        } else if let Some(body) = comment(line) {
            // `// Sideboard` is a header in the exports that write it.
            if let Some(named) = shapes.section(header_name(body)) {
                (section, saw_header) = (named.to_owned(), true);
            }
        } else if let Some((key, value)) = keyed(shapes, line) {
            keyed_line(shapes, &key, value, raw, number, list);
            saw_header = true;
        } else if let Some(named) = header(shapes, line, &section) {
            (section, saw_header) = (named, true);
        } else if section == ABOUT {
            if let Some(title) = line.strip_prefix("Name ") {
                list.title = Some(title.trim().to_owned());
            }
        } else {
            match card(shapes, line) {
                Ok(card) => {
                    let section = card.section.map_or(section.clone(), str::to_owned);
                    saw_main |= section == MAIN;
                    let mut entry = card.entry;
                    (entry.line, entry.input, entry.section) = (number, raw.to_owned(), section);
                    if entry.count == 0 {
                        list.problem(Code::ListZeroCount, number, &[("name", entry.name.into())]);
                    } else {
                        list.entries.push(entry);
                    }
                }
                Err(code) => list.problem(code, number, &[("text", line.into())]),
            }
        }
    }
}

/// A header's name without its colon or its count: `Sideboard (15):` is `Sideboard`.
fn header_name(line: &str) -> &str {
    let line = line.trim_end_matches(':').trim_end();
    match trailing_group(line, '(', ')') {
        Some((name, count)) if is_count(count) => name,
        _ => line,
    }
}

fn is_count(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// The section a header line starts, if the line is a header: a known section's name, or
/// any line that ends in a colon or a count in parentheses and has no count of its own,
/// which starts a section of the list's own inside the current one.
fn header(shapes: &Shapes, line: &str, current: &str) -> Option<String> {
    let name = header_name(line);
    let counted = line.starts_with(|c: char| c.is_ascii_digit() || c == '(');
    if counted || name.is_empty() {
        return None;
    }
    if let Some(section) = shapes.section(name) {
        return Some(section.to_owned());
    }
    let top = current.split('/').next().unwrap_or(MAIN);
    (name.len() < line.len()).then(|| format!("{top}/{}", fold(name)))
}

/// A `Key: value` line whose key the game or every list knows: `Hero: Bravo, Showstopper`.
/// Gives the folded key and the value.
fn keyed<'a>(shapes: &Shapes, line: &'a str) -> Option<(String, &'a str)> {
    let (key, value) = line.split_once(':')?;
    let (key, value) = (fold(key), value.trim());
    let known = ABOUT_KEYS.contains(&key.as_str())
        || shapes.keyed.iter().any(|(spelling, _, _)| *spelling == key);
    (known && !value.is_empty()).then_some((key, value))
}

fn keyed_line(shapes: &Shapes, key: &str, value: &str, raw: &str, number: u32, list: &mut Reading) {
    let Some((_, section, many)) = shapes
        .keyed
        .iter()
        .find(|(spelling, _, _)| *spelling == key)
    else {
        if key == "name" || key == "title" {
            list.title = Some(value.to_owned());
        }
        return;
    };
    let names: Vec<&str> = if *many {
        value.split(',').collect()
    } else {
        vec![value]
    };
    for name in names
        .into_iter()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        list.entries.push(entry(number, raw, 1, name, section));
    }
}

struct Card {
    entry: Entry,
    /// A section the line itself names, which wins over the header above it.
    section: Option<&'static str>,
}

fn card(shapes: &Shapes, line: &str) -> Result<Card, Code> {
    let (sideboard, line) = match line.get(..3) {
        Some(prefix) if prefix.eq_ignore_ascii_case("sb:") => (true, line[3..].trim_start()),
        _ => (false, line),
    };
    let (count, rest) = match parenthesised_count(line) {
        Some(counted) => counted?,
        None => leading_count(line)?,
    };
    let mut card = Card {
        entry: entry(0, "", count, "", ""),
        section: sideboard.then_some(shapes.sideboard),
    };
    // `1 [CMR] Sol Ring` writes the set before the name.
    let rest = match rest
        .strip_prefix('[')
        .and_then(|after| after.split_once(']'))
    {
        Some((set, name)) if is_set_code(set) => {
            card.entry.set_code = Some(set.to_ascii_uppercase());
            name.trim_start()
        }
        _ => rest,
    };
    let rest = decorations(shapes, rest, &mut card);
    let rest = printing(shapes, rest, &mut card.entry);
    let rest = match trailing_group(rest, '(', ')') {
        Some((name, word)) if shapes.qualifies(word) => {
            card.entry.qualifier = Some(fold(word));
            name
        }
        _ => rest,
    };
    if rest.is_empty() {
        return Err(Code::ListUnreadableLine);
    }
    card.entry.name = rest.to_owned();
    Ok(card)
}

/// A count written in parentheses before the name: `(3) Command and Conquer`.
fn parenthesised_count(line: &str) -> Option<Result<(u32, &str), Code>> {
    let (count, rest) = line.strip_prefix('(')?.split_once(')')?;
    if !is_count(count) || !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let count = count.parse().map_err(|_| Code::ListCountTooLarge);
    Some(count.map(|count| (count, rest.trim_start())))
}

/// Take the marks an export writes after the name and printing, from the right: `*F*`,
/// `#tag`, `# !Commander`, `[Category]`, and `^Label,#colour^`.
fn decorations<'a>(shapes: &Shapes, line: &'a str, card: &mut Card) -> &'a str {
    let mut rest = line.trim_end();
    loop {
        let last = rest.rsplit(char::is_whitespace).next().unwrap_or("");
        let before_last = rest[..rest.len() - last.len()].trim_end();
        if let Some(marker) = last
            .strip_prefix('*')
            .and_then(|marker| marker.strip_suffix('*'))
        {
            match marker {
                "F" => card.entry.finish = Some("foil".to_owned()),
                "E" => card.entry.finish = Some("etched".to_owned()),
                "CMDR" => card.section = Some(COMMANDER),
                other => card.entry.tags.insert(0, other.to_lowercase()),
            }
            rest = before_last;
        } else if let Some((before, note)) = rest.rsplit_once(" # ") {
            // A note after a lone hash names a section when it starts with a bang.
            match note.trim().strip_prefix('!') {
                Some(place) => label(shapes, place, card),
                None => card.entry.tags.insert(0, note.trim().to_owned()),
            }
            rest = before.trim_end();
        } else if last.len() > 1 && last.starts_with('#') {
            card.entry
                .tags
                .insert(0, last.trim_start_matches(['#', '!']).to_owned());
            rest = before_last;
        } else if let Some((before, mark)) = rest
            .strip_suffix('^')
            .and_then(|inner| inner.rsplit_once('^'))
        {
            let mark = mark.split(',').next().unwrap_or("").trim();
            if !mark.is_empty() {
                card.entry.tags.insert(0, mark.to_owned());
            }
            rest = before.trim_end();
        } else if let Some((before, categories)) = trailing_group(rest, '[', ']') {
            for category in categories.rsplit(',') {
                // A category may carry settings in braces, as in `Maybeboard{noDeck}`.
                label(shapes, category.split('{').next().unwrap_or(""), card);
            }
            rest = before;
        } else {
            return rest;
        }
    }
}

/// Put a card where a label says, when the label names a section; keep it as a tag when it
/// does not.
fn label(shapes: &Shapes, name: &str, card: &mut Card) {
    let name = name.trim();
    match shapes.section(name) {
        Some(section) => card.section = Some(section),
        None if !name.is_empty() => card.entry.tags.insert(0, name.to_owned()),
        None => {}
    }
}

/// Take a printing from the end of a line: `(M3C) 283`, or `(M3C)` alone. A qualifier in
/// parentheses is not a set.
fn printing<'a>(shapes: &Shapes, line: &'a str, entry: &mut Entry) -> &'a str {
    let is_set = |set: &str| is_set_code(set) && !shapes.qualifies(set);
    if let Some((name, set)) = trailing_group(line, '(', ')').filter(|(_, set)| is_set(set)) {
        entry.set_code = Some(set.to_ascii_uppercase());
        return name;
    }
    let Some((before, number)) = line.rsplit_once(char::is_whitespace) else {
        return line;
    };
    match trailing_group(before.trim_end(), '(', ')') {
        Some((name, set)) if is_set(set) => {
            entry.set_code = Some(set.to_ascii_uppercase());
            entry.collector_number = Some(number.to_owned());
            name
        }
        _ => line,
    }
}

fn is_set_code(text: &str) -> bool {
    (2..=6).contains(&text.len()) && text.chars().all(|c| c.is_ascii_alphanumeric())
}
