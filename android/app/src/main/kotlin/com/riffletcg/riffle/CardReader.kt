package com.riffletcg.riffle

import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import androidx.core.content.ContextCompat
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine

/** A picture of a card: the bytes of its file, which the index's method fingerprints, and the text read from it. */
class Picture(val file: ByteArray, val text: List<String>)

/** Takes pictures of cards from the camera or the person's photos, and reads their text with ML Kit on the phone. */
class CardReader(private val context: Context) {
    // Card codes are not words, and the Latin reader leaves them as printed.
    private val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)

    /** Take one picture with the camera. */
    suspend fun capture(capture: ImageCapture): Picture {
        val (file, rotation) = suspendCancellableCoroutine { done ->
            capture.takePicture(
                ContextCompat.getMainExecutor(context),
                object : ImageCapture.OnImageCapturedCallback() {
                    override fun onCaptureSuccess(image: ImageProxy) {
                        val buffer = image.planes[0].buffer
                        val bytes = ByteArray(buffer.remaining()).also(buffer::get)
                        val rotation = image.imageInfo.rotationDegrees
                        image.close()
                        done.resume(bytes to rotation)
                    }

                    override fun onError(error: ImageCaptureException) = done.resumeWithException(error)
                },
            )
        }
        val bitmap = BitmapFactory.decodeByteArray(file, 0, file.size)
        return Picture(file, read(InputImage.fromBitmap(bitmap, rotation)))
    }

    /** Read a photo the person picked. */
    suspend fun picked(uri: Uri): Picture {
        val file = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: ByteArray(0)
        return Picture(file, read(InputImage.fromFilePath(context, uri)))
    }

    private suspend fun read(image: InputImage): List<String> = suspendCancellableCoroutine { done ->
        recognizer.process(image)
            .addOnSuccessListener { text -> done.resume(text.textBlocks.flatMap { block -> block.lines.map { it.text } }) }
            .addOnFailureListener(done::resumeWithException)
    }
}
