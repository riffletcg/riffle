import Foundation
import ScanCore
import Testing

@Suite("The two exported files")
struct ExportTests {
    let lotOne = uuid("0192f3a0-7c1e-7a10-8000-000000000001")
    let lotTwo = uuid("0192f3a0-7c1e-7a10-8000-000000000002")
    let foilTwo = Holding(Cards.two, finish: .rainbowFoil)

    @Test("collection.csv is the contract's fixture, byte for byte")
    func collectionMatchesTheFixture() throws {
        let lots = [
            Lot(
                id: lotOne, holding: Holding(Cards.first, condition: .nearMint), quantity: 2,
                firstSaved: stamp("2026-12-01T19:02:11-05:00"), lastChanged: stamp("2026-12-01T19:04:30-05:00")),
            Lot(
                id: lotTwo, holding: foilTwo, quantity: 1,
                firstSaved: stamp("2026-12-01T19:03:05-05:00"), lastChanged: stamp("2026-12-01T19:03:40-05:00")),
        ]
        #expect(Export.collection(lots) == (try fixture("collection-v0.csv")))
    }

    @Test("scan-trace.csv is the contract's fixture, byte for byte")
    func scanTraceMatchesTheFixture() throws {
        var firstEditionTwo = Cards.two
        firstEditionTwo.edition = "first"
        let scans = [
            Scan(
                id: uuid("0192f3a0-7c1e-7a10-8000-000000000101"), scannedAt: stamp("2026-12-01T19:02:11-05:00"),
                decision: .accepted, offered: Holding(Cards.first), score: 0.97, method: "owner-index-v0",
                saved: Holding(Cards.first, condition: .nearMint), lotID: lotOne),
            Scan(
                id: uuid("0192f3a0-7c1e-7a10-8000-000000000102"), scannedAt: stamp("2026-12-01T19:03:05-05:00"),
                decision: .asked, offered: Holding(firstEditionTwo), score: 0.61, method: "owner-index-v0",
                saved: foilTwo, lotID: lotTwo),
            Scan(
                id: uuid("0192f3a0-7c1e-7a10-8000-000000000103"), scannedAt: stamp("2026-12-01T19:03:50-05:00"),
                decision: .refused, score: 0.12, method: "owner-index-v0"),
        ]
        #expect(Export.scanTrace(scans) == (try fixture("scan-trace-v0.csv")))
    }

    @Test("An empty collection exports its header row alone")
    func emptyCollection() {
        let text = String(decoding: Export.collection([]), as: UTF8.self)
        #expect(text.hasPrefix("lot_id,game,card_id,"))
        #expect(text.split(separator: "\n").count == 1)
    }

    @Test("A file starts with no byte-order mark and ends each record with one line feed")
    func framing() {
        let bytes = [UInt8](CSV.write([["a", "b"], ["c", "d"]]))
        #expect(bytes == Array("a,b\nc,d\n".utf8))
    }

    @Test(
        "A field is quoted only when it holds a comma, a quote, or a line break",
        arguments: [
            ("plain", "plain"),
            ("", ""),
            ("with space", "with space"),
            ("a,b", "\"a,b\""),
            ("say \"hi\"", "\"say \"\"hi\"\"\""),
            ("two\nlines", "\"two\nlines\""),
            ("carriage\rreturn", "\"carriage\rreturn\""),
            ("\"", "\"\"\"\""),
            ("Ünïcödé, 日本語", "\"Ünïcödé, 日本語\""),
        ])
    func quoting(field: String, written: String) {
        #expect(String(decoding: CSV.write([[field, "x"]]), as: UTF8.self) == "\(written),x\n")
    }

    @Test("What is written reads back the same, whatever the fields hold")
    func roundTrip() {
        let records = [["a,b", "say \"hi\"", ""], ["two\r\nlines", "\"", "plain"], ["", "", ""]]
        #expect(CSV.read(CSV.write(records)) == records)
    }

    @Test("A file with carriage returns, a byte-order mark, and no last line break is still read")
    func lenientReading() {
        #expect(CSV.read(Data("\u{FEFF}a,b\r\n\"c,1\",d".utf8)) == [["a", "b"], ["c,1", "d"]])
    }

    @Test("A scan counts as corrected only when the saved printing or finish differs from the offer")
    func corrected() {
        func scan(offered: Holding?, saved: Holding?) -> Scan {
            Scan(id: UUID(), scannedAt: Timestamp(), decision: .asked, offered: offered, method: "m", saved: saved)
        }
        #expect(!scan(offered: Holding(Cards.alpha), saved: Holding(Cards.alpha)).corrected)
        #expect(!scan(offered: Holding(Cards.alpha), saved: Holding(Cards.alpha, condition: .damaged)).corrected)
        #expect(scan(offered: Holding(Cards.alpha), saved: Holding(Cards.first)).corrected)
        #expect(scan(offered: Holding(Cards.alpha), saved: Holding(Cards.alpha, finish: .coldFoil)).corrected)
        #expect(scan(offered: nil, saved: Holding(Cards.alpha)).corrected)
        #expect(!scan(offered: Holding(Cards.alpha), saved: nil).corrected)
    }
}

@Suite("Ids and times")
struct IdentityTests {
    @Test("A new id is a version 7 UUID that carries its time in its first 48 bits")
    func versionSeven() {
        let moment = stamp("2026-12-01T19:02:11-05:00")
        let id = UUID.v7(at: moment)
        let bytes = withUnsafeBytes(of: id.uuid) { Array($0) }
        #expect(bytes[6] >> 4 == 7)
        #expect(bytes[8] >> 6 == 0b10)
        #expect(bytes.prefix(6).reduce(Int64(0)) { $0 << 8 | Int64($1) } == moment.milliseconds)
    }

    @Test("Ids made later sort later, and no two are alike")
    func ordering() {
        let clock = TickingClock()
        let ids = (0..<200).map { _ in UUID.v7(at: clock.now()).text }
        #expect(ids == ids.sorted())
        #expect(Set((0..<200).map { _ in UUID.v7() }).count == 200)
    }

    @Test("An id is written in lowercase with hyphens")
    func textForm() {
        #expect(uuid("0192F3A0-7C1E-7A10-8000-000000000001").text == "0192f3a0-7c1e-7a10-8000-000000000001")
    }

    @Test(
        "A time is written in RFC 3339 with the offset it was recorded in",
        arguments: ["2026-12-01T19:02:11-05:00", "2027-01-01T00:00:00+13:45", "2026-12-31T23:59:59Z"])
    func rfc3339(text: String) {
        #expect(stamp(text).rfc3339 == text)
    }

    @Test("A time kept to the millisecond reads back the same", arguments: [0, 7, 250, 999])
    func exact(milliseconds: Int64) {
        let moment = Timestamp(milliseconds: 1_764_633_731_000 + milliseconds, utcOffset: -18_000)
        #expect(Timestamp(rfc3339: moment.exact) == moment)
        #expect(moment.exact.hasSuffix(String(format: ".%03lld-05:00", milliseconds)))
    }

    @Test("The same instant in two places is stored as the same UTC time")
    func storedInUTC() {
        #expect(stamp("2026-12-01T19:02:11-05:00").milliseconds == stamp("2026-12-02T00:02:11Z").milliseconds)
    }
}
