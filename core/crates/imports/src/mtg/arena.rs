//! Magic: The Gathering Arena's log, `Player.log`.
//!
//! The log is lines of text. Most are the game engine's own chatter. The ones read here are
//! messages between the client and its servers, each a line of JSON or a label with JSON
//! after it:
//!
//! - `==> Label {"id": …, "request": "…"}` is a call the client made, with its arguments as
//!   JSON inside a string;
//! - `<== Label(id)` is the answer to a call, with its JSON on the same line or the next;
//! - a line that is one JSON object holding `matchGameRoomStateChangedEvent` says a match
//!   began or ended, and one holding `greToClientEvent` carries a game's states.
//!
//! The reader keeps the person's own games and leaves out everything that names an account,
//! a player, or a computer. A message it does not know, or cannot read, is counted.

use std::collections::{BTreeMap, BTreeSet};

use riffle_core_api::{
    CardCount, Code, Counter, GameLog, LoggedDeck, LoggedDraft, LoggedGame, LoggedInventory,
    LoggedMatch, LoggedPick, Problem, RankReading, Stamp,
};
use serde_json::{Map, Value};

type Object = Map<String, Value>;

/// A game while its states stream by.
#[derive(Default)]
struct Game {
    on_the_play: Option<bool>,
    winning_team: Option<u64>,
    turns: Option<u32>,
    mulligans: u32,
    deck: Option<LoggedDeck>,
    opponent_cards: BTreeSet<u32>,
}

/// A match while its messages stream by. Teams are known by seat, and who won by team.
#[derive(Default)]
struct Match {
    id: String,
    event: Option<String>,
    started_at: Option<i64>,
    seat: Option<u64>,
    teams: BTreeMap<u64, u64>,
    games: BTreeMap<u32, Game>,
    game: u32,
    next_deck: Option<LoggedDeck>,
    game_winners: Vec<u64>,
    winning_team: Option<u64>,
}

/// A draft while its packs and picks stream by, each pick under its pack and number.
struct Draft {
    key: String,
    event: String,
    picks: BTreeMap<(u32, u32), LoggedPick>,
}

/// What a line was.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    /// Something was read from it.
    Read,
    /// A message the reader does not know or could not read.
    Unknown,
    /// Not a message.
    Chatter,
}

#[derive(Default)]
struct Reader {
    client_version: Option<String>,
    matches: Vec<Match>,
    decks: Vec<LoggedDeck>,
    drafts: Vec<Draft>,
    ranks: Vec<RankReading>,
    inventories: Vec<LoggedInventory>,
    problems: Vec<Problem>,
    /// The event the person last joined, which names a draft among people.
    joined: Option<String>,
    /// The label of an answer whose JSON is on the next line.
    awaited: Option<String>,
}

fn number(value: &Value) -> Option<u32> {
    let parsed = || value.as_str()?.trim().parse().ok();
    value
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .or_else(parsed)
}

fn text(object: &Object, key: &str) -> Option<String> {
    object.get(key)?.as_str().map(str::to_owned)
}

fn object<'a>(value: &'a Value, key: &str) -> Option<&'a Object> {
    value.get(key)?.as_object()
}

fn list<'a>(object: &'a Object, key: &str) -> &'a [Value] {
    let list = object.get(key).and_then(Value::as_array);
    list.map_or(&[], Vec::as_slice)
}

/// JSON that the client wrote inside a string, or as it is when it did not.
fn unwrapped(value: &Value) -> Option<Value> {
    match value {
        Value::String(text) => serde_json::from_str(text).ok(),
        Value::Object(_) => Some(value.clone()),
        _ => None,
    }
}

fn counted(cards: impl IntoIterator<Item = (u32, u32)>) -> Vec<CardCount> {
    let mut counts = BTreeMap::new();
    for (card, count) in cards {
        let held: &mut u32 = counts.entry(card).or_default();
        *held = held.saturating_add(count);
    }
    let count = |(card, count)| CardCount { card, count };
    counts.into_iter().map(count).collect()
}

