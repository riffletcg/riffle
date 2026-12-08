package com.riffletcg.riffle.scan

import java.io.File
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import uniffi.riffle_core.collectionCsv
import uniffi.riffle_core.isSamePrinting
import uniffi.riffle_core_api.Decision
import uniffi.riffle_core_api.Holding
import uniffi.riffle_core_api.Money
import uniffi.riffle_core_api.NewScan
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.ProductPrinting

/** A catalog of the test set's products, as an index's printings file names them. */
private fun catalog(products: List<Product>, game: String = "fab") = Catalog(game, "test", products.map { ProductPrinting(it.id, it.item, it.printing) })

/** The header of Riffle's own `collection.csv`. */
private const val COLLECTION = "lot_id,game,card_id,name,set_code,edition,collector_number,art_variation,pitch,frame,border,promo,finish,language,condition,quantity,first_saved,last_changed"

/** A Moxfield file's header, whose purchase prices name no currency. */
private const val MOXFIELD = "Count,Tradelist Count,Name,Edition,Condition,Language,Foil,Tags,Last Modified,Collector Number,Alter,Proxy,Purchase Price"

/** Magic's test set and two cards of one name, which a row by that name alone fits both of. */
private val twins = listOf("a", "b").map { Product("twin-$it", Printing(game = "mtg", name = "Twin Bolt", setCode = "TW${it.uppercase()}", collectorNumber = "1", language = "en"), "twin-$it", item = "twin-bolt-$it") }

private fun saved() = SavedCards(File(emptyFolder(), "saved.db").path, SPACE)

/** `collection.csv` as the core writes it from a phone that scanned two copies of one printing and one of another. */
private fun exported(): String {
    val phone = saved()
    for (product in listOf(TestSet.alpha, TestSet.alpha, TestSet.distinct[1])) {
        phone.record(NewScan(Decision.ACCEPTED, Holding(product.printing, "normal", null), 0.97, PLATFORM_METHOD))
    }
    return collectionCsv(phone.saved().lots).text
}

/** The import's steps are the core's, and are tested once, in Rust; these check that the phone hands it the index's printings as a release, with the currency a person names, and reads back what it kept. */
class ImportTest {
    @Test
    fun `a collection file from one phone imports on another, and the same file again is refused with the core's code`() {
        val text = exported()
        val saved = saved()
        catalog(TestSet.distinct + TestSet.alpha + TestSet.unlimited).use { every ->
            val preview = saved.preview(text, null, every)
            assertEquals(listOf("collection_csv", 2, 3u, false), listOf(preview.layout, preview.count(ImportStatus.MATCHED), preview.copies, preview.asksCurrency))
            assertTrue(saved.imports().isEmpty())
            val imported = saved.importFile(text, "collection.csv", null, every)
            assertEquals(2u to 3u, imported.matched to imported.copies)
            assertEquals(
                setOf(TestSet.alpha.printing to 2u, TestSet.distinct[1].printing to 1u),
                saved.saved().lots.map { it.holding.printing to it.quantity }.toSet(),
            )
            val kept = saved.imports().single()
            assertEquals(listOf("collection.csv", "collection_csv", 2, false), listOf(kept.fileName, kept.layout, kept.count(ImportStatus.MATCHED), kept.canRerun))
            val again = assertFailsWith<SavedCardsError> { saved.importFile(text, null, null, every) }
            assertEquals("collection.import_exists", again.problem.code)
            assertEquals(3u, saved.undo(kept.id).copies)
            assertTrue(saved.saved().lots.isEmpty())
            assertNotNull(saved.imports().single().undoneAt)
        }
    }

    @Test
    fun `a row the index lacked matches when the import is run again against an index that holds it`() {
        val text = exported()
        val saved = saved()
        val imported = catalog(listOf(TestSet.alpha)).use { saved.importFile(text, null, null, it) }
        assertEquals(1u to 1u, imported.matched to imported.unmatched)
        val kept = saved.imports().single()
        assertTrue(kept.canRerun)
        val rerun = catalog(listOf(TestSet.alpha, TestSet.distinct[1])).use { saved.rerun(kept.id, it) }
        assertEquals(Triple(2u, 0u, 1u), Triple(rerun.matched, rerun.unmatched, rerun.copies))
        assertTrue(TestSet.distinct[1].printing in saved.saved().lots.map { it.holding.printing })
    }

    @Test
    fun `a Moxfield file's prices are a cost for each copy only in the currency the person names`() {
        val text = "$MOXFIELD\n2,0,Ponder,mh3,Near Mint,English,,,2026-11-01,45,False,False,1.50\n"
        val database = File(emptyFolder(), "saved.db").path
        val saved = SavedCards(database, SPACE, Clock.fixed(Instant.parse("2026-12-01T12:00:00Z"), ZoneOffset.UTC))
        catalog(listOf(MagicSet.english, MagicSet.japanese, MagicSet.other), game = "mtg").use { magic ->
            val unnamed = saved.preview(text, null, magic)
            assertEquals("moxfield" to true, unnamed.layout to unnamed.asksCurrency)
            assertEquals(false, saved.preview(text, "USD", magic).asksCurrency)
            saved.importFile(text, "moxfield.csv", "USD", magic)
        }
        // Sold the next day: the core orders one day's transactions by their ids, not by when they were recorded.
        val later = SavedCards(database, SPACE, Clock.fixed(Instant.parse("2026-12-02T12:00:00Z"), ZoneOffset.UTC))
        later.count(later.saved().lots.single(), -1, Money("4", "USD"))
        val sold = later.gains().lots.single()
        assertEquals(Money("1.5", "USD") to MagicSet.other.printing, sold.cost to sold.holding?.printing)
    }

