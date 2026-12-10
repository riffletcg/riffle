// swift-tools-version: 6.0
import PackageDescription

// The Swift sources and the XCFramework are generated: run `core/bindings/generate swift` first.
let package = Package(
    name: "RiffleCore",
    // The tests use the Swift Testing library, which needs macOS 14. The core's C is
    // compiled for these two systems by `core/bindings/generate`.
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "RiffleCore", targets: ["RiffleCore"])
    ],
    targets: [
        .binaryTarget(name: "RiffleCoreFFI", path: "RiffleCoreFFI.xcframework"),
        .target(name: "RiffleCore", dependencies: ["RiffleCoreFFI"]),
        .testTarget(name: "RiffleCoreTests", dependencies: ["RiffleCore"]),
    ]
)
