//! The companion from a client's log to what the window shows, on made-up logs.

mod support;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use riffle_companion::clients::{Client, System};
use riffle_companion::history::{Kept, MATCHES};
use riffle_companion::overlay::Overlay;
use riffle_companion::permissions::Permissions;
use riffle_companion::versions::{Standing, Versions};
use riffle_companion::{Companion, Folders, LogState, Service, View};
use riffle_core_api::LoggedMatch;
use riffle_core_store::{Row, Store};
use support::{Game, Match, PRIVATE, one_game};

const CORE_SAMPLE: &str = include_str!("../../../../core/contracts/imports/arena/sample.log");
const EVERYTHING: &str = r#"{"clients": {"arena": {
    "read_log": true, "upload": true,
    "live": {"allowed": true, "forbidden_events": ["Qualifier"], "opponent_guess": true}
}}}"#;
/// The made-up session's catalog, with a rarity for each card.
const CATALOG: &str = r#"{"playset": 4, "release": "made-up", "cards": [
    {"card": 70001, "name": "Made-up Bear", "set": "ABC", "rarity": "common"},
    {"card": 70002, "name": "Made-up Forest", "set": "ABC", "rarity": "basic"},
    {"card": 70003, "name": "Made-up Growth", "set": "ABC", "rarity": "uncommon"},
    {"card": 70004, "name": "Made-up Wurm", "set": "ABC", "rarity": "rare"},
    {"card": 91002, "name": "Made-up Pick", "set": "DEF", "rarity": "common"}
]}"#;

/// What a stand-in for Riffle's service was sent, and whether it is taking anything.
#[derive(Clone, Default)]
struct Recording {
    sent: Arc<Mutex<Vec<Kept<LoggedMatch>>>>,
    down: Arc<Mutex<bool>>,
}

impl Service for Recording {
    fn send(&mut self, shared: &Kept<LoggedMatch>) -> Result<(), String> {
        if *self.down.lock().unwrap() {
            return Err("the service is down".to_owned());
        }
        self.sent.lock().unwrap().push(shared.clone());
        Ok(())
    }
}

/// A made-up computer: a home folder with a log where Arena keeps it on a Mac.
struct Computer {
    folder: tempfile::TempDir,
    time: i64,
}

impl Computer {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a folder for the test");
        Self { folder, time: 0 }
    }

    fn folders(&self) -> Folders {
        Folders {
            home: self.folder.path().join("home"),
            data: self.folder.path().join("data"),
        }
    }

    fn log(&self) -> PathBuf {
        self.folders()
            .home
            .join("Library/Logs/Wizards Of The Coast/MTGA/Player.log")
    }

    fn write(&self, text: &str) {
        let log = self.log();
        fs::create_dir_all(log.parent().unwrap()).expect("the log's folder is made");
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        log.write_all(text.as_bytes()).expect("the log is written");
    }

    /// The client starts again: it moves its log aside and begins a new one.
    fn restart_client(&self) {
        let aside = self.log().with_file_name("Player-prev.log");
        fs::rename(self.log(), aside).expect("the log is moved aside");
        self.write(&support::opening());
    }

    fn settings(&self, json: &str) {
        self.put("settings.json", json);
    }

    /// Put a file in the companion's folder, as a person would.
    fn put(&self, path: &str, text: &str) {
        let path = self.folders().data.join(path);
        fs::create_dir_all(path.parent().unwrap()).expect("the folder is made");
        fs::write(path, text).expect("the file is written");
    }

    fn open(&self, permissions: &str, service: Option<Recording>) -> Companion {
        let permissions = Permissions::read(permissions).expect("the permissions are read");
        let service = service.map(|service| Box::new(service) as Box<dyn Service>);
        Companion::open(self.folders(), Some(System::MacOs), permissions, service)
            .expect("the companion opens")
    }

    fn open_as_shipped(&self) -> Companion {
        Companion::open(
            self.folders(),
            Some(System::MacOs),
            Permissions::built_in(),
            None,
        )
        .expect("the companion opens")
    }

    fn step(&mut self, companion: &mut Companion) -> bool {
        self.time += 1000;
        companion.step(self.time).expect("the step is taken")
    }

    fn view(&mut self, companion: &mut Companion) -> View {
        self.step(companion);
        companion.view().expect("the view is read")
    }

    /// Every byte the companion wrote, to look for what it must not hold.
    fn written(&self) -> String {
        let mut all = String::new();
        for file in fs::read_dir(self.folders().data).expect("the data folder is listed") {
            let file = file.unwrap().path();
            if file.is_file() {
                all += &String::from_utf8_lossy(&fs::read(file).unwrap());
            }
        }
        all
    }
}

