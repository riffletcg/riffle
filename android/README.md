# Riffle for Android

The Android app, in Kotlin with Jetpack Compose and CameraX. It has the iPhone app's scan flow: a picture of a card is fingerprinted by the method its recognition index names, the text on it is read on the phone, the core decides, the app asks which printing a card is when the core is unsure, and every accepted copy is saved in the core's local database.

## State

The scan flow is built and tested on a computer. The app's screens and camera are written and have never been compiled, because this repository's tooling has not been given an Android SDK, whose licence only its owner can accept. Nothing here has run on a phone or an emulator.

| Part | Where | State |
|---|---|---|
| The scan flow | `scan/` | Built, with tests that run on the JVM against the core built for the computer. |
| The check that the app's code holds no words for people | `build.gradle.kts`, `checkStrings` | Built and run; it needs no SDK. |
| The app | `app/` | Written; never compiled. Its build resolves every dependency. |
| The instrumented tests | `app/src/androidTest` | Written; never compiled or run. |
| The core for Android | `scripts/build-core` | Written; never run, since it needs the NDK. |

A phone that ran an earlier development build keeps that build's database, which this build reads as `scan.row_unreadable`. Clear the app's data once (Settings, Apps, Riffle, Storage, Clear storage) before installing this one.

## What is here

| Path | What it holds |
|---|---|
| `scan/` | Everything that needs no Android: the methods a picture is fingerprinted by, the card finder, the reading of a printing's code, number, and language from a card's text, the recognition index and its catalog, the saved cards over the core's local database, their imports and money, and the scan session the screens show. |
| `app/` | The app: the screens, the camera, the photo picker, ML Kit's text reader, the export, and the settings. |
| `app/src/main/res/values/strings.xml` | Every word the app shows a person, in English, ready for translation. |
| `scripts/build-core` | Builds the core for the phones the app runs on, into `app/src/main/jniLibs`. |
| `gradle/libs.versions.toml` | Every dependency's version. |

`scan` depends on the core's Kotlin binding in `../core/bindings/kotlin`, which Gradle builds as part of this build.

## What you need

- A Java Development Kit 21, named by `JAVA_HOME`. With Homebrew: `brew install openjdk@21`, then `JAVA_HOME=$(brew --prefix openjdk@21)/libexec/openjdk.jdk/Contents/Home`.
- Rust at the version in `../rust-toolchain.toml`.
- For the app only: the Android SDK, with its platform, build tools, and NDK, as below.

Gradle comes with the wrapper, `./gradlew`. Every Gradle command below is run from this `android` folder.

## Test the scan flow on a computer

From the repository's root, generate the Kotlin binding once, and again whenever the core changes:

```sh
core/bindings/generate kotlin
```

Then, from this folder:

```sh
./gradlew :scan:test
```

The tests build small recognition indexes through the core, scan pictures against them, and save the copies in a real local database. They also import collection files, run an import again, undo one, choose the card of a row whose name fits several, correct the printing of a matched row whose set and number fit several, keep a Moxfield file's prices as a cost only in the currency the person names, write the money of a price into the ledger, and read the gains back. The core reads the set code and number from a card's printed text, by the same rule on every platform, and its own tests run the shared vectors in `../core/contracts/recognition/printed-text.jsonl`.

## Build the app

The app needs the Android SDK. Accepting its licence is the SDK owner's decision, so these steps are run by a person. With the command-line tools from Homebrew (`brew install --cask android-commandlinetools`):

```sh
sdkmanager --licenses
sdkmanager "platform-tools" "platforms;android-37.2" "build-tools;37.0.0" "ndk;30.0.16248370" "emulator" "system-images;android-36;google_apis;arm64-v8a"
```

Then name the SDK, build the core for Android, and build the app:

```sh
export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
cargo install cargo-ndk
rustup target add aarch64-linux-android x86_64-linux-android
scripts/build-core
./gradlew :app:assembleDebug
```

Without `ANDROID_HOME` or an `sdk.dir` in `local.properties`, the build leaves the app out and builds only `scan`.

The checks a build must pass, each one command:

```sh
./gradlew checkStrings
./gradlew :app:lintDebug
./gradlew :app:assembleRelease
```

