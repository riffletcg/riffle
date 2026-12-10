import Foundation
import RiffleCore
import ScanCore
import ScanFixtures
import Testing

@testable import ScanVision

/// An index of the drawn photo folder, as the index tool builds it, built once.
private let files = Result {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("riffle-photos-\(UUID().uuidString)")
    try TestSet.writePhotoFolder(to: folder)
    return try IndexBuilder.build(from: LabelledPhoto.all(in: folder))
}
private let built = Result {
    let files = try files.get()
    return try VisionMethod(index: RecognitionIndex(index: files.index, printings: files.printings))
}

private func verdict(on card: DrawnCard) throws -> ScanCore.Verdict? {
    try built.get().read(card.frame(), cardFillsFrame: false, settings: .askOnDoubt)
}

@Suite("Recognition, from a frame to a decision", .serialized)
struct RecognitionTests {
    @Test("Each card with art of its own is identified without a question", arguments: TestSet.distinct.indices)
    func identified(number: Int) throws {
        let card = TestSet.distinct[number]
        guard case .accepted(let candidate) = try verdict(on: card) else {
            Issue.record("\(card.printing.cardId ?? "") was not accepted.")
            return
        }
        #expect(candidate.printing == card.printing)
    }

    @Test("A card in two editions with the same art is asked about, with both editions offered")
    func ambiguousPrintingIsAsked() throws {
        for card in [TestSet.alpha, TestSet.unlimited] {
            guard case .asked(let candidates, let doubt) = try verdict(on: card) else {
                Issue.record("\(card.printing.edition) was not asked about.")
                return
            }
            #expect(Set(candidates.map(\.printing)) == [TestSet.alpha.printing, TestSet.unlimited.printing])
            #expect(doubt == .lookAlike)
        }
    }

    @Test("A card outside the index is refused")
    func strangerIsRefused() throws {
        #expect(try verdict(on: TestSet.stranger)?.decision == .refused)
    }

    @Test("A card turned further, in dimmer light, is still identified", arguments: [-15.0, 20.0])
    func turned(degrees: Double) throws {
        let card = TestSet.distinct[2]
        let verdict = try built.get().read(
            card.frame(turnedBy: degrees, light: 0.7), cardFillsFrame: false, settings: .askOnDoubt)
        #expect(verdict?.offered?.printing == card.printing)
        #expect(verdict?.decision == .accepted)
    }

    @Test("A frame with no card in it is not a scan")
    func emptyTable() throws {
        #expect(try built.get().read(DrawnCard.emptyTable(), cardFillsFrame: false, settings: .askOnDoubt) == nil)
    }

    @Test("A card that fills the frame is read without looking for its outline")
    func cardFillsFrame() throws {
        let card = TestSet.distinct[0]
        let verdict = try built.get().read(card.face(), cardFillsFrame: true, settings: .askOnDoubt)
        #expect(verdict == .accepted(try #require(verdict?.offered)))
        #expect(verdict?.offered?.printing == card.printing)
    }

    @Test("The threshold and margin of an index built from two photos of each printing are measured")
    func numbersAreMeasured() throws {
        #expect(try files.get().numbers.measured)
    }

    @Test("An index made by another method is turned away")
    func otherMethod() throws {
        let other = try RecognitionIndex.build(
            game: "fab", modelVersion: "something-else-v9", metric: "cosine",
            numbers: try IndexBuilder.startingNumbers(),
            references: [Reference(printing: TestSet.stranger.printing, finish: "normal", fingerprint: Data([1, 2]))])
        let index = try RecognitionIndex(index: other.index, printings: other.printings)
        #expect(throws: ReadingError.self) { try VisionMethod(index: index) }
    }

    @Test("The index is the core's: 32 bytes for each photo, compared bit by bit, and no picture")
    func coreIndex() throws {
        let files = try files.get()
        let info = loadIndex(name: "recognition-tests", bytes: files.index)
        #expect(info.problems.isEmpty)
        #expect(info.modelVersion == "card-dct256-1")
        #expect(info.metric == "hamming")
        #expect(info.fingerprintBytes == 32)
        #expect(info.entries == UInt32(TestSet.indexed.count * 2))
        #expect(unloadIndex(name: "recognition-tests"))
        let printings = readPrintings(game: "fab", text: String(decoding: files.printings, as: UTF8.self))
        #expect(printings.problems.isEmpty)
        #expect(Set(printings.printings.map(\.printing)) == Set(TestSet.indexed.map(\.printing)))
        // Each printing names the card it is of, as the core names one: the editions of a card
        // are one card.
        let alpha = try #require(printings.printings.first { $0.printing == TestSet.alpha.printing })
        let unlimited = try #require(printings.printings.first { $0.printing == TestSet.unlimited.printing })
        #expect(!alpha.itemId.isEmpty)
        #expect(alpha.itemId == unlimited.itemId)
    }

