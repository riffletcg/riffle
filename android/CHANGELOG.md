# Changelog

All notable changes to the Android app, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). Work in progress goes under **Unreleased** and moves into a version heading when a build is sent to testers.

## [Unreleased]

Version 0.1.0 (version code 1). The scan flow is tested on a computer. The app has not been compiled, since no Android SDK is installed where it was written, and nothing has run on a phone or an emulator.

### Added

- The scan flow, in the `scan` module: a picture is fingerprinted by the method its recognition index names, its printed set code, number, and language are read from its text, and the core decides through its Kotlin binding whether to accept, ask, or refuse. It works for any game's index, Flesh and Blood's and Magic's among them.
- Saved cards in the core's local database: an accepted copy is a ledger transaction into a lot, a correction or a removal adjusts, every scan is recorded with what the scanner decided, and every change is queued for the service.
- The app: a camera screen with CameraX that takes one picture per scan, the system's photo picker, ML Kit's text reader, the question when the scanner is unsure, the Saved tab with corrections in two taps, and loading an index's two files.
- `exact-bytes-1`, the platform's fingerprint method, which the platform's indexes are still made by.
- `scripts/build-core`, which builds the core for arm64-v8a and x86_64 with the NDK.
- An instrumented test that scans a picture on a phone and finds the copy in the core's database there.
- Export of `collection.csv`, alone or with `scan-trace.csv`, through the share sheet, written by the core in the iPhone app's format.
- A first-run screen; Settings for what happens when two printings are close and for limiting scans to one set or language; an About screen with the version, licence, privacy, and accessibility statement.
- A card typed by hand, from the Scan tab or to correct a saved copy, with the finishes, editions, and conditions the core lists for the game; a refused card can be found by searching the index's printings.
- Every word the app shows as a string resource, and `./gradlew checkStrings`, which fails when the app's code holds text for people. The core's words for a problem come from the core's `message`, in the phone's language.
- Material 3 in the brand's colours, light and dark, with a splash screen and the adaptive icon.
- Each scan's result said in words in a live region and also given by a tone and a vibration; TalkBack labels, headings, and states on every control; large text that wraps instead of being cut off.
- An instrumented test of the app's flow with the Accessibility Test Framework, through a screen recreation and a font scale of 200 %.
- A release build shrunk with R8, and lint with every warning an error.
- Imports of collection files, previewed by the core before anything is kept: the layout, how the rows would match, the copies it would add, the rows of no copies left out, and the core's warnings and refusals. Delver Lens files are read through its Moxfield or TCGplayer preset.
- A currency field on the import screen for Moxfield and Archidekt files, filled in with the region's currency (US dollars where it has none); a price becomes a copy's cost only in that currency, and an empty field imports the copies with no cost.
- A choice of card for an imported row whose name fits several cards, which the core settles; undoing the import takes its copies back.
- A choice of printing for an imported row matched to a card whose set and number fit several of its printings. The core moves the row's copies to the one chosen, with the card's pitch; the printing can be chosen again to correct it, and undoing the import takes the copies back.
- Copies bought or sold with a price, and a gains screen that says how gains are worked out, that other countries may count differently, and that they are not tax advice, in the website's words. Amounts round half to even, and a holding period not known is shown as not known.
- Backup and device transfer of the saved cards' database, and of nothing else.

### Changed

- The scan module reads camera frames by `card-dct256-1`, the core's portable fingerprint: a card finder in plain Kotlin outlines the card, and the core flattens and fingerprints it, so one index serves the iPhone and Android.
- The app hands the scan session each picture's pixels, upright and at most 1920 pixels on the long side, and the picture's file only for an index made by `exact-bytes-1`.
- The saved cards, the printings file, and the settings are the core's `riffle-core-scan`, shared with the iPhone; the session's settings are kept, and problems are typed for the app to word.
- The app keeps its scan session in a ViewModel, so a rotation or a change of font size loses nothing, and opens the saved cards off the main thread behind the splash screen.
- The app asks for no network permission; the one its libraries declare is removed from the manifest.
- A database from an earlier development build is read as `scan.row_unreadable`; clear the app's data once before installing this build.
- Printed text and the `exact-bytes-1` fingerprint are the core's (`readPhoto`); the app's own copies are removed.
- A move of a copy, a correction or a removal, is one transaction through the core's `sync_apply_all`: the ledger transaction, the scan's lot, and the lot it empties are written together or not at all.
- Counting copies with a price, moving them, gains, and import previews and settling are the core's (`countCopies`, `moveCopies`, `collectionGains`, `previewImport`, `settleImportRow`), and a file's rows are matched against the core's `SearchIndex.fromPrintings`, which names each printing's card; the app's own ledger lines, item ids, and catalog tables are removed, as is the `res-core` string set.
- A lot whose last copies are sold is kept with no copies, so a gain on it names its card; the Saved tab lists only lots that hold a copy.
- A Magic printing keeps the core's frame, border, and promo mark, and its label names a frame other than 2015's, a border other than black, and a promo. Printings are compared by the core's rule, every field but those three, so a scanned copy and a typed one are the same printing.
- The saved cards' database is in `files/saved`, out of the folder kept from backups; a database from an earlier build is moved there once.
- Printings and holdings are compared by the core's `isSamePrinting` and `isSameHolding`; the app's own copy of the rule is removed.
- The choice of card for an imported row whose name fits several lists each card as each of its printings the index holds, as the iPhone app does, so the copies are settled to a printing and not the card alone.
