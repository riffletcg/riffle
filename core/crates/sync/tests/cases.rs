//! The ten cases, against the stand-in for the service.

use riffle_core_sync::cases;
use riffle_core_sync::standin::Memory;

macro_rules! against_the_stand_in {
    ( $( $case:ident ),* $(,)? ) => { $(
        #[test]
        fn $case() {
            cases::$case(&mut Memory::default());
        }
    )* };
}

against_the_stand_in! {
    a_new_device_for_an_existing_account,
    two_devices_scanning_the_same_card_offline,
    the_same_field_changed_on_both,
    a_split_on_one_device_and_a_merge_of_the_same_lot_on_the_other,
    a_deletion_seen_by_one_device_while_the_other_edits_the_row,
    a_device_offline_past_the_tombstone_window,
    an_old_client_meeting_a_new_service,
    a_refused_ledger_entry,
    the_account_erased_while_a_device_is_offline,
    a_space_key_rotated,
}

#[test]
fn the_list_of_cases_names_every_case() {
    let all = cases::all::<Memory>();
    assert_eq!(all.len(), 10);
    for (name, case) in all {
        println!("{name}");
        case(&mut Memory::default());
    }
}
