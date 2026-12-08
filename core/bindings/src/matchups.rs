//! The second object that crosses: an archetype's matchups resampled once, which a host
//! weighs against many fields, so the matches are drawn once and each answer is small.

use riffle_core_api::{ExpectedWinRate, FieldShare, Matchup};
use riffle_core_math as math;

/// An archetype's decided matches against each opponent, resampled once, so that the win
/// rate it can expect is weighed against any number of fields.
///
/// A host builds it with the constructor from what `expected_win_rate` takes but the field,
/// and asks `expected_win_rate` of it for each field: the answer is what the function gives
/// for the same matches and field, byte for byte. Resampling is the slow part, so a page whose
/// reader moves the field's weights keeps one for each archetype and asks it again. It holds
/// no storage and changes no state, and is freed when Python, Swift, or Kotlin drops it, and
/// in the browser when the page calls its `free()`.
#[cfg_attr(feature = "uniffi", derive(uniffi::Object))]
#[cfg_attr(feature = "wasm", wasm_bindgen::prelude::wasm_bindgen)]
#[cfg_attr(feature = "python", pyo3::pyclass(frozen, module = "riffle_core"))]
pub struct ResampledMatchups(math::ResampledMatchups);

#[cfg_attr(feature = "uniffi", uniffi::export)]
impl ResampledMatchups {
    /// Resample an archetype's decided matches against each opponent.
    #[cfg_attr(feature = "uniffi", uniffi::constructor)]
    pub fn new(archetype: String, matchups: Vec<Matchup>) -> Self {
        Self(math::ResampledMatchups::new(&archetype, &matchups))
    }

    /// The match win rate the archetype can expect against a field, with a 95 % percentile
    /// bootstrap interval: what `expected_win_rate` gives for the same matches and field.
    pub fn expected_win_rate(&self, field: Vec<FieldShare>) -> ExpectedWinRate {
        self.0.expected_win_rate(&field)
    }
}
