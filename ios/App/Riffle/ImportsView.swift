import RiffleCore
import ScanCore
import SwiftUI
import UniformTypeIdentifiers

/// Collection files from Riffle or another app: one to choose, what it holds before anything is
/// kept, and every file imported, with its rows, each of which can be run again or undone.
struct ImportsView: View {
    @Environment(ScanSession.self) private var session
    @Environment(\.dismiss) private var dismiss
    @State private var choosing = false
    @State private var chosen: ChosenFile?

    /// A file the person chose, whether its prices need a currency named, the one named, and
    /// what the core read in it.
    struct ChosenFile {
        let name: String
        let text: String
        let needsCurrency: Bool
        var currency: String
        var preview: Imported
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    if session.recognitionIndex == nil {
                        Text(
                            "Load a recognition index first, on the Saved tab. A file's rows are matched against the printings of the index in use."
                        )
                    } else {
                        Text(
                            "Choose a collection.csv from Riffle, or a collection exported by ManaBox, the TCGplayer app, a TCGplayer seller's inventory, Dragon Shield, Moxfield, or Archidekt. From Delver Lens, export with its Moxfield or TCGplayer preset. Its rows are matched against the printings of the index in use."
                        )
                        Button("Choose a file") { choosing = true }
                            .accessibilityIdentifier("choose-file")
                    }
                }
                if let file = chosen {
                    PreviewSection(file: file) { currency in
                        if let preview = session.preview(file.text, currency: named(currency)) {
                            chosen?.currency = currency
                            chosen?.preview = preview
                        }
                    } confirm: {
                        if let imported = session.importFile(
                            file.text, named: file.name, currency: named(file.currency))
                        {
                            announce(imported)
                        }
                        chosen = nil
                    } cancel: {
                        chosen = nil
                    }
                }
                ForEach(session.imports) { kept in
                    ImportSection(kept: kept)
                }
            }
            .screenStyle()
            .navigationTitle("Imports")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                        .accessibilityIdentifier("done")
                }
            }
        }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.commaSeparatedText, .plainText, .text]) {
            result in
            read(result)
        }
    }

    private func read(_ result: Result<URL, Error>) {
        do {
            let url = try result.get()
            let scoped = url.startAccessingSecurityScopedResource()
            defer {
                if scoped {
                    url.stopAccessingSecurityScopedResource()
                }
            }
            let text = String(decoding: try Data(contentsOf: url), as: UTF8.self)
            // A file whose prices name no currency is read in the phone's region's, until the
            // person names another.
            guard let unnamed = session.preview(text, currency: nil) else { return }
            let currency = unnamed.asksCurrency ? CurrencyField.regional : ""
            chosen = ChosenFile(
                name: url.lastPathComponent, text: text, needsCurrency: unnamed.asksCurrency, currency: currency,
                preview: unnamed.asksCurrency ? session.preview(text, currency: currency) ?? unnamed : unnamed)
        } catch {
            session.problem = .notImported(nil)
            logFailure("A collection file could not be read from Files", error)
        }
    }

    /// The currency a person named, as the core takes a code; nil when the field is empty.
    private func named(_ currency: String) -> String? {
        let code = currency.trimmingCharacters(in: .whitespaces).uppercased()
        return code.isEmpty ? nil : code
    }

    private func announce(_ imported: Imported) {
        AccessibilityNotification.Announcement(
            String(
                localized: "Imported. Rows matched: \(Int(imported.matched)). Copies added: \(Int(imported.copies)).")
        ).post()
    }
}

/// What a chosen file holds, as the core read and matched it, with the choice to import it.
private struct PreviewSection: View {
    let file: ImportsView.ChosenFile
    /// Read the file again with the currency a person names for its prices.
    let rename: (String) -> Void
    let confirm: () -> Void
    let cancel: () -> Void
    @State private var currency = ""

    var body: some View {
        Section {
            if let layout = file.preview.layout {
                Text("Read as \(Layout.label(layout)).")
                StatusCounts(count: file.preview.count)
                Text("Copies it adds: \(Int(file.preview.copies))")
                if file.preview.skippedEmpty > 0 {
                    Text("Rows with no copies, left out: \(Int(file.preview.skippedEmpty))")
                }
            }
            CoreProblems(problems: file.preview.warnings + file.preview.problems)
            if file.needsCurrency {
                CurrencyField(label: "Currency of the file's prices", code: $currency)
                    .onSubmit { rename(currency) }
                Text(
                    "Moxfield and Archidekt files do not say what currency their prices are in. Name it, such as USD, to keep each price as what one copy cost; leave it empty to import the copies without a cost. Other files name their own currency, or give market prices, which are never kept as a cost."
                )
                .font(.footnote)
                if currency != file.currency {
                    Button("Read the prices in this currency") { rename(currency) }
                        .accessibilityIdentifier("read-currency")
                }
            }
            if file.preview.layout != nil, file.preview.problems.isEmpty, currency == file.currency {
                Button("Import", action: confirm).accessibilityIdentifier("import")
            }
            Button("Cancel", role: .cancel, action: cancel)
        } header: {
            Text(verbatim: file.name).font(.headline).foregroundStyle(Color.primary).textCase(nil)
        } footer: {
            Text("Nothing is kept until you import it. An import can be undone.")
        }
        .onAppear { currency = file.currency }
    }
}

/// One imported file: what it was, how its rows fared, and what can be done with it.
private struct ImportSection: View {
    let kept: Import
    @Environment(ScanSession.self) private var session
    @State private var undoing = false

