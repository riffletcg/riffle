import CoreGraphics
import CoreText
import Foundation
import ImageIO
import RiffleCore
import ScanCore

/// A stand-in for a card, drawn from a seed. It is no real card and shows no real art.
public struct DrawnCard: Sendable {
    public var printing: Printing
    /// The seed of the art. Two cards with the same seed share their art.
    public var art: UInt64
    /// The small line at the foot of the card, where a real card prints its id.
    public var footer: String

    public init(_ cardID: String, _ name: String, edition: String = "none", art: UInt64, footer: String? = nil) {
        printing = Printing(
            game: game, cardId: cardID, name: name, setCode: String(cardID.prefix(3)), edition: edition,
            collectorNumber: String(cardID.suffix(3)), language: "en")
        self.art = art
        self.footer = footer ?? cardID
    }

    /// The card's face, straight on, as a careful index photo would show it.
    public func face(width: Int = 630) -> CGImage {
        let height = width * 88 / 63
        let context = Self.canvas(width: width, height: height)
        let unit = CGFloat(width) / 63
        var random = SplitMix(seed: art)
        // The black border, then a frame in a colour of the art's own.
        context.setFillColor(gray: 0.05, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        context.setFillColor(random.colour())
        context.fill(CGRect(x: 3 * unit, y: 3 * unit, width: 57 * unit, height: 82 * unit))
        // The art: a field of seeded shapes.
        let artBox = CGRect(x: 5 * unit, y: 36 * unit, width: 53 * unit, height: 40 * unit)
        context.saveGState()
        context.clip(to: artBox)
        context.setFillColor(random.colour())
        context.fill(artBox)
        for _ in 0..<14 {
            context.setFillColor(random.colour())
            let size = CGSize(width: random.unit() * 26 * unit + 4 * unit, height: random.unit() * 26 * unit + 4 * unit)
            let origin = CGPoint(
                x: artBox.minX + random.unit() * artBox.width - size.width / 2,
                y: artBox.minY + random.unit() * artBox.height - size.height / 2)
            if random.unit() < 0.5 {
                context.fillEllipse(in: CGRect(origin: origin, size: size))
            } else {
                context.fill(CGRect(origin: origin, size: size))
            }
        }
        context.restoreGState()
        // The name, the text box, and the footer.
        context.setFillColor(gray: 0.95, alpha: 1)
        context.fill(CGRect(x: 5 * unit, y: 77 * unit, width: 53 * unit, height: 6 * unit))
        context.fill(CGRect(x: 5 * unit, y: 9 * unit, width: 53 * unit, height: 25 * unit))
        Self.draw(printing.name, in: context, at: CGPoint(x: 7 * unit, y: 78.5 * unit), size: 3.6 * unit)
        Self.draw("A drawn stand-in for a card.", in: context, at: CGPoint(x: 7 * unit, y: 27 * unit), size: 2.4 * unit)
        Self.draw(footer, in: context, at: CGPoint(x: 7 * unit, y: 4.6 * unit), size: 2.6 * unit, gray: 0.95)
        return context.makeImage()!
    }

    /// The card as a camera might see it: lying on a table, turned a little, in dimmer light.
    public func frame(turnedBy degrees: CGFloat = 3, light: CGFloat = 0.85) -> CGImage {
        let context = Self.canvas(width: 1080, height: 1440)
        context.setFillColor(red: 0.78, green: 0.72, blue: 0.62, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: 1080, height: 1440))
        let face = face(width: 660)
        context.translateBy(x: 540, y: 720)
        context.rotate(by: degrees * .pi / 180)
        let box = CGRect(x: -face.width / 2, y: -face.height / 2, width: face.width, height: face.height)
        context.draw(face, in: box)
        context.setFillColor(gray: 0, alpha: 1 - light)
        context.fill(box)
        return context.makeImage()!
    }

    /// A table with no card on it.
    public static func emptyTable() -> CGImage {
        let context = canvas(width: 1080, height: 1440)
        context.setFillColor(red: 0.78, green: 0.72, blue: 0.62, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: 1080, height: 1440))
        return context.makeImage()!
    }

    public static func write(_ image: CGImage, to url: URL) throws {
        guard let destination = CGImageDestinationCreateWithURL(url as CFURL, "public.png" as CFString, 1, nil) else {
            throw CocoaError(.fileWriteUnknown)
        }
        CGImageDestinationAddImage(destination, image, nil)
        guard CGImageDestinationFinalize(destination) else { throw CocoaError(.fileWriteUnknown) }
    }

    private static func canvas(width: Int, height: Int) -> CGContext {
        CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    }

    private static func draw(
        _ text: String, in context: CGContext, at point: CGPoint, size: CGFloat, gray: CGFloat = 0.05
    ) {
        let attributes: [NSAttributedString.Key: Any] = [
            NSAttributedString.Key(kCTFontAttributeName as String): CTFontCreateWithName(
                "Helvetica-Bold" as CFString, size, nil),
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): CGColor(gray: gray, alpha: 1),
        ]
        context.textPosition = point
        CTLineDraw(CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attributes)), context)
    }
}

/// A small seeded generator, so a seed always draws the same art.
struct SplitMix: RandomNumberGenerator {
    var seed: UInt64

    mutating func next() -> UInt64 {
        seed &+= 0x9E37_79B9_7F4A_7C15
        var value = seed
        value = (value ^ (value >> 30)) &* 0xBF58_476D_1CE4_E5B9
        value = (value ^ (value >> 27)) &* 0x94D0_49BB_1331_11EB
        return value ^ (value >> 31)
    }

    mutating func unit() -> CGFloat {
        CGFloat(next() >> 11) / CGFloat(1 << 53)
    }

    mutating func colour() -> CGColor {
        CGColor(red: unit(), green: unit(), blue: unit(), alpha: 1)
    }
}
