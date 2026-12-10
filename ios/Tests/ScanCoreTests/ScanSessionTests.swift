import CoreGraphics
import Foundation
import Testing

import struct RiffleCore.ScanSettings

@testable import ScanCore

/// A method that knows three printings and is never asked to look at a frame.
private struct FixedMethod: RecognitionMethod {
    let name = "fixed-v1"
    let printings = [Cards.alpha, Cards.first, Cards.two]

    func read(_ frame: CGImage, cardFillsFrame: Bool, settings: ScanSettings) throws -> Verdict? { nil }
}

private let clear = Verdict.accepted(Candidate(Cards.two, score: 0.95))
private let close = Verdict.asked(
    [Candidate(Cards.alpha, score: 0.93), Candidate(Cards.first, score: 0.91)], .lookAlike)
private let unknown = Verdict.refused(bestScore: 0.2)

@MainActor
@Suite("A scan session")
struct ScanSessionTests {
    let folder = emptyFolder()

    func session(method: (any RecognitionMethod)? = FixedMethod()) throws -> ScanSession {
        ScanSession(store: try Store(in: folder), method: method)
    }

    /// Show the session the same card for two frames, then an empty table.
    func show(_ session: ScanSession, _ verdict: Verdict) {
        session.take(verdict)
        session.take(verdict)
        session.take(nil)
    }

    @Test("A clear card is saved with no question, in the session's finish and condition")
    func accepted() throws {
        let session = try session()
        session.finish = "rainbow-foil"
        session.condition = .nearMint
        show(session, clear)
        let saved = held(Cards.two, finish: "rainbow-foil", condition: .nearMint)
        #expect(session.moment == .saved(saved))
        #expect(session.lots.map(\.holding) == [saved])
        #expect(session.scans.map(\.decision) == [.accepted])
        #expect(session.scans.map(\.method) == ["fixed-v1"])
    }

    @Test("A look-alike pair opens a question and saves nothing until it is answered")
    func asked() throws {
        let session = try session()
        show(session, close)
        guard case .question(let question) = session.moment else {
            Issue.record("No question was asked.")
            return
        }
        #expect(question.alternatives.map(\.printing) == [Cards.alpha, Cards.first])
        #expect(question.doubt == .lookAlike)
        #expect(session.lots.isEmpty)
        session.answer(Cards.first)
        #expect(session.lots.map(\.holding) == [held(Cards.first)])
        #expect(session.scans.map(\.decision) == [.asked])
        #expect(session.scans.map(\.offered) == [held(Cards.alpha)])
        #expect(session.scans.map(\.corrected) == [true])
    }

    @Test("Answering with the printing offered first is not a correction")
    func answeredAsOffered() throws {
        let session = try session()
        show(session, close)
        session.answer(Cards.alpha)
        #expect(session.scans.map(\.corrected) == [false])
    }

    @Test("While a question is open, the frames that follow are ignored")
    func questionHoldsTheSession() throws {
        let session = try session()
        show(session, close)
        show(session, clear)
        #expect(session.scans.count == 1)
    }

    @Test("A question that is skipped saves nothing and stays in the trace")
    func skipped() throws {
        let session = try session()
        show(session, close)
        session.skip()
        #expect(session.lots.isEmpty)
        #expect(session.scans.map(\.decision) == [.asked])
        #expect(session.scans.map(\.saved) == [nil])
        #expect(session.moment == .looking)
    }

    @Test("A card the index does not hold is refused, and saved only if a person types it")
    func refused() throws {
        let session = try session()
        show(session, unknown)
        #expect(session.lots.isEmpty)
        #expect(session.scans.map(\.decision) == [.refused])
        session.save(held(Cards.two))
        #expect(session.lots.map(\.holding) == [held(Cards.two)])
        #expect(session.scans.map(\.decision) == [.refused])
        #expect(session.scans.map(\.corrected) == [true])
    }

