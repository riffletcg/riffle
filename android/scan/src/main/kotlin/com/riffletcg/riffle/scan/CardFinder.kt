package com.riffletcg.riffle.scan

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import uniffi.riffle_core_api.CardPicture
import uniffi.riffle_core_api.Corner

/**
 * A picture's pixels: red, green, blue, and alpha, one byte each, a row at a time from the top
 * with nothing between rows. An Android bitmap in `ARGB_8888` copies out in this order.
 */
class Frame(val width: Int, val height: Int, val rgba: ByteArray) {
    init {
        require(width > 0 && height > 0 && rgba.size.toLong() == width.toLong() * height * 4) {
            "A frame of $width by $height pixels holds ${width.toLong() * height * 4} bytes, not ${rgba.size}."
        }
    }

    /** The frame's own corners, for a card that fills it. */
    val corners: List<Corner>
        get() = listOf(Corner(0.0, 0.0), Corner(width.toDouble(), 0.0), Corner(width.toDouble(), height.toDouble()), Corner(0.0, height.toDouble()))

    /** The frame with the corners of the card in it, as the core fingerprints a card. */
    fun card(corners: List<Corner>) = CardPicture(width.toUInt(), height.toUInt(), rgba, corners)

    /** The luminance of a pixel by the weights of ITU-R BT.601, from 0 to 255. */
    internal fun luminance(column: Int, row: Int): Int {
        val at = (row * width + column) * 4
        val (red, green, blue) = Triple(rgba[at].toInt() and 0xff, rgba[at + 1].toInt() and 0xff, rgba[at + 2].toInt() and 0xff)
        return (299 * red + 587 * green + 114 * blue) / 1000
    }
}

/**
 * Finds a card's outline in a frame, for the core to flatten and fingerprint by `card-dct256-1`.
 *
 * It needs nothing but the frame's pixels, so it runs the same on a phone and in the JVM tests,
 * and it adds no library to the app. ML Kit was the other choice and fits worse: its object
 * detector gives an upright box, not the four corners a tilted card needs, and its document
 * scanner is a screen of its own from Google Play services, not a step in a camera's frames.
 *
 * The frame is shrunk, its edges are found by their contrast, and each connected run of edges is
 * wrapped in its convex hull. The largest four-sided shape inside a hull is the card's outline
 * when it is shaped like a card, its sides lie on edges, and it fills most of the hull. A card on
 * a plain surface of another tone is found; one on a busy pattern, or touching another card, may
 * not be, and the whole frame is then read as the card.
 */
object CardFinder {
    /** The longest side of the shrunk frame the edges are found in. */
    private const val SIDE = 400

    /** The least contrast between neighbouring pixels that is an edge, out of 255. */
    private const val LEAST_CONTRAST = 12

    /** A playing card is 63 by 88 millimetres, so its short side is 0.72 of its long side. The range leaves room for a card seen at an angle. */
    private const val NARROWEST = 0.55
    private const val WIDEST = 0.9

    /** The card's short side as a share of the frame's short side, at least. */
    private const val SMALLEST = 0.2

    /** The share of the card's outline that must lie on edges, and of each side. */
    private const val ON_EDGES = 0.75
    private const val EACH_SIDE_ON_EDGES = 0.5

    /** The share of its hull the outline must fill. */
    private const val FILLS_HULL = 0.9

    /** The four corners of the card in a frame, in the frame's pixels and in no set order, or null when no card's outline is found. */
    fun find(frame: Frame): List<Corner>? {
        val scale = ceil(max(frame.width, frame.height).toDouble() / SIDE).toInt()
        val shrunk = Shrunk(frame, scale)
        val edges = shrunk.edges()
        val outlines = components(edges, shrunk.width, shrunk.height).mapNotNull { outline(it, edges, shrunk) }
        val best = outlines.maxByOrNull { area(it) } ?: return null
        return best.map { Corner((it.x + 0.5) * scale, (it.y + 0.5) * scale) }
    }

