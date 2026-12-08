// Run every contract vector through the Swift binding.
//
// Each vector's results are written as the core writes them, compared without their stamps
// with the vector's `expected`, and written to `target/contracts/swift/` under the contract
// file's own path, where they are compared byte for byte with the Rust run's.

import Foundation
import Testing

import RiffleCore

/// The folder that holds the core, found from this file's place in the repository.
private let core = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
private let contracts = core.appendingPathComponent("contracts")
private let out = core.deletingLastPathComponent().appendingPathComponent("target/contracts")

private typealias Object = [String: Any]

/// A value of a vector, compared as JSON whatever the order of an object's keys.
private func json(_ text: String) throws -> NSObject {
    let data = Data(text.utf8)
    return try JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed]) as! NSObject
}

/// A value as the text of its JSON, as the vectors give a row's contents: keys in order,
/// and nothing between.
private func written(_ value: Any) throws -> String {
    let options: JSONSerialization.WritingOptions = [.sortedKeys, .withoutEscapingSlashes, .fragmentsAllowed]
    let data = try JSONSerialization.data(withJSONObject: value, options: options)
    return String(decoding: data, as: UTF8.self)
}

private func read(_ path: String) throws -> String {
    try String(contentsOf: contracts.appendingPathComponent(path), encoding: .utf8)
}

private func readVectors(_ path: String) throws -> [Object] {
    try read(path).split(separator: "\n").map { try json(String($0)) as! Object }
}

/// A line of results as the vectors hold it, without the stamp of each result.
private func unstamped(_ line: String) throws -> NSObject {
    let unstamp = { (result: Any) -> Any in
        guard var result = result as? Object else { return result }
        if let stamp = result.removeValue(forKey: "stamp") as? Object {
            #expect(stamp["core_version"] as? String == version())
        }
        return result
    }
    let value = try json(line)
    if let results = value as? [Any] {
        return results.map(unstamp) as NSArray
    }
    return unstamp(value) as! NSObject
}

/// The results of one vector that gives several, as one line: a JSON array.
private func together(_ results: [String]) -> String {
    "[" + results.joined(separator: ",") + "]"
}

