//! How bytes cross as text, where randomness comes from, and how a problem is named.

use riffle_core_api::{Code, Problem, bytes_to_text, text_to_bytes};
use zeroize::Zeroizing;

use crate::envelope::Key;

/// A problem of this crate, which is about a thing and not a place in a document.
pub(crate) fn problem(code: Code, what: &str) -> Problem {
    Problem::new(code, "", &[("what", what.into())])
}

/// Fill a buffer from the system's source of randomness.
pub(crate) fn random(buffer: &mut [u8]) -> Result<(), Problem> {
    getrandom::fill(buffer).map_err(|_| Problem::new(Code::CryptoNoRandomness, "", &[]))
}

/// A new random key.
pub(crate) fn random_key() -> Result<Key, Problem> {
    let mut key = Zeroizing::new([0; 32]);
    random(key.as_mut())?;
    Ok(key)
}

/// A new random identifier.
pub fn new_id() -> Result<String, Problem> {
    let mut bytes = [0; 16];
    random(&mut bytes)?;
    Ok(uuid::Builder::from_random_bytes(bytes)
        .into_uuid()
        .to_string())
}

/// Bytes as the text they cross in.
pub fn encode(bytes: &[u8]) -> String {
    bytes_to_text(bytes)
}

/// Bytes from the text they cross in. `what` names them in the problem.
pub fn decode(text: &str, what: &str) -> Result<Zeroizing<Vec<u8>>, Problem> {
    text_to_bytes(text)
        .map(Zeroizing::new)
        .ok_or_else(|| problem(Code::CryptoMalformed, what))
}

/// A key from its text.
pub(crate) fn key(text: &str, what: &str) -> Result<Key, Problem> {
    let bytes = decode(text, what)?;
    let bytes: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| problem(Code::CryptoMalformed, what))?;
    Ok(Zeroizing::new(bytes))
}

/// Bytes from hexadecimal text, for the known-answer tests.
#[cfg(test)]
pub(crate) fn hex(text: &str) -> Vec<u8> {
    let digit = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).expect("hexadecimal");
    (0..text.len()).step_by(2).map(digit).collect()
}
