import Foundation
import Testing

import struct RiffleCore.Probe
import struct RiffleCore.ScanSettings
import func RiffleCore.calibrate

@testable import ScanCore

private let numbers = Numbers(
    threshold: 0.8, margin: 0.1, pictureWeight: 0.6, codeWeight: 0.2, numberWeight: 0.15, languageWeight: 0.05,
    codeVetoes: true, measured: false)

/// Four signed bytes, compared by their cosine.
private func bytes(_ values: Int8...) -> Data {
    Data(values.map { UInt8(bitPattern: $0) })
}

/// Alpha and first edition share their art, and the second card has art of its own.
private let references = [
    Reference(printing: Cards.alpha, finish: "normal", fingerprint: bytes(100, 0, 0, 0)),
    Reference(printing: Cards.first, finish: "normal", fingerprint: bytes(100, 0, 0, 0)),
    Reference(printing: Cards.two, finish: "normal", fingerprint: bytes(0, 100, 0, 0)),
]

private func files(_ numbers: Numbers = numbers) throws -> (index: Data, printings: Data) {
    try RecognitionIndex.build(
        game: "fab", modelVersion: "test-1", metric: "cosine", numbers: numbers, references: references)
}

private func index(_ numbers: Numbers = numbers) throws -> RecognitionIndex {
    let built = try files(numbers)
    return try RecognitionIndex(index: built.index, printings: built.printings)
}

private let asked = ScanSettings.askOnDoubt

@Suite("The recognition index, decided by the core")
struct IndexTests {
    @Test("A card like one printing alone is accepted as that printing")
    func accepted() throws {
        let verdict = try index().verdict(fingerprint: bytes(0, 100, 0, 0), text: [], settings: asked)
        #expect(verdict == .accepted(Candidate(Cards.two, score: 1)))
    }

    @Test("A card id shared by two editions with one art is asked about, with both editions offered")
    func lookAlike() throws {
        let verdict = try index().verdict(fingerprint: bytes(100, 5, 0, 0), text: ["AAA001"], settings: asked)
        guard case .asked(let candidates, let doubt) = verdict else {
            Issue.record("The two editions were not asked about: \(verdict).")
            return
        }
        #expect(candidates.map(\.printing) == [Cards.alpha, Cards.first])
        #expect(doubt == .lookAlike)
    }

    @Test("A code read from the card that names another printing than the picture is asked about")
    func codeVeto() throws {
        let verdict = try index().verdict(fingerprint: bytes(100, 5, 0, 0), text: ["BBB002 · C"], settings: asked)
        guard case .asked(let candidates, let doubt) = verdict else {
            Issue.record("The vetoed match was not asked about: \(verdict).")
            return
        }
        #expect(doubt == .codeVeto)
        #expect(candidates.map(\.printing).contains(Cards.two))
    }

    @Test("Text that names no card in the index changes nothing")
    func unknownCode() throws {
        let verdict = try index().verdict(
            fingerprint: bytes(0, 100, 0, 0), text: ["ZZZ999", "Some rules text"], settings: asked)
        #expect(verdict == .accepted(Candidate(Cards.two, score: 1)))
    }

    @Test("A card like no printing in the index is refused")
    func refused() throws {
        let verdict = try index().verdict(fingerprint: bytes(0, 0, 100, 0), text: [], settings: asked)
        #expect(verdict.decision == .refused)
    }

    @Test("The same card is decided differently by an index built with other numbers: the numbers are data")
    func numbersAreData() throws {
        var lenient = numbers
        lenient.margin = 0
        let card = bytes(100, 5, 0, 0)
        #expect(try index().verdict(fingerprint: card, text: [], settings: asked).decision == .asked)
        #expect(try index(lenient).verdict(fingerprint: card, text: [], settings: asked).decision == .accepted)
    }

