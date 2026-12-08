//! The evaluator: whether a row of plain data matches an expression.

use std::borrow::Cow;
use std::cmp::Ordering;

use riffle_core_api::{Row, Value};
use riffle_core_names::fold;

use crate::fields::{Kind, folded_columns};
use crate::parse::{Colors, Expr, Operand, Operator, Query, Term, decimal};

impl Query {
    /// Whether a row matches. A term about a column the row lacks does not match, unless
    /// it says "is not".
    ///
    /// The row's text is folded as it is read. A host that matches the same rows against
    /// many searches folds them once into [`FoldedRow`]s and matches those instead.
    pub fn matches(&self, row: &Row) -> bool {
        matches(&self.expr, Read { row, folded: None })
    }

    /// Whether a row folded once matches: the answer [`Query::matches`] gives for the row
    /// it was folded from.
    pub fn matches_folded(&self, row: &FoldedRow) -> bool {
        self.matches_with(&row.row, row.folds.row(0))
    }

    /// Whether a row matches, given its text folded once.
    pub(crate) fn matches_with(&self, row: &Row, folded: Fold) -> bool {
        let read = Read {
            row,
            folded: Some(folded),
        };
        matches(&self.expr, read)
    }
}

/// A row with the text that searches compare folded once, so that it can be matched against
/// any number of searches without being folded again.
#[derive(Clone, Debug, PartialEq)]
pub struct FoldedRow {
    row: Row,
    folds: Folds,
}

impl FoldedRow {
    /// Fold a row's text for every field of every game that compares it folded.
    pub fn new(row: Row) -> Self {
        Self {
            folds: Folds::new(std::slice::from_ref(&row)),
            row,
        }
    }

    /// The row as it was given.
    pub fn row(&self) -> &Row {
        &self.row
    }
}

/// Rows' texts that fields compare folded, folded, end to end in one buffer, so that a
/// search reads them from one place in memory rather than from an allocation for each text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Folds {
    text: String,
    /// Where each text ends in `text`.
    ends: Vec<u32>,
    /// Each row's columns that a field compares folded, row after row, each in the order of
    /// `folded_columns`, with how many texts it and every column before it hold.
    columns: Vec<(&'static str, u32)>,
    /// How many columns each row and every row before it hold.
    rows: Vec<u32>,
}

impl Folds {
    /// Fold rows' text for every field of every game that compares it folded.
    pub(crate) fn new(rows: &[Row]) -> Self {
        let length = (rows.iter())
            .flat_map(|row| {
                folded_columns()
                    .iter()
                    .filter_map(|column| row.fields.get(*column))
            })
            .map(|value| texts(value).iter().map(String::len).sum::<usize>())
            .sum();
        let mut folds = Self {
            text: String::with_capacity(length),
            ends: Vec::new(),
            columns: Vec::new(),
            rows: Vec::new(),
        };
        for row in rows {
            for column in folded_columns() {
                if let Some(value) = row.fields.get(*column) {
                    for each in texts(value).iter() {
                        folds.text.push_str(&fold(each));
                        folds.ends.push(offset(folds.text.len()));
                    }
                    folds.columns.push((*column, offset(folds.ends.len())));
                }
            }
            folds.rows.push(offset(folds.columns.len()));
        }
        folds.text.shrink_to_fit();
        folds.ends.shrink_to_fit();
        folds.columns.shrink_to_fit();
        folds.rows.shrink_to_fit();
        folds
    }

    /// The folded text of the row at a place in the rows given.
    pub(crate) fn row(&self, at: usize) -> Fold<'_> {
        let from = at
            .checked_sub(1)
            .map_or(0, |before| self.rows[before] as usize);
        let columns = &self.columns[from..self.rows[at] as usize];
        Fold {
            text: &self.text,
            ends: &self.ends,
            first: from
                .checked_sub(1)
                .map_or(0, |before| self.columns[before].1),
            columns,
        }
    }
}

/// A place in folded text, which is far shorter than 4 GiB.
fn offset(place: usize) -> u32 {
    u32::try_from(place).expect("folded text is shorter than 4 GiB")
}

/// One row's folded text, in the buffers of the rows it was folded with.
#[derive(Clone, Copy)]
pub(crate) struct Fold<'a> {
    text: &'a str,
    ends: &'a [u32],
    /// The row's columns.
    columns: &'a [(&'static str, u32)],
    /// The place in `ends` of the row's first text.
    first: u32,
}

