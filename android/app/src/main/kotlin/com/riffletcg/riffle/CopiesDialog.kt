package com.riffletcg.riffle

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import uniffi.riffle_core_api.Lot
import uniffi.riffle_core_api.Money

/** The most copies a person may say were bought at once. */
private const val MOST_BOUGHT = 9_999

/**
 * Copies of one lot bought or sold, on a day, with what was paid or got for them. A price writes
 * the money into the ledger, from which the gains and losses are worked out.
 */
@Composable
fun CopiesDialog(lot: Lot, act: Act, onDismiss: () -> Unit) {
    val locale = LocalConfiguration.current.locales[0]
    var sold by rememberSaveable { mutableStateOf(false) }
    var copies by rememberSaveable { mutableStateOf("1") }
    var price by rememberSaveable { mutableStateOf("") }
    var currency by rememberSaveable { mutableStateOf(regionCurrency(locale)) }
    var day by rememberSaveable { mutableStateOf(LocalDate.now().toString()) }
    var choosingDay by rememberSaveable { mutableStateOf(false) }
    val quantity = copies.trim().toIntOrNull()?.takeIf { it in 1..(if (sold) lot.quantity.toInt() else MOST_BOUGHT) }
    val amount = price.trim().replace(',', '.').toBigDecimalOrNull()
    val priceReadable = price.isBlank() || (amount != null && amount.signum() >= 0)
    val paidLabel = stringResource(if (sold) R.string.copies_got else R.string.copies_paid)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.copies_title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(listed(listOf(lot.holding.printing.name, identifiers(lot.holding.printing))))
                Choice(stringResource(R.string.copies_what), sold, listOf(false, true), { stringResource(if (it) R.string.copies_sold else R.string.copies_bought) }) { sold = it }
                OutlinedTextField(
                    value = copies,
                    onValueChange = { copies = it },
                    label = { Text(stringResource(R.string.copies_count)) },
                    isError = quantity == null,
                    supportingText = if (quantity == null) {
                        { Text(stringResource(R.string.copies_count_range, if (sold) lot.quantity.toInt() else MOST_BOUGHT)) }
                    } else {
                        null
                    },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    singleLine = true,
                )
                OutlinedButton(onClick = { choosingDay = true }) {
                    Text(stringResource(R.string.choice, stringResource(R.string.copies_day), shownDay(day)))
                }
                OutlinedTextField(
                    value = price,
                    onValueChange = { price = it },
                    label = { Text(paidLabel) },
                    placeholder = { Text(stringResource(R.string.not_known)) },
                    isError = !priceReadable,
                    supportingText = if (priceReadable) null else ({ Text(stringResource(R.string.copies_price_unreadable)) }),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                    singleLine = true,
                )
                CurrencyField(currency, stringResource(R.string.copies_currency)) { currency = it }
                Text(stringResource(R.string.copies_price_detail), style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = {
            TextButton(enabled = quantity != null && priceReadable, onClick = {
                val change = (quantity ?: 0).let { if (sold) -it else it }
                // The whole amount, in plain digits, as the core reads money.
                val paid = amount?.let { Money(it.toPlainString(), currency.trim()) }
                val on = day
                onDismiss()
                act { count(lot, change, paid, on) }
            }) { Text(stringResource(R.string.save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    )
    if (choosingDay) {
        DayPicker(day, onDismiss = { choosingDay = false }) {
            day = it
            choosingDay = false
        }
    }
}

/** A day up to today, chosen on a calendar, as the ledger writes one, `YYYY-MM-DD`. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DayPicker(day: String, onDismiss: () -> Unit, choose: (String) -> Unit) {
    val today = LocalDate.now()
    // The picker counts days as midnights in UTC.
    val state = rememberDatePickerState(
        initialSelectedDateMillis = LocalDate.parse(day).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
        selectableDates = object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long) = !utcDay(utcTimeMillis).isAfter(today)
        },
    )
    DatePickerDialog(
        onDismissRequest = onDismiss,
        confirmButton = {
            TextButton(onClick = { state.selectedDateMillis?.let { choose(utcDay(it).toString()) } ?: onDismiss() }) { Text(stringResource(R.string.ok)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } },
    ) {
        DatePicker(state)
    }
}

private fun utcDay(millis: Long): LocalDate = Instant.ofEpochMilli(millis).atZone(ZoneOffset.UTC).toLocalDate()
