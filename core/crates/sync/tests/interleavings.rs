//! Whatever two devices do, in whatever order they reach the service, they end up showing
//! the same rows, and every copy that was acquired is counted.

use proptest::prelude::*;
use riffle_core_sync::cases::{Client, assert_converged, new_space};
use riffle_core_sync::standin::Memory;
use serde_json::json;

const HOLDINGS: &str = "holdings";
const LEDGER: &str = "ledger_transactions";

/// One thing a device does. A pick chooses among the rows the device shows at that moment.
#[derive(Clone, Debug)]
enum Step {
    Acquire {
        quantity: i64,
    },
    AddTo {
        pick: usize,
        quantity: i64,
    },
    Dispose {
        pick: usize,
    },
    Edit {
        pick: usize,
        field: &'static str,
        value: &'static str,
    },
    Split {
        pick: usize,
    },
    Merge {
        pick: usize,
        other: usize,
    },
    Folder {
        name: &'static str,
    },
    Rename {
        pick: usize,
        name: &'static str,
    },
    Remove {
        pick: usize,
    },
    Save {
        list: &'static str,
    },
    Receive,
    Sync,
}

fn step() -> impl Strategy<Value = Step> {
    let pick = 0_usize..8;
    let value = prop_oneof![Just("nm"), Just("lp"), Just("mp")];
    let name = prop_oneof![Just("Trades"), Just("Bulk"), Just("Cube")];
    prop_oneof![
        3 => (1_i64..4).prop_map(|quantity| Step::Acquire { quantity }),
        2 => (pick.clone(), 1_i64..3).prop_map(|(pick, quantity)| Step::AddTo { pick, quantity }),
        2 => pick.clone().prop_map(|pick| Step::Dispose { pick }),
        3 => (pick.clone(), prop_oneof![Just("condition"), Just("note")], value)
            .prop_map(|(pick, field, value)| Step::Edit { pick, field, value }),
        2 => pick.clone().prop_map(|pick| Step::Split { pick }),
        2 => (pick.clone(), pick.clone()).prop_map(|(pick, other)| Step::Merge { pick, other }),
        1 => name.clone().prop_map(|name| Step::Folder { name }),
        1 => (pick.clone(), name).prop_map(|(pick, name)| Step::Rename { pick, name }),
        1 => pick.prop_map(|pick| Step::Remove { pick }),
        1 => prop_oneof![Just("deck"), Just("cube")].prop_map(|list| Step::Save { list }),
        2 => Just(Step::Receive),
        4 => Just(Step::Sync),
    ]
}

/// Copies that entered and left the collection in transactions the devices accepted.
#[derive(Default)]
struct Tally {
    acquired: i64,
    disposed: i64,
    lots: u32,
}

impl Tally {
    fn new_lot(&mut self) -> String {
        self.lots += 1;
        format!("lot-{}", self.lots)
    }
}

fn chosen(client: &mut Client, entity: &str, pick: usize) -> Option<(String, i64)> {
    let rows = client.rows(entity);
    let row = rows.get(pick % rows.len().max(1))?;
    Some((row.id.clone(), row.quantity.unwrap_or(0)))
}