    @Test("A stack of the same card counts one copy per time it comes into view, or per tap")
    func stack() throws {
        let session = try session()
        show(session, clear)
        show(session, clear)
        session.take(clear)
        session.take(clear)
        session.take(clear)
        session.take(clear, tapped: true)
        #expect(session.lots.map(\.quantity) == [4])
    }

    @Test("With no index every card is typed, and the trace says the method was manual")
    func manual() throws {
        let session = try session(method: nil)
        session.take(clear)
        session.take(clear)
        #expect(session.scans.isEmpty)
        session.save(held(Cards.alpha, finish: "cold-foil"))
        #expect(session.lots.map(\.holding) == [held(Cards.alpha, finish: "cold-foil")])
        #expect(session.scans.map(\.method) == ["manual"])
        #expect(session.scans.map(\.decision) == [.asked])
        #expect(session.scans.map(\.offered) == [nil])
    }

    @Test("Correcting a lot moves one copy, and the lot's other copies stay")
    func correcting() throws {
        let session = try session()
        show(session, clear)
        show(session, clear)
        session.correct(session.lots[0], to: held(Cards.two, finish: "cold-foil"))
        #expect(session.lots.map(\.holding) == [held(Cards.two), held(Cards.two, finish: "cold-foil")])
        #expect(session.lots.map(\.quantity) == [1, 1])
    }

    @Test("A card just saved can be corrected from the scan screen, which then shows the correction")
    func correctingTheLastSaved() throws {
        let session = try session()
        show(session, clear)
        session.correct(session.lots[0], to: held(Cards.two, finish: "rainbow-foil"))
        #expect(session.moment == .saved(held(Cards.two, finish: "rainbow-foil")))
        session.removeCopy(from: session.lots[0])
        #expect(session.moment == .looking)
    }

    @Test("Taking a copy out lowers the lot's quantity, and the last copy takes the lot with it")
    func removing() throws {
        let session = try session()
        show(session, clear)
        show(session, clear)
        session.removeCopy(from: session.lots[0])
        #expect(session.lots.map(\.quantity) == [1])
        session.removeCopy(from: session.lots[0])
        #expect(session.lots.isEmpty)
        #expect(session.scans.count == 2)
    }

    @Test("The printings offered for a correction share the lot's card id or name")
    func alternatives() throws {
        #expect(try session().alternatives(to: Cards.alpha) == [Cards.first])
        #expect(try session().alternatives(to: Cards.two).isEmpty)
        #expect(try session(method: nil).alternatives(to: Cards.alpha).isEmpty)
    }

    @Test("The scan settings, finish, condition, and first-run mark are kept across a reopening")
    func remembered() throws {
        do {
            let session = try session()
            #expect(session.settings == .askOnDoubt)
            #expect(session.finish == "normal")
            #expect(session.condition == nil)
            #expect(!session.welcomed)
            session.settings.mode = .firstMatch
            session.settings.setLock = "BBB"
            session.settings.languageLock = "en"
            session.finish = "cold-foil"
            session.condition = .lightlyPlayed
            session.welcomed = true
        }
        let reopened = try session()
        #expect(reopened.settings == ScanSettings(mode: .firstMatch, setLock: "BBB", languageLock: "en", candidates: 3))
        #expect(reopened.finish == "cold-foil")
        #expect(reopened.condition == .lightlyPlayed)
        #expect(reopened.welcomed)
        #expect(reopened.problem == nil)
    }

    @Test("The sets and languages a scan can be limited to are the index's, and the limit in place")
    func lockable() throws {
        let indexed = try session()
        #expect(indexed.lockableSets == ["AAA", "BBB"])
        #expect(indexed.lockableLanguages == ["en"])
        indexed.settings.setLock = "CCC"
        #expect(indexed.lockableSets == ["AAA", "BBB", "CCC"])
        #expect(try session(method: nil).lockableSets == ["CCC"])
    }

    @Test("The exported files are what the store holds")
    func exports() throws {
        let session = try session()
        show(session, clear)
        show(session, unknown)
        #expect(CSV.read(session.collectionFile).count == 2)
        #expect(CSV.read(session.scanTraceFile).count == 3)
    }
}
