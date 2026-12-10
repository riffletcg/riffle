//! The JSON Schemas of the engine's contracts, written from the types they describe so the
//! two cannot drift. Each contract's schema is built where its types are: the behaviour
//! language's by [`crate::language::schema`], the observation contract's by
//! [`crate::environment::encoding::schema`], and the experiment definition's by the runner.

use schemars::JsonSchema;
use serde_json::{Value, json};

/// The schema of `T` as a contract publishes it: under its `$id`, with its title.
pub fn contract<T: JsonSchema>(id: &str, title: &str) -> Value {
    let mut schema = schemars::schema_for!(T).to_value();
    schema["$id"] = json!(id);
    schema["title"] = json!(title);
    schema
}
