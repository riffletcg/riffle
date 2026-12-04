# Changelog

All notable changes to the Android app, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). Work in progress goes under **Unreleased** and moves into a version heading when a build is sent to testers.

## [Unreleased]

Version 0.1.0 (version code 1). The scan flow is tested on a computer. The app has not been compiled, since no Android SDK is installed where it was written, and nothing has run on a phone or an emulator.

### Added

- The scan flow, in the `scan` module: a picture is fingerprinted by the method its recognition index names, its printed set code, number, and language are read from its text, and the core decides through its Kotlin binding whether to accept, ask, or refuse. It works for any game's index, Flesh and Blood's and Magic's among them.
- Saved cards in the core's local database: an accepted copy is a ledger transaction into a lot, a correction or a removal adjusts, every scan is recorded with what the scanner decided, and every change is queued for the service.
- The app: a camera screen with CameraX that takes one picture per scan, the system's photo picker, ML Kit's text reader, the question when the scanner is unsure, the Saved tab with corrections in two taps, and loading an index's two files.
- `exact-bytes-1`, the platform's fingerprint method, as the one method this build fingerprints by.
- `scripts/build-core`, which builds the core for arm64-v8a and x86_64 with the NDK.
- An instrumented test that scans a picture on a phone and finds the copy in the core's database there.

### Changed
- Printed text and the `exact-bytes-1` fingerprint are the core's (`readPhoto`); the app's own copies are removed.
- A move of a copy, a correction or a removal, is one transaction through the core's `sync_apply_all`: the ledger transaction, the scan's lot, and the lot it empties are written together or not at all.
