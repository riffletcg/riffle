import Foundation
import RiffleCore

/// What became of one row of an imported file, as the core keeps it.
public enum ImportStatus: String, CaseIterable, Sendable, Decodable {
    /// Matched to a printing or a card; its copies are in the collection.
    case matched
    /// Its name fits more than one card.
    case ambiguous
    /// It matches nothing in the release.
    case unmatched
    /// It could not be read.
    case unreadable
    /// It is of another game than the import's.
    case otherGame = "other_game"
}

/// A collection file imported on any of the person's devices, with each of its rows.
public struct Import: Identifiable, Sendable {
    public let id: String
    public let game: String
    /// The layout the core read the file in, such as `manabox`.
    public let layout: String
    public let fileName: String?
    /// When it was imported, run again, and undone, as the core writes a time.
    public let importedAt: String
    public let rerunAt: String?
    public let undoneAt: String?
    /// What the file's header said that was not read, such as a column no layout knows.
    public let problems: [Problem]
    /// The file's rows, in its order.
    public let rows: [ImportRow]

    /// How many of its rows have a status.
    public func count(_ status: ImportStatus) -> Int {
        rows.filter { $0.status == status }.count
    }

    /// Whether running it again could match more: some row fits several cards or none.
    public var canRerun: Bool {
        undoneAt == nil && count(.ambiguous) + count(.unmatched) > 0
    }
}

/// One row of an imported file and what became of it.
public struct ImportRow: Identifiable, Sendable {
    public let id: String
    public let importID: String
    /// The line of the file the row starts on.
    public let line: UInt32
    public let status: ImportStatus
    /// What its copies are held as: the printing it was matched to, or the one chosen, in the
    /// file's finish and condition, or else the row as the file gives it; nil when the row
    /// could not be read.
    public let holding: Holding?
    public let quantity: UInt32
    /// Why it could not be read.
    public let problems: [Problem]
    /// The printing it was pinned to; nil when it was matched by its name, or not at all.
    public let productID: String?
    /// The cards its name fits, or the printings its set and number fit, when several do.
    public let alternatives: [Alternative]

    /// What a person may settle the row to: while its name fits several cards, each of them,
    /// with the printing it names, if any; once it is matched to a card whose set and number
    /// fit several printings, each of those but the one its copies are held as.
    public var choices: [Alternative] {
        switch status {
        case .ambiguous: alternatives
        case .matched: alternatives.filter { $0.productId != nil && $0.productId != productID }
        default: []
        }
    }
}

extension Imported {
    /// How many of the file's rows have a status, or would have.
    public func count(_ status: ImportStatus) -> Int {
        let counts: [ImportStatus: UInt32] = [
            .matched: matched, .ambiguous: ambiguous, .unmatched: unmatched, .unreadable: unreadable,
            .otherGame: otherGame,
        ]
        return Int(counts[status] ?? 0)
    }

    /// Whether the file has prices the core read none of, because it does not say their
    /// currency: a person names it, and the prices are kept as what each copy cost.
    public var asksCurrency: Bool {
        warnings.contains { $0.code == "collection.currency_unknown" }
    }
}

/// An import's row, as the core keeps it.
struct ImportRecord: Decodable {
    var game: String
    var layout: String
    var fileName: String?
    var importedAt: String
    var rerunAt: String?
    var undoneAt: String?
    var problems: [StoredProblem]?
}

/// A row of an imported file, as the core keeps it.
struct ImportRowRecord: Decodable {
    struct Raw: Decodable {
        var holding: StoredHolding
        var quantity: UInt32
    }

    struct StoredAlternative: Decodable {
        var itemId: String
        var name: String
        var productId: String?
    }

    var importId: String
    var row: UInt32
    var status: ImportStatus
    var raw: Raw?
    var problems: [StoredProblem]?
    var productId: String?
    var alternatives: [StoredAlternative]?
    var holding: StoredHolding?

    func row(id: String) -> ImportRow {
        ImportRow(
            id: id, importID: importId, line: row, status: status, holding: (holding ?? raw?.holding)?.holding,
            quantity: raw?.quantity ?? 0, problems: (problems ?? []).map(\.problem), productID: productId,
            alternatives: (alternatives ?? []).map {
                Alternative(itemId: $0.itemId, name: $0.name, productId: $0.productId)
            })
    }
}

/// The imports of the local database, newest first, each with its rows in the file's order.
func imports(imports: [Record], rows: [Record]) -> [Import] {
    let rows = rows.compactMap { record in decoded(ImportRowRecord.self, from: record.record)?.row(id: record.id) }
    let byImport = Dictionary(grouping: rows, by: \.importID)
    return imports.compactMap { record -> Import? in
        guard let kept = decoded(ImportRecord.self, from: record.record) else { return nil }
        return Import(
            id: record.id, game: kept.game, layout: kept.layout, fileName: kept.fileName,
            importedAt: kept.importedAt, rerunAt: kept.rerunAt, undoneAt: kept.undoneAt,
            problems: (kept.problems ?? []).map(\.problem),
            rows: (byImport[record.id] ?? []).sorted { $0.line < $1.line })
    }
    .sorted { (Date(coreTime: $0.importedAt) ?? .distantPast) > (Date(coreTime: $1.importedAt) ?? .distantPast) }
}
