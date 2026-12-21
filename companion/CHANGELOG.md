# Changelog

All notable changes to the desktop companion, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). The companion is versioned apart from the rest of the repository and is released under `companion/v*` tags.

Work in progress goes under **Unreleased** and moves into a version heading at release time.

## [Unreleased]

### Added
- `riffle-companion`: the companion without a window. It follows a game client's log as the client writes it, through rotation, truncation, and the client restarting; reads it with the core's reader; and holds the person's matches, decks, drafts, rank readings, client counters, and collection readings in the core's local database in memory, each once however often the log is read. It gives win rates overall, by deck, and by going first or second, each with its count and a 95 % Wilson interval from the engine runner's function; every draft pick in order; and the collection's completion set by set against a catalog file when one is present.
- Where each client's log is, per system, as documented defaults the person can replace with a named path; the companion never searches for a log.
- `permissions.json`, built into the program: what each client's publisher allows. Whatever it does not say is forbidden. As shipped, Arena's log may be read, and nothing may be shown during play or sent.
- The overlay's contents: during a game, the person's own deck with the exact chance of having drawn each card by now and the cards the opponent has revealed; during a draft, the pack and the picks. It appears only where the client's permissions allow it, and tournament mode or an event the permissions name hides it.
- Sharing finished matches, off until the person turns it on, and only where the publisher allows it and a service is given. Matches that could not be sent wait and are sent later; turning sharing off drops them. The program gives no service, so it sends nothing.
- `riffle-companion-app`, the program `riffle-companion`: a Tauri 2 window with an ordinary window for the record, matches, drafts, collection, ranks, and privacy, and an always-on-top, see-through, click-through overlay window. Its pages are Svelte and TypeScript with no third-party script or remote asset, held to a content security policy that lets them reach only the program, and each window is allowed only the commands it needs.
- `--window-proof`, which shows the overlay with made-up cards and prints what the system says about each window, and the example `write_log`, which writes a made-up session into a log in Arena's format.
- `README.md`: building, running, where each log is, the privacy rules, and the window proof's results on macOS with the steps for Windows, Linux under X11 and Wayland, and the Steam Deck's game mode.
- How the reader stands with each client version, from `versions.json`, built into the program: working, degraded, or broken where it has been checked against sample logs of the version, and unverified where it has not. The window says which, and while a version is unverified the companion holds the logs it read of it in memory, after the client moves them aside too, and offers them to download.
- Cards: each card of the person's decks with the games it was in the deck for and the share won, with its interval.
- Mulligans: games won after keeping the first hand, one mulligan, and two or more, in all and by going first or second.
- Sessions: each sitting with its record, games, and longest runs of wins and losses, and the run the latest ended on.
- Draft review: each pack that came back round, with what wheeled and what the other drafters took in between.
- Crafting: for each deck the person puts in `wanted/arena/` as Arena's export text, the copies still missing by rarity against the wildcards held, whether they are enough, and the missing cards wanted by the most lists. A catalog card may now give its `rarity`.
- A guess at the rest of the opponent's deck from the cards earlier opponents showed, for the overlay, only where a client's permissions allow it with `live.opponent_guess`.
- A button that downloads the matches read, with their win rates, as JSON, to a file the person chooses.
- The browser tests also run in WebKit, the engine of the web views on macOS and Linux.
- The interval pictures take the text's colour when the system forces its own colours.
- Installers for every system (a dmg for macOS, an NSIS installer for Windows, and a deb and an AppImage for Linux) and a Flatpak manifest in `companion/flatpak/`.
- Signed automatic updates, checked when the companion starts and every six hours and installed when it quits; they stay off until the release key is set.
- A second launch brings the running window to the front instead of opening another copy.
- The window reopens at its last size and place, and has native menus on each system, with About, Settings, editing, and zoom.
- A failure while reading the logs is shown in the window, and a crash in the log reader no longer stops the companion from answering the window.

### Changed
- The Wilson interval comes from the core's mathematics, and the companion no longer depends on the engine's runner.
- Signed out, the companion saves none of the person's games: it holds them in memory while it runs and writes no `history.sqlite`. The files it writes are its own: `settings.json`, and the window's size and place in `window-state.json`.
- When it starts, the companion removes the `history.sqlite` in which earlier versions kept the person's games unencrypted, overwriting its contents first, or removing it and its journals as they are when it cannot be opened, so that a stale file never stops the companion from starting; and it removes any download an earlier version left staged in the program's cache folder.
- A download is written only where the person chooses: the program holds it in memory until the person answers where to save it. The program writes the held logs of an unchecked client version itself, so the client's own lines no longer pass through the page. The web view no longer stages a download in the program's cache folder, and saves none itself.
- The core's local database keeps its temporary work, such as a large sort, in memory, so the games held in memory never reach a temporary file.
- On Linux and macOS the program, and on Linux the web view processes it starts, make no core dump, which would hold the games kept in memory.
- On Windows the program keeps its heap, where the games are held, out of what Windows Error Reporting collects, and removes the crash dumps the web view's processes write, when it starts and each time one of them fails. The README says what this leaves out of the program's hands.
- On Windows, a log its client moved aside and began again within a few seconds is read from the top. It was told from the old one by when it was made, which Windows carries over to a new file of the same name; it is now told by the file's number, as on Linux and macOS.
- Signed out, the Matches section says the matches are not saved, whether or not any has been read.
- `settings.json` is written whole or not at all, through a file beside it that then takes its place, so a crash while saving can no longer leave a file that stops the companion from starting.
