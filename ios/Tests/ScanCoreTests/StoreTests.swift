import Foundation
import ScanCore
import Testing

import struct RiffleCore.Operation
import func RiffleCore.syncApply
import func RiffleCore.syncApplyAll
import func RiffleCore.syncRows
import func RiffleCore.syncStatus

@Suite("The store on the phone")
struct StoreTests {
    let folder = emptyFolder()
    let clock = TickingClock()

    var database: String { folder.appendingPathComponent("saved.db").path }

    func open() throws -> Store {
        try Store(in: folder, now: clock.now)
    }

    @Test("An accepted scan is saved as the printing offered, in a lot of one")
    func acceptedIsSaved() throws {
        let store = try open()
        let scan = try store.record(.accepted, offered: Holding(Cards.alpha), score: 0.97, method: "m-v1")
        let lots = try store.lots()
        #expect(lots.map(\.holding) == [Holding(Cards.alpha)])
        #expect(lots.map(\.quantity) == [1])
        #expect(try store.scans().map(\.lotID) == [lots[0].id])
        #expect(try store.scans().map(\.id) == [scan])
    }

    @Test("A scan asked about or refused saves nothing until a person places it")
    func nothingSavedWithoutAPerson() throws {
        let store = try open()
        let asked = try store.record(.asked, offered: Holding(Cards.alpha), score: 0.61, method: "m-v1")
        try store.record(.refused, score: 0.12, method: "m-v1")
        #expect(try store.lots().isEmpty)
        #expect(try store.scans().allSatisfy { $0.saved == nil && $0.lotID == nil })
        try store.place(asked, as: Holding(Cards.first))
        #expect(try store.lots().map(\.holding) == [Holding(Cards.first)])
    }

