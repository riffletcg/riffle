package com.riffletcg.riffle

import android.app.Application
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import android.util.Log
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.riffletcg.riffle.scan.ScanSession
import com.riffletcg.riffle.scan.SessionProblem
import com.riffletcg.riffle.scan.asksCurrency
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.riffle_core_api.Gains
import uniffi.riffle_core_api.Imported

/** Asks for a change to the session, which runs after any change asked before it. */
typealias Act = (ScanSession.() -> Unit) -> Unit

/**
 * A collection file the person chose, by its name and text, with what importing it would do, as
 * the core read and matched it. The currency is that of its purchase prices where the file names
 * none, as the person names it; null when the file does not ask, or the person leaves it empty.
 */
data class ChosenFile(val name: String?, val text: String, val currency: String?, val preview: Imported)

/** How far opening the saved cards has got. */
sealed interface Opening {
    data object Pending : Opening

    data class Open(val session: ScanSession) : Opening

    /** The saved cards could not be opened; nothing was changed. */
    data object Failed : Opening
}

/**
 * What outlives the screens: the scan session, the text reader, and the files. A rotation, a
 * change of theme, of text size, or of language rebuilds the screens and keeps all of this, an
 * open question included.
 *
 * Every change to the session runs off the main thread, one at a time and in the order asked.
 */
class RiffleModel(application: Application) : AndroidViewModel(application) {
    val library = Library(application)
    val reader = CardReader(application)
    private val work = Dispatchers.IO.limitedParallelism(1)
    private val opening = MutableStateFlow<Opening>(Opening.Pending)
    val opened: StateFlow<Opening> = opening.asStateFlow()
    private val imported = MutableStateFlow(false)

    /** Whether an index loaded from the phone's files is in use, which the person may remove. */
    val hasImportedIndex: StateFlow<Boolean> = imported.asStateFlow()
    private val left = MutableStateFlow(0)

    /** How many of the photos the person chose are still to be read. */
    val photosLeft: StateFlow<Int> = left.asStateFlow()
    private val chosenFile = MutableStateFlow<ChosenFile?>(null)

    /** A collection file chosen and read, waiting for the person to import it or not. */
    val chosen: StateFlow<ChosenFile?> = chosenFile.asStateFlow()
    private val lastImported = MutableStateFlow<Imported?>(null)

    /** What the last import did, for the screen to say. */
    val importResult: StateFlow<Imported?> = lastImported.asStateFlow()
    private var photos: Job? = null

    private val session: ScanSession?
        get() = (opened.value as? Opening.Open)?.session

    init {
        viewModelScope.launch(work) { opening.value = open() }
    }

    private fun open(): Opening = try {
        val session = ScanSession(library.savedCards())
        try {
            session.use(library.index())
        } catch (error: Exception) {
            Log.e(TAG, "The recognition index could not be loaded", error)
            session.report(SessionProblem.IndexNotLoaded)
        }
        imported.value = library.hasImportedIndex
        Opening.Open(session)
    } catch (error: Exception) {
        Log.e(TAG, "The saved cards could not be opened", error)
        Opening.Failed
    }

    /** Change the session, after any change asked before it. */
    fun act(change: ScanSession.() -> Unit) {
        viewModelScope.launch { perform(change) }
    }

    private suspend fun perform(change: ScanSession.() -> Unit) {
        val session = session ?: return
        withContext(work) { session.change() }
    }

    /** Scan a picture taken with the camera. */
    fun scan(take: suspend () -> Picture) {
        viewModelScope.launch { scanOne(take) }
    }

    /**
     * Scan the photos the person chose, one at a time. Before each, wait while a question or a
     * refused card is open, so the person deals with every card and none is passed over.
     */
    fun scanPhotos(picked: List<Uri>) {
        photos?.cancel()
        photos = viewModelScope.launch {
            val session = session ?: return@launch
            left.value = picked.size
            try {
                for (uri in picked) {
                    session.state.first { it.moment !is ScanSession.Moment.Question && it.moment !is ScanSession.Moment.Refused }
                    scanOne { reader.picked(uri) }
                    left.value -= 1
                }
            } finally {
                left.value = 0
            }
        }
    }

    /** Stop reading the photos chosen; those read already stay scanned. */
    fun stopPhotos() {
        photos?.cancel()
    }