/// Write the lines of results a contract file gave, under the file's own path.
private func record(_ path: String, _ lines: [String]) throws {
    let file = out.appendingPathComponent("swift/\(path)")
    try FileManager.default.createDirectory(
        at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
    try lines.map { $0 + "\n" }.joined().write(to: file, atomically: true, encoding: .utf8)
}

// The records a vector gives as JSON, built as the binding's own.

private func text(_ object: Object, _ key: String) -> String {
    object[key] as! String
}

private func number(_ object: Object, _ key: String) -> UInt32 {
    (object[key] as! NSNumber).uint32Value
}

private func optionalNumber(_ object: Object, _ key: String) -> UInt32? {
    (object[key] as? NSNumber)?.uint32Value
}

private func double(_ object: Object, _ key: String) -> Double {
    (object[key] as! NSNumber).doubleValue
}

private func texts(_ object: Object, _ key: String) -> [String] {
    object[key] as? [String] ?? []
}

private func list<T>(_ object: Object, _ key: String, _ build: (Object) -> T) -> [T] {
    (object[key] as? [Object] ?? []).map(build)
}

private func counts(_ object: Object, _ key: String) -> [String: UInt32] {
    (object[key] as! [String: NSNumber]).mapValues(\.uint32Value)
}

/// A value of a row, by the kind of JSON it is: a boolean before a number, and a whole
/// number before one with a fraction.
private func value(_ given: Any) -> Value {
    switch given {
    case let number as NSNumber where CFGetTypeID(number) == CFBooleanGetTypeID():
        return .boolean(number.boolValue)
    case let number as NSNumber where CFNumberIsFloatType(number):
        return .number(number.doubleValue)
    case let number as NSNumber:
        return .integer(number.int64Value)
    case let text as String:
        return .text(text)
    case let texts as [String]:
        return .texts(texts)
    case let map as [String: String]:
        return .map(map)
    default:
        fatalError("no value \(given)")
    }
}

private func values(_ object: Object, _ key: String) -> [String: Value] {
    (object[key] as! Object).mapValues(value)
}

private func nameRow(_ given: Object) -> NameRow {
    NameRow(itemId: text(given, "item_id"), name: text(given, "name"), qualifier: given["qualifier"] as? String)
}

private func productRow(_ given: Object) -> ProductRow {
    ProductRow(
        productId: text(given, "product_id"), itemId: text(given, "item_id"), setCode: text(given, "set_code"),
        collectorNumber: text(given, "collector_number"), externalIds: texts(given, "external_ids"),
        cardId: given["card_id"] as? String, edition: given["edition"] as? String,
        artVariation: given["art_variation"] as? String, frame: given["frame"] as? String,
        border: given["border"] as? String, promo: given["promo"] as? Bool, pitch: optionalNumber(given, "pitch"))
}

private func row(_ given: Object) -> RiffleCore.Row {
    Row(id: text(given, "id"), fields: values(given, "fields"))
}

private func tableRow(_ given: Object) -> TableRow {
    TableRow(columns: values(given, "columns"))
}

private func playedTable(_ given: Object) -> PlayedTable {
    PlayedTable(
        first: given["first"] as? String, second: given["second"] as? String,
        firstWins: optionalNumber(given, "first_wins"), secondWins: optionalNumber(given, "second_wins"),
        drawnGames: optionalNumber(given, "drawn_games") ?? 0)
}

private func projection(_ given: Object) -> Projection {
    let scoring = given["scoring"] as! Object
    let tiebreakers: [String: Tiebreaker] = [
        "opponents_match_win": .opponentsMatchWin, "game_win": .gameWin, "opponents_game_win": .opponentsGameWin,
        "opponents_opponents_match_win": .opponentsOpponentsMatchWin, "cumulative_match_points": .cumulativeMatchPoints,
        "match_loss": .matchLoss, "opponents_match_loss": .opponentsMatchLoss,
        "opponents_cumulative_match_points": .opponentsCumulativeMatchPoints, "random": .random,
    ]
    let rules = list(scoring, "tiebreakers") {
        TiebreakerRule(tiebreaker: tiebreakers[text($0, "tiebreaker")]!, floor: double($0, "floor"))
    }
    let rates = (given["rates"] as? Object).map {
        MatchRates(win: double($0, "win"), draw: double($0, "draw"), loss: double($0, "loss"))
    }
    return Projection(
        scoring: Scoring(
            win: number(scoring, "win"), draw: number(scoring, "draw"), bye: number(scoring, "bye"),
            byeIsPlayed: scoring["bye_is_played"] as! Bool, tiebreakers: rules),
        rounds: number(given, "rounds"), cut: number(given, "cut"), rates: rates, player: given["player"] as? String,
        runs: number(given, "runs"), seed: number(given, "seed"))
}

private func spaceKey(_ given: Object) -> SpaceKey {
    SpaceKey(keyId: text(given, "key_id"), key: text(given, "key"))
}

private func keyring(_ given: Object) -> Keyring {
    Keyring(current: text(given, "current"), keys: list(given, "keys", spaceKey), readable: texts(given, "readable"))
}

private func operation(_ given: Object) throws -> RiffleCore.Operation {
    Operation(
        entity: text(given, "entity"), rowId: given["row_id"] as? String, operation: text(given, "operation"),
        fields: try written(given["fields"]!))
}

private func hybrid(_ given: Object) -> Hybrid {
    Hybrid(kinds: texts(given, "kinds"), generic: number(given, "generic"), life: given["life"] as! Bool)
}

private func kdfParams(_ given: Object) -> KdfParams {
    KdfParams(
        algorithm: text(given, "algorithm"), memoryKib: number(given, "memory_kib"),
        iterations: number(given, "iterations"), parallelism: number(given, "parallelism"),
        salt: text(given, "salt"))
}

/// A game's fixture release, or an empty one for a game with none.
private func fixture(_ game: String) throws -> Object {
    let path = "fixtures/\(game).json"
    guard FileManager.default.fileExists(atPath: contracts.appendingPathComponent(path).path) else {
        return [:]
    }
    return try json(read(path)) as! Object
}

/// A vector's list as read, with the identifiers a host already holds for its lines.
private func listed(_ vector: Object) -> ListText {
    var listed = parseList(game: text(vector, "game"), text: text(vector, "input"))
    for (at, id) in (vector["external_ids"] as? [Any] ?? []).enumerated() {
        listed.entries[at].externalId = id as? String
    }
    return listed
}

private func resolved(_ vector: Object, _ release: String?) throws -> ResolvedList {
    let given = try fixture(text(vector, "game"))
    return resolveList(
        list: listed(vector), names: list(given, "names", nameRow), products: list(given, "products", productRow),
        release: release)
}

/// The release a vector is matched against, as an index of it and as the names and products
/// a host gives the one-shot function. The release is the game's fixture, or the tables the
/// vector gives, which an index built from them joins: the function is then given the names
/// and products of the items the joined dataset names collectible, as a host gives them.
private func release(_ vector: Object) throws -> (SearchIndex, [NameRow], [ProductRow]) {
    let game = text(vector, "game")
    if vector["items"] != nil {
        let index = SearchIndex.fromTables(
            game: game, release: "fixture", items: list(vector, "items", tableRow),
            printings: list(vector, "printings", tableRow), names: list(vector, "names", tableRow))
        let dataset = index.dataset()
        let collectible = Set(dataset.collectible)
        return (
            index, dataset.names.filter { collectible.contains($0.itemId) },
            dataset.products.filter { collectible.contains($0.itemId) }
        )
    }
    let given = try fixture(game)
    let (names, products) = (list(given, "names", nameRow), list(given, "products", productRow))
    let index = SearchIndex(
        game: game, release: "fixture", rows: list(given, "rows", row), names: names, products: products)
    return (index, names, products)
}

/// A vector's list resolved with the function and with an index of the same release, which
/// agree.
private func resolvedByIndex(_ vector: Object) throws -> String {
    let (index, names, products) = try release(vector)
    let read = listed(vector)
    let byIndex = resolvedListToJson(result: index.resolveList(list: read))
    #expect(
        byIndex
            == resolvedListToJson(result: resolveList(list: read, names: names, products: products, release: "fixture")))
    return byIndex
}

/// A vector's collection matched with the function and with an index of the same release,
/// which agree.
private func matched(_ vector: Object) throws -> String {
    let (index, names, products) = try release(vector)
    let collection = readCollection(text: text(vector, "text"), currency: vector["currency"] as? String)
    let byIndex = resolvedListToJson(result: index.matchCollection(collection: collection))
    let once = matchCollection(
        collection: collection, game: text(vector, "game"), names: names, products: products, release: "fixture")
    #expect(byIndex == resolvedListToJson(result: once), "\(text(vector, "name"))")
    return byIndex
}

private func checked(_ vector: Object) throws -> String {
    let document =
        if let example = vector["format"] as? String {
            try read("format/examples/\(example).json")
        } else {
            try written(vector["format"]!)
        }
    let rows = list(try fixture(text(vector, "game")), "rows", row)
    let check = checkList(
        list: try resolved(vector, nil), format: document, items: rows, market: text(vector, "market"),
        release: nil)
    return checkToJson(result: check)
}

/// How a search vector is answered: with its game's index, built once for every search vector
/// of the game, and with the one-shot search, which agree.
private func searcher() -> (Object) throws -> String {
    var indexes: [String: SearchIndex] = [:]
    return { vector in
        let (game, query) = (text(vector, "game"), text(vector, "query"))
        let given = try fixture(game)
        let rows = list(given, "rows", row)
        let index =
            indexes[game]
            ?? SearchIndex(
                game: game, release: nil, rows: rows, names: list(given, "names", nameRow),
                products: list(given, "products", productRow))
        indexes[game] = index
        let byIndex = matchesToJson(result: index.search(text: query))
        #expect(byIndex == matchesToJson(result: search(game: game, text: query, rows: rows, release: nil)))
        return byIndex
    }
}

