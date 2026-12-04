import Foundation
import ScanCore

/// The `ios` folder, found from this file's place in it.
let iosFolder = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent()

func fixture(_ name: String) throws -> Data {
    try Data(contentsOf: iosFolder.appendingPathComponent("contracts/fixtures/\(name)"))
}

func uuid(_ text: String) -> UUID {
    UUID(uuidString: text)!
}

func stamp(_ text: String) -> Timestamp {
    Timestamp(rfc3339: text)!
}

/// A new, empty folder for one test's store.
func emptyFolder() -> URL {
    FileManager.default.temporaryDirectory.appendingPathComponent("riffle-tests-\(UUID().uuidString)")
}

/// A clock that moves one second forward each time it is read.
final class TickingClock {
    private var next: Timestamp

    init(from text: String = "2026-12-01T19:00:00-05:00") {
        next = stamp(text)
    }

    func now() -> Timestamp {
        defer { next.milliseconds += 1000 }
        return next
    }
}

enum Cards {
    static let alpha = Printing(
        cardID: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "alpha", collectorNumber: "001")
    static let first = Printing(
        cardID: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "first", collectorNumber: "001")
    static let two = Printing(
        cardID: "BBB002", name: "Placeholder Card Two", setCode: "BBB", edition: "unlimited", collectorNumber: "002",
        pitch: 2)
}
