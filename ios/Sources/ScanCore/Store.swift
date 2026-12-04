import Foundation
import RiffleCore

public enum StoreError: Error, Equatable {
    /// The scanner cannot accept a card without naming the printing it accepted.
    case acceptedWithoutPrinting
    case unknownScan(UUID)
    /// The core's local database refused or could not read something, with the core's code.
    case refused(String)
}

/// Everything the app saves, in the core's local database on the phone.
///
/// A copy reaches a lot in two ways only: the scanner accepts it, or a person places it. The
/// store offers no third way, so nothing asked about or refused is saved on its own. A lot's
/// quantity is the sum of the ledger transactions that name it: a scan placed in a lot
/// acquires a copy, and a correction or a removal adjusts. Each scan names the lot its copy is
/// in, so the two exports cannot disagree. Every change is queued in the database for the
/// service, and nothing here sends it.
///
/// A move is one transaction: its ledger transaction, the scan's lot, and the lots it touches
/// are written together or not at all.
public final class Store {
    private let database: String
    private let settingsFile: URL
    private let now: () -> Timestamp

    /// Open the store in a folder, creating both if needed.
    ///
    /// The folder is kept out of device backups: what is saved here leaves the phone only
    /// through an export. On a phone its files stay encrypted until the first unlock after a
    /// restart.
    public init(in folder: URL, now: @escaping () -> Timestamp = { Timestamp() }) throws {
        let files = FileManager.default
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        var folder = folder
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
        #if os(iOS)
            // Files made in the folder take its protection.
            try files.setAttributes(
                [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication], ofItemAtPath: folder.path)
        #endif
        database = folder.appendingPathComponent("saved.db").path
        settingsFile = folder.appendingPathComponent("settings.json")
        self.now = now
        // The space the database caches, made here once, until the app signs in to an account.
        let spaceFile = folder.appendingPathComponent("space")
        if !files.fileExists(atPath: spaceFile.path) {
            try Data(UUID().uuidString.lowercased().utf8).write(to: spaceFile, options: .atomic)
        }
        let space = String(decoding: try Data(contentsOf: spaceFile), as: UTF8.self)
        try check(syncBegin(database: database, spaceId: space).problems)
        try recover()
    }

    // MARK: Scans

    /// Record what the scanner decided about one card.
    ///
    /// An accepted card is saved as the printing offered. A card asked about or refused is
    /// recorded and nothing is saved, until a person places it.
    @discardableResult
    public func record(
        _ decision: Decision, offered: Holding? = nil, score: Double? = nil, method: String
    ) throws -> UUID {
        if decision == .accepted, offered == nil {
            throw StoreError.acceptedWithoutPrinting
        }
        let time = now()
        let id = UUID.v7(at: time)
        let fields = ScanFields(
            scannedAt: time.exact, decision: decision.rawValue, offered: offered, score: score, method: method)
        let saved = decision == .accepted ? offered : nil
        try apply([try change(Self.scans, id.text, "create", fields)] + moveChanges(id, from: nil, to: saved, at: time))
        return id
    }

    /// Save a scan's copy as a person says: an answer to a question, a correction, or an entry
    /// by hand. The copy leaves the lot it was in and joins the lot that matches.
    public func place(_ scan: UUID, as holding: Holding) throws {
        try move(scan, to: holding, at: now())
    }

    /// Take a scan's copy out of the collection. The scan stays in the trace.
    public func remove(_ scan: UUID) throws {
        try move(scan, to: nil, at: now())
    }

    /// Every scan, oldest first.
    public func scans() throws -> [Scan] {
        let lots = Dictionary(uniqueKeysWithValues: try lots().map { ($0.id, $0.holding) })
        return try rows(Self.scans, as: ScanFields.self).map { id, _, fields in
            let lotID = fields.lotID.flatMap(UUID.init(uuidString:))
            return Scan(
                id: id, scannedAt: try Self.time(fields.scannedAt),
                decision: Decision(rawValue: fields.decision) ?? .refused, offered: fields.offered,
                score: fields.score, method: fields.method, saved: lotID.flatMap { lots[$0] }, lotID: lotID)
        }
    }

