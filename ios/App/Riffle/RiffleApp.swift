import ScanCore
import SwiftUI

@main
struct RiffleApp: App {
    private let library: Library
    @State private var session: Result<ScanSession, Error>

    init() {
        let library = Library()
        self.library = library
        _session = State(
            initialValue: Result {
                let session = ScanSession(store: try Store(in: library.storeFolder))
                do {
                    session.use(try library.method())
                } catch {
                    session.problem = "The recognition index could not be loaded, so cards are typed by hand. \(error)"
                }
                return session
            })
    }

    var body: some Scene {
        WindowGroup {
            Group {
                switch session {
                case .success(let session):
                    RootView(library: library).environment(session)
                case .failure(let error):
                    ContentUnavailableView(
                        "The saved cards could not be opened", systemImage: "exclamationmark.triangle",
                        description: Text(
                            "Nothing was changed. Close the app and open it again.\n\(String(describing: error))"))
                }
            }
            .preferredColorScheme(.light)
            .tint(.black)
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
                .badge(session.lots.reduce(0) { $0 + $1.quantity })
        }
        .fullScreenCover(isPresented: .constant(!session.welcomed)) {
            // A screen shown over the app does not always inherit the session, so it is handed over.
            WelcomeView().environment(session)
        }
        .alert("Something went wrong", isPresented: .constant(session.problem != nil)) {
            Button("OK") { session.problem = nil }
        } message: {
            Text(session.problem ?? "")
        }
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
                Text("Riffle scanner").font(.largeTitle.bold())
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
        .background(.white)
        .interactiveDismissDisabled()
    }

    private func point(_ symbol: String, _ text: String) -> some View {
        Label {
            Text(text).font(.body)
        } icon: {
            Image(systemName: symbol).foregroundStyle(Color.riffle)
        }
    }
}
