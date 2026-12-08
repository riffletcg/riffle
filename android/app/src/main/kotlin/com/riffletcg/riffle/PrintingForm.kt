package com.riffletcg.riffle

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.riffle_core.printingChoices
import uniffi.riffle_core_api.Condition
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Printing

/**
 * A card typed by hand, with every identifier the collection file carries, on a screen of its own.
 * It starts from a holding to correct one copy, or from nothing but the session's finish and
 * condition. Save is in the top bar and saves only a printing with what the game requires.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PrintingForm(
    title: String,
    scannedGame: String,
    languages: List<String>,
    starting: Holding?,
    finish: String,
    condition: Condition?,
    onDismiss: () -> Unit,
    onSave: (Holding) -> Unit,
) {
    val printing = starting?.printing
    val game = printing?.game ?: scannedGame
    val choices = remember(game) { printingChoices(game) }
    val cardId = rememberSaveable { mutableStateOf(printing?.cardId.orEmpty()) }
    val name = rememberSaveable { mutableStateOf(printing?.name.orEmpty()) }
    val setCode = rememberSaveable { mutableStateOf(printing?.setCode.orEmpty()) }
    // A card typed afresh starts with no edition, in a game that prints editions at all.
    var edition by rememberSaveable { mutableStateOf(printing?.edition ?: choices.editions.firstOrNull().orEmpty()) }
    val collectorNumber = rememberSaveable { mutableStateOf(printing?.collectorNumber.orEmpty()) }
    val artVariation = rememberSaveable { mutableStateOf(printing?.artVariation.orEmpty()) }
    var pitch by rememberSaveable { mutableStateOf(printing?.pitch?.toInt()) }
    var language by rememberSaveable { mutableStateOf(printing?.language ?: "en") }
    var chosenFinish by rememberSaveable { mutableStateOf(starting?.finish ?: finish) }
    var chosenCondition by rememberSaveable { mutableStateOf(starting?.condition ?: condition) }

    val required = if (choices.printsCardId) listOf(cardId, name, setCode) else listOf(name, setCode)
    val complete = required.all { it.value.isNotBlank() }
    fun optional(text: String) = text.trim().ifEmpty { null }
    val holding = {
        Holding(
            printing = Printing(
                game = game,
                cardId = optional(cardId.value),
                name = name.value.trim(),
                setCode = setCode.value.trim(),
                edition = optional(edition),
                collectorNumber = optional(collectorNumber.value),
                artVariation = optional(artVariation.value),
                pitch = pitch?.toUInt(),
                language = language,
            ),
            finish = chosenFinish,
            condition = chosenCondition,
        )
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(title) },
                    navigationIcon = {
                        IconButton(onClick = onDismiss) { Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.cancel)) }
                    },
                    actions = {
                        TextButton(onClick = { onSave(holding()) }, enabled = complete) { Text(stringResource(R.string.save)) }
                    },
                )
            },
        ) { padding ->
            Column(
                Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(stringResource(R.string.form_as_printed), style = MaterialTheme.typography.titleSmall, modifier = Modifier.semantics { heading() })
                if (choices.printsCardId) {
                    Field(stringResource(R.string.form_card_id), cardId, capitals = true)
                }
                Field(stringResource(R.string.form_name), name)
                Field(stringResource(R.string.form_set_code), setCode, capitals = true)
                Field(stringResource(R.string.form_collector_number), collectorNumber)
                Field(stringResource(R.string.form_art_variation), artVariation)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (choices.editions.isNotEmpty()) {
                        Choice(stringResource(R.string.edition), edition, keeping(choices.editions, edition), { editionLabel(it) }) { edition = it }
                    }
                    Choice(stringResource(R.string.pitch), pitch, listOf(null, 1, 2, 3), { pitchLabel(it) }) { pitch = it }
                    Choice(stringResource(R.string.language), language, keeping(languages, language), { languageName(it) }) { language = it }
                }
                Text(stringResource(R.string.form_this_copy), style = MaterialTheme.typography.titleSmall, modifier = Modifier.semantics { heading() })
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    FinishChoice(chosenFinish, choices.finishes) { chosenFinish = it }
                    ConditionChoice(chosenCondition, choices.conditions) { chosenCondition = it }
                }
                if (!complete) {
                    Text(stringResource(if (choices.printsCardId) R.string.form_needs_card_id else R.string.form_needs_name))
                }
            }
        }
    }
}

@Composable
private fun pitchLabel(pitch: Int?): String = if (pitch == null) stringResource(R.string.pitch_none) else pitch.toString()

/** A line of text a person types, labelled where a screen reader reads it too. */
@Composable
private fun Field(label: String, text: MutableState<String>, capitals: Boolean = false) {
    OutlinedTextField(
        value = text.value,
        onValueChange = { text.value = it },
        label = { Text(label) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(
            capitalization = if (capitals) KeyboardCapitalization.Characters else KeyboardCapitalization.Sentences,
            autoCorrectEnabled = false,
        ),
        modifier = Modifier.fillMaxWidth(),
    )
}
