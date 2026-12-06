package com.riffletcg.riffle.scan

import uniffi.riffle_core_api.ScanMode
import uniffi.riffle_core_api.ScanReason
import uniffi.riffle_core_api.ScanSettings

/** A product the scanner offers for a card, with its printing and its score from 0 to 1. */
data class Candidate(val productId: String, val printing: Printing, val score: Double)

/** Why the scanner asks instead of accepting. */
enum class Doubt(val reason: String) {
    LOOK_ALIKE("These printings look alike, and the scanner cannot tell them apart."),
    CODE_VETO("The code printed on the card names another printing than the picture matches."),
    LOCK("The picture matches a printing outside the set or language this session is limited to."),
    ;

    companion object {
        fun of(reason: ScanReason?) = when (reason) {
            ScanReason.CODE_VETO -> CODE_VETO
            ScanReason.LOCK -> LOCK
            else -> LOOK_ALIKE
        }
    }
}

/** What the scanner does with one card, with no help. */
sealed interface Verdict {
    data class Accepted(val candidate: Candidate) : Verdict

    /** The candidates worth showing, best first. */
    data class Asked(val candidates: List<Candidate>, val doubt: Doubt) : Verdict

    data class Refused(val bestScore: Double?) : Verdict

    /** The candidate offered first, if any. */
    val offered: Candidate?
        get() = when (this) {
            is Accepted -> candidate
            is Asked -> candidates.firstOrNull()
            is Refused -> null
        }

    val score: Double?
        get() = if (this is Refused) bestScore else offered?.score

    /** The decision as the scan trace records it. */
    val decision: String
        get() = when (this) {
            is Accepted -> "accepted"
            is Asked -> "asked"
            is Refused -> "refused"
        }
}

/** Ask on a thin lead, with no locks, offering up to three printings: how the app scans. */
val askOnDoubt = ScanSettings(ScanMode.ASK, null, null, 3u)
