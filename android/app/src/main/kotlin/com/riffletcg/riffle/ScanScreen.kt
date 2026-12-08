package com.riffletcg.riffle

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioManager
import android.media.ToneGenerator
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.compose.CameraXViewfinder
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageCapture
import androidx.camera.core.Preview
import androidx.camera.core.SurfaceRequest
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.riffletcg.riffle.scan.ScanSession
import com.riffletcg.riffle.scan.ScanSession.Moment
import kotlinx.coroutines.flow.MutableStateFlow
import uniffi.riffle_core.isSameHolding
import uniffi.riffle_core.printingChoices

/**
 * The scan screen: the camera with the card's outline, what the scanner last did, and what the
 * next copies are saved as. Each tap of "Scan this card" takes one picture, and each picture,
 * taken or chosen, is one scan: the person decides when a copy counts.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ScanScreen(model: RiffleModel, session: ScanSession, onSettings: () -> Unit, onType: () -> Unit, modifier: Modifier = Modifier) {
    val state by session.state.collectAsStateWithLifecycle()
    val photosLeft by model.photosLeft.collectAsStateWithLifecycle()
    val pickPhotos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { uris ->
        if (uris.isNotEmpty()) {
            model.scanPhotos(uris)
        }
    }
    val choices = remember(session.scannedGame) { printingChoices(session.scannedGame) }

    Signals(state)
    Scaffold(
        modifier = modifier,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.tab_scan)) },
                actions = {
                    IconButton(onClick = onSettings) { Icon(Icons.Filled.Settings, contentDescription = stringResource(R.string.settings)) }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier.fillMaxSize().padding(padding).verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            val wide = Modifier.widthIn(max = 560.dp).fillMaxWidth()
            if (state.index == null) {
                Notice(stringResource(R.string.no_index_title), stringResource(R.string.no_index_detail), wide) {
                    Button(onClick = onType) { Text(stringResource(R.string.enter_by_hand)) }
                }
            } else {
                Camera(model, wide)
                Status(state, session, model::act, wide)
                FlowRow(wide, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (photosLeft > 0) {
                        Text(pluralStringResource(R.plurals.photos_left, photosLeft, photosLeft), Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                        OutlinedButton(onClick = model::stopPhotos) { Text(stringResource(R.string.stop_photos)) }
                    } else {
                        OutlinedButton(onClick = { pickPhotos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }) {
                            Text(stringResource(R.string.choose_photos))
                        }
                    }
                }
            }
            Column(wide, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.next_saved_as))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    FinishChoice(state.finish, choices.finishes) { model.act { setFinish(it) } }
                    ConditionChoice(state.condition, choices.conditions) { model.act { setCondition(it) } }
                }
                Text(stringResource(R.string.one_tap_one_scan), style = MaterialTheme.typography.bodySmall)
                Text(stringResource(R.string.free_and_private), style = MaterialTheme.typography.bodySmall)
            }
        }
    }

    when (val moment = state.moment) {
        is Moment.Question -> QuestionSheet(moment, state.finish, model::act, onType)
        is Moment.Refused -> RefusedSheet(state.index?.catalog, model::act, onType)
        else -> {}
    }
}

/**
 * The camera with the card's outline and the button that takes a picture, or, until Riffle may use
 * the camera, why it asks and how to allow it. Chosen photos work without the camera.
 */
