import CoreTransferable
import ScanCore
import SwiftUI
import UniformTypeIdentifiers

/// What is saved on the phone: one row per lot, each correctable in two taps, and the export.
struct SavedView: View {
    let library: Library
    @Environment(ScanSession.self) private var session
    @State private var retyping: Lot?
    @State private var pickingIndex = false

    var body: some View {
        NavigationStack {
            Group {
                if session.lots.isEmpty {
                    ContentUnavailableView(
                        "Nothing is saved yet", systemImage: "square.stack.3d.up",
                        description: Text(
                            "Cards you scan are saved on this phone and listed here, where you can correct and export them."
                        ))
                } else {
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(session.lots) { lot in
                                LotRow(lot: lot, retyping: $retyping)
                                Divider()
                            }
                        }
                        .padding(.horizontal, 16)
                        .readableWidth()
                    }
                }
            }
            .navigationTitle("Saved")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Load index") { pickingIndex = true }
                        .accessibilityHint("Chooses the two files of a recognition index from Files.")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Menu("Export") {
                        ShareLink("The collection", item: collection, preview: SharePreview(collection.name))
                        ShareLink("The collection and the scan trace", items: [collection, trace]) {
                            SharePreview($0.name)
                        }
                    }
                    .disabled(session.scans.isEmpty)
                    .accessibilityIdentifier("export")
                }
            }
        }
        .sheet(item: $retyping) { lot in
            PrintingSheet(title: "Correct one copy", starting: lot.holding) {
                session.correct(lot, to: $0)
            }
        }
        .fileImporter(isPresented: $pickingIndex, allowedContentTypes: [.data], allowsMultipleSelection: true) {
            result in
            do {
                session.use(try library.importIndex(from: try result.get()))
            } catch {
                session.problem = "Those files could not be used as a recognition index. \(error)"
            }
        }
    }

    private var collection: ExportedFile { ExportedFile(name: "collection.csv", data: session.collectionFile) }
    private var trace: ExportedFile { ExportedFile(name: "scan-trace.csv", data: session.scanTraceFile) }
}

/// One lot: what it is, how many copies, and the menus that correct it.
struct LotRow: View {
    let lot: Lot
    @Binding var retyping: Lot?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                PrintingText(printing: lot.holding.printing)
                Text("×\(lot.quantity)")
                    .font(.headline)
                    .accessibilityLabel(lot.quantity == 1 ? "1 copy" : "\(lot.quantity) copies")
            }
            if lot.quantity > 1 {
                Text("A change below moves one copy at a time.").font(.footnote)
            }
            CorrectionMenus(lot: lot) { retyping = lot }
        }
        .padding(.vertical, 12)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(
            "lot-\(lot.holding.printing.cardID ?? lot.holding.printing.name)-\(lot.holding.printing.edition ?? "")-\(lot.holding.finish.rawValue)"
        )
    }
}

/// The menus that correct the newest copy in a lot. Each correction is two taps: open a menu,
/// choose the right value.
struct CorrectionMenus: View {
    let lot: Lot
    /// What to do when the right printing has to be typed; nil where typing is not offered.
    var onType: (() -> Void)?
    @Environment(ScanSession.self) private var session

    var body: some View {
        Menu {
            ForEach(session.alternatives(to: lot.holding.printing), id: \.self) { printing in
                Button("\(printing.name), \(printing.identifiers)") {
                    var holding = lot.holding
                    holding.printing = printing
                    session.correct(lot, to: holding)
                }
            }
            if let onType {
                Button("Type the printing", action: onType)
            }
            Button("Remove one copy", role: .destructive) { session.removeCopy(from: lot) }
        } label: {
            Label("Change the printing", systemImage: "pencil").modifier(Pressable(filled: false))
        }
        .accessibilityHint("Changes which printing one copy is, or removes a copy.")
        .accessibilityIdentifier("printing-menu")
        FinishMenu(finish: change(\.finish))
        ConditionMenu(condition: change(\.condition))
    }

    /// A binding that reads one field of the lot and, when set, corrects one copy to match.
    private func change<Value>(_ field: WritableKeyPath<Holding, Value>) -> Binding<Value> {
        Binding(
            get: { lot.holding[keyPath: field] },
            set: {
                var holding = lot.holding
                holding[keyPath: field] = $0
                session.correct(lot, to: holding)
            })
    }
}

/// A file handed to the share sheet. It is written to the phone's temporary folder only when
/// the person has chosen where it goes.
struct ExportedFile: Transferable {
    let name: String
    let data: Data

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(exportedContentType: .commaSeparatedText) { file in
            let url = FileManager.default.temporaryDirectory.appendingPathComponent(file.name)
            try file.data.write(to: url, options: .atomic)
            return SentTransferredFile(url)
        }
    }
}