    // MARK: Lots

    /// The lots that hold a copy, oldest first.
    public func lots() throws -> [Lot] {
        try rows(Self.holdings, as: LotFields.self).compactMap { id, quantity, fields in
            guard quantity > 0 else { return nil }
            return Lot(
                id: id, holding: fields.holding, quantity: quantity, firstSaved: try Self.time(fields.firstSaved),
                lastChanged: try Self.time(fields.lastChanged))
        }
    }

    /// The newest scan saved in a lot: the copy a correction made from the lot's row moves.
    public func newestScan(in lot: UUID) throws -> UUID? {
        try rows(Self.scans, as: ScanFields.self).last { $0.fields.lotID == lot.text }?.id
    }

    // MARK: Settings

    /// The person's choices for this phone, kept beside the database and never synced.
    public func setting(_ key: String) throws -> String? {
        try settings()[key]
    }

    public func set(_ key: String, to value: String) throws {
        var held = try settings()
        held[key] = value
        try JSONEncoder().encode(held).write(to: settingsFile, options: .atomic)
    }

    private func settings() throws -> [String: String] {
        guard FileManager.default.fileExists(atPath: settingsFile.path) else { return [:] }
        return try JSONDecoder().decode([String: String].self, from: Data(contentsOf: settingsFile))
    }

    // MARK: Rows

    private static let holdings = "holdings"
    private static let ledger = "ledger_transactions"
    private static let scans = "scans"

    /// A scan's row: what the scanner decided, and the lot its copy is in now, if any.
    private struct ScanFields: Codable {
        var scannedAt: String
        var decision: String
        var offered: Holding?
        var score: Double?
        var method: String
        var lotID: String?

        enum CodingKeys: String, CodingKey {
            case scannedAt = "scanned_at"
            case decision, offered, score, method
            case lotID = "lot_id"
        }
    }

    /// A lot's row: the copies' printing, finish, and condition, and its times. Its quantity
    /// is the ledger's. The id is given only where a transaction opens the lot.
    private struct LotFields: Codable {
        var id: String?
        var holding: Holding
        var firstSaved: String
        var lastChanged: String

        enum CodingKeys: String, CodingKey {
            case id, holding
            case firstSaved = "first_saved"
            case lastChanged = "last_changed"
        }
    }

    private struct Entry: Codable {
        var holdingID: String
        var qty: Int

        enum CodingKeys: String, CodingKey {
            case holdingID = "holding_id"
            case qty
        }
    }

    /// A ledger transaction: the copies it adds and takes, the lots it opens, and the scan
    /// whose copy it moves.
    private struct Transaction: Codable {
        var entries: [Entry]
        var occurredAt: String
        var holdings: [LotFields]?
        var scanID: String?

        enum CodingKeys: String, CodingKey {
            case entries
            case occurredAt = "occurred_at"
            case holdings
            case scanID = "scan_id"
        }
    }

    /// Move a scan's copy to the lot for a holding, or out of every lot, in one transaction.
    private func move(_ scan: UUID, to holding: Holding?, at time: Timestamp) throws {
        guard let found = try rows(Self.scans, as: ScanFields.self).first(where: { $0.id == scan }) else {
            throw StoreError.unknownScan(scan)
        }
        try apply(try moveChanges(scan, from: found.fields.lotID, to: holding, at: time))
    }

