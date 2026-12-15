# riffle-core-store

The local database a signed-in device keeps: a cache of the person's rows as the device shows them, the queue of changes the service has not accepted, the key each accepted row is sealed under, and tables derived from the rows. The service holds every saved row, so the whole database can be thrown away and downloaded again. What a change means is the `riffle-core-sync` crate's.

The crate owns one SQLite database at a path its host gives, and nothing else: no network, no clock, and no key. On a phone, a tablet, and a desktop the path is a file; in a browser it is a name in the storage the page gave SQLite, memory or the origin's private file system (`keep_in_browser`). Deleted rows are overwritten, so a removed row, and a database emptied by signing out, leaves nothing of the person's in the bytes that remain. SQLite's temporary work, such as a large sort, is kept in memory, so nothing of the person's is written outside the database, and a database at `:memory:` writes nothing at all.

## Use

- `Store::open(path)` opens a database, making it when there is none; `Store::open_existing(path)` refuses a path with no database, so a wrong path is a problem and not a new, empty database.
- `Store::transaction` does work as one transaction, kept whole or not at all.
- `Store::destroy` empties a database and removes its files, as signing out does. `FILES` names those files, for a host that has to remove one it cannot open.

The version of the tables is SQLite's `user_version`. Each version adds to the one before, and a database of an older version is brought up to this one when it is opened; one of a newer version asks for an update.

## Unsafe code

The crate denies unsafe code, with one allowed block: removing a file through SQLite's own file system layer, so that a browser's storage, which has no files the operating system can see, is emptied the same way. Its safety comment says why it holds.
