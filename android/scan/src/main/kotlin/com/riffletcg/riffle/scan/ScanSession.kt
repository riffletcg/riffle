package com.riffletcg.riffle.scan

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/**
 * The state behind every screen: the scan in progress, what is saved, and what a person may do
 * about either. The screens only show it and call it.
 */
class ScanSession(private val saved: SavedCards, index: RecognitionIndex? = null) {
    /** What the session last did with the card in view. */
    sealed interface Moment {
        data object Looking : Moment

        data class Saved(val holding: Holding) : Moment

        /** A scan waiting for a person to say which printing it is. */
        data class Question(val scan: String, val alternatives: List<Candidate>, val doubt: Doubt) : Moment

        data class Refused(val scan: String) : Moment
    }

    data class State(
        val moment: Moment = Moment.Looking,
        val lots: List<Lot> = emptyList(),
        val scans: List<ScanRecord> = emptyList(),
        /** The index in use, or null when none is loaded and every card is chosen by hand. */
        val index: RecognitionIndex? = null,
        /** The finish and condition the next copies are saved with. */
        val finish: String = "normal",
        val condition: Condition? = null,
        /** The last thing that went wrong, in words a person can read. */
        val problem: String? = null,
    )

    private val current = MutableStateFlow(State(index = index))
    val state: StateFlow<State> = current.asStateFlow()

    init {
        refresh()
    }

    fun use(index: RecognitionIndex?) {
        val old = state.value.index
        current.update { it.copy(index = index) }
        if (old !== index) {
            old?.close()
        }
    }

    fun setFinish(finish: String) = current.update { it.copy(finish = finish) }

    fun setCondition(condition: Condition?) = current.update { it.copy(condition = condition) }

    fun report(problem: String) = current.update { it.copy(problem = problem) }

    fun dismissProblem() = current.update { it.copy(problem = null) }

    /**
     * Scan one picture of a card, from the camera or from the person's photos, with the text read
     * from it. Each picture is one scan, as a tap is: the person decides when a copy counts.
     */
    fun scan(picture: ByteArray, text: List<String>) {
        val index = state.value.index ?: return
        if (state.value.moment !is Moment.Question) {
            attempt { take(index.verdict(picture, text), index.modelVersion) }
        }
    }

    /** Act on a verdict: save what was accepted, and record every scan. */
    internal fun take(verdict: Verdict, method: String) {
        val offered = verdict.offered?.let { holding(it.productId) }
        val scan = saved.record(verdict.decision, offered, verdict.score, method)
        val moment = when (verdict) {
            is Verdict.Accepted -> offered?.let { saved.place(scan, it); Moment.Saved(it) } ?: Moment.Looking
            is Verdict.Asked -> Moment.Question(scan, verdict.candidates, verdict.doubt)
            is Verdict.Refused -> Moment.Refused(scan)
        }
        current.update { it.copy(moment = moment) }
    }

    /** Answer the open question, or name the card refused, with one of the index's products. */
    fun answer(productId: String) = attempt {
        val holding = holding(productId)
        val scan = pendingScan ?: saved.record("asked", null, null, MANUAL)
        saved.place(scan, holding)
        current.update { it.copy(moment = Moment.Saved(holding)) }
    }

    /** Leave the open question, or the refused card, with nothing saved. */
    fun skip() = current.update { it.copy(moment = Moment.Looking) }

    /** Correct the newest copy in a lot: it moves to the lot that matches the new holding. */
    fun correct(lot: Lot, holding: Holding) = attempt {
        saved.newestScan(lot.id)?.let { saved.place(it, holding) }
        follow(lot, holding)
    }

    /** Take the newest copy out of a lot. */
    fun removeCopy(lot: Lot) = attempt {
        saved.newestScan(lot.id)?.let(saved::remove)
        follow(lot, null)
    }

    /** The products a lot's copy is most likely to be instead: those printed with the same card id or name. */
    fun alternatives(productId: String): List<String> {
        val printings = state.value.index?.printings.orEmpty()
        val printing = printings[productId] ?: return emptyList()
        return printings.filter { (other, it) ->
            other != productId && ((it.cardId != null && it.cardId == printing.cardId) || it.name == printing.name)
        }.keys.sorted()
    }

    private fun holding(productId: String) = Holding(productId, state.value.finish, state.value.condition)

    private val pendingScan: String?
        get() = when (val moment = state.value.moment) {
            is Moment.Question -> moment.scan
            is Moment.Refused -> moment.scan
            else -> null
        }

    /** Keep the scan screen on the copy it last saved when that copy is corrected or removed. */
    private fun follow(lot: Lot, holding: Holding?) = current.update {
        if (it.moment == Moment.Saved(lot.holding)) it.copy(moment = holding?.let(Moment::Saved) ?: Moment.Looking) else it
    }

    /** Run a change, show what went wrong if it fails, and reload what is shown. */
    private fun attempt(change: () -> Unit) {
        try {
            change()
        } catch (error: ScanError) {
            current.update { it.copy(problem = error.message) }
        }
        refresh()
    }

    private fun refresh() {
        try {
            val (lots, scans) = saved.lots() to saved.scans()
            current.update { it.copy(lots = lots, scans = scans) }
        } catch (error: ScanError) {
            current.update { it.copy(problem = error.message) }
        }
    }

    private companion object {
        /** The method recorded for a card a person chose with no scan. */
        const val MANUAL = "manual"
    }
}
