# Riffle's desktop companion

The companion is a program for the computer a person plays on. It follows the log a game client writes as it runs, reads it with the core's reader for that client, holds the person's matches, decks, drafts, ranks, and collection in memory while it runs, and shows what they add up to: win rates overall, by deck, by card, by mulligans taken, by going first or second, and session by session, each with the number it was counted from and its interval; every draft pick in order, with the packs that came back round; the collection's completion, set by set, when a catalog file is present; and what the decks the person wants still take to craft. Signed out, which is the only way it runs for now, it saves none of the person's games: they are gone when it closes, unless the person downloads them. Its first client is Magic: The Gathering Arena.

This folder holds two roadmap rows, `proof-window` and `companion`. The window proof is not finished: it can only be run on macOS here, and the table under "The window proof" says what was verified and what someone on each other system must run.

## What is here

| Path | What it is |
| --- | --- |
| `crates/companion` | `riffle-companion`: everything the companion does, without a window. Following a log, holding what it reads, the analyses, the craft planner, the overlay's contents and the guess at an opponent's deck, the permissions, and the settings. Tested with `cargo test`. |
| `crates/companion/permissions.json` | What each client's publisher allows, built into the program. |
| `crates/companion/versions.json` | Each client version the reader has been checked against, and how it did, built into the program. |
| `crates/app` | `riffle-companion-app`, the program `riffle-companion`: a Tauri 2 window over the library. It opens the windows, looks at the logs once a second, and hands the pages what the library gives. |
| `ui` | The pages, in Svelte 5 and TypeScript: `index.html` for the ordinary window and `overlay.html` for the overlay. Every word is in `ui/messages/en.json`. |
| `tests` | The pages' tests: unit tests with Vitest, and browser tests with Playwright that give the pages a stand-in for the program. |

## Building and running

The toolchains are Rust from the repository's `rust-toolchain.toml`, Node 24, and pnpm. On Linux, Tauri needs WebKitGTK 4.1 and GTK 3 with their development files (on Debian and Ubuntu: `libwebkit2gtk-4.1-dev build-essential libssl-dev librsvg2-dev libxdo-dev`). On Windows it needs the WebView2 runtime, which Windows 10 and 11 include.

```sh
cd companion
pnpm install
pnpm tauri build
```

`pnpm tauri build` builds the pages and the program and bundles it, unsigned: on macOS the app is `target/release/bundle/macos/Riffle Companion.app` under the workspace's target folder. `pnpm tauri dev` runs the program against Vite's development server, so that a change to a page shows at once. `cargo build -p riffle-companion-app --features custom-protocol` builds the program alone, with the pages from `ui/dist` built into it; without the feature it loads them from the development server.

Two settings help when trying the companion without a game client:

- `RIFFLE_COMPANION_DATA=<folder>` keeps the companion's settings, and reads its catalog files and wanted lists, in that folder instead of the usual one.
- `riffle-companion --window-proof` shows the overlay with made-up cards over whatever is on screen, whatever the permissions say, and after four seconds prints one line of JSON with what the system says about each window.

`cargo run -p riffle-companion --example write_log -- <path> [seconds]` writes a made-up session into a log, one part at a time, in the format Arena writes. Point the companion at that path, or write it where the companion looks, to watch it follow a log as it grows.

## Where each client's log is

The companion reads a log at the place the client itself writes it, or at a path the person names. It never searches the computer for one. The usual places for Arena, under the person's home folder:

| System | Arena's log |
| --- | --- |
| Windows | `AppData\LocalLow\Wizards Of The Coast\MTGA\Player.log` |
| macOS | `Library/Logs/Wizards Of The Coast/MTGA/Player.log` |
| Linux and the Steam Deck | Arena has no Linux build. Under Steam's Proton the log is in the folder Steam keeps for the game (number 2141910): `.local/share/Steam/steamapps/compatdata/2141910/pfx/drive_c/users/steamuser/AppData/LocalLow/Wizards Of The Coast/MTGA/Player.log` |

A person who keeps Steam's library elsewhere, or runs the client another way, names the path in the window or in the settings file. The window says, for each client, which path it reads, whether the person named it, and whether the log is missing, too large, unreadable, or being followed.

