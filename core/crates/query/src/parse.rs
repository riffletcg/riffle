//! The parser: search text to an expression tree, or the errors that stopped it.

use riffle_core_api::{Code, QueryError, Span, Value, saturate};
use riffle_core_names::fold;

use crate::fields::{self, Field, Kind};

/// How deep groups and negations may nest.
pub const MAX_DEPTH: u32 = 32;

/// The comparison a term makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    /// `:`, whose meaning the field's kind decides.
    Has,
    /// `=`.
    Equal,
    /// `!=`.
    NotEqual,
    /// `<`.
    Less,
    /// `<=`.
    LessOrEqual,
    /// `>`.
    Greater,
    /// `>=`.
    GreaterOrEqual,
}

impl Operator {
    const SPELLINGS: &[(&str, Operator)] = &[
        ("!=", Operator::NotEqual),
        ("<=", Operator::LessOrEqual),
        (">=", Operator::GreaterOrEqual),
        (":", Operator::Has),
        ("=", Operator::Equal),
        ("<", Operator::Less),
        (">", Operator::Greater),
    ];

    /// The operator as it is written.
    pub fn as_str(self) -> &'static str {
        Self::SPELLINGS
            .iter()
            .find(|(_, operator)| *operator == self)
            .map_or("", |(text, _)| text)
    }
}

/// The colours a term asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Colors {
    /// These letters; none of them is "colourless".
    Set(Vec<char>),
    /// Two or more of any.
    Multicolored,
}

/// A term's value, already read as its field's kind.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    /// Folded text, for a text or keyword field.
    Text(String),
    /// A number, for a number field.
    Number(f64),
    /// A position in an ordered field's ranks.
    Rank(usize),
    /// The colours asked for, for a colours field.
    Colors(Colors),
    /// A format, and a market when the value says `format@market`, for a legality field.
    Legality {
        /// The format's code.
        format: String,
        /// The market, when the value names one.
        market: Option<String>,
    },
    /// A decimal scaled by a million.
    Price(i128),
    /// The first and last day the written date covers.
    Date {
        /// The first day, as `YYYY-MM-DD`.
        from: String,
        /// The last day, as `YYYY-MM-DD`.
        to: String,
    },
    /// A flag field's word.
    Flag,
}

/// One comparison of a field with a value.
#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    /// The field the term names.
    pub field: &'static Field,
    /// The comparison the term makes.
    pub operator: Operator,
    /// The value the field is compared with.
    pub operand: Operand,
    /// Where the term is in the search text.
    pub span: Span,
}

/// A search expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// The empty expression, which every row matches.
    All,
    /// Expressions that must all match.
    And(Vec<Expr>),
    /// Expressions of which any one must match.
    Or(Vec<Expr>),
    /// An expression that must not match.
    Not(Box<Expr>),
    /// One comparison of a field with a value.
    Term(Term),
}

/// A search expression read for one game.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    /// The code of the game the expression was read for.
    pub game: String,
    /// The expression.
    pub expr: Expr,
}

/// Read search text for a game.
///
/// Errors about fields and values are all reported; an error in the expression's structure
/// (an unclosed quote or group) is reported alone, because nothing after it can be trusted.
pub fn parse(game: &str, text: &str) -> Result<Query, Vec<QueryError>> {
    if !fields::knows(game) {
        let error = QueryError::new(Code::QueryUnknownGame, span(0, 0), &[("game", game.into())]);
        return Err(vec![error]);
    }
    let mut parser = Parser {
        game,
        chars: text.chars().collect(),
        at: 0,
        errors: Vec::new(),
    };
    let expr = parser.whole();
    match expr {
        Some(expr) if parser.errors.is_empty() => Ok(Query {
            game: game.to_owned(),
            expr,
        }),
        _ => Err(parser.errors),
    }
}

