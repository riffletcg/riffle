import Foundation

/// One or more copies of one printing in one finish and condition.
public struct Lot: Identifiable, Hashable, Sendable {
    /// Made when the lot is first saved, and never changed.
    public var id: UUID
    public var holding: Holding
    public var quantity: Int
    public var firstSaved: Timestamp
    public var lastChanged: Timestamp

    public init(id: UUID, holding: Holding, quantity: Int, firstSaved: Timestamp, lastChanged: Timestamp) {
        self.id = id
        self.holding = holding
        self.quantity = quantity
        self.firstSaved = firstSaved
        self.lastChanged = lastChanged
    }
}

/// One card shown to the scanner: what it decided alone, and what was saved in the end.
public struct Scan: Identifiable, Hashable, Sendable {
    public var id: UUID
    public var scannedAt: Timestamp
    public var decision: Decision
    /// The printing the scanner accepted or offered first.
    public var offered: Holding?
    public var score: Double?
    /// The recognition method and its version, or `manual`.
    public var method: String
    /// What the copy is saved as now, and in which lot; nil if nothing is saved.
    public var saved: Holding?
    public var lotID: UUID?

    public init(
        id: UUID, scannedAt: Timestamp, decision: Decision, offered: Holding? = nil,
        score: Double? = nil, method: String, saved: Holding? = nil, lotID: UUID? = nil
    ) {
        self.id = id
        self.scannedAt = scannedAt
        self.decision = decision
        self.offered = offered
        self.score = score
        self.method = method
        self.saved = saved
        self.lotID = lotID
    }

    /// Whether a person changed the printing or finish from what the scanner offered.
    public var corrected: Bool {
        guard let saved else { return false }
        guard let offered else { return true }
        return !saved.isSameCopy(as: offered)
    }
}

/// The method recorded for a scan made with no recognition index.
public let manualMethod = "manual"
