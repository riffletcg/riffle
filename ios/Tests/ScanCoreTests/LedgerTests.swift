import Foundation
import Testing

import struct RiffleCore.Money
import struct RiffleCore.NewScan

@testable import ScanCore

/// The ledger and its gains are the core's, and are tested once, in Rust; these check that the
/// store hands the core a lot, its copies, and their price, and reads back what it worked out.
@Suite("Money in the ledger")
struct LedgerTests {
    let folder = emptyFolder()
    let clock = TickingClock()

    @Test("Copies bought and sold with a price give a gain, and a lot sold out still names its card")
    func priced() throws {
        let store = try Store(in: folder, now: clock.now)
        try store.record(NewScan(decision: .accepted, offered: held(Cards.two), score: 0.97, method: "m-v1"))
        let lot = try #require(try store.saved().lots.first)
        try store.count(lot, by: 2, paid: Money(amount: "12.50", currency: "USD"), on: "2025-01-10")
        #expect(try store.saved().lots.first?.quantity == 3)

        // The oldest copies go first: the two bought, then the one scanned, which has no cost.
        try store.count(lot, by: -3, paid: Money(amount: "30", currency: "USD"), on: "2027-01-05")
        #expect(try store.saved().lots.isEmpty)
        let gains = store.gains()
        let bought = try #require(gains.lots.first { $0.acquiredOn == "2025-01-10" })
        #expect(
            (bought.quantity, bought.cost, bought.proceeds, bought.gain, bought.longTerm) == (
                2, Money(amount: "12.5", currency: "USD"), Money(amount: "20", currency: "USD"),
                Money(amount: "7.5", currency: "USD"), true
            ))
        #expect(gains.lots.allSatisfy { $0.holding == held(Cards.two) })
    }

    @Test("Money the ledger cannot keep exactly is refused with the core's reason, and nothing is written")
    func refused() throws {
        let store = try Store(in: folder, now: clock.now)
        try store.record(NewScan(decision: .accepted, offered: held(Cards.two), score: 0.97, method: "m-v1"))
        let lot = try #require(try store.saved().lots.first)
        let refusal = #expect(throws: StoreError.self) {
            try store.count(lot, by: 1, paid: Money(amount: "0.0000001", currency: "USD"))
        }
        #expect(refusal?.problem.code == "ledger.amount_invalid")
        #expect(try store.saved().lots.first?.quantity == 1)
    }

    @Test("A copy moved to another holding opens its lot, and moved out of the collection leaves no lot")
    func moved() throws {
        let store = try Store(in: folder, now: clock.now)
        try store.record(NewScan(decision: .accepted, offered: held(Cards.two), score: 0.97, method: "m-v1"))
        let lot = try #require(try store.saved().lots.first)
        try store.count(lot, by: 1, paid: nil)
        try store.move(1, from: lot, to: held(Cards.two, finish: "rainbow-foil"))
        #expect(try store.saved().lots.map { "\($0.holding.finish) \($0.quantity)" } == ["normal 1", "rainbow-foil 1"])
        try store.move(1, from: lot, to: nil)
        #expect(try store.saved().lots.map(\.holding.finish) == ["rainbow-foil"])
        #expect(store.gains().lots.isEmpty)
    }
}
