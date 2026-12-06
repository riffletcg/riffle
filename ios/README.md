# Riffle scanner for iPhone and iPad

A test build of a card scanner for Flesh and Blood, for iPhone and iPad. A person holds a card in front of the camera. The scanner saves a card it is sure of, asks which printing it is when it is not sure, and refuses a card its index does not hold. Everything is saved on the phone. There is no account, no photo is kept, and the app has no code that can open a network connection. The person takes the list out as `collection.csv` through the share sheet, and, only when they choose it, `scan-trace.csv` beside it.

The two exported files are specified in [`contracts/collection-csv-v0.md`](contracts/collection-csv-v0.md).

## What is here

| Path | What it holds |
|---|---|
| `Package.swift` | The Swift package `RiffleScan`. Its one dependency is the core's Swift binding, `RiffleCore`, in `../core/bindings/swift`. |
| `Sources/ScanCore` | All logic that needs no camera: lots and scans, the store on the phone, the two CSV writers, version 7 UUIDs, times, the stack counter, the recognition index in the core's format, the reading of a printing's code and number from its text, the measuring of an index's threshold and margin, and the scan session the screens show. |
| `Sources/ScanVision` | The recognition method, built on Apple's Vision framework, and the builder of its index. |
| `Sources/riffle-index` | The command-line tool that builds an index from a folder of labelled photos and scores photos against one. |
| `Tests` | The package's tests, and `ScanFixtures`, the drawn stand-in cards the tests scan. No real card or real art is in this repository. |
| `App/Riffle.xcodeproj` | The Xcode project, written by hand. No tool generates it. Its groups follow the folders on disk, so a file added to `App/Riffle` joins the app without an edit to the project. |
| `App/Riffle` | The app target: the screens, the camera, and nothing else. |
| `App/RiffleUITests` | Interface tests for the flows that need no camera. |
| `contracts` | The contract for the two exported files and its fixtures. |
| `scripts` | The check that a built app can open no connection, and the script that draws the icon. |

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

This runs 82 tests on the Mac. They need no phone, no simulator, and no photos: the cards they scan are drawn in code. The first run can take half a minute longer than later ones, while the Vision framework loads its model.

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

## Build the recognition index from photos

The scanner recognizes only the printings in its index. An index is two files: `recognition.index`, the core's index of fingerprints and of what is printed on each card (`core/contracts/recognition/index.md`), and `printings.json`, each printing's name and labels by the product id the index names it by. Neither holds a picture.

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

The app also reads a printings file as the platform's build writes one beside each game's index, for Magic as well as Flesh and Blood. A Magic printing has no card id and no edition, and Flesh and Blood's normal art, which the platform writes as `none`, is read as no art variation. Each printing takes the game its index names, and `collection.csv` gives that game. An index is used only when its fingerprints were made by this app's method, so an index the platform makes today, by `exact-bytes-1`, is refused until the two share a method.

## Run the interface tests in a simulator

The interface tests launch the app in an iOS simulator, hand it drawn frames in place of the camera through the same path the camera's frames take, and check the first-run screen, the empty states, hand entry, the question, the refusal, the two-tap corrections, the export menu, and that saved cards are still there after the app is closed and reopened.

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

The recognition method is named `vision-featureprint2-int8-1`. An index records the method its fingerprints were made by, the app refuses an index made by another, and the name is written in every row of the scan trace. For each frame the app does four things.

1. It looks for the card's outline and flattens the card to a straight-on picture. A frame with no card in it is not a scan.
2. It takes a fingerprint of the picture with Vision's image feature print, revision 2: 768 numbers, scaled so the largest is 127 and rounded to signed bytes, which the core compares by their cosine.
3. It reads the text on the card, and the core takes from it the card id printed in the footer, such as `WTR001`, as a set code and a number.
4. It hands the fingerprint, the code, and the number to the core, which decides against the index.

The core's rule is the same on every platform and is written once, in `core/crates/recognition`. Each printing is scored by how like the card its fingerprint is, with the code and the number counted beside the picture when they were read. A code the index holds rules out every printing with another code. A card is accepted when its best score reaches the index's threshold and leads the next printing by the index's margin. It is asked about when the best score reaches the threshold without that lead, or when the only printing that reaches it was ruled out by the code. Otherwise it is refused. Nothing is saved for a card asked about until the person answers.

The threshold, the margin, the weights, and the veto are data, not code. They travel inside the index. `riffle-index build` measures the threshold and the margin on the photos it is given, by deciding each photo against an index built without it; the core then chooses them, by the rule it decides a scan by. Of the pairs it tries, it keeps the one that accepts the fewest cards wrongly, then the most cards rightly, and, among equals, the stricter pair. The weights and the veto, and the threshold and margin of an index with one photo of each printing, are the starting values in `Sources/ScanVision/Resources/starting-numbers.json`, and the tool says when they are unmeasured.

Three limits follow from this method, and the app is built around them.

- The finish is never recognized. The person sets the finish of the cards they are about to scan, and can correct any saved copy.
- Two editions of one card with the same art are asked about every time. Nothing the method reads tells them apart reliably.
- Only the Flesh and Blood card id is read from the text. The core also takes a language, which the app does not read yet.

A card that stays in view is counted once. It counts again after the view has changed, or when the person taps "Scan this card now", which is how a stack of the same card is counted. The core decides when a frame counts, so every app counts a stack alike.

## Where the cards are saved

