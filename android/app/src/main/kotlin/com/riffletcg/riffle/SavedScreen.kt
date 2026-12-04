package com.riffletcg.riffle

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.riffletcg.riffle.scan.Condition
import com.riffletcg.riffle.scan.Lot
import com.riffletcg.riffle.scan.ScanError
import com.riffletcg.riffle.scan.ScanSession

/** The finishes a copy can be saved in. */
private val finishes = listOf("normal", "rainbow-foil", "cold-foil", "foil")

/** What is saved: one row per lot, each correctable in two taps, and loading an index. */
@Composable
fun SavedScreen(session: ScanSession, library: Library, modifier: Modifier = Modifier) {
    val state by session.state.collectAsState()
    val pickIndex = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) {
            try {
                session.use(library.importIndex(uris))
            } catch (error: ScanError) {
                session.report("Those files could not be used as a recognition index. ${error.message}")
            }
        }
    }
    Column(modifier.fillMaxSize().padding(16.dp)) {
        Row {
            OutlinedButton(onClick = { pickIndex.launch(arrayOf("*/*")) }) { Text("Load index") }
            Choice("Finish for new copies", state.finish, finishes) { session.setFinish(it) }
            Choice("Condition for new copies", state.condition?.code ?: "unset", Condition.entries.map { it.code }) {
                session.setCondition(Condition.of(it))
            }
        }
        if (state.lots.isEmpty()) {
            Text("Nothing is saved yet. Cards you scan are listed here, where you can correct them.")
        }
        LazyColumn {
            items(state.lots, key = { it.id }) { lot ->
                LotRow(session, lot)
                HorizontalDivider()
            }
        }
    }
}

/** One lot: what it is, how many copies, and the menus that correct it. */
@Composable
private fun LotRow(session: ScanSession, lot: Lot) {
    val state by session.state.collectAsState()
    val printing = state.index?.printings?.get(lot.holding.productId)
    ListItem(
        headlineContent = { Text("${lot.quantity} × ${printing?.name ?: lot.holding.productId}") },
        supportingContent = {
            Column {
                printing?.let { Text(describe(it)) }
                Row {
                    Choice("Finish", lot.holding.finish, finishes) { session.correct(lot, lot.holding.copy(finish = it)) }
                    Choice("Condition", lot.holding.condition?.code ?: "unset", Condition.entries.map { it.code }) {
                        session.correct(lot, lot.holding.copy(condition = Condition.of(it)))
                    }
                    val printings = state.index?.printings.orEmpty()
                    val others = session.alternatives(lot.holding.productId).associateWith { other ->
                        printings[other]?.let(::describe) ?: other
                    }
                    if (others.isNotEmpty()) {
                        Choice("Printing", "another", others) { session.correct(lot, lot.holding.copy(productId = it)) }
                    }
                    TextButton(onClick = { session.removeCopy(lot) }) { Text("Take one out") }
                }
            }
        },
    )
}

/** A value chosen from a menu: one tap opens it, and one more chooses. */
@Composable
private fun Choice(label: String, shown: String, options: List<String>, choose: (String) -> Unit) =
    Choice(label, shown, options.associateWith { it }, choose)

/** A value chosen from a menu of labelled options. */
@Composable
private fun Choice(label: String, shown: String, options: Map<String, String>, choose: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        TextButton(onClick = { open = true }) { Text("$label: $shown") }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for ((value, text) in options) {
                DropdownMenuItem(text = { Text(text) }, onClick = {
                    open = false
                    choose(value)
                })
            }
        }
    }
}
