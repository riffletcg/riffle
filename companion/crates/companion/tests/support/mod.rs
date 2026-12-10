//! Made-up logs in the form of Arena's, for the tests and for trying the companion without
//! a game client. Every name, id, token, and card number is invented.

#![allow(dead_code)]

use serde_json::{Value, json};

/// What a log holds that must never be kept, shown, or sent.
pub const PRIVATE: [&str; 6] = [
    "MADEUPUSER",
    "Made Up One",
    "Made Up Two",
    "made-up-token",
    "00000000-0000-4000-8000-00000000beef",
    "/made/up/path",
];

/// The seat the person whose log it is sits in, and their opponent's.
const OWN: u32 = 2;
const OTHER: u32 = 1;

pub struct Game {
    pub deck: Vec<u32>,
    pub on_the_play: bool,
    pub turns: u32,
    pub opponent: Vec<u32>,
    pub won: bool,
}

pub struct Match {
    pub number: u32,
    pub event: &'static str,
    pub began: i64,
    pub games: Vec<Game>,
}

fn line(label: &str, message: &Value) -> String {
    format!("[UnityCrossThreadLogger]1/2/2026 12:00:00 AM: {label}\n{message}\n")
}

fn call(label: &str, request: &Value) -> String {
    let call =
        json!({"id": "00000000-0000-4000-8000-000000000001", "request": request.to_string()});
    format!("[UnityCrossThreadLogger]==> {label} {call}\n")
}

fn answer(label: &str, answer: &Value) -> String {
    format!("<== {label}(00000000-0000-4000-8000-000000000002)\n{answer}\n")
}

/// What a client writes as it starts, with the names a log holds and no result may.
pub fn opening() -> String {
    let signed_in = json!({"authenticateResponse": {
        "clientId": "MADEUPUSER2",
        "sessionId": "00000000-0000-4000-8000-00000000beef",
        "screenName": "Made Up Two#00002",
    }});
    let request = json!({"ClientVersion": "2026.1.0.1", "Token": "made-up-token"});
    format!(
        "Mono path[0] = '/made/up/path/MTGA_Data/Managed'\n\
         Initialize engine version: 0000.0.0f0 (made up)\n\n\
         DETAILED LOGS: ENABLED\n{}{signed_in}\n",
        call("Authenticate", &request)
    )
}

pub fn inventory(gems: i64) -> String {
    let held = json!({"InventoryInfo": {"Gems": gems, "Gold": 3450, "WildCardRares": 3}});
    answer("StartHook", &held)
}

pub fn collection(cards: &[(u32, u32)]) -> String {
    let held: serde_json::Map<String, Value> = cards
        .iter()
        .map(|(card, count)| (card.to_string(), json!(count)))
        .collect();
    answer("PlayerInventory.GetPlayerCardsV3", &Value::Object(held))
}

pub fn rank(class: &str, level: u32) -> String {
    let rank = json!({
        "constructedClass": class, "constructedLevel": level, "constructedStep": 0,
        "limitedClass": "Silver", "limitedLevel": 4, "limitedStep": 0,
    });
    answer("Rank_GetCombinedRankInfo", &rank)
}

/// A pack shown in a draft against the computer, and the card taken from it when one was.
pub fn draft_pick(event: &str, pack: u32, pick: u32, shown: &[u32], taken: Option<u32>) -> String {
    let cards: Vec<String> = shown.iter().map(u32::to_string).collect();
    let status = json!({
        "Result": "Success", "EventName": event, "DraftStatus": "PickNext",
        "PackNumber": pack - 1, "PickNumber": pick - 1, "DraftPack": cards,
    });
    let status = json!({"CurrentModule": "BotDraft", "Payload": status.to_string()});
    let took = |card: u32| {
        let info = json!({
            "EventName": event, "CardId": card.to_string(),
            "PackNumber": pack - 1, "PickNumber": pick - 1,
        });
        call(
            "BotDraft_DraftPick",
            &json!({"EventName": event, "PickInfo": info}),
        )
    };
    answer("BotDraft_DraftStatus", &status) + &taken.map(took).unwrap_or_default()
}

impl Match {
    pub fn id(&self) -> String {
        format!("00000000-0000-4000-8000-{:012}", self.number)
    }

    fn room(&self, at: i64, state: &str, result: Option<Value>) -> String {
        let player = |seat: u32, name: &str| {
            json!({
                "userId": format!("MADEUPUSER{seat}"), "playerName": name,
                "systemSeatId": seat, "teamId": seat, "eventId": self.event,
            })
        };
        let players = [
            player(OTHER, "Made Up One#00001"),
            player(OWN, "Made Up Two#00002"),
        ];
        let mut room = json!({
            "gameRoomConfig": {"reservedPlayers": players, "matchId": self.id()},
            "stateType": state,
        });
        if let Some(result) = result {
            room["finalMatchResult"] = result;
        }
        let message = json!({
            "timestamp": at.to_string(),
            "matchGameRoomStateChangedEvent": {"gameRoomInfo": room},
        });
        line("MatchGameRoomStateChangedEvent", &message)
    }

    fn engine(&self, messages: Vec<Value>) -> String {
        let messages: Vec<Value> = messages
            .into_iter()
            .map(|mut message| {
                message["systemSeatIds"] = json!([OWN]);
                message
            })
            .collect();
        let label = format!("Match to {}: GreToClientEvent", self.id());
        line(
            &label,
            &json!({"greToClientEvent": {"greToClientMessages": messages}}),
        )
    }