    /** Take a picture and scan it, in turn with every other change. */
    private suspend fun scanOne(take: suspend () -> Picture) {
        try {
            val picture = take()
            perform {
                // An index made by exact-bytes-1, as the platform's are until they are built from
                // photographs, recognises only a file.
                if (state.value.index?.modelVersion == FILE_METHOD) {
                    scan(picture.file, picture.text)
                } else {
                    scan(picture.frame, picture.text)
                }
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            Log.e(TAG, "A picture could not be read", error)
            perform { report(SessionProblem.PictureUnreadable(error.message)) }
        }
    }

    /** Use the index whose two files the person picked, and keep it for the next launches. */
    fun importIndex(picked: List<Uri>) = act {
        try {
            use(library.importIndex(picked))
        } catch (error: Exception) {
            Log.e(TAG, "An index could not be loaded from the files picked", error)
            report(SessionProblem.IndexFilesUnusable)
        }
        imported.value = library.hasImportedIndex
    }

    /** Stop using the loaded index, as when it cannot be read, and fall back to any built into the app. */
    fun removeImportedIndex() = act {
        library.removeImportedIndex()
        imported.value = false
        use(
            try {
                library.index()
            } catch (error: Exception) {
                Log.e(TAG, "The built-in recognition index could not be loaded", error)
                null
            },
        )
    }

    /**
     * Read a collection file the person chose, and match it against the loaded index's printings,
     * with nothing kept. A file whose prices name no currency, as Moxfield's and Archidekt's do,
     * is read in the currency of the phone's region until the person names another.
     */
    fun chooseCollection(picked: Uri) = act {
        try {
            val (name, text) = library.readText(picked)
            chosenFile.value = preview(text, null)?.let { first ->
                if (first.asksCurrency) {
                    val home = regionCurrency(Locale.getDefault())
                    preview(text, home)?.let { ChosenFile(name, text, home, it) }
                } else {
                    ChosenFile(name, text, null, first)
                }
            }
            lastImported.value = null
        } catch (error: Exception) {
            Log.e(TAG, "A collection file could not be read from the phone's files", error)
            report(SessionProblem.NotImported(null))
        }
    }

    /** Read the file chosen again with its prices in the currency the person names, or with no cost when they name none. */
    fun nameCurrency(currency: String) = act {
        chosenFile.value?.let { chosen ->
            val named = currency.trim().uppercase(Locale.ROOT).ifEmpty { null }
            chosenFile.value = preview(chosen.text, named)?.let { chosen.copy(currency = named, preview = it) }
        }
    }

    /** Import the file chosen, or let it go with nothing kept. */
    fun settleChosen(keep: Boolean) = act {
        val chosen = chosenFile.value
        chosenFile.value = null
        if (keep && chosen != null) {
            lastImported.value = importFile(chosen.text, chosen.name, chosen.currency)
        }
    }

    /** The gains and losses of every copy sold, worked out off the main thread. */
    suspend fun gains(): Gains? = withContext(work) { session?.gains() }

    /**
     * The files to share, written where another app may read them: `collection.csv`, and with it
     * `scan-trace.csv` when asked. Gives what the share sheet is started with.
     */
    suspend fun export(withTrace: Boolean): Intent? = withContext(work) {
        val session = session ?: return@withContext null
        val files = listOfNotNull(
            library.export(COLLECTION, session.collectionFile),
            if (withTrace) library.export(TRACE, session.scanTraceFile) else null,
        )
        Intent(if (files.size == 1) Intent.ACTION_SEND else Intent.ACTION_SEND_MULTIPLE).apply {
            type = CSV
            if (files.size == 1) {
                putExtra(Intent.EXTRA_STREAM, files.single())
            } else {
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(files))
            }
            // The receiving app may read these files, and only these.
            clipData = ClipData.newRawUri(null, files.first()).apply { files.drop(1).forEach { addItem(ClipData.Item(it)) } }
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
    }

    override fun onCleared() {
        reader.close()
        // The index is let go after any change still running, which may be reading it.
        session?.let { session -> CoroutineScope(work).launch { session.use(null) } }
    }

    private companion object {
        const val TAG = "Riffle"
        const val COLLECTION = "collection.csv"
        const val TRACE = "scan-trace.csv"
        const val CSV = "text/csv"
        const val FILE_METHOD = "exact-bytes-1"
    }
}