`checkStrings` fails when a string literal in the app's Kotlin reads as words, since text a person reads belongs in `strings.xml`; the app's build runs it first. Lint treats every warning as an error, with the accessibility and hard-coded-text checks among them (`app/lint.xml`). The release build is shrunk with R8 and left unsigned: signing it with the upload key is the owner's step.

## Run the instrumented tests

Make an emulator, start it, and run the tests on it:

```sh
avdmanager create avd --name riffle --package "system-images;android-36;google_apis;arm64-v8a"
"$ANDROID_HOME/emulator/emulator" -avd riffle &
./gradlew :app:connectedDebugAndroidTest
```

`ScanOnDeviceTest` builds an index through the core built for Android, scans a picture the index holds, and checks that the copy is in the core's database on the phone, and still there when the database is opened again.

`AppFlowTest` uses the app as a person does, with an index made by `card-dct256-1` from the drawn photo's pixels and the Accessibility Test Framework checking each screen it reaches: the first-run screen, a photo chosen through a stubbed photo picker, the question about it kept when the screen is made again (as a rotation makes it) and at a font scale of 200 %, the answer saved, the export handed to the share sheet, and the screens for copies bought or sold, imports, and gains and losses. Compose's accessibility checks need Android 14 or later, so the test is skipped on older emulators.

## The recognition index

An index is two files, as the iPhone app has them: `recognition.index`, the core's index of fingerprints and of what is printed on each card (`../core/contracts/recognition/index.md`), and `printings.json`, each printing's name and labels by its product id. Put them in `app/src/main/assets/recognition/` to build them into the app, or choose both with "Load index" in the Saved tab's menu. A loaded index is used in place of a built-in one, and "Remove the loaded index" goes back to the built-in one. With no index, nothing can be scanned, and cards are entered by hand.

The index names the method its fingerprints were made by, in `model_version`, and the core fingerprints a picture by that method or not at all, so every platform reads a picture alike. The core makes two: `card-dct256-1`, a perceptual hash of the card, which the scan module reads every camera frame by, and `exact-bytes-1`, the SHA-256 of a picture's file, which recognises only the file an index was made from. The scan module finds the card's outline itself (`scan/CardFinder.kt`), with no library, and the core flattens and fingerprints it, so an index built on the iPhone by `card-dct256-1` serves Android unchanged. The app hands the core the picture's pixels for a `card-dct256-1` index and the picture's file for an `exact-bytes-1` one.

No index is built into the app yet. The platform's indexes, which would go there, are still made by `exact-bytes-1` and so recognise no photograph; the one built into the app waits until it can be made by `card-dct256-1` from photographs of the cards (`riffle-index build <photos> <folder> card-dct256-1` on a Mac). An index made by a method the core lacks, such as the iPhone app's `vision-featureprint2-int8-1`, which needs Apple's Vision, loads, and every scan says the method is missing.

## How the scanner decides

Each picture is one scan, taken with "Scan this card" or chosen with "Choose photos" through the system's photo picker, which needs no permission to the person's photos. The person decides when a copy counts, as a tap does on the iPhone.

For each picture the app finds the card's outline, has the core fingerprint the card by the index's method, reads its text with ML Kit on the phone, takes a set code, a number, and a language from the text, and hands them to the core. The core's rule, written once in `core/crates/recognition`, accepts, asks, or refuses. An accepted card is saved at once. A card asked about shows the printings it might be, and nothing is saved until the person chooses one or leaves it out. A refused card can be chosen from the index's printings by searching them, or typed by hand. The search is the core's search language, so a word searches names and `set:WTR` a set. The core builds its search index of the printings once, when the recognition index loads (`Catalog`), and frees it when that index is let go.

Settings choose what happens when two printings are close (ask, or save the best match) and can limit scans to one set or one language of the loaded index; a card outside the limit is asked about. The settings, the finish and condition the next cards are saved as, and whether the first-run screen has been read are kept in the core's database with the cards, as on the iPhone.

## Export

The Saved tab's Export menu hands `collection.csv`, alone or with `scan-trace.csv`, to the system's share sheet. The core writes both files, in the same format as the iPhone app's. They are written to the app's cache and shared through its file provider, so no storage permission is needed.

## Collection files and money

