package com.riffletcg.riffle

import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.dp
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.riffletcg.riffle.scan.ScanSession
import com.riffletcg.riffle.scan.SessionProblem

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        val splash = installSplashScreen()
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val model = ViewModelProvider(this)[RiffleModel::class.java]
        // The splash stays until the saved cards are open, which takes a moment off the main thread.
        splash.setKeepOnScreenCondition { model.opened.value == Opening.Pending }
        setContent {
            RiffleTheme {
                Riffle(model)
            }
        }
    }
}

/** Where the person is: one of the two tabs, or a screen over them. */
private enum class Place {
    SCAN,
    SAVED,
    SETTINGS,
    ABOUT,
    IMPORTS,
    GAINS,
    ;

    /** Where Back leaves this place for: the place it was opened from, and nowhere from the Scan tab. */
    val back: Place?
        get() = when (this) {
            SCAN -> null
            SAVED, SETTINGS -> SCAN
            ABOUT -> SETTINGS
            IMPORTS, GAINS -> SAVED
        }
}

@Composable
fun Riffle(model: RiffleModel) {
    val opening by model.opened.collectAsStateWithLifecycle()
    when (val opened = opening) {
        Opening.Pending -> Surface(Modifier.fillMaxSize()) {}
        Opening.Failed -> Surface(Modifier.fillMaxSize()) {
            Notice(
                stringResource(R.string.not_opened_title),
                stringResource(R.string.not_opened_detail),
                Modifier.windowInsetsPadding(WindowInsets.safeDrawing).padding(24.dp),
            )
        }
        is Opening.Open -> Opened(model, opened.session)
    }
}

/** The two halves of the app, with the first-run screen over them until it has been read. */
@Composable
private fun Opened(model: RiffleModel, session: ScanSession) {
    val state by session.state.collectAsStateWithLifecycle()
    var place by rememberSaveable { mutableStateOf(Place.SCAN) }
    // The lot is kept by its id, which outlives a rotation; the form closes if the lot is gone.
    var typingLot by rememberSaveable { mutableStateOf<String?>(null) }
    var typingFresh by rememberSaveable { mutableStateOf(false) }

    if (!state.welcomed) {
        WelcomeScreen { model.act { setWelcomed(true) } }
    } else {
        when (place) {
            Place.SETTINGS -> SettingsScreen(session, model::act, onBack = { place = Place.SCAN }, onAbout = { place = Place.ABOUT })
            Place.ABOUT -> AboutScreen(onBack = { place = Place.SETTINGS })
            Place.IMPORTS -> ImportsScreen(model, session, onBack = { place = Place.SAVED })
            Place.GAINS -> GainsScreen(model, onBack = { place = Place.SAVED })
            else -> Tabs(model, session, place, choose = { place = it }, onTypeFresh = { typingFresh = true }, onTypeLot = { typingLot = it })
        }
        BackHandler(enabled = place.back != null) {
            place.back?.let { place = it }
        }
    }

    val languages = (state.index?.printings.orEmpty().values.map { it.language } + "en").distinct()
    if (typingFresh) {
        PrintingForm(
            title = stringResource(R.string.enter_card),
            scannedGame = session.scannedGame,
            languages = languages,
            starting = null,
            finish = state.finish,
            condition = state.condition,
            onDismiss = { typingFresh = false },
        ) {
            typingFresh = false
            model.act { save(it) }
        }
    }
    state.lots.firstOrNull { it.id == typingLot }?.let { lot ->
        PrintingForm(
            title = stringResource(R.string.correct_copy),
            scannedGame = session.scannedGame,
            languages = languages,
            starting = lot.holding,
            finish = lot.holding.finish,
            condition = lot.holding.condition,
            onDismiss = { typingLot = null },
        ) {
            typingLot = null
            model.act { correct(lot, it) }
        }
    }
    state.problem?.let { Problem(model, it) }
}

/** The Scan and Saved tabs, with the count of saved copies on Saved. */
@Composable
private fun Tabs(model: RiffleModel, session: ScanSession, place: Place, choose: (Place) -> Unit, onTypeFresh: () -> Unit, onTypeLot: (String) -> Unit) {
    val state by session.state.collectAsStateWithLifecycle()
    val saved = state.lots.sumOf { it.quantity.toInt() }
    Scaffold(
        // Each tab's own bar takes the top inset; this one gives the bottom to the navigation bar.
        contentWindowInsets = WindowInsets(0),
        bottomBar = {
            NavigationBar {
                NavigationBarItem(
                    selected = place == Place.SCAN,
                    onClick = { choose(Place.SCAN) },
                    icon = { Icon(painterResource(R.drawable.ic_viewfinder), contentDescription = null) },
                    label = { Text(stringResource(R.string.tab_scan)) },
                )
                NavigationBarItem(
                    selected = place == Place.SAVED,
                    onClick = { choose(Place.SAVED) },
                    icon = {
                        BadgedBox(
                            badge = {
                                if (saved > 0) {
                                    val description = pluralStringResource(R.plurals.cards_saved, saved, saved)
                                    Badge(Modifier.clearAndSetSemantics { contentDescription = description }) { Text(saved.toString()) }
                                }
                            },
                        ) {
                            Icon(Icons.AutoMirrored.Filled.List, contentDescription = null)
                        }
                    },
                    label = { Text(stringResource(R.string.tab_saved)) },
                )
            }
        },
    ) { padding ->
        val modifier = Modifier.padding(padding).consumeWindowInsets(padding)
        when (place) {
            Place.SAVED -> SavedScreen(
                model,
                session,
                onType = { onTypeLot(it.id) },
                onImports = { choose(Place.IMPORTS) },
                onGains = { choose(Place.GAINS) },
                modifier = modifier,
            )
            else -> ScanScreen(model, session, onSettings = { choose(Place.SETTINGS) }, onType = onTypeFresh, modifier = modifier)
        }
    }
}

/** What went wrong, in a sentence, with the core's own words when it gave a reason. */
@Composable
private fun Problem(model: RiffleModel, problem: SessionProblem) {
    val imported by model.hasImportedIndex.collectAsStateWithLifecycle()
    LaunchedEffect(problem) {
        Log.w("Riffle", "Something went wrong: $problem")
    }
    val dismiss = { model.act { dismissProblem() } }
    AlertDialog(
        onDismissRequest = dismiss,
        confirmButton = { TextButton(onClick = dismiss) { Text(stringResource(R.string.ok)) } },
        // An index that cannot be read stays in use at every launch until it is removed.
        dismissButton = if (problem == SessionProblem.IndexNotLoaded && imported) {
            {
                TextButton(onClick = {
                    dismiss()
                    model.removeImportedIndex()
                }) { Text(stringResource(R.string.remove_index)) }
            }
        } else {
            null
        },
        title = { Text(stringResource(R.string.problem_title)) },
        text = {
            Column {
                Text(problemSentence(problem))
                problem.cause?.let { Text(coreMessage(it)) }
            }
        },
    )
}