fn take(client: &mut Client, service: &mut Memory, tally: &mut Tally, step: &Step) {
    let lot = |id: &str| json!({"id": id, "product_id": "sol-ring-m3c-283", "condition": "nm"});
    let entry = |lot: &str, quantity: i64| json!({"holding_id": lot, "qty": quantity});
    match step {
        Step::Acquire { quantity } => {
            let new = tally.new_lot();
            let fields = json!({"date": "2026-12-01", "entries": [entry(&new, *quantity)], "holdings": [lot(&new)]});
            client.apply(LEDGER, None, "acquire", fields);
            tally.acquired += quantity;
        }
        Step::AddTo { pick, quantity } => {
            if let Some((held, _)) = chosen(client, HOLDINGS, *pick) {
                let applied = client.try_apply(
                    LEDGER,
                    None,
                    "acquire",
                    json!({"date": "2026-12-01", "entries": [entry(&held, *quantity)]}),
                );
                if applied.problems.is_empty() {
                    tally.acquired += quantity;
                }
            }
        }
        Step::Dispose { pick } => {
            if let Some((held, _)) = chosen(client, HOLDINGS, *pick) {
                let applied = client.try_apply(
                    LEDGER,
                    None,
                    "dispose",
                    json!({"date": "2026-12-01", "entries": [entry(&held, -1)]}),
                );
                if applied.problems.is_empty() {
                    tally.disposed += 1;
                }
            }
        }
        Step::Edit { pick, field, value } => {
            if let Some((held, _)) = chosen(client, HOLDINGS, *pick) {
                client.apply(
                    HOLDINGS,
                    Some(&held),
                    "set_fields",
                    json!({ *field: value }),
                );
            }
        }
        Step::Split { pick } => {
            if let Some((held, quantity)) =
                chosen(client, HOLDINGS, *pick).filter(|(_, quantity)| *quantity >= 2)
            {
                let (one, rest) = (tally.new_lot(), tally.new_lot());
                let fields = json!({
                    "date": "2026-12-01",
                    "entries": [entry(&held, -quantity), entry(&one, 1), entry(&rest, quantity - 1)],
                    "holdings": [lot(&one), lot(&rest)],
                });
                client.try_apply(LEDGER, None, "split", fields);
            }
        }
        Step::Merge { pick, other } => {
            let pair = (
                chosen(client, HOLDINGS, *pick),
                chosen(client, HOLDINGS, *other),
            );
            if let (Some((one, first)), Some((two, second))) = pair
                && one != two
                && first > 0
                && second > 0
            {
                let joined = tally.new_lot();
                let fields = json!({
                    "date": "2026-12-01",
                    "entries": [entry(&one, -first), entry(&two, -second), entry(&joined, first + second)],
                    "holdings": [lot(&joined)],
                });
                client.try_apply(LEDGER, None, "merge", fields);
            }
        }
        Step::Folder { name } => {
            client.apply("folders", None, "create", json!({ "name": name }));
        }
        Step::Rename { pick, name } => {
            if let Some((folder, _)) = chosen(client, "folders", *pick) {
                client.apply(
                    "folders",
                    Some(&folder),
                    "set_fields",
                    json!({ "name": name }),
                );
            }
        }
        Step::Remove { pick } => {
            if let Some((folder, _)) = chosen(client, "folders", *pick) {
                client.apply("folders", Some(&folder), "delete", json!({}));
            }
        }
        Step::Save { list } => {
            let versions = client.rows("list_versions");
            let current = versions.iter().find(|version| {
                version.current == Some(true) && version.record.contains(&format!("\"{list}\""))
            });
            let fields =
                json!({"list_id": list, "parent_version": current.map(|version| &version.id)});
            client.apply("list_versions", None, "new_version", fields);
        }
        Step::Receive => {
            let received = client.receive(service);
            assert!(received.problems.is_empty(), "{:?}", received.problems);
        }
        Step::Sync => {
            client.sync(service);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn two_devices_converge_with_every_acquired_copy_counted(
        steps in proptest::collection::vec((any::<bool>(), step()), 1..40),
    ) {
        let mut service = Memory::default();
        let (space, keyring) = new_space();
        let mut devices = [Client::new(&space, &keyring), Client::new(&space, &keyring)];
        let mut tally = Tally::default();
        for (second, step) in &steps {
            take(&mut devices[usize::from(*second)], &mut service, &mut tally, step);
        }
        let [one, other] = &mut devices;
        assert_converged(one, other, &mut service);
        prop_assert_eq!(one.copies(), tally.acquired - tally.disposed);
        prop_assert_eq!(other.copies(), tally.acquired - tally.disposed);
    }
}
