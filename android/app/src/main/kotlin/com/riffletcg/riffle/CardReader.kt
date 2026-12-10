package com.riffletcg.riffle

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.net.Uri
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import androidx.core.content.ContextCompat
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import com.riffletcg.riffle.scan.Frame
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext

/**
 * A picture of a card, and the text read from it. Its pixels, upright and no larger than a phone's
 * frame, are what `card-dct256-1` fingerprints; its file is what `exact-bytes-1` fingerprints.
 */
class Picture(val frame: Frame, val file: ByteArray, val text: List<String>)

/**
 * Takes pictures of cards from the camera or the person's photos, and reads their text with ML Kit
 * on the phone. Close it when the screens that use it are gone.
 */
class CardReader(private val context: Context) : AutoCloseable {
    // Card codes are not words, and the Latin reader leaves them as printed.
    private val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)

    /** Take one picture with the camera, turned upright by the rotation the camera reports. */
    suspend fun capture(capture: ImageCapture): Picture {
        val (file, rotation) = suspendCancellableCoroutine { done ->
            capture.takePicture(
                ContextCompat.getMainExecutor(context),
                object : ImageCapture.OnImageCapturedCallback() {
                    override fun onCaptureSuccess(image: ImageProxy) {
                        val taken = image.use {
                            val buffer = it.planes[0].buffer
                            ByteArray(buffer.remaining()).also(buffer::get) to it.imageInfo.rotationDegrees
                        }
                        done.resume(taken)
                    }

                    override fun onError(error: ImageCaptureException) = done.resumeWithException(error)
                },
            )
        }
        val bitmap = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(file, 0, file.size) ?: throw IOException() }
        return Picture(upright(bitmap, rotation), file, read(InputImage.fromBitmap(bitmap, rotation)))
    }

    /** Read a photo the person picked, turned upright by the orientation its file records. */
    suspend fun picked(uri: Uri): Picture {
        val file = withContext(Dispatchers.IO) { context.contentResolver.openInputStream(uri)?.use { it.readBytes() } }
        if (file == null || file.isEmpty()) {
            throw IOException()
        }
        val bitmap = withContext(Dispatchers.Default) {
            ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(file))) { decoder, _, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            }
        }
        return Picture(upright(bitmap, 0), file, read(InputImage.fromBitmap(bitmap, 0)))
    }

    override fun close() = recognizer.close()

    private suspend fun upright(bitmap: Bitmap, rotation: Int): Frame = withContext(Dispatchers.Default) { bitmap.frame(rotation) }

    private suspend fun read(image: InputImage): List<String> = suspendCancellableCoroutine { done ->
        recognizer.process(image)
            .addOnSuccessListener { text -> done.resume(text.textBlocks.flatMap { block -> block.lines.map { it.text } }) }
            .addOnFailureListener(done::resumeWithException)
    }
}

/**
 * A picture's pixels as the scan module reads them: turned upright by `rotation` degrees, no longer
 * than a phone's frame, in red, green, blue, and alpha bytes.
 */
fun Bitmap.frame(rotation: Int = 0): Frame {
    val scale = minOf(1f, LONGEST_SIDE / maxOf(width, height))
    val matrix = Matrix().apply {
        postScale(scale, scale)
        postRotate(rotation.toFloat())
    }
    val upright = Bitmap.createBitmap(this, 0, 0, width, height, matrix, true).copy(Bitmap.Config.ARGB_8888, false)
    // ARGB_8888 is laid out in memory as red, green, blue, and alpha bytes, the order a Frame takes.
    val rgba = ByteArray(upright.byteCount).also { upright.copyPixelsToBuffer(ByteBuffer.wrap(it)) }
    return Frame(upright.width, upright.height, rgba)
}

/** A phone camera's frame at 1080p: enough for the card finder and the core, and no slower. */
private const val LONGEST_SIDE = 1920f
