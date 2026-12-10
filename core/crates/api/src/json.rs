//! The JSON form of the types that cross, which is the form the contracts describe, and the
//! text form of bytes.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::de::{DeserializeOwned, Error, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Value;

/// Write a value as its contract JSON: compact, with every map's keys in order, so equal
/// values give equal bytes in every build.
pub fn to_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("plain data always has a JSON form")
}

/// Read a value from its contract JSON.
pub fn from_json<T: DeserializeOwned>(text: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str(text)
}

/// Bytes as the text they cross in: base64url without padding.
pub fn bytes_to_text(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Bytes from the text they cross in, or nothing when the text is not base64url.
pub fn text_to_bytes(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text).ok()
}

/// Serialize a map with its keys in order.
pub(crate) fn sorted<V: Serialize, S: Serializer>(
    map: &HashMap<String, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(map.iter().collect::<BTreeMap<_, _>>())
}

/// Read a value by the kind the format says it is. Trying each kind in turn, as an untagged
/// enumeration does, gives the same values but makes an error for every kind tried and
/// missed, and in the browser each error is a JavaScript object, which made reading a
/// release's rows take seconds.
impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ValueVisitor)
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter
            .write_str("a boolean, a number, a string, a list of strings, or an object of strings")
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Boolean(value))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<Value, E> {
        Ok(Value::Integer(value))
    }

    /// A whole number past the largest integer is a number, as an untagged enumeration reads it.
    fn visit_u64<E: Error>(self, value: u64) -> Result<Value, E> {
        Ok(i64::try_from(value).map_or(Value::Number(value as f64), Value::Integer))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<Value, E> {
        Ok(Value::Number(value))
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Value, E> {
        Ok(Value::Text(value.to_owned()))
    }

    fn visit_string<E: Error>(self, value: String) -> Result<Value, E> {
        Ok(Value::Text(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut texts = Vec::with_capacity(seq.size_hint().unwrap_or(0));
        while let Some(text) = seq.next_element()? {
            texts.push(text);
        }
        Ok(Value::Texts(texts))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut texts = HashMap::with_capacity(map.size_hint().unwrap_or(0));
        while let Some((key, text)) = map.next_entry()? {
            texts.insert(key, text);
        }
        Ok(Value::Map(texts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_as_the_kind_it_is() {
        let read = |json: &str| from_json::<Value>(json).unwrap();
        assert_eq!(read("true"), Value::Boolean(true));
        assert_eq!(read("-3"), Value::Integer(-3));
        assert_eq!(read("18446744073709551615"), Value::Number(u64::MAX as f64));
        assert_eq!(read("0.5"), Value::Number(0.5));
        assert_eq!(read(r#""Bolt""#), Value::Text("Bolt".to_owned()));
        assert_eq!(
            read(r#"["W","U"]"#),
            Value::Texts(vec!["W".to_owned(), "U".to_owned()])
        );
        let map = HashMap::from([("usd".to_owned(), "0.25".to_owned())]);
        assert_eq!(read(r#"{"usd":"0.25"}"#), Value::Map(map));
        for wrong in ["null", "[1]", r#"{"usd":1}"#] {
            assert!(from_json::<Value>(wrong).is_err(), "{wrong}");
        }
    }
}