    @Test("The scanner cannot accept a card without naming a printing")
    func acceptedNeedsAPrinting() throws {
        let store = try open()
        #expect(throws: StoreError.acceptedWithoutPrinting) {
            try store.record(.accepted, method: "m-v1")
        }
        #expect(try store.scans().isEmpty)
    }

    @Test("Copies alike in every column merge into one lot, which keeps its id and first time")
    func merging() throws {
        let store = try open()
        try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        let before = try #require(try store.lots().first)
        try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        let after = try #require(try store.lots().first)
        #expect(try store.lots().count == 1)
        #expect(after.quantity == 2)
        #expect(after.id == before.id)
        #expect(after.firstSaved == before.firstSaved)
        #expect(after.lastChanged.milliseconds > before.lastChanged.milliseconds)
    }

    @Test(
        "Copies that differ in any one column stay in lots of their own",
        arguments: [
            Holding(Cards.first),
            Holding(Cards.alpha, finish: .rainbowFoil),
            Holding(Cards.alpha, condition: .lightlyPlayed),
            Holding(
                Printing(
                    cardID: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "alpha",
                    collectorNumber: "001", artVariation: "extended-art")),
            Holding(
                Printing(
                    cardID: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "alpha",
                    collectorNumber: "001", pitch: 1)),
            Holding(
                Printing(
                    cardID: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "alpha",
                    collectorNumber: "001", language: "fr")),
            Holding(Printing(cardID: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "alpha")),
        ])
    func notMerging(other: Holding) throws {
        let store = try open()
        try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        try store.record(.accepted, offered: other, method: "m-v1")
        #expect(try store.lots().map(\.holding) == [Holding(Cards.alpha), other])
    }

    @Test("After the app is closed and reopened, every lot and scan is still there")
    func survivesReopening() throws {
        var store: Store? = try open()
        try store?.record(.accepted, offered: Holding(Cards.alpha), score: 0.97, method: "m-v1")
        try store?.record(.accepted, offered: Holding(Cards.alpha), score: 0.95, method: "m-v1")
        let asked = try #require(try store?.record(.asked, offered: Holding(Cards.two), score: 0.61, method: "m-v1"))
        try store?.place(asked, as: Holding(Cards.two, finish: .rainbowFoil))
        try store?.record(.refused, score: 0.12, method: "m-v1")
        let lots = try store?.lots()
        let scans = try store?.scans()
        store = nil
        let reopened = try open()
        #expect(try reopened.lots() == lots)
        #expect(try reopened.scans() == scans)
        #expect(lots?.map(\.quantity) == [2, 1])
        #expect(scans?.count == 4)
    }

    @Test("Correcting a copy's printing moves that one copy to the right lot")
    func correctingThePrinting() throws {
        let store = try open()
        try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        let wrong = try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        try store.place(wrong, as: Holding(Cards.first))
        #expect(try store.lots().map(\.holding) == [Holding(Cards.alpha), Holding(Cards.first)])
        #expect(try store.lots().map(\.quantity) == [1, 1])
        let scan = try #require(try store.scans().last)
        #expect(scan.decision == .accepted)
        #expect(scan.offered == Holding(Cards.alpha))
        #expect(scan.saved == Holding(Cards.first))
        #expect(scan.corrected)
    }

    @Test("Correcting a copy's finish empties its old lot, and the empty lot is gone")
    func correctingTheFinish() throws {
        let store = try open()
        let scan = try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        try store.place(scan, as: Holding(Cards.alpha, finish: .coldFoil))
        #expect(try store.lots().map(\.holding) == [Holding(Cards.alpha, finish: .coldFoil)])
        #expect(try store.scans().map(\.corrected) == [true])
    }

    @Test("A correction made from a lot's row moves the newest copy in the lot")
    func newestCopy() throws {
        let store = try open()
        try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        let newest = try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        let lot = try #require(try store.lots().first)
        #expect(try store.newestScan(in: lot.id) == newest)
    }

    @Test("A copy taken out leaves its scan in the trace with nothing saved")
    func removing() throws {
        let store = try open()
        let scan = try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        try store.remove(scan)
        #expect(try store.lots().isEmpty)
        let traced = try #require(try store.scans().first)
        #expect(traced.decision == .accepted)
        #expect(traced.saved == nil)
        #expect(!traced.corrected)
    }

    @Test("Placing a scan the store does not hold is an error, and saves nothing")
    func unknownScan() throws {
        let store = try open()
        let stranger = UUID.v7()
        #expect(throws: StoreError.unknownScan(stranger)) {
            try store.place(stranger, as: Holding(Cards.alpha))
        }
        #expect(try store.lots().isEmpty)
    }

    @Test("The collection export has one row per lot, and its quantities add up to the saved scans")
    func exportsAgree() throws {
        let store = try open()
        for holding in [Holding(Cards.alpha), Holding(Cards.alpha), Holding(Cards.two), Holding(Cards.first)] {
            try store.record(.accepted, offered: holding, score: 0.9, method: "m-v1")
        }
        try store.record(.refused, score: 0.1, method: "m-v1")
        let collection = CSV.read(Export.collection(try store.lots())).dropFirst()
        let trace = CSV.read(Export.scanTrace(try store.scans())).dropFirst()
        #expect(collection.count == 3)
        #expect(trace.count == 5)
        #expect(collection.compactMap { Int($0[12]) }.reduce(0, +) == trace.filter { !$0[8].isEmpty }.count)
        for lot in collection {
            #expect(Int(lot[12]) == trace.filter { $0[8] == lot[0] }.count)
        }
    }

    @Test("The trace keeps what the scanner decided, whatever is corrected afterwards")
    func traceKeepsTheDecision() throws {
        let store = try open()
        let scan = try store.record(.accepted, offered: Holding(Cards.alpha), score: 0.97, method: "m-v1")
        let before = try #require(try store.scans().first)
        try store.place(scan, as: Holding(Cards.first, finish: .rainbowFoil))
        let after = try #require(try store.scans().first)
        #expect(after.decision == before.decision)
        #expect(after.offered == before.offered)
        #expect(after.score == before.score)
        #expect(after.method == before.method)
        #expect(after.scannedAt == before.scannedAt)
    }

    @Test("The cards are in the core's local database, moved by ledger transactions queued for the service")
    func coresDatabase() throws {
        let store = try open()
        let scan = try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        try store.place(scan, as: Holding(Cards.first))
        #expect(syncRows(database: database, entity: "ledger_transactions").rows.count == 2)
        #expect(syncRows(database: database, entity: "holdings").rows.compactMap(\.quantity) == [1])
        #expect(syncStatus(database: database).queued > 0)
    }

    @Test("A move whose last change fails leaves the ledger, the scan, and the lot as they were")
    func moveIsAllOrNothing() throws {
        let store = try open()
        let scan = try store.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1")
        let from = try #require(try store.lots().first).id.text
        let queued = syncStatus(database: database).queued
        // A move to a new lot, as the store writes one, with a change the core cannot apply last.
        let to = UUID.v7(at: clock.now()).text
        let holding = String(decoding: try JSONEncoder().encode(Holding(Cards.first)), as: UTF8.self)
        let time = "2026-12-01T19:01:00.000-05:00"
        let transaction = """
            {"entries": [{"holding_id": "\(from)", "qty": -1}, {"holding_id": "\(to)", "qty": 1}],
             "occurred_at": "\(time)", "scan_id": "\(scan.text)",
             "holdings": [{"id": "\(to)", "holding": \(holding), "first_saved": "\(time)", "last_changed": "\(time)"}]}
            """
        let changes = [
            Operation(
                entity: "ledger_transactions", rowId: UUID.v7(at: clock.now()).text, operation: "adjust",
                fields: transaction),
            Operation(entity: "scans", rowId: scan.text, operation: "set_fields", fields: #"{"lot_id": "\#(to)"}"#),
            Operation(entity: "holdings", rowId: from, operation: "delete", fields: "{}"),
            Operation(entity: "scans", rowId: scan.text, operation: "create", fields: "{}"),
        ]
        let applied = syncApplyAll(database: database, operations: changes)
        #expect(applied.failedAt == 3)
        #expect(!applied.problems.isEmpty)

        #expect(syncRows(database: database, entity: "ledger_transactions").rows.count == 1)
        #expect(try store.scans().map(\.lotID?.text) == [from])
        #expect(try store.lots().map(\.holding) == [Holding(Cards.alpha)])
        #expect(syncRows(database: database, entity: "holdings").rows.map(\.id) == [from])
        #expect(syncStatus(database: database).queued == queued)
    }

    @Test("A move a store written before moves were one transaction left half-written is finished when it opens")
    func finishesAMove() throws {
        var store: Store? = try open()
        let scan = try #require(try store?.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1"))
        let from = try #require(try store?.lots().first).id.text
        store = nil
        // The move's first change alone: the copy goes to a new lot, and the scan's row still
        // names the old one.
        let to = UUID.v7(at: clock.now()).text
        let holding = String(decoding: try JSONEncoder().encode(Holding(Cards.first)), as: UTF8.self)
        let time = "2026-12-01T19:01:00.000-05:00"
        let transaction = """
            {"entries": [{"holding_id": "\(from)", "qty": -1}, {"holding_id": "\(to)", "qty": 1}],
             "occurred_at": "\(time)", "scan_id": "\(scan.text)",
             "holdings": [{"id": "\(to)", "holding": \(holding), "first_saved": "\(time)", "last_changed": "\(time)"}]}
            """
        let change = Operation(
            entity: "ledger_transactions", rowId: UUID.v7(at: clock.now()).text, operation: "adjust",
            fields: transaction)
        #expect(syncApply(database: database, operation: change).problems.isEmpty)
        #expect(syncRows(database: database, entity: "scans").rows.map(\.record).allSatisfy { $0.contains(from) })

        let reopened = try open()
        #expect(try reopened.lots().map(\.holding) == [Holding(Cards.first)])
        #expect(try reopened.scans().map(\.lotID?.text) == [to])
        #expect(syncRows(database: database, entity: "holdings").rows.map(\.id) == [to])
    }

    @Test("An accepted scan an older store never saved, after a crash, is saved when the store opens")
    func savesAnAcceptedScan() throws {
        _ = try open()
        // Recording's first change alone: the scan, with no ledger transaction for its copy.
        let holding = String(decoding: try JSONEncoder().encode(Holding(Cards.alpha)), as: UTF8.self)
        let scan = """
            {"scanned_at": "2026-12-01T19:01:00.000-05:00", "decision": "accepted", "offered": \(holding),
             "method": "m-v1"}
            """
        let id = UUID.v7(at: clock.now())
        let change = Operation(entity: "scans", rowId: id.text, operation: "create", fields: scan)
        #expect(syncApply(database: database, operation: change).problems.isEmpty)

        let reopened = try open()
        let lots = try reopened.lots()
        #expect(lots.map(\.holding) == [Holding(Cards.alpha)])
        #expect(try reopened.scans().map(\.lotID) == [lots[0].id])
    }

    @Test("Opening a store whose moves all finished changes nothing")
    func cleanOpening() throws {
        var store: Store? = try open()
        let scan = try #require(try store?.record(.asked, offered: Holding(Cards.alpha), method: "m-v1"))
        try store?.record(.accepted, offered: Holding(Cards.two), method: "m-v1")
        try store?.place(scan, as: Holding(Cards.first))
        try store?.remove(scan)
        store = nil
        let queued = syncStatus(database: database).queued
        let reopened = try open()
        #expect(syncStatus(database: database).queued == queued)
        #expect(try reopened.lots().map(\.holding) == [Holding(Cards.two)])
        #expect(try reopened.scans().map(\.saved) == [nil, Holding(Cards.two)])
    }

    @Test("The package links no SQLite of its own beside the core's")
    func oneSQLite() throws {
        let manifest = try String(contentsOf: iosFolder.appendingPathComponent("Package.swift"), encoding: .utf8)
        #expect(!manifest.contains("linkedLibrary"))
        for folder in ["Sources", "App/Riffle"] {
            let root = iosFolder.appendingPathComponent(folder)
            let files = FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil)?.compactMap {
                $0 as? URL
            }
            for file in files ?? [] where file.pathExtension == "swift" {
                #expect(!(try String(contentsOf: file, encoding: .utf8)).contains("import SQLite3"))
            }
        }
    }

    @Test("A time is kept to the millisecond across a reopening")
    func exactTimes() throws {
        let moment = Timestamp(milliseconds: 1_764_633_731_123, utcOffset: -18_000)
        var store: Store? = try Store(in: folder, now: { moment })
        let scan = try #require(try store?.record(.accepted, offered: Holding(Cards.alpha), method: "m-v1"))
        store = nil
        let reopened = try open()
        #expect(try reopened.scans().map(\.scannedAt) == [moment])
        #expect(try reopened.lots().map(\.firstSaved) == [moment])
        #expect(try reopened.scans().map(\.id) == [scan])
    }

    @Test("The store's folder is kept out of device backups")
    func excludedFromBackup() throws {
        _ = try open()
        #expect(try folder.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true)
    }

    @Test("A setting is remembered across a reopening, and can be changed")
    func settings() throws {
        var store: Store? = try open()
        try store?.set("finish", to: "normal")
        try store?.set("finish", to: "cold-foil")
        store = nil
        #expect(try open().setting("finish") == "cold-foil")
        #expect(try open().setting("missing") == nil)
    }
}
