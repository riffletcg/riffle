import CoreGraphics
import Foundation
import RiffleCore

public struct ReadingError: Error, CustomStringConvertible {
    public var description: String

    public init(description: String) {
        self.description = description
    }
}

/// A way of turning a camera frame into a verdict: find the card, read its text, and let the
/// core fingerprint it and decide against an index.
///
/// The app knows recognition only through this seam, so a better method can replace the
/// first one without touching the scan session, the store, or the exports.
public protocol RecognitionMethod: Sendable {
    /// The method that makes the fingerprints, as the index names it and the scan trace records it.
    var name: String { get }
    /// Every printing the method can name.
    var printings: [Printing] { get }
    /// The index the method decides against, whose printings collection files are matched
    /// against; nil when the method has none.
    var recognitionIndex: RecognitionIndex? { get }

    /// Decide the card in a frame. Returns nil when no card is found, unless the caller says the
    /// card fills the frame, in which case the whole frame is read as the card.
    func read(_ frame: CGImage, cardFillsFrame: Bool, settings: ScanSettings) throws -> Verdict?
}

extension RecognitionMethod {
    public var recognitionIndex: RecognitionIndex? { nil }
}

/// One fingerprinted photo of a printing in a finish, as an index is built from it.
public struct Reference: Sendable {
    public var printing: Printing
    /// The finish, as `collection.csv` writes it, such as `normal`.
    public var finish: String
    public var fingerprint: Data

    public init(printing: Printing, finish: String, fingerprint: Data) {
        self.printing = printing
        self.finish = finish
        self.fingerprint = fingerprint
    }
}

/// A recognition index in the core's format, with the printings its entries name.
///
/// The core keeps the index in memory, fingerprints each card by the method the index names,
/// and decides every scan against it. This holds the name the core keeps it under, and turns
/// the core's answers into printings a person can read. The index file holds fingerprints and
/// what is printed on each card, and no picture; the printings file holds each product's item,
/// name, and labels, by product id.
public final class RecognitionIndex: Sendable {
    public static let indexFile = "recognition.index"
    public static let printingsFile = "printings.json"

    public let game: String
    /// The method that made the fingerprints, by which a scan must be fingerprinted too.
    public let modelVersion: String
    /// Every printing the index holds, by its product id.
    public let printings: [String: Printing]
    /// The card each printing is of, by its product id, as the printings file names it.
    public let items: [String: String]
    /// The printings as a release that collection files are matched against: the core's
    /// search index of them, built once for the index and kept while it is.
    public let catalog: SearchIndex
    private let name = "scan-\(UUID().uuidString)"

    public init(index: Data, printings: Data) throws {
        let info = loadIndex(name: name, bytes: index)
        guard info.problems.isEmpty, let game = info.game, let modelVersion = info.modelVersion else {
            _ = unloadIndex(name: name)
            let problems = info.problems.map(\.code).joined(separator: ", ")
            throw ReadingError(description: "The file is not a recognition index this build can read: \(problems).")
        }
        // A printings file names no game; its printings are the index's.
        let read = readPrintings(game: game, text: String(decoding: printings, as: UTF8.self))
        if let problem = read.problems.first {
            _ = unloadIndex(name: name)
            throw ReadingError(description: "The printings file cannot be read: \(problem.code).")
        }
        self.game = game
        self.modelVersion = modelVersion
        self.printings = Dictionary(read.printings.map { ($0.productId, $0.printing) }) { _, last in last }
        items = Dictionary(read.printings.map { ($0.productId, $0.itemId) }) { _, last in last }
        catalog = SearchIndex.fromPrintings(game: game, release: info.stamp.release, printings: read.printings)
    }

    /// Read an index and its printings from the two files in a folder.
    public convenience init(folder: URL) throws {
        try self.init(
            index: Data(contentsOf: folder.appendingPathComponent(Self.indexFile)),
            printings: Data(contentsOf: folder.appendingPathComponent(Self.printingsFile)))
    }

    deinit {
        _ = unloadIndex(name: name)
    }

    /// Decide a card from its picture, the frame's pixels and the card's corners in it, and the
    /// lines of text read from it: the core fingerprints it by the index's method, as it does a
    /// card on every platform.
    public func verdict(card: CardPicture, text: [String], settings: ScanSettings) throws -> Verdict {
        let reading = readCard(name: name, card: card, lines: text)
        if let problem = reading.problems.first {
            throw ReadingError(
                description: "The core could not read the card by \(modelVersion), the index's method: \(problem.code)."
            )
        }
        return try verdict(fingerprint: reading.fingerprint ?? "", signals: reading.signals, settings: settings)
    }

    /// Decide a card from its fingerprint and the lines of text read from it.
    public func verdict(fingerprint: Data, text: [String], settings: ScanSettings) throws -> Verdict {
        try verdict(fingerprint: fingerprint.base64URL, signals: signals(text), settings: settings)
    }

