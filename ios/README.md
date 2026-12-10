# Riffle scanner for iPhone and iPad

A test build of a card scanner for Flesh and Blood, for iPhone and iPad. A person holds a card in front of the camera. The scanner saves a card it is sure of, asks which printing it is when it is not sure, and refuses a card its index does not hold. Everything is saved on the phone. There is no account, no photo is kept, and the app has no code that can open a network connection. The person takes the list out as `collection.csv` through the share sheet, and, only when they choose it, `scan-trace.csv` beside it.

The two exported files are specified in [`core/contracts/scan/collection-csv-v0.md`](../core/contracts/scan/collection-csv-v0.md).

## What is here

| Path | What it holds |
|---|---|
| `Package.swift` | The Swift package `RiffleScan`. Its one dependency is the core's Swift binding, `RiffleCore`, in `../core/bindings/swift`. |
| `Sources/ScanCore` | All logic that needs no camera: lots and scans, the store on the phone (a thin wrapper over the core's scan ledger), the stack counter, the recognition index in the core's format, the reading of a printing's code and number from its text, the measuring of an index's threshold and margin, and the scan session the screens show. |
| `Sources/ScanVision` | The recognition method, which finds the card and reads its text with Apple's Vision framework and has the core fingerprint and decide it, and the builder of its index. |
| `Sources/riffle-index` | The command-line tool that builds an index from a folder of labelled photos and scores photos against one. |
| `Tests` | The package's tests, and `ScanFixtures`, the drawn stand-in cards the tests scan. No real card or real art is in this repository. |
| `App/Riffle.xcodeproj` | The Xcode project, written by hand. No tool generates it. Its groups follow the folders on disk, so a file added to `App/Riffle` joins the app without an edit to the project. |
| `App/Riffle` | The app target: the screens, the camera, the photo picker, and the String Catalogs of every word the app shows (`Localizable.xcstrings`, and `InfoPlist.xcstrings` for its name and camera message). |
| `App/RiffleUITests` | Interface tests for the flows that need no camera, and the accessibility audit of every screen. |
| `scripts` | The check that a built app can open no connection, and the check that the String Catalog holds every word the app shows. |

## What you need

A Mac with Xcode, and Rust at the version in `../rust-toolchain.toml`. The code was last built with Xcode 27.2 (Swift 6.4). The app runs on iOS and iPadOS 17 and later. On an iPhone it is upright only; on an iPad it turns with the screen, and its scan screen puts the camera beside the rest once the window is wide. The logic package also builds on macOS 14 and later, which is where its tests run.

The core decides every scan, so its Swift binding must be built before anything here. From the repository's root, once and again whenever the core changes:

```sh
core/bindings/generate swift
```

Every other command below is run from this `ios` folder.

## Test the logic

```sh
swift test
```

This runs 65 tests on the Mac. They need no phone, no simulator, and no photos: the cards they scan are drawn in code. The first run can take longer than later ones, while the Vision framework loads its text reader.

## Build the app

```sh
xcodebuild -project App/Riffle.xcodeproj -scheme Riffle -destination 'generic/platform=iOS' CODE_SIGNING_ALLOWED=NO build
```

This compiles the app for a phone without signing it, which is enough to check that it builds. To compile the interface tests as well, replace `build` with `build-for-testing`.

## Check that the app can open no connection

Two checks cover this, and both can be run at any time.

- `swift test` includes a test that reads every source file of the package and the app and fails if one names an interface that opens a connection, and a test that the package depends on no other package.
- `scripts/check-no-network.sh` inspects a built app. It fails if any binary in the app links a networking library or imports a symbol that opens a socket or makes a request.

```sh
xcodebuild -project App/Riffle.xcodeproj -scheme Riffle -configuration Release -destination 'generic/platform=iOS' -derivedDataPath DerivedData CODE_SIGNING_ALLOWED=NO build
scripts/check-no-network.sh DerivedData/Build/Products/Release-iphoneos/Riffle.app
```

## Check the words the app shows

Every word the app shows a person is in `App/Riffle/Localizable.xcstrings`, Xcode's String Catalog, in English, the app's source language. A new language is added there in Xcode, and ships only when each of its strings is translated. The compiler lists the strings it finds in the code each time it builds the app, and Xcode adds new ones to the catalog when the app is built in Xcode. A count that changes a word, such as "1 copy" and "2 copies", has its plural forms in the catalog.

`scripts/check-strings.sh` fails when the catalog and the code differ: a string shown in code that the catalog lacks, or one the catalog holds that the code no longer shows. Build the app, then run it on the build's folder.

```sh
xcodebuild -project App/Riffle.xcodeproj -scheme Riffle -destination 'generic/platform=iOS Simulator' -derivedDataPath DerivedData build
scripts/check-strings.sh DerivedData
```

Words that are data, such as a card's name or a set's code, are shown as they are and are not in the catalog.

## Build the recognition index from photos

The scanner recognizes only the printings in its index. An index is two files: `recognition.index`, the core's index of fingerprints and of what is printed on each card (`core/contracts/recognition/index.md`), and `printings.json`, each printing's card, name, and labels by the product id the index names it by. Neither holds a picture.

1. Put the photos in one folder. Take each photo as the scanner will see the card: the whole card, face up, roughly upright, on a plain surface. Two or more photos of each printing let the threshold and margin be measured; with one photo each, the index carries unmeasured starting values.
2. Add a file named `manifest.csv` to the folder, with a header row and one row per photo.

| Column | Required | Meaning |
|---|---|---|
| `file` | yes | The photo's file name in the folder. |
| `card_id` | yes | The card's identifier as printed. |
| `name` | yes | The card's name as printed. |
| `set_code` | yes | The set's code. |
| `edition` | yes | The edition, or `none` for a set printed in one edition. |
| `collector_number` | no | The collector number as printed. |
| `art_variation` | no | The art or frame variant. Empty for the normal art. |
| `pitch` | no | `1`, `2`, or `3`. |
| `finish` | no | `normal`, `rainbow-foil`, or `cold-foil`. Empty means `normal`. |
| `language` | no | A language tag. Empty means `en`. |

3. Build the index.

```sh
swift run riffle-index build path/to/photos path/to/index
```

The index is fingerprinted by `card-dct256-1`, the core's, which Android and the website make the same way, so the index serves them too. The core names the card each printing is of in `printings.json`, from its game, name, and pitch, as it does for a printings file that names none.

The tool writes the two files into the index folder, and prints how many photos it read, any photo in which it found no card outline, and the threshold and margin it measured. It stops with the row number if a row of the manifest is wrong.

4. Score photos the index has not seen. Keep a second folder of labelled photos, with a manifest in the same form, that were not used to build the index: other photos of the same cards, and photos of cards the index does not hold.

```sh
swift run riffle-index evaluate path/to/index path/to/other-photos
```

The tool prints how many photos the scanner would accept rightly, accept wrongly, ask about, and refuse, the time per photo, and every wrong acceptance by file name. A wrong acceptance is the failure that matters: it is the only one a person is not asked about.

## Put the index in the app

There are two ways, and the second needs no rebuild.

- Copy the two files into `App/Riffle` before building. They are bundled into the app. Both paths are listed in `.gitignore`, because the index is made from photos that are not in this repository; remove those lines if the index should be committed.
- Send the two files to the phone (AirDrop or iCloud Drive both work), open the Saved tab, tap "Load index", and choose both. The app checks them and keeps a copy. An index loaded this way is used in place of a bundled one.

With no index the app still works: every card is typed by hand, and the scan trace records the method as `manual`.

The app also reads a printings file as the platform's build writes one beside each game's index, for Magic as well as Flesh and Blood. A Magic printing has no card id and no edition, and Flesh and Blood's normal art, which the platform writes as `none`, is read as no art variation. Each printing takes the game its index names, and `collection.csv` gives that game. An index is used only when its fingerprints were made by `card-dct256-1`, the method the platform's curation names for Magic and Flesh and Blood, so the app reads the platform's indexes of those games; it refuses an index made by `exact-bytes-1`, which fingerprints a picture's file and not a photo.

## Run the interface tests in a simulator

The interface tests launch the app in an iOS simulator, hand it drawn frames in place of the camera through the same path the camera's frames take, and check the first-run screen, the empty states, hand entry, the question, the refusal, the two-tap corrections, the export menu, and that saved cards are still there after the app is closed and reopened.

One test runs Xcode's accessibility audit on every screen a person meets without a camera (the first-run screen, the scan screen with no index, the settings, the About screen, the empty and the filled Saved tab, the hand-entry form, the form for copies bought or sold, the imports with no index loaded, and the gains and losses with nothing sold) twice: in light mode at the default text size, and in dark mode at the largest accessibility text size. The question screen is audited in the scanning test. The audit checks contrast, labels, traits, the size of what can be tapped, and words cut off. A screenshot of each audited screen is kept in the test results. Some findings are set aside, each for what the system draws and the audit cannot judge: a control in a navigation bar, which sits on glass, whose contrast the audit cannot measure, and keeps one size at every text size, as iOS does; on an iPad, the screen dimmed behind a sheet and the tabs at the top, which the audit reports with no element to name; and the contrast and size of text that runs past the bottom of a scrolling list, as the last words do on an iPad's sheet, which the audit measures where the list cuts it off. That text is not left unchecked: the test scrolls the list until it is in full view and audits the screen again, page by page to the list's end, and keeps a screenshot of each page; text a scroll has pushed under the navigation bar or past the list's top was audited in full view on an earlier page.

The tests build their index from drawn photos with the same fingerprint, `card-dct256-1`, so every step, from finding the card and reading its code to the core's decision, is the one a phone takes.

They need an iOS simulator runtime. On a Mac where Xcode has not finished its first launch, or that has no runtime, run these once. The first asks for an administrator's password, and the second downloads several gigabytes.

```sh
xcodebuild -runFirstLaunch
xcodebuild -downloadPlatform iOS
```

Then list the simulators and run the tests on one of them.

```sh
xcrun simctl list devices available
xcodebuild -project App/Riffle.xcodeproj -scheme Riffle -destination 'platform=iOS Simulator,name=NAME' test
```

Replace `NAME` with a name from the list. The tests cannot run on a phone: the test runner writes the frames to a folder the app reads, and on a phone the two do not share a file system.

The app reads two environment variables, which only the tests set. `RIFFLE_HOME` moves the app's folder, so each test starts empty. `RIFFLE_FRAMES` names a folder of PNG pictures to use in place of the camera.

## Set the signing team

No signing team is set. The app cannot be installed on a phone or uploaded until one is.

In Xcode, open `App/Riffle.xcodeproj`, select the project, then the `Riffle` target, then the "Signing & Capabilities" tab, and choose the team. Do the same for the `RiffleUITests` target if the tests are to be built for a device. Signing is automatic, so Xcode makes the certificate and the profile.

The same setting is `DEVELOPMENT_TEAM` in `App/Riffle.xcodeproj/project.pbxproj`, which is empty in four places. The bundle identifier is `com.riffletcg.riffle`; change `PRODUCT_BUNDLE_IDENTIFIER` there if the team registers a different one.

## Archive for TestFlight by hand

1. Set the signing team, as above.
2. In App Store Connect, create the app record for the bundle identifier, once.
3. Raise the build number for every upload. It is `CURRENT_PROJECT_VERSION` in the project file, or "Build" on the target's General tab. The version is `MARKETING_VERSION`, now `0.1.0`.
4. Put the index in the app, if this build should carry one.
5. In Xcode, choose "Any iOS Device (arm64)" as the destination, then Product, then Archive. From the command line the same archive is made with:

```sh
xcodebuild -project App/Riffle.xcodeproj -scheme Riffle -destination 'generic/platform=iOS' -archivePath Riffle.xcarchive archive
```

6. Open the archive in Xcode's Organizer (`open Riffle.xcarchive`), choose "Distribute App", then "TestFlight & App Store" or "TestFlight Internal Only", and upload.
7. In App Store Connect, add the testers. A tester outside the team is an external tester, and the first build sent to external testers waits for Apple's beta review.

The questions Apple asks at upload are already answered in the build. The app declares that it uses no encryption beyond what is exempt (`ITSAppUsesNonExemptEncryption` is `NO`). Its privacy manifest declares no tracking, no collected data, and no use of an interface that needs a stated reason. Its camera message reads: "Riffle uses the camera to recognize the card you hold in front of it. No photo is kept or sent anywhere."

## How the scanner decides

The recognition method is named `card-dct256-1`, after its fingerprint. An index records the method its fingerprints were made by, the app refuses an index made by another, and the name is written in every row of the scan trace. For each frame the app does three things.

1. It looks for the card's outline with Vision's rectangle detector. A frame with no card in it is not a scan.
2. It flattens the card to a straight-on picture and reads its text with Vision.
3. It hands the frame's pixels, the card's four corners, and the text to the core. The core flattens the card itself and fingerprints it: a perceptual hash of 256 bits from the discrete cosine transform of the card's picture, compared bit by bit, the method family of the open pHash library. It takes from the text the card id printed in the footer, such as `WTR001`, as a set code and a number, and decides against the index.

The core makes the same fingerprint from the same pixels and corners on every platform, so an index built once for a game and release serves the iPhone, Android, the website, and the simulator, and a card recognised on one is recognised on all. Apple's Vision feature print, which this app used before, runs only on Apple's systems and needs a model the simulator cannot run.

The core's rule is the same on every platform and is written once, in `core/crates/recognition`. Each printing is scored by how like the card its fingerprint is, with the code and the number counted beside the picture when they were read. A code the index holds rules out every printing with another code. A card is accepted when its best score reaches the index's threshold and leads the next printing by the index's margin. It is asked about when the best score reaches the threshold without that lead, or when the only printing that reaches it was ruled out by the code. Otherwise it is refused. Nothing is saved for a card asked about until the person answers.

The threshold, the margin, the weights, and the veto are data, not code. They travel inside the index. `riffle-index build` measures the threshold and the margin on the photos it is given, by deciding each photo against an index built without it; the core then chooses them, by the rule it decides a scan by. Of the pairs it tries, it keeps the one that accepts the fewest cards wrongly, then the most cards rightly, and, among equals, the stricter pair. The weights and the veto, and the threshold and margin of an index with one photo of each printing, are the starting values in `Sources/ScanVision/Resources/starting-numbers.json`, and the tool says when they are unmeasured.

Three limits follow from this method, and the app is built around them.

- The finish is never recognized. The person sets the finish of the cards they are about to scan, and can correct any saved copy.
- Two editions of one card with the same art are asked about every time. Nothing the method reads tells them apart reliably.
- Only the Flesh and Blood card id is read from the text. The core also takes a language, which the app does not read yet.

Two modes are in Settings, on the scan screen. "Ask which printing it is", the default, saves a card at once only when one printing clearly leads. "Save the best match" saves the best printing even when another is close, as ManaBox's quick mode does; it is wrong more often, and any copy can be corrected afterwards. Settings also limit scans to one set and one language of the loaded index; a card outside them is asked about, never saved without a question. The mode and the limits are kept with the person's other choices and laid over the session's settings for every frame.

Photos already on the phone are scanned with "Choose photos". The system's photo picker runs outside the app, so Riffle never asks for the photo library and sees only the photos chosen. Each photo counts as a tap, so the same card in two photos is two copies, and a photo the index refuses waits for the person before the next is read.

A card that stays in view is counted once. It counts again after the view has changed, or when the person taps "Scan this card now", which is how a stack of the same card is counted. The core decides when a frame counts, so every app counts a stack alike.

## Where the cards are saved

Saved cards are in the core's local database, through its Swift binding, as the Android app keeps them: one file, `saved.db`, in the app's own folder. The app links no SQLite of its own; the core's is compiled into it. A lot is a row of the database's `holdings`, with its printing, finish, condition, and times, and its quantity is the sum of the ledger transactions that name it. An accepted copy is a transaction that acquires one copy into a lot: the lot it joins, or a new one for a printing in a finish and condition that has none. A correction or a removal is a transaction that adjusts. Each scan is a row of `scans` with what the scanner decided, the method, and the lot its copy is in now. Every change is queued in the database for the service; nothing here sends it, since signing in is not built. The space the database holds is made once, in the file `space` beside it, and the person's choices for the next cards and their scan settings are in `settings.json`, which is never synced.

The folder is protected by the phone's data protection until the first unlock after a restart, and the files made in it take that protection. It is in the phone's backups, to iCloud or a computer, so the saved cards come with the person to a new phone: with no account, a backup is the only copy beside an export. It holds the cards, the ledger, and the imports, and nothing that signs in. Earlier builds kept it out of backups, and opening the store lets it back in. Each change is committed by the core before the screen shows it. A move of a copy is one transaction: its ledger transaction, which names the scan whose copy it moves, the scan's lot, and the lot it empties are written together or not at all, and so is a recorded scan with its copy. A store written before moves were one transaction may hold a move a crash cut short, so opening the store still finishes one: the scan is pointed at the lot the ledger puts its copy in, an accepted scan whose copy was never saved is saved, and a lot left with no copies is kept, so a gain made on it still names its card.

## Collection files, money, and the core's words

"Imports", in the Collection menu on the Saved tab, takes a collection file from Files: Riffle's own `collection.csv`, or one exported by ManaBox, the TCGplayer app, a TCGplayer seller's inventory, Dragon Shield, Moxfield, or Archidekt. Delver Lens has no layout of its own: its exports copy other apps' layouts, so the screen asks for its Moxfield or TCGplayer preset. Before anything is kept, the core's `preview_import` reads the file and matches its rows as an import would, and the screen shows the layout it was read in, how many rows matched, fit several cards, matched nothing, could not be read, or are of another game, how many copies it adds, how many rows of no copies it leaves out, what in the file it did not read, and why it would refuse the file, such as one imported already. Importing keeps the import, each row's outcome, and the copies of the rows matched, together, as rows of `imports`, `import_rows`, and the ledger. Each import can be run again, which matches the rows that fit several cards or none against the index in use, or undone, which takes back every copy it added; the core refuses an undo when some of those copies were sold or moved since.

A price in a file is kept as what one copy cost only when its currency is known: ManaBox names it, Dragon Shield's is US dollars, and the TCGplayer files give market prices, which are never a cost. Moxfield and Archidekt files do not say, so for those the screen asks for the currency, filled in with the phone's region's, or US dollars where the region has none; left empty, the copies are imported with no cost.

A row whose name fits several cards, such as a Flesh and Blood card in three pitches, waits for the person to choose: the menu lists each card it fits, as each of its printings the index holds, and the core's `settle_import_row` adds its copies as the one chosen, so that undoing the import takes them back. A row whose set and number several printings of one card share is matched to the card, and its copies are kept as the file gives them, and the row says so and offers those printings in a menu. The core's `settle_import_row` moves the row's copies to the printing chosen, with the card's pitch, by a transaction that names the import, so the printing can be chosen again to correct it and undoing the import takes the copies back from wherever they are.

The phone's only catalog is the loaded index's `printings.json`, which names each printing's card. The core builds its search index of them (`SearchIndex.fromPrintings`) once for each index, and a file's rows are matched against it. Without a loaded index, nothing can be imported.

"Bought or sold", on each lot, adds copies bought or takes copies sold on a day, with the price, in all, when the person knows it. The core's `count_copies` writes it as one ledger transaction, the money on the lot's line and the same money the other way on the account `cash`, and its `move_copies` writes a correction, which states no money. "Gains and losses", in the Collection menu, shows what the core's `collection_gains` works out from the ledger: each sale's copies, by the lot they were acquired into and the card it holds, with cost, proceeds, gain, and whether they were held more than a year, and the totals of each year, currency, and holding period. Copies leave a lot oldest first unless a sale names the purchase they came from; the screen says so, says that other countries may count differently, and says, under the figures, that they are not tax advice, in the website's words. A sale of copies whose cost is not known has no gain. Where a transaction states its money in the space's home currency as well, the core counts that. Amounts are shown to their currency's places, rounded half to even, as the core rounds.

When the core refuses something, the alert says what happened in the app's words and, below, why in the core's own words, which the core's `message` gives in the app's language, or in English where the core has none in it, so every app and the website say it alike.

## The icon

Every app's icons and the iOS colour sets (Brand, AccentColor, and LaunchBackground) are drawn by `uv run scripts/brand/icons.py`, run from the repository's root, from the mark in `web/static/favicon.svg`.

## Formatting

```sh
swift format lint -r Sources Tests App scripts Package.swift
```

## What is met, and what still needs a phone, photos, or TestFlight

The work follows two roadmap rows, `scan-first-build` and `scan-bet-build`. "Tested" below means a test in `swift test` checks it on a Mac. The interface tests first ran on 2026-12-07, in the iOS 27.2 simulator on an iPhone 17 and an iPad Air 11-inch (M4), and pass on both. The app has not yet been run on an iPhone.

### `scan-first-build`

| Clause | State |
|---|---|
| The build installs from TestFlight on a phone that is not the owner's. | Needs TestFlight: a signing team, an upload, and a tester. The project is ready to archive once the team is set. |
| Of a named test set, several cards are identified without a prompt, one card with an ambiguous printing is asked about, and one card outside the index is refused. | Tested on drawn stand-in cards: three are accepted, the card in two editions is asked about with both editions offered, and the card outside the index is refused. On real cards it needs the owner's photos and a phone. |
| No scan is saved without being accepted or corrected. | Tested. The store saves a copy only for an accepted scan or one a person has placed, and it rejects an acceptance that names no printing. |
| After the app is closed and reopened, the saved scans are all still there. | Tested by closing the store and opening it again from the same folder, and by an interface test that closes and relaunches the app in the simulator. Needs a phone to confirm. |
| `collection.csv` matches the contract and the app's saved lots, and `scan-trace.csv` holds one row per scan. | Tested, byte for byte against the fixtures, and against the store's contents. |

### `scan-bet-build`

| Clause | State |
|---|---|
| Whatever recognition exists runs in the build, and the build asks wherever it is unsure. | Built and tested on drawn cards. No recognition method has been proven on real cards; this one is the core's perceptual hash, which every platform shares, and its accuracy on real cards is unmeasured. Needs the owner's photos, then a phone. |
| Any saved scan's printing or finish can be corrected, in two taps or fewer. | Built. The finish and the condition take two taps: open the menu, choose the value. The printing takes two taps when the right printing is in the index under the same card identifier or name; any other printing has to be typed, which takes more. The logic is tested, and the tap count by an interface test in the simulator. Needs a phone to confirm. |
| Saved scans survive closing and reopening the app, and a phone restart. | Closing and reopening is tested, as above. The store is written for a restart: each change reaches the disk before it is shown, and the file can be opened after the first unlock. A restart itself needs a phone. |
| `collection.csv` matches the app's saved lots exactly, and `scan-trace.csv` records every scan's decision before correction. | Tested. |
| Which cuts were made is written down. | None of the three allowed cuts was made in the code. Restart survival and the two-tap target are built, and both remain to be confirmed on a phone. |

### What needs a phone

- The camera: its permission prompt, its preview, the outline, focus, how fast frames are read, and the message shown while the system has taken it away (another app beside Riffle, a call, or heat).
- The sound, the haptic tap, and the spoken announcement when a card is saved, asked about, or refused.
- A pass by hand with VoiceOver through every screen. The automated audit and the layout at the largest text size are checked in the simulator.
- The share sheet handing over the two files.
- "Load index" and "Imports" reading a file from the Files app, and "Choose photos" reading photos from the library.
- A restart of the phone with cards saved.
- Every screen at the iPad's sizes in both orientations and in Split View, and the camera turning with the screen. The interface tests pass on an iPad simulator in portrait.

### What needs the owner's photos

- An index of real cards, and so every measure of how well the method recognizes them.
- Measured thresholds. Until then the scanner asks more than it should or accepts more than it should, and nothing here says which.

### What is not built

- A way to compare an export with a physical stack of cards. That comparison is made by a person.
- A card held sideways or upside down is not turned upright before it is read.
- A foil finish is not detected or hinted at.
- A correction made from a lot's row moves one copy at a time, the newest in the lot.
- Passkey and passphrase unlock are not built: the app has no account.

## Licence

The app is free software under the GNU Affero General Public License, version 3 or any later version ([LICENSE](../LICENSE)). [COPYING.stores](../COPYING.stores) adds the permission, under section 7 of that licence, to distribute it through Apple's App Store.
