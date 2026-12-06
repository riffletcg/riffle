package com.riffletcg.riffle.scan

import java.time.Clock
import java.time.Instant
import java.util.UUID
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import uniffi.riffle_core.syncApplyAll
import uniffi.riffle_core.syncBegin
import uniffi.riffle_core.syncRows
import uniffi.riffle_core.syncStatus
import uniffi.riffle_core_api.Operation

/** One or more copies of one product in one finish and condition. */
data class Lot(val id: String, val holding: Holding, val quantity: Long, val firstSaved: String)

/** One card shown to the scanner: what it decided alone, and where the copy is saved now, if anywhere. */
data class ScanRecord(
    val id: String,
    val scannedAt: String,
    val decision: String,
    val offered: Holding?,
    val score: Double?,
    val method: String,
    val lotId: String?,
)

/**
 * The person's lots and scans, kept in the core's local database.
 *
 * A lot's quantity is the sum of the ledger transactions that name it: a scan placed in a lot
 * acquires a copy, and a correction or a removal adjusts. A move of a copy is one transaction. Every
 * change is queued in the database for the service, and nothing here sends it.
 */
class SavedCards(private val database: String, spaceId: String, private val clock: Clock = Clock.systemUTC()) {
    init {
        val begun = syncBegin(database, spaceId)
        begun.problems.firstOrNull()?.let { throw ScanError("The saved cards could not be opened: ${it.code}.") }
    }

    /** The lots that hold a copy, oldest first. */
    fun lots(): List<Lot> = rows(HOLDINGS).mapNotNull { (id, record, quantity) ->
        val lot = Lot(id, holding(record) ?: return@mapNotNull null, quantity ?: 0, record.text("first_saved").orEmpty())
        lot.takeIf { it.quantity > 0 }
    }.sortedBy { it.firstSaved }

    /** Every scan, oldest first. */
    fun scans(): List<ScanRecord> = rows(SCANS).map { (id, record, _) ->
        ScanRecord(
            id = id,
            scannedAt = record.text("scanned_at").orEmpty(),
            decision = record.text("decision").orEmpty(),
            offered = (record["offered"] as? JsonObject)?.let(::holding),
            score = (record["score"] as? JsonPrimitive)?.doubleOrNull,
            method = record.text("method").orEmpty(),
            lotId = record.text("lot_id"),
        )
    }.sortedBy { it.scannedAt }

    /** How many changes wait to be sent to the service. */
    fun queued(): Int = syncStatus(database).queued.toInt()

    /** Record what the scanner decided about a card, with nothing saved yet. */
    fun record(decision: String, offered: Holding?, score: Double?, method: String): String = apply(
        change(
            SCANS, null, "create",
            buildJsonObject {
                put("scanned_at", Instant.now(clock).toString())
                put("decision", decision)
                put("offered", offered?.let(::json) ?: JsonNull)
                put("score", score)
                put("method", method)
            },
        ),
    ).single()

    /** Save a scan's copy as a holding: in the lot that holds it already, or a new one. A copy saved before moves. */
    fun place(scan: String, holding: Holding) = move(scan, holding)

    /** Take a scan's copy out of its lot, leaving the scan in the trace. */
    fun remove(scan: String) = move(scan, null)

    /** The newest scan whose copy is in a lot. */
    fun newestScan(lot: String): String? = scans().lastOrNull { it.lotId == lot }?.id

    private fun lotOf(scan: String) = scans().firstOrNull { it.id == scan }?.lotId

    /**
     * Move a scan's copy to the lot for a holding, or out of every lot, in one transaction: the ledger
     * transaction, the scan's lot, and the lot it leaves, deleted once it holds no copy, are written
     * together or not at all.
     */
    private fun move(scan: String, holding: Holding?) {
        val from = lotOf(scan)
        val lots = lots()
        val to = holding?.let { wanted -> lots.firstOrNull { it.holding == wanted } }
        val opened = holding?.takeIf { to == null }?.let { lotRow(UUID.randomUUID().toString(), it) }
        val lot = to?.id ?: opened?.text("id")
        if (from == lot) {
            return
        }
        val fields = buildJsonObject {
            put(
                "entries",
                buildJsonArray {
                    from?.let { add(entry(it, -1)) }
                    lot?.let { add(entry(it, 1)) }
                },
            )
            put("occurred_at", Instant.now(clock).toString())
            opened?.let { put("holdings", buildJsonArray { add(it) }) }
        }
        val changes = listOfNotNull(
            change(LEDGER, null, if (from == null) "acquire" else "adjust", fields),
            change(SCANS, scan, "set_fields", buildJsonObject { put("lot_id", lot) }),
            from?.takeIf { left -> lots.firstOrNull { it.id == left }?.quantity == 1L }
                ?.let { change(HOLDINGS, it, "delete", JsonObject(emptyMap())) },
        )
        apply(*changes.toTypedArray())
    }

    private fun lotRow(id: String, holding: Holding) = buildJsonObject {
        put("id", id)
        json(holding).forEach { (key, value) -> put(key, value) }
        put("first_saved", Instant.now(clock).toString())
    }

    private fun change(entity: String, row: String?, operation: String, fields: JsonObject) =
        Operation(entity, row, operation, fields.toString())

    /** Apply changes in one transaction, all of them or none, and give the rows they wrote. */
    private fun apply(vararg changes: Operation): List<String> {
        val applied = syncApplyAll(database, changes.toList())
        applied.problems.firstOrNull()?.let { throw ScanError("That could not be saved: ${it.code}.") }
        return applied.rowIds
    }

    private data class Row(val id: String, val record: JsonObject, val quantity: Long?)

    private fun rows(entity: String): List<Row> {
        val read = syncRows(database, entity)
        read.problems.firstOrNull()?.let { throw ScanError("The saved cards could not be read: ${it.code}.") }
        return read.rows.map { Row(it.id, Json.parseToJsonElement(it.record).jsonObject, it.quantity) }
    }

    private companion object {
        const val HOLDINGS = "holdings"
        const val LEDGER = "ledger_transactions"
        const val SCANS = "scans"

        fun entry(lot: String, quantity: Int) = buildJsonObject {
            put("holding_id", lot)
            put("qty", quantity)
        }

        fun json(holding: Holding) = buildJsonObject {
            put("product_id", holding.productId)
            put("finish", holding.finish)
            put("condition", holding.condition?.code)
        }

        fun holding(record: JsonObject): Holding? {
            val product = record.text("product_id") ?: return null
            return Holding(product, record.text("finish") ?: "normal", Condition.of(record.text("condition")))
        }

        fun JsonObject.text(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull
    }
}
