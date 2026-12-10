package com.riffletcg.riffle.scan

import uniffi.riffle_core_api.Decision
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.ScanMode
import uniffi.riffle_core_api.ScanReason
import uniffi.riffle_core_api.ScanSettings

/** A product the scanner offers for a card, with its printing and its score from 0 to 1. */
data class Candidate(val productId: String, val printing: Printing, val score: Double)

/** Why the scanner asks instead of accepting. The app says it in words of its own. */
enum class Doubt {
    /** Two or more printings score too close to tell apart. */
    LOOK_ALIKE,

    /** The code read from the card names another printing than the picture matches. */
    CODE_VETO,

    /** The picture matches a printing the session's limits rule out. */
    LOCK,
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

    val decision: Decision
        get() = when (this) {
            is Accepted -> Decision.ACCEPTED
            is Asked -> Decision.ASKED
            is Refused -> Decision.REFUSED
        }
}

/** Ask on a thin lead, with no locks, offering up to three printings: how the app scans. */
val askOnDoubt = ScanSettings(ScanMode.ASK, null, null, 3u)
