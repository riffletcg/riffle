import CoreImage
import Foundation
import ImageIO
import ScanCore
import Vision

/// What Vision is asked to do with a picture: find the card, fingerprint it, and read its text.
enum CardReader {
    /// A playing card is 63 by 88 millimetres, so its short side is 0.72 of its long side.
    /// The range leaves room for a card seen at an angle.
    private static let cardShape: ClosedRange<Float> = 0.55...0.9

    private static let context = CIContext()

    /// Find the card in a frame and return it flattened, as if seen straight on.
    static func findCard(in frame: CGImage) throws -> CGImage? {
        let request = VNDetectRectanglesRequest()
        request.minimumAspectRatio = cardShape.lowerBound
        request.maximumAspectRatio = cardShape.upperBound
        request.minimumSize = 0.3
        request.quadratureTolerance = 20
        request.maximumObservations = 1
        try VNImageRequestHandler(cgImage: frame).perform([request])
        guard let outline = request.results?.first else { return nil }
        let image = CIImage(cgImage: frame)
        func corner(_ point: CGPoint) -> CIVector {
            CIVector(x: point.x * image.extent.width, y: point.y * image.extent.height)
        }
        let flattened = image.applyingFilter(
            "CIPerspectiveCorrection",
            parameters: [
                "inputTopLeft": corner(outline.topLeft), "inputTopRight": corner(outline.topRight),
                "inputBottomLeft": corner(outline.bottomLeft), "inputBottomRight": corner(outline.bottomRight),
            ])
        return context.createCGImage(flattened, from: flattened.extent)
    }

    /// The picture's fingerprint: Vision's image feature print, each number scaled so the
    /// largest is 127 and rounded to a signed byte, as the core's cosine metric reads it. The
    /// cosine of two prints does not depend on their scale, so only the rounding changes it.
    static func fingerprint(of card: CGImage) throws -> Data {
        let print = try featurePrint(of: card)
        let largest = print.map(abs).max() ?? 0
        let scale = largest > 0 ? 127 / largest : 0
        return Data(print.map { UInt8(bitPattern: Int8(($0 * scale).rounded())) })
    }

    /// Vision's image feature print of a picture, as plain numbers.
    private static func featurePrint(of card: CGImage) throws -> [Float] {
        let request = VNGenerateImageFeaturePrintRequest()
        request.revision = VNGenerateImageFeaturePrintRequestRevision2
        // The whole card is squeezed into the model's square, so no edge is cropped away.
        request.imageCropAndScaleOption = .scaleFill
        try VNImageRequestHandler(cgImage: card).perform([request])
        guard let observation = request.results?.first, observation.elementType == .float else {
            throw ReadingError(description: "Vision returned no fingerprint for the picture.")
        }
        return observation.data.withUnsafeBytes { Array($0.bindMemory(to: Float.self)) }
    }

    /// Every line of text Vision reads on the card.
    static func text(on card: CGImage) throws -> [String] {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        // Card ids are codes, not words, so the language model must not rewrite them.
        request.usesLanguageCorrection = false
        try VNImageRequestHandler(cgImage: card).perform([request])
        return (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }
    }

    /// Load a photo upright, as its orientation tag says, and no larger than a phone's frame.
    static func image(at url: URL) throws -> CGImage {
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: 1920,
        ]
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
            let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
        else { throw ReadingError(description: "\(url.lastPathComponent) is not a picture that can be read.") }
        return image
    }
}