fn assert_nothing_private(text: &str, what: &str) {
    for private in PRIVATE
        .into_iter()
        .chain(["SYNTHETICUSER", "Synthetic One", "synthetic-token"])
    {
        assert!(!text.contains(private), "{what} holds {private}");
    }
}

fn best_of_three() -> Match {
    let game = |on_the_play, won| Game {
        deck: vec![70_001, 70_001, 70_002],
        on_the_play,
        turns: 8,
        opponent: vec![80_001],
        won,
    };
    Match {
        number: 900,
        event: "Traditional_Ladder",
        began: 1_767_312_000_000,
        games: vec![game(true, false), game(true, true), game(false, true)],
    }
}

#[test]
fn a_log_is_followed_as_it_grows_and_kept_once_however_often_it_is_read() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    let view = computer.view(&mut companion);
    assert_eq!(view.clients[0].state, LogState::Missing);
    assert_eq!(
        view.clients[0].log.as_deref(),
        Some(computer.log().as_path())
    );
    assert!(!view.clients[0].log_named);

    let played = best_of_three();
    computer.write(&(support::opening() + &support::inventory(1200) + &support::rank("Gold", 2)));
    computer.write(&support::collection(&[(70_001, 4), (70_002, 1)]));
    computer.write(&(played.begins() + &played.game(1)));
    let view = computer.view(&mut companion);
    assert_eq!(view.clients[0].state, LogState::Following);
    assert_eq!(
        view.clients[0].client_version.as_deref(),
        Some("2026.1.0.1")
    );
    assert_eq!((view.matches.len(), view.matches[0].what.won), (1, None));
    assert_eq!(view.matches[0].what.games.len(), 1);
    assert_eq!(view.ranks.len(), 2);

    computer.write(&(played.game(2) + &played.game(3) + &played.ends()));
    let view = computer.view(&mut companion);
    let kept = &view.matches[0];
    assert_eq!((view.matches.len(), kept.what.won), (1, Some(true)));
    assert_eq!(kept.what.started_at, Some(1_767_312_000_000));
    assert_eq!(kept.core_version, riffle_core_api::VERSION);
    assert_eq!(view.records.all.matches.n, 1);
    assert_eq!(
        (
            view.records.all.on_the_play.wins,
            view.records.all.on_the_play.n
        ),
        (1, 2)
    );
    assert_eq!(
        view.counters.as_ref().map(|held| held.what.counters.len()),
        Some(3)
    );
    let held = view.collection.as_ref().expect("a collection was read");
    assert_eq!((held.cards, held.copies, held.sets.len()), (2, 5, 0));

    // Nothing new in the log adds nothing. The companion starting again on the same log
    // saved nothing, so it reads the same games from it again, each once.
    assert!(!computer.step(&mut companion));
    drop(companion);
    let mut companion = computer.open_as_shipped();
    let again = computer.view(&mut companion);
    let games = |view: &View| -> Vec<LoggedMatch> {
        view.matches.iter().map(|kept| kept.what.clone()).collect()
    };
    assert_eq!(games(&again), games(&view));
    assert_eq!(again.ranks.len(), 2);
}

