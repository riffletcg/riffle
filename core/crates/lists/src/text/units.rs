//! Points lists of units, as army builders write them: a unit with its points, and its
//! chosen options either after a colon or on the lines beneath it.

use riffle_core_api::{Choice, Code, Entry};
use riffle_core_names::fold;

use super::{Reading, comment, entry, leading_count, trailing_group};

const BULLETS: &[char] = &['•', '◦', '-', '*', '.'];
/// How lines that an app adds about itself begin.
const FOOTERS: &[&str] = &["exported with", "created with"];

/// The unit that the option lines beneath it belong to.
struct Unit {
    indent: usize,
    bulleted: bool,
    /// Whether the unit became an entry; the options of one that did not go with it.
    kept: bool,
}

pub(crate) fn read(text: &str, list: &mut Reading) {
    let lines: Vec<&str> = text.lines().collect();
    // What stands before the first header describes the army; its first line is the title.
    let first_header = lines.iter().position(|line| header(line.trim()).is_some());
    let preamble = first_header.unwrap_or(0);
    let mut described = lines[..preamble].iter().map(|line| line.trim());
    list.title = described.find(|line| !is_ignored(line)).map(str::to_owned);

    let mut section = "main".to_owned();
    let mut unit: Option<Unit> = None;
    for (index, raw) in lines.iter().enumerate().skip(preamble) {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let line = raw.trim();
        if let Some(named) = header(line) {
            (section, unit) = (named, None);
        } else if !is_ignored(line) {
            let indent = raw.len() - raw.trim_start().len();
            let (bulleted, body) = match line.strip_prefix(BULLETS) {
                Some(body) if body.starts_with(char::is_whitespace) => (true, body.trim_start()),
                _ => (false, line),
            };
            let above = unit.as_ref();
            let is_option =
                bulleted && above.is_some_and(|unit| indent > unit.indent || !unit.bulleted);
            let entries = list.entries.len();
            let read = match above {
                Some(unit) if is_option && unit.kept => option(body, list),
                Some(_) if is_option => Ok(()),
                _ => unit_line(body, raw, number, &section, list),
            };
            if !is_option {
                let kept = list.entries.len() > entries;
                unit = Some(Unit {
                    indent,
                    bulleted,
                    kept,
                });
            }
            if let Err(code) = read {
                list.problem(code, number, &[("text", line.into())]);
            }
        }
    }
}

/// Whether a line says nothing about the army: a blank line, a comment, a line an app adds
/// about itself, or a line wrapped in double plus signs.
fn is_ignored(line: &str) -> bool {
    let line_folded = fold(line);
    line.is_empty()
        || comment(line).is_some()
        || FOOTERS.iter().any(|start| line_folded.starts_with(start))
        || is_wrapped(line, "++")
}

/// The section a header line starts: a line in capitals, a line that ends in a colon, or a
/// line wrapped in single plus signs.
fn header(line: &str) -> Option<String> {
    let name = if let Some(name) = line.strip_suffix(':') {
        name
    } else if is_wrapped(line, "+") && !is_wrapped(line, "++") {
        line.trim_matches('+')
    } else if line.chars().any(char::is_uppercase)
        && !line.chars().any(|c| c.is_lowercase() || c.is_ascii_digit())
    {
        line
    } else {
        return None;
    };
    let name = fold(name);
    (!name.is_empty() && !name.contains(':')).then_some(name)
}

fn is_wrapped(line: &str, marks: &str) -> bool {
    line.len() > 2 * marks.len() && line.starts_with(marks) && line.ends_with(marks)
}

/// Read a unit's line, or a `Key: name, name` line of several entries with no points.
fn unit_line(
    body: &str,
    raw: &str,
    number: u32,
    section: &str,
    list: &mut Reading,
) -> Result<(), Code> {
    let (count, rest) = leading_count(body)?;
    let Some((name, points, after)) = split_at_points(rest) else {
        return keyed_or_bare(count, rest, raw, number, section, list);
    };
    if name.is_empty() {
        return Err(Code::ListUnreadableLine);
    }
    let mut unit = entry(number, raw, count, name, section);
    unit.points = Some(points);
    // Options follow a colon; a total after an equals sign repeats what the parts say.
    let options = after.split('=').next().unwrap_or("");
    if let Some(options) = options.trim().strip_prefix(':') {
        for option in options
            .split(',')
            .map(str::trim)
            .filter(|option| !option.is_empty())
        {
            unit.options.push(choice(option)?);
        }
    }
    push(unit, list);
    Ok(())
}

fn keyed_or_bare(
    count: u32,
    rest: &str,
    raw: &str,
    number: u32,
    section: &str,
    list: &mut Reading,
) -> Result<(), Code> {
    let Some((key, names)) = rest.split_once(": ") else {
        push(entry(number, raw, count, rest, section), list);
        return Ok(());
    };
    let section = fold(key);
    // Some exports mark each name with dots that count something the name itself implies.
    let names = names
        .split(',')
        .map(|name| name.trim().trim_start_matches(BULLETS).trim_start());
    for name in names.filter(|name| !name.is_empty()) {
        push(entry(number, raw, 1, name, &section), list);
    }
    Ok(())
}

fn push(unit: Entry, list: &mut Reading) {
    if unit.count == 0 {
        list.problem(
            Code::ListZeroCount,
            unit.line,
            &[("name", unit.name.into())],
        );
    } else {
        list.entries.push(unit);
    }
}

/// Add an option line to the unit above it.
fn option(body: &str, list: &mut Reading) -> Result<(), Code> {
    let choice = choice(body)?;
    let unit = list.entries.last_mut().ok_or(Code::ListUnreadableLine)?;
    unit.options.push(choice);
    Ok(())
}

fn choice(text: &str) -> Result<Choice, Code> {
    let (count, rest) = leading_count(text)?;
    let (name, points) = match split_at_points(rest) {
        Some((name, points, "")) => (name, Some(points)),
        _ => (rest, None),
    };
    if name.is_empty() {
        return Err(Code::ListUnreadableLine);
    }
    Ok(Choice {
        count,
        name: name.to_owned(),
        points,
    })
}

/// Split a line at its first points group: `Darth Vader (175): Force Choke (5)` gives the
/// name, 175, and what follows the group.
fn split_at_points(line: &str) -> Option<(&str, u32, &str)> {
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(end) = line[from..]
            .find(close)
            .map(|at| from + at + close.len_utf8())
        {
            if let Some((name, group)) = trailing_group(&line[..end], open, close)
                && let Some(points) = points(group)
            {
                return Some((name, points, line[end..].trim()));
            }
            from = end;
        }
    }
    None
}

/// The points a group states: `175`, `175 pts`, `2,000pts`, or `95 points`.
fn points(group: &str) -> Option<u32> {
    let digits = group.trim_end_matches(char::is_alphabetic).trim_end();
    let unit = fold(&group[digits.len()..]);
    let known = ["", "pt", "pts", "point", "points"].contains(&unit.as_str());
    let number: String = digits.chars().filter(|c| *c != ',').collect();
    let is_number = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
    (known && is_number).then(|| number.parse().ok()).flatten()
}