impl<'a> Fold<'a> {
    /// A column's texts, or none when the row lacks the column.
    fn column(self, column: &str) -> Option<Folded<'a>> {
        let at = self.columns.iter().position(|(name, _)| *name == column)?;
        let first = at
            .checked_sub(1)
            .map_or(self.first, |before| self.columns[before].1) as usize;
        let start = first.checked_sub(1).map_or(0, |before| self.ends[before]);
        Some(Folded::Done {
            text: self.text,
            start,
            ends: &self.ends[first..self.columns[at].1 as usize],
        })
    }
}

/// A row as the evaluator reads it: its values, and its folded text when it was folded once.
#[derive(Clone, Copy)]
struct Read<'a> {
    row: &'a Row,
    folded: Option<Fold<'a>>,
}

impl<'a> Read<'a> {
    fn value(self, column: &str) -> Option<&'a Value> {
        self.row.fields.get(column)
    }

    /// A column's texts, folded, or none when the row lacks the column.
    fn folded(self, column: &str) -> Option<Folded<'a>> {
        match self.folded {
            Some(folded) => folded.column(column),
            None => self.value(column).map(|value| Folded::Raw(texts(value))),
        }
    }
}

/// A column's texts: folded once, as a span of a row's folded text, or folded as they are
/// read.
enum Folded<'a> {
    /// The texts in `text` from `start`, each ending where `ends` says.
    Done {
        text: &'a str,
        start: u32,
        ends: &'a [u32],
    },
    Raw(Cow<'a, [String]>),
}

impl Default for Folded<'_> {
    fn default() -> Self {
        Self::Raw(Cow::Borrowed(&[]))
    }
}

impl Folded<'_> {
    fn iter(&self) -> impl Iterator<Item = Cow<'_, str>> {
        let (done, raw) = match self {
            Self::Done { text, start, ends } => {
                let spans = ends.iter().scan(*start, |start, end| {
                    let span = &text[*start as usize..*end as usize];
                    *start = *end;
                    Some(Cow::Borrowed(span))
                });
                (Some(spans), None)
            }
            Self::Raw(texts) => (None, Some(texts.iter().map(|text| Cow::Owned(fold(text))))),
        };
        done.into_iter().flatten().chain(raw.into_iter().flatten())
    }
}

fn matches(expr: &Expr, row: Read) -> bool {
    match expr {
        Expr::All => true,
        Expr::And(parts) => parts.iter().all(|part| matches(part, row)),
        Expr::Or(parts) => parts.iter().any(|part| matches(part, row)),
        Expr::Not(inner) => !matches(inner, row),
        Expr::Term(term) => term_matches(term, row),
    }
}

fn term_matches(term: &Term, row: Read) -> bool {
    let column = term.field.column;
    let operator = term.operator;
    match (&term.field.kind, &term.operand) {
        (Kind::Text, Operand::Text(want)) => {
            let texts = row.folded(column).unwrap_or_default();
            let mut have = texts.iter();
            match operator {
                Operator::Has => have.any(|text| text.contains(want.as_str())),
                Operator::NotEqual => have.all(|text| text != want.as_str()),
                _ => have.any(|text| text == want.as_str()),
            }
        }
        (Kind::Keyword, Operand::Text(want)) => {
            let texts = row.folded(column).unwrap_or_default();
            let found = texts.iter().any(|text| text == want.as_str());
            found != (operator == Operator::NotEqual)
        }
        (Kind::Number, Operand::Number(want)) => ordered(
            operator,
            number(row.value(column)).and_then(|have| have.partial_cmp(want)),
        ),
        (Kind::Ordered(ranks), Operand::Rank(want)) => {
            let texts = row.folded(column).unwrap_or_default();
            let have = texts.iter().find_map(|text| {
                ranks
                    .iter()
                    .position(|spellings| spellings.contains(&text.as_ref()))
            });
            ordered(operator, have.map(|have| have.cmp(want)))
        }
        (Kind::Colors { letters, within }, Operand::Colors(want)) => {
            let have = row.folded(column).map(|texts| color_set(letters, &texts));
            colors_match(operator, *within, have.as_deref(), want)
        }
        (Kind::Legality(statuses), Operand::Legality { format, market }) => {
            let Some(Value::Map(legalities)) = row.value(column) else {
                return false;
            };
            let by_market = market
                .as_ref()
                .and_then(|market| legalities.get(&format!("{format}@{market}")));
            by_market
                .or_else(|| legalities.get(format))
                .is_some_and(|status| statuses.contains(&status.as_str()))
        }
        (Kind::Price(currency), Operand::Price(want)) => {
            let have = match row.value(column) {
                Some(Value::Map(prices)) => prices.get(*currency).and_then(|price| decimal(price)),
                _ => None,
            };
            ordered(operator, have.map(|have| have.cmp(want)))
        }
        (Kind::Date, Operand::Date { from, to }) => {
            let texts = row.value(column).map(texts).unwrap_or_default();
            let Some(have) = texts.first() else {
                return operator == Operator::NotEqual;
            };
            let inside = have >= from && have <= to;
            match operator {
                Operator::Has | Operator::Equal => inside,
                Operator::NotEqual => !inside,
                Operator::Less => have < from,
                Operator::LessOrEqual => have <= to,
                Operator::Greater => have > to,
                Operator::GreaterOrEqual => have >= from,
            }
        }
        (Kind::Flag(_), Operand::Flag) => matches!(row.value(column), Some(Value::Boolean(true))),
        // The parser pairs every field's kind with its own operand.
        _ => false,
    }
}

