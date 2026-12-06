package com.riffletcg.riffle.scan

import java.nio.file.Files
import uniffi.riffle_core.buildIndex
import uniffi.riffle_core.fingerprintPicture
import uniffi.riffle_core_api.IndexEntry
import uniffi.riffle_core_api.IndexSpec

/** The method the platform builds its indexes with until one is proven on photographs. */
const val PLATFORM_METHOD = "exact-bytes-1"

/** A picture's file, as the tests stand in for one: bytes that name what it shows. */
fun picture(of: String) = "a picture of $of".toByteArray()

/** One product of a test index: its printing, its finish, and the picture of its art. */
data class Product(val id: String, val printing: Printing, val art: String, val finish: String = "normal")

/** The file of an index of products fingerprinted by the platform's method, with the game's numbers. */
fun indexFile(game: String, products: List<Product>, margin: Double = 0.05, method: String = PLATFORM_METHOD): ByteArray {
    val spec = IndexSpec(game, "test", method, "hamming", 32u, 0.9, margin, 0.6, 0.2, 0.15, 0.05, true)
    val entries = products.map {
        val fingerprint = checkNotNull(fingerprintPicture(PLATFORM_METHOD, picture(it.art)).fingerprint)
        val number = it.printing.collectorNumber?.removePrefix(it.printing.setCode)
        IndexEntry(it.id, it.art, it.finish, it.printing.setCode, number, it.printing.language, fingerprint)
    }
    val built = buildIndex(spec, entries)
    check(built.problems.isEmpty()) { built.problems }
    return built.bytes
}

fun index(game: String, products: List<Product>, margin: Double = 0.05, method: String = PLATFORM_METHOD) =
    RecognitionIndex(indexFile(game, products, margin, method), products.associate { it.id to it.printing })

/** A new, empty folder for one test's database. */
fun emptyFolder() = Files.createTempDirectory("riffle-scan").toFile()

const val SPACE = "0c7d2a44-93b8-4c0e-8f3e-6a1d9b6e2f02"

/** The named test set: three cards with art of their own, one card in two editions with one art, and a stranger. */
object TestSet {
    private fun fab(id: String, name: String, edition: String = "none", art: String = id) =
        Product("$id:$edition", Printing(name, id.take(3), id, cardId = id, edition = edition), art)

    val distinct = listOf(fab("TST001", "Stand-in One"), fab("TST002", "Stand-in Two"), fab("TST003", "Stand-in Three"))
    val alpha = fab("TST004", "Stand-in Four", "alpha", art = "TST004")
    val unlimited = fab("TST004", "Stand-in Four", "unlimited", art = "TST004")
    val stranger = fab("ZZZ999", "Stranger")

    fun index() = index("fab", distinct + alpha + unlimited)
}

/** Magic's test set: one card printed in English and in Japanese with the same art. */
object MagicSet {
    private fun bolt(language: String) =
        Product("bolt-mh3-123-$language", Printing("Lightning Bolt", "MH3", "123", language), art = "bolt-art")

    val english = bolt("en")
    val japanese = bolt("ja")
    val other = Product("ponder-mh3-45-en", Printing("Ponder", "MH3", "45"), art = "ponder-art")

    fun index() = index("mtg", listOf(english, japanese, other), margin = 0.04)
}
