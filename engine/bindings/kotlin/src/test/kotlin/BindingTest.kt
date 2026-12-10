import java.io.File
import java.security.MessageDigest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import uniffi.riffle_engine.coverage
import uniffi.riffle_engine.record
import uniffi.riffle_engine.reset
import uniffi.riffle_engine.run
import uniffi.riffle_engine.step
import uniffi.riffle_engine.version

/** The engine's folder, which holds the cases, the golden calls, and the files they read. */
private val engine = File(System.getProperty("riffle.engine"))

/** A file's text, by its path from `engine/`, with its line endings as they are. */
private fun text(path: String) = File(engine, path).readBytes().decodeToString()

private fun parsed(text: String) = Json.parseToJsonElement(text)

private fun sha256(text: String) =
    MessageDigest.getInstance("SHA-256").digest(text.encodeToByteArray()).joinToString("") { "%02x".format(it) }

private val JsonElement.content get() = jsonPrimitive.content

/** A game's behaviours as the repository keeps them, as `run` takes them. */
private fun behaviours(game: String): JsonObject {
    val folder = "behaviours/$game/"
    val names = File(engine, folder).list()!!.filter { it.endsWith(".json") && it != "manifest.json" }.sorted()
    return JsonObject(
        mapOf(
            "manifest" to JsonPrimitive(text(folder + "manifest.json")),
            "documents" to JsonObject(names.associateWith { JsonPrimitive(text(folder + it)) }),
        ),
    )
}

/** A game's stand-in catalog, named as a catalog release names itself. */
private fun catalog(game: String): JsonObject {
    val file = text("contracts/fixtures/$game.json")
    val read = parsed(file).jsonObject
    val named = mapOf(
        "dataset" to JsonPrimitive("catalog"),
        "version" to JsonPrimitive("fixture.2"),
        "manifest_sha256" to JsonPrimitive(sha256(file)),
        "names" to read.getValue("names"),
    )
    return JsonObject(named + listOfNotNull(read["products"]?.let { "products" to it }))
}

/** Magic's behaviours as the platform publishes them, built from the catalog release of a digest. */
private fun published(digest: String): JsonObject {
    val release = """
        {
          "manifest_version": "2.0.0",
          "dataset": "behaviours",
          "version": "0.20261202.0",
          "build_id": "20261202T130000Z-c0ffeec",
          "created": "2026-12-02T13:00:00Z",
          "built_from": [{"dataset": "catalog", "version": "fixture.2", "manifest_sha256": "$digest"}],
          "coverage": {"feeds": [], "excluded": [], "behaviours": {"mtg": {"items_tested": 1.0}}}
        }
    """.trimIndent()
    val documents = behaviours("mtg").getValue("documents").jsonObject
    return JsonObject(
        mapOf(
            "release" to JsonPrimitive(release),
            "documents" to JsonObject(documents.mapKeys { "behaviours/${it.key}" }),
        ),
    )
}

private fun example(name: String) = parsed(text("contracts/examples/$name")).jsonObject

/** What an example experiment reads, as `run` takes it. */
private fun inputs(name: String): JsonObject {
    val definition = example(name)
    val releases = definition.getValue("releases").jsonObject
    val run = definition.getValue("run").jsonObject
    fun file(path: JsonElement) = JsonPrimitive(text("contracts/examples/${path.content}"))
    val given = mutableMapOf<String, JsonElement>(
        "list" to file(definition.getValue("list")),
        "catalog" to file(releases.getValue("catalog").jsonObject.getValue("path")),
    )
    if ("behaviours" in releases) {
        given["behaviours"] = behaviours(definition.getValue("game").content)
    }
    run["opponent"]?.let { given["opponent"] = file(it) }
    run["recipe"]?.let { given["format"] = file(it) }
    return JsonObject(given)
}

/** The state `reset` deals from a seed and a table. */
private fun dealt(given: JsonArray): JsonElement {
    val read = parsed(reset(given[0].jsonPrimitive.double, resolve(given[1]).toString())).jsonObject
    assertEquals(JsonArray(emptyList()), read["problems"])
    return read.getValue("state")
}

/** What a source object of cases.json gives, or null when no source has the name. */
private fun source(name: String, given: JsonElement): JsonElement? = when (name) {
    "file" -> JsonPrimitive(text(given.content))
    "document" -> parsed(text(given.content))
    "json" -> JsonPrimitive(resolve(given).toString())
    "behaviours" -> behaviours(given.content)
    "catalog" -> catalog(given.content)
    "example" -> example(given.content)
    "inputs" -> inputs(given.content)
    "published" -> published(given.content)
    "reset" -> dealt(given.jsonArray)
    else -> null
}