Arena writes a full log only with its option "Detailed Logs (Plugin Support)" turned on, in its account settings. The window says when a log shows the option is off.

### Following a log

A client appends to its log while it runs and begins it again at each start, by moving the old file aside or by emptying it. The companion opens the file afresh at each look and only reads it, so it never keeps the client from moving or replacing it. A log has begun again when the file at the path is another file, is shorter than what was read, or has different first bytes; the companion then reads it from the top. Everything it keeps is kept under the client's own ids or a digest of the content, so reading the same log twice, or a match split across two logs by a restart, keeps each match once. A log larger than 256 MiB is not read, and reading never takes more than a tenth of the companion's time.

## Where the companion keeps its own files

In the folder Tauri gives each program for its data, named `com.riffletcg.companion`: `~/Library/Application Support/` on macOS, `%APPDATA%` on Windows, and `$XDG_DATA_HOME` (usually `~/.local/share/`) on Linux. The folder is the person's alone (mode 0700 where the system has modes). The companion writes one file there, and only once the person changes a setting:

- `settings.json`: the person's choices, which can also be edited by hand. A missing file means the defaults; a file that cannot be read stops the companion rather than being taken as the defaults. It is written whole or not at all: the new settings go to a file beside it, which then takes its place, so a crash part way leaves the old file as it was.

  ```json
  {
    "logs": {"arena": "/path/to/Player.log"},
    "sharing": {"matches": false},
    "tournament_mode": false
  }
  ```

It reads two more kinds of file there, when the person puts them there:

- `catalog/arena.json`: the name, set, and rarity of each of the client's card numbers, so that cards are shown by name, the collection is counted against each set, and crafting is counted by rarity. Without it, everything else works and cards are shown by number. Its form is `{"playset": 4, "release": "...", "cards": [{"card": 12345, "name": "...", "set": "...", "rarity": "rare"}]}`, where `rarity` is `basic`, `common`, `uncommon`, `rare`, or `mythic`, and may be left out.
- `wanted/arena/*.txt`: decks the person wants, each as the text Arena exports a deck as (`4 Name (SET) 123` on each line, under headings such as `Deck` and `Sideboard`).

Signed out, the person's games are saved nowhere. The companion holds them in the core's local database in memory, which keeps its temporary work, such as a large sort, in memory too, and the window offers to download them; closing the companion lets go of them. Reading the same log again after a restart finds the same games again, each once. Earlier versions kept the games unencrypted in `history.sqlite` in this folder; the companion overwrites that file's contents and removes it when it starts, or, when the file cannot be opened as a database, removes it and its journals as they are.

The program around the library keeps one more thing of its own: `window-state.json`, in the same folder, the main window's size and place, so that it opens where it was left.

A download the window offers is held in memory until the person chooses where to save it, and is written there and nowhere else; if they cancel, nothing is written. The program writes the held logs of an unchecked client version itself, so the client's own lines never pass through the page, and the web view saves no download itself. Earlier versions staged a download in the program's cache folder first, and the program removes any they left there when it starts.

The window lists every file the companion opens, and whether it writes it.

## What it shows

- **The game logs.** For each client, the log it follows and how it stands, the client's version, and how the reader stands with that version: working, degraded, or broken where it has been checked against sample logs of the version, and unverified where it has not. While a version is unverified the companion holds on to the logs it read of it, in memory, even after the client moves them aside, and the window offers them to download, so that they can be read again once the reader has been checked against that version.
- **Record.** Matches won, overall, by deck, and by going first or second. A match counts once; going first or second is a fact about each game, so those shares count games. Every share comes with its count and a 95 % interval by the Wilson score method, from the core's mathematics, and a share of nothing is shown as unknown, never as zero. Decks are ranked by the lower end of their interval.
- **Mulligans.** Games won after keeping the first hand, after one mulligan, and after two or more, in all and by going first or second.
- **Cards.** Each card of the person's decks with the games it was in the deck for and the share of them won: the games-played win rate. A log says which cards a deck held, not which were drawn, so this is not the win rate when drawn.
- **Sessions.** Each sitting (matches each begun within two hours of the one before), newest first, with its record, its games, and its longest runs of wins and losses, and the run the latest sitting ended on.
- **Matches.** Every match read, newest first, with its event, games, and result, and a button that downloads them with the win rates as JSON.
- **Drafts.** Every pick in order: the pack, what was shown, and what was taken. A pack that came back round is found by its cards, with what came back and what the others took in between.
- **Collection.** The latest reading: cards and copies held and, with a catalog, each set's completion against a playset of each card.
- **Ranks.** Each reading of each ladder.
- **Crafting.** For each wanted list, the copies still missing, counted at each card's cheapest rarity against the wildcards the client's counters hold, and whether they are enough to finish it; and the missing cards wanted by the most lists. Any printing of a card counts toward it, and basic lands cost nothing.

