import RiffleCore
import ScanCore
import SwiftUI

/// A card typed by hand: every identifier the collection file carries.
struct PrintingForm: View {
    let title: LocalizedStringKey
    let onSave: (Holding) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(ScanSession.self) private var session
    /// The game of the printing being corrected, or of this build for a card typed afresh.
    private let game: String
    /// What the game prints and how its copies are told apart, as the core lists them.
    private let choices: PrintingChoices
    @State private var cardID: String
    @State private var name: String
    @State private var setCode: String
    @State private var edition: String
    @State private var collectorNumber: String
    @State private var artVariation: String
    @State private var pitch: Int?
    @State private var language: String
    @State private var finish: String
    @State private var condition: Condition?

    /// Start from a holding to correct it, or from nothing but the session's finish and condition.
    init(
        title: LocalizedStringKey, starting holding: Holding? = nil, finish: String = "normal",
        condition: Condition? = nil, onSave: @escaping (Holding) -> Void
    ) {
        self.title = title
        self.onSave = onSave
        let printing = holding?.printing
        let game = printing?.game ?? ScanCore.game
        let choices = printingChoices(game: game)
        self.game = game
        self.choices = choices
        _cardID = State(initialValue: printing?.cardId ?? "")
        _name = State(initialValue: printing?.name ?? "")
        _setCode = State(initialValue: printing?.setCode ?? "")
        // A card typed afresh starts with no edition, in a game that prints editions at all.
        _edition = State(initialValue: printing.map { $0.edition ?? "" } ?? choices.editions.first ?? "")
        _collectorNumber = State(initialValue: printing?.collectorNumber ?? "")
        _artVariation = State(initialValue: printing?.artVariation ?? "")
        _pitch = State(initialValue: printing?.pitch.map(Int.init))
        _language = State(initialValue: printing?.language ?? "en")
        _finish = State(initialValue: holding?.finish ?? finish)
        _condition = State(initialValue: holding?.condition ?? condition)
    }

    var body: some View {
        Form {
            Section("As printed on the card") {
                if printsCardID {
                    field("Card id, such as WTR001", text: $cardID, identifier: "card-id").textInputAutocapitalization(
                        .characters)
                }
                field("Name", text: $name, identifier: "name")
                field("Set code, such as WTR", text: $setCode, identifier: "set-code").textInputAutocapitalization(
                    .characters)
                if !choices.editions.isEmpty {
                    Picker("Edition", selection: $edition) {
                        ForEach(editions, id: \.self) { Text(Edition.label($0)).tag($0) }
                    }
                    .accessibilityIdentifier("edition")
                }
                field("Collector number, if it has one", text: $collectorNumber, identifier: "collector-number")
                field("Art variation, if it is not the normal art", text: $artVariation, identifier: "art-variation")
                Picker("Pitch", selection: $pitch) {
                    Text("None").tag(Int?.none)
                    ForEach(1...3, id: \.self) { Text($0, format: .number).tag(Int?.some($0)) }
                }
                Picker("Language", selection: $language) {
                    ForEach(languages, id: \.self) { Text(languageName($0)).tag($0) }
                }
                .accessibilityIdentifier("language")
            }
            Section {
                FinishPicker(finish: $finish, game: game)
                ConditionPicker(condition: $condition, game: game)
            } header: {
                Text("This copy")
            } footer: {
                if !isComplete {
                    Text(
                        printsCardID
                            ? "Save needs the card id, the name, and the set code."
                            : "Save needs the name and the set code.")
                }
            }
        }
        .screenStyle()
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Save") {
                    onSave(holding)
                    dismiss()
                }
                .disabled(!isComplete)
                .accessibilityIdentifier("save")
            }
        }
    }

    /// The editions the game prints, and whatever edition the form started with.
    private var editions: [String] {
        choices.editions.keeping(edition)
    }

    /// The languages of the index's printings, English, and the language the form started with.
    private var languages: [String] {
        Set((session.method?.printings ?? []).map(\.language) + ["en", language]).sorted {
            languageName($0).localizedStandardCompare(languageName($1)) == .orderedAscending
        }
    }

    /// Whether the game prints a card id, as Flesh and Blood does and Magic does not.
    private var printsCardID: Bool { choices.printsCardId }

    private var isComplete: Bool {
        (printsCardID ? [cardID, name, setCode] : [name, setCode]).allSatisfy {
            !trimmed($0).isEmpty
        }
    }

    private var holding: Holding {
        func optional(_ text: String) -> String? {
            trimmed(text).isEmpty ? nil : trimmed(text)
        }
        return Holding(
            printing: Printing(
                game: game, cardId: optional(cardID), name: trimmed(name), setCode: trimmed(setCode),
                edition: optional(edition),
                collectorNumber: optional(collectorNumber), artVariation: optional(artVariation),
                pitch: pitch.map(UInt32.init), language: trimmed(language)),
            finish: finish, condition: condition)
    }

    private func trimmed(_ text: String) -> String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func field(_ label: LocalizedStringKey, text: Binding<String>, identifier: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.subheadline).accessibilityHidden(true)
            TextField(label, text: text, prompt: Text(verbatim: ""))
                .autocorrectionDisabled()
                .accessibilityLabel(Text(label))
                .accessibilityIdentifier(identifier)
        }
    }
}

/// The form on a sheet of its own, with a way out that saves nothing.
struct PrintingSheet: View {
    let title: LocalizedStringKey
    var starting: Holding?
    var finish = "normal"
    var condition: Condition?
    let onSave: (Holding) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            PrintingForm(title: title, starting: starting, finish: finish, condition: condition, onSave: onSave)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel") { dismiss() }
                    }
                }
        }
    }
}