    private data class Point(val x: Int, val y: Int)

    /** The frame's luminance in blocks of `scale` by `scale` pixels, each their mean. */
    private class Shrunk(frame: Frame, scale: Int) {
        val width = frame.width / scale
        val height = frame.height / scale
        val luminance = IntArray(width * height) { at ->
            val (column, row) = (at % width) * scale to (at / width) * scale
            var sum = 0
            for (down in 0 until scale) {
                for (across in 0 until scale) {
                    sum += frame.luminance(column + across, row + down)
                }
            }
            sum / (scale * scale)
        }

        /**
         * Which pixels are edges: where the Sobel gradient's size reaches the threshold that best
         * splits the frame's gradients in two (Otsu, 1979), and never below the least contrast.
         */
        fun edges(): BooleanArray {
            val gradient = IntArray(width * height)
            for (row in 1 until height - 1) {
                for (column in 1 until width - 1) {
                    val at = { x: Int, y: Int -> luminance[(row + y) * width + column + x] }
                    val across = at(1, -1) + 2 * at(1, 0) + at(1, 1) - at(-1, -1) - 2 * at(-1, 0) - at(-1, 1)
                    val down = at(-1, 1) + 2 * at(0, 1) + at(1, 1) - at(-1, -1) - 2 * at(0, -1) - at(1, -1)
                    gradient[row * width + column] = abs(across) + abs(down)
                }
            }
            // A step of a given contrast gives a Sobel gradient four times as large.
            val threshold = max(4 * LEAST_CONTRAST, otsu(gradient))
            return BooleanArray(gradient.size) { gradient[it] >= threshold }
        }
    }

    private fun otsu(values: IntArray): Int {
        val counts = IntArray((values.maxOrNull() ?: 0) + 1)
        values.forEach { counts[it]++ }
        val total = values.size.toDouble()
        val sum = counts.indices.sumOf { it.toDouble() * counts[it] }
        var below = 0.0
        var belowSum = 0.0
        var best = -1.0
        var threshold = 0
        for (value in counts.indices) {
            below += counts[value]
            belowSum += value.toDouble() * counts[value]
            val above = total - below
            if (below > 0 && above > 0) {
                val difference = belowSum / below - (sum - belowSum) / above
                val between = below * above * difference * difference
                if (between > best) {
                    best = between
                    threshold = value + 1
                }
            }
        }
        return threshold
    }

    /** Each run of edge pixels joined by their sides or corners, as its points. */
    private fun components(edges: BooleanArray, width: Int, height: Int): List<List<Point>> {
        val seen = BooleanArray(edges.size)
        val found = mutableListOf<List<Point>>()
        val waiting = ArrayDeque<Int>()
        for (start in edges.indices) {
            if (edges[start] && !seen[start]) {
                val points = mutableListOf<Point>()
                seen[start] = true
                waiting.addLast(start)
                while (waiting.isNotEmpty()) {
                    val at = waiting.removeLast()
                    val (column, row) = at % width to at / width
                    points += Point(column, row)
                    for (y in max(row - 1, 0)..min(row + 1, height - 1)) {
                        for (x in max(column - 1, 0)..min(column + 1, width - 1)) {
                            val near = y * width + x
                            if (edges[near] && !seen[near]) {
                                seen[near] = true
                                waiting.addLast(near)
                            }
                        }
                    }
                }
                found += points
            }
        }
        return found
    }

