import CoreGraphics
import CoreImage
import Foundation
import RiffleCore
import ScanCore
import Vision

/// A card in a frame: the frame, the card's corners in it, and the card flattened, as if seen
/// straight on. The text reader reads the flattened card; the core's fingerprint reads the
/// frame and the corners, and flattens the card itself.
public struct FoundCard {
    public let frame: CGImage
    /// The card's corners in the frame's pixels, from the frame's top left with y running down:
    /// the card's top left, top right, bottom right, and bottom left.
    public let corners: [CGPoint]
    public let flattened: CGImage

    /// A card that fills the frame, with the frame's own corners.
    public static func filling(_ frame: CGImage) -> FoundCard {
        let (width, height) = (CGFloat(frame.width), CGFloat(frame.height))
        return FoundCard(
            frame: frame,
            corners: [.zero, CGPoint(x: width, y: 0), CGPoint(x: width, y: height), CGPoint(x: 0, y: height)],
            flattened: frame)
    }

    /// The card as the core takes one to fingerprint: the frame's pixels in red, green, blue,
    /// and a fourth byte, a row at a time from the top, with the card's corners.
    func picture() throws -> CardPicture {
        let (width, height) = (frame.width, frame.height)
        var pixels = Data(count: width * height * 4)
        let drawn = pixels.withUnsafeMutableBytes { buffer in
            guard
                let context = CGContext(
                    data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
            else { return false }
            context.draw(frame, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        guard drawn else { throw ReadingError(description: "The frame's pixels could not be read to fingerprint it.") }
        return CardPicture(
            width: UInt32(width), height: UInt32(height), pixels: pixels,
            corners: corners.map { Corner(x: Double($0.x), y: Double($0.y)) })
    }
}

extension CardReader {
    /// A playing card is 63 by 88 millimetres, so its short side is 0.72 of its long side.
    /// The range leaves room for a card seen at an angle.
    private static let cardShape: ClosedRange<Float> = 0.55...0.9

    private static let context = CIContext()

    /// Find the card in a frame with Vision's rectangle detector, or nil when there is no card's outline.
    static func findCard(in frame: CGImage) throws -> FoundCard? {
        let request = VNDetectRectanglesRequest()
        request.minimumAspectRatio = cardShape.lowerBound
        request.maximumAspectRatio = cardShape.upperBound
        request.minimumSize = 0.3
        request.quadratureTolerance = 20
        request.maximumObservations = 1
        try VNImageRequestHandler(cgImage: frame).perform([request])
        guard let outline = request.results?.first else { return nil }
        let image = CIImage(cgImage: frame)
        let (width, height) = (image.extent.width, image.extent.height)
        // Vision and Core Image measure from the bottom left, as fractions of the frame for Vision.
        func corner(_ point: CGPoint) -> CIVector {
            CIVector(x: point.x * width, y: point.y * height)
        }
        let flattened = image.applyingFilter(
            "CIPerspectiveCorrection",
            parameters: [
                "inputTopLeft": corner(outline.topLeft), "inputTopRight": corner(outline.topRight),
                "inputBottomLeft": corner(outline.bottomLeft), "inputBottomRight": corner(outline.bottomRight),
            ])
        guard let card = context.createCGImage(flattened, from: flattened.extent) else { return nil }
        let corners = [outline.topLeft, outline.topRight, outline.bottomRight, outline.bottomLeft].map {
            CGPoint(x: $0.x * width, y: (1 - $0.y) * height)
        }
        return FoundCard(frame: frame, corners: corners, flattened: card)
    }
}
