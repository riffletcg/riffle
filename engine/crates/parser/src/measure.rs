//! The measure, which reads files and so is not in a WebAssembly build.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use riffle_engine::Seats;
use riffle_engine::language::{Behaviour, Document, Status};
use riffle_engine::rng::{Stream, Use};
use riffle_engine_mtg::policy::Uniform;
use riffle_engine_mtg::scenario::Scenario;
use riffle_engine_mtg::{Library, new_game, play, start};
use riffle_engine_parser::{Card, VERSION, parse, with_status};
use serde::{Deserialize, Serialize};

const USAGE: &str =
    "usage: riffle-parse measure <cards.json> <behaviours folder> [--json <report.json>]";
const BASICS: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];

/// A card as Scryfall gives it, with the set it was printed in.
#[derive(Deserialize)]
struct Printed {
    #[serde(flatten)]
    card: Card,
    #[serde(default)]
    set: String,
    #[serde(default)]
    released_at: String,
    #[serde(default)]
    card_faces: Option<serde_json::Value>,
}

/// The counts for one set.
#[derive(Default, Serialize)]
struct Counts {
    released: String,
    cards: u32,
    written: u32,
    executes: u32,
    tested: u32,
    /// Cards with a hand-written behaviour that the parser cannot read.
    hand_written_fallback: u32,
    /// Cards worded as after Bloomburrow, read again as worded before it.
    reworded: u32,
    reworded_same: u32,
    reworded_changed: u32,
    reworded_unread_before: u32,
    reworded_unread_after: u32,
}

#[derive(Serialize)]
struct Report {
    parser_version: &'static str,
    sets: BTreeMap<String, Counts>,
    /// Each line the parser could not read, with how many cards had it.
    unread: BTreeMap<String, u32>,
}

pub fn main() -> ExitCode {
    match measure() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::from(2)
        }
    }
}

fn measure() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (cards, folder, json) = match arguments.as_slice() {
        [command, cards, folder] if command == "measure" => (cards, folder, None),
        [command, cards, folder, flag, json] if command == "measure" && flag == "--json" => {
            (cards, folder, Some(PathBuf::from(json)))
        }
        _ => return Err(USAGE.to_owned()),
    };
    let text = std::fs::read_to_string(cards).map_err(|error| format!("{cards}: {error}"))?;
    let printed = read_cards(&text)?;
    let library = Library::read(Path::new(folder))?;
    let scenarios = scenarios(&Path::new(folder).join("scenarios"))?;
    let mut report = Report {
        parser_version: VERSION,
        sets: BTreeMap::new(),
        unread: BTreeMap::new(),
    };
    for card in &printed {
        let counts = report.sets.entry(card.set.clone()).or_default();
        counts.released = card.released_at.clone();
        counts.cards += 1;
        let hand = (library.documents()).find(|document| document.behaviour.name == card.card.name);
        let item_id = hand.map_or_else(
            || card.card.name.to_lowercase().replace(' ', "-"),
            |document| document.item_id.clone(),
        );
        let read = match &card.card_faces {
            Some(_) => Err(vec!["a card of more than one face".to_owned()]),
            None => parse(&card.card, &item_id),
        };
        match read {
            Ok(document) => {
                counts.written += 1;
                if executes(&document.behaviour, &library) {
                    counts.executes += 1;
                    if hand.is_some() && tested(&document, &library, &scenarios) {
                        counts.tested += 1;
                    }
                }
            }
            Err(lines) => {
                counts.hand_written_fallback += u32::from(hand.is_some());
                for line in lines {
                    *report.unread.entry(line).or_default() += 1;
                }
            }
        }
        let oracle = card.card.oracle_text.clone().unwrap_or_default();
        if oracle.contains(" enters") {
            counts.reworded += 1;
            let before = Card {
                oracle_text: Some(oracle.replace(" enters", " enters the battlefield")),
                ..card.card.clone()
            };
            match (parse(&before, &item_id), parse(&card.card, &item_id)) {
                (Ok(old), Ok(new)) if old.behaviour == new.behaviour => counts.reworded_same += 1,
                (Ok(_), Ok(_)) => counts.reworded_changed += 1,
                (Err(_), _) => counts.reworded_unread_before += 1,
                (Ok(_), Err(_)) => counts.reworded_unread_after += 1,
            }
        }
    }
    print(&report);
    if let Some(json) = json {
        let written = serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?;
        std::fs::write(&json, written + "\n")
            .map_err(|error| format!("{}: {error}", json.display()))?;
    }
    Ok(())
}

