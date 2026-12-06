package com.riffletcg.riffle

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import com.riffletcg.riffle.scan.SavedCards
import com.riffletcg.riffle.scan.ScanError
import com.riffletcg.riffle.scan.ScanSession

/** The purple every Riffle surface shares. */
val Purple = Color(0xFFA855F7)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val library = Library(this)
        val session = ScanSession(SavedCards(library.database, library.spaceId))
        try {
            session.use(library.index())
        } catch (error: ScanError) {
            session.report("The recognition index could not be loaded, so cards are chosen by hand. ${error.message}")
        }
        val reader = CardReader(this)
        setContent {
            MaterialTheme(colorScheme = lightColorScheme(primary = Purple)) {
                Riffle(session, reader, library)
            }
        }
    }
}

/** The two halves of the app: scanning, and what is saved. */
@Composable
fun Riffle(session: ScanSession, reader: CardReader, library: Library) {
    val state by session.state.collectAsState()
    var tab by rememberSaveable { mutableIntStateOf(0) }
    Scaffold(
        bottomBar = {
            NavigationBar {
                NavigationBarItem(
                    selected = tab == 0,
                    onClick = { tab = 0 },
                    icon = { Icon(Icons.Filled.Search, contentDescription = null) },
                    label = { Text("Scan") },
                )
                NavigationBarItem(
                    selected = tab == 1,
                    onClick = { tab = 1 },
                    icon = {
                        BadgedBox(badge = { Badge { Text("${state.lots.sumOf { it.quantity }}") } }) {
                            Icon(Icons.AutoMirrored.Filled.List, contentDescription = null)
                        }
                    },
                    label = { Text("Saved") },
                )
            }
        },
    ) { padding ->
        val modifier = Modifier.padding(padding)
        when (tab) {
            0 -> ScanScreen(session, reader, modifier)
            else -> SavedScreen(session, library, modifier)
        }
    }
    state.problem?.let { problem ->
        AlertDialog(
            onDismissRequest = session::dismissProblem,
            confirmButton = { TextButton(onClick = session::dismissProblem) { Text("OK") } },
            title = { Text("Something went wrong") },
            text = { Text(problem) },
        )
    }
}
