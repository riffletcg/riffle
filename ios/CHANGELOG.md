# Changelog

All notable changes to the iPhone scanner, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). Work in progress goes under **Unreleased** and moves into a version heading when a build is sent to testers.

## [Unreleased]

The first build, version 0.1.0 (build 1) in the project file. It has been tested on a Mac and in the iOS simulator on an iPhone and an iPad. It has not yet been run on an iPhone, and no build has been sent to testers.

### Added

- A scanner for Flesh and Blood cards that saves a card it is sure of, asks which printing a card is when it is not sure, and refuses a card its index does not hold. Nothing is saved for a card that was asked about or refused until a person chooses or types its printing.
- Every scan decided by the core, through its Swift binding: the app loads the core's recognition index and calls its `recognize`. An index is two files, `recognition.index` in the core's format and `printings.json`, each printing's name and labels by product id. The threshold, margin, weights, and veto are data in the index.
- A recognition method, `card-dct256-1`: Apple's Vision finds the card's outline and reads its text, and the core fingerprints the card from the frame's pixels and its corners, the perceptual hash Android and the website make the same way, and takes the card id in the footer as a set code and a number. Its name is recorded for every scan, and an index made by another method is refused, so the app reads the platform's indexes of Magic and Flesh and Blood.
- `riffle-index`, a command-line tool that builds the recognition index from a folder of labelled photos, measuring its threshold and margin by deciding each photo through the core against an index built without it, and decides other photos against it.
- A store on the phone, in SQLite, that needs no account and keeps every lot and scan when the app is closed and reopened. Copies that are alike in every column merge into one lot. It is in the phone's backups, so the saved cards come with the person to a new phone.
- Correction of any saved copy's printing, finish, or condition from the Saved tab, and of the card just saved from the scan screen. Finish and condition take two taps. A printing takes two taps when the index holds the right one under the same identifier or name, and is typed otherwise.
- Counting of a stack: a card held in view counts once, and counts again after the view changes or at a tap.
- Entry of a card by hand, which is the whole app when no index is loaded. The scan trace then records the method as `manual`.
- Export of `collection.csv` through the share sheet, and of `scan-trace.csv` beside it only when the person chooses that. Both follow `core/contracts/scan/collection-csv-v0.md`, and the core writes them, held byte for byte to its fixtures.
- A first-run screen and empty states that say what the app does, that it is free, and that nothing leaves the phone.
- Loading of a recognition index's two files from the Files app, in place of one bundled into the build.
- VoiceOver labels and announcements, text that follows Dynamic Type, a haptic tap on each result, a sound when a card is saved, and states told apart by words and symbols as well as colour.
- A privacy manifest, a camera usage message, and the export-compliance answer in the build.
- A test that no source file names an interface that can open a connection, and `scripts/check-no-network.sh`, which checks the same of a built app.
- Interface tests for the flows that need no camera. They first ran on 2026-12-07, in the iOS 27.2 simulator; two of the three failed then, and all pass now, on an iPhone and an iPad simulator.
- An accessibility audit of every screen in the interface tests, in light mode at the default text size and in dark mode at the largest accessibility size.
- Dark mode. Colours follow the system's scheme: controls in the brand's deep purple on light and a lighter purple on dark, every word in the primary colour, and purple fills with black words in both.
- A String Catalog holding every word the app shows, with plural forms for counts and an Info.plist catalog for the app's name and camera message, and `scripts/check-strings.sh`, which fails when the catalog and the code differ.
- Settings, on the scan screen: the two scan modes, "Ask which printing it is" (the default) and "Save the best match", and limits to one set and one language of the loaded index.
- An About screen: the version, the licence, where the source is, what happens to a person's data, and the accessibility statement.
- Scanning photos already on the phone through the system's photo picker, which needs no access to the photo library.
- A message on the scan screen while the system has taken the camera away, such as when another app is beside Riffle on an iPad or another app is using the camera; scanning goes on when it is given back. A button opens Riffle's page in Settings when the camera is turned off.
- iPad: the app runs on an iPad in every orientation, its camera and frames turn with the screen, its scan screen puts the camera beside the status and settings on a wide screen, and its lists and first-run screen keep to a readable width. The iPhone's layout is unchanged.
- Imports of collection files from Files: Riffle's `collection.csv`, and exports from ManaBox, the TCGplayer app, a TCGplayer seller's inventory, Dragon Shield, Moxfield, and Archidekt, with Delver Lens's Moxfield or TCGplayer preset. Before anything is kept the screen shows the layout, how the rows would match, the copies it would add, the rows of no copies it leaves out, and the core's warnings and refusals. Each import can be run again or undone.
- A currency for a Moxfield or Archidekt file's prices, which those files do not name, filled in with the phone's region's: each price is then kept as what one copy cost, and an empty field imports the copies with no cost.
- A choice of card for an imported row whose name fits several, listed as each printing of it the index holds; the core settles the row, and undoing the import takes its copies back.
- A choice of printing for an imported row matched to a card whose set and number fit several of its printings. The core moves the row's copies to the one chosen, with the card's pitch; the printing can be chosen again to correct it, and undoing the import takes the copies back.
- "Bought or sold" on each lot, with the day and, when known, the price, and "Gains and losses", which shows the core's gains of every sale and its totals by year, currency, and holding period. It says how they are worked out, that other countries may count differently, and that they are not tax advice, in the website's words. Amounts round half to even, as the core rounds.
- Reading a printings file as the platform writes one, for Magic and for Flesh and Blood: a Magic printing has no card id and no edition, Flesh and Blood's normal art, written `none`, is read as no art variation, and each printing takes its index's game, which `collection.csv` gives.

