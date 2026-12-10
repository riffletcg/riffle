import Foundation
import ScanCore

/// The named test set: cards the index holds, a pair it cannot tell apart, and a stranger.
public enum TestSet {
    /// Three cards with art of their own. Each should be identified without a question.
    public static let distinct = [
        DrawnCard("TST001", "Stand-in One", art: 11),
        DrawnCard("TST002", "Stand-in Two", art: 22),
        DrawnCard("TST003", "Stand-in Three", art: 33),
    ]

    /// One card in two editions. They share their id, name, and art, and differ only in the
    /// last mark of the footer, so the scanner should ask which it is.
    public static let alpha = DrawnCard("TST004", "Stand-in Four", edition: "alpha", art: 44, footer: "TST004 A")
    public static let unlimited = DrawnCard(
        "TST004", "Stand-in Four", edition: "unlimited", art: 44, footer: "TST004 U")

    /// A card the index does not hold. It should be refused.
    public static let stranger = DrawnCard("ZZZ999", "Stranger", art: 99)

    public static let indexed = distinct + [alpha, unlimited]

    /// Write a folder of labelled photos of the indexed cards, as the index tool reads it:
    /// two photos of each printing, so the thresholds can be measured.
    public static func writePhotoFolder(to folder: URL) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var rows = [["file", "card_id", "name", "set_code", "edition", "collector_number", "finish", "language"]]
        for (number, card) in indexed.enumerated() {
            for (take, image) in [card.face(), card.frame(turnedBy: -2, light: 0.95)].enumerated() {
                let file = "card-\(number)-\(take).png"
                try DrawnCard.write(image, to: folder.appendingPathComponent(file))
                rows.append([
                    file, card.printing.cardId ?? "", card.printing.name, card.printing.setCode,
                    card.printing.edition ?? "", card.printing.collectorNumber ?? "", "normal", "en",
                ])
            }
        }
        // No label of the test set holds a comma, a quote, or a line break, so none is quoted.
        let manifest = rows.map { $0.joined(separator: ",") + "\n" }.joined()
        try Data(manifest.utf8).write(to: folder.appendingPathComponent("manifest.csv"))
    }
}