/// Read a decimal number exactly, scaled by a million; `None` if it is not one or is finer
/// than a millionth.
pub fn decimal(text: &str) -> Option<i128> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let all_digits = |part: &str| part.chars().all(|c| c.is_ascii_digit());
    let well_formed = !whole.is_empty()
        && whole.len() <= 18
        && fraction.len() <= 6
        && all_digits(whole)
        && all_digits(fraction)
        && (fraction.is_empty() == !digits.contains('.'));
    if !well_formed {
        return None;
    }
    let scaled: i128 = format!("{whole}{fraction:0<6}").parse().ok()?;
    Some(if negative { -scaled } else { scaled })
}

fn span(start: usize, end: usize) -> Span {
    Span {
        start: saturate(start),
        end: saturate(end),
    }
}

struct Parser<'a> {
    game: &'a str,
    chars: Vec<char>,
    at: usize,
    errors: Vec<QueryError>,
}

/// Every method that returns `None` has recorded the error that stopped the parse.
impl Parser<'_> {
    fn whole(&mut self) -> Option<Expr> {
        self.skip_space();
        if self.at == self.chars.len() {
            return Some(Expr::All);
        }
        let expr = self.either(0, "")?;
        if self.peek() == Some(')') {
            return self.stop(Code::QueryUnexpectedClose, self.at, self.at + 1, &[]);
        }
        Some(expr)
    }

    /// One or more `and` groups joined by `or`.
    fn either(&mut self, depth: u32, after: &str) -> Option<Expr> {
        let mut parts = vec![self.every(depth, after)?];
        while self.keyword("or") {
            parts.push(self.every(depth, "or")?);
        }
        Some(one_or(parts, Expr::Or))
    }

    /// One or more terms side by side, with or without `and` between them.
    fn every(&mut self, depth: u32, after: &str) -> Option<Expr> {
        let mut parts = Vec::new();
        let mut after = after.to_owned();
        let mut wants_term = true;
        loop {
            self.skip_space();
            let start = self.at;
            if self.keyword("and") {
                if wants_term {
                    return self.missing_term(&after, start);
                }
                (after, wants_term) = ("and".to_owned(), true);
            } else if self.at == self.chars.len()
                || self.peek() == Some(')')
                || self.at_keyword("or")
            {
                if wants_term {
                    return self.missing_term(&after, start);
                }
                return Some(one_or(parts, Expr::And));
            } else {
                parts.push(self.negation(depth)?);
                wants_term = false;
            }
        }
    }

    fn negation(&mut self, depth: u32) -> Option<Expr> {
        if self.peek() != Some('-') {
            return self.primary(depth);
        }
        let start = self.at;
        self.at += 1;
        if self.peek().is_none_or(char::is_whitespace) {
            return self.missing_term("-", start);
        }
        let depth = self.deeper(depth, start)?;
        Some(Expr::Not(Box::new(self.negation(depth)?)))
    }

    fn primary(&mut self, depth: u32) -> Option<Expr> {
        if self.peek() != Some('(') {
            return self.term();
        }
        let open = self.at;
        self.at += 1;
        let depth = self.deeper(depth, open)?;
        let inner = self.either(depth, "(")?;
        if self.peek() != Some(')') {
            return self.stop(Code::QueryUnclosedGroup, open, open + 1, &[]);
        }
        self.at += 1;
        Some(inner)
    }

    fn term(&mut self) -> Option<Expr> {
        let start = self.at;
        let name = fields::find(self.game, "name").expect("every game has the shared fields");
        if self.peek() == Some('!')
            && self
                .chars
                .get(self.at + 1)
                .is_some_and(|c| !c.is_whitespace())
        {
            self.at += 1;
            let value = self.value()?;
            return Some(self.build(name, Operator::Equal, &value, start));
        }
        let word_end = self.scan(|c| c.is_ascii_alphanumeric() || c == '_');
        let word: String = self.chars[start..word_end].iter().collect();
        let operator = Operator::SPELLINGS.iter().find(|(text, _)| {
            self.chars[word_end..].starts_with(&text.chars().collect::<Vec<_>>())
        });
        let Some((spelling, operator)) = operator.filter(|_| !word.is_empty()) else {
            let value = self.value()?;
            return Some(self.build(name, Operator::Has, &value, start));
        };
        self.at = word_end + spelling.chars().count();
        let value = self.value()?;
        let Some(field) = fields::find(self.game, &word) else {
            self.error(
                Code::QueryUnknownField,
                start,
                word_end,
                &[("field", word.into())],
            );
            return Some(Expr::All);
        };
        if value.is_empty() {
            let params = [("field", field.names[0].into())];
            self.error(Code::QueryMissingValue, start, self.at, &params);
            return Some(Expr::All);
        }
        Some(self.build(field, *operator, &value, start))
    }

    /// A quoted value, or a bare one that runs to the next space or parenthesis.
    fn value(&mut self) -> Option<String> {
        if self.peek() != Some('"') {
            let start = self.at;
            self.at = self.scan(|c| !c.is_whitespace() && c != '(' && c != ')');
            return Some(self.chars[start..self.at].iter().collect());
        }
        let open = self.at;
        self.at += 1;
        let close = self.scan(|c| c != '"');
        if close == self.chars.len() {
            return self.stop(Code::QueryUnclosedQuote, open, close, &[]);
        }
        let value = self.chars[open + 1..close].iter().collect();
        self.at = close + 1;
        Some(value)
    }

    /// Make a term, or record why the value does not fit the field and stand in `All` for it.
    fn build(
        &mut self,
        field: &'static Field,
        operator: Operator,
        value: &str,
        start: usize,
    ) -> Expr {
        let name = field.names[0];
        let allowed = match field.kind {
            Kind::Text | Kind::Keyword => {
                matches!(
                    operator,
                    Operator::Has | Operator::Equal | Operator::NotEqual
                )
            }
            Kind::Legality(_) | Kind::Flag(_) => {
                matches!(operator, Operator::Has | Operator::Equal)
            }
            _ => true,
        };
        if !allowed {
            let params = [
                ("field", name.into()),
                ("operator", operator.as_str().into()),
            ];
            self.error(Code::QueryOperatorNotAllowed, start, self.at, &params);
            return Expr::All;
        }
        match operand(&field.kind, value) {
            Ok(operand) => Expr::Term(Term {
                field,
                operator,
                operand,
                span: span(start, self.at),
            }),
            Err(code) => {
                let params = [("field", name.into()), ("value", value.into())];
                self.error(code, start, self.at, &params);
                Expr::All
            }
        }
    }

    fn deeper(&mut self, depth: u32, start: usize) -> Option<u32> {
        if depth == MAX_DEPTH {
            let params = [("maximum", MAX_DEPTH.into())];
            return self.stop(Code::QueryTooDeep, start, start + 1, &params);
        }
        Some(depth + 1)
    }

    fn missing_term<T>(&mut self, after: &str, at: usize) -> Option<T> {
        self.stop(Code::QueryMissingTerm, at, at, &[("after", after.into())])
    }

    /// Record an error that ends the parse; it replaces the errors before it.
    fn stop<T>(
        &mut self,
        code: Code,
        start: usize,
        end: usize,
        params: &[(&str, Value)],
    ) -> Option<T> {
        self.errors.clear();
        self.error(code, start, end, params);
        None
    }

    fn error(&mut self, code: Code, start: usize, end: usize, params: &[(&str, Value)]) {
        self.errors
            .push(QueryError::new(code, span(start, end), params));
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        self.at = self.scan(char::is_whitespace);
    }

    /// The first position from here whose character fails the test.
    fn scan(&self, test: impl Fn(char) -> bool) -> usize {
        let rest = &self.chars[self.at..];
        self.at + rest.iter().position(|c| !test(*c)).unwrap_or(rest.len())
    }

    /// Whether the next word is this keyword, standing alone.
    fn at_keyword(&self, word: &str) -> bool {
        let end = self.at + word.len();
        let same = self.chars.get(self.at..end).is_some_and(|chars| {
            chars
                .iter()
                .zip(word.chars())
                .all(|(have, want)| have.eq_ignore_ascii_case(&want))
        });
        same && self
            .chars
            .get(end)
            .is_none_or(|c| c.is_whitespace() || *c == '(' || *c == ')')
    }

    fn keyword(&mut self, word: &str) -> bool {
        self.skip_space();
        let found = self.at_keyword(word);
        if found {
            self.at += word.len();
        }
        found
    }
}