/// A vector's items ordered with the one-shot function and with an index of them, which agree.
private func ordered(_ vector: Object) -> String {
    let items = list(vector, "items") { NamedItem(id: text($0, "id"), name: text($0, "name")) }
    let asked = vector["asked"] as? String
    let index = SearchIndex(
        game: "mtg", release: nil, rows: items.map { Row(id: $0.id, fields: [:]) },
        names: items.map { NameRow(itemId: $0.id, name: $0.name, qualifier: nil) }, products: [])
    let plain = orderedToJson(result: orderItems(asked: asked, items: items))
    #expect(orderedToJson(result: index.orderItems(asked: asked, ids: items.map(\.id))) == plain)
    return plain
}

/// The win rate an archetype can expect against each of a vector's fields, from one
/// ResampledMatchups of its matches, each equal to the one-shot function's: one result for one
/// field, and an array for several.
private func weighed(_ vector: Object) -> String {
    let archetype = text(vector, "archetype")
    let matchups = list(vector, "matchups") {
        Matchup(opponent: text($0, "opponent"), wins: number($0, "wins"), losses: number($0, "losses"))
    }
    let share = { (given: Object) in FieldShare(archetype: text(given, "archetype"), weight: double(given, "weight")) }
    let fields = (vector["fields"] as? [[Object]])?.map { $0.map(share) } ?? [list(vector, "field", share)]
    let resampled = ResampledMatchups(archetype: archetype, matchups: matchups)
    let results = fields.map { field in
        let byResampled = expectedWinRateToJson(result: resampled.expectedWinRate(field: field))
        let once = expectedWinRate(archetype: archetype, matchups: matchups, field: field)
        #expect(byResampled == expectedWinRateToJson(result: once))
        return byResampled
    }
    return vector["fields"] == nil ? results[0] : together(results)
}

private func mathematics(_ vector: Object) -> String {
    let (population, wanted) = ({ number(vector, "population") }, { number(vector, "wanted") })
    let (successes, draws) = ({ number(vector, "successes") }, { number(vector, "draws") })
    switch text(vector, "function") {
    case "cards_seen":
        let seen = cardsSeen(
            hand: number(vector, "hand"), turn: number(vector, "turn"), onThePlay: vector["on_the_play"] as! Bool)
        return cardsSeenToJson(result: seen)
    case "draw":
        return oddsToJson(result: draw(population: population(), successes: successes(), draws: draws(), wanted: wanted()))
    case "draw_table":
        return distributionToJson(result: drawTable(population: population(), successes: successes(), draws: draws()))
    case "draw_groups":
        let groups = list(vector, "groups") {
            CardGroup(size: number($0, "size"), atLeast: number($0, "at_least"), atMost: optionalNumber($0, "at_most"))
        }
        return chanceToJson(result: drawGroups(population: population(), groups: groups, draws: draws()))
    case "mulligans":
        let looks = list(vector, "looks") {
            Look(cards: number($0, "cards"), keepAtLeast: number($0, "keep_at_least"), keepAtMost: number($0, "keep_at_most"))
        }
        return mulligansToJson(result: mulligans(population: population(), wanted: wanted(), looks: looks))
    case "castable":
        let sources = list(vector, "sources") { Source(makes: texts($0, "makes"), count: number($0, "count")) }
        let given = vector["cost"] as! Object
        let cost = Cost(
            kinds: counts(given, "kinds"), generic: number(given, "generic"), hybrid: list(given, "hybrid", hybrid))
        let seen = number(vector, "seen")
        return castabilityToJson(result: castable(population: population(), sources: sources, cost: cost, seen: seen))
    case "mana_cost":
        return manaCostToJson(result: manaCost(text: text(vector, "text")))
    case "bootstrap":
        return bootstrapToJson(result: bootstrap())
    case "expected_win_rate", "resampled_matchups":
        return weighed(vector)
    case "wilson":
        let count = { (key: String) in (vector[key] as! NSNumber).uint64Value }
        return proportionToJson(result: wilson(successes: count("successes"), n: count("n")))
    case "ledger_gains":
        let transactions = list(vector, "transactions") {
            Record(
                id: text($0, "id"), version: number($0, "version"), record: text($0, "record"), quantity: nil,
                current: nil, pending: $0["pending"] as! Bool)
        }
        return gainsToJson(result: ledgerGains(transactions: transactions))
    case let function:
        fatalError("no function \(function)")
    }
}

private func measured(_ vector: Object) -> String {
    switch text(vector, "function") {
    case "list_swaps":
        return swapsToJson(result: listSwaps(zones: list(vector, "zones") { Zone(cards: counts($0, "cards")) }))
    case "list_shape":
        let cards = list(vector, "cards") {
            ShapeCard(
                count: number($0, "count"), typeLine: $0["type_line"] as? String, manaValue: double($0, "mana_value"),
                basic: $0["basic"] as! Bool)
        }
        return shapeToJson(result: listShape(cards: cards))
    case "shape_distance":
        let shape = { (key: String) in (vector[key] as! [NSNumber]).map(\.doubleValue) }
        return distanceToJson(result: shapeDistance(a: shape("a"), b: shape("b")))
    case let function:
        fatalError("no function \(function)")
    }
}

private func paired(_ vector: Object) -> String {
    let event = { (texts(vector, "players"), list(vector, "tables", playedTable)) }
    // Standings and pairing read the game's own scoring, as a host does.
    let scored = { (scoring(game: text(vector, "game")).scoring!, number(vector, "seed")) }
    switch text(vector, "function") {
    case "scoring":
        return gameScoringToJson(result: scoring(game: text(vector, "game")))
    case "recommended_plan":
        let plan = recommendedPlan(
            game: text(vector, "game"), players: number(vector, "players"),
            draftPlayoff: vector["draft_playoff"] as? Bool ?? false)
        return eventPlanToJson(result: plan)
    case "pair_round":
        let ((players, tables), (scoring, seed)) = (event(), scored())
        return roundToJson(result: pairRound(players: players, tables: tables, scoring: scoring, seed: seed))
    case "standings":
        let ((players, tables), (scoring, seed)) = (event(), scored())
        return standingsToJson(result: standings(players: players, tables: tables, scoring: scoring, seed: seed))
    case "cut_odds":
        let (players, tables) = event()
        let odds = cutOdds(players: players, tables: tables, projection: projection(vector["projection"] as! Object))
        return cutOddsToJson(result: odds)
    case let function:
        fatalError("no function \(function)")
    }
}

