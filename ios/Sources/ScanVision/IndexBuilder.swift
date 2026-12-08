import Foundation
import RiffleCore
import ScanCore

/// One labelled photo of a card.
public struct LabelledPhoto: Sendable {
    public var url: URL
    public var printing: Printing
    /// The finish, as `collection.csv` writes it, such as `normal`.
    public var finish: String

    public init(url: URL, printing: Printing, finish: String) {
        self.url = url
        self.printing = printing
        self.finish = finish
    }

    /// The name of the file of labels in a folder of photos.
    public static let manifestName = "manifest.csv"

    /// The columns of the manifest. The first five are required in every row.
    public static let columns = [
        "file", "card_id", "name", "set_code", "edition", "collector_number", "art_variation",
        "pitch", "finish", "language",
    ]

    /// Read a folder's manifest: one row per photo, with the labels the collection export needs.
    public static func all(in folder: URL) throws -> [LabelledPhoto] {
        let manifest = folder.appendingPathComponent(manifestName)
        guard let data = try? Data(contentsOf: manifest) else {
            throw ReadingError(description: "\(folder.path) has no \(manifestName).")
        }
        let records = CSV.read(data)
        guard let header = records.first, columns.prefix(5).allSatisfy(header.contains) else {
            throw ReadingError(
                description:
                    "\(manifestName) must start with a header row naming at least: \(columns.prefix(5).joined(separator: ", "))."
            )
        }
        return try records.dropFirst().enumerated().compactMap { offset, record in
            let row = Dictionary(zip(header, record)) { first, _ in first }
            func value(_ column: String) -> String? {
                row[column].map { $0.trimmingCharacters(in: .whitespaces) }.flatMap { $0.isEmpty ? nil : $0 }
            }
            if record.allSatisfy({ $0.trimmingCharacters(in: .whitespaces).isEmpty }) {
                return nil
            }
            func required(_ column: String) throws -> String {
                guard let text = value(column) else {
                    throw ReadingError(description: "\(manifestName), row \(offset + 2): \(column) is empty.")
                }
                return text
            }
            let pitch = try value("pitch").map { text -> UInt32 in
                guard let pitch = UInt32(text), (1...3).contains(pitch) else {
                    throw ReadingError(
                        description: "\(manifestName), row \(offset + 2): pitch is \(text), not 1, 2, or 3.")
                }
                return pitch
            }
            let url = folder.appendingPathComponent(try required("file"))
            guard FileManager.default.fileExists(atPath: url.path) else {
                throw ReadingError(
                    description: "\(manifestName), row \(offset + 2): \(url.lastPathComponent) is not in the folder.")
            }
            return LabelledPhoto(
                url: url,
                printing: Printing(
                    game: game, cardId: try required("card_id"), name: try required("name"),
                    setCode: try required("set_code"), edition: try required("edition"),
                    collectorNumber: value("collector_number"), artVariation: value("art_variation"),
                    pitch: pitch, language: value("language") ?? "en"),
                finish: value("finish") ?? "normal")
        }
    }
}

/// An index built from labelled photos: the core's file, the printings file, and the numbers
/// it was built with.
public struct IndexFiles: Sendable {
    public var index: Data
    public var printings: Data
    public var numbers: Numbers
    public var photos: Int

    /// Write the two files into a folder, where the app and `RecognitionIndex(folder:)` read them.
    public func write(to folder: URL) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try index.write(to: folder.appendingPathComponent(RecognitionIndex.indexFile), options: .atomic)
        try printings.write(to: folder.appendingPathComponent(RecognitionIndex.printingsFile), options: .atomic)
    }
}

public enum IndexBuilder {
    /// Build an index from labelled photos, and measure its threshold and margin on the same photos.
    ///
    /// Each photo is scored against an index of all the others. A photo whose printing has
    /// another photo left in the index should be accepted as that printing; a photo that was
    /// its printing's only one stands in for a card outside the index. When no printing has
    /// two photos nothing can be measured, and the unmeasured starting values are used.
    public static func build(from photos: [LabelledPhoto], log: (String) -> Void = { _ in }) throws -> IndexFiles {
        var references: [Reference] = []
        var texts: [[String]] = []
        for photo in photos {
            let picture = try CardReader.image(at: photo.url)
            let found = try CardReader.findCard(in: picture)
            if found == nil {
                log("No card outline found in \(photo.url.lastPathComponent); the whole photo is used.")
            }
            let card = found ?? .filling(picture)
            references.append(
                Reference(printing: photo.printing, finish: photo.finish, fingerprint: try fingerprint(card)))
            texts.append(try CardReader.text(on: card.flattened))
        }
        let starting = try startingNumbers()
        // An index whose threshold is 0 ranks every card, whatever the numbers to be measured.
        var ranking = starting
        (ranking.threshold, ranking.margin) = (0, 0)
        let probes = try references.indices.compactMap { held -> Probe? in
            var others = references
            let photo = others.remove(at: held)
            guard !others.isEmpty else { return nil }
            let built = try build(others, ranking)
            let index = try RecognitionIndex(index: built.index, printings: built.printings)
            let (best, score, margin) = try index.ranking(fingerprint: photo.fingerprint, text: texts[held])
            let truth = others.contains { isSamePrinting(a: $0.printing, b: photo.printing) } ? photo.printing : nil
            return Probe(truth: truth?.productID, best: best?.productID, score: score, margin: margin)
        }
        var numbers = starting
        if let measured = starting.measured(on: probes) {
            numbers = measured
        } else {
            log("No printing has two photos, so the threshold and margin are the unmeasured starting values.")
        }
        let (index, printings) = try build(references, numbers)
        return IndexFiles(index: index, printings: printings, numbers: numbers, photos: references.count)
    }

    /// Decide labelled photos that are not in the index, as the app would decide a camera frame.
    public static func verdicts(_ photos: [LabelledPhoto], with method: VisionMethod) throws -> [ScanCore.Verdict?] {
        try photos.map {
            try method.read(try CardReader.image(at: $0.url), cardFillsFrame: true, settings: .askOnDoubt)
        }
    }

    private static func build(_ references: [Reference], _ numbers: Numbers) throws -> (index: Data, printings: Data) {
        try RecognitionIndex.build(
            game: game, modelVersion: VisionMethod.fingerprint, metric: VisionMethod.metric, numbers: numbers,
            references: references)
    }

    /// The core's fingerprint of a found card, by the one method this build reads.
    static func fingerprint(_ card: FoundCard) throws -> Data {
        let reading = fingerprintCard(method: VisionMethod.fingerprint, card: try card.picture())
        guard let text = reading.fingerprint, let fingerprint = Data(base64URL: text) else {
            throw ReadingError(
                description:
                    "The core could not fingerprint the card: \(reading.problems.map(\.code).joined(separator: ", ")).")
        }
        return fingerprint
    }

    /// The numbers an index carries until its photos allow measuring them.
    static func startingNumbers() throws -> Numbers {
        guard let url = Bundle.module.url(forResource: "starting-numbers", withExtension: "json") else {
            throw ReadingError(description: "The starting numbers are missing from the build.")
        }
        return try JSONDecoder().decode(Numbers.self, from: Data(contentsOf: url))
    }
}
