package com.riffletcg.riffle.scan

import java.time.Instant
import java.time.OffsetDateTime
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull
import uniffi.riffle_core_api.Condition
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.Problem
import uniffi.riffle_core_api.Severity
import uniffi.riffle_core_api.Value

// The rows of the local database the app reads, imports and their rows, as the sync contract
// (`core/contracts/sync/README.md`) gives their JSON. The core gives every row as JSON text.

/** A row's record, or null when it is not a JSON object. */
internal fun record(text: String): JsonObject? = runCatching { Json.parseToJsonElement(text) as? JsonObject }.getOrNull()

internal fun JsonObject.text(key: String): String? = (this[key] as? JsonPrimitive)?.takeIf { it.isString }?.content

internal fun JsonObject.whole(key: String): Long? = (this[key] as? JsonPrimitive)?.takeIf { !it.isString }?.longOrNull

internal fun JsonObject.truth(key: String): Boolean? = (this[key] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull

internal fun JsonObject.objects(key: String): List<JsonObject> = (this[key] as? JsonArray).orEmpty().filterIsInstance<JsonObject>()

/** The problems a row keeps, as the core's. */
internal fun JsonObject.problems(): List<Problem> = objects("problems").mapNotNull { kept ->
    kept.text("code")?.let { code ->
        Problem(
            code,
            if (kept.text("severity") == "warning") Severity.WARNING else Severity.ERROR,
            kept.text("path").orEmpty(),
            (kept["params"] as? JsonObject).orEmpty().mapNotNull { (key, value) -> value.parameter()?.let { key to it } }.toMap(),
        )
    }
}

private fun JsonElement.parameter(): Value? = when (this) {
    is JsonPrimitive -> when {
        isString -> Value.Text(content)
        booleanOrNull != null -> Value.Boolean(booleanOrNull!!)
        longOrNull != null -> Value.Integer(longOrNull!!)
        else -> doubleOrNull?.let(Value::Number)
    }
    is JsonArray -> Value.Texts(mapNotNull { (it as? JsonPrimitive)?.content })
    is JsonObject -> Value.TextMap(mapValues { (it.value as? JsonPrimitive)?.content.orEmpty() })
}

/** A holding as a row keeps it, its condition by the name the core writes, such as `near_mint`. */
internal fun JsonObject.holding(): Holding? {
    val printing = this["printing"] as? JsonObject ?: return null
    return Holding(
        Printing(
            game = printing.text("game") ?: return null,
            cardId = printing.text("card_id"),
            name = printing.text("name") ?: return null,
            setCode = printing.text("set_code") ?: return null,
            edition = printing.text("edition"),
            collectorNumber = printing.text("collector_number"),
            artVariation = printing.text("art_variation"),
            pitch = printing.whole("pitch")?.toUInt(),
            language = printing.text("language") ?: return null,
            frame = printing.text("frame"),
            border = printing.text("border"),
            promo = printing.truth("promo"),
        ),
        text("finish") ?: return null,
        text("condition")?.let { name -> Condition.entries.firstOrNull { it.stored == name } },
    )
}

private val Condition.stored: String
    get() = name.lowercase()

/** A time as the core writes one, such as `2026-12-01T19:02:11.250-05:00`; null when it is not one. */
fun coreTime(text: String): Instant? = runCatching { OffsetDateTime.parse(text).toInstant() }.getOrNull()
