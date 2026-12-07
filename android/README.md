# Riffle for Android

The Android app, in Kotlin with Jetpack Compose and CameraX. It has the iPhone app's scan flow: a picture of a card is fingerprinted by the method its recognition index names, the text on it is read on the phone, the core decides, the app asks which printing a card is when the core is unsure, and every accepted copy is saved in the core's local database.

## State

The scan flow is built and tested on a computer. The app's screens and camera are written and have never been compiled, because this repository's tooling has not been given an Android SDK, whose licence only its owner can accept. Nothing here has run on a phone or an emulator.

| Part | Where | State |
|---|---|---|
| The scan flow | `scan/` | Built, with 24 tests that run on the JVM against the core built for the computer. |
| The app | `app/` | Written; never compiled. Its build resolves every dependency. |
| The instrumented test | `app/src/androidTest` | Written; never compiled or run. |
| The core for Android | `scripts/build-core` | Written; never run, since it needs the NDK. |

## What is here

| Path | What it holds |
|---|---|
| `scan/` | Everything that needs no Android: the methods a picture is fingerprinted by, the reading of a printing's code, number, and language from a card's text, the recognition index, the saved cards over the core's local database, and the scan session the screens show. |
| `app/` | The app: the screens, the camera, the photo picker, and ML Kit's text reader. |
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

The tests build small recognition indexes through the core, scan pictures against them, and save the copies in a real local database. The core reads the set code and number from a card's printed text, by the same rule on every platform, and its own tests run the shared vectors in `../core/contracts/recognition/printed-text.jsonl`.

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

## Run the instrumented test

Make an emulator, start it, and run the test on it:

```sh
avdmanager create avd --name riffle --package "system-images;android-36;google_apis;arm64-v8a"
"$ANDROID_HOME/emulator/emulator" -avd riffle &
./gradlew :app:connectedDebugAndroidTest
```

The test builds an index through the core built for Android, scans a picture the index holds, and checks that the copy is in the core's database on the phone, and still there when the database is opened again.

## The recognition index

An index is two files, as the iPhone app has them: `recognition.index`, the core's index of fingerprints and of what is printed on each card (`../core/contracts/recognition/index.md`), and `printings.json`, each printing's name and labels by its product id. Put them in `app/src/main/assets/recognition/` to build them into the app, or choose both with "Load index" on the Saved tab. A loaded index is used in place of a built-in one. With no index, nothing can be scanned.

The index names the method its fingerprints were made by, in `model_version`, and the core fingerprints a picture by that method or not at all, so every platform reads a picture alike. The core has one method, `exact-bytes-1`, the one the platform builds its indexes with until a method is proven on photographs: the SHA-256 of the picture's file. It recognises a picture the index was made from and no photograph of a card, so a photo taken with the camera is refused. An index made by a method the core lacks, such as the iPhone app's `vision-featureprint2-int8-1`, which needs Apple's Vision, loads, and every scan says the method is missing.

## How the scanner decides

Each picture is one scan, taken with "Scan this card" or chosen with "Choose photos" through the system's photo picker, which needs no permission to the person's photos. The person decides when a copy counts, as a tap does on the iPhone.

For each picture the app fingerprints the picture's file by the index's method, reads its text with ML Kit on the phone, takes a set code, a number, and a language from the text, and hands them to the core. The core's rule, written once in `core/crates/recognition`, accepts, asks, or refuses. An accepted card is saved at once. A card asked about shows the printings it might be, and nothing is saved until the person chooses one or leaves it out. A refused card can be chosen by hand from the index's printings.

## Where the cards are saved

In the core's local database, in the app's no-backup folder. An accepted copy is a ledger transaction that acquires one copy into a lot: the lot it joins, or a new one for a product in a finish and condition that has none. A correction or a removal is a transaction that adjusts. Each scan is a row with what the scanner decided, the method, and the lot its copy is in now. A move of a copy is one transaction: its ledger transaction, the scan's lot, and the lot it empties are written together or not at all. Every change is queued for the service; nothing here sends it, since signing in and the service's side of sync are not built.

## What is not built

- A fingerprint method that recognises a photograph, and so recognition from the camera. No method is proven yet, and none is shared by both phones and the platform.
- Scanning frame by frame with the iPhone's stack counter. With no method that reads a photograph, each picture is a scan.
- Signing in, and sending the queued changes to the service.
- `collection.csv` and `scan-trace.csv`, which the iPhone app exports.
- The text in the screens is in the code, not in string resources, so it is not translated.
