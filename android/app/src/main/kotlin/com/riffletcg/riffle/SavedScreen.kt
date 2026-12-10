package com.riffletcg.riffle

import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.riffletcg.riffle.scan.ScanSession
import kotlinx.coroutines.launch
import uniffi.riffle_core.printingChoices
import uniffi.riffle_core_api.Lot

/**
 * What is saved on the phone: one row per lot, each correctable in two taps and counted up or down
 * with a price, the export, the imports, the gains and losses, and the index.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SavedScreen(
    model: RiffleModel,
    session: ScanSession,
    onType: (Lot) -> Unit,
    onImports: () -> Unit,
    onGains: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by session.state.collectAsStateWithLifecycle()
    // The lot is kept by its id, which outlives a rotation; the dialog closes if the lot is gone.
    var counting by rememberSaveable { mutableStateOf<String?>(null) }
    val pickIndex = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) {
            model.importIndex(uris)
        }
    }
    Scaffold(
        modifier = modifier,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.tab_saved)) },
                actions = {
                    ExportMenu(model, enabled = state.lots.isNotEmpty() || state.scans.isNotEmpty())
                    MoreMenu(model, onImports, onGains) { pickIndex.launch(arrayOf("*/*")) }
                },
            )
        },
    ) { padding ->
        if (state.lots.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(24.dp), contentAlignment = Alignment.TopCenter) {
                Notice(stringResource(R.string.saved_empty_title), stringResource(R.string.saved_empty_detail), Modifier.widthIn(max = 560.dp)) {
                    OutlinedButton(onClick = onImports) { Text(stringResource(R.string.imports_open)) }
                }
            }
        } else {
            LazyColumn(Modifier.fillMaxSize().padding(padding), contentPadding = PaddingValues(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                items(state.lots, key = { it.id }) { lot ->
                    Column(Modifier.widthIn(max = 640.dp).fillMaxWidth()) {
                        LotRow(lot, session, model::act, onCount = { counting = lot.id }) { onType(lot) }
                        HorizontalDivider()
                    }
                }
            }
        }
    }
    state.lots.firstOrNull { it.id == counting }?.let { lot -> CopiesDialog(lot, model::act) { counting = null } }
}

/** Share `collection.csv`, alone or with `scan-trace.csv`, through the system's share sheet. */
@Composable
private fun ExportMenu(model: RiffleModel, enabled: Boolean) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val title = stringResource(R.string.export_title)
    var open by rememberSaveable { mutableStateOf(false) }
    fun export(withTrace: Boolean) {
        open = false
        scope.launch {
            model.export(withTrace)?.let { context.startActivity(Intent.createChooser(it, title)) }
        }
    }
    Box {
        IconButton(onClick = { open = true }, enabled = enabled) {
            Icon(Icons.Filled.Share, contentDescription = stringResource(R.string.export))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.export_collection)) }, onClick = { export(withTrace = false) })
            DropdownMenuItem(text = { Text(stringResource(R.string.export_collection_and_trace)) }, onClick = { export(withTrace = true) })
        }
    }
}

/** The imports, the gains and losses, and the index: load one from the phone, or stop using the one loaded. */
@Composable
private fun MoreMenu(model: RiffleModel, onImports: () -> Unit, onGains: () -> Unit, load: () -> Unit) {
    val imported by model.hasImportedIndex.collectAsStateWithLifecycle()
    var open by rememberSaveable { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.more))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(text = { Text(stringResource(R.string.imports)) }, onClick = {
                open = false
                onImports()
            })
            DropdownMenuItem(text = { Text(stringResource(R.string.gains)) }, onClick = {
                open = false
                onGains()
            })
            DropdownMenuItem(text = { Text(stringResource(R.string.load_index)) }, onClick = {
                open = false
                load()
            })
            if (imported) {
                DropdownMenuItem(text = { Text(stringResource(R.string.remove_index)) }, onClick = {
                    open = false
                    model.removeImportedIndex()
                })
            }
        }
    }
}

/** One lot: what it is, how many copies, the menus that correct it, and the way to count copies bought or sold. */
@Composable
private fun LotRow(lot: Lot, session: ScanSession, act: Act, onCount: () -> Unit, onType: () -> Unit) {
    val copies = lot.quantity.toInt()
    Column(Modifier.padding(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        // The count wraps under the name when the text is large, so neither is cut off.
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(lot.holding.printing.name, style = MaterialTheme.typography.titleMedium)
            val description = pluralStringResource(R.plurals.copies, copies, copies)
            Text(
                stringResource(R.string.lot_quantity, copies),
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.semantics { contentDescription = description },
            )
        }
        Text(listed(listOf(identifiers(lot.holding.printing), finishLabel(lot.holding.finish), conditionLabel(lot.holding.condition))))
        if (copies > 1) {
            Text(stringResource(R.string.one_copy_at_a_time), style = MaterialTheme.typography.bodySmall)
        }
        Corrections(lot, session, act, onType)
        OutlinedButton(onClick = onCount) { Text(stringResource(R.string.copies_title)) }
    }
}

/**
 * The menus that correct the newest copy in a lot, each in two taps: open a menu, choose the
 * right value. The copy moves to the lot that matches.
 *
 * @param onType opens the form to type the right printing; null where typing is not offered.
 */
@Composable
fun Corrections(lot: Lot, session: ScanSession, act: Act, onType: (() -> Unit)?) {
    val choices = remember(lot.holding.printing.game) { printingChoices(lot.holding.printing.game) }
    var open by rememberSaveable { mutableStateOf(false) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Box {
            OutlinedButton(onClick = { open = true }) { Text(stringResource(R.string.change_printing)) }
            DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                for (printing in session.alternatives(lot.holding.printing)) {
                    DropdownMenuItem(text = { Text(listed(listOf(printing.name, identifiers(printing)))) }, onClick = {
                        open = false
                        act { correct(lot, lot.holding.copy(printing = printing)) }
                    })
                }
                onType?.let { type ->
                    DropdownMenuItem(text = { Text(stringResource(R.string.type_printing)) }, onClick = {
                        open = false
                        type()
                    })
                }
                DropdownMenuItem(text = { Text(stringResource(R.string.remove_copy)) }, onClick = {
                    open = false
                    act { removeCopy(lot) }
                })
            }
        }
        FinishChoice(lot.holding.finish, choices.finishes) { act { correct(lot, lot.holding.copy(finish = it)) } }
        ConditionChoice(lot.holding.condition, choices.conditions) { act { correct(lot, lot.holding.copy(condition = it)) } }
    }
}
