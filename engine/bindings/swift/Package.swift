// swift-tools-version: 6.0
import PackageDescription

// The Swift sources and the XCFramework are generated: run `engine/bindings/generate swift` first.
let package = Package(
    name: "RiffleEngine",
    // The tests use the Swift Testing library, which needs macOS 14. The engine is compiled
    // for these two systems by `engine/bindings/generate`.
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "RiffleEngine", targets: ["RiffleEngine"])
    ],
    targets: [
        .binaryTarget(name: "RiffleEngineFFI", path: "RiffleEngineFFI.xcframework"),
        .target(name: "RiffleEngine", dependencies: ["RiffleEngineFFI"]),
        .testTarget(name: "RiffleEngineTests", dependencies: ["RiffleEngine"]),
    ]
)
