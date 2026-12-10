package com.riffletcg.riffle.scan

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.flow.updateAndGet
import uniffi.riffle_core.collectionCsv
import uniffi.riffle_core.isSameHolding
import uniffi.riffle_core.isSamePrinting
import uniffi.riffle_core.scanTraceCsv
import uniffi.riffle_core_api.Alternative
import uniffi.riffle_core_api.Condition
import uniffi.riffle_core_api.Decision
import uniffi.riffle_core_api.Gains
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Imported
import uniffi.riffle_core_api.Lot
import uniffi.riffle_core_api.Money
import uniffi.riffle_core_api.NewScan
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.Problem
import uniffi.riffle_core_api.ScanRecord
import uniffi.riffle_core_api.ScanSettings
import uniffi.riffle_core_api.SessionSettings

/** The game a printing belongs to when no loaded index names another. */
const val DEFAULT_GAME = "fab"

/**
 * What went wrong, for the app to say in words of its own. Where the core refused or could not
 * read something, its problem says why.
 */
sealed interface SessionProblem {
    /** A picture could not be read or decided; the detail is for the log. */
    data class PictureUnreadable(val detail: String?) : SessionProblem

    /** The recognition index could not be loaded, so cards are chosen by hand. */
    data object IndexNotLoaded : SessionProblem

    /** The files chosen are not the two files of a recognition index. */
    data object IndexFilesUnusable : SessionProblem

    /** A change to the saved cards was not saved. */
    data class NotSaved(val problem: Problem?) : SessionProblem

    /** The saved cards could not be read. */
    data class NotRead(val problem: Problem?) : SessionProblem

    /** A setting was not kept. */
    data class SettingNotKept(val problem: Problem?) : SessionProblem

    /** The settings kept on the phone could not be read, so the usual ones are in use. */
    data class SettingsNotRead(val problem: Problem) : SessionProblem

    /** A collection file was not imported. */
    data class NotImported(val problem: Problem?) : SessionProblem

