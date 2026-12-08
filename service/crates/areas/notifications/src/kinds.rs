//! Every kind of notice the service sends, and the sentence that tells it.
//!
//! A notice's summary is the one part of it that leaves the service as prose: in the body of
//! an email, and in a push, which the push service carries encrypted end to end (RFC 8291).
//! It names only what the recipient can already see on Riffle, never anything from their
//! encrypted data, so each kind's words are written here, in one place, and fill their gaps
//! only from the payload's fields in [`PUBLIC`].

use serde_json::Value;

/// A kind of notice: the name a client finds its own words by, and the sentence the service
/// tells it in, whose `{field}` gaps are filled from the notice's payload.
#[derive(Debug, PartialEq, Eq)]
pub struct Kind {
    pub name: &'static str,
    words: &'static str,
}

/// The fields of a payload a summary may name: a list's name, a table's kind and number, a
/// decision or a trade's state, a price met in the market data, and a handle and the source
/// whose public results name it.
pub const PUBLIC: &[&str] = &[
    "name", "kind", "table_no", "decision", "state", "price", "currency", "vendor", "handle",
    "source",
];

const fn kind(name: &'static str, words: &'static str) -> Kind {
    Kind { name, words }
}

pub const FOLLOWED: Kind = kind("social.followed", "Someone followed you on Riffle.");
pub const LIST_SUGGESTED: Kind = kind(
    "lists.suggested",
    "Someone suggested changes to your list {name}.",
);
pub const COLLABORATOR_ADDED: Kind = kind(
    "lists.collaborator_added",
    "You were asked to edit the list {name}.",
);
pub const TRADE_OFFERED: Kind = kind("trading.offered", "Someone offered you a trade.");
pub const TRADE_ANSWERED: Kind = kind("trading.answered", "A trade was {state}.");
pub const TABLE_INVITED: Kind = kind("play.invited", "You were invited to a {kind} table.");
pub const JUDGE_CALLED: Kind = kind(
    "events.judge_called",
    "A judge was called to table {table_no}.",
);
pub const PRICE_MET: Kind = kind(
    "market.alert_met",
    "A price you are waiting for was met: {price} {currency} at {vendor}.",
);
pub const MODERATED: Kind = kind(
    "moderation.decision",
    "Something you wrote on Riffle was reviewed and {decision}.",
);
pub const COPYRIGHT_NOTICE: Kind = kind(
    "moderation.copyright_notice",
    "A copyright notice was sent about something you wrote on Riffle, which is hidden until it is settled.",
);
pub const COPYRIGHT_COURT: Kind = kind(
    "moderation.copyright_court",
    "The claimant told Riffle they went to court about something you wrote, which stays hidden until it is settled.",
);
pub const HANDLE_TAKEN: Kind = kind(
    riffle_service_accounts::HANDLE_TAKEN,
    "Someone else verified a claim to the handle {handle} at {source}, so its results no longer link to your profile.",
);

/// Every kind, so a test can build each summary.
pub const ALL: &[&Kind] = &[
    &FOLLOWED,
    &LIST_SUGGESTED,
    &COLLABORATOR_ADDED,
    &TRADE_OFFERED,
    &TRADE_ANSWERED,
    &TABLE_INVITED,
    &JUDGE_CALLED,
    &PRICE_MET,
    &MODERATED,
    &COPYRIGHT_NOTICE,
    &COPYRIGHT_COURT,
    &HANDLE_TAKEN,
];

impl Kind {
    /// The kind with a name, if there is one.
    pub fn named(name: &str) -> Option<&'static Kind> {
        ALL.iter().copied().find(|kind| kind.name == name)
    }

    /// The sentence this kind tells, with each gap filled from the payload's public field of
    /// its name. A gap that names any other field, or a field the payload lacks, is left
    /// empty, so nothing but a public field ever reaches the sentence.
    pub fn summary(&self, payload: &Value) -> String {
        let mut told = String::with_capacity(self.words.len());
        let mut rest = self.words;
        while let Some(open) = rest.find('{') {
            told.push_str(&rest[..open]);
            let gap = &rest[open + 1..];
            let close = gap.find('}').unwrap_or(gap.len());
            let field = &gap[..close];
            if PUBLIC.contains(&field) {
                match &payload[field] {
                    Value::String(text) => told.push_str(text),
                    Value::Null => {}
                    other => told.push_str(&other.to_string()),
                }
            }
            rest = gap.get(close + 1..).unwrap_or("");
        }
        told.push_str(rest);
        told
    }

    /// The names of the fields this kind's sentence fills its gaps from.
    #[cfg(test)]
    fn gaps(&self) -> Vec<&'static str> {
        self.words
            .split('{')
            .skip(1)
            .filter_map(|part| part.split_once('}').map(|(field, _)| field))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Map, json};

    #[test]
    fn every_summary_draws_only_on_public_fields() {
        let mut payload = Map::new();
        for field in PUBLIC {
            payload.insert((*field).to_owned(), json!(format!("public-{field}")));
        }
        // What a payload may carry that is not the recipient's to see in a sentence: what
        // someone wrote, an address, a phone, a claimant's details, or a sealed row.
        for field in [
            "text",
            "note",
            "email",
            "address",
            "phone",
            "claimant_name",
            "claimant_email",
            "work",
            "ciphertext",
            "follower_id",
        ] {
            payload.insert(field.to_owned(), json!(format!("private-{field}")));
        }
        let payload = Value::Object(payload);
        for kind in ALL {
            for gap in kind.gaps() {
                assert!(
                    PUBLIC.contains(&gap),
                    "{} fills a gap from {gap}",
                    kind.name
                );
            }
            let summary = kind.summary(&payload);
            assert!(
                !summary.contains("private-") && !summary.contains(['{', '}']),
                "{}: {summary}",
                kind.name
            );
            for gap in kind.gaps() {
                assert!(summary.contains(&format!("public-{gap}")), "{summary}");
            }
        }
    }

    #[test]
    fn a_summary_fills_numbers_and_leaves_a_missing_field_empty() {
        let summary = PRICE_MET.summary(&json!({ "price": 2.5, "vendor": "tcgplayer" }));
        assert_eq!(
            summary,
            "A price you are waiting for was met: 2.5  at tcgplayer."
        );
    }

    #[test]
    fn every_kind_has_a_name_of_its_own() {
        for kind in ALL {
            assert_eq!(Kind::named(kind.name), Some(*kind));
        }
        assert_eq!(Kind::named("social.unknown"), None);
    }
}