#[test]
fn a_client_that_restarts_in_the_middle_of_a_match_loses_nothing_of_it() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    let played = best_of_three();
    computer.write(&(support::opening() + &played.begins() + &played.game(1)));
    computer.step(&mut companion);

    // The new log holds only what happened after the restart.
    computer.restart_client();
    computer.write(&(played.game(2) + &played.game(3) + &played.ends()));
    let view = computer.view(&mut companion);
    let [kept] = &view.matches[..] else {
        panic!("one match was played: {:?}", view.matches);
    };
    let games: Vec<_> = kept
        .what
        .games
        .iter()
        .map(|game| (game.number, game.won))
        .collect();
    assert_eq!(games, [(1, Some(false)), (2, Some(true)), (3, Some(true))]);
    assert_eq!(
        (kept.what.won, kept.what.started_at),
        (Some(true), Some(played.began))
    );

    // A second match after another restart is a second match.
    computer.restart_client();
    computer.write(&one_game(901, 7, true, true).played());
    assert_eq!(computer.view(&mut companion).matches.len(), 2);
}

#[test]
fn a_log_emptied_by_its_client_is_read_from_the_top_again() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    computer.write(&(support::opening() + &one_game(1, 7, true, true).played()));
    computer.step(&mut companion);
    fs::write(computer.log(), one_game(2, 7, false, false).played()).expect("written over");
    let view = computer.view(&mut companion);
    assert_eq!(view.matches.len(), 2);
    assert_eq!(view.records.all.matches.wins, 1);
}

#[test]
fn win_rates_come_by_deck_and_by_going_first_each_with_its_count_and_interval() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    let mut log = support::opening();
    // Three wins in ten matches with one deck, on the play in all of them.
    for number in 0..10 {
        log += &one_game(number, 7, true, number < 3).played();
    }
    log += &one_game(10, 8, false, true).played();
    computer.write(&log);
    let records = computer.view(&mut companion).records;

    let all = &records.all;
    assert_eq!(
        (all.matches.wins, all.matches.n, all.matches.unit),
        (4, 11, "matches")
    );
    assert_eq!(
        (
            all.on_the_play.wins,
            all.on_the_play.n,
            all.on_the_play.unit
        ),
        (3, 10, "games")
    );
    assert_eq!((all.on_the_draw.wins, all.on_the_draw.n), (1, 1));
    // Three of ten by the Wilson score method at 95 %, as the platform states it.
    assert_eq!(all.on_the_play.method, "wilson");
    assert_eq!(all.on_the_play.interval_low, Some(0.107_791_267_406_301_07));
    assert_eq!(all.on_the_play.interval_high, Some(0.603_221_852_538_854_5));

    let decks: Vec<_> = records
        .decks
        .iter()
        .map(|deck| {
            (
                deck.main[0].card,
                deck.record.matches.wins,
                deck.record.matches.n,
            )
        })
        .collect();
    assert_eq!(decks, [(8, 1, 1), (7, 3, 10)]);
}

#[test]
fn a_draft_keeps_every_pick_in_order_across_readings() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    let event = "QuickDraft_ABC_20260101";
    computer.write(&(support::opening() + &support::draft_pick(event, 1, 1, &[1, 2, 3], Some(2))));
    computer.write(&support::draft_pick(event, 1, 2, &[4, 5], None));
    assert_eq!(
        computer.view(&mut companion).drafts[0]
            .draft
            .what
            .picks
            .len(),
        2
    );

    // The client restarts, and its new log holds the draft from its third pick on.
    computer.restart_client();
    computer.write(&support::draft_pick(event, 1, 3, &[6], Some(6)));
    let view = computer.view(&mut companion);
    assert_eq!(
        view.drafts.len(),
        2,
        "the reader gives no id to join a draft's halves by"
    );
    let picks: Vec<_> = view.drafts[0]
        .draft
        .what
        .picks
        .iter()
        .map(|pick| {
            (
                pick.pack,
                pick.pick,
                pick.shown.clone(),
                pick.picked.clone(),
            )
        })
        .collect();
    assert_eq!(
        picks,
        [(1, 1, vec![1, 2, 3], vec![2]), (1, 2, vec![4, 5], vec![])]
    );
}

