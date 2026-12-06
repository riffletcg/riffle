package com.riffletcg.riffle.scan

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject

/** Something a scan went wrong on, in words a person can read. */
class ScanError(message: String) : Exception(message)

/**
 * One printing of a card, by what is printed on it: what a person reads to tell it from others.
 *
 * Every game prints a name, a set, and a language. Flesh and Blood also prints a card id, and
 * its printings differ by edition, art variation, and pitch.
 */
data class Printing(
    val name: String,
    val setCode: String,
    val collectorNumber: String? = null,
    val language: String = "en",
    val cardId: String? = null,
    val edition: String? = null,
    val artVariation: String? = null,
    val pitch: Int? = null,
)

/** The copies a lot holds: a product in one finish and condition. */
data class Holding(val productId: String, val finish: String, val condition: Condition?)

enum class Condition(val code: String) {
    NEAR_MINT("NM"),
    LIGHTLY_PLAYED("LP"),
    MODERATELY_PLAYED("MP"),
    HEAVILY_PLAYED("HP"),
    DAMAGED("DMG"),
    ;

    companion object {
        fun of(code: String?) = entries.firstOrNull { it.code == code }
    }
}

/** Read a printings file: each product's printing, by its product id. */
fun readPrintings(text: String): Map<String, Printing> =
    Json.parseToJsonElement(text).jsonObject.mapValues { (product, value) ->
        val fields = value.jsonObject
        fun text(key: String) = fields[key]?.jsonPrimitive?.contentOrNull
        fun required(key: String) = text(key) ?: throw ScanError("The printings file gives $product no $key.")
        Printing(
            name = required("name"),
            setCode = required("set_code"),
            collectorNumber = text("collector_number"),
            language = text("language") ?: "en",
            cardId = text("card_id"),
            edition = text("edition"),
            artVariation = text("art_variation"),
            pitch = fields["pitch"]?.jsonPrimitive?.intOrNull,
        )
    }

/** Write printings as a printings file, by product id. */
fun writePrintings(printings: Map<String, Printing>): String = buildJsonObject {
    for ((product, printing) in printings.toSortedMap()) {
        putJsonObject(product) {
            put("name", printing.name)
            put("set_code", printing.setCode)
            put("language", printing.language)
            printing.collectorNumber?.let { put("collector_number", it) }
            printing.cardId?.let { put("card_id", it) }
            printing.edition?.let { put("edition", it) }
            printing.artVariation?.let { put("art_variation", it) }
            printing.pitch?.let { put("pitch", it) }
        }
    }
}.toString()
