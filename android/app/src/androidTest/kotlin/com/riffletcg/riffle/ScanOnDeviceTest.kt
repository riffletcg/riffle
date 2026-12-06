package com.riffletcg.riffle

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.riffletcg.riffle.scan.Printing
import com.riffletcg.riffle.scan.RecognitionIndex
import com.riffletcg.riffle.scan.SavedCards
import com.riffletcg.riffle.scan.ScanSession
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.riffle_core.buildIndex
import uniffi.riffle_core.fingerprintPicture
import uniffi.riffle_core_api.IndexEntry
import uniffi.riffle_core_api.IndexSpec

/** The scan flow on a phone or an emulator, against the core built for Android. */
@RunWith(AndroidJUnit4::class)
class ScanOnDeviceTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private val method = "exact-bytes-1"

    private fun fingerprint(picture: String) = checkNotNull(fingerprintPicture(method, picture.toByteArray()).fingerprint)

    @Test
    fun aPictureTheIndexHoldsIsSavedInTheCoresDatabaseOnThePhone() {
        val spec = IndexSpec("fab", "test", method, "hamming", 32u, 0.9, 0.05, 0.6, 0.2, 0.15, 0.05, true)
        val entries = listOf("TST001", "TST002").map { IndexEntry("$it:none", it, "normal", "TST", it.drop(3), "en", fingerprint(it)) }
        val built = buildIndex(spec, entries)
        val printings = mapOf(
            "TST001:none" to Printing("Stand-in One", "TST", "TST001", cardId = "TST001", edition = "none"),
            "TST002:none" to Printing("Stand-in Two", "TST", "TST002", cardId = "TST002", edition = "none"),
        )
        val database = File(context.cacheDir, "scan-on-device-${System.nanoTime()}.db").path
        val session = ScanSession(SavedCards(database, "0c7d2a44-93b8-4c0e-8f3e-6a1d9b6e2f02"), RecognitionIndex(built.bytes, printings))

        session.scan("TST001".toByteArray(), listOf("TST001"))

        assertEquals(listOf("TST001:none" to 1L), session.state.value.lots.map { it.holding.productId to it.quantity })
        val reopened = ScanSession(SavedCards(database, "0c7d2a44-93b8-4c0e-8f3e-6a1d9b6e2f02"))
        assertEquals(session.state.value.lots, reopened.state.value.lots)
    }
}