#[test]
fn a_collection_is_counted_against_a_catalog_file_when_there_is_one() {
    let mut computer = Computer::new();
    let catalog = computer.folders().data.join("catalog");
    fs::create_dir_all(&catalog).expect("the catalog folder is made");
    let cards = r#"{"playset": 4, "release": "made-up", "cards": [
        {"card": 70001, "name": "First", "set": "ABC"},
        {"card": 70002, "name": "Second", "set": "ABC"},
        {"card": 70003, "name": "Third", "set": "ABC"}
    ]}"#;
    fs::write(catalog.join("arena.json"), cards).expect("the catalog is written");
    let mut companion = computer.open_as_shipped();
    computer.write(&(support::opening() + &support::collection(&[(70_001, 4), (70_002, 1)])));
    computer.write(&best_of_three().played());
    let view = computer.view(&mut companion);

    let held = view.collection.as_ref().expect("a collection was read");
    let [set] = &held.sets[..] else {
        panic!("one set is in the catalog: {:?}", held.sets);
    };
    assert_eq!(
        (set.owned, set.cards, set.copies_owned, set.copies),
        (2, 3, 5, 12)
    );
    assert_eq!(
        (held.catalog_release.as_deref(), held.catalog_cards),
        (Some("made-up"), Some(3))
    );
    assert_eq!(view.names.get(&70_001).map(String::as_str), Some("First"));
    assert_eq!(view.names.get(&80_001), None);
}

#[test]
fn nothing_that_names_an_account_a_player_or_a_computer_is_kept_or_shown() {
    let mut computer = Computer::new();
    let mut companion = computer.open(EVERYTHING, None);
    computer.write(CORE_SAMPLE);
    computer.write(&(support::opening() + &one_game(7, 7, true, true).played()));
    let view = computer.view(&mut companion);
    assert_eq!(view.matches.len(), 2);

    let shown = serde_json::to_string(&view).expect("the view is plain data");
    // The view does name the files the companion opens, which are under the made-up home.
    let home = computer.folder.path().to_string_lossy().into_owned();
    assert_nothing_private(&shown.replace(&home, ""), "the view");
    assert_nothing_private(&computer.written(), "the companion's folder");
}

#[test]
fn nothing_is_sent_unless_the_person_chose_to_share() {
    let mut computer = Computer::new();
    let service = Recording::default();
    let mut companion = computer.open(EVERYTHING, Some(service.clone()));
    computer.write(&(support::opening() + &best_of_three().played()));
    let view = computer.view(&mut companion);
    assert_eq!(view.matches.len(), 1);
    assert!(!view.sharing.chosen && view.sharing.signed_in);
    assert_eq!(
        (service.sent.lock().unwrap().len(), view.sharing.waiting),
        (0, 0)
    );
}