/// A deck as an event takes it: a list of cards with quantities for each part.
fn submitted(event: Option<String>, deck: &Object) -> LoggedDeck {
    let part = |key: &str| {
        let card =
            |card: &Value| Some((number(card.get("cardId")?)?, number(card.get("quantity")?)?));
        counted(list(deck, key).iter().filter_map(card))
    };
    LoggedDeck {
        event,
        main: part("MainDeck"),
        sideboard: part("Sideboard"),
        command: part("CommandZone"),
        companions: part("Companions"),
    }
}

/// A deck as a game takes it: every card of each part, one number for each copy.
fn connected(deck: &Object) -> LoggedDeck {
    let part = |key: &str| {
        counted(
            list(deck, key)
                .iter()
                .filter_map(number)
                .map(|card| (card, 1)),
        )
    };
    LoggedDeck {
        event: None,
        main: part("deckCards"),
        sideboard: part("sideboardCards"),
        command: part("commanderCards"),
        companions: Vec::new(),
    }
}

impl Match {
    fn game(&mut self) -> &mut Game {
        if self.game == 0 {
            self.game = 1;
        }
        let deck = &mut self.next_deck;
        self.games.entry(self.game).or_insert_with(|| Game {
            deck: deck.take(),
            ..Game::default()
        })
    }

    /// One message from the game's rules engine to the client.
    fn message(&mut self, message: &Object) {
        let seats = list(message, "systemSeatIds");
        if let Some(seat) = seats.first().and_then(Value::as_u64) {
            self.seat.get_or_insert(seat);
        }
        let deck = message
            .get("connectResp")
            .and_then(|connect| object(connect, "deckMessage"));
        if let Some(deck) = deck {
            self.next_deck = Some(connected(deck));
        }
        if let Some(state) = message.get("gameStateMessage").and_then(Value::as_object) {
            self.state(state);
        }
    }

    fn state(&mut self, state: &Object) {
        let info = state.get("gameInfo").and_then(Value::as_object);
        if let Some(number) = info.and_then(|info| number(info.get("gameNumber")?)) {
            self.game = number;
        }
        let seat = self.seat;
        for player in list(state, "players").iter().filter_map(Value::as_object) {
            let seated = player.get("systemSeatNumber").and_then(Value::as_u64);
            if let (Some(seated), Some(team)) =
                (seated, player.get("teamId").and_then(Value::as_u64))
            {
                self.teams.insert(seated, team);
            }
            let mulligans = player.get("mulliganCount").and_then(number);
            if let (true, Some(mulligans)) = (seated.is_some() && seated == seat, mulligans) {
                let game = self.game();
                game.mulligans = game.mulligans.max(mulligans);
            }
        }
        if let Some(turn) = state.get("turnInfo").and_then(Value::as_object) {
            let number = turn.get("turnNumber").and_then(number).unwrap_or(0);
            let active = turn.get("activePlayer").and_then(Value::as_u64);
            let game = self.game();
            if number >= 1 {
                game.turns = game.turns.max(Some(number));
            }
            if let (1, Some(active), Some(seat), None) = (number, active, seat, game.on_the_play) {
                game.on_the_play = Some(active == seat);
            }
        }
        for card in list(state, "gameObjects")
            .iter()
            .filter_map(Value::as_object)
        {
            let owner = card.get("ownerSeatId").and_then(Value::as_u64);
            let shown = text(card, "type").as_deref() == Some("GameObjectType_Card")
                && seat.is_some()
                && owner.is_some()
                && owner != seat;
            let card = card.get("grpId").and_then(number).filter(|card| *card > 0);
            if let (true, Some(card)) = (shown, card) {
                self.game().opponent_cards.insert(card);
            }
        }
        let over = info.filter(|info| text(info, "stage").as_deref() == Some("GameStage_GameOver"));
        let winner = over.and_then(|info| winners(list(info, "results"), "MatchScope_Game").pop());
        if let Some(winner) = winner {
            self.game().winning_team = Some(winner);
        }
    }

    /// The match as the person saw it, with each game won or lost by their own team.
    fn finish(self) -> LoggedMatch {
        let team = self.seat.and_then(|seat| self.teams.get(&seat).copied());
        let won = |winner: Option<u64>| Some(winner? == team?);
        let games = self.games.into_iter().map(|(number, game)| {
            let listed = (number as usize).checked_sub(1);
            let listed = listed.and_then(|at| self.game_winners.get(at).copied());
            LoggedGame {
                number,
                on_the_play: game.on_the_play,
                won: won(game.winning_team.or(listed)),
                turns: game.turns,
                mulligans: game.mulligans,
                deck: game.deck,
                opponent_cards: game.opponent_cards.into_iter().collect(),
            }
        });
        LoggedMatch {
            match_id: self.id,
            event: self.event,
            started_at: self.started_at,
            won: won(self.winning_team),
            games: games.collect(),
        }
    }
}