    fn info(&self, game: usize, stage: &str, winners: &[u32]) -> Value {
        let results: Vec<Value> = winners
            .iter()
            .map(|team| json!({"scope": "MatchScope_Game", "winningTeamId": team}))
            .collect();
        json!({"matchID": self.id(), "gameNumber": game, "stage": stage, "results": results})
    }

    fn winners(&self, through: usize) -> Vec<u32> {
        let team = |game: &Game| if game.won { OWN } else { OTHER };
        self.games[..through].iter().map(team).collect()
    }

    pub fn begins(&self) -> String {
        self.room(self.began, "MatchGameRoomStateType_Playing", None)
    }

    /// A game from its first state to the turn it has reached, without its end.
    pub fn game_under_way(&self, number: usize) -> String {
        let game = &self.games[number - 1];
        let players = json!([
            {"systemSeatNumber": OTHER, "teamId": OTHER},
            {"systemSeatNumber": OWN, "teamId": OWN},
        ]);
        let first = if game.on_the_play { OWN } else { OTHER };
        let shown: Vec<Value> = game
            .opponent
            .iter()
            .map(|card| json!({"grpId": card, "type": "GameObjectType_Card", "ownerSeatId": OTHER}))
            .collect();
        let state = |state: Value| json!({"type": "GREMessageType_GameStateMessage", "gameStateMessage": state});
        let connect = json!({
            "type": "GREMessageType_ConnectResp",
            "connectResp": {"deckMessage": {"deckCards": game.deck, "sideboardCards": []}},
        });
        let start = state(json!({
            "gameInfo": self.info(number, "GameStage_Start", &[]),
            "players": players,
        }));
        let opened = state(json!({"turnInfo": {"turnNumber": 1, "activePlayer": first}}));
        let reached = state(json!({
            "turnInfo": {"turnNumber": game.turns, "activePlayer": first},
            "gameObjects": shown,
        }));
        self.engine(vec![connect, start]) + &self.engine(vec![opened, reached])
    }

    fn game_over(&self, number: usize) -> String {
        let info = self.info(number, "GameStage_GameOver", &self.winners(number));
        self.engine(vec![json!({
            "type": "GREMessageType_GameStateMessage",
            "gameStateMessage": {"gameInfo": info},
        })])
    }

    pub fn game(&self, number: usize) -> String {
        self.game_under_way(number) + &self.game_over(number)
    }

    pub fn ends(&self) -> String {
        let winners = self.winners(self.games.len());
        let won = winners.iter().filter(|team| **team == OWN).count() * 2 > winners.len();
        let mut results: Vec<Value> = winners
            .iter()
            .map(|team| json!({"scope": "MatchScope_Game", "winningTeamId": team}))
            .collect();
        let winner = if won { OWN } else { OTHER };
        results.push(json!({"scope": "MatchScope_Match", "winningTeamId": winner}));
        let result = json!({"matchId": self.id(), "resultList": results});
        let ended = self.began + 600_000;
        self.room(ended, "MatchGameRoomStateType_MatchCompleted", Some(result))
    }

    /// The whole match as a client writes it.
    pub fn played(&self) -> String {
        let games: String = (1..=self.games.len())
            .map(|number| self.game(number))
            .collect();
        self.begins() + &games + &self.ends()
    }
}

/// A match of one game with a deck of sixty copies of one card.
pub fn one_game(number: u32, deck: u32, on_the_play: bool, won: bool) -> Match {
    Match {
        number,
        event: "Ladder",
        began: 1_767_312_000_000 + i64::from(number) * 3_600_000,
        games: vec![Game {
            deck: vec![deck; 60],
            on_the_play,
            turns: 9,
            opponent: vec![80_001],
            won,
        }],
    }
}

/// A session in the parts a client would write it in: an inventory, a rank, a collection,
/// three picks of a draft whose first pack comes back round, six finished matches with two
/// decks, and a seventh match left under way.
pub fn session() -> Vec<String> {
    let event = "QuickDraft_ABC_20260101";
    let mut parts = vec![
        opening() + &inventory(1200) + &rank("Gold", 2),
        collection(&[(70_001, 4), (70_002, 1), (70_003, 2)]),
        draft_pick(event, 1, 1, &[91_001, 91_002, 91_003], Some(91_002)),
        draft_pick(event, 1, 2, &[91_011, 91_012], Some(91_011)),
        draft_pick(event, 1, 3, &[91_003], Some(91_003)),
    ];
    let results = [
        (7, true, true),
        (7, false, true),
        (7, true, false),
        (8, false, false),
        (8, true, true),
    ];
    for (number, (deck, on_the_play, won)) in (1..).zip(results) {
        let mut played = one_game(number, deck, on_the_play, won);
        played.games[0].opponent.push(80_003 + number % 2);
        parts.push(played.played());
    }
    let game = |on_the_play, won| Game {
        deck: [vec![70_001; 4], vec![70_002; 24], vec![70_003; 32]].concat(),
        on_the_play,
        turns: 9,
        opponent: vec![80_001, 80_002],
        won,
    };
    let best_of_three = Match {
        number: 6,
        event: "Traditional_Ladder",
        began: 1_767_340_000_000,
        games: vec![game(true, false), game(true, true), game(false, true)],
    };
    parts.push(best_of_three.played());
    parts.push(rank("Gold", 1));
    let under_way = Match {
        number: 7,
        games: vec![game(true, true)],
        ..best_of_three
    };
    parts.push(under_way.begins() + &under_way.game_under_way(1));
    parts
}