#[test]
fn a_shared_match_is_sent_once_when_it_is_finished_and_names_no_one() {
    let mut computer = Computer::new();
    computer.settings(r#"{"sharing": {"matches": true}}"#);
    let service = Recording::default();
    let mut companion = computer.open(EVERYTHING, Some(service.clone()));
    let played = best_of_three();
    computer.write(&(support::opening() + &played.begins() + &played.game(1)));
    computer.step(&mut companion);
    assert!(
        service.sent.lock().unwrap().is_empty(),
        "a match under way was sent"
    );

    // The service is down as the match ends, so the match waits and is sent later.
    *service.down.lock().unwrap() = true;
    computer.write(&(played.game(2) + &played.game(3) + &played.ends()));
    assert_eq!(computer.view(&mut companion).sharing.waiting, 1);
    *service.down.lock().unwrap() = false;
    computer.step(&mut companion);
    computer.write(&one_game(901, 7, true, true).played());
    computer.step(&mut companion);
    computer.step(&mut companion);

    let sent = service.sent.lock().unwrap();
    let ids: Vec<_> = sent
        .iter()
        .map(|shared| shared.what.match_id.clone())
        .collect();
    assert_eq!(ids, [played.id(), one_game(901, 7, true, true).id()]);
    assert_eq!(sent[0].what.games.len(), 3);
    assert_nothing_private(&serde_json::to_string(&*sent).unwrap(), "what was sent");
}

#[test]
fn sharing_also_takes_the_publishers_leave_and_a_service_to_send_to() {
    let chosen = r#"{"sharing": {"matches": true}}"#;
    let log = support::opening() + &best_of_three().played();

    // Chosen, with a service, but the built-in permissions do not allow sending.
    let mut computer = Computer::new();
    computer.settings(chosen);
    let service = Recording::default();
    let read_only = r#"{"clients": {"arena": {"read_log": true}}}"#;
    let mut companion = computer.open(read_only, Some(service.clone()));
    computer.write(&log);
    assert_eq!(computer.view(&mut companion).sharing.waiting, 0);
    assert!(service.sent.lock().unwrap().is_empty());

    // Chosen and allowed, but signed out: nothing waits to be sent later either.
    let mut computer = Computer::new();
    computer.settings(chosen);
    let mut companion = computer.open(EVERYTHING, None);
    computer.write(&log);
    let view = computer.view(&mut companion);
    assert_eq!((view.matches.len(), view.sharing.waiting), (1, 0));
}

#[test]
fn signed_out_nothing_is_saved_and_a_restart_remembers_no_match() {
    let mut computer = Computer::new();
    computer.settings(r#"{"sharing": {"matches": true}}"#);
    let service = Recording::default();
    *service.down.lock().unwrap() = true;
    let mut companion = computer.open(EVERYTHING, Some(service.clone()));
    computer.write(&support::session().concat());
    let view = computer.view(&mut companion);
    assert_eq!((view.matches.len(), view.sharing.waiting), (7, 6));
    companion
        .set_tournament_mode(true)
        .expect("the switch is saved");

    // The person's settings are the one file in the companion's folder.
    let data = computer.folders().data;
    let made: Vec<_> = fs::read_dir(&data)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(made, ["settings.json"]);
    drop(companion);

    // The client starts again, and the companion with it: what the old log held is gone,
    // and so is what was waiting to be sent.
    computer.restart_client();
    *service.down.lock().unwrap() = false;
    let mut companion = computer.open(EVERYTHING, Some(service.clone()));
    let view = computer.view(&mut companion);
    assert_eq!((view.matches.len(), view.sharing.waiting), (0, 0));
    assert!(view.tournament_mode, "the settings were kept");
    assert!(service.sent.lock().unwrap().is_empty());
}

#[test]
fn the_games_an_earlier_version_saved_are_removed_when_the_companion_opens() {
    let mut computer = Computer::new();
    // Earlier versions kept every match, unencrypted, in this file in the companion's folder.
    let data = computer.folders().data;
    let old = data.join("history.sqlite");
    fs::create_dir_all(&data).expect("the folder is made");
    let mut saved = Store::open(old.to_str().unwrap()).expect("the old database is made");
    let row = Row {
        entity: MATCHES.to_owned(),
        id: "old-match".to_owned(),
        version: 0,
        number: 0,
        record: r#"{"match_id": "old-match"}"#.to_owned(),
        base: None,
        deleted: false,
    };
    saved
        .transaction(|tables| tables.put_row(&row))
        .expect("a match is saved");
    drop(saved);

    let mut companion = computer.open_as_shipped();
    assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
    assert!(computer.view(&mut companion).matches.is_empty());
}

#[test]
fn a_database_an_earlier_version_left_that_cannot_be_opened_is_removed_all_the_same() {
    let mut computer = Computer::new();
    for file in ["history.sqlite", "history.sqlite-wal"] {
        computer.put(file, "not a database, but a match all the same");
    }
    let mut companion = computer.open_as_shipped();
    assert_eq!(fs::read_dir(computer.folders().data).unwrap().count(), 0);
    assert!(computer.view(&mut companion).matches.is_empty());
}

#[test]
fn a_client_the_permissions_do_not_allow_is_never_opened() {
    let mut computer = Computer::new();
    let mut companion = computer.open("{}", None);
    computer.write(&(support::opening() + &best_of_three().played()));
    let view = computer.view(&mut companion);
    assert_eq!(view.clients[0].state, LogState::NotAllowed);
    assert_eq!(
        (view.clients[0].log.as_ref(), view.matches.len()),
        (None, 0)
    );
    assert!(view.paths.iter().all(|opened| opened.what != "log"));
}

#[test]
fn the_overlay_is_absent_as_shipped_and_shows_a_game_only_where_it_is_allowed() {
    let mut computer = Computer::new();
    let played = best_of_three();
    computer.write(&(support::opening() + &played.begins() + &played.game_under_way(1)));

    let mut shipped = computer.open_as_shipped();
    computer.step(&mut shipped);
    assert!(!shipped.may_overlay());
    assert_eq!(shipped.overlay(), Overlay::Forbidden);
    drop(shipped);

    let mut companion = computer.open(EVERYTHING, None);
    computer.step(&mut companion);
    assert!(companion.may_overlay());
    let Overlay::Game {
        game,
        deck,
        opponent,
        ..
    } = companion.overlay()
    else {
        panic!("a game is under way: {:?}", companion.overlay());
    };
    assert_eq!((game, deck.len(), opponent[0].card), (1, 2, 80_001));

    companion
        .set_tournament_mode(true)
        .expect("the switch is saved");
    assert_eq!(companion.overlay(), Overlay::TournamentMode);
    drop(companion);
    let mut companion = computer.open(EVERYTHING, None);
    computer.step(&mut companion);
    assert_eq!(
        companion.overlay(),
        Overlay::TournamentMode,
        "the switch was not kept"
    );
    companion
        .set_tournament_mode(false)
        .expect("the switch is saved");

    // The match ends, and nothing is under way.
    computer.write(&(played.game(2) + &played.game(3) + &played.ends()));
    computer.step(&mut companion);
    assert_eq!(companion.overlay(), Overlay::Idle);

    // An event the permissions name hides the overlay by itself.
    let mut qualifier = one_game(950, 7, true, true);
    qualifier.event = "Qualifier_Weekend";
    computer.write(&(qualifier.begins() + &qualifier.game_under_way(1)));
    computer.step(&mut companion);
    assert_eq!(companion.overlay(), Overlay::ForbiddenEvent);
}

#[test]
fn the_log_is_read_at_the_usual_place_or_the_named_one_and_never_searched_for() {
    let mut computer = Computer::new();
    let elsewhere = computer.folder.path().join("elsewhere/Player.log");
    fs::create_dir_all(elsewhere.parent().unwrap()).expect("a folder is made");
    fs::write(&elsewhere, support::opening() + &best_of_three().played()).expect("a log");

    // A log exists on the computer, but not at the usual place, and it is not found.
    let mut companion = computer.open_as_shipped();
    let view = computer.view(&mut companion);
    assert_eq!(
        (view.clients[0].state.clone(), view.matches.len()),
        (LogState::Missing, 0)
    );

    companion
        .set_log(Client::Arena, Some(elsewhere.clone()))
        .expect("the path is saved");
    let view = computer.view(&mut companion);
    assert_eq!(view.clients[0].log.as_deref(), Some(elsewhere.as_path()));
    assert!(view.clients[0].log_named);
    assert_eq!(view.matches.len(), 1);

    companion
        .set_log(Client::Arena, None)
        .expect("the path is cleared");
    let view = computer.view(&mut companion);
    assert_eq!(
        view.clients[0].log.as_deref(),
        Some(computer.log().as_path())
    );

    // On a system with no usual place, the companion says so and opens nothing.
    let folders = computer.folders();
    let mut nowhere = Companion::open(folders, None, Permissions::built_in(), None).unwrap();
    nowhere.step(1).expect("the step is taken");
    let view = nowhere.view().expect("the view is read");
    assert_eq!(
        (view.clients[0].state.clone(), view.clients[0].log.clone()),
        (LogState::NoUsualPlace, None)
    );
}

#[test]
fn every_file_the_companion_opens_is_listed() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    computer.write(&support::opening());
    let view = computer.view(&mut companion);
    let data = computer.folders().data;
    let listed: Vec<(&Path, &str, bool)> = view
        .paths
        .iter()
        .map(|opened| (opened.path.as_path(), opened.what, opened.written))
        .collect();
    assert_eq!(
        listed,
        [
            (data.join("settings.json").as_path(), "settings", true),
            (data.join("catalog/arena.json").as_path(), "catalog", false),
            (data.join("wanted/arena").as_path(), "wanted", false),
            (computer.log().as_path(), "log", false),
        ]
    );
    // Until the person changes a setting, the companion writes nothing at all.
    assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
}

#[test]
fn a_client_version_not_yet_checked_is_said_and_its_logs_are_held_to_download() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    let view = computer.view(&mut companion);
    assert_eq!((view.clients[0].standing, view.clients[0].held), (None, 0));

    let first = support::opening() + &best_of_three().played();
    computer.write(&first);
    let view = computer.view(&mut companion);
    assert_eq!(view.clients[0].standing, Some(Standing::Unverified));
    assert_eq!(view.clients[0].held, 0);
    assert_eq!(companion.held_log(Client::Arena), first);

    // The client starts again and moves the log aside, where its next start overwrites
    // it. The companion still holds what the old log said, in memory only.
    computer.restart_client();
    let view = computer.view(&mut companion);
    assert_eq!(view.clients[0].held, 1);
    assert_eq!(
        companion.held_log(Client::Arena),
        first + &support::opening()
    );
    assert_eq!(fs::read_dir(computer.folders().data).unwrap().count(), 0);
}

