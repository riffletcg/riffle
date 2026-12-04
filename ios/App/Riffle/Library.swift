import Foundation
import ScanCore
import ScanVision

/// Where the app keeps its files on the phone, and how it finds its recognition index.
struct Library {
    /// The app's own folder. The interface tests point it somewhere empty.
    let home: URL
    /// A folder of pictures to use in place of the camera, when the interface tests name one.
    let testFrames: URL?

    init(environment: [String: String] = ProcessInfo.processInfo.environment) {
        home =
            environment["RIFFLE_HOME"].map { URL(fileURLWithPath: $0) }
            ?? URL.applicationSupportDirectory.appendingPathComponent("Riffle")
        testFrames = environment["RIFFLE_FRAMES"].map { URL(fileURLWithPath: $0) }
    }

    var storeFolder: URL { home.appendingPathComponent("Store") }
    private var importedIndex: URL { home.appendingPathComponent("Index") }

    /// The recognition method for the index in use: one loaded from Files if there is one,
    /// else one built into the app, else none, and then every card is typed by hand.
    func method() throws -> VisionMethod? {
        let bundled = Bundle.main.url(forResource: "recognition", withExtension: "index")?.deletingLastPathComponent()
        let imported = FileManager.default.fileExists(atPath: importedIndex.path) ? importedIndex : nil
        return try (imported ?? bundled).map { try VisionMethod(index: RecognitionIndex(folder: $0)) }
    }

    /// Check an index's two files picked in Files, and keep a copy for the next launches.
    func importIndex(from picked: [URL]) throws -> VisionMethod {
        func file(_ name: String) throws -> Data {
            guard let url = picked.first(where: { $0.lastPathComponent == name }) else {
                throw ReadingError(
                    description: "Choose both \(RecognitionIndex.indexFile) and \(RecognitionIndex.printingsFile).")
            }
            let scoped = url.startAccessingSecurityScopedResource()
            defer {
                if scoped {
                    url.stopAccessingSecurityScopedResource()
                }
            }
            return try Data(contentsOf: url)
        }
        let (index, printings) = (try file(RecognitionIndex.indexFile), try file(RecognitionIndex.printingsFile))
        let method = try VisionMethod(index: RecognitionIndex(index: index, printings: printings))
        try FileManager.default.createDirectory(at: importedIndex, withIntermediateDirectories: true)
        try index.write(to: importedIndex.appendingPathComponent(RecognitionIndex.indexFile), options: .atomic)
        try printings.write(to: importedIndex.appendingPathComponent(RecognitionIndex.printingsFile), options: .atomic)
        return method
    }
}
