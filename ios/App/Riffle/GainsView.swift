import RiffleCore
import ScanCore
import SwiftUI

/// The gains and losses of the copies sold, as the core works them out from the ledger: how,
/// the totals of each year and currency, held a year or less and held longer, then each sale,
/// and that none of it is tax advice.
///
/// The gains are worked out once, as the screen opens, so it shows them whole from its first
/// frame and nothing moves after.
struct GainsView: View {
    let gains: Gains
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Text(
                        "A gain is what you got for copies less what they cost. Copies are taken from a lot oldest first (first in, first out), unless a sale names the purchase its copies came from. Other countries may count differently, for example by the average cost of the copies held. Copies held for more than a year are long term. Copies sold or bought without a price have an unknown cost or gain, never zero. It is worked out on your device from what you recorded."
                    )
                }
                if gains.lots.isEmpty {
                    Text(
                        "Nothing has been sold yet. Record a sale with Bought or sold on a card's row, with its price, and its gain or loss is worked out here."
                    )
                }
                if !gains.totals.isEmpty {
                    Section("Totals by year") {
                        ForEach(Array(gains.totals.enumerated()), id: \.offset) { _, total in
                            TotalRow(total: total)
                        }
                    }
                }
                if !gains.lots.isEmpty {
                    Section("Each sale") {
                        ForEach(Array(gains.lots.enumerated()), id: \.offset) { _, sale in
                            SaleRow(sale: sale)
                        }
                    }
                }
                if !gains.problems.isEmpty {
                    Section("What could not be worked out") {
                        CoreProblems(problems: gains.problems)
                    }
                }
                // A row, not a footer: the system's footer grey reads below 4.5 to 1.
                Section {
                    Text(
                        "This is a record of what you entered, worked out as described above. It is not tax advice. Tax rules differ by country, and many treat collectibles differently from shares, so check with your tax authority or a tax professional before you file."
                    )
                    .font(.footnote)
                    .accessibilityIdentifier("not-advice")
                }
            }
            .screenStyle()
            .navigationTitle("Gains and losses")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                        .accessibilityIdentifier("done")
                }
            }
        }
    }
}

/// One year's copies in one currency, held a year or less or held longer.
private struct TotalRow: View {
    let total: GainTotal

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: "\(total.year), \(total.currency)").font(.headline)
            Text(heldFor(total.longTerm)).font(.subheadline)
            LabeledContent("Copies", value: Int(total.quantity), format: .number)
            LabeledContent("Got for them", value: money(total.proceeds, total.currency))
            LabeledContent("They cost", value: money(total.cost, total.currency))
            LabeledContent("Gain or loss", value: money(total.gain, total.currency)).font(.body.bold())
        }
        .accessibilityElement(children: .combine)
    }
}

/// The copies of one acquisition one sale took.
private struct SaleRow: View {
    let sale: LotGain

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let holding = sale.holding {
                PrintingText(printing: holding.printing)
            } else {
                Text("Copies of a lot no longer kept").font(.headline)
            }
            Text("Sold \(shownDay(sale.disposedOn))")
            if let acquired = sale.acquiredOn {
                Text("Acquired \(shownDay(acquired))")
            } else {
                Text("Acquired on a day not recorded")
            }
            Text(heldFor(sale.longTerm))
            LabeledContent("Copies", value: Int(sale.quantity), format: .number)
            LabeledContent("Got for them", value: sale.proceeds.map(shown) ?? String(localized: "Not known"))
            LabeledContent("They cost", value: sale.cost.map(shown) ?? String(localized: "Not known"))
            LabeledContent("Gain or loss", value: sale.gain.map(shown) ?? String(localized: "Not known"))
        }
        .accessibilityElement(children: .combine)
    }
}

/// How long copies were held: more than a year, a year or less, or not known.
private func heldFor(_ longTerm: Bool?) -> LocalizedStringKey {
    switch longTerm {
    case true?: "Held more than a year"
    case false?: "Held a year or less"
    case nil: "Held for a time not known"
    }
}

/// An amount of money in its currency, as the person's language writes it, to the currency's
/// own places, rounded half to even as the core rounds.
private func money(_ amount: String, _ currency: String) -> String {
    Decimal(string: amount, locale: Locale(identifier: "en_US_POSIX"))?.formatted(
        .currency(code: currency).rounded(rule: .toNearestOrEven)) ?? "\(amount) \(currency)"
}

private func shown(_ value: Money) -> String {
    money(value.amount, value.currency)
}

/// A day as the core writes one, `YYYY-MM-DD`, as the person's language writes a date.
func shownDay(_ day: String) -> String {
    let reader = DateFormatter()
    reader.locale = Locale(identifier: "en_US_POSIX")
    reader.timeZone = TimeZone(identifier: "UTC")
    reader.dateFormat = "yyyy-MM-dd"
    guard let date = reader.date(from: day) else { return day }
    var style = Date.FormatStyle(date: .long, time: .omitted)
    style.timeZone = TimeZone(identifier: "UTC")!
    return date.formatted(style)
}
