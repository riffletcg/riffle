import Foundation
import Testing

import struct RiffleCore.IndexEntry
import struct RiffleCore.IndexSpec
import struct RiffleCore.Lot
import struct RiffleCore.Printing
import struct RiffleCore.ScanRecord
import struct RiffleCore.ScanSettings
import func RiffleCore.buildIndex
import func RiffleCore.collectionCsv
import func RiffleCore.scanTraceCsv

@testable import ScanCore

/// A printings file as the platform writes one for Magic: no card id, no edition, and a
/// collector number that may be missing.
private let magic = Data(
    #"""
    {
      "3f1c0b52-6d0e-5c43-9a57-0d2b8c1e7a10": {
        "name": "Llanowar Elves", "set_code": "M19", "collector_number": "314", "language": "en"
      },
      "9a4e2d71-1b3c-5f60-8e2d-4c7b9f0a6d21": {
        "name": "Llanowar Elves", "set_code": "DOM", "collector_number": null, "language": "ja"
      }
    }
    """#.utf8)

/// A printings file as the platform writes one for Flesh and Blood: its labels beside the
/// name, with `none` for the normal art and a pitch that may be missing.
private let fleshAndBlood = Data(
    #"""
    {
      "5d2a7c90-0e4f-5b18-a3c6-71e9d0b2f4a8": {
        "name": "Gilded Wing", "set_code": "TST", "collector_number": "020", "language": "en",
        "card_id": "TST020", "edition": "first", "art_variation": "extended_art", "pitch": 2
      },
      "c8b1e6f3-7a29-5d04-b5e1-2f6a8c3d9e17": {
        "name": "Stand-in One", "set_code": "TST", "collector_number": "001", "language": "en",
        "card_id": "TST001", "edition": "alpha", "art_variation": "none", "pitch": null
      }
    }
    """#.utf8)

/// An index whose entries name the products the platform's file names, each with its own picture.
private func index(game: String, products: [String]) throws -> Data {
    let entries = products.enumerated().map { offset, product in
        var picture = [UInt8](repeating: 0, count: 4)
        picture[offset] = 100
        return IndexEntry(
            productId: product, illustrationId: nil, finish: "normal", printedCode: nil, printedNumber: nil,
            lang: "en", fingerprint: Data(picture).base64URL)
    }
    let spec = IndexSpec(
        game: game, release: nil, modelVersion: "test-1", metric: "cosine", fingerprintBytes: 4, threshold: 0.8,
        margin: 0.1, pictureWeight: 1, codeWeight: 0, numberWeight: 0, languageWeight: 0, codeVetoes: false)
    return buildIndex(spec: spec, entries: entries).bytes
}

@Suite("Printings files as the platform writes them")
struct PlatformPrintingsTests {
    @Test("A Magic printing is read with no card id and no edition, and takes the index's game")
    func magicPrintings() throws {
        let products = ["3f1c0b52-6d0e-5c43-9a57-0d2b8c1e7a10", "9a4e2d71-1b3c-5f60-8e2d-4c7b9f0a6d21"]
        let read = try RecognitionIndex(index: index(game: "mtg", products: products), printings: magic)
        #expect(
            read.printings[products[0]]
                == Printing(
                    game: "mtg", name: "Llanowar Elves", setCode: "M19", collectorNumber: "314", language: "en"))
        #expect(read.printings[products[1]]?.collectorNumber == nil)
        #expect(read.printings[products[1]]?.language == "ja")
        let verdict = try read.verdict(fingerprint: Data([100, 0, 0, 0]), text: [], settings: .askOnDoubt)
        #expect(verdict == .accepted(Candidate(try #require(read.printings[products[0]]), score: 1)))
    }

    @Test("A Flesh and Blood printing keeps its labels, and its normal art reads as no art variation")
    func fleshAndBloodPrintings() throws {
        let products = ["5d2a7c90-0e4f-5b18-a3c6-71e9d0b2f4a8", "c8b1e6f3-7a29-5d04-b5e1-2f6a8c3d9e17"]
        let read = try RecognitionIndex(index: index(game: "fab", products: products), printings: fleshAndBlood)
        #expect(
            read.printings[products[0]]
                == Printing(
                    game: "fab", cardId: "TST020", name: "Gilded Wing", setCode: "TST", edition: "first",
                    collectorNumber: "020", artVariation: "extended_art", pitch: 2, language: "en"))
        #expect(
            read.printings[products[1]]
                == Printing(
                    game: "fab", cardId: "TST001", name: "Stand-in One", setCode: "TST", edition: "alpha",
                    collectorNumber: "001", language: "en"))
    }

    @Test("A Magic copy is exported with its game, and empty where Magic prints nothing")
    func magicExport() throws {
        let printing = Printing(
            game: "mtg", name: "Llanowar Elves", setCode: "M19", collectorNumber: "314", language: "en")
        let time = "2026-12-01T19:02:11.000-05:00"
        let lot = Lot(
            id: "0192f3a0-7c1e-7a10-8000-000000000001", holding: held(printing), quantity: 1, firstSaved: time,
            lastChanged: time, newestScan: nil)
        let row = try #require(CSV.read(Data(collectionCsv(lots: [lot]).text.utf8)).last)
        #expect(Array(row[1...5]) == ["mtg", "", "Llanowar Elves", "M19", ""])
        let scan = ScanRecord(
            id: "0192f3a0-7c1e-7a10-8000-000000000101", scannedAt: time, decision: .accepted, offered: held(printing),
            score: 1, method: "test-1", saved: held(printing), lotId: lot.id, corrected: false)
        let trace = try #require(CSV.read(Data(scanTraceCsv(scans: [scan]).text.utf8)).last)
        #expect(trace[3] == "/M19//314//normal")
    }
}