private func normalized(_ vector: Object) -> String {
    let input = text(vector, "input")
    switch text(vector, "form") {
    case "fold":
        return normalizedToJson(result: foldName(name: input))
    case "seed":
        return normalizedToJson(result: seedName(name: input))
    case "handle":
        return normalizedToJson(result: normalizeHandle(handle: input))
    case let form:
        fatalError("no form \(form)")
    }
}

private func scanned(_ vector: Object) -> String {
    let (read, session) = (vector["signals"] as! Object, vector["settings"] as! Object)
    let signals = Signals(
        code: read["code"] as? String, number: read["number"] as? String, language: read["language"] as? String)
    let settings = ScanSettings(
        mode: text(session, "mode") == "ask" ? .ask : .firstMatch, setLock: session["set_lock"] as? String,
        languageLock: session["language_lock"] as? String, candidates: number(session, "candidates"))
    let scan = recognize(name: "contract", fingerprint: text(vector, "fingerprint"), signals: signals, settings: settings)
    return scanToJson(result: scan)
}

private func printing(_ given: Object) -> Printing {
    Printing(
        game: text(given, "game"), cardId: given["card_id"] as? String, name: text(given, "name"),
        setCode: text(given, "set_code"), edition: given["edition"] as? String,
        collectorNumber: given["collector_number"] as? String, artVariation: given["art_variation"] as? String,
        pitch: optionalNumber(given, "pitch"), language: text(given, "language"),
        frame: given["frame"] as? String, border: given["border"] as? String, promo: given["promo"] as? Bool)
}

private func holding(_ given: Any?) -> Holding? {
    guard let given = given as? Object else { return nil }
    let conditions: [String: Condition] = [
        "near_mint": .nearMint, "lightly_played": .lightlyPlayed, "moderately_played": .moderatelyPlayed,
        "heavily_played": .heavilyPlayed, "damaged": .damaged,
    ]
    return Holding(
        printing: printing(given["printing"] as! Object), finish: text(given, "finish"),
        condition: (given["condition"] as? String).map { conditions[$0]! })
}

private func productPrinting(_ given: Object) -> ProductPrinting {
    ProductPrinting(
        productId: text(given, "product_id"), itemId: text(given, "item_id"),
        printing: printing(given["printing"] as! Object))
}

private func money(_ given: Any?) -> Money? {
    (given as? Object).map { Money(amount: text($0, "amount"), currency: text($0, "currency")) }
}

private func problem(_ given: Object) -> Problem {
    Problem(
        code: text(given, "code"), severity: text(given, "severity") == "warning" ? .warning : .error,
        path: text(given, "path"), params: (given["params"] as? Object ?? [:]).mapValues(value))
}

private func lot(_ given: Object) -> Lot {
    Lot(
        id: text(given, "id"), holding: holding(given["holding"])!, quantity: number(given, "quantity"),
        firstSaved: text(given, "first_saved"), lastChanged: text(given, "last_changed"),
        newestScan: given["newest_scan"] as? String)
}

private func scanRecord(_ given: Object) -> ScanRecord {
    let decisions: [String: Decision] = ["accepted": .accepted, "asked": .asked, "refused": .refused]
    return ScanRecord(
        id: text(given, "id"), scannedAt: text(given, "scanned_at"), decision: decisions[text(given, "decision")]!,
        offered: holding(given["offered"]), score: (given["score"] as? NSNumber)?.doubleValue,
        method: text(given, "method"), saved: holding(given["saved"]), lotId: given["lot_id"] as? String,
        corrected: given["corrected"] as! Bool)
}

private func savedCards(_ vector: Object) throws -> String {
    switch text(vector, "function") {
    case "collection_csv":
        return fileTextToJson(result: collectionCsv(lots: list(vector, "lots", lot)))
    case "scan_trace_csv":
        return fileTextToJson(result: scanTraceCsv(scans: list(vector, "scans", scanRecord)))
    case "printings_file":
        return fileTextToJson(result: printingsFile(printings: list(vector, "printings", productPrinting)))
    case "printing_choices":
        return printingChoicesToJson(result: printingChoices(game: text(vector, "game")))
    case "read_printings":
        return printingsToJson(result: readPrintings(game: text(vector, "game"), text: text(vector, "text")))
    case "read_collection":
        return collectionToJson(
            result: readCollection(text: text(vector, "text"), currency: vector["currency"] as? String))
    case "match_collection":
        return try matched(vector)
    case "is_same_printing":
        return try written(
            isSamePrinting(a: printing(vector["a"] as! Object), b: printing(vector["b"] as! Object)))
    case "is_same_holding":
        return try written(isSameHolding(a: holding(vector["a"])!, b: holding(vector["b"])!))
    case "index_from_printings":
        let printings = list(vector, "printings", productPrinting)
        let index = SearchIndex.fromPrintings(game: text(vector, "game"), release: nil, printings: printings)
        return searchDatasetToJson(result: index.dataset())
    case let function:
        fatalError("no function \(function)")
    }
}

private func photographed(_ vector: Object) -> String {
    let picture = { Data(text(vector, "picture").utf8) }
    let reading: PhotoReading
    switch text(vector, "function") {
    case "fingerprint_picture":
        reading = fingerprintPicture(method: text(vector, "method"), picture: picture())
    case "read_photo":
        reading = readPhoto(name: text(vector, "index"), photo: picture(), lines: texts(vector, "lines"))
    case "fingerprint_card":
        reading = fingerprintCard(method: text(vector, "method"), card: card(vector["card"] as! Object))
    case "read_card":
        let given = card(vector["card"] as! Object)
        reading = readCard(name: text(vector, "index"), card: given, lines: texts(vector, "lines"))
    case let function:
        fatalError("no function \(function)")
    }
    return photoReadingToJson(result: reading)
}

