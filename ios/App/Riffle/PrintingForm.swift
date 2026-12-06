import ScanCore
import SwiftUI

/// A card typed by hand: every identifier the collection file carries.
struct PrintingForm: View {
    let title: String
    let onSave: (Holding) -> Void
    @Environment(\.dismiss) private var dismiss
    /// The game of the printing being corrected, or of this build for a card typed afresh.
    private let game: String
    @State private var cardID: String
    @State private var name: String
    @State private var setCode: String
    @State private var edition: String
    @State private var collectorNumber: String
    @State private var artVariation: String
    @State private var pitch: Int?
    @State private var language: String
    @State private var finish: Finish
    @State private var condition: Condition?

    /// Start from a holding to correct it, or from nothing but the session's finish and condition.
    init(
        title: String, starting holding: Holding? = nil, finish: Finish = .normal, condition: Condition? = nil,
        onSave: @escaping (Holding) -> Void
    ) {
        self.title = title
        self.onSave = onSave
        let printing = holding?.printing
        game = printing?.game ?? ScanCore.game
        _cardID = State(initialValue: printing?.cardID ?? "")
        _name = State(initialValue: printing?.name ?? "")
        _setCode = State(initialValue: printing?.setCode ?? "")
        _edition = State(initialValue: printing.map { $0.edition ?? "" } ?? "none")
        _collectorNumber = State(initialValue: printing?.collectorNumber ?? "")
        _artVariation = State(initialValue: printing?.artVariation ?? "")
        _pitch = State(initialValue: printing?.pitch)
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
                Picker("Edition", selection: $edition) {
                    ForEach(editions, id: \.self) { Text($0.isEmpty ? "Not printed" : $0).tag($0) }
                }
                field("Collector number, if it has one", text: $collectorNumber, identifier: "collector-number")
                field("Art variation, if it is not the normal art", text: $artVariation, identifier: "art-variation")
                Picker("Pitch", selection: $pitch) {
                    Text("None").tag(Int?.none)
                    ForEach(1...3, id: \.self) { Text("\($0)").tag(Int?.some($0)) }
                }
                field("Language tag, such as en", text: $language, identifier: "language")
            }
            Section("This copy") {
                Picker("Finish", selection: $finish) {
                    ForEach(Finish.known + (Finish.known.contains(finish) ? [] : [finish]), id: \.self) {
                        Text($0.label).tag($0)
                    }
                }
                Picker("Condition", selection: $condition) {
                    Text("Not set").tag(Condition?.none)
                    ForEach(Condition.allCases, id: \.self) { Text($0.label).tag(Condition?.some($0)) }
                }
            }
            Section {
                Button("Save") {
                    onSave(holding)
                    dismiss()
                }
                .buttonStyle(RiffleButtonStyle())
                .listRowInsets(EdgeInsets())
                .disabled(!isComplete)
                .opacity(isComplete ? 1 : 0.4)
                .accessibilityIdentifier("save")
            } footer: {
                if !isComplete {
                    Text(
                        printsCardID
                            ? "The card id, name, set code, and language are needed."
                            : "The name, set code, and language are needed.")
                }
            }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
    }

    /// The editions Flesh and Blood has printed, and whatever edition the form started with.
    private var editions: [String] {
        let known = ["none", "alpha", "first", "unlimited"]
        return known.contains(edition) ? known : known + [edition]
    }

    /// Whether the game prints a card id, as Flesh and Blood does and Magic does not.
    private var printsCardID: Bool { game == ScanCore.game }

    private var isComplete: Bool {
        (printsCardID ? [cardID, name, setCode, language] : [name, setCode, language]).allSatisfy {
            !trimmed($0).isEmpty
        }
    }

    private var holding: Holding {
        func optional(_ text: String) -> String? {
            trimmed(text).isEmpty ? nil : trimmed(text)
        }
        return Holding(
            Printing(
                game: game, cardID: optional(cardID), name: trimmed(name), setCode: trimmed(setCode),
                edition: optional(edition),
                collectorNumber: optional(collectorNumber), artVariation: optional(artVariation), pitch: pitch,
                language: trimmed(language)),
            finish: finish, condition: condition)
    }

    private func trimmed(_ text: String) -> String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func field(_ label: String, text: Binding<String>, identifier: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.subheadline).accessibilityHidden(true)
            TextField(label, text: text, prompt: Text(""))
                .autocorrectionDisabled()
                .accessibilityIdentifier(identifier)
        }
    }
}

/// The form on a sheet of its own, with a way out that saves nothing.
struct PrintingSheet: View {
    let title: String
    var starting: Holding?
    var finish = Finish.normal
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
