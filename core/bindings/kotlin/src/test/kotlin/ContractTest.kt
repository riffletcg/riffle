// Run every contract vector through the Kotlin binding.
//
// Each vector's results are written as the core writes them, compared without their stamps
// with the vector's `expected`, and written to `target/contracts/kotlin/` under the contract
// file's own path, where they are compared byte for byte with the Rust run's.

import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.double
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import uniffi.riffle_core.*
import uniffi.riffle_core_api.AcceptedChange
import uniffi.riffle_core_api.Answer
import uniffi.riffle_core_api.AnswerKind
import uniffi.riffle_core_api.CardGroup
import uniffi.riffle_core_api.CardPicture
import uniffi.riffle_core_api.Condition
import uniffi.riffle_core_api.Corner
import uniffi.riffle_core_api.Cost
import uniffi.riffle_core_api.Decision
import uniffi.riffle_core_api.FieldShare
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Hybrid
import uniffi.riffle_core_api.IndexEntry
import uniffi.riffle_core_api.IndexSpec
import uniffi.riffle_core_api.KdfParams
import uniffi.riffle_core_api.Keyring
import uniffi.riffle_core_api.ListText
import uniffi.riffle_core_api.Look
import uniffi.riffle_core_api.Lot
import uniffi.riffle_core_api.MatchRates
import uniffi.riffle_core_api.Matchup
import uniffi.riffle_core_api.Moment
import uniffi.riffle_core_api.Money
import uniffi.riffle_core_api.NameRow
import uniffi.riffle_core_api.NamedItem
import uniffi.riffle_core_api.Opened
import uniffi.riffle_core_api.Operation
import uniffi.riffle_core_api.PlayedTable
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.Probe
import uniffi.riffle_core_api.Problem
import uniffi.riffle_core_api.ProductPrinting
import uniffi.riffle_core_api.ProductRow
import uniffi.riffle_core_api.Projection
import uniffi.riffle_core_api.Record
import uniffi.riffle_core_api.PullKind
import uniffi.riffle_core_api.Pulled
import uniffi.riffle_core_api.ResolvedList
import uniffi.riffle_core_api.Row
import uniffi.riffle_core_api.ScanRecord
import uniffi.riffle_core_api.ScanMode
import uniffi.riffle_core_api.ScanSettings
import uniffi.riffle_core_api.Scoring
import uniffi.riffle_core_api.Severity
import uniffi.riffle_core_api.ShapeCard
import uniffi.riffle_core_api.Signals
import uniffi.riffle_core_api.Source
import uniffi.riffle_core_api.SpaceKey
import uniffi.riffle_core_api.TableRow
import uniffi.riffle_core_api.TextEntry
import uniffi.riffle_core_api.Tiebreaker
import uniffi.riffle_core_api.TiebreakerRule
import uniffi.riffle_core_api.Value
import uniffi.riffle_core_api.Zone

/** The folder that holds the core's contracts, and the one every binding's runs write to. */
private val core = File(System.getProperty("riffle.core"))
private val contracts = File(core, "contracts")
private val out = File(core, "../target/contracts")

private fun read(path: String) = File(contracts, path).readText()

private fun json(text: String) = Json.parseToJsonElement(text)

private fun readVectors(path: String) = read(path).lines().filter { it.isNotEmpty() }.map { json(it).jsonObject }

/** A line of results as the vectors hold it, without the stamp of each result. */
private fun unstamped(line: String): JsonElement {
    val unstamp = { result: JsonElement ->
        if (result is JsonObject) {
            result["stamp"]?.let { assertEquals(version(), it.jsonObject.text("core_version")) }
            JsonObject(result - "stamp")
        } else {
            result
        }
    }
    val value = json(line)
    return if (value is JsonArray) JsonArray(value.map(unstamp)) else unstamp(value)
}

/** The results of one vector that gives several, as one line: a JSON array. */
private fun together(results: List<String>) = results.joinToString(",", "[", "]")

/** Write the lines of results a contract file gave, under the file's own path. */
private fun record(path: String, lines: List<String>) {
    val file = File(out, "kotlin/$path")
    file.parentFile.mkdirs()
    file.writeText(lines.joinToString("") { it + "\n" })
}

// The records a vector gives as JSON, built as the binding's own.

private fun JsonObject.text(key: String) = getValue(key).jsonPrimitive.content

