package com.riffletcg.riffle

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.riffletcg.riffle.scan.Catalog
import com.riffletcg.riffle.scan.ScanSession.Moment
import uniffi.riffle_core_api.Printing

/**
 * The question the scanner asks when it cannot tell which printing a card is. Nothing is saved
 * until the person chooses a printing, types one, or leaves the card out.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QuestionSheet(question: Moment.Question, finish: String, act: Act, onType: () -> Unit) {
    val title = stringResource(R.string.question_title)
    val reason = doubtReason(question.doubt)
    ModalBottomSheet(onDismissRequest = { act { skip() } }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            sheetHeading(title, reason)
            items(question.alternatives, key = { it.productId }) { candidate ->
                PrintingRow(candidate.printing) { act { answer(candidate.productId) } }
            }
            item {
                Text(
                    stringResource(R.string.question_finish, finishLabel(finish)),
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }
            actions(onType, act)
        }
    }
}

/**
 * What the scanner says about a card its index does not hold, with a way to find it among the
 * index's printings or to type it. The printings are a list that scrolls, under a search field,
 * so every printing and both ways out stay within reach however large the index is. The core
 * answers each search from the search index the catalog keeps for the index in use.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RefusedSheet(catalog: Catalog?, act: Act, onType: () -> Unit) {
    var search by rememberSaveable { mutableStateOf("") }
    val found = remember(catalog, search) { catalog?.search(search).orEmpty() }
    val title = stringResource(R.string.refused_title)
    val detail = stringResource(R.string.refused_detail)
    ModalBottomSheet(onDismissRequest = { act { skip() } }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            sheetHeading(title, detail)
            actions(onType, act)
            item {
                OutlinedTextField(
                    value = search,
                    onValueChange = { search = it },
                    label = { Text(stringResource(R.string.refused_search)) },
                    leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().padding(16.dp),
                )
            }
            items(found, key = { it.first }) { (product, printing) ->
                PrintingRow(printing) { act { answer(product) } }
            }
        }
    }
}

/** A printing a person can choose: its name, then the identifiers printed on it. No picture is shown. */
@Composable
fun PrintingRow(printing: Printing, choose: () -> Unit) {
    ListItem(
        modifier = Modifier.clickable(onClickLabel = stringResource(R.string.save_as_printing), role = Role.Button, onClick = choose),
        supportingContent = { Text(identifiers(printing)) },
    ) {
        Text(printing.name)
    }
}

private fun LazyListScope.sheetHeading(title: String, detail: String) = item {
    Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(title, style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
        Text(detail)
    }
}

private fun LazyListScope.actions(onType: () -> Unit, act: Act) = item {
    FlowRow(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = onType) { Text(stringResource(R.string.enter_by_hand)) }
        TextButton(onClick = { act { skip() } }) { Text(stringResource(R.string.leave_out)) }
    }
}
