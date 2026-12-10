package com.riffletcg.riffle.scan

import java.time.Clock
import uniffi.riffle_core.collectionGains
import uniffi.riffle_core.countCopies
import uniffi.riffle_core.moveCopies
import uniffi.riffle_core.scanKeepSettings
import uniffi.riffle_core.scanOpen
import uniffi.riffle_core.scanPlace
import uniffi.riffle_core.scanRecord
import uniffi.riffle_core.scanRemove
import uniffi.riffle_core.scanSaved
import uniffi.riffle_core.scanSettings
import uniffi.riffle_core.syncRows
import uniffi.riffle_core.undoImport
import uniffi.riffle_core_api.Alternative
import uniffi.riffle_core_api.Booked
import uniffi.riffle_core_api.Gains
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Imported
import uniffi.riffle_core_api.KeptSettings
import uniffi.riffle_core_api.Lot
import uniffi.riffle_core_api.Moment
import uniffi.riffle_core_api.Money
import uniffi.riffle_core_api.NewScan
import uniffi.riffle_core_api.Problem
import uniffi.riffle_core_api.Record
import uniffi.riffle_core_api.Recorded
import uniffi.riffle_core_api.Saved
import uniffi.riffle_core_api.SessionSettings

/** What the core refused or could not read, with its code and parameters. */
class SavedCardsError(val problem: Problem) : Exception(problem.code)

/**
 * Everything the app saves, in the core's local database on the phone.
 *
 * The core keeps the lots and scans, moves copies between them, and writes the exports, as it
 * does for the iPhone; this gives it the database's path, the space the database caches, and the
 * moment of each change, and turns the core's problems into errors. Opening the database finishes
 * any move a crash cut short. Every change is queued in the database for the service, and nothing
 * here sends it.
 */
class SavedCards(private val database: String, spaceId: String, private val clock: Clock = Clock.systemDefaultZone()) {
    init {
        raise(scanOpen(database, spaceId, now()).problems)
    }

    /**
     * Record what the scanner decided about one card, and give the scan's id. An accepted card is
     * saved as the printing offered; a card asked about or refused is saved only when a person
     * places it.
     */
    fun record(scan: NewScan): String = recorded(scanRecord(database, scan, now()))

    /** Save a scan's copy as a person says. The copy leaves the lot it was in and joins the lot that matches. */
    fun place(scan: String, holding: Holding) {
        recorded(scanPlace(database, scan, holding, now()))
    }

    /** Take a scan's copy out of the collection. The scan stays in the trace. */
    fun remove(scan: String) {
        recorded(scanRemove(database, scan, now()))
    }

    /** The lots that hold a copy and every scan, oldest first. */
    fun saved(): Saved = scanSaved(database).also { raise(it.problems) }

    /**
     * The person's choices for this phone, kept in the database and never synced: the usual ones,
     * with the problem, when what was kept cannot be read.
     */
    fun settings(): KeptSettings = scanSettings(database)

    fun keep(settings: SessionSettings) = raise(scanKeepSettings(database, settings).problems)

    /**
     * What importing a collection file against a catalog would do, read and matched as an import
     * reads and matches it, with nothing kept: how its rows would fare, the copies it would add,
     * what the file said that would not be read, and the problem that would refuse it. The
     * currency is that of the file's purchase prices where the file names none.
     */
    fun preview(text: String, currency: String?, catalog: Catalog): Imported = catalog.index.previewImport(database, text, currency)

    /**
     * Import a collection file of the catalog's game: the core reads it, matches its rows, and
     * keeps the import, each row's outcome, and the copies of the rows matched, at the cost the
     * file states in a currency it or the person names, together.
     */
    fun importFile(text: String, name: String?, currency: String?, catalog: Catalog): Imported =
        imported(catalog.index.importCollection(database, text, name, currency, now()))

    /** Match an import's rows that fit several cards or none against a catalog again, and add the copies of those that match now. */
    fun rerun(importId: String, catalog: Catalog): Imported = imported(catalog.index.rerunImport(database, importId, emptyList(), now()))

    /**
     * Settle a row to the card the person chose, and to its printing when the choice names one. A
     * row whose name fit several cards has its copies added; a matched row whose set and number fit
     * several printings has its copies moved to the one chosen, and reports none added. Undoing the
     * import takes them back either way.
     */
    fun settle(row: ImportRow, choice: Alternative, catalog: Catalog): Imported =
        imported(catalog.index.settleImportRow(database, row.importId, row.line.toUInt(), choice.itemId, choice.productId, now()))

    /** Take back every copy an import added. The core does nothing when some were sold or moved. */
    fun undo(importId: String): Imported = imported(undoImport(database, importId, now()))

    /** Every import, newest first, with its rows. */
    fun imports(): List<Import> = imports(rows("imports"), rows("import_rows"))

    /**
     * Add copies to a lot, or take them from it, on a day, with what was paid for them or got for
     * them when the person gives it. A lot left with no copies is kept, so a gain made on it still
     * names the card, and is no longer listed as saved.
     */
    fun count(lot: Lot, quantity: Int, paid: Money?, day: String? = null) = booked(countCopies(database, lot.id, quantity, paid, day, now()))

    /**
     * Move copies from a lot to the lot of a holding, opening it if there is none, or out of the
     * collection with no holding, with no money stated: a correction, not a sale.
     */
    fun move(copies: Int, lot: Lot, holding: Holding?) = booked(moveCopies(database, lot.id, copies.toUInt(), holding, now()))

    /** The gains and losses of every copy taken from the collection, each with what its lot held, as the core works them out from the ledger. */
    fun gains(): Gains = collectionGains(database)

    private fun rows(entity: String): List<Record> = syncRows(database, entity).also { raise(it.problems) }.rows

    private fun booked(result: Booked) = raise(result.problems)

    private fun imported(result: Imported): Imported = result.also { raise(it.problems) }

    /** The moment the clock reads now, with the offset from UTC of the clock's zone. */
    private fun now(): Moment {
        val instant = clock.instant()
        return Moment(instant.toEpochMilli(), clock.zone.rules.getOffset(instant).totalSeconds)
    }

    private fun recorded(result: Recorded): String {
        raise(result.problems)
        return result.scanId.orEmpty()
    }

    private fun raise(problems: List<Problem>) {
        problems.firstOrNull()?.let { throw SavedCardsError(it) }
    }
}
