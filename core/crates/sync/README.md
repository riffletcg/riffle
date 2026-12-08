# riffle-core-sync

The device half of sync: what a person does is applied to a local database first, queued, sent to the service as changes, and merged on the device when two devices changed one row. The contract with the service is in `core/contracts/sync/`.

This crate and `riffle-core-store` are Riffle's own sync, written on SQLite, with no sync engine from anyone else underneath.

## Who owns what

| | Owns | Does not own |
| --- | --- | --- |
| `riffle-core-store` | One SQLite database at a path: the rows as the device shows them, the queue, each lot's ledger entries, the lots that were used up, each list's current version, and the notices. The version of its tables, in the database itself. | What a change means, keys, the network, the clock. |
| `riffle-core-sync` | What each operation does to the rows, what is sent and in what order, what each answer and each checkpoint does, the merge, and the digests. | The path, the keys, the network, when a round runs. |
| The host | Where the database lives, the space's keys (in the platform's key store), carrying changes and answers to and from the service, and when to sync. | Any rule of sync. |

On an iPhone, an Android phone, and a desktop the path is a file in the app's own storage. In a browser it is a name in the storage the page gave SQLite; this crate has only been run there in memory, under Node. The rows in the database are not encrypted by the core: they are the person's own data on their own device, and keeping the file from other programs is the host's work.

A database holds one space. Every function takes the database's path and opens it for one step, so nothing of Rust's stays alive between calls. `begin` makes the database when there is none; every other function refuses a path with no database, so a wrong path is a problem and not a new, empty database.

## A round

```text
outgoing  -> the host sends the changes ->  settle (the answers)
          -> the host asks what it lacks -> checkpoint (what the service holds)
          -> the host asks for digests   -> verify
```

`status` says what comes next at any time: `idle`, `send`, `download` (ask for a snapshot), `update_required`, or `erased`. `apply` is what a person's action calls, online or not, and `apply_all` what an action that changes several rows calls, so that all its operations are applied in one transaction or none is. `rows` reads an entity as the device shows it, and `waiting_notices` everything sync did that the person should see.

## Rotating a key

A new space key is added to the keyring as its current key, and every new write is sealed with it (ADR 0054). `reseal` queues every saved row still sealed under an older key to be sent again under the current one, and its `held` lists the older keys some row is still under. A key `held` no longer names can be dropped. Rows that are written once and never changed, the ledger's transactions and a list's versions, cannot be sent again under protocol 1, so their keys stay held until the protocol has a way to replace them.

## The cases

`riffle_core_sync::cases`, behind the `cases` feature, holds the ten cases the contract lists, as functions over the `Service` trait of `riffle_core_sync::standin`. The tests here run them against `standin::Memory`, a service that lives in memory and follows the contract.

The service runs the same functions against its own implementation:

```toml
[dev-dependencies]
riffle-core-sync = { workspace = true, features = ["cases"] }
```

```rust
#[test]
fn every_case_passes_against_the_service() {
    for (name, case) in riffle_core_sync::cases::all::<TheService>() {
        let mut service = TheService::new_for_a_test();
        case(&mut service);
        println!("{name}");
    }
}
```

`Service` has four calls a device makes (`push`, `pull`, `snapshot`, and `digests`) and three a case uses to arrange a situation: letting the time deletions are kept run out, refusing clients older than a version, and erasing an account.

## What the tests show

`tests/cases.rs` runs the ten cases. `tests/checks.rs` holds what the cases do not reach: what is refused before it is queued, a change sent twice, a checkpoint that is applied whole or not at all, a damaged row found by the digests and repaired by a download, and that nothing private is in what the service stores or in what travels. `tests/interleavings.rs` lets two devices do random things in a random order with random rounds between, and checks that they end with the same rows and that no copy is lost or counted twice.

All of it has run on a desktop, against the stand-in. None of it has run on a phone, in a browser's own storage, or against the service.