fn one_or(mut parts: Vec<Expr>, many: fn(Vec<Expr>) -> Expr) -> Expr {
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        many(parts)
    }
}

fn operand(kind: &Kind, value: &str) -> Result<Operand, Code> {
    let folded = fold(value);
    match kind {
        Kind::Text | Kind::Keyword => Ok(Operand::Text(folded)),
        Kind::Number => value
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .map(Operand::Number)
            .ok_or(Code::QueryNotANumber),
        Kind::Ordered(ranks) => ranks
            .iter()
            .position(|spellings| spellings.contains(&folded.as_str()))
            .map(Operand::Rank)
            .ok_or(Code::QueryUnknownValue),
        Kind::Colors { letters, .. } => colors(letters, &folded)
            .map(Operand::Colors)
            .ok_or(Code::QueryUnknownValue),
        Kind::Legality(_) => {
            let (format, market) = match folded.split_once('@') {
                Some((format, market)) => (format, Some(market.to_owned())),
                None => (folded.as_str(), None),
            };
            Ok(Operand::Legality {
                format: format.to_owned(),
                market,
            })
        }
        Kind::Price(_) => decimal(value)
            .map(Operand::Price)
            .ok_or(Code::QueryNotANumber),
        Kind::Date => date(value).ok_or(Code::QueryNotADate),
        Kind::Flag(word) => (folded == *word)
            .then_some(Operand::Flag)
            .ok_or(Code::QueryUnknownValue),
    }
}

