//! A sealed row opens with its key in its place, and nowhere else.

use std::sync::LazyLock;

use proptest::prelude::*;
use riffle_core_api::SpaceKey;
use riffle_core_crypto::{decrypt_row, encrypt_row, new_account, new_space_key};

static KEY: LazyLock<SpaceKey> = LazyLock::new(|| {
    let master = new_account("user").master_key.expect("a master key");
    new_space_key("space", &master).key.expect("a space key")
});

fn opened(space: &str, row: &str, version: u32, sealed: &str) -> Result<String, String> {
    let opened = decrypt_row(
        std::slice::from_ref(&*KEY),
        &KEY.key_id,
        space,
        row,
        version,
        sealed,
    );
    match (opened.opened, opened.problems.first()) {
        (Some(text), None) => Ok(text),
        (_, problem) => Err(problem
            .map(|problem| problem.code.clone())
            .unwrap_or_default()),
    }
}

proptest! {
    #[test]
    fn a_row_opens_in_its_place_and_not_in_another(
        plaintext in "\\PC*",
        row in "[a-z0-9-]{1,12}",
        other in "[a-z0-9-]{1,12}",
        version in 0_u32..u32::MAX,
    ) {
        let sealed = encrypt_row(&KEY, "space", &row, version, &plaintext).sealed.unwrap();
        prop_assert_eq!(opened("space", &row, version, &sealed), Ok(plaintext));
        let cannot = Err("crypto.cannot_open".to_owned());
        prop_assert_eq!(opened("space", &row, version + 1, &sealed), cannot.clone());
        prop_assert_eq!(opened("another space", &row, version, &sealed), cannot.clone());
        if other != row {
            prop_assert_eq!(opened("space", &other, version, &sealed), cannot);
        }
    }

    #[test]
    fn any_text_as_a_ciphertext_is_refused_and_never_opened(text in "\\PC*") {
        prop_assert!(opened("space", "row", 1, &text).is_err());
    }
}