    /// The changes that move a scan's copy from one lot to the lot for a holding: a ledger
    /// transaction that names the scan, the scan's new lot, and the lots it leaves and joins. A
    /// lot left with no copies is deleted, and every other lot touched gets a new change time.
    private func moveChanges(
        _ scan: UUID, from: String?, to holding: Holding?, at time: Timestamp
    ) throws -> [RiffleCore.Operation] {
        let lots = try lots()
        var to: String?
        var opened: [LotFields]?
        if let holding {
            if let lot = lots.first(where: { $0.holding == holding }) {
                to = lot.id.text
            } else {
                let id = UUID.v7(at: time).text
                to = id
                opened = [LotFields(id: id, holding: holding, firstSaved: time.exact, lastChanged: time.exact)]
            }
        }
        guard from != to else { return [] }
        let entries = [from.map { Entry(holdingID: $0, qty: -1) }, to.map { Entry(holdingID: $0, qty: 1) }]
        let transaction = Transaction(
            entries: entries.compactMap { $0 }, occurredAt: time.exact, holdings: opened, scanID: scan.text)
        var changes = [
            try change(Self.ledger, UUID.v7(at: time).text, from == nil ? "acquire" : "adjust", transaction),
            try change(Self.scans, scan.text, "set_fields", ["lot_id": to]),
        ]
        if let left = lots.first(where: { $0.id.text == from }) {
            changes.append(
                left.quantity == 1
                    ? try change(Self.holdings, left.id.text, "delete", [String: String]())
                    : try change(Self.holdings, left.id.text, "set_fields", ["last_changed": time.exact]))
        }
        if let to, opened == nil {
            changes.append(try change(Self.holdings, to, "set_fields", ["last_changed": time.exact]))
        }
        return changes
    }

    /// Finish a move a crash cut short.
    ///
    /// A move is one transaction now, so this store never leaves one half-written. A store
    /// written before that may hold one, and this puts it right. Such a move wrote its ledger
    /// transaction before the scan's row, and the transaction names the scan, so the ledger
    /// says where each scan's copy is: in the lot the newest transaction naming it adds to, or
    /// in none. A scan whose row says otherwise is put right. An accepted scan the ledger never
    /// names is saved, as recording it would have done. A lot the ledger left with no copies is
    /// deleted.
    private func recover() throws {
        var placed: [String: String?] = [:]
        for (_, _, transaction) in try rows(Self.ledger, as: Transaction.self) {
            if let scan = transaction.scanID {
                placed[scan] = transaction.entries.first { $0.qty > 0 }?.holdingID
            }
        }
        for (id, _, fields) in try rows(Self.scans, as: ScanFields.self) {
            if let lot = placed[id.text] {
                if lot != fields.lotID {
                    try apply([try change(Self.scans, id.text, "set_fields", ["lot_id": lot])])
                }
            } else if fields.decision == Decision.accepted.rawValue, let offered = fields.offered {
                try move(id, to: offered, at: now())
            }
        }
        try deleteEmptyLots()
    }

    /// Delete every lot the ledger has left with no copies.
    private func deleteEmptyLots() throws {
        let empty = try rows(Self.holdings, as: LotFields.self).filter { $0.quantity == 0 }
        try apply(try empty.map { try change(Self.holdings, $0.id.text, "delete", [String: String]()) })
    }

    private func change(
        _ entity: String, _ row: String, _ operation: String, _ fields: some Encodable
    ) throws -> RiffleCore.Operation {
        let text = String(decoding: try JSONEncoder().encode(fields), as: UTF8.self)
        return RiffleCore.Operation(entity: entity, rowId: row, operation: operation, fields: text)
    }

    /// Apply changes in one transaction: all of them, or none.
    private func apply(_ changes: [RiffleCore.Operation]) throws {
        guard !changes.isEmpty else { return }
        try check(syncApplyAll(database: database, operations: changes).problems)
    }

    /// Read an entity's rows, oldest first: their ids are version 7 UUIDs, which sort by time.
    private func rows<Fields: Decodable>(_ entity: String, as _: Fields.Type) throws -> [(
        id: UUID, quantity: Int, fields: Fields
    )] {
        let read = syncRows(database: database, entity: entity)
        try check(read.problems)
        return try read.rows.sorted { $0.id < $1.id }.map { row in
            guard let id = UUID(uuidString: row.id) else { throw StoreError.refused("store.row_id") }
            let fields = try JSONDecoder().decode(Fields.self, from: Data(row.record.utf8))
            return (id, Int(row.quantity ?? 0), fields)
        }
    }

    private static func time(_ text: String) throws -> Timestamp {
        guard let time = Timestamp(rfc3339: text) else { throw StoreError.refused("store.time") }
        return time
    }
}

private func check(_ problems: [Problem]) throws {
    if let problem = problems.first {
        throw StoreError.refused(problem.code)
    }
}
