package com.riffletcg.riffle

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import com.riffletcg.riffle.scan.Doubt
import com.riffletcg.riffle.scan.ImportStatus
import com.riffletcg.riffle.scan.SessionProblem
import com.riffletcg.riffle.scan.coreTime
import java.math.BigDecimal
import java.math.RoundingMode
import java.text.NumberFormat
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Currency
import java.util.Locale
import uniffi.riffle_core.message
import uniffi.riffle_core_api.Condition
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.Problem

// The words for the codes the core and the files use. A code with no words here, such as a
// finish a new index names, is shown as it is written.

/** A finish as `collection.csv` writes it, such as `rainbow-foil`, in words. */
@Composable
fun finishLabel(finish: String): String = when (finish) {
    "normal" -> stringResource(R.string.finish_normal)
    "rainbow-foil" -> stringResource(R.string.finish_rainbow_foil)
    "cold-foil" -> stringResource(R.string.finish_cold_foil)
    "foil" -> stringResource(R.string.finish_foil)
    "etched" -> stringResource(R.string.finish_etched)
    else -> finish
}

/** An edition as the collection file writes it: `none`, `alpha`, `first`, `unlimited`, or another the index names. */
@Composable
fun editionLabel(edition: String): String = when (edition) {
    "none", "" -> stringResource(R.string.edition_none)
    "alpha" -> stringResource(R.string.edition_alpha)
    "first" -> stringResource(R.string.edition_first)
    "unlimited" -> stringResource(R.string.edition_unlimited)
    else -> edition
}

@Composable
fun conditionLabel(condition: Condition?): String = stringResource(
    when (condition) {
        Condition.NEAR_MINT -> R.string.condition_near_mint
        Condition.LIGHTLY_PLAYED -> R.string.condition_lightly_played
        Condition.MODERATELY_PLAYED -> R.string.condition_moderately_played
        Condition.HEAVILY_PLAYED -> R.string.condition_heavily_played
        Condition.DAMAGED -> R.string.condition_damaged
        null -> R.string.condition_not_set
    },
)

/** The name of a language in the person's own language, from its tag, such as `ja`. */
@Composable
fun languageName(tag: String): String {
    val shown = LocalConfiguration.current.locales[0]
    return Locale.forLanguageTag(tag).getDisplayName(shown).ifEmpty { tag }
}

/** Parts of a line joined as the person's language joins a list of labels. */
@Composable
fun listed(parts: List<String>): String = parts.joinToString(stringResource(R.string.list_separator))

/** The identifiers printed on a card, in one line a person can check against it. */
@Composable
fun identifiers(printing: Printing): String {
    val parts = listOfNotNull(printing.cardId, stringResource(R.string.printing_set, printing.setCode)).toMutableList()
    printing.edition?.takeIf { it != "none" }?.let { parts += editionLabel(it) }
    printing.collectorNumber?.let { parts += stringResource(R.string.printing_number, it) }
    printing.artVariation?.let { parts += it }
    printing.pitch?.let { parts += stringResource(R.string.printing_pitch, it.toInt()) }
    // A Magic frame or border is named only where it is not the common one.
    printing.frame?.takeIf { it != "2015" }?.let { parts += stringResource(R.string.printing_frame, it) }
    printing.border?.takeIf { it != "black" }?.let { parts += stringResource(R.string.printing_border, it) }
    if (printing.promo == true) {
        parts += stringResource(R.string.printing_promo)
    }
    if (printing.language != "en") {
        parts += languageName(printing.language)
    }
    return listed(parts)
}

/** What became of a row of an imported file. */
@Composable
fun statusLabel(status: ImportStatus): String = stringResource(
    when (status) {
        ImportStatus.MATCHED -> R.string.status_matched
        ImportStatus.AMBIGUOUS -> R.string.status_ambiguous
        ImportStatus.UNMATCHED -> R.string.status_unmatched
        ImportStatus.UNREADABLE -> R.string.status_unreadable
        ImportStatus.OTHER_GAME -> R.string.status_other_game
    },
)

