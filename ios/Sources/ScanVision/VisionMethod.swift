import CoreGraphics
import Foundation
import RiffleCore
import ScanCore

/// The first recognition method: Vision finds the card, fingerprints its picture, and reads
/// its printed text, and the core decides against the index.
///
/// Its quality is not measured yet. It asks whenever the index's numbers say it is unsure.
public struct VisionMethod: RecognitionMethod {
    /// The method's name as an index records it: Vision's image feature print, revision 2,
    /// as signed bytes compared by their cosine.
    public static let name = "vision-featureprint2-int8-1"
    public static let metric = "cosine"

    public let index: RecognitionIndex
    public let printings: [Printing]

    public var name: String { Self.name }

    /// Wrap an index, refusing one whose fingerprints another method made.
    public init(index: RecognitionIndex) throws {
        guard index.modelVersion == Self.name else {
            throw ReadingError(
                description: "The index was made by \(index.modelVersion), and this build reads \(Self.name).")
        }
        self.index = index
        printings = index.printings.keys.sorted().compactMap { index.printings[$0] }
    }

    public func read(_ frame: CGImage, cardFillsFrame: Bool, settings: ScanSettings) throws -> ScanCore.Verdict? {
        guard let card = try CardReader.findCard(in: frame) ?? (cardFillsFrame ? frame : nil) else { return nil }
        return try index.verdict(
            fingerprint: CardReader.fingerprint(of: card), text: CardReader.text(on: card), settings: settings)
    }
}
