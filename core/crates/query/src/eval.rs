//! The evaluator: whether a row of plain data matches an expression.

use std::cmp::Ordering;

use riffle_core_api::{Row, Value};
use riffle_core_names::fold;

use crate::fields::Kind;
use crate::parse::{Colors, Expr, Operand, Operator, Query, Term, decimal};

impl Query {
    /// Whether a row matches. A term about a column the row lacks does not match, unless
    /// it says "is not".
    pub fn matches(&self, row: &Row) -> bool {
        matches(&self.expr, row)
    }
}

fn matches(expr: &Expr, row: &Row) -> bool {
    match expr {
        Expr::All => true,
        Expr::And(parts) => parts.iter().all(|part| matches(part, row)),
        Expr::Or(parts) => parts.iter().any(|part| matches(part, row)),
        Expr::Not(inner) => !matches(inner, row),
        Expr::Term(term) => term_matches(term, row),
    }
}

fn term_matches(term: &Term, row: &Row) -> bool {
    let value = row.fields.get(term.field.column);
    let operator = term.operator;
    match (&term.field.kind, &term.operand) {
        (Kind::Text, Operand::Text(want)) => {
            let mut have = texts(value).into_iter().map(|text| fold(&text));
            match operator {
                Operator::Has => have.any(|text| text.contains(want)),
                Operator::NotEqual => have.all(|text| text != *want),
                _ => have.any(|text| text == *want),
            }
        }
        (Kind::Keyword, Operand::Text(want)) => {
            let found = texts(value).into_iter().any(|text| fold(&text) == *want);
            found != (operator == Operator::NotEqual)
        }
        (Kind::Number, Operand::Number(want)) => ordered(
            operator,
            number(value).and_then(|have| have.partial_cmp(want)),
        ),
        (Kind::Ordered(ranks), Operand::Rank(want)) => {
            let have = texts(value).into_iter().find_map(|text| {
                let text = fold(&text);
                ranks
                    .iter()
                    .position(|spellings| spellings.contains(&text.as_str()))
            });
            ordered(operator, have.map(|have| have.cmp(want)))
        }
        (Kind::Colors { letters, within }, Operand::Colors(want)) => {
            let have = value.map(|_| color_set(letters, &texts(value)));
            colors_match(operator, *within, have.as_deref(), want)
        }
        (Kind::Legality(statuses), Operand::Legality { format, market }) => {
            let Some(Value::Map(legalities)) = value else {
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
            let have = match value {
                Some(Value::Map(prices)) => prices.get(*currency).and_then(|price| decimal(price)),
                _ => None,
            };
            ordered(operator, have.map(|have| have.cmp(want)))
        }
        (Kind::Date, Operand::Date { from, to }) => {
            let Some(have) = texts(value).into_iter().next() else {
                return operator == Operator::NotEqual;
            };
            let inside = have >= *from && have <= *to;
            match operator {
                Operator::Has | Operator::Equal => inside,
                Operator::NotEqual => !inside,
                Operator::Less => have < *from,
                Operator::LessOrEqual => have <= *to,
                Operator::Greater => have > *to,
                Operator::GreaterOrEqual => have >= *from,
            }
        }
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
fn color_set(letters: &[(char, &str)], values: &[String]) -> Vec<char> {
    let mut set: Vec<char> = values
        .iter()
        .flat_map(|value| {
            let value = fold(value);
            match letters.iter().find(|(_, name)| *name == value) {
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

fn texts(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Text(text)) => vec![text.clone()],
        Some(Value::Texts(texts)) => texts.clone(),
        Some(Value::Integer(number)) => vec![number.to_string()],
        Some(Value::Number(number)) => vec![number.to_string()],
        Some(Value::Boolean(_) | Value::Map(_)) | None => Vec::new(),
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