/// The teams that won, in order, among the results of one scope: a game or the match.
fn winners(results: &[Value], scope: &str) -> Vec<u64> {
    let winner = |result: &Value| {
        let result = result.as_object()?;
        let scoped = text(result, "scope").as_deref() == Some(scope);
        result.get("winningTeamId")?.as_u64().filter(|_| scoped)
    };
    results.iter().filter_map(winner).collect()
}

impl Reader {
    fn matched(&mut self, id: &str) -> &mut Match {
        let at = self.matches.iter().position(|one| one.id == id);
        let at = at.unwrap_or_else(|| {
            self.matches.push(Match {
                id: id.to_owned(),
                ..Match::default()
            });
            self.matches.len() - 1
        });
        &mut self.matches[at]
    }

    fn pick(&mut self, key: &str, event: Option<String>, pack: u32, pick: u32) -> &mut LoggedPick {
        let at = self.drafts.iter().position(|draft| draft.key == key);
        let at = at.unwrap_or_else(|| {
            self.drafts.push(Draft {
                key: key.to_owned(),
                event: event.or_else(|| self.joined.clone()).unwrap_or_default(),
                picks: BTreeMap::new(),
            });
            self.drafts.len() - 1
        });
        let new = || LoggedPick {
            pack,
            pick,
            shown: Vec::new(),
            picked: Vec::new(),
        };
        self.drafts[at]
            .picks
            .entry((pack, pick))
            .or_insert_with(new)
    }

    /// A match began or ended.
    fn room(&mut self, event: &Value, at: Option<i64>) -> Line {
        let Some(room) = object(event, "gameRoomInfo") else {
            return Line::Unknown;
        };
        let config = room.get("gameRoomConfig").and_then(Value::as_object);
        let result = room.get("finalMatchResult").and_then(Value::as_object);
        let id = config
            .and_then(|config| text(config, "matchId"))
            .or_else(|| text(result?, "matchId"));
        let Some(id) = id else {
            return Line::Unknown;
        };
        let found = self.matched(&id);
        let players = config.map_or(&[][..], |config| list(config, "reservedPlayers"));
        for player in players.iter().filter_map(Value::as_object) {
            let seat = player.get("systemSeatId").and_then(Value::as_u64);
            if let (Some(seat), Some(team)) = (seat, player.get("teamId").and_then(Value::as_u64)) {
                found.teams.insert(seat, team);
            }
            if found.event.is_none() {
                found.event = text(player, "eventId");
            }
        }
        if text(room, "stateType").as_deref() == Some("MatchGameRoomStateType_Playing") {
            found.started_at = found.started_at.or(at);
        }
        if let Some(result) = result {
            let results = list(result, "resultList");
            found.game_winners = winners(results, "MatchScope_Game");
            found.winning_team = winners(results, "MatchScope_Match").pop();
        }
        Line::Read
    }

    /// Messages from a game's rules engine. They belong to the match they name, or to the
    /// match that began last.
    fn engine(&mut self, event: &Value) -> Line {
        let Some(event) = event.as_object() else {
            return Line::Unknown;
        };
        let messages: Vec<&Object> = list(event, "greToClientMessages")
            .iter()
            .filter_map(Value::as_object)
            .collect();
        let named = messages.iter().find_map(|message| {
            let info = object(message.get("gameStateMessage")?, "gameInfo")?;
            text(info, "matchID")
        });
        let id = named.or_else(|| self.matches.last().map(|last| last.id.clone()));
        let (Some(id), false) = (id, messages.is_empty()) else {
            return Line::Unknown;
        };
        let found = self.matched(&id);
        for message in messages {
            found.message(message);
        }
        Line::Read
    }

