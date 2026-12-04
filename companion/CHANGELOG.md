# Changelog

All notable changes to the desktop companion, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). The companion is versioned apart from the rest of the repository and is released under `companion/v*` tags.

Work in progress goes under **Unreleased** and moves into a version heading at release time.

## [Unreleased]

### Added
- `riffle-companion`: the companion without a window. It follows a game client's log as the client writes it, through rotation, truncation, and the client restarting; reads it with the core's reader; and keeps the person's matches, decks, drafts, rank readings, client counters, and collection readings in the core's local database, each once however often the log is read. It gives win rates overall, by deck, and by going first or second, each with its count and a 95 % Wilson interval from the engine runner's function; every draft pick in order; and the collection's completion set by set against a catalog file when one is present.
- Where each client's log is, per system, as documented defaults the person can replace with a named path; the companion never searches for a log.
- `permissions.json`, built into the program: what each client's publisher allows. Whatever it does not say is forbidden. As shipped, Arena's log may be read, and nothing may be shown during play or sent.
- The overlay's contents: during a game, the person's own deck with the exact chance of having drawn each card by now and the cards the opponent has revealed; during a draft, the pack and the picks. It appears only where the client's permissions allow it, and tournament mode or an event the permissions name hides it.
- Sharing finished matches, off until the person turns it on, and only where the publisher allows it and a service is given. Matches that could not be sent wait and are sent later; turning sharing off drops them. The program gives no service, so it sends nothing.
- `riffle-companion-app`, the program `riffle-companion`: a Tauri 2 window with an ordinary window for the record, matches, drafts, collection, ranks, and privacy, and an always-on-top, see-through, click-through overlay window. Its pages are Svelte and TypeScript with no third-party script or remote asset, held to a content security policy that lets them reach only the program, and each window is allowed only the commands it needs.
- `--window-proof`, which shows the overlay with made-up cards and prints what the system says about each window, and the example `write_log`, which writes a made-up session into a log in Arena's format.
- `README.md`: building, running, where each log is, the privacy rules, and the window proof's results on macOS with the steps for Windows, Linux under X11 and Wayland, and the Steam Deck's game mode.

### Changed
- The Wilson interval comes from the core's mathematics, and the companion no longer depends on the engine's runner.