#[test]
fn every_version_listed_as_checked_has_a_sample_log_that_reads_as_listed() {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../core/contracts/imports");
    for (client, version, standing) in Versions::built_in().listed() {
        let folder = samples.join(client.code());
        let read: Vec<_> = fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
            .map(|file| file.unwrap().path())
            .filter(|file| file.extension().is_some_and(|kind| kind == "log"))
            .map(|file| client.read(&fs::read(file).unwrap()))
            .filter(|log| log.client_version.as_deref() == Some(version))
            .collect();
        assert!(!read.is_empty(), "no sample log of {client:?} {version}");
        if standing == Standing::Working {
            assert!(
                read.iter().all(|log| log.unknown == 0),
                "{version} misses lines"
            );
        }
    }
}

#[test]
fn the_window_has_each_analysis_of_the_session() {
    let mut computer = Computer::new();
    computer.put("catalog/arena.json", CATALOG);
    computer.put(
        "wanted/arena/wurms.txt",
        "Deck\n4 Made-up Bear (ABC) 1\n4 Made-up Wurm (ABC) 4\n20 Made-up Forest\n",
    );
    computer.put("wanted/arena/notes.md", "not a list");
    computer.write(&support::session().concat());
    let mut companion = computer.open_as_shipped();
    let view = computer.view(&mut companion);

    let bear = view.cards.iter().find(|card| card.card == 70_001);
    let bear = bear.expect("a card of the best of three's deck");
    assert_eq!((bear.games.wins, bear.games.n), (2, 3));
    assert_eq!(view.mulligans.len(), 3);
    assert_eq!(view.mulligans[0].games.n, 8);
    // The matches begin an hour apart, then about three hours after the last.
    let sessions: Vec<_> = view
        .sessions
        .iter()
        .map(|session| (session.matches.wins, session.matches.n))
        .collect();
    assert_eq!(sessions, [(1, 1), (3, 5)]);

    let laps = &view.drafts[0].laps;
    assert_eq!((laps.len(), laps[0].seen_at, laps[0].back_at), (1, 1, 3));
    assert_eq!(laps[0].wheeled, [91_003]);

    let [plan] = &view.crafting[..] else {
        panic!("one plan, for Arena: {:?}", view.crafting);
    };
    assert_eq!(plan.lists.len(), 1, "only text files are lists");
    let wurms = &plan.lists[0];
    assert_eq!((wurms.list.as_str(), wurms.copies), ("wurms.txt", 28));
    assert_eq!(wurms.missing.len(), 1);
    assert_eq!(wurms.missing[0].card.name.as_deref(), Some("Made-up Wurm"));
    assert!(!wurms.can_finish, "four rares, and three wildcards held");
    assert!(
        view.paths
            .iter()
            .any(|opened| opened.what == "wanted" && !opened.written)
    );
}