/// Cards as a JSON array, or one to a line; anything that is not a card is passed over.
fn read_cards(text: &str) -> Result<Vec<Printed>, String> {
    let values: Vec<serde_json::Value> = match serde_json::from_str(text) {
        Ok(serde_json::Value::Array(values)) => values,
        _ => text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect(),
    };
    let cards = values.into_iter().filter(|value| value["object"] == "card");
    let read: Result<Vec<Printed>, _> = cards.map(serde_json::from_value).collect();
    read.map_err(|error| format!("a card does not read: {error}"))
}

fn scenarios(folder: &Path) -> Result<Vec<(String, Scenario)>, String> {
    let listed =
        std::fs::read_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let mut found = Vec::new();
    for entry in listed {
        let path = entry.map_err(|error| error.to_string())?.path();
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        found.push((text.clone(), Scenario::read(&text)?));
    }
    Ok(found)
}

/// Whether four random games with the card in both decks play out whole.
fn executes(card: &Arc<Behaviour>, library: &Library) -> bool {
    let lands = BASICS.iter().filter_map(|name| library.named(name));
    let mut deck: Vec<Arc<Behaviour>> = lands
        .flat_map(|land| std::iter::repeat_n(land, 6))
        .collect();
    deck.extend(std::iter::repeat_n(Arc::clone(card), 12));
    (0..4).all(|seed| {
        let played = catch_unwind(AssertUnwindSafe(|| {
            let mut game = new_game(
                &[deck.clone(), deck.clone()],
                Stream::new(seed, Use::Games, 0),
            );
            let (mut first, mut second) = (Uniform::new(seed, 0), Uniform::new(seed, 1));
            let mut seats = Seats(vec![&mut first, &mut second]);
            start(&mut game, &mut seats);
            play(&mut game, &mut seats, 20);
            game.check()
        }));
        matches!(played, Ok(Ok(())))
    })
}

/// Whether every scenario that names the card passes with the parsed behaviour in place of
/// the hand-written one, and at least one does.
fn tested(document: &Document, library: &Library, scenarios: &[(String, Scenario)]) -> bool {
    let named = format!("\"{}", document.behaviour.name);
    let using: Vec<&Scenario> = scenarios
        .iter()
        .filter(|(text, _)| text.contains(&named))
        .map(|(_, scenario)| scenario)
        .collect();
    let tried = library
        .clone()
        .with(with_status(document.clone(), Status::Tested, Vec::new()));
    !using.is_empty() && using.iter().all(|scenario| scenario.run(&tried).is_empty())
}

fn print(report: &Report) {
    let mut sets: Vec<(&String, &Counts)> = report.sets.iter().collect();
    sets.sort_by(|a, b| (&a.1.released, a.0).cmp(&(&b.1.released, b.0)));
    for (set, counts) in sets {
        let share = |count: u32| f64::from(count) / f64::from(counts.cards.max(1));
        println!(
            "{set} ({}): {} cards; {} written ({:.0} %), {} execute ({:.0} %), {} tested ({:.0} %); {} unread have a hand-written behaviour",
            counts.released,
            counts.cards,
            counts.written,
            100.0 * share(counts.written),
            counts.executes,
            100.0 * share(counts.executes),
            counts.tested,
            100.0 * share(counts.tested),
            counts.hand_written_fallback,
        );
        if counts.reworded > 0 {
            println!(
                "  reworded at Bloomburrow: {} cards; {} read the same both ways, {} read differently, {} unread before, {} unread after",
                counts.reworded,
                counts.reworded_same,
                counts.reworded_changed,
                counts.reworded_unread_before,
                counts.reworded_unread_after,
            );
        }
    }
    let mut unread: Vec<(&String, &u32)> = report.unread.iter().collect();
    unread.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (line, count) in unread.iter().take(10) {
        println!("unread on {count} cards: {line}");
    }
}
