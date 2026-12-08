package com.riffletcg.riffle

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.riffletcg.riffle.scan.ScanSession
import uniffi.riffle_core_api.ScanMode

/** The scan settings, kept on the phone, and the way to the About screen. */
@Composable
fun SettingsScreen(session: ScanSession, act: Act, onBack: () -> Unit, onAbout: () -> Unit) {
    val state by session.state.collectAsStateWithLifecycle()
    val settings = state.settings
    Page(stringResource(R.string.settings), onBack) {
        Section(stringResource(R.string.settings_mode)) {
            Column(Modifier.selectableGroup()) {
                for ((mode, label) in listOf(ScanMode.ASK to R.string.settings_mode_ask, ScanMode.FIRST_MATCH to R.string.settings_mode_first_match)) {
                    Row(
                        Modifier.fillMaxWidth().minimumInteractiveComponentSize()
                            .selectable(selected = settings.mode == mode, role = Role.RadioButton) { act { setSettings(settings.copy(mode = mode)) } },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = settings.mode == mode, onClick = null)
                        Text(stringResource(label), Modifier.padding(start = 16.dp))
                    }
                }
            }
            Text(stringResource(if (settings.mode == ScanMode.ASK) R.string.settings_mode_ask_detail else R.string.settings_mode_first_match_detail))
        }
        Section(stringResource(R.string.settings_limits)) {
            val anySet = stringResource(R.string.settings_any_set)
            val anyLanguage = stringResource(R.string.settings_any_language)
            Choice(stringResource(R.string.settings_set), settings.setLock, listOf(null) + session.lockableSets, { it ?: anySet }) {
                act { setSettings(settings.copy(setLock = it)) }
            }
            Choice(stringResource(R.string.language), settings.languageLock, listOf(null) + session.lockableLanguages, { it?.let { tag -> languageName(tag) } ?: anyLanguage }) {
                act { setSettings(settings.copy(languageLock = it)) }
            }
            Text(stringResource(R.string.settings_limits_detail))
        }
        OutlinedButton(onClick = onAbout) { Text(stringResource(R.string.about)) }
    }
}

/**
 * The version, the licence, where the source is, what happens to a person's data, and the
 * accessibility statement.
 */
@Composable
fun AboutScreen(onBack: () -> Unit) {
    Page(stringResource(R.string.about), onBack) {
        Section(stringResource(R.string.about_version)) {
            Text(stringResource(R.string.about_version_detail, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE))
        }
        Section(stringResource(R.string.about_licence)) {
            Text(stringResource(R.string.about_licence_detail))
            // The app may not use the network, so the address is shown to copy, not to follow.
            SelectionContainer { Text(stringResource(R.string.about_source, SOURCE)) }
        }
        Section(stringResource(R.string.about_privacy)) {
            Text(stringResource(R.string.about_privacy_detail))
        }
        Section(stringResource(R.string.about_accessibility)) {
            Text(stringResource(R.string.about_accessibility_detail))
            Text(stringResource(R.string.about_accessibility_checks))
            SelectionContainer { Text(stringResource(R.string.about_accessibility_report, "$SOURCE/issues")) }
        }
    }
}

/** Where Riffle's source is. */
private const val SOURCE = "github.com/riffletcg/riffle"
