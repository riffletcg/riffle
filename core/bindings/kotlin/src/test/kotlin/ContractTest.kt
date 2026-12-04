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
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import uniffi.riffle_core.approveDevice
import uniffi.riffle_core.buildIndex
import uniffi.riffle_core.decryptRow
import uniffi.riffle_core.encryptRow
import uniffi.riffle_core.gameLogToJson
import uniffi.riffle_core.listTextToJson
import uniffi.riffle_core.loadIndex
import uniffi.riffle_core.newAccount
import uniffi.riffle_core.newDeviceKeys
import uniffi.riffle_core.newSpaceKey
import uniffi.riffle_core.parseArenaLog
import uniffi.riffle_core.parseList
import uniffi.riffle_core.readPrinted
import uniffi.riffle_core.recognize
import uniffi.riffle_core.recoveryWords
import uniffi.riffle_core.scanToJson
import uniffi.riffle_core.searchDataset
import uniffi.riffle_core.syncApply
import uniffi.riffle_core.syncApplyAll
import uniffi.riffle_core.syncBegin
import uniffi.riffle_core.syncCheckpoint
import uniffi.riffle_core.syncDigests
import uniffi.riffle_core.syncNotices
import uniffi.riffle_core.syncOutgoing
import uniffi.riffle_core.syncProtocol
import uniffi.riffle_core.syncRows
import uniffi.riffle_core.syncSettle
import uniffi.riffle_core.syncSignOut
import uniffi.riffle_core.syncStatus
import uniffi.riffle_core.syncVerify
import uniffi.riffle_core.unloadIndex
import uniffi.riffle_core.unlockByApproval
import uniffi.riffle_core.unlockByPassphrase
import uniffi.riffle_core.unlockByPrf
import uniffi.riffle_core.unlockByRecovery
import uniffi.riffle_core.unwrapSpaceKey
import uniffi.riffle_core.version
import uniffi.riffle_core.wrapByPassphrase
import uniffi.riffle_core.wrapByPrf
import uniffi.riffle_core_api.AcceptedChange
import uniffi.riffle_core_api.Answer
import uniffi.riffle_core_api.AnswerKind
import uniffi.riffle_core_api.IndexEntry
import uniffi.riffle_core_api.IndexSpec
import uniffi.riffle_core_api.KdfParams
import uniffi.riffle_core_api.Keyring
import uniffi.riffle_core_api.Opened
import uniffi.riffle_core_api.Operation
import uniffi.riffle_core_api.PullKind
import uniffi.riffle_core_api.Pulled
import uniffi.riffle_core_api.ScanMode
import uniffi.riffle_core_api.ScanSettings
import uniffi.riffle_core_api.Severity
import uniffi.riffle_core_api.Signals
import uniffi.riffle_core_api.SpaceKey
import uniffi.riffle_core_api.SyncState
import uniffi.riffle_core_api.TableRow
import uniffi.riffle_core_api.Value

/** The folder that holds the core's contracts, and the one every binding's runs write to. */
private val core = File(System.getProperty("riffle.core"))
private val contracts = File(core, "contracts")
private val sealedRows = File(core, "../target/contracts/sealed")

private fun read(path: String) = File(contracts, path).readText()

private fun json(text: String) = Json.parseToJsonElement(text)

private fun readVectors(path: String): List<JsonObject> {
    val vectors = read(path).lines().filter { it.isNotEmpty() }.map { json(it).jsonObject }
    assertTrue(vectors.isNotEmpty(), "no vectors were found in $path")
    return vectors
}

/** A result's JSON as the vectors hold it, which is without its stamp. */
private fun withoutStamp(written: String): JsonObject {
    val result = json(written).jsonObject
    assertEquals(version(), result.getValue("stamp").jsonObject.text("core_version"))
    return JsonObject(result - "stamp")
}

private fun JsonObject.text(key: String) = getValue(key).jsonPrimitive.content

