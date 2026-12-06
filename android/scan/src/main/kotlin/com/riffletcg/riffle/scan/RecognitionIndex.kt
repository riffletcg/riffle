package com.riffletcg.riffle.scan

import java.util.UUID
import uniffi.riffle_core.loadIndex
import uniffi.riffle_core.readPhoto
import uniffi.riffle_core.recognize
import uniffi.riffle_core.unloadIndex
import uniffi.riffle_core_api.Outcome
import uniffi.riffle_core_api.ScanReason
import uniffi.riffle_core_api.ScanSettings

/**
 * A recognition index in the core's format, with the printings its entries name.
 *
 * The core keeps the index in memory, reads each picture by the method the index names, and
 * decides every scan against it. This holds the name the core keeps it under and turns the core's
 * answers into printings a person can read.
 */
class RecognitionIndex(index: ByteArray, val printings: Map<String, Printing>) : AutoCloseable {
    private val name = "scan-${UUID.randomUUID()}"
    val game: String
    val modelVersion: String

    init {
        val info = loadIndex(name, index)
        val game = info.game
        val modelVersion = info.modelVersion
        if (info.problems.isNotEmpty() || game == null || modelVersion == null) {
            unloadIndex(name)
            throw ScanError("The file is not a recognition index this build can read: ${info.problems.joinToString { it.code }}.")
        }
        this.game = game
        this.modelVersion = modelVersion
    }

    /** Decide a card from its picture's file and the lines of text read from it. */
    fun verdict(picture: ByteArray, text: List<String>, settings: ScanSettings = askOnDoubt): Verdict {
        val reading = readPhoto(name, picture, text)
        reading.problems.firstOrNull()?.let {
            throw ScanError("The core could not read the picture by $modelVersion, the index's method: ${it.code}.")
        }
        val scan = recognize(name, reading.fingerprint.orEmpty(), reading.signals, settings)
        scan.problems.firstOrNull()?.let { throw ScanError("The core could not decide the scan: ${it.code}.") }
        val listed = scan.candidates.map { candidate(it.productId, it.score) }
        return when (scan.outcome) {
            Outcome.ACCEPT -> Verdict.Accepted(candidate(scan.productId.orEmpty(), scan.score))
            // Only the printings too close to the best to tell apart are offered.
            Outcome.ASK if scan.reason == ScanReason.THIN_MARGIN ->
                Verdict.Asked(listed.filter { it.score >= scan.score - scan.requiredMargin }, Doubt.LOOK_ALIKE)
            Outcome.ASK -> Verdict.Asked(listed, Doubt.of(scan.reason))
            Outcome.REFUSE -> Verdict.Refused(if (listed.isEmpty()) null else scan.score)
        }
    }

    private fun candidate(product: String, score: Double): Candidate {
        val printing = printings[product] ?: throw ScanError("The index names $product, which its printings file does not hold.")
        return Candidate(product, printing, score)
    }

    override fun close() {
        unloadIndex(name)
    }
}
