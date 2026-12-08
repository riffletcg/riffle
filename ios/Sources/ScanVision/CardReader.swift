import Foundation
import ImageIO
import ScanCore
import Vision

/// What Vision is asked to do with a picture: find the card (in `CardOutline.swift`) and read its text.
public enum CardReader {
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
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil), let image = upright(source) else {
            throw ReadingError(description: "\(url.lastPathComponent) is not a picture that can be read.")
        }
        return image
    }

    /// Load a photo from its bytes, upright and no larger than a phone's frame.
    public static func image(data: Data) throws -> CGImage {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil), let image = upright(source) else {
            throw ReadingError(description: "The photo is not a picture that can be read.")
        }
        return image
    }

    private static func upright(_ source: CGImageSource) -> CGImage? {
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: 1920,
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }
}
