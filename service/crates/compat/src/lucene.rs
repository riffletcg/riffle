//! The search syntax of pokemontcg.io's `q`, a part of Lucene's, run over the cards as the
//! adapter shapes them, so that every field of an answer can be searched.
//!
//! - `name:charizard` matches a word of the field, `name:char*` a word by a pattern, and
//!   `name:"venusaur v"` the words in that order.
//! - `!name:charizard` matches the whole field and nothing more.
//! - `hp:[100 TO 200]` matches a number in a range, `[` and `]` taking the ends and `{` and
//!   `}` leaving them out, with `*` for an open end.
//! - `set.id:base1` names a field inside another, and a field holding a list matches when
//!   any of its values does.
//! - Terms side by side, or joined by `AND`, must all match; `OR` takes either; a leading
//!   `-` or `NOT` turns a term or a group in brackets around.

use serde_json::Value;

/// A search.
#[derive(Debug, PartialEq)]
pub(crate) enum Query {
    All(Vec<Query>),
    Any(Vec<Query>),
    Not(Box<Query>),
    Term { path: String, wanted: Wanted },
}

/// What a term wants of a field's value.
#[derive(Debug, PartialEq)]
pub(crate) enum Wanted {
    /// Words in order, each of which may be a pattern with `*`.
    Words(Vec<String>),
    /// The whole value, without regard to case.
    Exactly(String),
    /// A number between two ends, each taken or left out.
    Between {
        low: Option<f64>,
        high: Option<f64>,
        with_low: bool,
        with_high: bool,
    },
}