    var body: some View {
        Section {
            Text("Read as \(Layout.label(kept.layout)), imported \(shownTime(kept.importedAt)).")
            if let rerun = kept.rerunAt {
                Text("Run again \(shownTime(rerun)).")
            }
            if let undone = kept.undoneAt {
                Label("Undone \(shownTime(undone)).", systemImage: "arrow.uturn.backward")
            }
            StatusCounts(count: kept.count)
            CoreProblems(problems: kept.problems)
            if kept.undoneAt == nil {
                Button("Run again") { session.rerun(kept) }
                    .disabled(!kept.canRerun || session.recognitionIndex?.game != kept.game)
                    .accessibilityHint(
                        "Matches the rows that fit several cards or none against the index in use again.")
                Button("Undo the import", role: .destructive) { undoing = true }
                    .accessibilityHint("Takes every copy this file added out of the collection.")
            }
            DisclosureGroup("Rows: \(kept.rows.count)") {
                ForEach(kept.rows) { ImportRowView(row: $0) }
            }
        } header: {
            Text(kept.fileName ?? String(localized: "A file with no name"))
                .font(.headline).foregroundStyle(Color.primary).textCase(nil)
        }
        .confirmationDialog("Undo this import?", isPresented: $undoing, titleVisibility: .visible) {
            Button("Undo the import", role: .destructive) { session.undo(kept) }
        } message: {
            Text(
                "Every copy it added is taken out of the collection. Nothing is done if some were sold or moved since.")
        }
    }
}

/// One row of an imported file: its line, what it named, how many copies, and how it fared,
/// with the choice of a card where its name fits several, or of a printing where its set and
/// number fit several.
private struct ImportRowView: View {
    let row: ImportRow
    @Environment(ScanSession.self) private var session

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Line \(Int(row.line))").font(.footnote)
            if let holding = row.holding {
                PrintingText(printing: holding.printing)
                Text("\(Int(row.quantity)) copies").font(.subheadline)
            }
            StatusLabel(status: row.status)
            if asksCard {
                Text("Fits \(row.alternatives.map(\.name).listed).").font(.footnote)
            } else if !choices.isEmpty {
                Text("Its set and number fit several printings of the card.").font(.footnote)
            }
            CoreProblems(problems: row.problems)
            if !choices.isEmpty {
                Menu {
                    ForEach(choices, id: \.self) { choice in
                        Button {
                            session.settle(row, as: choice)
                        } label: {
                            Text(verbatim: label(choice))
                        }
                    }
                } label: {
                    Label {
                        asksCard ? Text("Choose the card") : Text("Choose the printing")
                    } icon: {
                        Image(systemName: "list.bullet")
                    }
                    .modifier(Pressable(filled: false))
                }
                .accessibilityHint(
                    asksCard
                        ? Text("The file's name fits several cards. Its copies are added as the one you choose.")
                        : Text(
                            "The file's set and number fit several printings. Its copies are moved to the one you choose."
                        )
                )
                .accessibilityIdentifier(asksCard ? "choose-card" : "choose-printing")
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
    }

    private var choices: [Alternative] {
        session.choices(for: row)
    }

    /// Whether the row waits for a card, rather than offering its printing again.
    private var asksCard: Bool {
        row.status == .ambiguous
    }

    /// A card a row may be: its name, and the printing's identifiers where the choice names one.
    private func label(_ choice: Alternative) -> String {
        let printing = choice.productId.flatMap { session.recognitionIndex?.printings[$0] }
        return ([choice.name] + [printing?.identifiers].compactMap { $0 }).listed
    }
}

/// How many rows have each status, each said in words with its own symbol, never by colour alone.
private struct StatusCounts: View {
    let count: (ImportStatus) -> Int

    var body: some View {
        ForEach(ImportStatus.allCases.filter { count($0) > 0 }, id: \.self) { status in
            StatusLabel(status: status, count: count(status))
        }
    }
}

private struct StatusLabel: View {
    let status: ImportStatus
    var count: Int?

    var body: some View {
        Label {
            if let count {
                Text("\(words): \(count)")
            } else {
                Text(words)
            }
        } icon: {
            Image(systemName: symbol).accessibilityHidden(true)
        }
    }

    private var words: String {
        switch status {
        case .matched: String(localized: "Matched")
        case .ambiguous: String(localized: "Fits several cards")
        case .unmatched: String(localized: "Matches nothing")
        case .unreadable: String(localized: "Could not be read")
        case .otherGame: String(localized: "Another game")
        }
    }

    private var symbol: String {
        switch status {
        case .matched: "checkmark.circle"
        case .ambiguous: "questionmark.circle"
        case .unmatched: "xmark.circle"
        case .unreadable: "exclamationmark.triangle"
        case .otherGame: "minus.circle"
        }
    }
}

/// The names of the layouts the core reads a collection file in.
enum Layout {
    static func label(_ layout: String) -> String {
        switch layout {
        case "collection_csv": String(localized: "Riffle's collection.csv")
        case "manabox": String(localized: "ManaBox")
        case "tcgplayer_app": String(localized: "the TCGplayer app")
        case "tcgplayer_seller": String(localized: "a TCGplayer seller's inventory")
        case "dragon_shield": String(localized: "Dragon Shield")
        case "moxfield": String(localized: "Moxfield")
        case "archidekt": String(localized: "Archidekt")
        default: layout
        }
    }
}

/// A time as the core writes one, as the person's language writes a date and time.
func shownTime(_ text: String) -> String {
    Date(coreTime: text)?.formatted(date: .abbreviated, time: .shortened) ?? text
}