/// A vector's card: its picture's pixels, read from the file it names beside the vectors, and its corners.
private func card(_ card: Object) -> CardPicture {
    let file = contracts.appendingPathComponent("recognition").appendingPathComponent(text(card, "pixels"))
    return CardPicture(
        width: number(card, "width"), height: number(card, "height"), pixels: try! Data(contentsOf: file),
        corners: list(card, "corners") { Corner(x: double($0, "x"), y: double($0, "y")) })
}

private func stacked(_ vector: Object) -> String {
    var count = startStack(steadyFrames: number(vector, "steady_frames"))
    var counts = [stackCountToJson(result: count)]
    for frame in vector["frames"] as! [Object] {
        let offered = frame["offered"] as? String
        if frame["tap"] as? Bool == true {
            count = tapFrame(count: count, offered: offered)
        } else {
            count = seeFrame(count: count, card: frame["card"] as! Bool, offered: offered)
        }
        counts.append(stackCountToJson(result: count))
    }
    return together(counts)
}

/// A folder of its own for a test's databases, removed when the test is done.
private func databases() throws -> URL {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
}

private func appliedAll(_ vector: Object, in folder: URL) throws -> String {
    let database = folder.appendingPathComponent("apply-all.db").path
    _ = syncSignOut(database: database)
    _ = syncBegin(database: database, spaceId: text(vector, "space_id"))
    let operations = try (vector["operations"] as! [Object]).map(operation)
    var results = [appliedAllToJson(result: syncApplyAll(database: database, operations: operations))]
    for alone in vector["then"] as? [Object] ?? [] {
        results.append(appliedToJson(result: syncApply(database: database, operation: try operation(alone))))
    }
    results.append(rowsToJson(result: syncRows(database: database, entity: text(vector, "entity"))))
    results.append(progressToJson(result: syncStatus(database: database)))
    _ = syncSignOut(database: database)
    return together(results)
}

private func moment(_ given: Object) -> Moment {
    Moment(
        milliseconds: (given["milliseconds"] as! NSNumber).int64Value,
        utcOffset: (given["utc_offset"] as! NSNumber).int32Value)
}

/// A vector's steps of a collection import, each after the first on the import the first
/// made, and the rows of the import's kinds after. Each step is taken twice, on two
/// databases: by the function and through an index of the same release, which agree. A step
/// that names no release is matched against none. The function is given the release without
/// the items a step leaves out, where the index is given their ids.
private func imported(_ vector: Object, in folder: URL) throws -> String {
    let databases = ["imports.db", "imports-index.db"].map { folder.appendingPathComponent($0).path }
    let (database, byIndex) = (databases[0], databases[1])
    let steps = vector["steps"] as! [Object]
    for path in databases {
        _ = syncSignOut(database: path)
        let opened = scanOpen(database: path, spaceId: text(vector, "space_id"), at: moment(steps[0]["at"] as! Object))
        #expect(opened.problems.isEmpty)
    }
    let game = text(vector, "game")
    let (index, names, products) = try release(vector)
    let nothing = SearchIndex(game: game, release: nil, rows: [], names: [], products: [])
    let (fileName, file) = (vector["file_name"] as? String, text(vector, "text"))
    let currency = vector["currency"] as? String
    var (importId, results): (String?, [String]) = (nil, [])
    for step in steps {
        let (at, release) = (moment(step["at"] as! Object), step["release"] as? String)
        let leftOut = step["left_out"] as? [String] ?? []
        let (named, made) =
            release == nil
            ? ([], [])
            : (names.filter { !leftOut.contains($0.itemId) }, products.filter { !leftOut.contains($0.itemId) })
        let asked = release == nil ? nothing : index
        let (row, itemId) = (optionalNumber(step, "row") ?? 0, step["item_id"] as? String ?? "")
        let productId = step["product_id"] as? String
        let both = { (answer: (String) -> String) in (answer(database), answer(byIndex)) }
        let lotId = step["lot_id"] as? String ?? ""
        let (once, again): (String, String) =
            switch text(step, "function") {
            case "preview_import":
                (
                    importedToJson(
                        result: previewImport(
                            database: database, game: game, text: file, currency: currency, names: named,
                            products: made, release: release)),
                    importedToJson(result: asked.previewImport(database: byIndex, text: file, currency: currency))
                )
            case "import_collection":
                (
                    importedToJson(
                        result: importCollection(
                            database: database, game: game, text: file, fileName: fileName, currency: currency,
                            names: named, products: made, release: release, at: at)),
                    importedToJson(
                        result: asked.importCollection(
                            database: byIndex, text: file, fileName: fileName, currency: currency, at: at))
                )
            case "rerun_import":
                (
                    importedToJson(
                        result: rerunImport(
                            database: database, importId: importId ?? "", names: named, products: made,
                            release: release, at: at)),
                    importedToJson(
                        result: asked.rerunImport(database: byIndex, importId: importId ?? "", leftOut: leftOut, at: at))
                )
            case "settle_import_row":
                (
                    importedToJson(
                        result: settleImportRow(
                            database: database, importId: importId ?? "", row: row, itemId: itemId,
                            productId: productId, products: made, at: at)),
                    importedToJson(
                        result: asked.settleImportRow(
                            database: byIndex, importId: importId ?? "", row: row, itemId: itemId,
                            productId: productId, at: at))
                )
            case "undo_import":
                both { importedToJson(result: undoImport(database: $0, importId: importId ?? "", at: at)) }
            case "count_copies":
                both {
                    bookedToJson(
                        result: countCopies(
                            database: $0, lotId: lotId, quantity: (step["quantity"] as! NSNumber).int32Value,
                            paid: money(step["paid"]), day: step["day"] as? String, at: at))
                }
            case "move_copies":
                both {
                    bookedToJson(
                        result: moveCopies(
                            database: $0, lotId: lotId, copies: number(step, "copies"), holding: holding(step["holding"]),
                            at: at))
                }
            case "collection_gains":
                both { gainsToJson(result: collectionGains(database: $0)) }
            case let function:
                fatalError("no function \(function)")
            }
        #expect(again == once, "\(text(vector, "name"))")
        if importId == nil {
            importId = (try json(once) as! Object)["import_id"] as? String
        }
        results.append(once)
    }
    for entity in ["imports", "import_rows", "ledger_transactions", "holdings"] {
        let rows = databases.map { rowsToJson(result: syncRows(database: $0, entity: entity)) }
        #expect(rows[1] == rows[0], "\(text(vector, "name")): \(entity)")
        results.append(rows[0])
    }
    for path in databases {
        _ = syncSignOut(database: path)
    }
    return together(results)
}