private fun JsonObject.textOrNull(key: String) = (get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content

private fun JsonObject.number(key: String) = getValue(key).jsonPrimitive.content.toUInt()

private fun JsonObject.numberOrNull(key: String) = (get(key) as? JsonPrimitive)?.longOrNull?.toUInt()

private fun JsonObject.double(key: String) = getValue(key).jsonPrimitive.double

private fun JsonObject.obj(key: String) = getValue(key).jsonObject

private fun JsonObject.texts(key: String) = (get(key) as? JsonArray).orEmpty().map { it.jsonPrimitive.content }

private fun <T> JsonObject.list(key: String, build: (JsonObject) -> T) = (get(key) as? JsonArray).orEmpty().map { build(it.jsonObject) }

private fun JsonObject.counts(key: String) = obj(key).mapValues { it.value.jsonPrimitive.content.toUInt() }

/** A value of a row, by the kind of JSON it is: a whole number before one with a fraction. */
private fun value(given: JsonElement): Value = when {
    given is JsonArray -> Value.Texts(given.map { it.jsonPrimitive.content })
    given is JsonObject -> Value.TextMap(given.mapValues { it.value.jsonPrimitive.content })
    given.jsonPrimitive.isString -> Value.Text(given.jsonPrimitive.content)
    given.jsonPrimitive.booleanOrNull != null -> Value.Boolean(given.jsonPrimitive.boolean)
    given.jsonPrimitive.longOrNull != null -> Value.Integer(given.jsonPrimitive.longOrNull!!)
    else -> Value.Number(given.jsonPrimitive.double)
}

private fun JsonObject.values(key: String) = obj(key).mapValues { value(it.value) }

private fun nameRow(given: JsonObject) = NameRow(given.text("item_id"), given.text("name"), given.textOrNull("qualifier"))

private fun productRow(given: JsonObject) = ProductRow(
    given.text("product_id"), given.text("item_id"), given.text("set_code"), given.text("collector_number"),
    given.texts("external_ids"), given.textOrNull("card_id"), given.textOrNull("edition"), given.textOrNull("art_variation"),
    given.textOrNull("frame"), given.textOrNull("border"), (given["promo"] as? JsonPrimitive)?.booleanOrNull,
    given.numberOrNull("pitch"),
)

private fun row(given: JsonObject) = Row(given.text("id"), given.values("fields"))

private fun tableRow(given: JsonObject) = TableRow(given.values("columns"))

private fun playedTable(given: JsonObject) = PlayedTable(
    given.textOrNull("first"), given.textOrNull("second"), given.numberOrNull("first_wins"), given.numberOrNull("second_wins"),
    given.numberOrNull("drawn_games") ?: 0u,
)

private fun projection(given: JsonObject): Projection {
    val scoring = given.obj("scoring").let { scoring ->
        val rules = scoring.list("tiebreakers") {
            TiebreakerRule(Tiebreaker.valueOf(it.text("tiebreaker").uppercase()), it.double("floor"))
        }
        val byeIsPlayed = scoring.getValue("bye_is_played").jsonPrimitive.boolean
        Scoring(scoring.number("win"), scoring.number("draw"), scoring.number("bye"), byeIsPlayed, rules)
    }
    val rates = (given["rates"] as? JsonObject)?.let { MatchRates(it.double("win"), it.double("draw"), it.double("loss")) }
    return Projection(
        scoring, given.number("rounds"), given.number("cut"), rates, given.textOrNull("player"), given.number("runs"),
        given.number("seed"),
    )
}

private fun spaceKey(given: JsonObject) = SpaceKey(given.text("key_id"), given.text("key"))

private fun keyring(given: JsonObject) = Keyring(given.text("current"), given.list("keys", ::spaceKey), given.texts("readable"))

private fun operation(given: JsonObject) =
    Operation(given.text("entity"), given.textOrNull("row_id"), given.text("operation"), given.obj("fields").toString())

private fun hybrid(given: JsonObject) =
    Hybrid(given.texts("kinds"), given.number("generic"), given.getValue("life").jsonPrimitive.boolean)

private fun kdfParams(given: JsonObject) = KdfParams(
    given.text("algorithm"), given.number("memory_kib"), given.number("iterations"), given.number("parallelism"),
    given.text("salt"),
)

/** A game's fixture release, or an empty one for a game with none. */
private fun fixture(game: String): JsonObject {
    val file = File(contracts, "fixtures/$game.json")
    return if (file.exists()) json(file.readText()).jsonObject else JsonObject(emptyMap())
}

/** A vector's list as read, with the identifiers a host already holds for its lines. */
private fun listed(vector: JsonObject): ListText {
    val listed = parseList(vector.text("game"), vector.text("input"))
    (vector["external_ids"] as? JsonArray).orEmpty().forEachIndexed { at, id ->
        listed.entries[at].externalId = (id as? JsonPrimitive)?.takeIf { it.isString }?.content
    }
    return listed
}

private fun resolved(vector: JsonObject, release: String?): ResolvedList {
    val given = fixture(vector.text("game"))
    return resolveList(listed(vector), given.list("names", ::nameRow), given.list("products", ::productRow), release)
}

/**
 * The release a vector is matched against, as an index of it and as the names and products a
 * host gives the one-shot function. The release is the game's fixture, or the tables the vector
 * gives, which an index built from them joins: the function is then given the names and
 * products of the items the joined dataset names collectible, as a host gives them. The caller
 * closes the index.
 */
private fun release(vector: JsonObject): Triple<SearchIndex, List<NameRow>, List<ProductRow>> {
    val game = vector.text("game")
    if ("items" in vector) {
        val index = SearchIndex.fromTables(
            game, "fixture", vector.list("items", ::tableRow), vector.list("printings", ::tableRow),
            vector.list("names", ::tableRow),
        )
        val dataset = index.dataset()
        val collectible = dataset.collectible.toSet()
        return Triple(
            index,
            dataset.names.filter { it.itemId in collectible },
            dataset.products.filter { it.itemId in collectible },
        )
    }
    val given = fixture(game)
    val (names, products) = given.list("names", ::nameRow) to given.list("products", ::productRow)
    return Triple(SearchIndex(game, "fixture", given.list("rows", ::row), names, products), names, products)
}

/** A vector's list resolved with the function and with an index of the same release, which agree. */
private fun resolvedByIndex(vector: JsonObject): String {
    val (index, names, products) = release(vector)
    val read = listed(vector)
    val byIndex = index.use { resolvedListToJson(it.resolveList(read)) }
    assertEquals(resolvedListToJson(resolveList(read, names, products, "fixture")), byIndex)
    return byIndex
}

/** A vector's collection matched with the function and with an index of the same release, which agree. */
private fun matched(vector: JsonObject): String {
    val (index, names, products) = release(vector)
    val collection = readCollection(vector.text("text"), vector.textOrNull("currency"))
    val byIndex = index.use { resolvedListToJson(it.matchCollection(collection)) }
    val once = matchCollection(collection, vector.text("game"), names, products, "fixture")
    assertEquals(resolvedListToJson(once), byIndex, vector.text("name"))
    return byIndex
}

private fun checked(vector: JsonObject): String {
    val format = vector.getValue("format")
    val document = if (format is JsonPrimitive) read("format/examples/${format.content}.json") else format.toString()
    val rows = fixture(vector.text("game")).list("rows", ::row)
    return checkToJson(checkList(resolved(vector, null), document, rows, vector.text("market"), null))
}

private fun mathematics(vector: JsonObject): String {
    val population = { vector.number("population") }
    val (successes, draws, wanted) = listOf("successes", "draws", "wanted").map { key -> { vector.number(key) } }
    return when (val function = vector.text("function")) {
        "cards_seen" -> cardsSeenToJson(
            cardsSeen(vector.number("hand"), vector.number("turn"), vector.getValue("on_the_play").jsonPrimitive.boolean),
        )
        "draw" -> oddsToJson(draw(population(), successes(), draws(), wanted()))
        "draw_table" -> distributionToJson(drawTable(population(), successes(), draws()))
        "draw_groups" -> {
            val groups = vector.list("groups") { CardGroup(it.number("size"), it.number("at_least"), it.numberOrNull("at_most")) }
            chanceToJson(drawGroups(population(), groups, draws()))
        }
        "mulligans" -> {
            val looks = vector.list("looks") { Look(it.number("cards"), it.number("keep_at_least"), it.number("keep_at_most")) }
            mulligansToJson(mulligans(population(), wanted(), looks))
        }
        "castable" -> {
            val sources = vector.list("sources") { Source(it.texts("makes"), it.number("count")) }
            val given = vector.obj("cost")
            val cost = Cost(given.counts("kinds"), given.number("generic"), given.list("hybrid", ::hybrid))
            castabilityToJson(castable(population(), sources, cost, vector.number("seen")))
        }
        "mana_cost" -> manaCostToJson(manaCost(vector.text("text")))
        "bootstrap" -> bootstrapToJson(bootstrap())
        "expected_win_rate", "resampled_matchups" -> weighed(vector)
        "wilson" -> {
            val count = { key: String -> vector.text(key).toULong() }
            proportionToJson(wilson(count("successes"), count("n")))
        }
        "ledger_gains" -> {
            val transactions = vector.list("transactions") {
                Record(it.text("id"), it.number("version"), it.text("record"), null, null, it.getValue("pending").jsonPrimitive.boolean)
            }
            gainsToJson(ledgerGains(transactions))
        }
        else -> error("no function $function")
    }
}

private fun measured(vector: JsonObject): String = when (val function = vector.text("function")) {
    "list_swaps" -> swapsToJson(listSwaps(vector.list("zones") { Zone(it.counts("cards")) }))
    "list_shape" -> {
        val cards = vector.list("cards") {
            ShapeCard(it.number("count"), it.textOrNull("type_line"), it.double("mana_value"), it.getValue("basic").jsonPrimitive.boolean)
        }
        shapeToJson(listShape(cards))
    }
    "shape_distance" -> {
        val shape = { key: String -> vector.getValue(key).jsonArray.map { it.jsonPrimitive.double } }
        distanceToJson(shapeDistance(shape("a"), shape("b")))
    }
    else -> error("no function $function")
}

private fun paired(vector: JsonObject): String {
    val players = { vector.texts("players") }
    val tables = { vector.list("tables", ::playedTable) }
    // Standings and pairing read the game's own scoring, as a host does.
    val scored = { scoring(vector.text("game")).scoring!! }
    return when (val function = vector.text("function")) {
        "scoring" -> gameScoringToJson(scoring(vector.text("game")))
        "recommended_plan" -> {
            val draftPlayoff = (vector["draft_playoff"] as? JsonPrimitive)?.boolean ?: false
            eventPlanToJson(recommendedPlan(vector.text("game"), vector.number("players"), draftPlayoff))
        }
        "pair_round" -> roundToJson(pairRound(players(), tables(), scored(), vector.number("seed")))
        "standings" -> standingsToJson(standings(players(), tables(), scored(), vector.number("seed")))
        "cut_odds" -> cutOddsToJson(cutOdds(players(), tables(), projection(vector.obj("projection"))))
        else -> error("no function $function")
    }
}

private fun normalized(vector: JsonObject): String {
    val input = vector.text("input")
    return when (val form = vector.text("form")) {
        "fold" -> normalizedToJson(foldName(input))
        "seed" -> normalizedToJson(seedName(input))
        "handle" -> normalizedToJson(normalizeHandle(input))
        else -> error("no form $form")
    }
}

private fun scanned(vector: JsonObject): String {
    val (read, session) = vector.obj("signals") to vector.obj("settings")
    val signals = Signals(read.textOrNull("code"), read.textOrNull("number"), read.textOrNull("language"))
    val settings = ScanSettings(
        if (session.text("mode") == "ask") ScanMode.ASK else ScanMode.FIRST_MATCH,
        session.textOrNull("set_lock"),
        session.textOrNull("language_lock"),
        session.number("candidates"),
    )
    return scanToJson(recognize("contract", vector.text("fingerprint"), signals, settings))
}

private fun printing(given: JsonObject) = Printing(
    given.text("game"),
    given.textOrNull("card_id"),
    given.text("name"),
    given.text("set_code"),
    given.textOrNull("edition"),
    given.textOrNull("collector_number"),
    given.textOrNull("art_variation"),
    given.numberOrNull("pitch"),
    given.text("language"),
    given.textOrNull("frame"),
    given.textOrNull("border"),
    (given["promo"] as? JsonPrimitive)?.booleanOrNull,
)

private fun holding(given: JsonObject?) = given?.let {
    Holding(
        printing(it.obj("printing")),
        it.text("finish"),
        it.textOrNull("condition")?.let { condition -> Condition.valueOf(condition.uppercase()) },
    )
}

private fun productPrinting(given: JsonObject) =
    ProductPrinting(given.text("product_id"), given.text("item_id"), printing(given.obj("printing")))

private fun money(given: JsonObject?) = given?.let { Money(it.text("amount"), it.text("currency")) }

private fun problem(given: JsonObject) = Problem(
    given.text("code"),
    Severity.valueOf(given.text("severity").uppercase()),
    given.text("path"),
    (given["params"] as? JsonObject)?.mapValues { value(it.value) }.orEmpty(),
)

private fun lot(given: JsonObject) = Lot(
    given.text("id"),
    holding(given.obj("holding"))!!,
    given.number("quantity"),
    given.text("first_saved"),
    given.text("last_changed"),
    given.textOrNull("newest_scan"),
)

private fun scanRecord(given: JsonObject) = ScanRecord(
    given.text("id"),
    given.text("scanned_at"),
    Decision.valueOf(given.text("decision").uppercase()),
    holding(given["offered"] as? JsonObject),
    (given["score"] as? JsonPrimitive)?.doubleOrNull,
    given.text("method"),
    holding(given["saved"] as? JsonObject),
    given.textOrNull("lot_id"),
    given.getValue("corrected").jsonPrimitive.boolean,
)

private fun savedCards(vector: JsonObject): String = when (val function = vector.text("function")) {
    "collection_csv" -> fileTextToJson(collectionCsv(vector.list("lots", ::lot)))
    "scan_trace_csv" -> fileTextToJson(scanTraceCsv(vector.list("scans", ::scanRecord)))
    "printings_file" -> fileTextToJson(printingsFile(vector.list("printings", ::productPrinting)))
    "printing_choices" -> printingChoicesToJson(printingChoices(vector.text("game")))
    "read_printings" -> printingsToJson(readPrintings(vector.text("game"), vector.text("text")))
    "read_collection" -> collectionToJson(readCollection(vector.text("text"), vector.textOrNull("currency")))
    "match_collection" -> matched(vector)
    "is_same_printing" ->
        JsonPrimitive(isSamePrinting(printing(vector.obj("a")), printing(vector.obj("b")))).toString()
    "is_same_holding" ->
        JsonPrimitive(isSameHolding(holding(vector.obj("a"))!!, holding(vector.obj("b"))!!)).toString()
    "index_from_printings" ->
        SearchIndex.fromPrintings(vector.text("game"), null, vector.list("printings", ::productPrinting)).use {
            searchDatasetToJson(it.dataset())
        }
    else -> error("no function $function")
}

private fun photographed(vector: JsonObject): String {
    val picture = { vector.text("picture").toByteArray() }
    val reading = when (val function = vector.text("function")) {
        "fingerprint_picture" -> fingerprintPicture(vector.text("method"), picture())
        "read_photo" -> readPhoto(vector.text("index"), picture(), vector.texts("lines"))
        "fingerprint_card" -> fingerprintCard(vector.text("method"), card(vector.obj("card")))
        "read_card" -> readCard(vector.text("index"), card(vector.obj("card")), vector.texts("lines"))
        else -> error("no function $function")
    }
    return photoReadingToJson(reading)
}

/** A vector's card: its picture's pixels, read from the file it names beside the vectors, and its corners. */
private fun card(card: JsonObject) = CardPicture(
    card.number("width"),
    card.number("height"),
    File(contracts, "recognition/${card.text("pixels")}").readBytes(),
    card.list("corners") { Corner(it.double("x"), it.double("y")) },
)

private fun stacked(vector: JsonObject): String {
    var count = startStack(vector.number("steady_frames"))
    val counts = mutableListOf(stackCountToJson(count))
    for (frame in vector.getValue("frames").jsonArray.map { it.jsonObject }) {
        val offered = frame.textOrNull("offered")
        count = if (frame["tap"]?.jsonPrimitive?.boolean == true) {
            tapFrame(count, offered)
        } else {
            seeFrame(count, frame.getValue("card").jsonPrimitive.boolean, offered)
        }
        counts.add(stackCountToJson(count))
    }
    return together(counts)
}

private fun appliedAll(vector: JsonObject, folder: File): String {
    val database = File(folder, "apply-all.db").path
    syncBegin(database, vector.text("space_id"))
    val results = mutableListOf(appliedAllToJson(syncApplyAll(database, vector.list("operations", ::operation))))
    (vector["then"] as? JsonArray)?.forEach { alone ->
        results.add(appliedToJson(syncApply(database, operation(alone.jsonObject))))
    }
    results.add(rowsToJson(syncRows(database, vector.text("entity"))))
    results.add(progressToJson(syncStatus(database)))
    syncSignOut(database)
    return together(results)
}

private fun moment(given: JsonObject) = Moment(given.text("milliseconds").toLong(), given.text("utc_offset").toInt())

/**
 * A vector's steps of a collection import, each after the first on the import the first made,
 * and the rows of the import's kinds after. Each step is taken twice, on two databases: by the
 * function and through an index of the same release, which agree. A step that names no release
 * is matched against none. The function is given the release without the items a step leaves
 * out, where the index is given their ids.
 */
private fun imported(vector: JsonObject, folder: File): String {
    val databases = listOf("imports.db", "imports-index.db").map { File(folder, it).path }
    val (database, byIndex) = databases
    val steps = vector.getValue("steps").jsonArray.map { it.jsonObject }
    for (path in databases) {
        syncSignOut(path)
        assertEquals(emptyList(), scanOpen(path, vector.text("space_id"), moment(steps[0].obj("at"))).problems)
    }
    val (game, file, fileName) = Triple(vector.text("game"), vector.text("text"), vector.textOrNull("file_name"))
    val currency = vector.textOrNull("currency")
    val (index, names, products) = release(vector)
    val nothing = SearchIndex(game, null, emptyList(), emptyList(), emptyList())
    var importId: String? = null
    val results = steps.map { step ->
        val (at, release) = moment(step.obj("at")) to step.textOrNull("release")
        val leftOut = step.texts("left_out")
        val named = if (release == null) emptyList() else names.filter { it.itemId !in leftOut }
        val made = if (release == null) emptyList() else products.filter { it.itemId !in leftOut }
        val asked = if (release == null) nothing else index
        val (row, itemId) = (step.numberOrNull("row") ?: 0u) to step.textOrNull("item_id").orEmpty()
        val productId = step.textOrNull("product_id")
        val both = { answer: (String) -> String -> answer(database) to answer(byIndex) }
        val lotId = step.textOrNull("lot_id").orEmpty()
        val (once, again) = when (val function = step.text("function")) {
            "preview_import" ->
                importedToJson(previewImport(database, game, file, currency, named, made, release)) to
                    importedToJson(asked.previewImport(byIndex, file, currency))
            "import_collection" ->
                importedToJson(importCollection(database, game, file, fileName, currency, named, made, release, at)) to
                    importedToJson(asked.importCollection(byIndex, file, fileName, currency, at))
            "rerun_import" ->
                importedToJson(rerunImport(database, importId.orEmpty(), named, made, release, at)) to
                    importedToJson(asked.rerunImport(byIndex, importId.orEmpty(), leftOut, at))
            "settle_import_row" ->
                importedToJson(settleImportRow(database, importId.orEmpty(), row, itemId, productId, made, at)) to
                    importedToJson(asked.settleImportRow(byIndex, importId.orEmpty(), row, itemId, productId, at))
            "undo_import" -> both { importedToJson(undoImport(it, importId.orEmpty(), at)) }
            "count_copies" -> both {
                val quantity = step.text("quantity").toInt()
                bookedToJson(countCopies(it, lotId, quantity, money(step["paid"] as? JsonObject), step.textOrNull("day"), at))
            }
            "move_copies" -> both {
                bookedToJson(moveCopies(it, lotId, step.number("copies"), holding(step["holding"] as? JsonObject), at))
            }
            "collection_gains" -> both { gainsToJson(collectionGains(it)) }
            else -> error("no function $function")
        }
        assertEquals(once, again, vector.text("name"))
        importId = importId ?: json(once).jsonObject.textOrNull("import_id")
        once
    }
    index.close()
    nothing.close()
    val rows = listOf("imports", "import_rows", "ledger_transactions", "holdings").map { entity ->
        val (once, again) = databases.map { rowsToJson(syncRows(it, entity)) }
        assertEquals(once, again, "${vector.text("name")}: $entity")
        once
    }
    databases.forEach { syncSignOut(it) }
    return together(results + rows)
}

/** Open what a vector seals, through the function it names. */
private fun open(function: String, given: JsonObject): Opened {
    val argument = { key: String -> given.text(key) }
    return when (function) {
        "unlock_by_recovery" -> unlockByRecovery(argument("user_id"), argument("key_id"), argument("wrapped"), argument("words"))
        "recovery_words" -> recoveryWords(
            argument("user_id"), argument("key_id"), argument("master_key"), argument("recovery_wrapped_by_master"),
        )
        "unlock_by_prf" -> unlockByPrf(
            argument("user_id"), argument("key_id"), argument("wrapped"), argument("prf_output"), argument("credential_id"),
        )
        "unlock_by_passphrase" -> unlockByPassphrase(
            argument("user_id"), argument("key_id"), argument("wrapped"), kdfParams(given.obj("kdf_params")), argument("passphrase"),
        )
        "unlock_by_approval" -> unlockByApproval(
            argument("user_id"), argument("request_id"), argument("approval"), argument("device_secret_key"),
        )
        "unwrap_space_key" -> unwrapSpaceKey(argument("space_id"), argument("key_id"), argument("master_key"), argument("wrapped"))
        "decrypt_row" -> decryptRow(
            given.list("keys", ::spaceKey), argument("key_id"), argument("space_id"), argument("row_id"), given.number("version"),
            argument("ciphertext"),
        )
        else -> error("no function $function")
    }
}

/**
 * The win rate an archetype can expect against each of a vector's fields, from one
 * ResampledMatchups of its matches, each equal to the one-shot function's: one result for one
 * field, and an array for several.
 */
private fun weighed(vector: JsonObject): String {
    val archetype = vector.text("archetype")
    val matchups = vector.list("matchups") { Matchup(it.text("opponent"), it.number("wins"), it.number("losses")) }
    val share = { given: JsonObject -> FieldShare(given.text("archetype"), given.double("weight")) }
    val fields = vector["fields"]?.jsonArray?.map { field -> field.jsonArray.map { share(it.jsonObject) } }
        ?: listOf(vector.list("field", share))
    val results = ResampledMatchups(archetype, matchups).use { resampled ->
        fields.map { field ->
            val byResampled = expectedWinRateToJson(resampled.expectedWinRate(field))
            assertEquals(expectedWinRateToJson(expectedWinRate(archetype, matchups, field)), byResampled)
            byResampled
        }
    }
    return if ("fields" in vector) together(results) else results.single()
}

/**
 * How a search vector is answered: with its game's index, built once for every search vector
 * of the game, and with the one-shot search, which agree.
 */
private fun searcher(): (JsonObject) -> String {
    val indexes = mutableMapOf<String, SearchIndex>()
    return { vector ->
        val (game, query) = vector.text("game") to vector.text("query")
        val given = fixture(game)
        val rows = given.list("rows", ::row)
        val index = indexes.getOrPut(game) {
            SearchIndex(game, null, rows, given.list("names", ::nameRow), given.list("products", ::productRow))
        }
        val byIndex = matchesToJson(index.search(query))
        assertEquals(matchesToJson(search(game, query, rows, null)), byIndex)
        byIndex
    }
}

/** A vector's items ordered with the one-shot function and with an index of them, which agree. */
private fun ordered(vector: JsonObject): String {
    val items = vector.list("items") { NamedItem(it.text("id"), it.text("name")) }
    val asked = vector.textOrNull("asked")
    val rows = items.map { Row(it.id, emptyMap()) }
    val names = items.map { NameRow(it.id, it.name, null) }
    val plain = orderedToJson(orderItems(asked, items))
    SearchIndex("mtg", null, rows, names, emptyList()).use { index ->
        assertEquals(plain, orderedToJson(index.orderItems(asked, items.map { it.id })))
    }
    return plain
}

/** Every vector file, and how each of its vectors is answered: with its line of results. */
private fun answers(folder: File): Map<String, (JsonObject) -> String> = mapOf(
    "crypto/vectors.jsonl" to { vector ->
        val (function, given) = vector.text("function") to vector.obj("arguments")
        if (function == "wrap_by_passphrase") {
            val argument = { key: String -> given.text(key) }
            passphraseWrapToJson(
                wrapByPassphrase(argument("user_id"), argument("key_id"), argument("master_key"), argument("passphrase")),
            )
        } else {
            openedToJson(open(function, given))
        }
    },
    "format/vectors.jsonl" to ::checked,
    "list-text/resolve.jsonl" to ::resolvedByIndex,
    "list-text/vectors.jsonl" to { vector -> listTextToJson(parseList(vector.text("game"), vector.text("input"))) },
    "math/vectors.jsonl" to ::mathematics,
    "measures/vectors.jsonl" to ::measured,
    "messages/vectors.jsonl" to { vector ->
        JsonPrimitive(message(problem(vector.obj("problem")), vector.text("language"))).toString()
    },
    "names/vectors.jsonl" to ::normalized,
    "pairings/vectors.jsonl" to ::paired,
    "query/check.jsonl" to { vector -> queryCheckToJson(checkQuery(vector.text("game"), vector.text("query"))) },
    "query/dataset.jsonl" to { vector ->
        val (game, items) = vector.text("game") to vector.list("items", ::tableRow)
        val (printings, names) = vector.list("printings", ::tableRow) to vector.list("names", ::tableRow)
        val plain = searchDatasetToJson(searchDataset(game, null, items, printings, names))
        SearchIndex.fromTables(game, null, items, printings, names).use { index ->
            assertEquals(plain, searchDatasetToJson(index.dataset()))
        }
        plain
    },
    "query/order.jsonl" to ::ordered,
    "query/text.jsonl" to { vector ->
        textFoundToJson(searchText(vector.text("search"), vector.list("entries") { TextEntry(it.texts("parts")) }))
    },
    "query/vectors.jsonl" to searcher(),
    "recognition/calibration.jsonl" to { vector ->
        val probes = vector.list("probes") { Probe(it.textOrNull("truth"), it.textOrNull("best"), it.double("score"), it.double("margin")) }
        calibrationToJson(calibrate(probes))
    },
    "recognition/photos.jsonl" to ::photographed,
    "recognition/printed-text.jsonl" to { vector -> printedToJson(readPrinted(vector.text("game"), vector.texts("lines"))) },
    "recognition/stack.jsonl" to ::stacked,
    "recognition/vectors.jsonl" to ::scanned,
    "scan/imports.jsonl" to { vector -> imported(vector, folder) },
    "scan/vectors.jsonl" to ::savedCards,
    "sync/apply-all.jsonl" to { vector -> appliedAll(vector, folder) },
)

/** The vector files in the contracts, by their paths from the folder. */
private fun vectorFiles() =
    contracts.walk().filter { it.extension == "jsonl" }.map { it.relativeTo(contracts).invariantSeparatorsPath }.sorted().toList()

/** Make an account's keys here and seal each of them, as vectors any binding can open. */
private fun sealedHere(): List<JsonObject> {
    val made = { part: String -> "$part, made by kotlin" }
    val (user, space, row, request) = listOf(made("user"), made("space"), made("row"), made("request"))
    val account = newAccount(user)
    val (master, keys) = account.masterKey!! to account.keys!!
    val ofAccount = arrayOf<Pair<String, Any>>("user_id" to user, "key_id" to keys.keyId)

    val (prf, passphrase) = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8" to made("a passphrase")
    val byPrf = wrapByPrf(user, keys.keyId, master, prf, "credential")
    val byPassphrase = wrapByPassphrase(user, keys.keyId, master, passphrase)
    val device = newDeviceKeys()
    val approval = approveDevice(user, request, master, device.publicKey!!)
    val newKey = newSpaceKey(space, master)
    val (spaceKey, contents) = newKey.key!! to """{"sealed_by":"kotlin"}"""
    val sealedRow = encryptRow(spaceKey, space, row, 3u, contents)
    listOf(
        newAccountToJson(account), sealedToJson(byPrf), passphraseWrapToJson(byPassphrase), deviceKeysToJson(device),
        sealedToJson(approval), newSpaceKeyToJson(newKey), sealedToJson(sealedRow),
    ).forEach(::unstamped)
    val stretch = json(passphraseWrapToJson(byPassphrase)).jsonObject.getValue("kdf_params")

    val sealed = listOf(
        Triple("unlock_by_recovery", texts(*ofAccount, "wrapped" to keys.wrappedByRecovery, "words" to account.recoveryWords!!), master),
        Triple(
            "unlock_by_prf",
            texts(*ofAccount, "wrapped" to byPrf.sealed!!, "prf_output" to prf, "credential_id" to "credential"),
            master,
        ),
        Triple(
            "unlock_by_passphrase",
            texts(*ofAccount, "wrapped" to byPassphrase.sealed!!, "passphrase" to passphrase, "kdf_params" to stretch),
            master,
        ),
        Triple(
            "unlock_by_approval",
            texts("user_id" to user, "request_id" to request, "approval" to approval.sealed!!, "device_secret_key" to device.secretKey!!),
            master,
        ),
        Triple(
            "unwrap_space_key",
            texts("space_id" to space, "key_id" to spaceKey.keyId, "master_key" to master, "wrapped" to newKey.wrappedByMaster!!),
            spaceKey.key,
        ),
        Triple(
            "decrypt_row",
            texts(
                "keys" to JsonArray(listOf(texts("key_id" to spaceKey.keyId, "key" to spaceKey.key))),
                "key_id" to spaceKey.keyId, "space_id" to space, "row_id" to row, "version" to 3u,
                "ciphertext" to sealedRow.sealed!!,
            ),
            contents,
        ),
    )
    return sealed.map { (function, arguments, opened) ->
        texts("function" to function, "arguments" to arguments, "expected" to texts("opened" to opened))
    }
}

private fun texts(vararg pairs: Pair<String, Any>): JsonObject = JsonObject(
    pairs.associate { (key, value) ->
        key to when (value) {
            is JsonElement -> value
            is UInt -> JsonPrimitive(value.toLong())
            else -> JsonPrimitive(value.toString())
        }
    },
)

/** The id of the one change waiting to be sent, after checking it carries the row as it stands. */
private fun theOneChange(database: String, keyring: Keyring, space: String, fields: JsonObject): String {
    val outgoing = syncOutgoing(database, keyring, "contract", 10u)
    unstamped(outgoingToJson(outgoing))
    val change = outgoing.changes.single()
    assertEquals(syncProtocol(), change.protocolVersion)
    val version = (change.baseVersion ?: 0u) + 1u
    val sent = decryptRow(keyring.keys, change.keyId!!, space, change.rowId, version, change.payload!!)
    assertEquals(fields, json(sent.opened!!))
    return change.changeId
}

class ContractTest {
    @Test
    fun `every vector file gives the results it expects`() {
        val folder = Files.createTempDirectory("contracts").toFile()
        val table = answers(folder)
        assertEquals(vectorFiles(), table.keys.sorted())
        // The scans read an index opened from its file, the photographs one given as bytes.
        val file = File(contracts, "recognition/fixture.index")
        val opened = openIndex("contract", file.path)
        val loaded = loadIndex("fixture", file.readBytes())
        assertEquals(7u, opened.entries)
        assertTrue(opened.problems.isEmpty())
        assertEquals(indexInfoToJson(opened), indexInfoToJson(loaded))
        for ((path, answer) in table.toSortedMap()) {
            val vectors = readVectors(path)
            val lines = vectors.map(answer)
            record(path, lines)
            vectors.zip(lines).forEach { (vector, line) ->
                assertEquals(vector.getValue("expected"), unstamped(line), "$path: ${vector.text("name")}")
            }
        }
        assertTrue(unloadIndex("contract") && unloadIndex("fixture"))
        folder.deleteRecursively()
    }

    @Test
    fun `data crosses as plain values`() {
        val read = parseList("mtg", "4 Lightning Bolt (STA) 42 *F*\n0 Island")
        val entry = read.entries.single()
        assertEquals(listOf(4u, "Lightning Bolt", "STA", "foil"), listOf(entry.count, entry.name, entry.setCode, entry.finish))
        val problem = read.problems.single()
        assertEquals("list.zero_count", problem.code)
        assertEquals(Severity.WARNING, problem.severity)
        assertEquals(mapOf("name" to Value.Text("Island")), problem.params)
    }

    @Test
    fun `a boolean crosses as one`() {
        val named = mapOf("game_id" to Value.Text("mtg"), "item_id" to Value.Text("lotus"))
        val item = TableRow(named + mapOf("name" to Value.Text("Black Lotus"), "reserved" to Value.Boolean(true)))
        val printing = TableRow(
            named + mapOf("product_id" to Value.Text("lotus-lea-232"), "full_art" to Value.Boolean(false)),
        )
        val row = searchDataset("mtg", null, listOf(item), listOf(printing), listOf()).rows.single()
        assertEquals(Value.Boolean(true), row.fields["reserved"])
        assertEquals(Value.Boolean(false), row.fields["full_art"])
    }

    @Test
    fun `an index built here is the fixture byte for byte`() {
        val fixture = json(read("recognition/index.json")).jsonObject
        val spec = fixture.obj("spec")
        val entries = fixture.list("entries") {
            IndexEntry(
                it.text("product_id"), it.textOrNull("illustration_id"), it.text("finish"), it.textOrNull("printed_code"),
                it.textOrNull("printed_number"), it.text("lang"), it.text("fingerprint"),
            )
        }
        val built = buildIndex(
            IndexSpec(
                spec.text("game"), spec.textOrNull("release"), spec.text("model_version"), spec.text("metric"),
                spec.number("fingerprint_bytes"), spec.double("threshold"), spec.double("margin"), spec.double("picture_weight"),
                spec.double("code_weight"), spec.double("number_weight"), spec.double("language_weight"),
                spec.getValue("code_vetoes").jsonPrimitive.boolean,
            ),
            entries,
        )
        assertTrue(built.problems.isEmpty())
        assertContentEquals(File(contracts, "recognition/fixture.index").readBytes(), built.bytes)
        record("recognition/index.json", listOf(builtIndexToJson(built)))
    }

    /** Seal an account's keys for the other bindings, and open what every binding sealed. */
    @Test
    fun `what any binding sealed opens here`() {
        val sealedRows = File(out, "sealed")
        sealedRows.mkdirs()
        File(sealedRows, "kotlin.jsonl").writeText(sealedHere().joinToString("") { "$it\n" })
        for (file in sealedRows.listFiles().orEmpty()) {
            for (line in file.readLines().filter { it.isNotEmpty() }) {
                val vector = json(line).jsonObject
                val function = vector.text("function")
                val opened = open(function, vector.obj("arguments"))
                assertEquals(vector.obj("expected").text("opened"), opened.opened, "$function, sealed in ${file.name}")
            }
        }
    }

    @Test
    fun `the sample Arena log is read as the contract says`() {
        val line = gameLogToJson(parseArenaLog(File(contracts, "imports/arena/sample.log").readBytes()))
        record("imports/arena/sample.json", listOf(line))
        assertEquals(json(read("imports/arena/sample.json")), unstamped(line))
    }

    /** Make a row, send it, take another device's row, have an edit refused, rotate the key, and sign out. */
    @Test
    fun `a round of sync goes as the contract says`() {
        val plan = json(read("sync/round.json")).jsonObject
        val folder = Files.createTempDirectory("round").toFile()
        val database = File(folder, "round.db").path
        val (space, held) = plan.text("space_id") to keyring(plan.obj("keyring"))
        val (mine, theirs, edit) = listOf("mine", "theirs", "edit").map(plan::obj)
        val answer = { changeId: String, kind: AnswerKind, at: UInt?, code: String? ->
            Answer(changeId, kind, at?.toULong(), at, null, null, code)
        }

        val lines = mutableListOf(
            progressToJson(syncBegin(database, space)),
            appliedToJson(syncApply(database, operation(mine))),
        )
        var sent = theOneChange(database, held, space, mine.obj("fields"))
        lines.add(progressToJson(syncSettle(database, held, listOf(answer(sent, AnswerKind.ACCEPTED, 1u, null)))))

        val key = held.keys[0]
        val sealed = encryptRow(key, space, theirs.text("row_id"), 1u, theirs.obj("record").toString())
        val change = AcceptedChange(
            2uL, theirs.text("entity"), theirs.text("row_id"), 1u, theirs.text("operation"), key.keyId, sealed.sealed,
            syncProtocol(),
        )
        lines.add(progressToJson(syncCheckpoint(database, held, Pulled(PullKind.CHANGES, 2uL, listOf(change)))))

        lines.add(appliedToJson(syncApply(database, operation(edit))))
        sent = theOneChange(database, held, space, JsonObject(mine.obj("fields") + edit.obj("fields")))
        val refused = answer(sent, AnswerKind.REFUSED, null, edit.text("refused"))
        lines.add(progressToJson(syncSettle(database, held, listOf(refused))))
        val notices = syncNotices(database)
        lines.add(rowsToJson(notices))
        lines.add(progressToJson(syncDismiss(database, notices.notices.single().id)))

        lines.add(rowsToJson(syncRows(database, mine.text("entity"))))
        val digests = syncDigests(database)
        lines.add(verificationToJson(digests))
        lines.add(verificationToJson(syncVerify(database, digests.entities)))
        val new = spaceKey(plan.obj("rotated"))
        lines.add(resealedToJson(syncReseal(database, Keyring(new.keyId, held.keys + new, held.readable))))
        lines.add(progressToJson(syncSignOut(database)))
        assertFalse(File(database).exists())
        folder.deleteRecursively()

        record("sync/round.json", lines)
        assertEquals(plan.getValue("expected"), JsonArray(lines.map(::unstamped)))
    }
}
