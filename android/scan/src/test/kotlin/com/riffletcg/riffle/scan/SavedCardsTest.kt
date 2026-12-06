package com.riffletcg.riffle.scan

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import uniffi.riffle_core.syncApplyAll
import uniffi.riffle_core.syncRows
import uniffi.riffle_core_api.Operation

class SavedCardsTest {
    private val database = File(emptyFolder(), "saved.db").path
    private val saved = SavedCards(database, SPACE)
    private val one = Holding("TST001:none", "normal", Condition.NEAR_MINT)
    private val foil = Holding("TST001:none", "rainbow-foil", Condition.NEAR_MINT)

    private fun scanned(holding: Holding) = saved.record("accepted", holding, 1.0, PLATFORM_METHOD).also { saved.place(it, holding) }

    @Test
    fun `an accepted scan becomes a lot through a ledger transaction, queued for the service`() {
        scanned(one)
        assertEquals(listOf(one to 1L), saved.lots().map { it.holding to it.quantity })
        assertTrue(saved.queued() > 0)
        assertEquals(listOf("accepted"), saved.scans().map { it.decision })
    }

    @Test
    fun `copies alike in every column join one lot`() {
        repeat(3) { scanned(one) }
        assertEquals(listOf(3L), saved.lots().map { it.quantity })
    }

    @Test
    fun `a scan only recorded saves no copy`() {
        saved.record("asked", one, 0.6, PLATFORM_METHOD)
        saved.record("refused", null, 0.2, PLATFORM_METHOD)
        assertTrue(saved.lots().isEmpty())
        assertEquals(listOf("asked", "refused"), saved.scans().map { it.decision })
    }

    @Test
    fun `a correction moves one copy, and the lot keeps the others`() {
        scanned(one)
        val newest = scanned(one)
        saved.place(newest, foil)
        assertEquals(listOf(one to 1L, foil to 1L), saved.lots().map { it.holding to it.quantity })
        assertEquals(saved.lots().single { it.holding == foil }.id, saved.scans().last().lotId)
    }

    @Test
    fun `removing the last copy takes the lot away, and the scan stays in the trace`() {
        val scan = scanned(one)
        saved.remove(scan)
        assertTrue(saved.lots().isEmpty())
        assertEquals(listOf(null), saved.scans().map { it.lotId })
    }

    @Test
    fun `after the database is opened again the saved cards are all there`() {
        repeat(2) { scanned(one) }
        scanned(foil)
        val reopened = SavedCards(database, SPACE)
        assertEquals(saved.lots(), reopened.lots())
        assertEquals(saved.scans(), reopened.scans())
    }

    @Test
    fun `a move whose last change fails leaves the ledger, the scan, and the lot as they were`() {
        val scan = scanned(one)
        val from = saved.lots().single().id
        val queued = saved.queued()
        val transaction = """{"entries": [{"holding_id": "$from", "qty": -1}], "occurred_at": "2026-12-01T19:01:00Z"}"""
        val changes = listOf(
            Operation("ledger_transactions", null, "adjust", transaction),
            Operation("scans", scan, "set_fields", """{"lot_id": null}"""),
            Operation("holdings", from, "delete", "{}"),
            Operation("scans", scan, "create", "{}"),
        )
        val applied = syncApplyAll(database, changes)
        assertEquals(3u, applied.failedAt)
        assertTrue(applied.problems.isNotEmpty())

        assertEquals(1, syncRows(database, "ledger_transactions").rows.size)
        assertEquals(listOf(from), saved.scans().map { it.lotId })
        assertEquals(listOf(one to 1L), saved.lots().map { it.holding to it.quantity })
        assertEquals(queued, saved.queued())
    }
}