Charts use one colour, the brand's purple, and only as a mark beside the numbers they draw; every chart has the same numbers in its table and a text description.

### The overlay

The overlay is a separate window that sits over the game: always on top, see-through, and never in the way of a click. It shows only what the game has already shown the person: during a game, their own deck with the chance of having drawn each card by now (the core's exact hypergeometric chance, the same as the draw calculator's) and the cards the opponent has revealed; during a draft, the pack in front of them and what they have taken.

Where a client's permissions also allow it (`live.opponent_guess`), the overlay adds a guess at the rest of the opponent's deck: among the opponents met earlier in this run of the companion who showed any card this one has shown, how many showed each card this one has not. Riot forbids this for Legends of Runeterra, so its permissions would never allow it.

Whether it may appear is the publisher's to say, per client, in `crates/companion/permissions.json`. Whatever the file does not say is forbidden, and the file is built into the program, so a person cannot turn on what a publisher has not allowed. As shipped, Arena's log may be read, and nothing may be shown during play and nothing may be sent, because no written permission for either has been found; so the shipped program opens no overlay window at all. Where a client does allow an overlay, the person's tournament mode hides it, and so does any event whose name the permissions list.

## Privacy

- **It reads only logs.** The companion opens the files the window lists and nothing else on the computer. It reads a client's log only where the client's permissions allow it, and only reads it. It never reads another program's memory, injects anything into a client, or acts on the game.
- **Nothing leaves the computer unless the person chooses it.** Sharing finished matches with Riffle is off until the person turns it on, and needs the publisher's permission and a signed-in account as well. Signing in is not built, so this program sends nothing of the person's at all. Its pages may reach nothing but the program itself, and a test fails if the library's code names a socket or if a crate that opens one is added. The one request the program makes is the updater's (below), which carries nothing of the person's.
- **What would be sent names no one.** A shared match is sent as the core's reader gives it, with no raw log and nothing that names an account, a player, or a computer, and the tests check what would be sent for any such thing. Turning sharing off drops whatever was waiting to be sent.
- **What is held names no one either.** The reader leaves out account ids, display names, tokens, and paths before anything is held; an opponent is not named. The logs held for a version not yet checked are the client's own lines, kept in memory only and offered to the person alone.
- **Signed out, nothing is saved.** The person's games live in memory while the companion runs. A test plays a session and checks that the companion's folder then holds the settings file and nothing else, and that a restart remembers no match; another checks that the database an earlier version saved is removed. A crash dump would put what is in memory on the disk, and what the program can do about that differs by system:
  - **Linux.** The program and the web view processes it starts make no core dump. `systemd-coredump` honours the limit.
  - **macOS.** The program makes no core dump.
  - **Windows, the program.** Windows documents no setting by which a program refuses every dump of itself for one run. The program tells Windows Error Reporting to leave its heap, where the games are held, out of its reports ([`WerSetFlags`](https://learn.microsoft.com/en-us/windows/win32/api/werapi/nf-werapi-wersetflags) with `WER_FAULT_REPORTING_FLAG_NOHEAP`). A report can still hold the threads' stacks, and with them pieces of what was being worked on.
  - **Windows, the web view.** Its processes write crash dumps of their own, and WebView2 documents no setting that stops them. The program empties the web view's [crash dump folder](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2environment11) when it starts and each time the web view reports that one of its processes failed. A dump is therefore on the disk for a moment, or until the next start if the program stopped too, and Windows may send it to Microsoft first where the person agreed to that. Removing a file does not wipe the disk under it.
  - **What no program can promise.** On Windows, an administrator can have [local dumps](https://learn.microsoft.com/en-us/windows/win32/wer/collecting-user-mode-dumps) kept whatever the reporting settings say. On every system, someone with the rights to can dump a running program with a debugger or a tool such as Task Manager, and the system may write memory to its swap or page file, or to the disk when it hibernates.

## The window proof

The question is which toolkit to build the companion's two windows with: an overlay that is always on top, transparent, and click-through beside a full-screen client, and one ordinary window. The arm built here is Tauri 2, whose back end is Rust and links the core's crates directly. The proof has to judge it on Windows, macOS, Linux under X11 and under Wayland, and the Steam Deck's game mode. Only macOS could be run here, and the proof is not claimed: the toolkit stays a proposal until every column below is filled.

What was run on macOS (macOS 27.2.1 on Apple silicon, with the screen locked, so that nothing was judged by eye): the bundled app was started with its data and home folders pointed at an empty scratch folder. With `--window-proof` it printed what Tauri says of each window; a small program read the window server's own list of windows (`CGWindowListCopyWindowInfo`) and asked it which window a mouse-down at five points of each window would hit (`NSWindow.windowNumber(at:belowWindowWithWindowNumber:)`), passing over the lock screen's shield. Without `--window-proof`, the app followed a log written part by part with `write_log`, and its database was read afterwards with `sqlite3`; `lsof` listed the sockets of the program and of the WebKit processes started with it. This run predates keeping the games in memory: the program then saved the matches to disk, in the database read here, and signed out it now saves none.

Nothing in the other four columns could be verified here. Each of their cells, and each unverified macOS cell, names the steps below that verify it.

| Requirement | macOS | Windows | Linux, X11 | Linux, Wayland | Steam Deck, game mode |
| --- | --- | --- | --- | --- | --- |
| The program builds, bundles, and starts | Verified here: an 8.6 MiB unsigned app, which started and opened its window | W1 | L1 | L1 | D1 |
| The ordinary window shows the person's games | Verified here: its page asked the program for its view; the database held the made-up session's 7 matches (the last still under way), 1 draft, 3 rank readings, 1 collection, and 1 set of counters | W2 | L2 | L2 | D2 |
| The overlay stays above ordinary windows | Verified here: the window server puts it on layer 5, ordinary windows on layer 0 | W3 | L3 | L3 | D3 |
| The overlay stays above a full-screen client | Not verified here: no client could be run. See M1 | W3 | L3 | L3 | D3 |
| The overlay is see-through | Not verified here: the screen was locked. See M2 | W4 | L4 | L4 | D3 |
| A click on the overlay reaches the window under it | Verified here: a mouse-down at each of five points of the overlay hits the window beneath it; while the same test on another program's uncovered window hits that window | W4 | L4 | L4 | D3 |
| The overlay takes no focus and no taskbar place | Not verified here: Tauri reported neither window focused, but the locked screen focuses nothing. See M2 | W4 | L4 | L4 | D3 |
| The cost to a running game's frame time | Not verifiable here without a game. At rest the program used 0.02 s of processor time in 30 s | W5 | L5 | L5 | D4 |
| Memory | Measured here: the program 102 MiB resident, and WebKit's helper processes for its two pages 56 MiB and 44 MiB, its graphics process 29 MiB, and its networking process 11 MiB. Resident sizes count shared pages more than once | W5 | L5 | L5 | D4 |
| A screen reader reads every control; text follows the system's size | Not verified here. An automated scan of both pages in Chromium finds no violation. See M3 | W6 | L6 | L6 | D5 |
| The installer's size | The app is 8.6 MiB, unsigned; no disk image was made | W1 | L1 | L1 | D1 |
| The program and its pages reach nothing | Verified here: while it ran, neither the program nor its WebKit processes held an internet socket (`lsof -i`). On every system the tests check the content security policy in the program's settings, and the pages' tests fail on any request outside their own files | W7 | L7 | L7 | D6 |

The steps for what is not verified, on each system. Each starts from a build made as under "Building and running".

**macOS**

- M1. Start Arena in its full-screen mode, both as a native full-screen space and as a borderless window covering the screen, then run `riffle-companion --window-proof`. The overlay must show over the game in both. Tauri asks for the overlay to join every space but not to be a full-screen auxiliary window, which macOS needs to put a window in another program's full-screen space; if the overlay is missing there, that is the first thing to change.
- M2. Run `riffle-companion --window-proof` over any window with text, unlocked. The made-up cards must show with the text visible around and between them, the window under it must keep the keyboard, and a click on the overlay must land on the window under it.
- M3. With VoiceOver on (Command-F5), move through every control of the ordinary window and check that each is read with its name and state. Set a larger text size in System Settings, Accessibility, Display, and check that the window follows it.

**Windows (10 and 11)**

- W1. `pnpm tauri build --bundles nsis` and note the installer's size. Install it and start the program.
- W2. Set `RIFFLE_COMPANION_DATA` to an empty folder and run `cargo run -p riffle-companion --example write_log -- "%USERPROFILE%\AppData\LocalLow\Wizards Of The Coast\MTGA\Player.log"` on a computer without Arena, or name another path in the window. The window must show the matches as they are written.
- W3. Run `riffle-companion.exe --window-proof` over Arena in windowed, borderless full-screen, and exclusive full-screen modes. The overlay must stay above the game in each; exclusive full screen is the mode most likely to hide it.
- W4. As M2, and the overlay must have no taskbar button.
- W5. Record a minute of the same scene with PresentMon, once without the companion and once with `--window-proof` running, and compare the frame times' median and 99th percentile. Note the memory of `riffle-companion.exe` and its `msedgewebview2.exe` processes in Task Manager.
- W6. With Narrator on (Control-Windows-Enter), move through every control. Set a larger text size in Settings, Accessibility, Text size.
- W7. While the program runs, `Get-NetTCPConnection` and `Get-NetUDPEndpoint` in PowerShell must list nothing owned by `riffle-companion.exe` or its `msedgewebview2.exe` processes.
- W8. Put a file in the web view's crash dump folder (look for `Crashpad\reports` under `EBWebView`, in the program's folder in `%LOCALAPPDATA%`) and start the program: the file must be gone. Put another there and end one of the program's `msedgewebview2.exe` processes in Task Manager: it must be gone too. CI's tests on Windows read back that Windows Error Reporting leaves out the heap, but none opens a window.

**Linux under X11, and under Wayland**

Run each step twice on the same distribution: once in an X11 session and once in a Wayland session, with GNOME and with KDE Plasma where possible.

- L1. `pnpm tauri build --bundles deb,appimage` and note the sizes. Install and start the program.
- L2. As W2, with the log at the path under "Where each client's log is", or a named path.
- L3. Run Arena under Proton, windowed and full screen, and `riffle-companion --window-proof` beside it. Under X11, `xprop` on the overlay must show `_NET_WM_STATE_ABOVE`. Under Wayland an ordinary window cannot ask to stay on top or to be placed, so the overlay may land anywhere and fall behind the game; if it does, the two ways to try are the layer-shell protocol, which KDE and wlroots-based compositors offer and GNOME does not, and running the overlay under XWayland with `GDK_BACKEND=x11`.
- L4. As M2, and the overlay must have no taskbar entry. A see-through window needs a compositor; note whether one is running under X11.
- L5. As W5, with MangoHud's frame-time log in place of PresentMon, and the memory of `riffle-companion` and its `WebKitWebProcess` processes from `ps`.
- L6. With Orca on (Super-Alt-S), move through every control. Set a larger text size in the desktop's accessibility settings.
- L7. While the program runs, `ss -tunap` must list no socket of `riffle-companion` or its WebKit processes.

**Steam Deck, game mode**

- D1. In desktop mode, build the AppImage (L1) and add it to Steam as a non-Steam game.
- D2. In desktop mode, as L2.
- D3. In game mode, start Arena, then the companion with `--window-proof`. gamescope, the game mode's compositor, shows one program at a time, plus overlays it is told about through a property on the X11 window (`GAMESCOPE_EXTERNAL_OVERLAY`, which MangoHud's `mangoapp` sets); the companion does not set it. Note whether the overlay shows over the game, whether clicks and the controller still reach the game, and what changes if the property is set by hand with `xprop -set`.
- D4. As L5, reading frame times from MangoHud or the Deck's performance overlay at its most detailed level.
- D5. Check that the ordinary window can be read at the Deck's screen size and used with the touch screen and the trackpads.
- D6. As L7, from a terminal in desktop mode while the program runs in game mode.

## Signing and releasing

Signing needs the owner's certificates, so nothing here is signed. The program is built with Tauri's macOS private API turned on (`macOSPrivateApi: true`), which the see-through overlay needs; that rules out the Mac App Store, which the design does not plan for the companion.

- **macOS.** With a Developer ID Application certificate in the keychain and an App Store Connect API key, set `APPLE_SIGNING_IDENTITY` to the certificate's name and `APPLE_API_ISSUER`, `APPLE_API_KEY`, and `APPLE_API_KEY_PATH` to the key's issuer, id, and file, then run `pnpm tauri build --bundles app,dmg`. Tauri signs with the hardened runtime, sends the app to Apple's notary service, and staples the ticket. Check with `spctl --assess --verbose=4 "Riffle Companion.app"` and `xcrun stapler validate "Riffle Companion.app"`.
- **Windows.** Set `bundle.windows.signCommand` in `crates/app/tauri.conf.json` to the signing service's command, with `%1` for the file, so that the key never sits in a file in CI, then run `pnpm tauri build --bundles nsis`. Check with `Get-AuthenticodeSignature` in PowerShell.
- **Linux.** `pnpm tauri build --bundles deb,appimage`. The Flatpak's manifest is `flatpak/com.riffletcg.companion.yml`; publishing it needs the Flatpak signing key and `flatpak build-sign`.
- **Updates.** A copy built with the release key in `plugins.updater.pubkey` of `crates/app/tauri.conf.json` asks GitHub's release page (`https://github.com/riffletcg/riffle/releases/latest/download/latest.json`) for a newer version when it starts and every six hours, sending nothing of the person's, and installs one only after checking its signature with that key. A copy built without the key, a debug build, and the Flatpak, which Flatpak updates, never ask. The key is empty in the repository until the owner makes the key pair.

## Checks

```sh
cargo fmt --all --check
cargo clippy -p riffle-companion -p riffle-companion-app --all-targets -- -D warnings
cargo test -p riffle-companion -p riffle-companion-app
cd companion && pnpm exec playwright install chromium webkit && pnpm lint && pnpm check && pnpm test
```

The pages' browser tests run in Chromium, the engine of Windows' WebView2, and in WebKit, the engine of the web views on macOS and Linux. They run on what the library gives for the made-up session, kept in `tests/fixtures/`. A Rust test checks that the files match the library; after a change to what the library gives, `RIFFLE_COMPANION_FIXTURES=write cargo test -p riffle-companion` writes them again.

A client version is listed in `versions.json` only with a sample log of it in `core/contracts/imports/<client>/`, from the owner's own play or given by a person who chose to, with every name and id replaced and every token removed; a test reads each listed version's sample logs and fails if a version listed as working misses a line.

## What is not built

- Signing in, and with it the service to send shared matches to, and the switch in the window for sharing. The library sends through a `Service` that a host gives it, and is tested with a stand-in; the program gives none.
- Saving a signed-in person's games encrypted with their keys and synced, and the `play:write` token in the system's keychain. The games are held in the core's local database, so saving them changes where that database is kept, not how the companion uses it; it waits on the account, key, and sync work.
- Any checked client version: `versions.json` lists none, because the only Arena sample log is made up, so every version reads as unverified until a scrubbed log from the game itself is added.
- Replays of a game turn by turn, the win rate when a card is drawn or in the opening hand, and a mulligan guide by the cards kept. The core's Arena reader gives each game's deck, result, turns, and mulligans, but not the plays, draws, or opening hand they need.
- Scoring a draft's picks against a release's ratings, and sharing a draft by link. The first needs ratings the companion does not carry; the second needs the service.
- Hearthstone, and every client but Arena. Each needs a reader in the core first, and Hearthstone's log names cards by text ids where the core's games use numbers. Writing Hearthstone's `log.config` comes with it, and only after asking.
- The packs or days until a wanted list is finished, and Arena's vault.
- Stream overlays, and the rest of what later rows add.
- Signing: the macOS and Windows certificates, the Flatpak signing key, and the updater's key pair are the owner's, as above.
