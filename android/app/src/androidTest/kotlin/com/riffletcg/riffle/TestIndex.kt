package com.riffletcg.riffle

import com.riffletcg.riffle.scan.Frame
import uniffi.riffle_core.buildIndex
import uniffi.riffle_core.fingerprintCard
import uniffi.riffle_core.fingerprintPicture
import uniffi.riffle_core.printingsFile
import uniffi.riffle_core_api.IndexEntry
import uniffi.riffle_core_api.IndexSpec
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.ProductPrinting

/** The method that fingerprints a picture's file, which the platform's indexes are made by until they are built from photographs. */
const val FILE_METHOD = "exact-bytes-1"

/** The core's portable fingerprint of a card, which the app reads camera frames and photos by. */
const val CARD_METHOD = "card-dct256-1"

/** A Flesh and Blood stand-in printing, by its card id and edition, a printing of the item of its name. */
fun standIn(cardId: String, name: String, edition: String = "none") =
    ProductPrinting("$cardId:$edition", name, Printing(game = "fab", cardId = cardId, name = name, setCode = cardId.take(3), edition = edition, collectorNumber = cardId, language = "en"))

/** A picture's file fingerprinted by `exact-bytes-1`. */
fun fileFingerprint(file: ByteArray) = checkNotNull(fingerprintPicture(FILE_METHOD, file).fingerprint)

/** A card that fills its frame, fingerprinted by `card-dct256-1`. */
fun cardFingerprint(frame: Frame) = checkNotNull(fingerprintCard(CARD_METHOD, frame.card(frame.corners)).fingerprint)

/**
 * A recognition index's two files, made by the core by `method` from each product's fingerprint,
 * and the printings file beside it.
 */
fun indexFiles(method: String, fingerprints: List<Pair<ProductPrinting, String>>): Pair<ByteArray, String> {
    val spec = IndexSpec("fab", "test", method, "hamming", 32u, 0.9, 0.05, 0.6, 0.2, 0.15, 0.05, true)
    val entries = fingerprints.map { (product, fingerprint) ->
        val printing = product.printing
        IndexEntry(product.productId, null, "normal", printing.setCode, printing.collectorNumber?.removePrefix(printing.setCode), printing.language, fingerprint)
    }
    val built = buildIndex(spec, entries)
    check(built.problems.isEmpty()) { built.problems }
    return built.bytes to printingsFile(fingerprints.map { it.first }).text
}
