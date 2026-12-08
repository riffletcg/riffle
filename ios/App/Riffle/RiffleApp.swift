import OSLog
import ScanCore
import SwiftUI

/// Keep the detail of a failure in the system log, where a developer reads it, while the
/// screen says what happened in a sentence.
func logFailure(_ failure: String, _ error: Error) {
    Logger(subsystem: "com.riffletcg.riffle", category: "app").error(
        "\(failure, privacy: .public): \(String(describing: error), privacy: .public)")
}

@main
struct RiffleApp: App {
    private let library: Library
    /// The session every screen shares, once the saved cards are open.
    @State private var opened: Result<ScanSession, Error>

    init() {
        let library = Library()
        self.library = library
        _opened = State(
            initialValue: Result {
                let session = ScanSession(store: try Store(in: library.storeFolder))
                do {
                    session.use(try library.method())
                } catch {
                    session.problem = .indexNotLoaded
                    logFailure("The recognition index could not be loaded", error)
                }
                return session
            })
    }

    var body: some Scene {
        WindowGroup {
            Group {
                switch opened {
                case .success(let session):
                    RootView(library: library).environment(session)
                case .failure(let error):
                    Message(
                        title: "The saved cards could not be opened", symbol: "exclamationmark.triangle",
                        detail: "Nothing was changed. Close the app and open it again."
                    )
                    .onAppear { logFailure("The store could not be opened", error) }
                }
            }
        }
    }
}

/// The two halves of the app, with the first-run screen over them until it has been read.
struct RootView: View {
    let library: Library
    @Environment(ScanSession.self) private var session

    var body: some View {
        TabView {
            ScanView(library: library)
                .tabItem { Label("Scan", systemImage: "viewfinder") }
            SavedView(library: library)
                .tabItem { Label("Saved", systemImage: "square.stack.3d.up") }
                .badge(session.lots.reduce(0) { $0 + Int($1.quantity) })
        }
        .fullScreenCover(isPresented: Binding(get: { !session.welcomed }, set: { session.welcomed = !$0 })) {
            // A screen shown over the app does not always inherit the session, so it is handed over.
            WelcomeView().environment(session)
        }
        .alert(
            "Something went wrong",
            isPresented: Binding(get: { session.problem != nil }, set: { if !$0 { session.problem = nil } })
        ) {
            Button("OK") {}
        } message: {
            Text(verbatim: session.problem.map(\.explained) ?? "")
        }
        .onChange(of: session.problem) { _, problem in
            if let problem {
                logFailure("Something went wrong", problem)
            }
        }
    }
}

extension SessionProblem {
    /// What went wrong, in a sentence a person can act on. The detail goes to the system log.
    var sentence: String {
        switch self {
        case .frameUnreadable:
            String(localized: "The camera's picture could not be read. Hold the card in view again.")
        case .indexNotLoaded:
            String(localized: "The recognition index could not be loaded, so cards are entered by hand.")
        case .indexFilesUnusable:
            String(
                localized:
                    "Those files could not be used as a recognition index. Choose the two files of one index, recognition.index and printings.json."
            )
        case .notSaved:
            String(localized: "That change could not be saved. Try again.")
        case .notRead:
            String(localized: "The saved cards could not be read. Close the app and open it again.")
        case .settingNotKept:
            String(localized: "That setting could not be saved. Try again.")
        case .settingsNotRead:
            String(localized: "Your settings could not be read, so the usual ones are in use.")
        case .notImported:
            String(localized: "That file was not imported.")
        case .importNotChanged:
            String(localized: "That import was not changed.")
        }
    }

    /// The sentence, and below it the core's own words for why, when it gave a reason.
    var explained: String {
        [sentence, cause.map(CoreWords.text)].compactMap { $0 }.joined(separator: "\n\n")
    }
}

/// What a tester reads once, before the first scan.
struct WelcomeView: View {
    @Environment(ScanSession.self) private var session

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                Image(systemName: "viewfinder")
                    .font(.system(size: 56))
                    .foregroundStyle(Color.riffle)
                    .accessibilityHidden(true)
                Text("Riffle scanner").font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
                Text("A test build for Flesh and Blood cards.").font(.title3)
                point("viewfinder", "Hold a card in the frame. A card the scanner is sure of is saved at once.")
                point(
                    "questionmark.circle",
                    "When it is not sure which printing a card is, it asks you. It never guesses in silence.")
                point("pencil", "Anything saved can be corrected afterwards, on the Saved tab.")
                point(
                    "lock",
                    "Everything stays on this phone. There is no account, no photo is kept, and nothing is sent anywhere. You take your list out with Export."
                )
                point("gift", "Every feature is free.")
                Button("Start") { session.welcomed = true }
                    .buttonStyle(RiffleButtonStyle())
                    .accessibilityIdentifier("start")
            }
            .padding(24)
            .readableWidth()
        }
        .screenStyle()
        .interactiveDismissDisabled()
    }

    private func point(_ symbol: String, _ text: LocalizedStringKey) -> some View {
        Label {
            Text(text).font(.body)
        } icon: {
            Image(systemName: symbol).foregroundStyle(Color.riffle)
        }
    }
}
