import CoreGraphics
import Foundation
import RiffleCore
import ScanCore

/// The recognition method: Vision finds the card and reads its printed text, and the core
/// fingerprints the card by `card-dct256-1` and decides against the index.
///
/// The fingerprint is the core's perceptual hash, which Android and the website make the same
/// way from the same picture, so one index serves every device, the simulator included. Its
/// quality is not measured yet. It asks whenever the index's numbers say it is unsure.
public struct VisionMethod: RecognitionMethod {
    /// The one fingerprint this build reads an index by, as an index records it and the scan
    /// trace names it.
    public static let fingerprint = "card-dct256-1"
    /// How the core compares two of its fingerprints: bit by bit.
    static let metric = "hamming"

    public let index: RecognitionIndex
    public let printings: [Printing]

    public var recognitionIndex: RecognitionIndex? { index }

    public var name: String { Self.fingerprint }

    /// Wrap an index, refusing one made by another method.
    public init(index: RecognitionIndex) throws {
        guard index.modelVersion == Self.fingerprint else {
            throw ReadingError(
                description: "The index was made by \(index.modelVersion), and this build reads \(Self.fingerprint).")
        }
        self.index = index
        printings = index.printings.keys.sorted().compactMap { index.printings[$0] }
    }

    public func read(_ frame: CGImage, cardFillsFrame: Bool, settings: ScanSettings) throws -> ScanCore.Verdict? {
        guard let card = try CardReader.findCard(in: frame) ?? (cardFillsFrame ? .filling(frame) : nil) else {
            return nil
        }
        return try index.verdict(
            card: try card.picture(), text: CardReader.text(on: card.flattened), settings: settings)
    }
}