    @Test
    fun `a row whose name fits several cards waits for the person to choose one, and its copies come with the import`() {
        val text = "$MOXFIELD\n3,0,Twin Bolt,twx,Near Mint,English,,,2026-11-01,9,False,False,\n"
        val saved = saved()
        catalog(twins, game = "mtg").use { both ->
            assertEquals(1, saved.importFile(text, null, null, both).count(ImportStatus.AMBIGUOUS))
            val row = saved.imports().single().rows.single()
            assertEquals(listOf("twin-bolt-a", "twin-bolt-b"), row.choices.map { it.itemId }.sorted())
            assertEquals(listOf("twin-a", "twin-b"), both.choices(row).mapNotNull { it.productId }.sorted())
            assertEquals(3u, saved.settle(row, row.choices.first { it.itemId == "twin-bolt-b" }, both).copies)
            val settled = saved.imports().single().rows.single()
            assertEquals(ImportStatus.MATCHED to emptyList(), settled.status to settled.choices)
            val again = assertFailsWith<SavedCardsError> { saved.settle(row, row.choices.first(), both) }
            assertEquals("collection.row_not_waiting", again.problem.code)
        }
        assertEquals(listOf("Twin Bolt 3"), saved.saved().lots.map { "${it.holding.printing.name} ${it.quantity}" })
        assertEquals(3u, saved.undo(saved.imports().single().id).copies)
        assertTrue(saved.saved().lots.isEmpty())
    }

    @Test
    fun `a matched row whose set and number fit several printings is settled to one, then corrected to another`() {
        val (alpha, unlimited) = listOf("alpha", "unlimited").map { edition ->
            val printing = Printing(game = "fab", cardId = "WTR167", name = "Snatch", setCode = "WTR", edition = edition, collectorNumber = "WTR167", pitch = 1u, language = "en")
            Product("WTR167:$edition", printing, "WTR167")
        }
        val first = "0192f3a0-7c1e-7a10-8000-000000000201,fab,WTR167,Snatch,WTR,first,WTR167,,,,,,normal,en,NM,2,2026-11-20T10:00:00-05:00,2026-11-20T10:00:00-05:00"
        val saved = saved()
        val held = { saved.saved().lots.map { Triple(it.holding.printing.edition, it.holding.printing.pitch, it.quantity) } }
        catalog(listOf(alpha, unlimited)).use { both ->
            assertEquals(1u, saved.importFile("$COLLECTION\n$first\n", "collection.csv", null, both).matched)
            val row = saved.imports().single().rows.single()
            assertEquals(listOf(alpha.id, unlimited.id), both.choices(row).mapNotNull { it.productId }.sorted())
            assertEquals(0u, saved.settle(row, row.choices.first { it.productId == alpha.id }, both).copies)
            assertEquals(listOf(Triple("alpha", 1u, 2u)), held())
            val settled = saved.imports().single().rows.single()
            assertEquals(listOf(unlimited.id), settled.choices.map { it.productId })
            saved.settle(settled, settled.choices.single(), both)
        }
        assertEquals(listOf(Triple("unlimited", 1u, 2u)), held())
        assertEquals(2u, saved.undo(saved.imports().single().id).copies)
        assertTrue(saved.saved().lots.isEmpty())
    }

    @Test
    fun `a copy an import added is corrected like a scanned one, and the import is then not undone, with the core's reason`() {
        val text = exported()
        val session = ScanSession(saved(), TestSet.index())
        assertNotNull(session.importFile(text, "collection.csv", null))
        val kept = session.state.value.imports.single()
        val lot = session.state.value.lots.first { it.quantity == 2u }
        assertNull(lot.newestScan)
        session.removeCopy(lot)
        assertEquals(listOf(1u, 1u), session.state.value.lots.map { it.quantity })
        assertNull(session.undo(kept))
        val problem = assertIs<SessionProblem.ImportNotChanged>(session.state.value.problem)
        assertEquals("sync.not_enough", problem.problem?.code)
        assertEquals(2, session.state.value.lots.size)
    }

    @Test
    fun `a Magic printing keeps its frame, border, and promo, which never tell it from one typed without them`() {
        val row = """{"printing":{"game":"mtg","name":"Sol Ring","set_code":"C21","collector_number":"263","language":"en","frame":"2015","border":"black","promo":true},"finish":"normal"}"""
        val framed = assertNotNull(record(row)?.holding()).printing
        assertEquals(Triple("2015", "black", true), Triple(framed.frame, framed.border, framed.promo))
        val typed = framed.copy(frame = null, border = null, promo = null)
        assertTrue(isSamePrinting(framed, typed) && framed != typed)
        assertTrue(!isSamePrinting(framed, typed.copy(collectorNumber = "264")))
    }
}