/// Open what a vector seals, through the function it names.
private func open(_ function: String, _ given: Object) -> Opened {
    let argument = { (key: String) in text(given, key) }
    switch function {
    case "unlock_by_recovery":
        return unlockByRecovery(
            userId: argument("user_id"), keyId: argument("key_id"), wrapped: argument("wrapped"),
            words: argument("words"))
    case "recovery_words":
        return recoveryWords(
            userId: argument("user_id"), keyId: argument("key_id"), masterKey: argument("master_key"),
            recoveryWrappedByMaster: argument("recovery_wrapped_by_master"))
    case "unlock_by_prf":
        return unlockByPrf(
            userId: argument("user_id"), keyId: argument("key_id"), wrapped: argument("wrapped"),
            prfOutput: argument("prf_output"), credentialId: argument("credential_id"))
    case "unlock_by_passphrase":
        return unlockByPassphrase(
            userId: argument("user_id"), keyId: argument("key_id"), wrapped: argument("wrapped"),
            kdfParams: kdfParams(given["kdf_params"] as! Object), passphrase: argument("passphrase"))
    case "unlock_by_approval":
        return unlockByApproval(
            userId: argument("user_id"), requestId: argument("request_id"), approval: argument("approval"),
            deviceSecretKey: argument("device_secret_key"))
    case "unwrap_space_key":
        return unwrapSpaceKey(
            spaceId: argument("space_id"), keyId: argument("key_id"), masterKey: argument("master_key"),
            wrapped: argument("wrapped"))
    case "decrypt_row":
        return decryptRow(
            keys: list(given, "keys", spaceKey), keyId: argument("key_id"), spaceId: argument("space_id"),
            rowId: argument("row_id"), version: number(given, "version"), ciphertext: argument("ciphertext"))
    default:
        fatalError("no function \(function)")
    }
}

/// Every vector file, and how each of its vectors is answered: with its line of results.
private func answers(_ folder: URL) -> [String: (Object) throws -> String] {
    [
        "crypto/vectors.jsonl": { vector in
            let (function, given) = (text(vector, "function"), vector["arguments"] as! Object)
            guard function == "wrap_by_passphrase" else { return openedToJson(result: open(function, given)) }
            return passphraseWrapToJson(
                result: wrapByPassphrase(
                    userId: text(given, "user_id"), keyId: text(given, "key_id"), masterKey: text(given, "master_key"),
                    passphrase: text(given, "passphrase")))
        },
        "format/vectors.jsonl": checked,
        "list-text/resolve.jsonl": resolvedByIndex,
        "list-text/vectors.jsonl": { listTextToJson(result: parseList(game: text($0, "game"), text: text($0, "input"))) },
        "math/vectors.jsonl": mathematics,
        "measures/vectors.jsonl": measured,
        "messages/vectors.jsonl": {
            try written(message(problem: problem($0["problem"] as! Object), language: text($0, "language")))
        },
        "names/vectors.jsonl": normalized,
        "pairings/vectors.jsonl": paired,
        "query/check.jsonl": { queryCheckToJson(result: checkQuery(game: text($0, "game"), text: text($0, "query"))) },
        "query/dataset.jsonl": {
            let (game, items) = (text($0, "game"), list($0, "items", tableRow))
            let (printings, names) = (list($0, "printings", tableRow), list($0, "names", tableRow))
            let plain = searchDatasetToJson(
                result: searchDataset(game: game, release: nil, items: items, printings: printings, names: names))
            let index = SearchIndex.fromTables(game: game, release: nil, items: items, printings: printings, names: names)
            #expect(searchDatasetToJson(result: index.dataset()) == plain)
            return plain
        },
        "query/order.jsonl": ordered,
        "query/text.jsonl": {
            let entries = list($0, "entries") { TextEntry(parts: texts($0, "parts")) }
            return textFoundToJson(result: searchText(search: text($0, "search"), entries: entries))
        },
        "query/vectors.jsonl": searcher(),
        "recognition/calibration.jsonl": {
            let probes = list($0, "probes") {
                Probe(truth: $0["truth"] as? String, best: $0["best"] as? String, score: double($0, "score"), margin: double($0, "margin"))
            }
            return calibrationToJson(result: calibrate(probes: probes))
        },
        "recognition/photos.jsonl": photographed,
        "recognition/printed-text.jsonl": {
            printedToJson(result: readPrinted(game: text($0, "game"), lines: texts($0, "lines")))
        },
        "recognition/stack.jsonl": stacked,
        "recognition/vectors.jsonl": scanned,
        "scan/imports.jsonl": { try imported($0, in: folder) },
        "scan/vectors.jsonl": savedCards,
        "sync/apply-all.jsonl": { try appliedAll($0, in: folder) },
    ]
}

/// The vector files in the contracts, by their paths from the folder.
private func vectorFiles() -> [String] {
    let found = FileManager.default.enumerator(atPath: contracts.path)!.compactMap { $0 as? String }
    return found.filter { $0.hasSuffix(".jsonl") }.sorted()
}