    /// A call the client made.
    fn request(&mut self, label: &str, request: &Value) -> Line {
        let Some(request) = request.as_object() else {
            return Line::Unknown;
        };
        let version = ["ClientVersion", "clientVersion"]
            .iter()
            .find_map(|key| text(request, key));
        let versioned = version.is_some();
        self.client_version = self.client_version.take().or(version);
        let event = text(request, "EventName");
        match label {
            "Event_Join" => {
                self.joined = event;
                Line::Read
            }
            "Event_SetDeck" | "Event_SetDeckV2" => {
                let Some(deck) = request.get("Deck").and_then(Value::as_object) else {
                    return Line::Unknown;
                };
                self.decks.push(submitted(event, deck));
                Line::Read
            }
            // A draft against the computer counts packs and picks from nothing.
            "BotDraft_DraftPick" => {
                let Some(info) = request.get("PickInfo").and_then(Value::as_object) else {
                    return Line::Unknown;
                };
                let event = text(info, "EventName").or(event);
                self.picked(
                    event.clone().as_deref(),
                    event,
                    info,
                    "CardId",
                    "CardIds",
                    1,
                )
            }
            "Event_PlayerDraftMakePick" => {
                let key = text(request, "DraftId");
                self.picked(key.as_deref(), None, request, "GrpId", "GrpIds", 0)
            }
            _ if versioned => Line::Read,
            _ => Line::Unknown,
        }
    }

    /// The cards taken at one pick, named by one key or listed under another.
    fn picked(
        &mut self,
        key: Option<&str>,
        event: Option<String>,
        pick: &Object,
        one: &str,
        several: &str,
        from: u32,
    ) -> Line {
        let place = |key: &str| Some(number(pick.get(key)?)? + from);
        let pack = place("PackNumber").or_else(|| place("Pack"));
        let at = place("PickNumber").or_else(|| place("Pick"));
        let (Some(key), Some(pack), Some(at)) = (key, pack, at) else {
            return Line::Unknown;
        };
        let cards = list(pick, several).iter().chain(pick.get(one));
        let cards: Vec<u32> = cards.filter_map(number).collect();
        self.pick(key, event, pack, at).picked = cards;
        Line::Read
    }

    /// The cards shown at one pick of a draft.
    fn shown(&mut self, key: &str, event: Option<String>, pack: u32, pick: u32, cards: Vec<u32>) {
        self.pick(key, event, pack, pick).shown = cards;
    }

    /// The answer to a call.
    fn answer(&mut self, label: &str, answer: &Value) -> Line {
        let Some(fields) = answer.as_object() else {
            return Line::Unknown;
        };
        let mut line = Line::Unknown;
        if let Some(inventory) = fields.get("InventoryInfo").and_then(Value::as_object) {
            let counter = |(counter, value): (&String, &Value)| {
                let value = value.as_i64()?;
                Some(Counter {
                    counter: counter.clone(),
                    value,
                })
            };
            self.inventories.push(LoggedInventory {
                counters: inventory.iter().filter_map(counter).collect(),
                cards: Vec::new(),
            });
            line = Line::Read;
        }
        match label {
            "PlayerInventory.GetPlayerCardsV3" => {
                let payload = fields.get("payload").and_then(Value::as_object);
                let held =
                    |(card, count): (&String, &Value)| Some((card.parse().ok()?, number(count)?));
                let cards = counted(payload.unwrap_or(fields).iter().filter_map(held));
                if !cards.is_empty() {
                    self.inventories.push(LoggedInventory {
                        counters: Vec::new(),
                        cards,
                    });
                    line = Line::Read;
                }
            }
            "Rank_GetCombinedRankInfo" => {
                for ladder in ["constructed", "limited"] {
                    let field = |part: &str| fields.get(&format!("{ladder}{part}"));
                    let rank_class = field("Class").and_then(Value::as_str).map(str::to_owned);
                    if rank_class.is_some() {
                        self.ranks.push(RankReading {
                            ladder: ladder.to_owned(),
                            rank_class,
                            level: field("Level").and_then(number),
                            step: field("Step").and_then(number),
                        });
                        line = Line::Read;
                    }
                }
            }
            "BotDraft_DraftStatus" | "BotDraft_DraftPick" => {
                let status = fields.get("Payload").and_then(unwrapped);
                let status = status.as_ref().and_then(Value::as_object);
                let place = |key: &str| Some(number(status?.get(key)?)? + 1);
                let event = status.and_then(|status| text(status, "EventName"));
                if let (Some(status), Some(event), Some(pack), Some(pick)) =
                    (status, event, place("PackNumber"), place("PickNumber"))
                {
                    let cards: Vec<u32> = list(status, "DraftPack")
                        .iter()
                        .filter_map(number)
                        .collect();
                    if !cards.is_empty() {
                        self.shown(&event.clone(), Some(event), pack, pick, cards);
                    }
                    line = Line::Read;
                }
            }
            _ => {}
        }
        line
    }

