import Foundation
import ScanCore
import Testing

import struct RiffleCore.Moment
import struct RiffleCore.NewScan
import struct RiffleCore.ScanSettings
import struct RiffleCore.SessionSettings
import func RiffleCore.syncStatus

/// The store hands the core the database's place and the time of each change. The ledger, its
/// moves, and its repairs are the core's, and are tested once, in Rust.
@Suite("The store on the phone")
struct StoreTests {
    let folder = emptyFolder()
    let clock = TickingClock()

    var database: String { folder.appendingPathComponent("saved.db").path }

    func open() throws -> Store {
        try Store(in: folder, now: clock.now)
    }

    @Test("What the core saves is still there after the store is closed and opened again")
    func survivesReopening() throws {
        var store: Store? = try open()
        let scan = try #require(
            try store?.record(NewScan(decision: .accepted, offered: held(Cards.alpha), score: 0.97, method: "m-v1")))
        try store?.place(scan, as: held(Cards.first, finish: "cold-foil"))
        try store?.record(NewScan(decision: .refused, score: 0.12, method: "m-v1"))
        let saved = try store?.saved()
        store = nil
        let reopened = try open().saved()
        #expect(reopened.lots == saved?.lots)
        #expect(reopened.scans == saved?.scans)
        #expect(reopened.lots.map(\.holding) == [held(Cards.first, finish: "cold-foil")])
        #expect(reopened.scans.map(\.id).first == scan)
        #expect(syncStatus(database: database).queued > 0)
    }

    @Test("What the core refuses is an error that carries the core's problem")
    func refusals() throws {
        let store = try open()
        let accepted = #expect(throws: StoreError.self) {
            try store.record(NewScan(decision: .accepted, method: "m-v1"))
        }
        #expect(accepted?.problem.code == "scan.accepted_without_printing")
        let stranger = "0192f3a0-7c1e-7a10-8000-0000000000ff"
        let unknown = #expect(throws: StoreError.self) {
            try store.place(stranger, as: held(Cards.alpha))
        }
        #expect(unknown?.problem.code == "scan.unknown_scan")
        #expect(unknown?.problem.params["scan_id"] == .text(stranger))
        #expect(try store.saved().scans.isEmpty)
    }

    @Test("Each change is kept at the clock's moment, to the millisecond, with the phone's offset")
    func exactTimes() throws {
        let moment = Moment(milliseconds: 1_796_169_731_123, utcOffset: -18_000)
        let store = try Store(in: folder, now: { moment })
        try store.record(NewScan(decision: .accepted, offered: held(Cards.alpha), method: "m-v1"))
        let saved = try store.saved()
        #expect(saved.scans.map(\.scannedAt) == ["2026-12-01T19:02:11.123-05:00"])
        #expect(saved.lots.map(\.firstSaved) == ["2026-12-01T19:02:11.123-05:00"])
    }

    @Test("The clock is read with this place's offset from UTC")
    func now() {
        let before = Date().timeIntervalSince1970 * 1000
        let moment = Moment.now()
        #expect(abs(Double(moment.milliseconds) - before) < 1000)
        #expect(Int(moment.utcOffset) == TimeZone.current.secondsFromGMT())
    }

    @Test("The settings are kept in the database, and the usual ones are given until some are kept")
    func settings() throws {
        var store: Store? = try open()
        let usual = try #require(store?.settings())
        #expect(usual.problems.isEmpty)
        #expect(usual.settings == SessionSettings(scan: .askOnDoubt, finish: "normal", condition: nil, welcomed: false))
        let chosen = SessionSettings(
            scan: ScanSettings(mode: .firstMatch, setLock: "AAA", languageLock: nil, candidates: 3),
            finish: "rainbow-foil", condition: .nearMint, welcomed: true)
        try store?.keep(chosen)
        store = nil
        #expect(try open().settings().settings == chosen)
    }

    @Test("The space the database caches is made once and kept")
    func space() throws {
        _ = try open()
        let file = folder.appendingPathComponent("space")
        let space = try String(contentsOf: file, encoding: .utf8)
        _ = try open()
        #expect(try String(contentsOf: file, encoding: .utf8) == space)
        #expect(UUID(uuidString: space) != nil)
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

    @Test("The store's folder is in device backups, even where an earlier build left it out")
    func backedUp() async throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var excluded = folder
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try excluded.setResourceValues(values)
        #expect(try isExcluded() == true)
        _ = try open()
        // The system writes the change to the folder a moment later, so it is waited for.
        for _ in 0..<40 where try isExcluded() != false {
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(try isExcluded() == false)
    }

    /// Whether the folder is kept out of backups, read afresh: a URL keeps the values it read.
    func isExcluded() throws -> Bool? {
        try URL(fileURLWithPath: folder.path).resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup
    }
}