#[test]
fn the_guess_at_an_opponents_deck_comes_from_earlier_opponents_where_it_is_allowed() {
    let mut computer = Computer::new();
    computer.write(&support::session().concat());
    let mut shipped = computer.open_as_shipped();
    computer.step(&mut shipped);
    assert_eq!(shipped.guess(), None);
    drop(shipped);

    let no_guess = EVERYTHING.replace(r#""opponent_guess": true"#, r#""opponent_guess": false"#);
    let mut companion = computer.open(&no_guess, None);
    computer.step(&mut companion);
    assert!(companion.overlay().shows());
    assert_eq!(companion.guess(), None);
    drop(companion);

    let mut companion = computer.open(EVERYTHING, None);
    computer.step(&mut companion);
    let guess = companion.guess().expect("a guess is allowed");
    let cards: Vec<_> = guess
        .cards
        .iter()
        .map(|guessed| (guessed.card.card, guessed.opponents))
        .collect();
    assert_eq!(
        (guess.alike, &cards[..]),
        (6, &[(80_004, 3), (80_003, 2)][..])
    );
    companion
        .set_tournament_mode(true)
        .expect("the switch is saved");
    assert_eq!(companion.guess(), None);
}

#[test]
fn a_log_with_detailed_logs_off_says_so() {
    let mut computer = Computer::new();
    let mut companion = computer.open_as_shipped();
    computer.write("Initialize engine version: 0000.0.0f0 (made up)\nDETAILED LOGS: DISABLED\n");
    let view = computer.view(&mut companion);
    assert!(view.clients[0].detailed_logs_off);
    assert_eq!(view.clients[0].lines, 2);
}

/// The tests of the pages show what the library gives for the made-up session. The files
/// are checked here, so they cannot fall out of step with the library, and are written
/// when `RIFFLE_COMPANION_FIXTURES=write` is set.
#[test]
fn the_pages_are_tested_on_what_the_library_gives_for_the_made_up_session() {
    let mut computer = Computer::new();
    computer.time = 1_767_400_000_000;
    computer.put("catalog/arena.json", CATALOG);
    computer.put(
        "wanted/arena/wurms.txt",
        "Deck\n4 Made-up Bear (ABC) 1\n4 Made-up Wurm (ABC) 4\n20 Made-up Forest\n",
    );
    computer.write(&support::session().concat());

    let mut shipped = computer.open_as_shipped();
    let view = computer.view(&mut shipped);
    drop(shipped);
    let mut allowed = computer.open(EVERYTHING, None);
    computer.step(&mut allowed);
    let overlay = allowed.overlay();
    assert!(overlay.shows(), "a game is under way: {overlay:?}");
    let guess = allowed.guess();
    assert!(guess.is_some(), "a guess is allowed");

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let write = std::env::var_os("RIFFLE_COMPANION_FIXTURES").is_some_and(|ask| ask == "write");
    // Windows parts a path with backslashes, which JSON writes twice.
    let slashed = |text: &str, backslash: &str| text.replace(backslash, "/");
    let home = slashed(&computer.folder.path().display().to_string(), "\\");
    let fixtures = [
        ("view.json", serde_json::to_string_pretty(&view)),
        ("overlay.json", serde_json::to_string_pretty(&overlay)),
        ("guess.json", serde_json::to_string_pretty(&guess)),
    ];
    for (name, given) in fixtures {
        let given = slashed(&given.expect("it is written as JSON"), r"\\")
            .replace(&home, "/made-up")
            + "\n";
        assert_nothing_private(&given, name);
        let file = folder.join(name);
        if write {
            fs::write(&file, &given).expect("the fixture is written");
        }
        let kept = fs::read_to_string(&file).unwrap_or_default();
        assert!(
            kept == given,
            "{name} is not what the library gives now: run the test again with \
             RIFFLE_COMPANION_FIXTURES=write, and read what changed"
        );
    }
}
