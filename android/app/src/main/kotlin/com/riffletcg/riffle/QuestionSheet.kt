package com.riffletcg.riffle

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ListItem
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.foundation.clickable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.riffletcg.riffle.scan.Printing
import com.riffletcg.riffle.scan.ScanSession

/** The question the scanner asks when it cannot tell which printing a card is. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QuestionSheet(session: ScanSession, question: ScanSession.Moment.Question) {
    val state by session.state.collectAsState()
    ModalBottomSheet(onDismissRequest = session::skip) {
        Column(Modifier.padding(16.dp)) {
            Text("Which printing is this?")
            Text(question.doubt.reason)
            for (candidate in question.alternatives) {
                ListItem(
                    headlineContent = { Text(candidate.printing.name) },
                    supportingContent = { Text(describe(candidate.printing)) },
                    modifier = Modifier.clickable { session.answer(candidate.productId) },
                )
            }
            Text("It will be saved as ${state.finish}. Nothing is saved until you choose.")
            TextButton(onClick = session::skip) { Text("Leave it out") }
        }
    }
}

/** What the scanner says about a card its index does not hold, with a way to choose it by hand. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RefusedSheet(session: ScanSession) {
    val state by session.state.collectAsState()
    ModalBottomSheet(onDismissRequest = session::skip) {
        Column(Modifier.padding(16.dp)) {
            Text("Not in the index. Nothing was saved.")
            Text("If you know the card, choose it here.")
            val printings = state.index?.printings.orEmpty()
            for (product in printings.keys.sortedBy { printings.getValue(it).name }) {
                ListItem(
                    headlineContent = { Text(printings.getValue(product).name) },
                    supportingContent = { Text(describe(printings.getValue(product))) },
                    modifier = Modifier.clickable { session.answer(product) },
                )
            }
            TextButton(onClick = session::skip) { Text("Leave it out") }
        }
    }
}

/** A printing's set, number, edition, and language, as a person tells printings apart. */
fun describe(printing: Printing) = listOfNotNull(
    printing.setCode,
    printing.collectorNumber,
    printing.edition?.takeIf { it != "none" },
    printing.artVariation,
    printing.language.uppercase(),
).joinToString(" · ")
