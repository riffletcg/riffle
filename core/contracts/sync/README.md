# Sync between a device and the service

What a device sends, what the service answers, and what each side may assume about the other. The device half is the `riffle-core-sync` crate, over the local database of `riffle-core-store`. The service half is the service's own; `riffle-core-sync` holds a stand-in for it that follows this document, and the cases both halves must pass.

The records named here are defined in `results/schema.json`: `change`, `answer`, `accepted_change`, `pulled`, and `entity_digest`.

## The two sides

A device works against its local database, online or not. Everything a person does is applied there first and queued as a change. The queue keeps which call queued each change, one `sync_apply`, one `sync_apply_all`, or one reseal, so a device's `progress` gives both the changes still to be answered (`queued`) and the things the person did that they make up (`things_waiting`): an import of a file, or a sale with the lot it opens, waits as one thing however many rows it wrote. An edit to a row whose change is not yet sent joins that change, and so the thing it belongs to; what a merge leaves of a person's edits stays part of the thing they did. A change queued before the queue kept this counts alone. The service orders the changes of a space, gives each accepted change the next number in the space's sequence, and checks versions.

The service cannot read a private row. It never merges, never reads a payload, and never decides between two contents: it compares versions and identifiers, which are in the clear. Where two devices changed one row, the device whose change arrived second merges.

A local database holds one space. A person's device has one database for each space it keeps.

## Kinds of rows

| Kind | Entities | Operations | Versions |
| --- | --- | --- | --- |
| Appended | `ledger_transactions` | `acquire`, `dispose`, `trade`, `fee`, `split`, `merge`, `adjust`, `transfer`, `opening_balance` | Written once at version 1. No base version. |
| Appended | `list_versions` | `new_version` | Written once at version 1. No base version. |
| Versioned | every other entity, `imports` and `import_rows` among them | `create`, `set_fields`, `move`, `delete` | Starts at 1, and each accepted change adds one. |

An appended row never conflicts with another: two devices that each add one have added two rows. A versioned row changes only from the version the change was made on.

A lot's quantity is not a field of the lot. It is the sum of the ledger entries that name the lot, so two devices that each add copies to one lot have both added them. A lot that a `split` or a `merge` took from is used up: nothing may take from it again, and it is not the same as a deleted lot.

A ledger transaction's contents hold `entries`, a list of objects with a `holding_id` and a `qty` that is positive for copies added and negative for copies taken. A transaction may open lots. A device sends each lot it opens as a `create` of its own, and only once the transaction that opens it has been accepted.

### A ledger transaction's contents

| Field | What it holds |
| --- | --- |
| `kind` | The operation that wrote it. The core sets it from the operation, and refuses a transaction whose `kind` names another. |
| `date` | The day it happened, `YYYY-MM-DD`, in the place it happened. |
| `recorded_at` | When a device recorded it as it happened, in RFC 3339 to the millisecond with its offset. |
| `entries` | Its lines, below. |
| `note`, `scan_id`, `import_id` | The person's note; the scan whose copy it moves; the import it belongs to. |
| `inferred` | `true` for a transaction worked out rather than recorded, such as one the platform inferred from an export that changed a lot's copies and money on one day; absent, which is `false`, for every other. A device keeps it as it is. |

A line names a lot, with a whole `qty` other than zero, or names only an account, with `account_id` and no `qty`. A line may also hold:

| Field | What it holds |
| --- | --- |
| `amount`, `currency` | The money: a decimal written as text, with at most six places and at most twelve whole digits, and never a number; and the code of its currency, two to twelve capitals, digits, or underscores starting with a capital (`USD`, `EUR`, `TIX`). On a line that adds copies it is what they cost, zero or more; on a line that takes them it is what was got for them, as zero or less; on an account's line it is the money posted to the account, positive when the account gains it. |
| `basis_home`, `home_currency` | The same money in the space's home currency, fixed on the day the money moved. |
| `rate`, `rate_source`, `rate_date` | The rate the home amount was worked out at (a decimal with at most eight places), where it came from, and its day. |
| `acquired_on` | For copies added, the day they were first acquired, when that was before the transaction, as for an opening balance or a trade. |
| `acquired_in` | For copies taken, the transaction that acquired the ones taken, when the person names them. |

Either every line states an `amount` or none does: a line with no `amount` states no money, which is unknown, never zero. A transaction that states money sums to zero in each currency. A line's cost per copy is its `amount` over its `qty`, so neither is stored. The core checks all of this before it applies a transaction and refuses one that fails with a `ledger.*` code; the service, which cannot read a sealed transaction, checks a readable one the same way.

Gains are worked out, never stored: `ledger_gains` replays the transactions by day, within a day by the instant each was recorded at (one that names none first), and then by id, keeping each lot's copies in layers, one for each acquisition, with their cost and day. A line that takes copies takes the layer its `acquired_in` names, and otherwise the oldest first (first in, first out). A `split`, a `merge`, an `adjust`, a `transfer`, and a transaction with no `kind` move the layers they take to the lots they add to, at their cost and day; copies such a move takes and puts nowhere leave without a sale. Every other kind disposes of the copies it takes. A layer taken in part carries its share of the cost left in it, and a sale's proceeds are shared over the layers it takes, each to the nearest millionth with a half going to the even one, so the parts sum to the whole. Copies are held long when they are taken after the same day a year after they were acquired; a year after 29 February is 28 February. A figure is in the home currency when both the acquisition and the sale fixed one in it.