    /** The card's outline in a run of edges, its corners in turn, or null when the run is not a card's. The core finds which corner is which. */
    private fun outline(points: List<Point>, edges: BooleanArray, shrunk: Shrunk): List<Point>? {
        val shortest = SMALLEST * min(shrunk.width, shrunk.height)
        if (points.size < 4 * shortest) {
            return null
        }
        val hull = hull(points)
        val quad = largestQuad(hull) ?: return null
        val sides = (0 until 4).map { distance(quad[it], quad[(it + 1) % 4]) }
        val (one, other) = (sides[0] + sides[2]) / 2 to (sides[1] + sides[3]) / 2
        val shape = min(one, other) / max(one, other)
        val shaped = shape in NARROWEST..WIDEST && min(one, other) >= shortest
        val filled = area(quad) >= FILLS_HULL * area(hull)
        return quad.takeIf { shaped && filled && onEdges(it, edges, shrunk.width, shrunk.height) }
    }

    /** The convex hull of the points, clockwise in a picture whose y runs down (Andrew's monotone chain). */
    private fun hull(points: List<Point>): List<Point> {
        val sorted = points.sortedWith(compareBy({ it.x }, { it.y }))
        fun half(points: List<Point>): List<Point> {
            val chain = mutableListOf<Point>()
            for (point in points) {
                while (chain.size >= 2 && cross(chain[chain.size - 2], chain.last(), point) <= 0) {
                    chain.removeAt(chain.size - 1)
                }
                chain += point
            }
            return chain.dropLast(1)
        }
        return half(sorted) + half(sorted.asReversed())
    }

    /**
     * The four points of a convex polygon that enclose the most area. For each first corner and
     * each third, the best second and fourth only move forward as the third does, so the search
     * takes time in the square of the hull's size.
     */
    private fun largestQuad(hull: List<Point>): List<Point>? {
        val count = hull.size
        if (count < 4) {
            return null
        }
        val at = { index: Int -> hull[index % count] }
        val triangle = { a: Int, b: Int, c: Int -> abs(cross(at(a), at(b), at(c))) }
        var best: List<Int>? = null
        var bestArea = 0L
        for (first in 0 until count) {
            var second = first + 1
            var fourth = first + 3
            for (third in first + 2 until first + count - 1) {
                while (second + 1 < third && triangle(first, second + 1, third) >= triangle(first, second, third)) {
                    second++
                }
                fourth = max(fourth, third + 1)
                while (fourth + 1 < first + count && triangle(third, fourth + 1, first) >= triangle(third, fourth, first)) {
                    fourth++
                }
                val area = triangle(first, second, third) + triangle(third, fourth, first)
                if (area > bestArea) {
                    bestArea = area
                    best = listOf(first, second, third, fourth)
                }
            }
        }
        return best?.map(at)
    }

    /** Whether the outline's sides lie on edges: points along each, each within two pixels of an edge. */
    private fun onEdges(quad: List<Point>, edges: BooleanArray, width: Int, height: Int): Boolean {
        val steps = 32
        val sides = (0 until 4).map { side ->
            val (from, to) = quad[side] to quad[(side + 1) % 4]
            (0 until steps).count { step ->
                val share = (step + 0.5) / steps
                val x = (from.x + (to.x - from.x) * share).toInt()
                val y = (from.y + (to.y - from.y) * share).toInt()
                (max(y - 2, 0)..min(y + 2, height - 1)).any { row ->
                    (max(x - 2, 0)..min(x + 2, width - 1)).any { column -> edges[row * width + column] }
                }
            }
        }
        return sides.all { it >= EACH_SIDE_ON_EDGES * steps } && sides.sum() >= ON_EDGES * 4 * steps
    }

    private fun cross(origin: Point, one: Point, other: Point): Long =
        (one.x - origin.x).toLong() * (other.y - origin.y) - (one.y - origin.y).toLong() * (other.x - origin.x)

    private fun distance(one: Point, other: Point) = hypot((other.x - one.x).toDouble(), (other.y - one.y).toDouble())

    /** Twice the area of a polygon, by the shoelace formula; only compared, so never halved. */
    private fun area(polygon: List<Point>): Long =
        abs(polygon.indices.sumOf { cross(Point(0, 0), polygon[it], polygon[(it + 1) % polygon.size]) })
}
