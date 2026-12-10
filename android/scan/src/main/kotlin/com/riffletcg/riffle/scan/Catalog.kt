package com.riffletcg.riffle.scan

import uniffi.riffle_core.SearchIndex
import uniffi.riffle_core_api.Alternative
import uniffi.riffle_core_api.Printing
import uniffi.riffle_core_api.ProductPrinting

/**
 * The printings of the recognition index in use, as the release a collection file is matched
 * against and a person searches on the phone.
 *
 * The index's printings file is the only catalog the phone holds. The core makes a release's
 * search tables of its printings, each under the item the file names, and builds its search index
 * of them once for each recognition index; the catalog keeps it while that index is in use, and is
 * closed with it, which frees the core's copy.
 */
class Catalog(val game: String, val release: String?, printings: List<ProductPrinting>) : AutoCloseable {
    /** Every printing, by its product id. */
    val printings: Map<String, Printing> = printings.associate { it.productId to it.printing }

    /** Each printing's card, by its product id. */
    private val items: Map<String, String> = printings.associate { it.productId to it.itemId }

    /** The core's search index of the printings, which also matches and imports collection files. */
    internal val index = SearchIndex.fromPrintings(game, release, printings)

    /**
     * What a person may settle an import's row to: each card its name fits, as each printing of the
     * card the catalog holds, or as the card alone where the row names its printing or the catalog
     * holds none; or each other printing its set and number fit.
     */
    fun choices(row: ImportRow): List<Alternative> = row.choices.flatMap { card ->
        val printed = items.filterValues { card.productId == null && it == card.itemId }.keys.sorted()
        if (printed.isEmpty()) listOf(card) else printed.map { Alternative(card.itemId, card.name, it) }
    }

    /**
     * The printings a search in Riffle's search language matches, such as a name or `set:WTR`,
     * by name, with their product ids; every printing for no search, and none for a search the
     * core cannot read.
     */
    fun search(text: String): List<Pair<String, Printing>> {
        val ids = if (text.isBlank()) printings.keys else index.search(text).let { if (it.errors.isEmpty()) it.ids else emptyList() }
        return ids.mapNotNull { id -> printings[id]?.let { id to it } }.sortedBy { it.second.name }
    }

    override fun close() = index.close()
}
