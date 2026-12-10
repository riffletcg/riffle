package com.riffletcg.riffle

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import com.riffletcg.riffle.scan.RecognitionIndex
import com.riffletcg.riffle.scan.SavedCards
import java.io.File
import java.io.FileNotFoundException
import java.util.UUID

/**
 * Where the app keeps its files on the phone, and how it finds its recognition index. Every call
 * reads or writes files, so none is made on the main thread.
 */
class Library(private val context: Context) {
    /**
     * The saved cards' folder: the core's local database, with SQLite's files beside it, and the
     * space it caches. The phone backs up this folder alone (`res/xml/backup_rules.xml`), so a
     * person who moves to a new phone keeps their saved cards.
     */
    private val home = File(context.filesDir, "saved")
    private val importedIndex = File(context.filesDir, "index")
    private val exports = File(context.cacheDir, "exports")

    /** The saved cards with no account: the lots and scans in the core's local database. */
    fun savedCards(): SavedCards {
        moveIntoBackups()
        return SavedCards(File(home, DATABASE).path, spaceId())
    }

    /**
     * Move the saved cards once out of the folder the phone leaves out of backups, where earlier
     * test builds kept them: the database, SQLite's files beside it, and the space.
     */
    private fun moveIntoBackups() {
        home.mkdirs()
        if (!File(home, DATABASE).exists()) {
            context.noBackupFilesDir.listFiles { file -> file.name == SPACE || file.name.startsWith(DATABASE) }
                ?.forEach { it.renameTo(File(home, it.name)) }
        }
    }

    /** The space the database caches. It is made here once, until the app signs in to an account. */
    private fun spaceId(): String {
        val file = File(home, SPACE)
        if (!file.exists()) {
            file.writeText(UUID.randomUUID().toString())
        }
        return file.readText().trim()
    }

    /** Whether an index loaded from the phone's files is in use, in place of any built into the app. */
    val hasImportedIndex: Boolean
        get() = File(importedIndex, INDEX).exists()

    /** The index in use: one loaded from the phone's files if there is one, else one built into the app, else none. */
    fun index(): RecognitionIndex? {
        if (hasImportedIndex) {
            return RecognitionIndex(File(importedIndex, INDEX).readBytes(), File(importedIndex, PRINTINGS).readText())
        }
        if (INDEX !in context.assets.list("recognition").orEmpty()) {
            return null
        }
        val read = { name: String -> context.assets.open("recognition/$name").use { it.readBytes() } }
        return RecognitionIndex(read(INDEX), read(PRINTINGS).decodeToString())
    }

    /**
     * Check an index's two files the person picked, and keep a copy for the next launches. The
     * pair is written beside the one in use and put in its place by renaming folders, so a crash
     * leaves the old pair or the new one, never one file of each.
     */
    fun importIndex(picked: List<Uri>): RecognitionIndex {
        val files = picked.associateBy(::displayName)
        fun read(name: String) = files[name]?.let { uri -> context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }
            ?: throw FileNotFoundException(name)
        val (index, printings) = read(INDEX) to read(PRINTINGS)
        val loaded = RecognitionIndex(index, printings.decodeToString())
        try {
            val incoming = File(context.filesDir, "index-incoming").apply { deleteRecursively(); mkdirs() }
            File(incoming, INDEX).writeBytes(index)
            File(incoming, PRINTINGS).writeBytes(printings)
            replaceImported(incoming)
        } catch (error: Exception) {
            loaded.close()
            throw error
        }
        return loaded
    }

    /** A text file the person chose, such as a collection exported by another app: its name, if the phone gives one, and its text. */
    fun readText(picked: Uri): Pair<String?, String> {
        val bytes = context.contentResolver.openInputStream(picked)?.use { it.readBytes() } ?: throw FileNotFoundException(picked.toString())
        return displayName(picked) to bytes.decodeToString()
    }

    /** Stop using the index loaded from the phone's files, as when it cannot be read. */
    fun removeImportedIndex() = replaceImported(null)

    /** Write a file to hand to another app, and give the address that app may read it at. */
    fun export(name: String, text: String): Uri {
        exports.mkdirs()
        val file = File(exports, name).apply { writeText(text) }
        return FileProvider.getUriForFile(context, "${context.packageName}.exports", file)
    }

    private fun replaceImported(incoming: File?) {
        val outgoing = File(context.filesDir, "index-outgoing").apply { deleteRecursively() }
        if (importedIndex.exists()) {
            importedIndex.renameTo(outgoing)
        }
        incoming?.renameTo(importedIndex)
        outgoing.deleteRecursively()
    }

    private fun displayName(uri: Uri): String? =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }

    private companion object {
        const val INDEX = "recognition.index"
        const val PRINTINGS = "printings.json"
        const val DATABASE = "saved.db"
        const val SPACE = "space"
    }
}
