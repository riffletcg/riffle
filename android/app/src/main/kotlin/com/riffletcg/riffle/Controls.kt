package com.riffletcg.riffle

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import java.util.Locale
import uniffi.riffle_core_api.Condition

/**
 * A value chosen from a menu: one tap opens it, and one more chooses. A screen reader hears the
 * label, then the value as the control's state; the menu marks the value with a tick.
 */
@Composable
fun <T> Choice(
    label: String,
    value: T,
    options: List<T>,
    words: @Composable (T) -> String,
    modifier: Modifier = Modifier,
    choose: (T) -> Unit,
) {
    var open by rememberSaveable { mutableStateOf(false) }
    val shown = words(value)
    Box(modifier) {
        OutlinedButton(
            onClick = { open = true },
            modifier = Modifier.semantics {
                contentDescription = label
                stateDescription = shown
            },
        ) {
            Text(stringResource(R.string.choice, label, shown))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (option in options) {
                DropdownMenuItem(
                    text = { Text(words(option)) },
                    onClick = {
                        open = false
                        if (option != value) {
                            choose(option)
                        }
                    },
                    leadingIcon = { if (option == value) Icon(Icons.Filled.Check, contentDescription = null) },
                )
            }
        }
    }
}

/** The finishes to choose from: every one the core lists for the game, and the current one if it is another. */
fun keeping(listed: List<String>, current: String) = if (current in listed) listed else listed + current

@Composable
fun FinishChoice(finish: String, finishes: List<String>, modifier: Modifier = Modifier, choose: (String) -> Unit) =
    Choice(stringResource(R.string.finish), finish, keeping(finishes, finish), { finishLabel(it) }, modifier, choose)

@Composable
fun ConditionChoice(condition: Condition?, conditions: List<Condition>, modifier: Modifier = Modifier, choose: (Condition?) -> Unit) =
    Choice(stringResource(R.string.condition), condition, listOf(null) + conditions, { conditionLabel(it) }, modifier, choose)

/** A heading and a sentence in place of content, such as an empty list, with what a person may do about it. */
/** A currency's code, such as USD, typed in capitals. */
@Composable
fun CurrencyField(value: String, label: String, onValueChange: (String) -> Unit) = OutlinedTextField(
    value = value,
    onValueChange = { onValueChange(it.uppercase(Locale.ROOT)) },
    label = { Text(label) },
    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, autoCorrectEnabled = false),
    singleLine = true,
)

@Composable
fun Notice(title: String, detail: String, modifier: Modifier = Modifier, actions: @Composable ColumnScope.() -> Unit = {}) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
        Text(detail, style = MaterialTheme.typography.bodyLarge)
        actions()
    }
}

/** A screen of its own over the tabs, with a title and a way back, whose content scrolls. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Page(title: String, onBack: () -> Unit, content: @Composable () -> Unit) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(title) },
                navigationIcon = {
                    IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.back)) }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Column(Modifier.widthIn(max = 640.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(24.dp)) { content() }
        }
    }
}

/** A part of a page under its heading, with a line below it. */
@Composable
fun Section(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
        content()
        HorizontalDivider()
    }
}
