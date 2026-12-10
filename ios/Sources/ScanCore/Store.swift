import Foundation
import RiffleCore

/// What the core refused or could not read, with its code and parameters.
public struct StoreError: Error, Equatable {
    public let problem: Problem

    public init(_ problem: Problem) {
        self.problem = problem
    }
}

/// Everything the app saves, in the core's local database on the phone.
///
/// The core keeps the lots and scans, the ledger of copies bought, sold, and moved, and the
/// imports, and writes the exports; this gives it the database's place and the time of each
/// change, and turns the core's problems into errors. Every change is queued in the database
/// for the service, and nothing here sends it.
public final class Store {
    private let database: String
    private let now: () -> Moment

    /// Open the store in a folder, creating both if needed, and finish any move a crash cut
    /// short.
    ///
    /// The folder is in the phone's backups, so the saved cards come with the person to a new
    /// phone: with no account, a backup is the only other copy. It holds the cards and the
    /// ledger, and nothing that signs in. On a phone its files stay encrypted until the first
    /// unlock after a restart.
    public init(in folder: URL, now: @escaping () -> Moment = Moment.now) throws {
        let files = FileManager.default
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        // Earlier builds kept the folder out of backups; it is let back in.
        var folder = folder
        var values = URLResourceValues()
        values.isExcludedFromBackup = false
        try folder.setResourceValues(values)
        #if os(iOS)
            // Files made in the folder take its protection.
            try files.setAttributes(
                [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication], ofItemAtPath: folder.path)
        #endif
        database = folder.appendingPathComponent("saved.db").path
        self.now = now
        // The space the database caches, made here once, until the app signs in to an account.
        let spaceFile = folder.appendingPathComponent("space")
        if !files.fileExists(atPath: spaceFile.path) {
            try Data(UUID().uuidString.lowercased().utf8).write(to: spaceFile, options: .atomic)
        }
        let space = String(decoding: try Data(contentsOf: spaceFile), as: UTF8.self)
        try check(scanOpen(database: database, spaceId: space, at: now()).problems)
    }

    /// Record what the scanner decided about one card, and give the scan's id. An accepted card
    /// is saved as the printing offered; a card asked about or refused is saved only when a
    /// person places it.
    @discardableResult
    public func record(_ scan: NewScan) throws -> String {
        try recorded(scanRecord(database: database, scan: scan, at: now()))
    }

    /// Save a scan's copy as a person says: an answer to a question, a correction, or an entry
    /// by hand. The copy leaves the lot it was in and joins the lot that matches.
    public func place(_ scan: String, as holding: Holding) throws {
        try recorded(scanPlace(database: database, scanId: scan, holding: holding, at: now()))
    }

    /// Take a scan's copy out of the collection. The scan stays in the trace.
    public func remove(_ scan: String) throws {
        try recorded(scanRemove(database: database, scanId: scan, at: now()))
    }

    /// The lots that hold a copy and every scan, oldest first.
    public func saved() throws -> Saved {
        let saved = scanSaved(database: database)
        try check(saved.problems)
        return saved
    }

    /// The person's choices for this phone, kept in the database and never synced: the usual
    /// ones, with the problem, when what was kept cannot be read.
    public func settings() -> KeptSettings {
        scanSettings(database: database)
    }

    public func keep(_ settings: SessionSettings) throws {
        try check(scanKeepSettings(database: database, settings: settings).problems)
    }

    // MARK: Collection files

    /// What importing a collection file would do, read and matched against an index's printings
    /// as an import reads and matches it, with nothing kept: how its rows would fare, the copies
    /// it would add, what would not be read, and the problem that would refuse it.
    ///
    /// - Parameter currency: the currency of the file's prices, for a file that names none.
    public func preview(_ text: String, currency: String?, against catalog: SearchIndex) -> Imported {
        catalog.previewImport(database: database, text: text, currency: currency)
    }

    /// Import a collection file of the index's game: the core reads it, matches its rows, and
    /// keeps the import, each row's outcome, and the copies of the rows matched, at the cost the
    /// file states, together.
    @discardableResult
    public func importFile(
        _ text: String, named name: String?, currency: String?, against catalog: SearchIndex
    ) throws -> Imported {
        try imported(
            catalog.importCollection(database: database, text: text, fileName: name, currency: currency, at: now()))
    }

    /// Match an import's rows that fit several cards or none against an index's printings
    /// again, and add the copies of those that match now.
    @discardableResult
    public func rerun(_ importID: String, against catalog: SearchIndex) throws -> Imported {
        try imported(catalog.rerunImport(database: database, importId: importID, leftOut: [], at: now()))
    }

    /// Settle a row to the card a person chose, and its printing when the choice names one. A
    /// row whose name fit several cards has its copies added; a matched row whose set and
    /// number fit several printings has its copies moved to the one chosen, and reports none
    /// added. Undoing the import takes them back either way.
    @discardableResult
    public func settle(_ row: ImportRow, as choice: Alternative, against catalog: SearchIndex) throws -> Imported {
        try imported(
            catalog.settleImportRow(
                database: database, importId: row.importID, row: row.line, itemId: choice.itemId,
                productId: choice.productId, at: now()))
    }

    /// Take back every copy an import added. The core does nothing when some were sold or moved.
    @discardableResult
    public func undo(_ importID: String) throws -> Imported {
        try imported(undoImport(database: database, importId: importID, at: now()))
    }

    /// Every import, newest first, with its rows.
    public func imports() throws -> [Import] {
        ScanCore.imports(imports: try rows("imports"), rows: try rows("import_rows"))
    }

    // MARK: Copies and money

    /// Add copies to a lot, or take them from it, on a day, the day of the change when none is
    /// given, with what was paid for them or got for them, in all, when the person gives it.
    /// A lot left with no copies is kept, so a gain made on it still names the card.
    public func count(_ lot: Lot, by quantity: Int32, paid: Money?, on day: String? = nil) throws {
        try check(
            countCopies(database: database, lotId: lot.id, quantity: quantity, paid: paid, day: day, at: now()).problems
        )
    }

    /// Move copies from a lot to the lot of a holding, opening it if there is none, or out of
    /// the collection with no holding, with no money stated: a correction, not a sale.
    public func move(_ copies: UInt32, from lot: Lot, to holding: Holding?) throws {
        try check(moveCopies(database: database, lotId: lot.id, copies: copies, holding: holding, at: now()).problems)
    }

    /// The gains and losses of every copy taken from the collection, as the core works them
    /// out from the ledger, each with what its lot held, and what it could not work out, the
    /// database not read included.
    public func gains() -> Gains {
        collectionGains(database: database)
    }

    private func rows(_ entity: String) throws -> [Record] {
        let read = syncRows(database: database, entity: entity)
        try check(read.problems)
        return read.rows
    }

    private func imported(_ result: Imported) throws -> Imported {
        try check(result.problems)
        return result
    }

    @discardableResult
    private func recorded(_ result: Recorded) throws -> String {
        try check(result.problems)
        return result.scanId ?? ""
    }
}

extension Moment {
    /// The moment the clock reads now, with this place's offset from UTC.
    public static func now() -> Moment {
        let date = Date()
        return Moment(
            milliseconds: Int64((date.timeIntervalSince1970 * 1000).rounded(.down)),
            utcOffset: Int32(TimeZone.current.secondsFromGMT(for: date)))
    }
}

private func check(_ problems: [Problem]) throws {
    if let problem = problems.first {
        throw StoreError(problem)
    }
}