/// Read a search, or say where it cannot be read.
pub(crate) fn parse(text: &str) -> Result<Query, String> {
    let mut reader = Reader { rest: text };
    let query = reader.any()?;
    reader.skip();
    if reader.rest.is_empty() {
        Ok(query)
    } else {
        Err(format!("the search cannot be read from `{}`", reader.rest))
    }
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
    }

    /// Whether the next word is a keyword, taking it if so.
    fn keyword(&mut self, word: &str) -> bool {
        self.skip();
        let taken = self.rest.strip_prefix(word).filter(|after| {
            after.is_empty() || after.starts_with(char::is_whitespace) || after.starts_with('(')
        });
        if let Some(after) = taken {
            self.rest = after;
        }
        taken.is_some()
    }

    fn any(&mut self) -> Result<Query, String> {
        let mut parts = vec![self.all()?];
        while self.keyword("OR") {
            parts.push(self.all()?);
        }
        Ok(one_or(parts, Query::Any))
    }

    fn all(&mut self) -> Result<Query, String> {
        let mut parts = Vec::new();
        loop {
            self.skip();
            let ended = self.rest.is_empty()
                || self.rest.starts_with(')')
                || Reader { rest: self.rest }.keyword("OR");
            if ended {
                break;
            }
            self.keyword("AND");
            parts.push(self.unary()?);
        }
        if parts.is_empty() {
            return Err("a term was expected".to_owned());
        }
        Ok(one_or(parts, Query::All))
    }

    fn unary(&mut self) -> Result<Query, String> {
        self.skip();
        if let Some(after) = self.rest.strip_prefix('-') {
            self.rest = after;
            return Ok(Query::Not(Box::new(self.primary()?)));
        }
        if self.keyword("NOT") {
            return Ok(Query::Not(Box::new(self.primary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Query, String> {
        self.skip();
        if let Some(after) = self.rest.strip_prefix('(') {
            self.rest = after;
            let query = self.any()?;
            self.skip();
            self.rest = self
                .rest
                .strip_prefix(')')
                .ok_or("a bracket is not closed")?;
            return Ok(query);
        }
        self.term()
    }

    fn term(&mut self) -> Result<Query, String> {
        let exactly = self.rest.starts_with('!');
        let rest = self.rest.trim_start_matches('!');
        let (path, value) = rest
            .split_once(':')
            .filter(|(path, _)| {
                !path.is_empty()
                    && path
                        .chars()
                        .all(|letter| letter.is_alphanumeric() || letter == '.' || letter == '_')
            })
            .ok_or_else(|| {
                format!(
                    "`{}` is not a field and a value",
                    rest.split_whitespace().next().unwrap_or(rest)
                )
            })?;
        let (wanted, rest) = if let Some(quoted) = value.strip_prefix('"') {
            let (inside, after) = quoted.split_once('"').ok_or("a quotation is not closed")?;
            (wanted(inside, exactly), after)
        } else if value.starts_with(['[', '{']) {
            let close = value.find([']', '}']).ok_or("a range is not closed")?;
            (range(&value[..=close])?, &value[close + 1..])
        } else {
            let end = value
                .find(|letter: char| letter.is_whitespace() || letter == ')')
                .unwrap_or(value.len());
            if end == 0 {
                return Err(format!("the field {path} has no value"));
            }
            (wanted(&value[..end], exactly), &value[end..])
        };
        self.rest = rest;
        Ok(Query::Term {
            path: path.to_owned(),
            wanted,
        })
    }
}

fn one_or(mut parts: Vec<Query>, many: fn(Vec<Query>) -> Query) -> Query {
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        many(parts)
    }
}

fn wanted(value: &str, exactly: bool) -> Wanted {
    if exactly {
        Wanted::Exactly(value.to_lowercase())
    } else {
        Wanted::Words(words(value, true))
    }
}

fn range(text: &str) -> Result<Wanted, String> {
    let inside = &text[1..text.len() - 1];
    let (low, high) = inside
        .split_once(" TO ")
        .ok_or("a range is two ends joined by TO")?;
    let end = |end: &str| match end.trim() {
        "*" => Ok(None),
        end => end
            .parse()
            .map(Some)
            .map_err(|_| format!("`{end}` is not a number")),
    };
    Ok(Wanted::Between {
        low: end(low)?,
        high: end(high)?,
        with_low: text.starts_with('['),
        with_high: text.ends_with(']'),
    })
}

/// The words of a text in lower case; with `patterns`, `*` stays part of a word.
fn words(text: &str, patterns: bool) -> Vec<String> {
    text.to_lowercase()
        .split(|letter: char| !(letter.is_alphanumeric() || (patterns && letter == '*')))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether a word fits a pattern in which `*` stands for any letters.
fn fits(pattern: &str, word: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == word,
        Some((head, tail)) => {
            word.starts_with(head)
                && (0..=word.len() - head.len())
                    .filter(|start| word.is_char_boundary(head.len() + start))
                    .any(|start| fits(tail, &word[head.len() + start..]))
        }
    }
}

impl Query {
    /// Whether a card, as the adapter shapes it, matches.
    pub(crate) fn matches(&self, card: &Value) -> bool {
        match self {
            Self::All(parts) => parts.iter().all(|part| part.matches(card)),
            Self::Any(parts) => parts.iter().any(|part| part.matches(card)),
            Self::Not(part) => !part.matches(card),
            Self::Term { path, wanted } => values(card, path)
                .into_iter()
                .any(|value| wanted.accepts(value)),
        }
    }
}

impl Wanted {
    fn accepts(&self, value: &Value) -> bool {
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(yes) => yes.to_string(),
            _ => return false,
        };
        match self {
            Self::Exactly(wanted) => text.to_lowercase() == *wanted,
            Self::Words(wanted) => {
                let held = words(&text, false);
                !wanted.is_empty()
                    && held.windows(wanted.len()).any(|run| {
                        run.iter()
                            .zip(wanted)
                            .all(|(word, pattern)| fits(pattern, word))
                    })
            }
            Self::Between {
                low,
                high,
                with_low,
                with_high,
            } => text.parse::<f64>().is_ok_and(|number| {
                let above = low.is_none_or(|low| {
                    if *with_low {
                        number >= low
                    } else {
                        number > low
                    }
                });
                let below = high.is_none_or(|high| {
                    if *with_high {
                        number <= high
                    } else {
                        number < high
                    }
                });
                above && below
            }),
        }
    }
}

/// The values at a path of a shaped value: a field of each object reached, through every
/// entry of a list on the way.
pub(crate) fn values<'a>(value: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut reached = vec![value];
    for field in path.split('.') {
        reached = flatten(reached)
            .into_iter()
            .filter_map(|value| value.get(field))
            .collect();
    }
    flatten(reached)
}

fn flatten(values: Vec<&Value>) -> Vec<&Value> {
    values
        .into_iter()
        .flat_map(|value| match value {
            Value::Array(items) => items.iter().collect(),
            value => vec![value],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn card() -> Value {
        json!({
            "name": "Dark Charizard",
            "hp": "80",
            "subtypes": ["Stage 2"],
            "set": { "id": "base5", "name": "Team Rocket" },
            "attacks": [{ "name": "Nail Flick" }, { "name": "Continuous Fireball" }],
        })
    }

    fn finds(query: &str) -> bool {
        parse(query).unwrap().matches(&card())
    }

    #[test]
    fn a_word_a_pattern_a_phrase_and_a_whole_value_each_match_as_lucene_does() {
        assert!(finds("name:charizard"));
        assert!(finds("name:char*"));
        assert!(finds("name:*zard"));
        assert!(!finds("name:char"));
        assert!(finds("name:\"dark charizard\""));
        assert!(!finds("name:\"charizard dark\""));
        assert!(!finds("!name:charizard"));
        assert!(finds("!name:\"Dark Charizard\""));
    }

    #[test]
    fn ranges_nested_fields_lists_and_their_combinations_match() {
        assert!(finds("hp:[80 TO *]"));
        assert!(!finds("hp:{80 TO *]"));
        assert!(finds("set.id:base5 attacks.name:fireball"));
        assert!(finds("name:pikachu OR subtypes:\"stage 2\""));
        assert!(finds("set.id:base5 -name:pikachu"));
        assert!(!finds("set.id:base5 AND NOT name:charizard"));
        assert!(finds("(name:pikachu OR name:charizard) hp:[1 TO 100]"));
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        for query in [
            "name:",
            "charizard",
            "name:\"open",
            "hp:[1 TO",
            "(name:a",
            "hp:[a TO b]",
        ] {
            assert!(parse(query).is_err(), "{query}");
        }
    }
}