/// Apply an ordering operator; a missing value satisfies only "is not".
fn ordered(operator: Operator, order: Option<Ordering>) -> bool {
    let Some(order) = order else {
        return operator == Operator::NotEqual;
    };
    match operator {
        Operator::Has | Operator::Equal => order == Ordering::Equal,
        Operator::NotEqual => order != Ordering::Equal,
        Operator::Less => order == Ordering::Less,
        Operator::LessOrEqual => order != Ordering::Greater,
        Operator::Greater => order == Ordering::Greater,
        Operator::GreaterOrEqual => order != Ordering::Less,
    }
}

fn colors_match(operator: Operator, within: bool, have: Option<&[char]>, want: &Colors) -> bool {
    let Some(have) = have else {
        return operator == Operator::NotEqual;
    };
    let want = match want {
        Colors::Set(want) => want,
        Colors::Multicolored => return (have.len() >= 2) != (operator == Operator::NotEqual),
    };
    let subset = have.iter().all(|c| want.contains(c));
    let superset = want.iter().all(|c| have.contains(c));
    let equal = subset && superset;
    match operator {
        // "Colourless" has no letters to hold, so it is asked for exactly.
        Operator::Has if want.is_empty() => equal,
        Operator::Has if within => subset,
        Operator::Has => superset,
        Operator::Equal => equal,
        Operator::NotEqual => !equal,
        Operator::Less => subset && !equal,
        Operator::LessOrEqual => subset,
        Operator::Greater => superset && !equal,
        Operator::GreaterOrEqual => superset,
    }
}

/// A row's colours as sorted letters, whether it writes them as letters or as names.
fn color_set(letters: &[(char, &str)], values: &Folded) -> Vec<char> {
    let mut set: Vec<char> = values
        .iter()
        .flat_map(|value| {
            let named = letters.iter().find(|(_, name)| *name == value);
            match named {
                Some((letter, _)) => vec![*letter],
                None => value
                    .chars()
                    .filter(|c| letters.iter().any(|(letter, _)| letter == c))
                    .collect(),
            }
        })
        .collect();
    set.sort_unstable();
    set.dedup();
    set
}

/// A value's texts: a list's own, or the one a text or a number is.
fn texts(value: &Value) -> Cow<'_, [String]> {
    match value {
        Value::Texts(texts) => Cow::Borrowed(texts),
        Value::Text(text) => Cow::Borrowed(std::slice::from_ref(text)),
        other => Cow::Owned(other.as_text().into_iter().collect()),
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        // A count or a cost is far below the size where a double loses whole numbers.
        Value::Integer(number) => Some(*number as f64),
        Value::Number(number) => Some(*number),
        Value::Text(text) => text.parse().ok().filter(|number: &f64| number.is_finite()),
        Value::Boolean(_) | Value::Texts(_) | Value::Map(_) => None,
    }
}
