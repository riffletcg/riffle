import CoreTransferable
import RiffleCore
import ScanCore
import SwiftUI
import UniformTypeIdentifiers

/// What is saved on the phone: one row per lot, each correctable in two taps, and the export.
struct SavedView: View {
    let library: Library
    @Environment(ScanSession.self) private var session
    @State private var retyping: Lot?
    @State private var counting: Lot?
    @State private var pickingIndex = false
    @State private var showingImports = false
    @State private var showingGains = false

    var body: some View {
        NavigationStack {
            Group {
                if session.lots.isEmpty {
                    Message(
                        title: "Nothing is saved yet", symbol: "square.stack.3d.up",
                        detail:
                            "Cards you scan or import are saved on this phone and listed here, where you can correct and export them."
                    )
                } else {
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(session.lots, id: \.id) { lot in
                                LotRow(lot: lot, retyping: $retyping, counting: $counting)
                                Divider()
                            }
                        }
                        .padding(.horizontal, 16)
                        .readableWidth()
                    }
                }
            }
            .screenStyle()
            .navigationTitle("Saved")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Load index") { pickingIndex = true }
                        .accessibilityHint("Chooses the two files of a recognition index from Files.")
                }
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Menu("Collection", systemImage: "ellipsis.circle") {
                        Button("Imports", systemImage: "square.and.arrow.down") { showingImports = true }
                            .accessibilityIdentifier("imports")
                        Button("Gains and losses", systemImage: "chart.line.uptrend.xyaxis") { showingGains = true }
                            .accessibilityIdentifier("gains")
                    }
                    .accessibilityIdentifier("collection")
                    .accessibilityHint("Imports a collection file, or shows the gains and losses of what you sold.")
                    Menu("Export") {
                        ShareLink("The collection", item: collection, preview: SharePreview(collection.name))
                        if !session.scans.isEmpty {
                            ShareLink("The collection and the scan trace", items: [collection, trace]) {
                                SharePreview($0.name)
                            }
                        }
                    }
                    .disabled(session.lots.isEmpty && session.scans.isEmpty)
                    .accessibilityIdentifier("export")
                }
            }
        }
        .sheet(isPresented: Binding(get: { retyping != nil }, set: { if !$0 { retyping = nil } })) {
            if let lot = retyping {
                PrintingSheet(title: "Correct one copy", starting: lot.holding) {
                    session.correct(lot, to: $0)
                }
                .environment(session)
            }
        }
        .sheet(isPresented: Binding(get: { counting != nil }, set: { if !$0 { counting = nil } })) {
            if let lot = counting {
                CopiesForm(lot: lot).environment(session)
            }
        }
        .sheet(isPresented: $showingImports) {
            ImportsView().environment(session)
        }
        .sheet(isPresented: $showingGains) {
            GainsView(gains: session.gains())
        }
        .fileImporter(isPresented: $pickingIndex, allowedContentTypes: [.data], allowsMultipleSelection: true) {
            result in
            do {
                session.use(try library.importIndex(from: try result.get()))
            } catch {
                session.problem = .indexFilesUnusable
                logFailure("An index could not be loaded from Files", error)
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
    @Binding var counting: Lot?
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        // At the largest text sizes the count goes under the name, so neither is cut off.
        let heading =
            textSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline))
        VStack(alignment: .leading, spacing: 8) {
            heading {
                PrintingText(printing: lot.holding.printing)
                Text("×\(Int(lot.quantity))")
                    .font(.headline)
                    .fixedSize()
                    .accessibilityLabel(Text("\(Int(lot.quantity)) copies"))
            }
            if lot.quantity > 1 {
                Text("A change below moves one copy at a time.").font(.footnote)
            }
            CorrectionMenus(lot: lot) { retyping = lot }
            Button {
                counting = lot
            } label: {
                Label("Bought or sold", systemImage: "dollarsign.circle").modifier(Pressable(filled: false))
            }
            .accessibilityHint("Adds copies you bought or takes out copies you sold, with the price.")
            .accessibilityIdentifier("bought-or-sold")
        }
        .padding(.vertical, 12)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(
            "lot-\(lot.holding.printing.cardId ?? lot.holding.printing.name)-\(lot.holding.printing.edition ?? "")-\(lot.holding.finish)"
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
                Button {
                    var holding = lot.holding
                    holding.printing = printing
                    session.correct(lot, to: holding)
                } label: {
                    Text(verbatim: [printing.name, printing.identifiers].listed)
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
        FinishMenu(finish: change(\.finish), game: lot.holding.printing.game)
        ConditionMenu(condition: change(\.condition), game: lot.holding.printing.game)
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
