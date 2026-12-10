import Foundation
import Testing

import struct RiffleCore.Money
import struct RiffleCore.NewScan
import struct RiffleCore.Printing
import struct RiffleCore.ProductPrinting
import class RiffleCore.SearchIndex
import func RiffleCore.collectionCsv
import func RiffleCore.isSamePrinting
import func RiffleCore.message

@testable import ScanCore

/// The core's search index of printings, as an index's printings file names them, each of the
/// card its name names.
private func catalog(_ printings: [Printing], game: String = "fab") -> SearchIndex {
    SearchIndex.fromPrintings(
        game: game, release: "test",
        printings: printings.map { ProductPrinting(productId: $0.productID, itemId: $0.name, printing: $0) })
}

/// The import's steps are the core's, and are tested once, in Rust; these check that the store
/// hands it the index's printings as a release, and reads back what it kept.
@Suite("Collection files")
struct ImportTests {
    let clock = TickingClock()

    func store() throws -> Store {
        try Store(in: emptyFolder(), now: clock.now)
    }

    /// `collection.csv` as the core writes it from a phone that scanned two printings.
    func exported() throws -> String {
        let phone = try store()
        for printing in [Cards.alpha, Cards.alpha, Cards.two] {
            try phone.record(NewScan(decision: .accepted, offered: held(printing), score: 0.97, method: "m-v1"))
        }
        return collectionCsv(lots: try phone.saved().lots).text
    }

