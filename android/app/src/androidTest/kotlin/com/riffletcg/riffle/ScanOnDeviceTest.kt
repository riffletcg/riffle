package com.riffletcg.riffle

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.riffletcg.riffle.scan.RecognitionIndex
import com.riffletcg.riffle.scan.SavedCards
import com.riffletcg.riffle.scan.ScanSession
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** The scan flow on a phone or an emulator, against the core built for Android. */
@RunWith(AndroidJUnit4::class)
class ScanOnDeviceTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun aPictureTheIndexHoldsIsSavedInTheCoresDatabaseOnThePhone() {
        val (index, printings) = indexFiles(FILE_METHOD, listOf(standIn("TST001", "Stand-in One"), standIn("TST002", "Stand-in Two")).map { it to fileFingerprint(it.printing.name.toByteArray()) })
        val database = File(context.cacheDir, "scan-on-device-${System.nanoTime()}.db").path
        val session = ScanSession(SavedCards(database, SPACE), RecognitionIndex(index, printings))

        session.scan("Stand-in One".toByteArray(), listOf("TST001"))

        assertEquals(listOf("Stand-in One" to 1u), session.state.value.lots.map { it.holding.printing.name to it.quantity })
        val reopened = ScanSession(SavedCards(database, SPACE))
        assertEquals(session.state.value.lots, reopened.state.value.lots)
    }

    private companion object {
        const val SPACE = "0c7d2a44-93b8-4c0e-8f3e-6a1d9b6e2f02"
    }
}