    @Test("An index and its printings read back from a folder name the same game, method, and printings")
    func folder() throws {
        let built = try files()
        let folder = emptyFolder()
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try built.index.write(to: folder.appendingPathComponent(RecognitionIndex.indexFile))
        try built.printings.write(to: folder.appendingPathComponent(RecognitionIndex.printingsFile))
        let read = try RecognitionIndex(folder: folder)
        #expect(read.game == "fab")
        #expect(read.modelVersion == "test-1")
        #expect(Set(read.printings.values) == [Cards.alpha, Cards.first, Cards.two])
    }

    @Test("The index file holds fingerprints and printed codes, and no name")
    func noNames() throws {
        let built = try files()
        #expect(built.index.range(of: Data(Cards.alpha.name.utf8)) == nil)
        #expect(String(decoding: built.printings, as: UTF8.self).contains(Cards.alpha.name))
    }

    @Test("A product the printings file does not hold is reported, not guessed")
    func missingPrinting() throws {
        let index = try RecognitionIndex(index: files().index, printings: Data("{}".utf8))
        #expect(throws: ReadingError.self) {
            try index.verdict(fingerprint: bytes(0, 100, 0, 0), text: [], settings: asked)
        }
    }

    @Test("Two different printings under one product id are refused when the index is built")
    func sharedProduct() throws {
        var renamed = Cards.two
        renamed.name = "Another Name"
        let clash = references + [Reference(printing: renamed, finish: "normal", fingerprint: bytes(0, 0, 100, 0))]
        #expect(throws: ReadingError.self) {
            try RecognitionIndex.build(
                game: "fab", modelVersion: "test-1", metric: "cosine", numbers: numbers, references: clash)
        }
    }

    @Test("A file that is not an index is refused")
    func notAnIndex() {
        #expect(throws: ReadingError.self) {
            try RecognitionIndex(index: Data("not an index".utf8), printings: Data("{}".utf8))
        }
    }

    @Test("The numbers are read from JSON, as a starting file carries them")
    func numbersDecode() throws {
        let json = Data(
            #"{"threshold": 0.8, "margin": 0.1, "picture_weight": 0.6, "code_weight": 0.2, "number_weight": 0.15, "language_weight": 0.05, "code_vetoes": true, "measured": false}"#
                .utf8)
        #expect(try JSONDecoder().decode(Numbers.self, from: json) == numbers)
    }
}

@Suite("Measuring the threshold and the margin")
struct CalibrationTests {
    /// Known cards score 0.90 and up with a clear lead; a look-alike pair has a thin lead and
    /// is ranked wrongly once; a card outside the index scores 0.70. The core's vectors say
    /// what the measured numbers accept.
    let probes = [
        Probe(truth: Cards.two.productID, best: Cards.two.productID, score: 0.95, margin: 0.55),
        Probe(truth: Cards.two.productID, best: Cards.two.productID, score: 0.90, margin: 0.45),
        Probe(truth: Cards.alpha.productID, best: Cards.alpha.productID, score: 0.97, margin: 0.02),
        Probe(truth: Cards.alpha.productID, best: Cards.first.productID, score: 0.96, margin: 0.03),
        Probe(truth: nil, best: Cards.two.productID, score: 0.70, margin: 0.40),
    ]

    @Test("The measured numbers are the core's, and the weights and the veto are kept")
    func measured() throws {
        let measured = try #require(numbers.measured(on: probes))
        let calibration = calibrate(probes: probes)
        #expect(measured.threshold == calibration.threshold && measured.margin == calibration.margin)
        #expect(calibration.acceptedWrong == 0 && calibration.acceptedRight == 2)
        #expect(measured.measured)
        #expect(measured.pictureWeight == numbers.pictureWeight && measured.codeVetoes)
    }

    @Test("With no card ranked rightly there is nothing to measure")
    func nothingToMeasure() {
        #expect(numbers.measured(on: [probes[4]]) == nil)
        #expect(numbers.measured(on: []) == nil)
    }
}