@Composable
private fun Camera(model: RiffleModel, modifier: Modifier) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val lifecycle = LocalLifecycleOwner.current
    fun allowed() = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
    var permitted by remember { mutableStateOf(allowed()) }
    var asked by rememberSaveable { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        permitted = it
        asked = true
    }
    // The person may allow the camera in the system's settings and come back.
    LifecycleResumeEffect(Unit) {
        permitted = allowed()
        onPauseOrDispose {}
    }
    val preview = remember { Preview.Builder().build() }
    val capture = remember { ImageCapture.Builder().build() }
    val surface = remember { MutableStateFlow<SurfaceRequest?>(null) }
    val request by surface.collectAsState()

    LaunchedEffect(permitted) {
        if (permitted) {
            preview.setSurfaceProvider { surface.value = it }
            val cameras = ProcessCameraProvider.awaitInstance(context)
            cameras.unbindAll()
            cameras.bindToLifecycle(lifecycle, CameraSelector.DEFAULT_BACK_CAMERA, preview, capture)
        }
    }

    if (permitted) {
        val description = stringResource(R.string.camera_description)
        Column(modifier, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.fillMaxWidth().aspectRatio(3f / 4f).semantics { contentDescription = description }) {
                request?.let { CameraXViewfinder(surfaceRequest = it, modifier = Modifier.fillMaxSize()) }
                // The outline a card is held in, in the brand's purple: a mark, not words.
                Box(
                    Modifier.align(Alignment.Center).fillMaxWidth(0.72f).aspectRatio(CARD_ASPECT)
                        .border(BorderStroke(4.dp, Purple), RoundedCornerShape(12.dp)),
                )
            }
            Button(onClick = { model.scan { model.reader.capture(capture) } }, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.scan_this_card))
            }
        }
    } else {
        // Once the person has refused for good, the system no longer asks, so only its settings can allow it.
        val blocked = asked && activity != null && !ActivityCompat.shouldShowRequestPermissionRationale(activity, Manifest.permission.CAMERA)
        Notice(
            stringResource(if (blocked) R.string.camera_off_title else R.string.camera_ask_title),
            stringResource(if (blocked) R.string.camera_off_detail else R.string.camera_ask_detail),
            modifier,
        ) {
            if (blocked) {
                OutlinedButton(onClick = {
                    context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
                }) { Text(stringResource(R.string.open_settings)) }
            } else {
                Button(onClick = { ask.launch(Manifest.permission.CAMERA) }) { Text(stringResource(R.string.use_camera)) }
            }
        }
    }
}

/**
 * What the scanner last did, in words and never by colour alone. A screen reader reads each new
 * result as it comes; a saved copy can be corrected here at once.
 */
@Composable
private fun Status(state: ScanSession.State, session: ScanSession, act: Act, modifier: Modifier) {
    OutlinedCard(modifier) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val moment = state.moment
            val lot = (moment as? Moment.Saved)?.let { saved -> state.lots.firstOrNull { isSameHolding(it.holding, saved.holding) } }
            val outcome = when (moment) {
                is Moment.Saved -> listed(
                    listOfNotNull(
                        stringResource(R.string.status_saved, moment.holding.printing.name),
                        identifiers(moment.holding.printing),
                        finishLabel(moment.holding.finish),
                        lot?.let { pluralStringResource(R.plurals.lot_copies, it.quantity.toInt(), it.quantity.toInt()) },
                    ),
                )
                is Moment.Refused -> stringResource(R.string.refused_title)
                is Moment.Question -> stringResource(R.string.status_question)
                Moment.Looking -> stringResource(R.string.status_looking)
            }
            Text(
                outcome,
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.semantics {
                    heading()
                    liveRegion = LiveRegionMode.Polite
                },
            )
            if (lot != null) {
                Text(stringResource(R.string.status_correct_here))
                Corrections(lot, session, act, onType = null)
            }
        }
    }
}

/**
 * A scan is told by sound and touch as well as in words: a short tone and a confirming buzz when a
 * copy is saved, a long buzz for a question, and a rejecting buzz for a card refused.
 */
@Composable
private fun Signals(state: ScanSession.State) {
    val haptics = LocalHapticFeedback.current
    // A phone with no sound for notifications has no tone, and still has the buzz and the words.
    val tone = remember { runCatching { ToneGenerator(AudioManager.STREAM_NOTIFICATION, TONE_VOLUME) }.getOrNull() }
    DisposableEffect(tone) { onDispose { tone?.release() } }
    var last by remember { mutableStateOf(state.scans.size to state.moment) }
    LaunchedEffect(state.scans.size, state.moment) {
        val now = state.scans.size to state.moment
        if (now != last) {
            last = now
            when (state.moment) {
                is Moment.Saved -> {
                    haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                    tone?.startTone(ToneGenerator.TONE_PROP_ACK, TONE_MILLISECONDS)
                }
                is Moment.Question -> haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                is Moment.Refused -> haptics.performHapticFeedback(HapticFeedbackType.Reject)
                Moment.Looking -> {}
            }
        }
    }
}

/** A card's width over its height: 63 by 88 mm, the size most trading card games print. */
private const val CARD_ASPECT = 63f / 88f
private const val TONE_VOLUME = 60
private const val TONE_MILLISECONDS = 150
