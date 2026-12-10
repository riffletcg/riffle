//! The Arena log reader, on a made-up log and on lines that go wrong.

use proptest::prelude::*;
use riffle_core_api::{CardCount, Code, GameLog, to_json};
use riffle_core_imports::mtg::arena::parse;

const SAMPLE: &str = include_str!("../../../contracts/imports/arena/sample.log");

fn sample() -> GameLog {
    parse(SAMPLE.as_bytes())
}

fn counts(cards: &[CardCount]) -> Vec<(u32, u32)> {
    cards.iter().map(|card| (card.card, card.count)).collect()
}

#[test]
fn a_match_is_read_with_each_game_from_the_persons_own_seat() {
    let log = sample();
    let [played] = &log.matches[..] else {
        panic!("one match was played: {:?}", log.matches);
    };
    assert_eq!(played.match_id, "00000000-0000-4000-8000-000000000900");
    assert_eq!(played.event.as_deref(), Some("Traditional_Ladder"));
    assert_eq!(played.started_at, Some(1_767_312_000_000));
    assert_eq!(played.won, Some(true));
    let games: Vec<_> = played
        .games
        .iter()
        .map(|game| {
            (
                game.number,
                game.on_the_play,
                game.won,
                game.turns,
                game.mulligans,
            )
        })
        .collect();
    assert_eq!(
        games,
        [
            (1, Some(false), Some(false), Some(9), 0),
            (2, Some(true), Some(true), Some(7), 1),
            (3, Some(false), Some(true), Some(12), 0),
        ]
    );
}

#[test]
fn a_game_holds_the_deck_it_was_played_with_and_the_cards_the_opponent_showed() {
    let log = sample();
    let games = &log.matches[0].games;
    let first = games[0].deck.as_ref().expect("the first game's deck");
    assert_eq!(counts(&first.main), [(70001, 4), (70002, 1), (70003, 2)]);
    assert_eq!(counts(&first.sideboard), [(70004, 2)]);
    let second = games[1].deck.as_ref().expect("the second game's deck");
    assert_eq!(
        counts(&second.main),
        [(70001, 4), (70002, 1), (70003, 1), (70004, 1)]
    );
    // A token, a card with no number, and the person's own cards are not the opponent's.
    assert_eq!(games[0].opponent_cards, [80001, 80002]);
    assert_eq!(games[1].opponent_cards, [80004]);
}

#[test]
fn a_submitted_deck_is_read_with_like_cards_counted_together() {
    let log = sample();
    let [deck] = &log.decks[..] else {
        panic!("one deck was submitted: {:?}", log.decks);
    };
    assert_eq!(deck.event.as_deref(), Some("Traditional_Ladder"));
    assert_eq!(counts(&deck.main), [(70001, 5), (70002, 1), (70003, 2)]);
    assert_eq!(counts(&deck.sideboard), [(70004, 2)]);
}

#[test]
fn both_kinds_of_draft_are_read_with_packs_and_picks_counted_from_one() {
    let log = sample();
    let picks = |at: usize| -> Vec<_> {
        let picks = log.drafts[at].picks.iter();
        picks
            .map(|pick| {
                (
                    pick.pack,
                    pick.pick,
                    pick.shown.clone(),
                    pick.picked.clone(),
                )
            })
            .collect()
    };
    assert_eq!(log.drafts[0].event, "PremierDraft_ABC_20260101");
    assert_eq!(
        picks(0),
        [
            (1, 1, vec![90001, 90002, 90003], vec![90002]),
            (1, 2, vec![90011, 90012], vec![90011]),
        ]
    );
    assert_eq!(log.drafts[1].event, "QuickDraft_ABC_20260101");
    assert_eq!(
        picks(1),
        [
            (1, 1, vec![91001, 91002, 91003], vec![91002]),
            (1, 2, vec![91011, 91012], vec![91011, 91012]),
        ]
    );
}

