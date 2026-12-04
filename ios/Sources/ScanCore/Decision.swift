import Foundation
import RiffleCore

/// A printing the scanner offers for a card, with its score from 0 to 1.
public struct Candidate: Hashable, Sendable {
    public var printing: Printing
    public var score: Double

    public init(_ printing: Printing, score: Double) {
        self.printing = printing
        self.score = score
    }
}

/// Why the scanner asks instead of accepting.
public enum Doubt: String, Sendable {
    /// Two or more printings score too close to tell apart.
    case lookAlike
    /// The code read from the card names another printing than the picture matches.
    case codeVeto
    /// The picture matches a printing the session's locks rule out.
    case lock

    init(_ reason: ScanReason?) {
        switch reason {
        case .codeVeto: self = .codeVeto
        case .lock: self = .lock
        case .thinMargin, .noMatch, nil: self = .lookAlike
        }
    }
}

/// What the scanner does with one card, with no help.
public enum Verdict: Hashable, Sendable {
    case accepted(Candidate)
    /// The candidates worth showing, best first.
    case asked([Candidate], Doubt)
    case refused(bestScore: Double?)

    public var decision: Decision {
        switch self {
        case .accepted: .accepted
        case .asked: .asked
        case .refused: .refused
        }
    }

    /// The printing offered first, if any.
    public var offered: Candidate? {
        switch self {
        case .accepted(let candidate): candidate
        case .asked(let candidates, _): candidates.first
        case .refused: nil
        }
    }

    public var score: Double? {
        if case .refused(let bestScore) = self { return bestScore }
        return offered?.score
    }
}

public enum Decision: String, Codable, Sendable {
    case accepted, asked, refused
}
