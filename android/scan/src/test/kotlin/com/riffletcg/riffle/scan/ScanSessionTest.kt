package com.riffletcg.riffle.scan

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

class ScanSessionTest {
    private val database = File(emptyFolder(), "saved.db").path

    private fun session() = ScanSession(SavedCards(database, SPACE), TestSet.index())

    private fun ScanSession.show(card: Product) = scan(picture(card.art), listOf(card.printing.name, "${card.printing.cardId}"))

    @Test
    fun `the named test set - three cards saved unprompted, one asked about, one refused, and all still there when reopened`() {
        val session = session()
        for (card in TestSet.distinct) {
            session.show(card)
            assertEquals(ScanSession.Moment.Saved(Holding(card.id, "normal", null)), session.state.value.moment)
        }
        session.show(TestSet.unlimited)
        val question = assertIs<ScanSession.Moment.Question>(session.state.value.moment)
        assertEquals(3, session.state.value.lots.size)
        session.answer(question.alternatives.single { it.productId == TestSet.unlimited.id }.productId)
        session.show(TestSet.stranger)
        assertIs<ScanSession.Moment.Refused>(session.state.value.moment)
        assertEquals(listOf("accepted", "accepted", "accepted", "asked", "refused"), session.state.value.scans.map { it.decision })
        assertEquals((TestSet.distinct + TestSet.unlimited).map { it.id }, session.state.value.lots.map { it.holding.productId })

        val reopened = session()
        assertEquals(session.state.value.lots, reopened.state.value.lots)
        assertEquals(session.state.value.scans, reopened.state.value.scans)
    }

    @Test
    fun `no copy is saved for a card asked about until a printing is chosen`() {
        val session = session()
        session.show(TestSet.alpha)
        assertTrue(session.state.value.lots.isEmpty())
        session.skip()
        assertTrue(session.state.value.lots.isEmpty())
        assertEquals(listOf("asked"), session.state.value.scans.map { it.decision })
    }

    @Test
    fun `while a question is open, the pictures that follow are ignored`() {
        val session = session()
        session.show(TestSet.alpha)
        session.show(TestSet.distinct[0])
        assertEquals(1, session.state.value.scans.size)
    }

    @Test
    fun `each picture of the same card counts one more copy, in the session's finish and condition`() {
        val session = session()
        session.setFinish("cold-foil")
        session.setCondition(Condition.LIGHTLY_PLAYED)
        repeat(3) { session.show(TestSet.distinct[0]) }
        val lot = session.state.value.lots.single()
        assertEquals(Holding(TestSet.distinct[0].id, "cold-foil", Condition.LIGHTLY_PLAYED) to 3L, lot.holding to lot.quantity)
    }

    @Test
    fun `a saved copy is corrected to another printing, and the scan screen follows it`() {
        val session = session()
        session.show(TestSet.distinct[0])
        val lot = session.state.value.lots.single()
        val other = Holding(TestSet.distinct[1].id, "normal", null)
        session.correct(lot, other)
        assertEquals(listOf(other), session.state.value.lots.map { it.holding })
        assertEquals(ScanSession.Moment.Saved(other), session.state.value.moment)
    }

    @Test
    fun `the printings offered for a correction share the card id or the name`() {
        assertEquals(listOf(TestSet.unlimited.id), session().alternatives(TestSet.alpha.id))
    }

    @Test
    fun `an index this build cannot fingerprint for says so, and saves nothing`() {
        val session = ScanSession(SavedCards(database, SPACE), index("fab", TestSet.distinct, method = "vision-featureprint2-int8-1"))
        session.show(TestSet.distinct[0])
        assertNotNull(session.state.value.problem)
        assertTrue(session.state.value.scans.isEmpty())
    }
}