#[test]
fn ranks_and_what_the_person_holds_are_read() {
    let log = sample();
    let ranks: Vec<_> = log
        .ranks
        .iter()
        .map(|rank| {
            (
                rank.ladder.as_str(),
                rank.rank_class.as_deref(),
                rank.level,
                rank.step,
            )
        })
        .collect();
    assert_eq!(
        ranks,
        [
            ("constructed", Some("Gold"), Some(2), Some(3)),
            ("limited", Some("Silver"), Some(4), Some(0)),
        ]
    );
    let counters = &log.inventories[0].counters;
    let gems = counters.iter().find(|counter| counter.counter == "Gems");
    assert_eq!(gems.map(|gems| gems.value), Some(1200));
    assert_eq!(
        counters.len(),
        8,
        "every whole number is a counter: {counters:?}"
    );
    assert_eq!(
        counts(&log.inventories[1].cards),
        [(70001, 4), (70002, 1), (70003, 2)]
    );
    assert_eq!(log.client_version.as_deref(), Some("2026.1.0.1"));
}

#[test]
fn messages_the_reader_does_not_know_are_counted_and_stop_nothing() {
    let log = sample();
    // The account's sign-in answer, a call for quests and its answer, and a line cut short.
    assert_eq!(log.unknown, 4);
    assert_eq!(
        log.lines,
        u32::try_from(SAMPLE.lines().filter(|line| !line.is_empty()).count()).unwrap()
    );
    assert!(log.problems.is_empty());
}

#[test]
fn nothing_that_names_a_player_or_an_account_is_kept() {
    let json = to_json(&sample());
    for private in ["Synthetic", "SYNTHETICUSER", "synthetic-token", "sessionId"] {
        assert!(!json.contains(private), "{private} is in {json}");
    }
}

#[test]
fn a_log_with_detailed_logs_off_says_so_once() {
    let log = parse(b"DETAILED LOGS: DISABLED\nnoise\nDETAILED LOGS: DISABLED\n");
    assert_eq!(log.problems.len(), 1);
    assert_eq!(log.problems[0].code, Code::ImportsDetailedLogsOff.as_str());
    assert_eq!((log.lines, log.unknown), (3, 0));
    assert!(log.matches.is_empty());
}

#[test]
fn a_game_with_no_seat_named_has_no_winner() {
    let log = parse(
        br#"{"timestamp":"5","matchGameRoomStateChangedEvent":{"gameRoomInfo":{"stateType":"MatchGameRoomStateType_MatchCompleted","finalMatchResult":{"matchId":"m","resultList":[{"scope":"MatchScope_Match","winningTeamId":1}]}}}}"#,
    );
    assert_eq!(log.matches[0].match_id, "m");
    assert_eq!(log.matches[0].won, None);
    assert_eq!(log.matches[0].started_at, None);
}

#[test]
fn an_answer_on_the_line_of_its_label_is_read() {
    let log =
        parse(br#"<== Rank_GetCombinedRankInfo(1) {"limitedClass":"Bronze","limitedLevel":"4"}"#);
    assert_eq!(log.ranks[0].rank_class.as_deref(), Some("Bronze"));
    assert_eq!(log.ranks[0].level, Some(4));
    assert_eq!(log.ranks[0].step, None);
}

#[test]
fn bytes_that_are_not_text_are_read_around() {
    let mut bytes = b"\xff\xfe broken \x80\n".to_vec();
    bytes.extend_from_slice(SAMPLE.as_bytes());
    assert_eq!(parse(&bytes).matches, sample().matches);
}

proptest! {
    #[test]
    fn any_bytes_are_read_without_failing(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let log = parse(&bytes);
        prop_assert!(log.unknown <= log.lines);
    }

    #[test]
    fn a_log_cut_anywhere_is_read_without_failing(cut in 0..SAMPLE.len()) {
        let log = parse(&SAMPLE.as_bytes()[..cut]);
        prop_assert!(log.unknown <= log.lines);
        prop_assert!(log.matches.len() <= 1);
    }

    #[test]
    fn a_log_with_any_line_dropped_is_read_without_failing(dropped in 0_usize..60) {
        let kept: Vec<&str> = SAMPLE.lines().enumerate().filter(|(at, _)| *at != dropped).map(|(_, line)| line).collect();
        let log = parse(kept.join("\n").as_bytes());
        prop_assert!(log.unknown <= log.lines);
    }
}
