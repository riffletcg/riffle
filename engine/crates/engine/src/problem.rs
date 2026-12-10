//! What went wrong, as a stable code and the values its message takes, so that a page or an
//! app words it in its own language and never shows the engine's prose.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    /// A stable code, such as `engine.action_invalid`.
    pub code: &'static str,
    pub params: BTreeMap<&'static str, Value>,
}

impl Problem {
    pub fn new(code: &'static str, params: &[(&'static str, Value)]) -> Self {
        Self {
            code,
            params: params.iter().cloned().collect(),
        }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.code)?;
        for (name, value) in &self.params {
            write!(formatter, " {name}={value}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Problem {}
