// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "RiffleScan",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "ScanCore", targets: ["ScanCore"]),
        .library(name: "ScanVision", targets: ["ScanVision"]),
        .library(name: "ScanFixtures", targets: ["ScanFixtures"]),
        .executable(name: "riffle-index", targets: ["riffle-index"]),
    ],
    // The core's Swift binding, which decides every scan against the core's recognition index.
    // Its library is generated: run `core/bindings/generate swift` from the repository's root first.
    dependencies: [.package(path: "../core/bindings/swift")],
    targets: [
        // Models, the store, the exports, and the scan session. Foundation and the core.
        .target(name: "ScanCore", dependencies: [.product(name: "RiffleCore", package: "swift")]),
        // The one recognition method: Vision finds the card, fingerprints it, and reads its text.
        .target(
            name: "ScanVision", dependencies: ["ScanCore", .product(name: "RiffleCore", package: "swift")],
            resources: [.process("Resources")]),
        .executableTarget(
            name: "riffle-index", dependencies: ["ScanVision", .product(name: "RiffleCore", package: "swift")]),
        // Drawn stand-ins for cards, shared by the package's tests and the app's interface tests.
        .target(
            name: "ScanFixtures", dependencies: ["ScanCore", .product(name: "RiffleCore", package: "swift")],
            path: "Tests/ScanFixtures"),
        .testTarget(
            name: "ScanCoreTests", dependencies: ["ScanCore", .product(name: "RiffleCore", package: "swift")]),
        .testTarget(
            name: "ScanVisionTests",
            dependencies: ["ScanVision", "ScanFixtures", .product(name: "RiffleCore", package: "swift")]),
    ]
)