/**
 * A value with another put at a JSON pointer's parts, or with what is there taken out when
 * the other is null. The place just past an array's end adds the value to it.
 */
private fun putting(given: JsonElement, parts: List<String>, value: JsonElement): JsonElement {
    val part = parts.first()
    val rest = parts.drop(1)
    if (value is JsonArray) {
        val array = value.toMutableList()
        val index = part.toInt()
        when {
            rest.isNotEmpty() -> array[index] = putting(given, rest, array[index])
            given is JsonNull -> array.removeAt(index)
            index == array.size -> array.add(given)
            else -> array[index] = given
        }
        return JsonArray(array)
    }
    val fields = value.jsonObject.toMutableMap()
    when {
        rest.isNotEmpty() -> fields[part] = putting(given, rest, fields.getValue(part))
        given is JsonNull -> fields.remove(part)
        else -> fields[part] = given
    }
    return JsonObject(fields)
}

private fun parts(pointer: String) = pointer.split("/").drop(1)

/** An argument of a case, made from what cases.json writes. */
private fun resolve(given: JsonElement): JsonElement = when (given) {
    is JsonArray -> JsonArray(given.map(::resolve))
    is JsonObject -> {
        val made = (given.keys - "set").singleOrNull()?.let { source(it, given.getValue(it)) }
        if (made == null) {
            JsonObject(given.mapValues { resolve(it.value) })
        } else {
            val set = given["set"]?.jsonObject.orEmpty()
            set.entries.fold(made) { value, (pointer, put) -> putting(resolve(put), parts(pointer), value) }
        }
    }
    else -> given
}

/** The value at a JSON pointer, or null when there is none. */
private fun at(value: JsonElement, pointer: String): JsonElement? =
    parts(pointer).fold(value as JsonElement?) { inner, part ->
        when (inner) {
            is JsonArray -> part.toIntOrNull()?.let { inner.getOrNull(it) }
            is JsonObject -> inner[part]
            else -> null
        }
    }

/** Call a function of the binding with the arguments of a case. */
private fun call(name: String, args: List<JsonElement>): String {
    fun string(at: Int) = args[at].content
    fun number(at: Int) = args[at].jsonPrimitive.double
    return when (name) {
        "coverage" -> coverage(string(0), string(1), string(2))
        "run" -> run(string(0), string(1))
        "reset" -> reset(number(0), string(1))
        "step" -> step(string(0), number(1).toUInt())
        "record" -> record(string(0), string(1))
        else -> error("there is no function $name")
    }
}

/** Run each case of a file, check its answer, and give each answer's SHA-256. */
private fun checked(file: String, key: String): List<String> =
    parsed(text(file)).jsonObject.getValue(key).jsonArray.map { entry ->
        val case = entry.jsonObject
        val name = case.getValue("name").content
        val answer = call(case.getValue("call").content, resolve(case.getValue("args")).jsonArray)
        val read = parsed(answer)
        for ((pointer, expected) in case.getValue("expect").jsonObject) {
            assertEquals(expected, at(read, pointer), "$name $pointer: ${answer.take(400)}")
        }
        // A record names the platform it was made on, so only the part a call names is held
        // to its digest.
        val part = case["sha256_of"]?.let { at(read, it.content)!!.content }
        sha256(part ?: answer)
    }

class BindingTest {
    @Test
    fun `every refusal gives the code the native build gives`() {
        checked("bindings/tests/cases.json", "cases")
    }

    @Test
    fun `the golden calls give the native build's answers byte for byte`() {
        val golden = parsed(text("bindings/tests/golden.json")).jsonObject.getValue("calls").jsonArray
        val digests = checked("bindings/tests/golden.json", "calls")
        golden.zip(digests).forEach { (call, digest) ->
            val kept = call.jsonObject
            assertEquals(kept.getValue("sha256").content, digest, "${kept.getValue("name").content} differs")
        }
    }

    @Test
    fun `version answers in the envelope with each game's policies`() {
        val read = parsed(version()).jsonObject
        fun names(policies: JsonElement?) = policies!!.jsonArray.map { it.jsonObject.getValue("name").content }.toSet()
        val games = read.getValue("games").jsonArray.map { it.content }
        assertEquals(JsonArray(emptyList()), read["problems"])
        assertEquals(listOf("mtg", "fab"), games)
        for (game in games) {
            assertTrue(names(read["policies"]).containsAll(names(read.getValue("seats").jsonObject[game])), game)
        }
    }
}
