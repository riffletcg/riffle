package com.riffletcg.riffle.scan

import java.io.File
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlinx.serialization.json.JsonPrimitive
import uniffi.riffle_core.syncRows
import uniffi.riffle_core_api.Decision
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Money
import uniffi.riffle_core_api.NewScan

/** The ledger and the gains are the core's, and are tested once, in Rust; these check that the phone hands the core a price, and reads back the gains it works out. */
class LedgerTest {
    private val database = File(emptyFolder(), "saved.db").path

    // A copy scanned on 1 June 2025, after the copies bought in January.
    private val saved = SavedCards(database, SPACE, Clock.fixed(Instant.parse("2025-06-01T12:00:00Z"), ZoneOffset.ofHours(-5)))
    private val two = Holding(TestSet.distinct[1].printing, "normal", null)

    init {
        saved.record(NewScan(Decision.ACCEPTED, two, 0.97, PLATFORM_METHOD))
    }

    @Test
    fun `a price writes the money on the lot's line and the other way on the person's account`() {
        val lot = saved.saved().lots.single()
        saved.count(lot, 2, Money("12.50", "USD"), "2025-01-10")
        val bought = syncRows(database, "ledger_transactions").rows.mapNotNull { record(it.record) }.single { it.text("date") == "2025-01-10" }
        val lines = bought.objects("entries").map { line -> line.mapValues { (it.value as JsonPrimitive).content } }
        assertEquals(
            listOf(
                mapOf("holding_id" to lot.id, "qty" to "2", "amount" to "12.5", "currency" to "USD"),
                mapOf("account_id" to "cash", "amount" to "-12.5", "currency" to "USD"),
            ),
            lines,
        )
        assertEquals(3u, saved.saved().lots.single().quantity)

        // The oldest copies go first: the two bought, then the one scanned.
        saved.count(saved.saved().lots.single(), -1, Money("20", "USD"), "2026-03-01")
        val gains = saved.gains()
        val sold = gains.lots.single()
        assertEquals(listOf(1u, Money("6.25", "USD"), Money("20", "USD"), Money("13.75", "USD"), true), listOf(sold.quantity, sold.cost, sold.proceeds, sold.gain, sold.longTerm))
        assertEquals(listOf("2026 USD true 13.75"), gains.totals.map { "${it.year} ${it.currency} ${it.longTerm} ${it.gain}" })
        assertEquals(two, sold.holding)
    }

    @Test
    fun `money the ledger cannot keep exactly is refused with the core's reason, and nothing is written`() {
        val lot = saved.saved().lots.single()
        val refusal = assertFailsWith<SavedCardsError> { saved.count(lot, 1, Money("0.0000001", "USD")) }
        assertEquals("ledger.amount_invalid", refusal.problem.code)
        assertEquals(1u, saved.saved().lots.single().quantity)
    }

    @Test
    fun `a sale that takes every copy lists no lot, its gain still names the card, and a cost not known leaves the gain not known`() {
        val lot = saved.saved().lots.single()
        saved.count(lot, -1, Money("3", "EUR"), "2025-06-02")
        assertEquals(emptyList(), saved.saved().lots)
        val sold = saved.gains().lots.single()
        assertEquals(two, sold.holding)
        assertEquals(Money("3", "EUR"), sold.proceeds)
        assertEquals(null to null, sold.cost to sold.gain)
    }
}

/** The core's search language, over the index's printings, which the phone builds its search of once. */
class CatalogTest {
    private val index = TestSet.index()

    @Test
    fun `a search is answered by the core from the index's printings, by name`() {
        val catalog = index.catalog
        assertEquals(listOf(TestSet.alpha.id, TestSet.unlimited.id), catalog.search("four").map { it.first }.sorted())
        assertEquals(listOf(TestSet.distinct[0].id), catalog.search("set:TST cn:TST001").map { it.first })
        assertEquals(5, catalog.search(" ").size)
        assertEquals(emptyList(), catalog.search("nonsense:field"))
        index.close()
    }
}
