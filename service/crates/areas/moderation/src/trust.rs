//! Trust levels and the automatic check.
//!
//! A new account starts at the lowest level. It rises with the account's age while its
//! history is clean, and each recent text of its own that was removed takes a level away.
//! The lowest level cannot post links, and its first texts go through the classifier
//! before anyone sees them. Every account's text passes the word check. Every number here
//! is a setting, to be set against what the queue shows.

use async_trait::async_trait;
use riffle_core_api::saturate;
use riffle_service_kernel::TrustLevel;
use time::Duration;

/// Where rights holders write, which a counter-notice sent on to a claimant names for word
/// of a court action, until the binary says otherwise.
pub const LEGAL_EMAIL: &str = "legal@riffle.gg";

/// What the area's rules are set to.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The age an account must reach for each level above the lowest, in order.
    pub level_ages: Vec<Duration>,
    /// How long a removed text counts against its author.
    pub removed_counts_for: Duration,
    /// The level from which an account may post links.
    pub links_from: TrustLevel,
    /// How many of a lowest-level account's first texts go through the classifier.
    pub checked_first_texts: i64,
    /// The classifier's score from which a text is held for a person to look at.
    pub hold_from_score: f32,
    /// How much a report counts, by the reporter's level; the last weight serves every
    /// level above.
    pub report_weights: Vec<i32>,
    /// The weight of open reports at which a text is hidden before anyone has looked.
    pub hide_at_weight: i64,
    /// Words that hold any account's text, compared in lower case, whole words only.
    pub held_words: Vec<String>,
    /// How many upheld copyright notices, their text not shown again, end an account's
    /// posting of text others can read: the repeat-infringer rule 17 U.S.C. 512(i) asks for.
    pub upheld_notices_end_posting: i64,
    /// Where rights holders write.
    pub legal_email: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            level_ages: vec![Duration::days(1), Duration::days(14), Duration::days(60)],
            removed_counts_for: Duration::days(180),
            links_from: TrustLevel(1),
            checked_first_texts: 3,
            hold_from_score: 0.8,
            report_weights: vec![1, 2, 3, 4],
            hide_at_weight: 5,
            held_words: Vec::new(),
            upheld_notices_end_posting: 3,
            legal_email: LEGAL_EMAIL.to_owned(),
        }
    }
}

impl Settings {
    /// The level an account of an age has earned, less one for each of its texts removed
    /// recently.
    pub fn level_for(&self, age: Duration, removed_recently: i64) -> TrustLevel {
        let earned = self
            .level_ages
            .iter()
            .take_while(|needed| age >= **needed)
            .count();
        TrustLevel(saturate(
            saturate::<usize, i64>(earned)
                .saturating_sub(removed_recently)
                .max(0),
        ))
    }

    /// How much a report from an account at a level counts.
    pub fn report_weight(&self, level: TrustLevel) -> i32 {
        let index =
            saturate::<i16, usize>(level.0).min(self.report_weights.len().saturating_sub(1));
        self.report_weights.get(index).copied().unwrap_or(1)
    }

    /// Whether a text has a word that holds it.
    pub fn has_held_word(&self, text: &str) -> bool {
        let lowered = text.to_lowercase();
        let mut words = lowered.split(|letter: char| !letter.is_alphanumeric());
        words.any(|word| self.held_words.iter().any(|held| held == word))
    }
}

/// Whether a text carries a link.
pub fn has_link(text: &str) -> bool {
    let lowered = text.to_lowercase();
    ["http://", "https://", "www."]
        .iter()
        .any(|mark| lowered.contains(mark))
}

/// Scores a text from 0, harmless, to 1. It runs on the service's own machine: a user's
/// words go to no other company.
#[async_trait]
pub trait Classifier: Send + Sync {
    async fn score(&self, text: &str) -> f32;
}

/// The classifier until a model is chosen: it finds nothing, so only the word check, the
/// link rule, and reports act.
pub struct NoClassifier;

#[async_trait]
impl Classifier for NoClassifier {
    async fn score(&self, _text: &str) -> f32 {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_rises_with_age_and_falls_with_each_text_removed() {
        let settings = Settings::default();
        assert_eq!(settings.level_for(Duration::hours(1), 0), TrustLevel(0));
        assert_eq!(settings.level_for(Duration::days(2), 0), TrustLevel(1));
        assert_eq!(settings.level_for(Duration::days(90), 0), TrustLevel(3));
        assert_eq!(settings.level_for(Duration::days(90), 1), TrustLevel(2));
        assert_eq!(settings.level_for(Duration::days(2), 5), TrustLevel(0));
    }

    #[test]
    fn a_report_weighs_more_from_a_higher_level() {
        let settings = Settings::default();
        assert_eq!(settings.report_weight(TrustLevel(0)), 1);
        assert_eq!(settings.report_weight(TrustLevel(2)), 3);
        assert_eq!(settings.report_weight(TrustLevel(9)), 4);
    }

    #[test]
    fn links_and_held_words_are_found_whole() {
        assert!(has_link("see HTTPS://example.com"));
        assert!(has_link("www.example.com"));
        assert!(!has_link("no link, just http as a word"));
        let settings = Settings {
            held_words: vec!["scam".to_owned()],
            ..Settings::default()
        };
        assert!(settings.has_held_word("A SCAM, plainly."));
        assert!(!settings.has_held_word("Scampi for dinner."));
    }
}