    private func verdict(fingerprint: String, signals: Signals, settings: ScanSettings) throws -> Verdict {
        let scan = try decide(fingerprint, signals, settings)
        let listed = try scan.candidates.map { Candidate(try printing($0.productId), score: $0.score) }
        switch scan.outcome {
        case .accept:
            return .accepted(Candidate(try printing(scan.productId ?? ""), score: scan.score))
        case .ask where scan.reason == .thinMargin:
            // Only the printings too close to the best to tell apart are offered.
            return .asked(listed.filter { $0.score >= scan.score - scan.requiredMargin }, .lookAlike)
        case .ask:
            return .asked(listed, Doubt(scan.reason))
        case .refuse:
            return .refused(bestScore: listed.isEmpty ? nil : scan.score)
        }
    }

    /// The printing that scores best for a card, its score, and its lead over the next, whatever
    /// the index's threshold and margin. Measuring them needs this, from an index whose
    /// threshold is 0.
    public func ranking(fingerprint: Data, text: [String]) throws -> (best: Printing?, score: Double, margin: Double) {
        let settings = ScanSettings(mode: .firstMatch, setLock: nil, languageLock: nil, candidates: 2)
        let scan = try decide(fingerprint.base64URL, signals(text), settings)
        return (try scan.productId.map(printing), scan.score, scan.margin)
    }

    /// Write an index of fingerprinted photos, and the printings file beside it.
    public static func build(
        game: String, modelVersion: String, metric: String, numbers: Numbers, references: [Reference]
    ) throws -> (index: Data, printings: Data) {
        let entries = references.map {
            IndexEntry(
                productId: $0.printing.productID, illustrationId: nil, finish: $0.finish,
                printedCode: $0.printing.setCode, printedNumber: $0.printing.printedNumber,
                lang: $0.printing.language, fingerprint: $0.fingerprint.base64URL)
        }
        let spec = IndexSpec(
            game: game, release: nil, modelVersion: modelVersion, metric: metric,
            fingerprintBytes: UInt32(references.first?.fingerprint.count ?? 0), threshold: numbers.threshold,
            margin: numbers.margin, pictureWeight: numbers.pictureWeight, codeWeight: numbers.codeWeight,
            numberWeight: numbers.numberWeight, languageWeight: numbers.languageWeight,
            codeVetoes: numbers.codeVetoes)
        let built = buildIndex(spec: spec, entries: entries)
        if let problem = built.problems.first {
            throw ReadingError(description: "The core would not write the index: \(problem.code).")
        }
        var printings: [String: Printing] = [:]
        for reference in references {
            let product = reference.printing.productID
            if let other = printings[product], other != reference.printing {
                throw ReadingError(
                    description:
                        "Two different printings share the product id \(product); they need another edition, art variation, or language."
                )
            }
            printings[product] = reference.printing
        }
        // The core names each printing's item as it reads a printings file that names none, so
        // no app makes an item id of its own.
        let listed = readPrintings(game: game, text: encoded(printings.mapValues(StoredPrinting.init)))
        let file = RiffleCore.printingsFile(printings: listed.printings)
        return (built.bytes, Data(file.text.utf8))
    }

    /// What the lines of text read from a card say of its printing, as the core reads them.
    private func signals(_ text: [String]) -> Signals {
        readPrinted(game: game, lines: text).signals
    }

    private func decide(_ fingerprint: String, _ signals: Signals, _ settings: ScanSettings) throws -> RiffleCore.Scan {
        let scan = recognize(name: name, fingerprint: fingerprint, signals: signals, settings: settings)
        if let problem = scan.problems.first {
            throw ReadingError(description: "The core could not decide the scan: \(problem.code).")
        }
        return scan
    }

    private func printing(_ product: String) throws -> Printing {
        guard let printing = printings[product] else {
            throw ReadingError(description: "The index names \(product), which its printings file does not hold.")
        }
        return printing
    }
}

extension ScanSettings {
    /// Ask on a thin lead, with no locks, offering up to three printings: how the app scans.
    public static let askOnDoubt = ScanSettings(mode: .ask, setLock: nil, languageLock: nil, candidates: 3)
}

extension Printing {
    /// The id an index this app builds names the printing by: its card id, edition, art
    /// variation, and language.
    public var productID: String {
        [cardId ?? "", edition ?? "none", artVariation ?? "none", language].joined(separator: ":")
    }

    /// The collector number as printed after the set's code, as `001` is in `WTR001`.
    var printedNumber: String? {
        guard let number = collectorNumber else { return nil }
        return number.uppercased().hasPrefix(setCode.uppercased()) ? String(number.dropFirst(setCode.count)) : number
    }
}

extension Data {
    /// The bytes as base64url text without padding, as the core takes a fingerprint.
    var base64URL: String {
        base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    /// The bytes of base64url text without padding, as the core gives a fingerprint.
    public init?(base64URL text: String) {
        let standard = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        self.init(base64Encoded: standard + String(repeating: "=", count: (4 - standard.count % 4) % 4))
    }
}
