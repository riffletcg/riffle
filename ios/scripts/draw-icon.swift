// Draws the app's icon: three white arches on the brand's purple.
// Run from the ios folder: swift scripts/draw-icon.swift App/Riffle/Assets.xcassets/AppIcon.appiconset/icon.png
import CoreGraphics
import Foundation
import ImageIO

let side = 1024
// The App Store takes an icon with no transparency, so the bitmap has no alpha channel.
let context = CGContext(
    data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
context.setFillColor(red: 168 / 255, green: 85 / 255, blue: 247 / 255, alpha: 1)
context.fill(CGRect(x: 0, y: 0, width: side, height: side))
context.setStrokeColor(gray: 1, alpha: 1)
context.setLineWidth(56)
context.setLineCap(.round)
for radius in [130.0, 240.0, 350.0] {
    context.move(to: CGPoint(x: 512 - radius, y: 300))
    context.addLine(to: CGPoint(x: 512 - radius, y: 420))
    context.addArc(center: CGPoint(x: 512, y: 420), radius: radius, startAngle: .pi, endAngle: 0, clockwise: true)
    context.addLine(to: CGPoint(x: 512 + radius, y: 300))
    context.strokePath()
}
let url = URL(fileURLWithPath: CommandLine.arguments[1])
let destination = CGImageDestinationCreateWithURL(url as CFURL, "public.png" as CFString, 1, nil)!
CGImageDestinationAddImage(destination, context.makeImage()!, nil)
precondition(CGImageDestinationFinalize(destination), "The icon could not be written.")
