package com.riffletcg.riffle

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ExitToApp
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.riffletcg.riffle.scan.Catalog
import com.riffletcg.riffle.scan.Import
import com.riffletcg.riffle.scan.ImportRow
import com.riffletcg.riffle.scan.ImportStatus
import com.riffletcg.riffle.scan.ScanSession
import com.riffletcg.riffle.scan.asksCurrency
import com.riffletcg.riffle.scan.count
import uniffi.riffle_core_api.Problem
import uniffi.riffle_core_api.Severity

/**
 * Collection files from Riffle or another app: one to choose, what it holds before anything is
 * kept, and every file imported, with its rows, each of which can be run again or undone.
 */
@Composable
fun ImportsScreen(model: RiffleModel, session: ScanSession, onBack: () -> Unit) {
    val state by session.state.collectAsStateWithLifecycle()
    val chosen by model.chosen.collectAsStateWithLifecycle()
    val done by model.importResult.collectAsStateWithLifecycle()
    // A collection file is text, which some apps that hold files call a spreadsheet or name no type for.
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { picked -> picked?.let(model::chooseCollection) }
    Page(stringResource(R.string.imports), onBack) {
        Section(stringResource(R.string.imports_choose_title)) {
            if (state.index == null) {
                Text(stringResource(R.string.imports_need_index))
            } else {
                Text(stringResource(R.string.imports_choose_detail))
                Button(onClick = { pick.launch(arrayOf("text/*", "application/vnd.ms-excel", "application/octet-stream")) }) { Text(stringResource(R.string.imports_choose)) }
            }
            done?.let {
                Text(
                    stringResource(R.string.imports_done, it.matched.toInt(), it.copies.toInt()),
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
        chosen?.let { file -> ChosenSection(file, model) }
        for (kept in state.imports) {
            ImportSection(kept, state.index?.catalog, model::act)
        }
    }
}

/**
 * What importing a chosen file would do, as the core read and matched it, before anything is
 * kept: its layout, how its rows would fare, the copies it would add, the currency of its prices
 * where the file names none, and what the core said of it.
 */
@Composable
private fun ChosenSection(file: ChosenFile, model: RiffleModel) {
    val preview = file.preview
    var currency by rememberSaveable(file.name, file.text.length) { mutableStateOf(file.currency.orEmpty()) }
    Section(file.name ?: stringResource(R.string.imports_no_name)) {
        preview.layout?.let { layout ->
            Text(stringResource(R.string.imports_read_as, layoutLabel(layout)))
            StatusCounts(preview::count)
            val skipped = preview.skippedEmpty.toInt()
            if (skipped > 0) {
                Text(pluralStringResource(R.plurals.imports_skipped_empty, skipped, skipped))
            }
            Text(pluralStringResource(R.plurals.imports_adds, preview.copies.toInt(), preview.copies.toInt()))
        }
        if (file.currency != null || preview.asksCurrency) {
            CurrencyField(currency, stringResource(R.string.imports_currency)) {
                currency = it
                model.nameCurrency(it)
            }
            Text(stringResource(R.string.imports_currency_detail), style = MaterialTheme.typography.bodySmall)
        }
        CoreProblems(preview.warnings + preview.problems)
        Text(stringResource(R.string.imports_nothing_kept))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (preview.layout != null && preview.problems.isEmpty()) {
                Button(onClick = { model.settleChosen(keep = true) }) { Text(stringResource(R.string.imports_import)) }
            }
            TextButton(onClick = { model.settleChosen(keep = false) }) { Text(stringResource(R.string.cancel)) }
        }
    }
}

/** One imported file: what it was, how its rows fared, and what can be done with it. */
@Composable
private fun ImportSection(kept: Import, catalog: Catalog?, act: Act) {
    var undoing by rememberSaveable(kept.id) { mutableStateOf(false) }
    var showingRows by rememberSaveable(kept.id) { mutableStateOf(false) }
    Section(kept.fileName ?: stringResource(R.string.imports_no_name)) {
        Text(stringResource(R.string.imports_imported_at, layoutLabel(kept.layout), shownTime(kept.importedAt)))
        kept.rerunAt?.let { Text(stringResource(R.string.imports_rerun_at, shownTime(it))) }
        kept.undoneAt?.let { Text(stringResource(R.string.imports_undone_at, shownTime(it)), fontWeight = FontWeight.Bold) }
        StatusCounts(kept::count)
        CoreProblems(kept.problems)
        if (kept.undoneAt == null) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { act { rerun(kept) } }, enabled = kept.canRerun && catalog?.game == kept.game) {
                    Text(stringResource(R.string.imports_rerun))
                }
                OutlinedButton(onClick = { undoing = true }) { Text(stringResource(R.string.imports_undo)) }
            }
            Text(stringResource(R.string.imports_rerun_detail), style = MaterialTheme.typography.bodySmall)
        }
        val rows = kept.rows.size
        val shown = stringResource(if (showingRows) R.string.shown else R.string.hidden)
        TextButton(onClick = { showingRows = !showingRows }, modifier = Modifier.semantics { stateDescription = shown }) {
            Icon(if (showingRows) Icons.Filled.KeyboardArrowUp else Icons.Filled.KeyboardArrowDown, contentDescription = null)
            Text(pluralStringResource(R.plurals.imports_rows, rows, rows))
        }
        if (showingRows) {
            for (row in kept.rows) {
                ImportRowView(row, catalog, act)
            }
        }
    }
    if (undoing) {
        AlertDialog(
            onDismissRequest = { undoing = false },
            title = { Text(stringResource(R.string.imports_undo_title)) },
            text = { Text(stringResource(R.string.imports_undo_detail)) },
            confirmButton = {
                TextButton(onClick = {
                    undoing = false
                    act { undo(kept) }
                }) { Text(stringResource(R.string.imports_undo)) }
            },
            dismissButton = { TextButton(onClick = { undoing = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/**
 * One row of an imported file: its line, what it named, how many copies, and how it fared, with
 * the choice of a card where its name fits several, or of a printing where its set and number fit
 * several.
 */
@Composable
private fun ImportRowView(row: ImportRow, catalog: Catalog?, act: Act) {
    var open by rememberSaveable(row.id) { mutableStateOf(false) }
    Column(Modifier.padding(vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(stringResource(R.string.imports_line, row.line), style = MaterialTheme.typography.labelLarge)
        row.holding?.let { holding ->
            Text(listed(listOf(holding.printing.name, identifiers(holding.printing))))
            Text(pluralStringResource(R.plurals.copies, row.quantity, row.quantity))
        }
        StatusLine(row.status, null)
        val asksCard = row.status == ImportStatus.AMBIGUOUS
        if (asksCard) {
            Text(stringResource(R.string.imports_fits, listed(row.alternatives.map { it.name })))
        } else if (row.choices.isNotEmpty()) {
            Text(stringResource(R.string.imports_fits_printings))
        }
        CoreProblems(row.problems)
        val choices = catalog?.choices(row).orEmpty()
        if (catalog != null && choices.isNotEmpty()) {
            Box {
                OutlinedButton(onClick = { open = true }) {
                    Text(stringResource(if (asksCard) R.string.imports_choose_card else R.string.imports_choose_printing))
                }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                    for (choice in choices) {
                        // A choice of a printing is labelled as printed; a choice of a card, by its name.
                        val printing = choice.productId?.let(catalog.printings::get)
                        DropdownMenuItem(text = { Text(printing?.let { listed(listOf(it.name, identifiers(it))) } ?: choice.name) }, onClick = {
                            open = false
                            act { settle(row, choice) }
                        })
                    }
                }
            }
            Text(
                stringResource(if (asksCard) R.string.imports_choose_card_detail else R.string.imports_choose_printing_detail),
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

/** How many rows have each status, each said in words with its own symbol, never by colour alone. */
@Composable
private fun StatusCounts(count: (ImportStatus) -> Int) {
    for (status in ImportStatus.entries) {
        val rows = count(status)
        if (rows > 0) {
            StatusLine(status, rows)
        }
    }
}

@Composable
private fun StatusLine(status: ImportStatus, rows: Int?) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val symbol = when (status) {
            ImportStatus.MATCHED -> Icons.Filled.CheckCircle
            ImportStatus.AMBIGUOUS -> Icons.Filled.Info
            ImportStatus.UNMATCHED -> Icons.Filled.Clear
            ImportStatus.UNREADABLE -> Icons.Filled.Warning
            ImportStatus.OTHER_GAME -> Icons.AutoMirrored.Filled.ExitToApp
        }
        Icon(symbol, contentDescription = null)
        Text(rows?.let { stringResource(R.string.choice, statusLabel(status), it.toString()) } ?: statusLabel(status))
    }
}

/** What the core said, each in its own words. */
@Composable
fun CoreProblems(problems: List<Problem>) {
    for (problem in problems) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(if (problem.severity == Severity.ERROR) Icons.Filled.Warning else Icons.Filled.Info, contentDescription = null)
            Text(coreMessage(problem), style = MaterialTheme.typography.bodyMedium)
        }
    }
}