    @Test("The fingerprint is the core's for the frame's pixels and the card's corners, the same each time")
    func coreFingerprint() throws {
        let card = try #require(try CardReader.findCard(in: TestSet.distinct[0].frame()))
        let made = try IndexBuilder.fingerprint(card)
        #expect(made.count == 32)
        #expect(try IndexBuilder.fingerprint(card) == made)
    }
}

@Suite("The folder of labelled photos")
struct ManifestTests {
    func folder(manifest: String, files: [String] = ["a.png"]) throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(
            "riffle-manifest-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try Data(manifest.utf8).write(to: folder.appendingPathComponent("manifest.csv"))
        for file in files {
            try Data().write(to: folder.appendingPathComponent(file))
        }
        return folder
    }

    @Test("A row gives a photo its printing, with every label the photo set carries")
    func fullRow() throws {
        let photos = try LabelledPhoto.all(
            in: folder(
                manifest: """
                    file,card_id,name,set_code,edition,collector_number,art_variation,pitch,finish,language
                    a.png,AAA001,"Placeholder Card, the First",AAA,alpha,001,extended-art,3,cold-foil,fr

                    """))
        #expect(
            photos.map(\.printing) == [
                Printing(
                    game: "fab", cardId: "AAA001", name: "Placeholder Card, the First", setCode: "AAA",
                    edition: "alpha", collectorNumber: "001", artVariation: "extended-art", pitch: 3, language: "fr")
            ])
        #expect(photos.map(\.finish) == ["cold-foil"])
    }

    @Test("The optional labels may be left out: a normal finish in English is assumed")
    func shortRow() throws {
        let photos = try LabelledPhoto.all(
            in: folder(manifest: "file,card_id,name,set_code,edition\na.png,AAA001,One,AAA,none\n"))
        #expect(
            photos.map(\.printing) == [
                Printing(game: "fab", cardId: "AAA001", name: "One", setCode: "AAA", edition: "none", language: "en")
            ])
        #expect(photos.map(\.finish) == ["normal"])
    }

    @Test(
        "A row that cannot be used is reported with its row number",
        arguments: [
            ("file,card_id,name,set_code,edition\nb.png,AAA001,One,AAA,none\n", "row 2: b.png is not in the folder"),
            ("file,card_id,name,set_code,edition\na.png,,One,AAA,none\n", "row 2: card_id is empty"),
            ("file,card_id,name,set_code,edition,pitch\na.png,AAA001,One,AAA,none,4\n", "row 2: pitch is 4"),
            ("file,card_id\na.png,AAA001\n", "must start with a header row"),
        ])
    func badRows(manifest: String, message: String) throws {
        let folder = try folder(manifest: manifest)
        let error = #expect(throws: ReadingError.self) { try LabelledPhoto.all(in: folder) }
        #expect(error?.description.contains(message) == true)
    }
}

@MainActor
@Suite("A session, from camera frames to the exported files", .serialized)
struct SessionTests {
    /// Hold a card in view for two frames, then take it away.
    func show(_ card: DrawnCard, to session: ScanSession) async {
        await session.process(card.frame())
        await session.process(card.frame())
        await session.process(DrawnCard.emptyTable())
    }

    @Test("The named test set: three cards saved unprompted, one asked about, one refused, all exported")
    func namedTestSet() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(
            "riffle-session-\(UUID().uuidString)")
        let session = ScanSession(store: try Store(in: folder), method: try built.get())
        for card in TestSet.distinct {
            await show(card, to: session)
            #expect(session.moment == .saved(Holding(printing: card.printing, finish: "normal")))
        }
        await show(TestSet.unlimited, to: session)
        guard case .question(let question) = session.moment else {
            Issue.record("The card in two editions was not asked about.")
            return
        }
        #expect(session.lots.count == 3)
        session.answer(try #require(question.alternatives.map(\.printing).first { $0.edition == "unlimited" }))
        await show(TestSet.stranger, to: session)
        #expect(session.scans.map(\.decision) == [.accepted, .accepted, .accepted, .asked, .refused])
        #expect(session.lots.map(\.holding.printing) == TestSet.distinct.map(\.printing) + [TestSet.unlimited.printing])

        let reopened = ScanSession(store: try Store(in: folder), method: try built.get())
        #expect(reopened.lots == session.lots)
        #expect(reopened.scans == session.scans)
        let collection = CSV.read(reopened.collectionFile)
        let trace = CSV.read(reopened.scanTraceFile)
        #expect(collection.count == 5)
        #expect(trace.count == 6)
        #expect(trace.dropFirst().map { $0[2] } == ["accepted", "accepted", "accepted", "asked", "refused"])
        #expect(trace.dropFirst().allSatisfy { $0[5] == "card-dct256-1" })
        #expect(trace.last?[6] == "")
    }

    @Test("A tap reads a card that fills the frame, with no outline to find")
    func tap() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(
            "riffle-session-\(UUID().uuidString)")
        let session = ScanSession(store: try Store(in: folder), method: try built.get())
        await session.process(TestSet.distinct[1].face(), tapped: true)
        #expect(session.lots.map(\.holding.printing) == [TestSet.distinct[1].printing])
    }
}
