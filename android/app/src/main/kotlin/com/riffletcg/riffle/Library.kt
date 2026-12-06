package com.riffletcg.riffle

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import com.riffletcg.riffle.scan.RecognitionIndex
import com.riffletcg.riffle.scan.ScanError
import com.riffletcg.riffle.scan.readPrintings
import java.io.File
import java.util.UUID

/** Where the app keeps its files on the phone, and how it finds its recognition index. */
class Library(private val context: Context) {
    private val home = context.noBackupFilesDir
    private val importedIndex = File(context.filesDir, "index")

    /** The core's local database, which holds the lots and scans. */
    val database: String = File(home, "saved.db").path

    /** The space the database caches. It is made here once, until the app signs in to an account. */
    val spaceId: String = File(home, "space").let { file ->
        if (!file.exists()) {
            file.writeText(UUID.randomUUID().toString())
        }
        file.readText().trim()
    }

    /** The index in use: one loaded from the phone's files if there is one, else one built into the app, else none. */
    fun index(): RecognitionIndex? {
        if (File(importedIndex, INDEX).exists()) {
            return RecognitionIndex(File(importedIndex, INDEX).readBytes(), readPrintings(File(importedIndex, PRINTINGS).readText()))
        }
        val bundled = context.assets.list("recognition").orEmpty()
        if (INDEX !in bundled) {
            return null
        }
        val read = { name: String -> context.assets.open("recognition/$name").use { it.readBytes() } }
        return RecognitionIndex(read(INDEX), readPrintings(read(PRINTINGS).decodeToString()))
    }

    /** Check an index's two files the person picked, and keep a copy for the next launches. */
    fun importIndex(picked: List<Uri>): RecognitionIndex {
        val files = picked.associateBy(::displayName)
        fun read(name: String) = files[name]?.let { uri -> context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }
            ?: throw ScanError("Choose both $INDEX and $PRINTINGS.")
        val (index, printings) = read(INDEX) to read(PRINTINGS)
        val loaded = RecognitionIndex(index, readPrintings(printings.decodeToString()))
        importedIndex.mkdirs()
        File(importedIndex, INDEX).writeBytes(index)
        File(importedIndex, PRINTINGS).writeBytes(printings)
        return loaded
    }

    private fun displayName(uri: Uri): String? =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }

    private companion object {
        const val INDEX = "recognition.index"
        const val PRINTINGS = "printings.json"
    }
}
