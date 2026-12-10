//! What a run gives back: a table of estimates, and the facts the run record is made of.

use riffle_core_api::Exact;
use serde::Serialize;

use crate::statistics::{Estimate, METHOD_VERSION, UNIT, wilson};

/// One estimate: what was counted, the estimate with its interval, and the exact value
/// where the core gives one.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    /// What kind of statistic this is, such as `opening_hand` or `outcome_by_turn`.
    pub statistic: &'static str,
    /// The group of cards or the outcome it is about.
    pub subject: String,
    /// The turn, or the look at an opening hand, counted from 1; or the seat of a pod,
    /// by its number, which counts from 0.
    pub turn: Option<u32>,
    /// The number of cards the statistic asks for.
    pub count: Option<u32>,
    /// The games counted as successes, for a proportion.
    pub successes: Option<u64>,
    pub value: Option<f64>,
    pub n: u64,
    pub unit: &'static str,
    pub interval_low: Option<f64>,
    pub interval_high: Option<f64>,
    pub method: &'static str,
    pub method_version: &'static str,
    pub exact_numerator: Option<String>,
    pub exact_denominator: Option<String>,
    pub exact_value: Option<f64>,
    /// Whether the exact value is inside the interval; none where there is no exact value.
    pub within: Option<bool>,
}

/// The names of a row's columns, in the order a table holds them.
pub const COLUMNS: [&str; 16] = [
    "statistic",
    "subject",
    "turn",
    "count",
    "successes",
    "value",
    "n",
    "unit",
    "interval_low",
    "interval_high",
    "method",
    "method_version",
    "exact_numerator",
    "exact_denominator",
    "exact_value",
    "within",
];

impl Row {
    pub fn new(statistic: &'static str, subject: &str, estimate: Estimate) -> Self {
        Self {
            statistic,
            subject: subject.to_owned(),
            turn: None,
            count: None,
            successes: None,
            value: estimate.value,
            n: estimate.n,
            unit: UNIT,
            interval_low: estimate.interval_low,
            interval_high: estimate.interval_high,
            method: estimate.method,
            method_version: METHOD_VERSION,
            exact_numerator: None,
            exact_denominator: None,
            exact_value: None,
            within: None,
        }
    }

    /// A proportion: the games counted as successes among all, with its interval.
    pub fn share(statistic: &'static str, subject: &str, successes: u64, games: u64) -> Self {
        Self::new(statistic, subject, wilson(successes, games)).from(successes)
    }

    pub fn at(self, turn: u32) -> Self {
        Self {
            turn: Some(turn),
            ..self
        }
    }

    pub fn of(self, count: u32) -> Self {
        Self {
            count: Some(count),
            ..self
        }
    }

    pub fn from(self, successes: u64) -> Self {
        Self {
            successes: Some(successes),
            ..self
        }
    }

    /// Set the exact value beside the estimate, when the core gave one.
    pub fn against(self, exact: Option<&Exact>) -> Self {
        Self {
            exact_numerator: exact.map(|exact| exact.numerator.clone()),
            exact_denominator: exact.map(|exact| exact.denominator.clone()),
            exact_value: exact.map(|exact| exact.value),
            ..self
        }
    }

    /// A sentence that says what the row estimates.
    pub fn sentence(&self) -> String {
        let part = |label: &str, number: Option<u32>| {
            number
                .map(|number| format!(" {label} {number}"))
                .unwrap_or_default()
        };
        let shown = |number: Option<f64>| {
            number.map_or("unknown".to_owned(), |number| format!("{number:.5}"))
        };
        format!(
            "{} of {}{}{}: {} in [{}, {}] from {} {}",
            self.statistic,
            self.subject,
            part("at", self.turn),
            part("for", self.count),
            shown(self.value),
            shown(self.interval_low),
            shown(self.interval_high),
            self.n,
            self.unit,
        )
    }
}
