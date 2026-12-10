//! What the service can check of what it is sent: shape and size. What a wrapped key or a
//! ciphertext means is for the user's device, which alone can open it.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use riffle_service_kernel::request::bounded;
use riffle_service_kernel::{Problem, Result};

/// The longest a wrapped key may be, as text.
const MAX_SEALED: usize = 4096;

/// An address of email in the form accounts are compared by: trimmed and lower-cased.
pub fn email(address: &str) -> Result<String> {
    let address = address.trim().to_lowercase();
    let well_formed = address.len() <= 254
        && !address.chars().any(char::is_whitespace)
        && address.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        });
    if well_formed {
        Ok(address)
    } else {
        Err(Problem::invalid(
            "accounts.email_invalid",
            "This is not an email address.",
        ))
    }
}

/// Something sealed on a device: base64url text of a bounded length. The service cannot
/// tell what is inside, and does not try.
pub fn sealed(name: &str, value: &str) -> Result<()> {
    if value.is_empty() || value.len() > MAX_SEALED || URL_SAFE_NO_PAD.decode(value).is_err() {
        return Err(Problem::field_malformed(name));
    }
    Ok(())
}

/// The most characters a label has.
const MOST_LABEL: usize = 100;

/// A short label a person wrote, on one line: not empty, and not long.
pub fn label(name: &str, value: &str) -> Result<String> {
    let value = bounded(name, value, MOST_LABEL)?;
    if value.contains('\n') {
        return Err(Problem::field_malformed(name).with("length_most", MOST_LABEL));
    }
    Ok(value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_compared_trimmed_and_in_lower_case() {
        assert_eq!(
            email("  Player@Example.COM ").unwrap(),
            "player@example.com"
        );
        for wrong in [
            "",
            "player",
            "@example.com",
            "player@example",
            "a b@example.com",
        ] {
            assert_eq!(
                email(wrong).unwrap_err().code,
                "accounts.email_invalid",
                "{wrong:?}"
            );
        }
    }

    #[test]
    fn a_label_is_one_trimmed_line_of_up_to_a_hundred_characters() {
        assert_eq!(label("name", "  Phone  ").unwrap(), "Phone");
        for wrong in [
            "",
            "  ",
            "two\nlines",
            "tab\there",
            &"a".repeat(MOST_LABEL + 1),
        ] {
            let refused = label("name", wrong).unwrap_err();
            assert_eq!(refused.code, "request.field_malformed", "{wrong:?}");
        }
    }

    #[test]
    fn a_sealed_value_is_bounded_base64url_text() {
        assert!(sealed("wrapped", "AAECAw").is_ok());
        assert!(sealed("wrapped", "not base64!").is_err());
        assert!(sealed("wrapped", &"A".repeat(MAX_SEALED + 4)).is_err());
    }
}