@Test func everyVectorFileGivesTheResultsItExpects() throws {
    let folder = try databases()
    defer { try? FileManager.default.removeItem(at: folder) }
    let table = answers(folder)
    #expect(table.keys.sorted() == vectorFiles())
    // The scans read an index opened from its file, the photographs one given as bytes.
    let file = contracts.appendingPathComponent("recognition/fixture.index")
    let opened = openIndex(name: "contract", path: file.path)
    let loaded = loadIndex(name: "fixture", bytes: try Data(contentsOf: file))
    #expect(opened.entries == 7 && opened.problems.isEmpty)
    #expect(indexInfoToJson(result: opened) == indexInfoToJson(result: loaded))
    for (path, answer) in table.sorted(by: { $0.key < $1.key }) {
        let vectors = try readVectors(path)
        let lines = try vectors.map(answer)
        try record(path, lines)
        for (vector, line) in zip(vectors, lines) {
            #expect(try unstamped(line) == vector["expected"] as! NSObject, "\(path): \(text(vector, "name"))")
        }
    }
    #expect(unloadIndex(name: "contract") && unloadIndex(name: "fixture"))
}

@Test func dataCrossesAsPlainValues() throws {
    let read = parseList(game: "mtg", text: "4 Lightning Bolt (STA) 42 *F*\n0 Island")
    #expect(read.entries.count == 1)
    let entry = read.entries[0]
    #expect(entry.count == 4)
    #expect(entry.name == "Lightning Bolt")
    #expect(entry.setCode == "STA")
    #expect(entry.finish == "foil")
    #expect(read.problems.count == 1)
    let problem = read.problems[0]
    #expect(problem.code == "list.zero_count")
    #expect(problem.severity == .warning)
    #expect(problem.params == ["name": .text("Island")])
}

@Test func aBooleanCrossesAsOne() {
    let item = TableRow(columns: [
        "game_id": .text("mtg"), "item_id": .text("lotus"), "name": .text("Black Lotus"),
        "reserved": .boolean(true),
    ])
    let printing = TableRow(columns: [
        "game_id": .text("mtg"), "item_id": .text("lotus"), "product_id": .text("lotus-lea-232"),
        "full_art": .boolean(false),
    ])
    let dataset = searchDataset(game: "mtg", release: nil, items: [item], printings: [printing], names: [])
    #expect(dataset.rows.count == 1)
    #expect(dataset.rows[0].fields["reserved"] == .boolean(true))
    #expect(dataset.rows[0].fields["full_art"] == .boolean(false))
}

@Test func anIndexBuiltHereIsTheFixtureByteForByte() throws {
    let fixture = try json(read("recognition/index.json")) as! Object
    let spec = fixture["spec"] as! Object
    let entries = list(fixture, "entries") {
        IndexEntry(
            productId: text($0, "product_id"), illustrationId: $0["illustration_id"] as? String,
            finish: text($0, "finish"), printedCode: $0["printed_code"] as? String,
            printedNumber: $0["printed_number"] as? String, lang: text($0, "lang"),
            fingerprint: text($0, "fingerprint"))
    }
    let built = buildIndex(
        spec: IndexSpec(
            game: text(spec, "game"), release: spec["release"] as? String,
            modelVersion: text(spec, "model_version"), metric: text(spec, "metric"),
            fingerprintBytes: number(spec, "fingerprint_bytes"), threshold: double(spec, "threshold"),
            margin: double(spec, "margin"), pictureWeight: double(spec, "picture_weight"),
            codeWeight: double(spec, "code_weight"), numberWeight: double(spec, "number_weight"),
            languageWeight: double(spec, "language_weight"), codeVetoes: spec["code_vetoes"] as! Bool),
        entries: entries)
    #expect(built.problems.isEmpty)
    let file = try Data(contentsOf: contracts.appendingPathComponent("recognition/fixture.index"))
    #expect(built.bytes == file)
    try record("recognition/index.json", [builtIndexToJson(result: built)])
}