/** The layout the core read a collection file in, such as `manabox`, by the app that writes it. */
@Composable
fun layoutLabel(layout: String): String = when (layout) {
    "collection_csv" -> stringResource(R.string.layout_collection_csv)
    "manabox" -> stringResource(R.string.layout_manabox)
    "tcgplayer_app" -> stringResource(R.string.layout_tcgplayer_app)
    "tcgplayer_seller" -> stringResource(R.string.layout_tcgplayer_seller)
    "dragon_shield" -> stringResource(R.string.layout_dragon_shield)
    "moxfield" -> stringResource(R.string.layout_moxfield)
    "archidekt" -> stringResource(R.string.layout_archidekt)
    else -> layout
}

/** How long copies were held: more than a year, a year or less, or not known. */
@Composable
fun heldFor(longTerm: Boolean?): String = stringResource(
    when (longTerm) {
        true -> R.string.held_long
        false -> R.string.held_short
        null -> R.string.held_unknown
    },
)

/**
 * An amount of money as the core writes it, such as `-12.5`, in its currency, as the person's
 * language writes it, to the currency's own places and rounded half to even, as the core rounds.
 */
@Composable
fun money(amount: String, code: String): String {
    val shown = LocalConfiguration.current.locales[0]
    val plain = stringResource(R.string.money_plain, amount, code)
    return runCatching {
        NumberFormat.getCurrencyInstance(shown).apply {
            currency = Currency.getInstance(code)
            roundingMode = RoundingMode.HALF_EVEN
        }.format(BigDecimal(amount))
    }.getOrDefault(plain)
}

/** The currency of a region, as the person most likely paid in; US dollars where the region has none. */
fun regionCurrency(locale: Locale): String = runCatching { Currency.getInstance(locale).currencyCode }.getOrDefault("USD")

/** A day as the core writes one, `YYYY-MM-DD`, as the person's language writes a date. */
@Composable
fun shownDay(day: String): String {
    val shown = LocalConfiguration.current.locales[0]
    return runCatching { LocalDate.parse(day).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(shown)) }.getOrDefault(day)
}

/** A time as the core writes one, in the phone's time zone, as the person's language writes a date and time. */
@Composable
fun shownTime(time: String): String {
    val shown = LocalConfiguration.current.locales[0]
    val format = DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT).withLocale(shown)
    return coreTime(time)?.atZone(ZoneId.systemDefault())?.format(format) ?: time
}

/** Why the scanner asks instead of saving. */
@Composable
fun doubtReason(doubt: Doubt): String = stringResource(
    when (doubt) {
        Doubt.LOOK_ALIKE -> R.string.doubt_look_alike
        Doubt.CODE_VETO -> R.string.doubt_code_veto
        Doubt.LOCK -> R.string.doubt_lock
    },
)

/** What went wrong, in a sentence a person can act on. The detail goes to the system log. */
@Composable
fun problemSentence(problem: SessionProblem): String = stringResource(
    when (problem) {
        is SessionProblem.PictureUnreadable -> R.string.problem_picture_unreadable
        SessionProblem.IndexNotLoaded -> R.string.problem_index_not_loaded
        SessionProblem.IndexFilesUnusable -> R.string.problem_index_files_unusable
        is SessionProblem.NotSaved -> R.string.problem_not_saved
        is SessionProblem.NotRead -> R.string.problem_not_read
        is SessionProblem.SettingNotKept -> R.string.problem_setting_not_kept
        is SessionProblem.SettingsNotRead -> R.string.problem_settings_not_read
        is SessionProblem.NotImported -> R.string.problem_not_imported
        is SessionProblem.ImportNotChanged -> R.string.problem_import_not_changed
    },
)

/** The core's problem behind a session's, if it gave one. */
val SessionProblem.cause: Problem?
    get() = when (this) {
        is SessionProblem.NotSaved -> problem
        is SessionProblem.NotRead -> problem
        is SessionProblem.SettingNotKept -> problem
        is SessionProblem.SettingsNotRead -> problem
        is SessionProblem.NotImported -> problem
        is SessionProblem.ImportNotChanged -> problem
        else -> null
    }

/** What the core says of one of its problems, in its own words, in the person's language where the core has words in it, else in English. */
@Composable
fun coreMessage(problem: Problem): String = message(problem, LocalConfiguration.current.locales[0].toLanguageTag())