fn colors(letters: &[(char, &str)], value: &str) -> Option<Colors> {
    match value {
        "c" | "colorless" | "colourless" => return Some(Colors::Set(Vec::new())),
        "m" | "multicolor" | "multicolour" | "multicolored" | "multicoloured" => {
            return Some(Colors::Multicolored);
        }
        _ => {}
    }
    if let Some((letter, _)) = letters.iter().find(|(_, name)| *name == value) {
        return Some(Colors::Set(vec![*letter]));
    }
    let known = |c: char| letters.iter().any(|(letter, _)| *letter == c);
    let mut set: Vec<char> = value.chars().collect();
    set.sort_unstable();
    set.dedup();
    (!set.is_empty() && set.iter().all(|c| known(*c))).then_some(Colors::Set(set))
}

/// A year, a year and month, or a full date, as the first and last day it covers.
fn date(value: &str) -> Option<Operand> {
    let parts: Vec<&str> = value.split('-').collect();
    let number = |part: &str, length: usize, range: std::ops::RangeInclusive<u32>| {
        let fits = part.len() == length && part.chars().all(|c| c.is_ascii_digit());
        fits.then(|| part.parse::<u32>().ok())
            .flatten()
            .filter(|n| range.contains(n))
    };
    let year = number(parts.first()?, 4, 0..=9999)?;
    let (from, to) = match parts[1..] {
        [] => ((1, 1), (12, 31)),
        [month] => {
            let month = number(month, 2, 1..=12)?;
            ((month, 1), (month, 31))
        }
        [month, day] => {
            let day = (number(month, 2, 1..=12)?, number(day, 2, 1..=31)?);
            (day, day)
        }
        _ => return None,
    };
    let write = |(month, day): (u32, u32)| format!("{year:04}-{month:02}-{day:02}");
    Some(Operand::Date {
        from: write(from),
        to: write(to),
    })
}
