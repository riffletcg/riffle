# Changelog

All notable changes to the iPhone scanner, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). Work in progress goes under **Unreleased** and moves into a version heading when a build is sent to testers.

## [Unreleased]

The first build, version 0.1.0 (build 1) in the project file. It has been tested on a Mac and built for iOS. It has not yet been run on an iPhone, and no build has been sent to testers.

### Added

- A scanner for Flesh and Blood cards that saves a card it is sure of, asks which printing a card is when it is not sure, and refuses a card its index does not hold. Nothing is saved for a card that was asked about or refused until a person chooses or types its printing.
- Every scan decided by the core, through its Swift binding: the app loads the core's recognition index and calls its `recognize`. An index is two files, `recognition.index` in the core's format and `printings.json`, each printing's name and labels by product id. The threshold, margin, weights, and veto are data in the index.
- A recognition method, `vision-featureprint2-int8-1`: Apple's Vision finds and flattens the card and makes its image feature print, as signed bytes the core compares by their cosine, and reads the card id in the footer, which goes to the core as a set code and a number. Its name is recorded for every scan, and an index made by another method is refused.
- `riffle-index`, a command-line tool that builds the recognition index from a folder of labelled photos, measuring its threshold and margin by deciding each photo through the core against an index built without it, and decides other photos against it.
- A store on the phone, in SQLite, that needs no account and keeps every lot and scan when the app is closed and reopened. Copies that are alike in every column merge into one lot.
- Correction of any saved copy's printing, finish, or condition from the Saved tab, and of the card just saved from the scan screen. Finish and condition take two taps. A printing takes two taps when the index holds the right one under the same identifier or name, and is typed otherwise.
- Counting of a stack: a card held in view counts once, and counts again after the view changes or at a tap.
- Entry of a card by hand, which is the whole app when no index is loaded. The scan trace then records the method as `manual`.
- Export of `collection.csv` through the share sheet, and of `scan-trace.csv` beside it only when the person chooses that. Both follow `contracts/collection-csv-v0.md` and are tested byte for byte against its fixtures.
- A first-run screen and empty states that say what the app does, that it is free, and that nothing leaves the phone.
- Loading of a recognition index's two files from the Files app, in place of one bundled into the build.
- VoiceOver labels and announcements, text that follows Dynamic Type, a haptic tap on each result, a sound when a card is saved, and states told apart by words and symbols as well as colour.
- A privacy manifest, a camera usage message, and the export-compliance answer in the build.
- A test that no source file names an interface that can open a connection, and `scripts/check-no-network.sh`, which checks the same of a built app.
- Interface tests for the flows that need no camera. They are compiled and have not yet been run, because they need an iOS simulator.
- iPad: the app runs on an iPad in every orientation, its camera and frames turn with the screen, its scan screen puts the camera beside the status and settings on a wide screen, and its lists and first-run screen keep to a readable width. The iPhone's layout is unchanged.
- Reading a printings file as the platform writes one, for Magic and for Flesh and Blood: a Magic printing has no card id and no edition, Flesh and Blood's normal art, written `none`, is read as no art variation, and each printing takes its index's game, which `collection.csv` gives.

### Changed
- Printed text, the stack counter, and measuring the threshold and margin are the core's; the app's own copies are removed.
- The saved cards are in the core's local database, through its Swift binding, as the Android app keeps them: each copy placed, corrected, or removed is a ledger transaction queued for the service, and the app no longer links the system's SQLite beside the core's. Times are kept to the millisecond with the offset they were recorded in. A move a crash cuts short, between its ledger transaction and the scan it moves, is finished the next time the app opens.
- A move of a copy is one transaction through the core's `sync_apply_all`: the ledger transaction, the scan's lot, and the lot it empties are written together or not at all, as are a recorded scan and its copy. Opening the store still finishes a move cut short, for stores written before this change.