    /// A pack passed to the person in a draft among people.
    fn notified(&mut self, notice: &Value) -> Line {
        let fields = notice.as_object();
        let place = |key: &str| number(fields?.get(key)?);
        let key = fields.and_then(|fields| text(fields, "draftId"));
        let cards = fields.and_then(|fields| text(fields, "PackCards"));
        let (Some(key), Some(pack), Some(pick), Some(cards)) =
            (key, place("SelfPack"), place("SelfPick"), cards)
        else {
            return Line::Unknown;
        };
        let cards = cards.split(',').filter_map(|card| card.trim().parse().ok());
        self.shown(&key, None, pack, pick, cards.collect());
        Line::Read
    }

    fn line(&mut self, line: &str) -> Line {
        let json = || {
            let from = line.find('{')?;
            let mut values = serde_json::Deserializer::from_str(&line[from..]).into_iter();
            values.next()?.ok()
        };
        let after = |mark: &str| Some(&line[line.find(mark)? + mark.len()..]);
        if let Some(label) = self.awaited.take()
            && line.trim_start().starts_with('{')
        {
            return json().map_or(Line::Unknown, |answer| self.answer(&label, &answer));
        }
        if line.contains("DETAILED LOGS: DISABLED") {
            let off = Problem::new(Code::ImportsDetailedLogsOff, "", &[]);
            if !self.problems.contains(&off) {
                self.problems.push(off);
            }
            return Line::Read;
        }
        if let Some(call) = after("==> ") {
            let label = call.split([' ', '{']).next().unwrap_or_default();
            let request = json().and_then(|call| unwrapped(call.get("request")?));
            return request.map_or(Line::Unknown, |request| self.request(label, &request));
        }
        if let Some(answered) = after("<== ") {
            let label = answered.split(['(', ' ', '{']).next().unwrap_or_default();
            return match json() {
                Some(answer) => self.answer(label, &answer),
                None if answered.contains('{') => Line::Unknown,
                None => {
                    self.awaited = Some(label.to_owned());
                    Line::Chatter
                }
            };
        }
        if after("Draft.Notify ").is_some() {
            return json().map_or(Line::Unknown, |notice| self.notified(&notice));
        }
        if !line.trim_start().starts_with('{') {
            return Line::Chatter;
        }
        let Some(message) = json() else {
            return Line::Unknown;
        };
        if let Some(event) = message.get("matchGameRoomStateChangedEvent") {
            let at = message
                .get("timestamp")
                .and_then(|at| at.as_str()?.parse().ok());
            self.room(event, at)
        } else if let Some(event) = message.get("greToClientEvent") {
            self.engine(event)
        } else {
            Line::Unknown
        }
    }
}

/// Read an Arena log into the person's own games.
pub fn parse(bytes: &[u8]) -> GameLog {
    let log = String::from_utf8_lossy(bytes);
    let mut reader = Reader::default();
    let (mut lines, mut unknown) = (0_u32, 0_u32);
    for line in log.lines().filter(|line| !line.trim().is_empty()) {
        lines = lines.saturating_add(1);
        if reader.line(line) == Line::Unknown {
            unknown = unknown.saturating_add(1);
        }
    }
    let draft = |draft: Draft| LoggedDraft {
        event: draft.event,
        picks: draft.picks.into_values().collect(),
    };
    GameLog {
        stamp: Stamp::new(None),
        client: "arena".to_owned(),
        client_version: reader.client_version,
        matches: reader.matches.into_iter().map(Match::finish).collect(),
        decks: reader.decks,
        drafts: reader.drafts.into_iter().map(draft).collect(),
        ranks: reader.ranks,
        inventories: reader.inventories,
        lines,
        unknown,
        problems: reader.problems,
    }
}
