//! Whatever is pasted, the list parser answers, and what it read can be resolved and
//! checked without a release to match against.

use proptest::prelude::*;
use riffle_core_lists::{check, parse, resolve};
use riffle_core_query::fields::GAMES;

/// Text made of the pieces lists are made of, so that odd lines turn up far more often than
/// they would among random characters.
fn list_text() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        Just("\n".to_owned()),
        Just("\r\n".to_owned()),
        Just("  ".to_owned()),
        Just("SB: ".to_owned()),
        Just("Sideboard\n".to_owned()),
        Just("Hero: ".to_owned()),
        Just("+ HQ +\n".to_owned()),
        Just("• ".to_owned()),
        Just("- ".to_owned()),
        "[0-9]{1,12}x? ",
        "\\((red|M3C|175|80 points|)\\)",
        "\\[(CMR|80pts|Ramp,Maybeboard\\{x\\}|)\\]",
        "(\\*F\\*|\\*CMDR\\*|#tag| # !Commander|\\^Have,#fff\\^|:|,|=|//)",
        "[A-Za-z' ]{0,12}",
        any::<char>().prop_map(String::from),
    ];
    prop::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
}

proptest! {
    #[test]
    fn any_text_is_read_resolved_and_checked(
        game in prop::sample::select(GAMES),
        text in list_text(),
    ) {
        let list = parse(game, &text);
        let lines = u32::try_from(text.lines().count()).unwrap();
        for entry in &list.entries {
            prop_assert!(entry.count > 0 && !entry.name.is_empty());
            prop_assert!((1..=lines).contains(&entry.line));
        }
        // With no names to match, every entry stays unresolved and has a problem saying so.
        let resolved = resolve(&list, &[], &[], None);
        prop_assert_eq!(resolved.entries.len(), list.entries.len());
        prop_assert!(resolved.problems.len() >= list.problems.len() + list.entries.len());
        // A document that is not a format is not checked.
        let checked = check(&resolved, &text, &[], "paper", None);
        prop_assert_eq!(checked.verdict, riffle_core_api::Verdict::NotChecked);
    }
}