private fun JsonObject.textOrNull(key: String) = (get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content

private fun JsonObject.number(key: String) = getValue(key).jsonPrimitive.content.toUInt()

private fun JsonObject.obj(key: String) = getValue(key).jsonObject

private fun spaceKeys(held: JsonObject) =
    held.getValue("keys").jsonArray.map { SpaceKey(it.jsonObject.text("key_id"), it.jsonObject.text("key")) }

private fun texts(vararg pairs: Pair<String, Any>): JsonObject = JsonObject(
    pairs.associate { (key, value) ->
        key to when (value) {
            is JsonElement -> value
            is UInt -> JsonPrimitive(value.toLong())
            else -> JsonPrimitive(value.toString())
        }
    },
)

class ContractTest {
    /**
     * Run the list text vectors through the Kotlin binding.
     *
     * The results are also written as the core's own JSON, one line each, to the file named
     * by `RIFFLE_CONTRACT_OUT`, to be compared byte for byte with the Rust run's.
     */
    @Test
    fun `list text is read as the vectors say`() {
        val lines = readVectors("list-text/vectors.jsonl").map { vector ->
            val written = listTextToJson(parseList(vector.text("game"), vector.text("input")))
            assertEquals(vector.getValue("expected"), withoutStamp(written), vector.text("name"))
            written
        }
        val out = System.getProperty("riffle.contract.out")
        if (out.isNotEmpty()) {
            File(out).writeText(lines.joinToString("") { it + "\n" })
        }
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
    fun `cards are recognised as the vectors say`() {
        val info = loadIndex("contract", File(contracts, "recognition/fixture.index").readBytes())
        assertEquals(7u, info.entries)
        assertTrue(info.problems.isEmpty())
        for (vector in readVectors("recognition/vectors.jsonl")) {
            val (read, session) = vector.obj("signals") to vector.obj("settings")
            val signals = Signals(read.textOrNull("code"), read.textOrNull("number"), read.textOrNull("language"))
            val settings = ScanSettings(
                if (session.text("mode") == "ask") ScanMode.ASK else ScanMode.FIRST_MATCH,
                session.textOrNull("set_lock"),
                session.textOrNull("language_lock"),
                session.number("candidates"),
            )
            val scan = recognize("contract", vector.text("fingerprint"), signals, settings)
            assertEquals(vector.getValue("expected"), withoutStamp(scanToJson(scan)), vector.text("name"))
        }
        assertTrue(unloadIndex("contract"))
    }

    @Test
    fun `printed text is read as the vectors say`() {
        for (vector in readVectors("recognition/printed-text.jsonl")) {
            val lines = vector.getValue("lines").jsonArray.map { it.jsonPrimitive.content }
            val signals = readPrinted(vector.text("game"), lines)
            val read = listOf("code" to signals.code, "number" to signals.number, "language" to signals.language)
            val found = JsonObject(read.mapNotNull { (key, value) -> value?.let { key to JsonPrimitive(it) } }.toMap())
            assertEquals(vector.getValue("expected"), found, vector.text("name"))
        }
    }

    @Test
    fun `an index built here is the fixture byte for byte`() {
        val fixture = json(read("recognition/index.json")).jsonObject
        val spec = fixture.obj("spec")
        val weight = { key: String -> spec.getValue(key).jsonPrimitive.double }
        val entries = fixture.getValue("entries").jsonArray.map {
            val entry = it.jsonObject
            IndexEntry(
                entry.text("product_id"), entry.textOrNull("illustration_id"), entry.text("finish"),
                entry.textOrNull("printed_code"), entry.textOrNull("printed_number"), entry.text("lang"),
                entry.text("fingerprint"),
            )
        }
        val built = buildIndex(
            IndexSpec(
                spec.text("game"), spec.textOrNull("release"), spec.text("model_version"), spec.text("metric"),
                spec.number("fingerprint_bytes"), weight("threshold"), weight("margin"), weight("picture_weight"),
                weight("code_weight"), weight("number_weight"), weight("language_weight"),
                spec.getValue("code_vetoes").jsonPrimitive.boolean,
            ),
            entries,
        )
        assertTrue(built.problems.isEmpty())
        assertContentEquals(File(contracts, "recognition/fixture.index").readBytes(), built.bytes)
    }

    @Test
    fun `what was sealed opens as the vectors say`() {
        for (vector in readVectors("crypto/vectors.jsonl")) {
            val opened = open(vector.text("function"), vector.obj("arguments"))
            val (expected, name) = vector.obj("expected") to vector.text("name")
            assertEquals(expected.textOrNull("opened"), opened.opened, name)
            val wanted = (expected["problems"] as? JsonArray).orEmpty().map { it.jsonObject.text("code") }
            assertEquals(wanted, opened.problems.map { it.code }, name)
        }
    }

    /** Seal an account's keys for the other bindings, and open what every binding sealed. */
    @Test
    fun `what any binding sealed opens here`() {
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
        val log = parseArenaLog(File(contracts, "imports/arena/sample.log").readBytes())
        assertEquals(json(read("imports/arena/sample.json")), withoutStamp(gameLogToJson(log)))
    }

    /** Apply each vector's operations together, and find every row held, or none, as the contract says. */
    @Test
    fun `operations are applied all or none as the vectors say`() {
        val folder = Files.createTempDirectory("apply-all").toFile()
        readVectors("sync/apply-all.jsonl").forEachIndexed { number, vector ->
            val database = File(folder, "apply-all-$number.db").path
            syncBegin(database, vector.text("space_id"))
            val operations = vector.getValue("operations").jsonArray.map {
                val each = it.jsonObject
                Operation(each.text("entity"), each.text("row_id"), each.text("operation"), each.obj("fields").toString())
            }
            val applied = syncApplyAll(database, operations)
            val held = syncRows(database, vector.text("entity")).rows.map { it.id }
            val expected = vector.obj("expected")
            val wanted = expected.obj("applied")
            val name = vector.text("name")
            assertEquals(wanted["row_ids"]?.jsonArray?.map { it.jsonPrimitive.content } ?: emptyList(), applied.rowIds, name)
            assertEquals(wanted["failed_at"]?.jsonPrimitive?.content?.toUInt(), applied.failedAt, name)
            val codes = wanted["problems"]?.jsonArray?.map { it.jsonObject.text("code") } ?: emptyList()
            assertEquals(codes, applied.problems.map { it.code }, name)
            assertEquals(expected.getValue("held").jsonArray.map { it.jsonPrimitive.content }, held, name)
            assertEquals(held.size, syncStatus(database).queued.toInt(), name)
        }
        folder.deleteRecursively()
    }

    /** Make a row, send it, take the service's answer and another device's row, and sign out. */
    @Test
    fun `a round of sync goes as the contract says`() {
        val plan = json(read("sync/round.json")).jsonObject
        val folder = Files.createTempDirectory("round").toFile()
        val database = File(folder, "round.db").path
        val (space, held) = plan.text("space_id") to plan.obj("keyring")
        val keys = spaceKeys(held)
        val keyring = Keyring(held.text("current"), keys, emptyList())
        assertEquals(SyncState.IDLE, syncBegin(database, space).state)

        val (mine, theirs) = plan.obj("mine") to plan.obj("theirs")
        val operation = Operation(mine.text("entity"), mine.text("row_id"), mine.text("operation"), mine.obj("fields").toString())
        assertEquals(mine.text("row_id"), syncApply(database, operation).rowId)
        val change = syncOutgoing(database, keyring, "contract", 10u).changes.single()
        assertEquals(syncProtocol(), change.protocolVersion)
        val sent = decryptRow(keys, change.keyId!!, space, change.rowId, 1u, change.payload!!)
        assertEquals(mine.getValue("fields"), json(sent.opened!!))

        val accepted = Answer(change.changeId, AnswerKind.ACCEPTED, 1uL, 1u, null, null, null)
        assertEquals(0u, syncSettle(database, keyring, listOf(accepted)).queued)
        val sealed = encryptRow(keys[0], space, theirs.text("row_id"), 1u, theirs.obj("record").toString())
        val row = AcceptedChange(
            2uL, theirs.text("entity"), theirs.text("row_id"), 1u, theirs.text("operation"), keys[0].keyId,
            sealed.sealed, syncProtocol(),
        )
        val progress = syncCheckpoint(database, keyring, Pulled(PullKind.CHANGES, 2uL, listOf(row)))
        assertEquals(2uL, progress.applied)
        assertTrue(progress.problems.isEmpty())

        val rows = syncRows(database, mine.text("entity")).rows.map {
            buildJsonObject {
                put("id", it.id)
                put("version", it.version.toLong())
                put("record", json(it.record))
                put("pending", it.pending)
            }
        }
        val entities = syncDigests(database).entities
        val digests = entities.map {
            buildJsonObject {
                put("entity", it.entity)
                put("count", it.count.toLong())
                put("digest", it.digest)
            }
        }
        assertEquals(plan.getValue("expected"), JsonObject(mapOf("rows" to JsonArray(rows), "digests" to JsonArray(digests))))
        assertTrue(syncVerify(database, entities).matches)
        assertTrue(syncNotices(database).notices.isEmpty())

        assertTrue(syncSignOut(database).problems.isEmpty())
        assertFalse(File(database).exists())
        folder.deleteRecursively()
    }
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
        "unlock_by_passphrase" -> {
            val stretch = given.obj("kdf_params")
            val params = KdfParams(
                stretch.text("algorithm"), stretch.number("memory_kib"), stretch.number("iterations"),
                stretch.number("parallelism"), stretch.text("salt"),
            )
            unlockByPassphrase(argument("user_id"), argument("key_id"), argument("wrapped"), params, argument("passphrase"))
        }
        "unlock_by_approval" -> unlockByApproval(
            argument("user_id"), argument("request_id"), argument("approval"), argument("device_secret_key"),
        )
        "unwrap_space_key" -> unwrapSpaceKey(argument("space_id"), argument("key_id"), argument("master_key"), argument("wrapped"))
        "decrypt_row" -> decryptRow(
            spaceKeys(given), argument("key_id"), argument("space_id"), argument("row_id"), given.number("version"),
            argument("ciphertext"),
        )
        else -> error("no function $function")
    }
}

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
    val stretch = byPassphrase.kdfParams!!
    val device = newDeviceKeys()
    val approval = approveDevice(user, request, master, device.publicKey!!)
    val newKey = newSpaceKey(space, master)
    val (spaceKey, contents) = newKey.key!! to """{"sealed_by":"kotlin"}"""
    val sealedRow = encryptRow(spaceKey, space, row, 3u, contents)

    val sealed = listOf(
        Triple("unlock_by_recovery", texts(*ofAccount, "wrapped" to keys.wrappedByRecovery, "words" to account.recoveryWords!!), master),
        Triple(
            "unlock_by_prf",
            texts(*ofAccount, "wrapped" to byPrf.sealed!!, "prf_output" to prf, "credential_id" to "credential"),
            master,
        ),
        Triple(
            "unlock_by_passphrase",
            texts(
                *ofAccount, "wrapped" to byPassphrase.sealed!!, "passphrase" to passphrase,
                "kdf_params" to texts(
                    "algorithm" to stretch.algorithm, "memory_kib" to stretch.memoryKib, "iterations" to stretch.iterations,
                    "parallelism" to stretch.parallelism, "salt" to stretch.salt,
                ),
            ),
            master,
        ),
        Triple(
            "unlock_by_approval",
            texts(
                "user_id" to user, "request_id" to request, "approval" to approval.sealed!!,
                "device_secret_key" to device.secretKey!!,
            ),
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
