package com.riffletcg.riffle.scan

import java.awt.AlphaComposite
import java.awt.Color
import java.awt.RenderingHints
import java.awt.geom.AffineTransform
import java.awt.geom.Point2D
import java.awt.image.BufferedImage
import kotlin.math.hypot
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import uniffi.riffle_core.fingerprintCard

/** The core's portable fingerprint of a card, which a frame is read by. */
const val CARD_METHOD = "card-dct256-1"

/**
 * A stand-in for a card, drawn from its art's name, as the iPhone's tests draw theirs: a black
 * border, a frame and art in colours of the art's own, a name bar, a text box, and a footer whose
 * mark tells two editions with the same art apart. It is no real card and shows no real art.
 */
object DrawnCard {
    init {
        System.setProperty("java.awt.headless", "true")
    }

    private val TABLE = Color(199, 184, 158)
    private const val WIDTH = 330
    private const val HEIGHT = WIDTH * 88 / 63

    fun face(art: String, footer: String = art): BufferedImage {
        val image = BufferedImage(WIDTH, HEIGHT, BufferedImage.TYPE_INT_ARGB)
        val unit = WIDTH / 63.0
        // Spread the name's hash, since java.util.Random draws alike first numbers from seeds close together.
        val random = java.util.Random(art.hashCode() * -0x61c8864680b583ebL)
        val colour = { Color(random.nextInt(256), random.nextInt(256), random.nextInt(256)) }
        fun box(x: Double, y: Double, width: Double, height: Double) =
            intArrayOf((x * unit).toInt(), (y * unit).toInt(), (width * unit).toInt(), (height * unit).toInt())
        with(image.createGraphics()) {
            setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON)
            val fill = { color: Color, (x, y, width, height): IntArray -> this.color = color; fillRect(x, y, width, height) }
            fill(Color(13, 13, 13), intArrayOf(0, 0, WIDTH, HEIGHT))
            fill(colour(), box(3.0, 3.0, 57.0, 82.0))
            val (x, y, width, height) = box(5.0, 12.0, 53.0, 40.0)
            fill(colour(), intArrayOf(x, y, width, height))
            clipRect(x, y, width, height)
            repeat(14) {
                color = colour()
                val (across, down) = (random.nextDouble() * 26 + 4) * unit to (random.nextDouble() * 26 + 4) * unit
                val left = (x + random.nextDouble() * width - across / 2).toInt()
                val top = (y + random.nextDouble() * height - down / 2).toInt()
                if (random.nextBoolean()) fillOval(left, top, across.toInt(), down.toInt()) else fillRect(left, top, across.toInt(), down.toInt())
            }
            clip = null
            val paper = Color(242, 240, 232)
            fill(paper, box(5.0, 5.0, 53.0, 6.0))
            fill(paper, box(5.0, 54.0, 53.0, 25.0))
            fill(Color(20, 20, 20), box(7.0, 7.0, 10.0 + art.length, 2.0))
            // The footer's mark: one short bar for each character of the footer's last word.
            footer.substringAfterLast(' ').forEachIndexed { at, character ->
                fill(Color(242, 242, 242), box(7.0 + at * 3.0, 83.0, 1.0 + character.code % 3, 1.2))
            }
            dispose()
        }
        return image
    }

    /** The card as a camera might see it: lying on a table, turned, in dimmer light, and its true corners. */
    fun photograph(face: BufferedImage, degrees: Double = 3.0, light: Float = 0.85f): Pair<Frame, List<Point2D>> {
        val (width, height) = 540 to 720
        val image = BufferedImage(width, height, BufferedImage.TYPE_INT_ARGB)
        val place = AffineTransform().apply {
            translate(width / 2.0, height / 2.0)
            rotate(Math.toRadians(degrees))
            translate(-face.width / 2.0, -face.height / 2.0)
        }
        with(image.createGraphics()) {
            setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BILINEAR)
            setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON)
            color = TABLE
            fillRect(0, 0, width, height)
            drawImage(face, place, null)
            composite = AlphaComposite.getInstance(AlphaComposite.SRC_OVER, 1 - light)
            color = Color.BLACK
            fillRect(0, 0, width, height)
            dispose()
        }
        val corners = listOf(0 to 0, face.width to 0, face.width to face.height, 0 to face.height).map { (x, y) ->
            place.transform(Point2D.Double(x.toDouble(), y.toDouble()), null)
        }
        return frame(image) to corners
    }

    /** A table with no card on it. */
    fun emptyTable(): Frame {
        val image = BufferedImage(540, 720, BufferedImage.TYPE_INT_ARGB)
        with(image.createGraphics()) {
            color = TABLE
            fillRect(0, 0, image.width, image.height)
            dispose()
        }
        return frame(image)
    }

    fun frame(image: BufferedImage): Frame {
        val rgba = ByteArray(image.width * image.height * 4)
        for (at in 0 until image.width * image.height) {
            val pixel = image.getRGB(at % image.width, at / image.width)
            for ((channel, shift) in listOf(16, 8, 0, 24).withIndex()) {
                rgba[at * 4 + channel] = (pixel shr shift).toByte()
            }
        }
        return Frame(image.width, image.height, rgba)
    }

    /** A card's face fingerprinted as an index holds it: the whole picture is the card. */
    fun fingerprint(product: Product): String {
        val face = frame(face(product.art, footer(product)))
        val reading = fingerprintCard(CARD_METHOD, face.card(face.corners))
        return checkNotNull(reading.fingerprint) { reading.problems }
    }

    fun footer(product: Product) = "${product.printing.cardId} ${product.printing.edition?.take(1)?.uppercase()}"

    fun photograph(product: Product, degrees: Double = 3.0) = photograph(face(product.art, footer(product)), degrees).first
}