### Imports

A collection file imported on a device is two kinds of versioned rows, encrypted and merged as every versioned row is, and one ledger transaction:

| Kind | Fields |
| --- | --- |
| `imports` | `game`, `layout` (the layout that read the file), `file_name`, `sha256` and `bytes` of the file, `imported_at`, `release` (the release its rows were last matched against), `problems` (the file's own warnings), and `rerun_at` and `undone_at` once it is run again or undone |
| `import_rows` | `import_id`, `row` (the file's line), `status` (`matched`, `ambiguous`, `unmatched`, `unreadable`, or `other_game`), `raw` (the row as read), `problems`, and for a matched row `item_id`, `product_id`, `method`, and `transaction_id`; for an ambiguous one, `alternatives` |

`import_collection` keeps the import, every row, and the copies of the matched rows as one `acquire` that names the import, at no stated cost, all applied together. `rerun_import` matches the rows that matched nothing, or more than one card, again, and adds the copies of those that match now as one more `acquire`; the items it is told to leave out are matched to no row. `settle_import_row` settles one row that fit several cards to the card, and the printing, the person chose among those it fit, and adds that row's copies alone as one more `acquire` that names the import; a row that is not waiting for a choice, or a card it did not fit, is refused. `undo_import` takes back every copy the import's transactions added, as one `adjust`, keeps the lots it empties, and marks the import undone; when the collection no longer holds the copies, because one was sold or moved, nothing is done. A file already imported for the game, and not undone, is refused.

The ids of an import, its rows, its transactions, and the lots they open are made from the game, the file's SHA-256, and how many times that file was imported before, so two devices that import one file make the same rows, and the service refuses the second device's transaction as a row it holds.

## A change

A device sends changes in the order they were made, and at most one unanswered change for a row.

| Field | What it holds |
| --- | --- |
| `change_id` | A UUID made on the device. Sending the same change twice is harmless: see below. |
| `space_id`, `entity`, `row_id` | The row. |
| `base_version` | The version of the row the change was made on, 0 for a `create`, and absent for an appended row. |
| `operation` | One of the operations above. |
| `key_id`, `payload` | The whole row as it will stand, not a difference. With a `key_id` the payload is ciphertext under that key of the space, sealed for the space, the row, and the version the row will have (`base_version` + 1, or 1 for an appended row); see `crypto/`. Without a `key_id` it is the row's JSON, for an entity the owner has made readable. A `delete` has neither. |
| `consumes` | For a `split` or a `merge`, the ids of the lots it takes from. They are in the clear so that the service can refuse a second change that uses one of them. |
| `protocol_version` | The version of this contract, which is 1. |
| `client_version`, `core_version` | The app and the core that made the change. |

## An answer

The service applies each change in its own transaction, in the order sent, and answers each with one of six kinds.

| Kind | When | Carries | What the device does |
| --- | --- | --- | --- |
| `accepted` | The base version is the row's version, or the row is new. | `number`, `version` | Keeps the row at that version. |
| `stale` | The row has moved on. | The row as it stands: `version`, `number`, `key_id`, `payload` | Merges, and queues what is left of its own edit as a new change on the new version. |
| `gone` | The row has been deleted, or never was. | | Removes the row, and shows the person the edit that had nowhere to go. |
| `refused` | See the codes below. | `code` | Undoes what the change did locally, and shows the person. |
| `update_required` | The client is older than the service takes writes from. | | Keeps its whole queue, still reads, and sends the queue once it is updated. |
| `erased` | The account is gone. | | Empties its local database and tells the host to remove its keys. |

The service refuses with one of five codes:

| Code | When |
| --- | --- |
| `sync.row_exists` | An appended row whose id the space already holds. Two devices that import one file make the same transaction, and the second is refused. |
| `sync.lot_consumed` | A change that `consumes` a lot an accepted change already consumed. |
| `sync.space_full` | A change that would take the space's stored payloads past the service's quota. |
| `sync.not_readable` | A row sent in the clear, without a `key_id`, of an entity the space's owner has not let the service read (the consent `server_readable:<entity>`). |
| `sync.row_malformed` | A row sent in the clear whose payload is not in its entity's shape. |

The checks are made in this order: a change already accepted, a lot already consumed, a deleted row, an appended row that exists, a row that does not exist, and a base version that is not the row's.

**Sending twice.** The service keeps its answer to every change it accepted, by `change_id`, and gives the same answer again. It keeps no other answer: a change that was stale, gone, or refused is judged afresh if it is sent again. A device gives what is left of a merged edit a new `change_id`.

## Merging on the device

A stale row is merged field by field against the row both devices started from. A field only one side changed takes that side's value. Where both changed one field to different values, the accepted value stands, and the device keeps a notice with both values for the person. A field given as `null` in `set_fields` is removed.

An accepted edit stands over a deletion that was not accepted yet: the row comes back on the device that deleted it. An accepted deletion stands over an edit: the edit's maker is shown what they wrote and may make the row again.

A refused transaction is undone on the device that made it. The lots it opened are dropped with it, unless another ledger entry on the device names one of them, in which case the lot stays and its copies stay counted.

## A checkpoint

A device asks for what it lacks by the number of the last checkpoint it applied.

| Kind | What it holds | What the device does |
| --- | --- | --- |
| `changes` | Every accepted change after that number, in order, and the number the space now stands at. | Applies all of them in one transaction, or none. |
| `snapshot` | Every row of the space as it stands, in the order of their numbers. | Replaces what it holds, keeps its queue, and applies the queue again on top. |
| `resync` | Nothing. The service no longer keeps the deletions the device missed. | Asks for a snapshot. |
| `erased` | Nothing. | As for an `erased` answer. |

A device does not apply a checkpoint while a change it sent is unanswered. A checkpoint that holds a change in a newer version of this contract, or a row under a key the device lacks, is not applied at all.

The service keeps a deleted row's id for a time, so that a device that was away learns of the deletion. A device away for longer than that is told to `resync`.

A list's current version is the accepted `list_versions` row with the highest number among those that name the list. When two devices each save a version from the same parent, both rows are kept, the later one is current, and both devices keep a notice that names the version it displaced.

## Digests

After a checkpoint a device compares what it holds with what the service holds at the same number. For each entity with at least one row, both sides compute:

- `count`: how many rows the entity has. Deleted rows are not counted, and a device does not count a row the service has not accepted.
- `digest`: SHA-256, in lower-case hexadecimal, over one line for each row, in ascending order of the ids' UTF-8 bytes. A line is the id, a tab, the version in decimal, and a line feed.

The service gives digests only for the number the space stands at. When a device's digests differ, it writes its queue out as a JSON document for the person to keep, downloads the space again, and applies its queue on top. It also keeps a notice, because a difference means a fault on one side.

## What a device keeps for the person

Sync never drops a person's work without saying so. Each of these is a notice in the local database until it is dismissed.

| Kind | Row | Detail |
| --- | --- | --- |
| `field_conflict` | The row | `fields`: for each field, `mine` and `theirs` |
| `gone` | The deleted row | `mine`: the row as this device left it |
| `delete_conflict` | The row that came back | |
| `refused` | The row | `code`, and `mine` |
| `superseded` | The version that was displaced | `list_id`, and `by`: the version that is now current |
| `negative_quantity` | The lot | `quantity` |
| `resynced` | | |

## Rotating a space's key

A space's rows are sealed under its current key. When the keyring names a new current key, the device reseals: each versioned row still under an older key is queued as a `set_fields` change of the row as it stands, sealed under the new key, and sent like any other change. An appended row cannot be sent again, so it stays under the key it was written with. Resealing names the older keys that rows, or changes still queued, are under; a key it no longer names can be dropped, and one it names must be kept.

## Taking back the service's reading

When the space's owner takes back the consent to let the service read an entity, the service erases every row of it that it holds in the clear, keeping only each row's id and version. The first device to send such a row sealed again is accepted whatever its base version, since the service has nothing left to merge it with, and the row's version moves on by one. A device reseals the entity's rows before it takes the consent back, so that the service holds them sealed throughout.

## The cases

`riffle-core-sync` holds ten cases, each a function over the service's half (`riffle_core_sync::cases`, behind the crate's `cases` feature):

1. A new device signs in to an account that already has data.
2. Two devices scan the same card while apart.
3. Both devices change the same field of one row.
4. One device splits a lot while the other merges it.
5. One device deletes a row while the other edits it.
6. A device comes back after the service stopped keeping the deletions it missed.
7. An old client meets a service that no longer takes its writes.
8. The service refuses a ledger entry.
9. The account is erased while a device is away.
10. A space's key is rotated, and every row that can be is sent again under the new one.

The crate's tests run them against its stand-in. The service runs the same functions against its own implementation of the `Service` trait, so the two halves are held to one set of cases.

## The round in `round.json`

`round.json` is one small round that every binding's tests run against a real local database, with the service's answers written in the file. In order, the device:

1. begins the space;
2. makes a row (`mine`), sends it, and is told it was accepted;
3. takes a checkpoint that holds a row another device sealed (`theirs`);
4. edits its row (`edit`), sends the edit, and is told it was refused with the code `edit.refused`, so the row goes back to what the service holds and a notice says why;
5. reads its notices and dismisses the one it has;
6. reads the entity's rows, and its digests, and verifies them against the same digests;
7. reseals under a new key (`rotated`), which queues both rows again and names the old key as still held;
8. signs out, which removes the database.

`expected` holds each step's result in that order, without its stamp. A row's `record` is its fields as JSON text.
