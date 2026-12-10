package com.riffletcg.riffle

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import uniffi.riffle_core_api.GainTotal
import uniffi.riffle_core_api.Gains
import uniffi.riffle_core_api.LotGain
import uniffi.riffle_core_api.Money

/**
 * The gains and losses of the copies sold, as the core works them out from the ledger: how they
 * are worked out, the totals of each year and currency, held a year or less and held longer, then
 * each sale, and below them that this is a record and not tax advice.
 */
@Composable
fun GainsScreen(model: RiffleModel, onBack: () -> Unit) {
    var gains by remember { mutableStateOf<Gains?>(null) }
    LaunchedEffect(Unit) { gains = model.gains() }
    Page(stringResource(R.string.gains), onBack) {
        gains?.let { read ->
            Text(stringResource(R.string.gains_explain))
            if (read.lots.isEmpty()) {
                Text(stringResource(R.string.gains_none))
            }
            if (read.totals.isNotEmpty()) {
                Section(stringResource(R.string.gains_totals)) {
                    for (total in read.totals) {
                        TotalRow(total)
                    }
                }
            }
            if (read.lots.isNotEmpty()) {
                Section(stringResource(R.string.gains_each_sale)) {
                    for (sale in read.lots) {
                        SaleRow(sale)
                    }
                }
            }
            if (read.problems.isNotEmpty()) {
                Section(stringResource(R.string.gains_problems)) {
                    CoreProblems(read.problems)
                }
            }
            Text(stringResource(R.string.gains_not_advice))
        }
    }
}

/** One year's copies in one currency, held a year or less or held longer, read as one item. */
@Composable
private fun TotalRow(total: GainTotal) {
    Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(stringResource(R.string.gains_year, total.year, total.currency), style = MaterialTheme.typography.titleSmall)
        Text(heldFor(total.longTerm))
        Figures(total.quantity.toInt(), money(total.proceeds, total.currency), money(total.cost, total.currency), money(total.gain, total.currency))
    }
}

/** The copies of one acquisition one sale took, read as one item. */
@Composable
private fun SaleRow(sale: LotGain) {
    Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(sale.holding?.let { listed(listOf(it.printing.name, identifiers(it.printing))) } ?: stringResource(R.string.gains_lot_gone), style = MaterialTheme.typography.titleSmall)
        Text(stringResource(R.string.gains_sold_on, shownDay(sale.disposedOn)))
        Text(sale.acquiredOn?.let { stringResource(R.string.gains_acquired_on, shownDay(it)) } ?: stringResource(R.string.gains_acquired_unknown))
        Text(heldFor(sale.longTerm))
        Figures(sale.quantity.toInt(), shown(sale.proceeds), shown(sale.cost), shown(sale.gain))
    }
}

/** How many copies, what they were sold for, what they cost, and the gain or loss, each said in full. */
@Composable
private fun Figures(copies: Int, proceeds: String, cost: String, gain: String) {
    Text(pluralStringResource(R.plurals.copies, copies, copies))
    Text(stringResource(R.string.choice, stringResource(R.string.gains_proceeds), proceeds))
    Text(stringResource(R.string.choice, stringResource(R.string.gains_cost), cost))
    Text(stringResource(R.string.choice, stringResource(R.string.gains_gain), gain), fontWeight = FontWeight.Bold)
}

@Composable
private fun shown(value: Money?): String = value?.let { money(it.amount, it.currency) } ?: stringResource(R.string.not_known)
