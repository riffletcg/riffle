package com.riffletcg.riffle.scan

import java.io.File
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue
import uniffi.riffle_core.syncStatus
import uniffi.riffle_core_api.Condition
import uniffi.riffle_core_api.Decision
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.NewScan
import uniffi.riffle_core_api.ScanMode
import uniffi.riffle_core_api.ScanSettings
import uniffi.riffle_core_api.SessionSettings
import uniffi.riffle_core_api.Value

/** The saved cards hand the core the database's path and the time of each change. The ledger, its moves, and its repairs are the core's, and are tested once, in Rust. */
class SavedCardsTest {
    private val database = File(emptyFolder(), "saved.db").path
    private val saved = SavedCards(database, SPACE)
    private val one = Holding(TestSet.distinct[0].printing, "normal", Condition.NEAR_MINT)
    private val foil = Holding(TestSet.distinct[0].printing, "rainbow-foil", Condition.NEAR_MINT)

    @Test
    fun `what the core saves is still there after the database is opened again, and queued for the service`() {
        val scan = saved.record(NewScan(Decision.ACCEPTED, one, 0.97, PLATFORM_METHOD))
        saved.place(scan, foil)
        saved.record(NewScan(Decision.REFUSED, null, 0.2, PLATFORM_METHOD))
        val reopened = SavedCards(database, SPACE).saved()
        assertEquals(saved.saved().lots, reopened.lots)
        assertEquals(saved.saved().scans, reopened.scans)
        assertEquals(listOf(foil), reopened.lots.map { it.holding })
        assertEquals(scan, reopened.scans.first().id)
        assertTrue(syncStatus(database).queued > 0u)
    }

    @Test
    fun `what the core refuses is an error that carries the core's problem`() {
        val accepted = assertFailsWith<SavedCardsError> { saved.record(NewScan(Decision.ACCEPTED, null, null, PLATFORM_METHOD)) }
        assertEquals("scan.accepted_without_printing", accepted.problem.code)
        val stranger = "0192f3a0-7c1e-7a10-8000-0000000000ff"
        val unknown = assertFailsWith<SavedCardsError> { saved.place(stranger, one) }
        assertEquals("scan.unknown_scan", unknown.problem.code)
        assertEquals(Value.Text(stranger), unknown.problem.params["scan_id"])
        assertTrue(saved.saved().scans.isEmpty())
    }

    @Test
    fun `each change is kept at the clock's moment, to the millisecond, with the clock's offset`() {
        val clock = Clock.fixed(Instant.ofEpochMilli(1_796_169_731_123), ZoneOffset.ofHours(-5))
        val timed = SavedCards(File(emptyFolder(), "saved.db").path, SPACE, clock)
        timed.record(NewScan(Decision.ACCEPTED, one, null, PLATFORM_METHOD))
        assertEquals(listOf("2026-12-01T19:02:11.123-05:00"), timed.saved().scans.map { it.scannedAt })
        assertEquals(listOf("2026-12-01T19:02:11.123-05:00"), timed.saved().lots.map { it.firstSaved })
    }

    @Test
    fun `the settings are kept in the database, and the usual ones are given until some are kept`() {
        val usual = saved.settings()
        assertTrue(usual.problems.isEmpty())
        assertEquals(SessionSettings(askOnDoubt, "normal", null, false), usual.settings)
        val chosen = SessionSettings(ScanSettings(ScanMode.FIRST_MATCH, "TST", null, 3u), "cold-foil", Condition.DAMAGED, true)
        saved.keep(chosen)
        assertEquals(chosen, SavedCards(database, SPACE).settings().settings)
    }
}