class CardFinderTest {
    @Test
    fun `a card on a table is found at its corners, however it is turned`() {
        for (degrees in listOf(0.0, 3.0, -12.0, 30.0)) {
            val (frame, truth) = DrawnCard.photograph(DrawnCard.face("TST001"), degrees)
            val found = assertNotNull(CardFinder.find(frame), "turned $degrees°")
            for (corner in truth) {
                val nearest = found.minOf { hypot(it.x - corner.x, it.y - corner.y) }
                // Within 2% of the card's width, which the core's fingerprint tolerates.
                assertTrue(nearest < 0.02 * 330, "turned $degrees°: a corner is $nearest pixels off")
            }
        }
    }

    @Test
    fun `a table with no card on it has no outline`() {
        assertNull(CardFinder.find(DrawnCard.emptyTable()))
    }
}

/** The named test set read from drawn photographs by the core's portable fingerprint, as the iPhone reads it. */
class PortableRecognitionTest {
    private val index = index("fab", TestSet.distinct + TestSet.alpha + TestSet.unlimited, method = CARD_METHOD, fingerprint = DrawnCard::fingerprint)

    @Test
    fun `each card with art of its own is identified without a question`() {
        for (card in TestSet.distinct) {
            val verdict = index.verdict(DrawnCard.photograph(card), listOf(card.printing.name, "${card.printing.cardId} · C"))
            assertEquals(card.id, assertIs<Verdict.Accepted>(verdict).candidate.productId)
        }
    }

    @Test
    fun `a card in two editions with the same art is asked about with both editions offered`() {
        val verdict = assertIs<Verdict.Asked>(index.verdict(DrawnCard.photograph(TestSet.alpha), listOf("TST004 A")))
        assertEquals(setOf(TestSet.alpha.id, TestSet.unlimited.id), verdict.candidates.map { it.productId }.toSet())
        assertEquals(Doubt.LOOK_ALIKE, verdict.doubt)
    }

    @Test
    fun `a card outside the index is refused`() {
        assertIs<Verdict.Refused>(index.verdict(DrawnCard.photograph(TestSet.stranger), listOf("ZZZ999")))
    }

    @Test
    fun `a card turned by a third of a right angle is still identified`() {
        val card = TestSet.distinct[1]
        val verdict = index.verdict(DrawnCard.photograph(card, degrees = 30.0), emptyList())
        assertEquals(card.id, assertIs<Verdict.Accepted>(verdict).candidate.productId)
    }

    @Test
    fun `a picture's file is refused by an index that reads pixels`() {
        assertIs<ScanError>(runCatching { index.verdict(picture("TST001"), emptyList()) }.exceptionOrNull())
    }
}
