package com.riffletcg.riffle

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.provider.MediaStore
import androidx.annotation.StringRes
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.accessibility.enableAccessibilityChecks
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.core.content.FileProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.espresso.intent.Intents
import androidx.test.espresso.intent.Intents.intended
import androidx.test.espresso.intent.Intents.intending
import androidx.test.espresso.intent.matcher.IntentMatchers.hasAction
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayOutputStream
import java.io.File
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The app as a tester uses it, with the Accessibility Test Framework checking every screen it
 * touches: the first-run screen, a photo chosen and asked about, the question kept when the
 * screen is made again, as a rotation makes it, and at a font scale of 200 %, the answer saved,
 * the export handed to the share sheet, and the screens for copies bought or sold, imports, and
 * gains and losses.
 *
 * The photo is drawn here and handed back from a stubbed photo picker. The index is made by the
 * core from its pixels by `card-dct256-1`, the method the app reads photos by, with one card in two
 * editions that share the picture, so the scanner asks.
 */
// Compose's accessibility checks need Android 14.
@SdkSuppress(minSdkVersion = 34)
@RunWith(AndroidJUnit4::class)
class AppFlowTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext

    @Before
    fun startClean() {
        listOf(context.noBackupFilesDir, File(context.filesDir, "saved")).forEach { it.listFiles()?.forEach(File::deleteRecursively) }
        File(context.filesDir, "index").deleteRecursively()
        val drawn = card("TST004")
        val fingerprint = cardFingerprint(drawn.frame())
        val (index, printings) = indexFiles(CARD_METHOD, listOf(standIn("TST004", "Stand-in Four", "alpha"), standIn("TST004", "Stand-in Four", "unlimited")).map { it to fingerprint })
        val picture = ByteArrayOutputStream().also { drawn.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        File(context.filesDir, "index").apply { mkdirs() }.let {
            File(it, "recognition.index").writeBytes(index)
            File(it, "printings.json").writeText(printings)
        }
        val photo = File(context.cacheDir, "exports").apply { mkdirs() }.let { File(it, "card.png").apply { writeBytes(picture) } }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.exports", photo)
        Intents.init()
        val picked = Intent().setData(uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        intending(hasAction(MediaStore.ACTION_PICK_IMAGES)).respondWith(Instrumentation.ActivityResult(Activity.RESULT_OK, picked))
        intending(hasAction(Intent.ACTION_CHOOSER)).respondWith(Instrumentation.ActivityResult(Activity.RESULT_OK, null))
    }

    @After
    fun restore() {
        Intents.release()
        instrumentation.uiAutomation.executeShellCommand("settings put system font_scale 1.0").close()
    }

    @Test
    fun aChosenPhotoIsAskedAboutKeptThroughARotationSavedAndExported() {
        val scenario = ActivityScenario.launch(MainActivity::class.java)
        compose.enableAccessibilityChecks()

        tap(R.string.start)
        tap(R.string.choose_photos)
        waitFor(R.string.question_title)

        scenario.recreate()
        waitFor(R.string.question_title)
        instrumentation.uiAutomation.executeShellCommand("settings put system font_scale 2.0").close()
        waitFor(R.string.question_title)

        compose.onAllNodesWithText("Stand-in Four").onFirst().performScrollTo().performClick()
        tap(R.string.tab_saved, scrolls = false)
        waitFor("Stand-in Four")
        compose.onNodeWithContentDescription(context.getString(R.string.export)).performClick()
        tap(R.string.export_collection_and_trace)
        compose.waitUntil(TIMEOUT) { runCatching { intended(hasAction(Intent.ACTION_CHOOSER)) }.isSuccess }

        tap(R.string.copies_title)
        waitFor(R.string.copies_price_detail)
        tap(R.string.cancel, scrolls = false)
        for ((screen, shown) in listOf(R.string.imports to R.string.imports_choose, R.string.gains to R.string.gains_none)) {
            compose.onNodeWithContentDescription(context.getString(R.string.more)).performClick()
            tap(screen, scrolls = false)
            waitFor(shown)
            compose.onNodeWithContentDescription(context.getString(R.string.back)).performClick()
        }
        scenario.close()
    }

    /** Tap a control by its words, scrolled into view first unless it is on a bar that does not scroll. */
    private fun tap(@StringRes text: Int, scrolls: Boolean = true) {
        waitFor(text)
        val node = compose.onNodeWithText(context.getString(text))
        if (scrolls) {
            node.performScrollTo()
        }
        node.performClick()
    }

    private fun waitFor(@StringRes text: Int) = waitFor(context.getString(text))

    private fun waitFor(text: String) = compose.waitUntil(TIMEOUT) { compose.onAllNodes(hasText(text)).fetchSemanticsNodes().isNotEmpty() }

    /** A card's picture, drawn to fill the photo: its code in black on white, where ML Kit can read it. */
    private fun card(code: String): Bitmap = Bitmap.createBitmap(630, 880, Bitmap.Config.ARGB_8888).also {
        Canvas(it).apply {
            drawColor(Color.WHITE)
            drawText(code, 60f, 800f, Paint().apply { textSize = 64f })
        }
    }

    private companion object {
        const val TIMEOUT = 10_000L
    }
}
