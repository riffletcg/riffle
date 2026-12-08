package com.riffletcg.riffle

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/**
 * The brand's purple, #A855F7, for marks: the viewfinder's outline and the first-run screen's
 * symbol. It reads at 3 to 1 or more on every surface of both schemes, enough for a mark (WCAG
 * 2.2, 1.4.11) and too little for words, so words and controls take the scheme's primary colour.
 */
val Purple = Color(0xFFA855F7)

// The schemes are tonal palettes of the brand: purple #A855F7 as primary and, toned down, as
// secondary; orange #F97316 as tertiary. Light uses tone 40 for colours that carry words and
// tone 90 for containers; dark uses tone 80 and tone 30. Every colour that carries words reads
// at 4.5 to 1 or more on the surfaces it sits on (WCAG 2.2, 1.4.3). The neutrals are Material's,
// which lean purple already.
private val light = lightColorScheme(
    primary = Color(0xFF8030D0),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFF0DBFF),
    onPrimaryContainer = Color(0xFF2A0054),
    secondary = Color(0xFF6B567B),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFF2DAFF),
    onSecondaryContainer = Color(0xFF251433),
    tertiary = Color(0xFF9E4301),
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFFEDBC9),
    onTertiaryContainer = Color(0xFF2E1500),
)

private val dark = darkColorScheme(
    primary = Color(0xFFE0B7FF),
    onPrimary = Color(0xFF450085),
    primaryContainer = Color(0xFF630DB4),
    onPrimaryContainer = Color(0xFFF0DBFF),
    secondary = Color(0xFFD6BEE7),
    onSecondary = Color(0xFF3B294A),
    secondaryContainer = Color(0xFF533F62),
    onSecondaryContainer = Color(0xFFF2DAFF),
    tertiary = Color(0xFFFFB68E),
    onTertiary = Color(0xFF532200),
    tertiaryContainer = Color(0xFF783201),
    onTertiaryContainer = Color(0xFFFEDBC9),
    // The brand's deep purple tints raised surfaces, such as sheets and menus.
    surfaceTint = Color(0xFF3B0764),
)

/** Material 3 in the brand's colours, light or dark as the phone is set. */
@Composable
fun RiffleTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = if (isSystemInDarkTheme()) dark else light, content = content)
}