"Imports", in the Saved tab's menu, takes a collection file chosen from the phone: Riffle's own `collection.csv`, or one exported by ManaBox, the TCGplayer app, a TCGplayer seller's inventory, Dragon Shield, Moxfield, or Archidekt. The core reads the file and matches its rows against the loaded index's printings before anything is kept, and the screen shows how many rows matched, fit several cards, matched nothing, could not be read, or are of another game, and how many copies importing adds. Delver Lens has no layout of its own: the screen asks for its export with the Moxfield or TCGplayer preset. Moxfield and Archidekt files give prices without a currency, so for them the core warns and the screen asks for one, filled in with the phone's region's currency (US dollars where the region has none); a price is kept as a copy's cost only in the currency named, and an empty field imports the copies without a cost. Importing keeps the import, each row's outcome, and the copies of the rows matched, together. Each import can be run again, which matches the rows that fit several cards or none against the index in use, or undone, which takes back every copy it added; the core refuses an undo when some of those copies were sold or moved since. A row whose name fits several cards waits for the person to choose one from a menu listing each card it fits as each of its printings the index holds, and the core's `settleImportRow` then settles the row and adds its copies. A row whose set and number several printings of one card share is matched to the card, and its copies are kept as the file gives them, and the row says so and offers those printings in a menu. The core moves its copies to the one chosen, with the card's pitch, by a transaction that names the import, so the printing can be chosen again to correct it and undoing the import takes the copies back. The phone's only catalog is the index's `printings.json`, with the item each printing is of; the core builds its search tables from it. Without a loaded index, nothing can be imported.

"Bought or sold", on each lot, adds copies bought or takes copies sold on a day, with the price when the person knows it. A price is written as the sync contract asks: the money on the lot's line, and the same money the other way on the account `cash`, so the transaction sums to zero in its currency. "Gains and losses", in the same menu, shows what the core's `collection_gains` works out from the ledger: each sale's copies and the holding they came from, with cost, proceeds, gain, and whether they were held more than a year (or that it is not known), and the totals of each year and currency. The screen says how the gains are worked out before them and, after them, that they are a record and not tax advice, in the website's words. Money is shown rounded half to even. A lot whose copies were all sold or moved stays in the database, so its gains can be worked out, and leaves the Saved list.

## Words, colours, and accessibility

Every word the app shows is a string resource, except the core's messages, which the core's `message` writes in the phone's language from the problem it returned, so every refusal of an import, a price, or a move is said in the core's words. The theme is Material 3 in the brand's colours, light or dark as the phone is set: the purple `#A855F7` marks the camera's outline and the first-run screen, and the colours text sits on are darker or lighter tones of it that pass WCAG 2.2's 4.5 to 1. Each scan's result is said in words in a live region, and also given by a tone and a vibration, never by colour alone. The app asks for no network permission: the manifest removes the one its libraries bring.

## Where the cards are saved

In the core's local database, in the folder `saved` of the app's files. Android's backup and device transfer copy that folder and nothing else (`res/xml/backup_rules.xml` for Android 11 and earlier, `res/xml/data_extraction_rules.xml` for 12 and later), so the cards come back with the app on a new phone; the database holds no account, so nothing in it needs keeping off a backup. A database from an earlier build, in the no-backup folder, is moved there once, the first time the app opens it. An accepted copy is a ledger transaction that acquires one copy into a lot: the lot it joins, or a new one for a product in a finish and condition that has none. A correction or a removal is a transaction that adjusts. Each scan is a row with what the scanner decided, the method, and the lot its copy is in now. A move of a copy is one transaction: its ledger transaction, the scan's lot, and the lot it empties are written together or not at all. Every change is queued for the service; nothing here sends it, since signing in and the service's side of sync are not built.

## What is not built

- The threshold and margin of `card-dct256-1` measured on real photographs (only drawn cards so far), and the card finder's accuracy on a real camera's frames.
- The built-in index made by `card-dct256-1`, which needs photographs of the cards.
- Scanning frame by frame with the iPhone's stack counter. Each tap takes one picture, and each picture is a scan.
- Signing in, and sending the queued changes to the service.
- Translations. The strings are ready for them; English is the only language.

## Licence

The app is free software under the GNU Affero General Public License, version 3 or any later version ([LICENSE](../LICENSE)). [COPYING.stores](../COPYING.stores) adds the permission, under section 7 of that licence, to distribute it through Google Play.