    /** An import was not run again or undone. */
    data class ImportNotChanged(val problem: Problem?) : SessionProblem
}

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
        /** Every collection file imported, newest first. */
        val imports: List<Import> = emptyList(),
        /** The index in use, or null when none is loaded and every card is chosen by hand. */
        val index: RecognitionIndex? = null,
        /** How the core decides a scan: the mode, and the set and language every scan is limited to. */
        val settings: ScanSettings = askOnDoubt,
        /** The finish and condition the next copies are saved with. */
        val finish: String = "normal",
        val condition: Condition? = null,
        /** Whether the first-run screen has been read. */
        val welcomed: Boolean = false,
        /** The last thing that went wrong. */
        val problem: SessionProblem? = null,
    )

    private val current: MutableStateFlow<State>
    val state: StateFlow<State>

    init {
        val kept = saved.settings()
        current = MutableStateFlow(
            State(
                index = index,
                settings = kept.settings.scan,
                finish = kept.settings.finish,
                condition = kept.settings.condition,
                welcomed = kept.settings.welcomed,
                problem = kept.problems.firstOrNull()?.let(SessionProblem::SettingsNotRead),
            ),
        )
        state = current.asStateFlow()
        refresh()
    }

    fun use(index: RecognitionIndex?) {
        val old = state.value.index
        current.update { it.copy(index = index) }
        if (old !== index) {
            old?.close()
        }
    }

    fun setSettings(settings: ScanSettings) = keep { it.copy(settings = settings) }

    fun setFinish(finish: String) = keep { it.copy(finish = finish) }

    fun setCondition(condition: Condition?) = keep { it.copy(condition = condition) }

    fun setWelcomed(welcomed: Boolean) = keep { it.copy(welcomed = welcomed) }

    fun report(problem: SessionProblem) = current.update { it.copy(problem = problem) }

    fun dismissProblem() = current.update { it.copy(problem = null) }

    /** The game being scanned: the loaded index's, or the default when none is loaded. */
    val scannedGame: String
        get() = state.value.index?.game ?: DEFAULT_GAME

    /** The sets a scan can be limited to: those of the loaded index, and the limit in place if the index has none of it. */
    val lockableSets: List<String>
        get() = choices(state.value.settings.setLock) { it.setCode }

    /** The languages a scan can be limited to, in the same way. */
    val lockableLanguages: List<String>
        get() = choices(state.value.settings.languageLock) { it.language }

    /**
     * Scan one picture of a card, from the camera or from the person's photos, with the text read
     * from it. Each picture is one scan, as a tap is: the person decides when a copy counts.
     */
    fun scan(frame: Frame, text: List<String>) = scan { index, settings -> index.verdict(frame, text, settings) }

    /** Scan one picture's file, for an index made by `exact-bytes-1`, which recognises a file and not a photograph. */
    fun scan(picture: ByteArray, text: List<String>) = scan { index, settings -> index.verdict(picture, text, settings) }

    private fun scan(decide: (RecognitionIndex, ScanSettings) -> Verdict) {
        val index = state.value.index ?: return
        if (state.value.moment !is Moment.Question) {
            val verdict = try {
                decide(index, state.value.settings)
            } catch (error: ScanError) {
                report(SessionProblem.PictureUnreadable(error.message))
                return
            }
            attempt { take(verdict, index.modelVersion) }
        }
    }

    /** Act on a verdict: the core saves what was accepted, and records every scan. */
    internal fun take(verdict: Verdict, method: String) {
        val offered = verdict.offered?.let { holding(it.printing) }
        val scan = saved.record(NewScan(verdict.decision, offered, verdict.score, method))
        val moment = when (verdict) {
            is Verdict.Accepted -> offered?.let(Moment::Saved) ?: Moment.Looking
            is Verdict.Asked -> Moment.Question(scan, verdict.candidates, verdict.doubt)
            is Verdict.Refused -> Moment.Refused(scan)
        }
        current.update { it.copy(moment = moment) }
    }

    /** Answer the open question, or name the card refused, with one of the index's products. */
    fun answer(productId: String) {
        state.value.index?.printings?.get(productId)?.let { save(holding(it)) }
    }

    /**
     * Save a printing a person chose: for the card asked about or refused, or else as a new scan
     * made with no recognition, which the trace records as manual.
     */
    fun save(holding: Holding) = attempt {
        val scan = pendingScan ?: saved.record(NewScan(Decision.ASKED))
        saved.place(scan, holding)
        current.update { it.copy(moment = Moment.Saved(holding)) }
    }

    /** Leave the open question, or the refused card, with nothing saved. */
    fun skip() = current.update { it.copy(moment = Moment.Looking) }

    /**
     * Correct the newest copy in a lot: it moves to the lot that matches the new holding. A lot no
     * scan put a copy in, such as one an import filled, gives one of its copies.
     */
    fun correct(lot: Lot, holding: Holding) = attempt {
        lot.newestScan?.let { saved.place(it, holding) } ?: saved.move(1, lot, holding)
        follow(lot, holding)
    }

    /** Take the newest copy out of a lot. */
    fun removeCopy(lot: Lot) = attempt {
        lot.newestScan?.let(saved::remove) ?: saved.move(1, lot, null)
        follow(lot, null)
    }

    /** Add copies bought to a lot, or take copies sold from it, on a day, with the price when the person gives it. */
    fun count(lot: Lot, quantity: Int, paid: Money?, day: String) = attempt { saved.count(lot, quantity, paid, day) }

    /** The gains and losses of every copy sold, each with what its lot held, worked out by the core from the ledger. */
    fun gains(): Gains = saved.gains()

    /** The printings of the loaded index as a release, which collection files are matched against and searched; null when no index is loaded. */
    val catalog: Catalog?
        get() = state.value.index?.catalog

    /**
     * What importing a collection file against the loaded index's printings would do, with
     * nothing kept, its prices in the currency named where the file names none; null when no
     * index is loaded.
     */
    fun preview(text: String, currency: String?): Imported? = catalog?.let { saved.preview(text, currency, it) }

    /** Import a collection file against the loaded index's printings. Gives what the core did, or null when it refused, and then says why. */
    fun importFile(text: String, name: String?, currency: String?): Imported? =
        catalog?.let { catalog -> importing(SessionProblem::NotImported) { saved.importFile(text, name, currency, catalog) } }

    /** Match an import's unsettled rows against the loaded index's printings again. */
    fun rerun(kept: Import): Imported? = catalog?.let { catalog -> importing(SessionProblem::ImportNotChanged) { saved.rerun(kept.id, catalog) } }

    /** Take back every copy an import added. */
    fun undo(kept: Import): Imported? = importing(SessionProblem::ImportNotChanged) { saved.undo(kept.id) }

    /** Settle an import row to the card, or printing, the person chose. */
    fun settle(row: ImportRow, choice: Alternative): Imported? =
        catalog?.let { catalog -> importing(SessionProblem::ImportNotChanged) { saved.settle(row, choice, catalog) } }

    /** The printings a lot's copy is most likely to be instead: those the index holds under the same card id or name. */
    fun alternatives(printing: Printing): List<Printing> =
        state.value.index?.printings.orEmpty().entries.sortedBy { it.key }.map { it.value }.filter {
            !isSamePrinting(it, printing) && ((it.cardId != null && it.cardId == printing.cardId) || it.name == printing.name)
        }

    /** `collection.csv`, as the core writes it from the lots. */
    val collectionFile: String
        get() = collectionCsv(state.value.lots).text

    /** `scan-trace.csv`, as the core writes it from the scans. */
    val scanTraceFile: String
        get() = scanTraceCsv(state.value.scans).text

    /** A printing in the finish and condition the next copies are saved with. */
    private fun holding(printing: Printing) = Holding(printing, state.value.finish, state.value.condition)

    private fun choices(lock: String?, field: (Printing) -> String): List<String> =
        (state.value.index?.printings.orEmpty().values.map(field) + listOfNotNull(lock)).toSortedSet().toList()

    private val pendingScan: String?
        get() = when (val moment = state.value.moment) {
            is Moment.Question -> moment.scan
            is Moment.Refused -> moment.scan
            else -> null
        }

    /** Keep the scan screen on the copy it last saved when that copy is corrected or removed. */
    private fun follow(lot: Lot, holding: Holding?) = current.update {
        val shown = (it.moment as? Moment.Saved)?.holding
        if (shown != null && isSameHolding(shown, lot.holding)) it.copy(moment = holding?.let(Moment::Saved) ?: Moment.Looking) else it
    }

    /** Change a setting, and keep the settings in the database. */
    private fun keep(change: (State) -> State) {
        val changed = current.updateAndGet(change)
        try {
            saved.keep(SessionSettings(changed.settings, changed.finish, changed.condition, changed.welcomed))
        } catch (error: SavedCardsError) {
            report(SessionProblem.SettingNotKept(error.problem))
        }
    }

    /** Run a change to the saved cards, say what went wrong if it fails, and reload what is shown. */
    private fun attempt(change: () -> Unit) {
        try {
            change()
        } catch (error: SavedCardsError) {
            report(SessionProblem.NotSaved(error.problem))
        }
        refresh()
    }

    /** Run a step of an import, say why the core refused it if it did, and reload what is shown. */
    private fun importing(refused: (Problem?) -> SessionProblem, step: () -> Imported): Imported? = try {
        step()
    } catch (error: SavedCardsError) {
        report(refused(error.problem))
        null
    } finally {
        refresh()
    }

    private fun refresh() {
        try {
            val read = saved.saved()
            val imports = saved.imports()
            current.update { it.copy(lots = read.lots, scans = read.scans, imports = imports) }
        } catch (error: SavedCardsError) {
            report(SessionProblem.NotRead(error.problem))
        }
    }
}