Saved cards are in the core's local database, through its Swift binding, as the Android app keeps them: one file, `saved.db`, in the app's own folder. The app links no SQLite of its own; the core's is compiled into it. A lot is a row of the database's `holdings`, with its printing, finish, condition, and times, and its quantity is the sum of the ledger transactions that name it. An accepted copy is a transaction that acquires one copy into a lot: the lot it joins, or a new one for a printing in a finish and condition that has none. A correction or a removal is a transaction that adjusts. Each scan is a row of `scans` with what the scanner decided, the method, and the lot its copy is in now. Every change is queued in the database for the service; nothing here sends it, since signing in is not built. The space the database holds is made once, in the file `space` beside it, and the person's choices for the next cards are in `settings.json`, which is never synced.

The folder is protected by the phone's data protection until the first unlock after a restart, and the files made in it take that protection. It is excluded from device backups, so the list leaves the phone only through Export; a person who erases or replaces the phone must export first. Each change is committed by the core before the screen shows it. A move of a copy is one transaction: its ledger transaction, which names the scan whose copy it moves, the scan's lot, and the lot it empties are written together or not at all, and so is a recorded scan with its copy. A store written before moves were one transaction may hold a move a crash cut short, so opening the store still finishes one: the scan is pointed at the lot the ledger puts its copy in, an accepted scan whose copy was never saved is saved, and an emptied lot is deleted.

## The icon

`App/Riffle/Assets.xcassets/AppIcon.appiconset/icon.png` is drawn by a script: three white arches on purple. It is a stand-in until there is finished artwork. To draw it again:

```sh
swift scripts/draw-icon.swift App/Riffle/Assets.xcassets/AppIcon.appiconset/icon.png
```

## Formatting

```sh
swift format lint -r Sources Tests App scripts Package.swift
```

## What is met, and what still needs a phone, photos, or TestFlight

The work follows two roadmap rows, `scan-first-build` and `scan-bet-build`. "Tested" below means a test in `swift test` checks it on a Mac. The app has been built for iOS but has not yet been run on an iPhone or in an iOS simulator, and the interface tests have been compiled but not yet run. The screens have been seen only in a Mac build of the same code, fed drawn frames.

### `scan-first-build`

| Clause | State |
|---|---|
| The build installs from TestFlight on a phone that is not the owner's. | Needs TestFlight: a signing team, an upload, and a tester. The project is ready to archive once the team is set. |
| Of a named test set, several cards are identified without a prompt, one card with an ambiguous printing is asked about, and one card outside the index is refused. | Tested on drawn stand-in cards: three are accepted, the card in two editions is asked about with both editions offered, and the card outside the index is refused. On real cards it needs the owner's photos and a phone. |
| No scan is saved without being accepted or corrected. | Tested. The store saves a copy only for an accepted scan or one a person has placed, and it rejects an acceptance that names no printing. |
| After the app is closed and reopened, the saved scans are all still there. | Tested by closing the store and opening it again from the same folder. The interface test that relaunches the app has not been run. Needs a phone to confirm. |
| `collection.csv` matches the contract and the app's saved lots, and `scan-trace.csv` holds one row per scan. | Tested, byte for byte against the fixtures, and against the store's contents. |

### `scan-bet-build`

| Clause | State |
|---|---|
| Whatever recognition exists runs in the build, and the build asks wherever it is unsure. | Built and tested on drawn cards. No recognition method has been proven on real cards, so this one is the simplest that Apple's frameworks allow, and its accuracy on real cards is unmeasured. Needs the owner's photos, then a phone. |
| Any saved scan's printing or finish can be corrected, in two taps or fewer. | Built. The finish and the condition take two taps: open the menu, choose the value. The printing takes two taps when the right printing is in the index under the same card identifier or name; any other printing has to be typed, which takes more. The logic is tested; the tap count is checked by an interface test that has not been run. Needs a phone to confirm. |
| Saved scans survive closing and reopening the app, and a phone restart. | Closing and reopening is tested, as above. The store is written for a restart: each change reaches the disk before it is shown, and the file can be opened after the first unlock. A restart itself needs a phone. |
| `collection.csv` matches the app's saved lots exactly, and `scan-trace.csv` records every scan's decision before correction. | Tested. |
| Which cuts were made is written down. | None of the three allowed cuts was made in the code. Restart survival and the two-tap target are built, and both remain to be confirmed on a phone. |

### What needs a phone

- The camera: its permission prompt, its preview, the outline, focus, and how fast frames are read.
- The sound, the haptic tap, and the spoken announcement when a card is saved, asked about, or refused.
- VoiceOver through every screen, and the layout at the largest Dynamic Type sizes.
- The share sheet handing over the two files.
- "Load index" reading a file from the Files app.
- A restart of the phone with cards saved.
- Whether an index built on a Mac scores the same on an iPhone. The feature print is the same named revision on both, but the two have not been compared.
- Every screen at the iPad's sizes, in both orientations and in Split View, and the camera turning with the screen. The layouts have been compiled for an iPad and not seen on one.

### What needs the owner's photos

- An index of real cards, and so every measure of how well the method recognizes them.
- Measured thresholds. Until then the scanner asks more than it should or accepts more than it should, and nothing here says which.

### What is not built

- A way to compare an export with a physical stack of cards. That comparison is made by a person.
- A card held sideways or upside down is not turned upright before it is read.
- A foil finish is not detected or hinted at.
- A correction made from a lot's row moves one copy at a time, the newest in the lot.
