package com.riffletcg.riffle.scan

import java.time.Instant
import kotlinx.serialization.json.JsonObject
import uniffi.riffle_core_api.Alternative
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Imported
import uniffi.riffle_core_api.Problem
import uniffi.riffle_core_api.Record

/** What became of one row of an imported file, by the name the core keeps it under. */
enum class ImportStatus(val stored: String) {
    /** Matched to a printing or a card; its copies are in the collection. */
    MATCHED("matched"),

    /** Its name fits more than one card. */
    AMBIGUOUS("ambiguous"),

    /** It matches nothing in the release. */
    UNMATCHED("unmatched"),

    /** It could not be read. */
    UNREADABLE("unreadable"),

    /** It is of another game than the import's. */
    OTHER_GAME("other_game"),
}

/** A collection file imported on any of the person's devices, with each of its rows. */
data class Import(
    val id: String,
    val game: String,
    /** The layout the core read the file in, such as `manabox`. */
    val layout: String,
    val fileName: String?,
    /** When it was imported, run again, and undone, as the core writes a time. */
    val importedAt: String,
    val rerunAt: String?,
    val undoneAt: String?,
    /** What the file's header said that was not read, such as a column no layout knows. */
    val problems: List<Problem>,
    /** The file's rows, in its order. */
    val rows: List<ImportRow>,
) {
    /** How many of its rows have a status. */
    fun count(status: ImportStatus) = rows.count { it.status == status }

    /** Whether running it again could match more: some row fits several cards or none. */
    val canRerun: Boolean
        get() = undoneAt == null && count(ImportStatus.AMBIGUOUS) + count(ImportStatus.UNMATCHED) > 0
}

/** One row of an imported file and what became of it. */
data class ImportRow(
    val id: String,
    val importId: String,
    /** The line of the file the row starts on. */
    val line: Int,
    val status: ImportStatus,
    /**
     * The printing, finish, and condition its copies are held as: the printing it was matched or
     * settled to, else the row as the file gives it; null when the row could not be read.
     */
    val holding: Holding?,
    val quantity: Int,
    /** Why it could not be read. */
    val problems: List<Problem>,
    /** The printing it was pinned to; null when it was matched by its name, or not at all. */
    val productId: String?,
    /** The cards its name fits, or the printings its set and number fit, when several do. */
    val alternatives: List<Alternative>,
) {
    /**
     * What a person may settle the row to: while its name fits several cards, each of them, with the
     * printing it names, if any; once it is matched to a card whose set and number fit several
     * printings, each of those but the one its copies are held as.
     */
    val choices: List<Alternative>
        get() = when (status) {
            ImportStatus.AMBIGUOUS -> alternatives
            ImportStatus.MATCHED -> alternatives.filter { it.productId != null && it.productId != productId }
            else -> emptyList()
        }
}

/** How many of a file's rows the core gave a status, in an import or a preview of one. */
fun Imported.count(status: ImportStatus): Int = when (status) {
    ImportStatus.MATCHED -> matched
    ImportStatus.AMBIGUOUS -> ambiguous
    ImportStatus.UNMATCHED -> unmatched
    ImportStatus.UNREADABLE -> unreadable
    ImportStatus.OTHER_GAME -> otherGame
}.toInt()

/**
 * Whether a preview says the file has purchase prices whose currency it does not name, as Moxfield
 * and Archidekt files do: the person names it, or the copies are imported with no cost.
 */
val Imported.asksCurrency: Boolean
    get() = warnings.any { it.code == CURRENCY_UNKNOWN }

/** The core's warning that a file's prices were not read for want of a currency. */
private const val CURRENCY_UNKNOWN = "collection.currency_unknown"

/** The imports of the local database, newest first, each with its rows in the file's order. */
internal fun imports(imports: List<Record>, rows: List<Record>): List<Import> {
    val byImport = rows.mapNotNull { importRow(it) }.groupBy { it.importId }
    return imports.mapNotNull { kept ->
        val record = record(kept.record) ?: return@mapNotNull null
        Import(
            id = kept.id,
            game = record.text("game") ?: return@mapNotNull null,
            layout = record.text("layout") ?: return@mapNotNull null,
            fileName = record.text("file_name"),
            importedAt = record.text("imported_at") ?: return@mapNotNull null,
            rerunAt = record.text("rerun_at"),
            undoneAt = record.text("undone_at"),
            problems = record.problems(),
            rows = byImport[kept.id].orEmpty().sortedBy { it.line },
        )
    }.sortedByDescending { coreTime(it.importedAt) ?: Instant.MIN }
}

private fun importRow(kept: Record): ImportRow? {
    val record = record(kept.record) ?: return null
    val raw = record["raw"] as? JsonObject
    return ImportRow(
        id = kept.id,
        importId = record.text("import_id") ?: return null,
        line = record.whole("row")?.toInt() ?: return null,
        status = ImportStatus.entries.firstOrNull { it.stored == record.text("status") } ?: return null,
        holding = ((record["holding"] ?: raw?.get("holding")) as? JsonObject)?.holding(),
        quantity = raw?.whole("quantity")?.toInt() ?: 0,
        problems = record.problems(),
        productId = record.text("product_id"),
        alternatives = record.objects("alternatives").mapNotNull { alternative ->
            Alternative(alternative.text("item_id") ?: return@mapNotNull null, alternative.text("name").orEmpty(), alternative.text("product_id"))
        },
    )
}
