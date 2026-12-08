package com.riffletcg.riffle

import android.Manifest
import android.content.pm.PackageManager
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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.riffletcg.riffle.scan.ScanSession
import com.riffletcg.riffle.scan.ScanSession.Moment
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The camera, and what the scanner did with the last card. Each picture taken or chosen is one
 * scan: the person decides when a copy counts, as a tap does.
 */
@Composable
fun ScanScreen(session: ScanSession, reader: CardReader, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()
    val state by session.state.collectAsState()
    var permitted by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    val askForCamera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { permitted = it }
    val preview = remember { Preview.Builder().build() }
    val capture = remember { ImageCapture.Builder().build() }
    val surface = remember { MutableStateFlow<SurfaceRequest?>(null) }
    val request by surface.collectAsState()

    fun scan(take: suspend () -> Picture) {
        scope.launch {
            try {
                val picture = take()
                withContext(Dispatchers.Default) { session.scan(picture.file, picture.text) }
            } catch (error: Exception) {
                session.report("The picture could not be read: ${error.message}")
            }
        }
    }

    val pickPhotos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { uris ->
        uris.forEach { uri -> scan { reader.picked(uri) } }
    }

    LaunchedEffect(permitted) {
        if (permitted) {
            preview.setSurfaceProvider { surface.value = it }
            val cameras = ProcessCameraProvider.awaitInstance(context)
            cameras.unbindAll()
            cameras.bindToLifecycle(lifecycle, CameraSelector.DEFAULT_BACK_CAMERA, preview, capture)
        }
    }

    Column(modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(Modifier.weight(1f).fillMaxWidth()) {
            val shown = request
            if (!permitted) {
                OutlinedButton(onClick = { askForCamera.launch(Manifest.permission.CAMERA) }) { Text("Use the camera") }
            } else if (shown != null) {
                CameraXViewfinder(surfaceRequest = shown, modifier = Modifier.fillMaxSize())
            }
        }
        Text(
            outcome(state),
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Button(onClick = { scan { reader.capture(capture) } }, enabled = permitted && state.index != null) {
                Text("Scan this card")
            }
            OutlinedButton(
                onClick = { pickPhotos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                enabled = state.index != null,
            ) {
                Text("Choose photos")
            }
        }
        Text("Every feature is free. No photo is kept or sent anywhere.")
    }

    (state.moment as? Moment.Question)?.let { QuestionSheet(session, it) }
    if (state.moment is Moment.Refused) {
        RefusedSheet(session)
    }
}

/** What the last scan did, in words, so it is never told by colour alone. */
private fun outcome(state: ScanSession.State): String {
    val index = state.index ?: return "No recognition index is loaded. Load one on the Saved tab to scan."
    return when (val moment = state.moment) {
        is Moment.Saved -> "Saved: ${index.printings[moment.holding.productId]?.name ?: moment.holding.productId}."
        is Moment.Question -> "Which printing is this? Nothing is saved until you choose."
        is Moment.Refused -> "Not in the index. Nothing was saved."
        Moment.Looking -> "Hold a card in the frame and scan it, or choose photos of cards."
    }
}