    @Test("A collection.csv from one phone imports on another, and the same file again is refused in the core's words")
    func roundTrip() throws {
        let text = try exported()
        let every = catalog([Cards.alpha, Cards.first, Cards.two])
        let store = try store()
        let preview = store.preview(text, currency: nil, against: every)
        #expect((preview.layout, preview.count(.matched), preview.copies) == ("collection_csv", 2, 3))
        #expect(try store.saved().lots.isEmpty)
        let imported = try store.importFile(text, named: "collection.csv", currency: nil, against: every)
        #expect((imported.matched, imported.copies) == (2, 3))
        let lots = try store.saved().lots
        #expect(
            Set(lots.map { "\($0.holding.printing.productID) \($0.quantity)" }) == [
                "\(Cards.alpha.productID) 2", "\(Cards.two.productID) 1",
            ])
        let kept = try #require(try store.imports().first)
        #expect(
            (kept.fileName, kept.layout, kept.count(.matched), kept.canRerun) == (
                "collection.csv", "collection_csv", 2, false
            ))
        #expect(store.preview(text, currency: nil, against: every).problems.map(\.code) == ["collection.import_exists"])
        let again = #expect(throws: StoreError.self) {
            try store.importFile(text, named: nil, currency: nil, against: every)
        }
        let refusal = try #require(again?.problem)
        #expect(
            message(problem: refusal, language: "en")
                == "This file has already been imported. Undo that import before importing it again.")
        #expect(try store.undo(kept.id).copies == 3)
        #expect(try store.saved().lots.isEmpty)
        #expect(try store.imports().first?.undoneAt != nil)
    }

    @Test("A row the index lacked matches when the import is run again against an index that holds it")
    func rerun() throws {
        let text = try exported()
        let store = try store()
        let imported = try store.importFile(text, named: nil, currency: nil, against: catalog([Cards.alpha]))
        #expect((imported.matched, imported.unmatched) == (1, 1))
        let kept = try #require(try store.imports().first)
        #expect(kept.canRerun)
        let rerun = try store.rerun(kept.id, against: catalog([Cards.alpha, Cards.two]))
        #expect((rerun.matched, rerun.unmatched, rerun.copies) == (2, 0, 1))
        #expect(try store.saved().lots.map(\.holding.printing).contains(Cards.two))
    }

    @Test("A row whose name fits several cards waits, and is settled to the one chosen, which an undo takes back")
    func settle() throws {
        let red = Printing(
            game: "fab", cardId: "WTR075", name: "Sink Below", setCode: "WTR", edition: "unlimited",
            collectorNumber: "WTR075", pitch: 1, language: "en")
        var blue = red
        (blue.cardId, blue.collectorNumber, blue.pitch) = ("WTR077", "WTR077", 3)
        let both = SearchIndex.fromPrintings(
            game: "fab", release: "test",
            printings: [
                ProductPrinting(productId: red.productID, itemId: "sink-below-red", printing: red),
                ProductPrinting(productId: blue.productID, itemId: "sink-below-blue", printing: blue),
            ])
        let seller = """
            TCGplayer Id,Product Line,Set Name,Product Name,Title,Number,Rarity,Condition,TCG Market Price,TCG Direct Low,TCG Low Price With Shipping,TCG Low Price,Total Quantity,Add to Quantity,TCG Marketplace Price,Photo URL
            200001,Flesh and Blood TCG,Welcome to Rathe,Sink Below,,,Rare,Near Mint,0.25,,,0.25,2,0,0.30,

            """
        let store = try store()
        #expect(try store.importFile(seller, named: "TCGplayer.csv", currency: nil, against: both).ambiguous == 1)
        let row = try #require(try store.imports().first?.rows.first)
        #expect(Set(row.choices.map(\.itemId)) == ["sink-below-red", "sink-below-blue"])
        let choice = try #require(row.choices.first { $0.itemId == "sink-below-blue" })
        var printed = choice
        printed.productId = blue.productID
        #expect(try store.settle(row, as: printed, against: both).copies == 2)
        #expect(try store.saved().lots.map { "\($0.holding.printing.cardId ?? "") \($0.quantity)" } == ["WTR077 2"])
        let settled = try #require(try store.imports().first?.rows.first)
        #expect(
            (settled.status, settled.choices.isEmpty, settled.holding?.printing.cardId) == (.matched, true, "WTR077"))
        let again = #expect(throws: StoreError.self) { try store.settle(row, as: choice, against: both) }
        #expect(again?.problem.code == "collection.row_not_waiting")
        #expect(try store.undo(settled.importID).copies == 2)
        #expect(try store.saved().lots.isEmpty)
    }

    @Test("A matched row whose set and number fit several printings is settled to one, then corrected to another")
    func correct() throws {
        let alpha = Printing(
            game: "fab", cardId: "WTR167", name: "Snatch", setCode: "WTR", edition: "alpha", collectorNumber: "WTR167",
            pitch: 1, language: "en")
        var unlimited = alpha
        unlimited.edition = "unlimited"
        let both = catalog([alpha, unlimited])
        let first = """
            lot_id,game,card_id,name,set_code,edition,collector_number,art_variation,pitch,frame,border,promo,finish,language,condition,quantity,first_saved,last_changed
            0192f3a0-7c1e-7a10-8000-000000000201,fab,WTR167,Snatch,WTR,first,WTR167,,,,,,normal,en,NM,2,2026-11-20T10:00:00-05:00,2026-11-20T10:00:00-05:00

            """
        let store = try store()
        #expect(try store.importFile(first, named: "collection.csv", currency: nil, against: both).matched == 1)
        let row = try #require(try store.imports().first?.rows.first)
        #expect(Set(row.choices.compactMap(\.productId)) == [alpha.productID, unlimited.productID])
        let held = { try store.saved().lots.map { "\($0.holding.printing.productID) \($0.quantity)" } }
        let toAlpha = try #require(row.choices.first { $0.productId == alpha.productID })
        #expect(try store.settle(row, as: toAlpha, against: both).copies == 0)
        #expect(try held() == ["\(alpha.productID) 2"])
        let settled = try #require(try store.imports().first?.rows.first)
        #expect(settled.choices.compactMap(\.productId) == [unlimited.productID])
        try store.settle(settled, as: settled.choices[0], against: both)
        #expect(try held() == ["\(unlimited.productID) 2"])
        #expect(try store.saved().lots.first?.holding.printing.pitch == 1)
        #expect(try store.undo(settled.importID).copies == 2)
        #expect(try store.saved().lots.isEmpty)
    }

    @Test("A Magic printing keeps its frame, border, and promo, which never tell it from one typed without them")
    func described() {
        let framed = Printing(
            game: "mtg", name: "Sol Ring", setCode: "C21", collectorNumber: "263", language: "en", frame: "2015",
            border: "black", promo: true)
        #expect(StoredPrinting(framed).printing == framed)
        var typed = framed
        (typed.frame, typed.border, typed.promo) = (nil, nil, nil)
        #expect(isSamePrinting(a: framed, b: typed) && framed != typed)
        typed.collectorNumber = "264"
        #expect(!isSamePrinting(a: framed, b: typed))
    }

    @Test("A Moxfield file's prices are each copy's cost only in the currency the person names")
    func currency() throws {
        let sol = Printing(game: "mtg", name: "Sol Ring", setCode: "C21", collectorNumber: "263", language: "en")
        let moxfield = """
            Count,Tradelist Count,Name,Edition,Condition,Language,Foil,Tags,Last Modified,Collector Number,Alter,Proxy,Purchase Price
            2,0,Sol Ring,c21,Near Mint,English,,,2026-11-01 10:00:00.000000,263,False,False,1.50

            """
        let store = try store()
        let index = catalog([sol], game: "mtg")
        let unnamed = store.preview(moxfield, currency: nil, against: index)
        #expect((unnamed.layout, unnamed.asksCurrency) == ("moxfield", true))
        #expect(!store.preview(moxfield, currency: "EUR", against: index).asksCurrency)
        try store.importFile(moxfield, named: "moxfield.csv", currency: "EUR", against: index)
        let lot = try #require(try store.saved().lots.first)
        try store.count(lot, by: -2, paid: Money(amount: "5", currency: "EUR"), on: "2027-01-02")
        let sold = try #require(store.gains().lots.first)
        #expect(
            (sold.cost, sold.gain, sold.holding?.printing) == (
                Money(amount: "3", currency: "EUR"), Money(amount: "2", currency: "EUR"), sol
            ))
    }
}