/// Make an account's keys here and seal each of them, as vectors any binding can open.
private func sealedHere() throws -> [Object] {
    let made = { (part: String) in "\(part), made by swift" }
    let (user, space, row, request) = (made("user"), made("space"), made("row"), made("request"))
    let account = newAccount(userId: user)
    let (master, keys) = (account.masterKey!, account.keys!)
    let ofAccount: Object = ["user_id": user, "key_id": keys.keyId]
    let with = { (more: Object) in ofAccount.merging(more) { $1 } }

    let (prf, passphrase) = ("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", made("a passphrase"))
    let byPrf = wrapByPrf(
        userId: user, keyId: keys.keyId, masterKey: master, prfOutput: prf, credentialId: "credential")
    let byPassphrase = wrapByPassphrase(
        userId: user, keyId: keys.keyId, masterKey: master, passphrase: passphrase)
    let device = newDeviceKeys()
    let approval = approveDevice(
        userId: user, requestId: request, masterKey: master, devicePublicKey: device.publicKey!)
    let newKey = newSpaceKey(spaceId: space, masterKey: master)
    let (spaceKey, contents) = (newKey.key!, #"{"sealed_by":"swift"}"#)
    let sealedRow = encryptRow(key: spaceKey, spaceId: space, rowId: row, version: 3, plaintext: contents)
    let results = [
        newAccountToJson(result: account), sealedToJson(result: byPrf),
        passphraseWrapToJson(result: byPassphrase), deviceKeysToJson(result: device),
        sealedToJson(result: approval), newSpaceKeyToJson(result: newKey), sealedToJson(result: sealedRow),
    ]
    for result in results {
        _ = try unstamped(result)
    }
    let stretch = (try json(passphraseWrapToJson(result: byPassphrase)) as! Object)["kdf_params"]!

    let sealed: [(String, Object, String)] = [
        ("unlock_by_recovery", with(["wrapped": keys.wrappedByRecovery, "words": account.recoveryWords!]), master),
        ("unlock_by_prf", with(["wrapped": byPrf.sealed!, "prf_output": prf, "credential_id": "credential"]), master),
        (
            "unlock_by_passphrase",
            with(["wrapped": byPassphrase.sealed!, "passphrase": passphrase, "kdf_params": stretch]), master
        ),
        (
            "unlock_by_approval",
            [
                "user_id": user, "request_id": request, "approval": approval.sealed!,
                "device_secret_key": device.secretKey!,
            ], master
        ),
        (
            "unwrap_space_key",
            [
                "space_id": space, "key_id": spaceKey.keyId, "master_key": master,
                "wrapped": newKey.wrappedByMaster!,
            ], spaceKey.key
        ),
        (
            "decrypt_row",
            [
                "keys": [["key_id": spaceKey.keyId, "key": spaceKey.key]], "key_id": spaceKey.keyId,
                "space_id": space, "row_id": row, "version": 3, "ciphertext": sealedRow.sealed!,
            ], contents
        ),
    ]
    return sealed.map { ["function": $0, "arguments": $1, "expected": ["opened": $2]] }
}

/// Seal an account's keys for the other bindings, and open what every binding sealed.
@Test func whatAnyBindingSealedOpensHere() throws {
    let sealedRows = out.appendingPathComponent("sealed")
    try FileManager.default.createDirectory(at: sealedRows, withIntermediateDirectories: true)
    let lines = try sealedHere().map { try written($0) + "\n" }.joined()
    try lines.write(to: sealedRows.appendingPathComponent("swift.jsonl"), atomically: true, encoding: .utf8)
    for file in try FileManager.default.contentsOfDirectory(at: sealedRows, includingPropertiesForKeys: nil) {
        for line in try String(contentsOf: file, encoding: .utf8).split(separator: "\n") {
            let vector = try json(String(line)) as! Object
            let function = text(vector, "function")
            let opened = open(function, vector["arguments"] as! Object)
            let expected = vector["expected"] as! Object
            #expect(opened.opened == text(expected, "opened"), "\(function), sealed in \(file.lastPathComponent)")
        }
    }
}

@Test func theSampleArenaLogIsReadAsTheContractSays() throws {
    let log = try Data(contentsOf: contracts.appendingPathComponent("imports/arena/sample.log"))
    let line = gameLogToJson(result: parseArenaLog(log: log))
    try record("imports/arena/sample.json", [line])
    #expect(try unstamped(line) == json(read("imports/arena/sample.json")))
}

/// The id of the one change waiting to be sent, after checking it carries the row as it stands.
private func theOneChange(_ database: String, _ keyring: Keyring, _ space: String, _ fields: Object) throws -> String {
    let outgoing = syncOutgoing(database: database, keyring: keyring, clientVersion: "contract", limit: 10)
    _ = try unstamped(outgoingToJson(result: outgoing))
    try #require(outgoing.changes.count == 1)
    let change = outgoing.changes[0]
    #expect(change.protocolVersion == syncProtocol())
    let sent = decryptRow(
        keys: keyring.keys, keyId: change.keyId!, spaceId: space, rowId: change.rowId,
        version: (change.baseVersion ?? 0) + 1, ciphertext: change.payload!)
    #expect(try json(sent.opened!) == fields as NSObject)
    return change.changeId
}

/// Make a row, send it, take another device's row, have an edit refused, rotate the key, and sign out.
@Test func aRoundOfSyncGoesAsTheContractSays() throws {
    let plan = try json(read("sync/round.json")) as! Object
    let folder = try databases()
    defer { try? FileManager.default.removeItem(at: folder) }
    let database = folder.appendingPathComponent("round.db").path
    let (space, held) = (text(plan, "space_id"), keyring(plan["keyring"] as! Object))
    let (mine, theirs, edit) = (plan["mine"] as! Object, plan["theirs"] as! Object, plan["edit"] as! Object)
    let answer = { (changeId: String, kind: AnswerKind, at: UInt32?, code: String?) in
        Answer(changeId: changeId, kind: kind, number: at.map(UInt64.init), version: at, keyId: nil, payload: nil, code: code)
    }
    var lines = [
        progressToJson(result: syncBegin(database: database, spaceId: space)),
        appliedToJson(result: syncApply(database: database, operation: try operation(mine))),
    ]
    var sent = try theOneChange(database, held, space, mine["fields"] as! Object)
    lines.append(progressToJson(result: syncSettle(database: database, keyring: held, answers: [answer(sent, .accepted, 1, nil)])))

    let key = held.keys[0]
    let sealed = encryptRow(
        key: key, spaceId: space, rowId: text(theirs, "row_id"), version: 1, plaintext: try written(theirs["record"]!))
    let change = AcceptedChange(
        number: 2, entity: text(theirs, "entity"), rowId: text(theirs, "row_id"), version: 1,
        operation: text(theirs, "operation"), keyId: key.keyId, payload: sealed.sealed, protocolVersion: syncProtocol())
    let pulled = Pulled(kind: .changes, number: 2, changes: [change])
    lines.append(progressToJson(result: syncCheckpoint(database: database, keyring: held, pulled: pulled)))

    lines.append(appliedToJson(result: syncApply(database: database, operation: try operation(edit))))
    let edited = (mine["fields"] as! Object).merging(edit["fields"] as! Object) { $1 }
    sent = try theOneChange(database, held, space, edited)
    let refused = answer(sent, .refused, nil, text(edit, "refused"))
    lines.append(progressToJson(result: syncSettle(database: database, keyring: held, answers: [refused])))
    let notices = syncNotices(database: database)
    try #require(notices.notices.count == 1)
    lines.append(rowsToJson(result: notices))
    lines.append(progressToJson(result: syncDismiss(database: database, notice: notices.notices[0].id)))

    lines.append(rowsToJson(result: syncRows(database: database, entity: text(mine, "entity"))))
    let digests = syncDigests(database: database)
    lines.append(verificationToJson(result: digests))
    lines.append(verificationToJson(result: syncVerify(database: database, theirs: digests.entities)))
    let new = spaceKey(plan["rotated"] as! Object)
    let rotated = Keyring(current: new.keyId, keys: held.keys + [new], readable: held.readable)
    lines.append(resealedToJson(result: syncReseal(database: database, keyring: rotated)))
    lines.append(progressToJson(result: syncSignOut(database: database)))
    #expect(!FileManager.default.fileExists(atPath: database))

    try record("sync/round.json", lines)
    #expect(try lines.map(unstamped) as NSArray == plan["expected"] as! NSArray)
}
