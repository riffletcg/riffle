package com.riffletcg.riffle.scan

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertIs

class RecognitionTest {
    private val index = TestSet.index()

    @Test
    fun `each card with art of its own is identified without a question`() {
        for (card in TestSet.distinct) {
            val verdict = index.verdict(picture(card.art), listOf(card.printing.name, "${card.printing.cardId} · C"))
            assertEquals(card.id, assertIs<Verdict.Accepted>(verdict).candidate.productId)
        }
    }

    @Test
    fun `a card in two editions with the same art is asked about with both editions offered`() {
        val verdict = assertIs<Verdict.Asked>(index.verdict(picture("TST004"), listOf("TST004 A")))
        assertEquals(setOf(TestSet.alpha.id, TestSet.unlimited.id), verdict.candidates.map { it.productId }.toSet())
        assertEquals(Doubt.LOOK_ALIKE, verdict.doubt)
    }

    @Test
    fun `a card outside the index is refused`() {
        assertIs<Verdict.Refused>(index.verdict(picture("ZZZ999"), listOf("ZZZ999")))
    }

    @Test
    fun `a picture by a method the core cannot make is refused`() {
        val other = index("fab", TestSet.distinct, method = "vision-featureprint2-int8-1")
        assertFailsWith<ScanError> { other.verdict(picture("TST001"), emptyList()) }
    }

    @Test
    fun `a file that is not an index is refused`() {
        assertFailsWith<ScanError> { RecognitionIndex("not an index".toByteArray(), "{}") }
    }

    @Test
    fun `a product the printings file does not hold is reported, not guessed`() {
        val bare = RecognitionIndex(indexFile("fab", TestSet.distinct), "{}")
        assertFailsWith<ScanError> { bare.verdict(picture("TST001"), emptyList()) }
    }

    @Test
    fun `a printings file the core cannot read is refused`() {
        assertFailsWith<ScanError> { RecognitionIndex(indexFile("fab", TestSet.distinct), "not a printings file") }
    }

    @Test
    fun `each printing takes the index's game from the printings file, which names none`() {
        assertEquals(TestSet.distinct.associate { it.id to it.printing }, index("fab", TestSet.distinct).printings)
        assertEquals(setOf("mtg"), MagicSet.index().printings.values.map { it.game }.toSet())
    }
}

class MagicTest {
    private val index = MagicSet.index()

    @Test
    fun `a Magic card is decided by the same flow, its set and number read from its footer`() {
        val verdict = index.verdict(picture("ponder-art"), listOf("Ponder", "0045/0303 C", "MH3 • EN"))
        assertEquals(MagicSet.other.id, assertIs<Verdict.Accepted>(verdict).candidate.productId)
    }

    @Test
    fun `the printed language tells a Japanese card from its English twin`() {
        val japanese = index.verdict(picture("bolt-art"), listOf("0123/0303 C", "MH3 • JP"))
        assertEquals(MagicSet.japanese.id, assertIs<Verdict.Accepted>(japanese).candidate.productId)
        val english = index.verdict(picture("bolt-art"), listOf("0123/0303 C", "MH3 • EN"))
        assertEquals(MagicSet.english.id, assertIs<Verdict.Accepted>(english).candidate.productId)
    }

    @Test
    fun `with no language legible the two languages are asked about`() {
        val verdict = assertIs<Verdict.Asked>(index.verdict(picture("bolt-art"), listOf("0123/0303 C")))
        assertEquals(setOf(MagicSet.english.id, MagicSet.japanese.id), verdict.candidates.map { it.productId }.toSet())
    }
}
