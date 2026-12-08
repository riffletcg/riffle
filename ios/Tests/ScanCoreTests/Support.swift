import Foundation

import enum RiffleCore.Condition
import struct RiffleCore.Holding
import struct RiffleCore.Moment
import struct RiffleCore.Printing

/// The `ios` folder, found from this file's place in it.
let iosFolder = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent()

/// A new, empty folder for one test's store.
func emptyFolder() -> URL {
    FileManager.default.temporaryDirectory.appendingPathComponent("riffle-tests-\(UUID().uuidString)")
}

/// A clock that moves one second forward each time it is read, from 2026-12-01T19:00:00-05:00.
final class TickingClock {
    private var next = Moment(milliseconds: 1_796_169_600_000, utcOffset: -18_000)

    func now() -> Moment {
        defer { next.milliseconds += 1000 }
        return next
    }
}

/// A printing held in a finish, normal unless named, and a condition, none unless named.
func held(_ printing: Printing, finish: String = "normal", condition: Condition? = nil) -> Holding {
    Holding(printing: printing, finish: finish, condition: condition)
}

enum Cards {
    static let alpha = Printing(
        game: "fab", cardId: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "alpha",
        collectorNumber: "001", language: "en")
    static let first = Printing(
        game: "fab", cardId: "AAA001", name: "Placeholder Card, the First", setCode: "AAA", edition: "first",
        collectorNumber: "001", language: "en")
    static let two = Printing(
        game: "fab", cardId: "BBB002", name: "Placeholder Card Two", setCode: "BBB", edition: "unlimited",
        collectorNumber: "002", pitch: 2, language: "en")
}