### Changed
- Save is in the form's navigation bar, where iOS puts a form's commit, so the keyboard never covers it.
- Editions are named in words ("Alpha", "1st edition", "Unlimited", "No edition"), and only for a game that prints them; a language is chosen from the index's languages by name, in place of a typed tag.
- An alert says what went wrong in a sentence, and the detail goes to the system log. The first-run screen and the alert can be dismissed by the system as well as by their buttons.
- Printed text, the stack counter, and measuring the threshold and margin are the core's; the app's own copies are removed.
- The saved cards are in the core's local database, through its Swift binding, as the Android app keeps them: each copy placed, corrected, or removed is a ledger transaction queued for the service, and the app no longer links the system's SQLite beside the core's. Times are kept to the millisecond with the offset they were recorded in. A move a crash cuts short, between its ledger transaction and the scan it moves, is finished the next time the app opens.
- A move of a copy is one transaction through the core's `sync_apply_all`: the ledger transaction, the scan's lot, and the lot it empties are written together or not at all, as are a recorded scan and its copy. Opening the store still finishes a move cut short, for stores written before this change.
- Copies counted with a price, copies moved, gains, and import previews are the core's `count_copies`, `move_copies`, `collection_gains`, and `preview_import`, and a file's rows are matched against the core's search index of the index's printings (`SearchIndex.fromPrintings`), which names each printing's card; the app's own ledger lines, item ids, and catalog tables are removed.
- The core's words for a problem come from the core's `message`, in the app's language; the app no longer bundles `core/messages/en.json` or formats its messages itself.
- A lot whose last copies are sold or moved is kept with no copies, so a gain on it names its card; the Saved tab lists only lots that hold a copy.
- A Magic printing keeps the core's frame, border, and promo mark, and its label names a frame other than 2015's, a border other than black, and a promo. Printings are compared by the core's rule, every field but those three, so a scanned copy and a typed one are the same printing.
- The ledger, the two exported files, and reading and writing `printings.json` are the core's `riffle-core-scan`, which the Android app shares; the app's own copies (`CSV.swift`'s writer, `Records.swift`, `Timestamp.swift`, `UUIDv7.swift`, `Printing.swift`, and most of `Store.swift`) are removed, and their tests are the core's. Printings, holdings, lots, and scans are the core's records.
- The finishes, editions, and conditions a person chooses from are the ones the core lists for the card's game, so a Magic card offers foil and etched.
- The scan mode and the set and language limits are kept with the finish, condition, and first-run mark in the core's database as the session's settings, and the session passes them to every scan; the app's `ScanPreferences` and the method wrapper that laid them over the scan are removed. Settings kept by an earlier build of this unreleased app are not read.
- What went wrong is a typed `SessionProblem`, with the core's problem where the core refused something, and the app says it in a sentence of its own.
- Printings and holdings are compared by the core's `isSamePrinting` and `isSameHolding`; the app's own copy of the rule is removed.

### Fixed
- The interface test that scans the named test set wrote its index where the app does not look, and built it with a fingerprint the simulator cannot make; it now writes the index to the app's folder.
