import RiffleCore
import ScanCore
import SwiftUI

/// Copies of one lot bought or sold, on a day, with what was paid or got for them. A price
/// writes the money into the ledger, from which the gains and losses are worked out.
struct CopiesForm: View {
    let lot: Lot
    @Environment(ScanSession.self) private var session
    @Environment(\.dismiss) private var dismiss
    @State private var sold = false
    @State private var copies = 1
    @State private var price: Decimal?
    @State private var currency = CurrencyField.regional
    @State private var day = Date.now

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    PrintingText(printing: lot.holding.printing)
                    // Each choice is a row of its own, so neither is cut short at any text size.
                    Picker("What happened", selection: $sold) {
                        Text("I bought more").tag(false)
                        Text("I sold some").tag(true)
                    }
                    .pickerStyle(.inline)
                    .accessibilityIdentifier("what-happened")
                    Stepper(value: $copies, in: 1...(sold ? Int(lot.quantity) : 9_999)) {
                        Text("\(copies) copies")
                    }
                    .accessibilityIdentifier("copies")
                    DatePicker("On", selection: $day, in: ...Date.now, displayedComponents: .date)
                }
                Section {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(priceLabel).font(.subheadline)
                            .accessibilityHidden(true)
                        // A placeholder's grey reads at less than 4.5 to 1, so the field shows none.
                        TextField(priceLabel, value: $price, format: .number, prompt: Text(verbatim: ""))
                            .keyboardType(.decimalPad)
                            .accessibilityLabel(priceLabel)
                            .accessibilityIdentifier("price")
                    }
                    CurrencyField(label: "Currency, such as USD", code: $currency)
                    // A row, not a footer: on an iPad's sheet, the accessibility audit measures a footer
                    // here below 4.5 to 1.
                    Text(
                        "Leave the price empty when you do not know it. A gain or loss is worked out only for copies whose cost and sale price are both known."
                    )
                    .font(.footnote)
                } header: {
                    Text("Price")
                }
            }
            .screenStyle()
            .navigationTitle("Bought or sold")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                        .accessibilityIdentifier("cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        session.count(lot, by: Int32(sold ? -copies : copies), paid: paid, on: dayText)
                        dismiss()
                    }
                    .disabled((price ?? 0) < 0)
                    .accessibilityIdentifier("save")
                }
            }
            .onChange(of: sold) { _, sold in
                if sold {
                    copies = min(copies, Int(lot.quantity))
                }
            }
        }
    }

    private var priceLabel: LocalizedStringKey {
        sold ? "Got for all of them" : "Paid for all of them"
    }

    /// What was paid or got, in all, as the core takes money: the amount in plain digits and a
    /// point, whatever the person's language writes.
    private var paid: Money? {
        price.map {
            Money(
                amount: NSDecimalNumber(decimal: $0).description(withLocale: Locale(identifier: "en_US_POSIX")),
                currency: currency.trimmingCharacters(in: .whitespaces).uppercased())
        }
    }

    /// The day chosen, in the phone's own calendar and time zone, as the ledger writes a day.
    private var dayText: String {
        let parts = Calendar(identifier: .gregorian).dateComponents(in: .current, from: day)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }
}
