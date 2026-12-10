import AudioToolbox
import PhotosUI
import RiffleCore
import ScanCore
import SwiftUI

/// The scan screen: the camera with its outline, what the scanner last did, and what the next
/// copies are saved as. On a phone they are one column; on a wide screen, such as an iPad's,
/// the camera is beside the rest, unless the text is at an accessibility size.
struct ScanView: View {
    let library: Library
    @Environment(ScanSession.self) private var session
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.dynamicTypeSize) private var textSize
    @State private var camera = Camera()
    @State private var testFrames: FolderFrames?
    @State private var cameraState = CameraState.starting
    @State private var tapped = false
    @State private var typing = false
    @State private var showingSettings = false
    @State private var picked: [PhotosPickerItem] = []
    /// The photos being read in place of the camera, until they run out.
    @State private var photos: PhotoFrames?

    enum CameraState {
        case starting, running, denied, unavailable
    }

    var body: some View {
        @Bindable var session = session
        NavigationStack {
            ScrollView {
                // At the accessibility text sizes one column reads better, even on a wide screen.
                if width == .regular, !textSize.isAccessibilitySize {
                    HStack(alignment: .top, spacing: 24) {
                        scanner(wide: true).frame(maxWidth: 560)
                        VStack(spacing: 16) {
                            if session.method != nil, cameraState == .running || photos != nil {
                                StatusCard(typing: $typing)
                            }
                            settings(finish: $session.finish, condition: $session.condition)
                        }
                        .frame(minWidth: 280, maxWidth: 400)
                    }
                    .padding(24)
                    .frame(maxWidth: .infinity)
                } else {
                    VStack(spacing: 16) {
                        scanner(wide: false)
                        settings(finish: $session.finish, condition: $session.condition)
                    }
                    .padding(16)
                }
            }
            .screenStyle()
            .navigationTitle("Scan")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Settings", systemImage: "gearshape") { showingSettings = true }
                        .accessibilityIdentifier("settings")
                }
            }
        }
        .task(id: "\(scenePhase) \(session.method != nil) \(photos.map { "\(ObjectIdentifier($0))" } ?? "")") {
            if scenePhase == .active, session.method != nil {
                await scan()
            } else {
                camera.stop()
            }
        }
        .onChange(of: picked) { _, items in
            if !items.isEmpty {
                photos = PhotoFrames(items)
                picked = []
            }
        }
        .sheet(isPresented: $showingSettings) {
            SettingsView().environment(session)
        }
        .sheet(isPresented: Binding(get: { question != nil }, set: { if !$0 { session.skip() } })) {
            if let question {
                QuestionView(question: question).environment(session)
            }
        }
        .sheet(isPresented: $typing) {
            PrintingSheet(title: "Enter the card", finish: session.finish, condition: session.condition) {
                session.save($0)
            }
            .environment(session)
        }
        .sensoryFeedback(trigger: session.moment) { _, moment in
            switch moment {
            case .saved: .success
            case .question: .warning
            case .refused: .error
            case .looking: nil
            }
        }
        .onChange(of: session.moment) { _, moment in
            announce(moment)
        }
    }

    private var question: ScanSession.Question? {
        if case .question(let question) = session.moment { return question }
        return nil
    }

    // MARK: Parts

    /// The camera, or what stands in its place. A wide screen shows what the scanner last did
    /// beside it rather than under it.
    @ViewBuilder
    private func scanner(wide: Bool) -> some View {
        if session.method == nil {
            noIndex
        } else if photos != nil {
            readingPhotos(wide: wide)
        } else {
            viewfinder(wide: wide)
        }
    }

    /// While chosen photos are read in place of the camera.
    private func readingPhotos(wide: Bool) -> some View {
        VStack(spacing: 12) {
            ProgressView("Reading the photos you chose").frame(maxWidth: .infinity, minHeight: 120)
            Button("Stop reading photos") { photos = nil }
                .buttonStyle(RiffleButtonStyle(filled: false))
                .accessibilityIdentifier("stop-photos")
            if !wide {
                StatusCard(typing: $typing)
            }
        }
    }

    private func settings(finish: Binding<String>, condition: Binding<Condition?>) -> some View {
        VStack(spacing: 16) {
            VStack(alignment: .leading, spacing: 8) {
                Text("The next cards are saved as").font(.subheadline)
                FinishMenu(finish: finish, game: session.scannedGame)
                ConditionMenu(condition: condition, game: session.scannedGame)
            }
            if session.method != nil, photos == nil {
                PhotosPicker(selection: $picked, matching: .images) {
                    Label("Choose photos", systemImage: "photo.on.rectangle").modifier(Pressable(filled: false))
                }
                .accessibilityHint(Text("Scans cards from photos you choose. Riffle sees only the photos you choose."))
                .accessibilityIdentifier("choose-photos")
            }
            Text("Every feature is free. No photo is kept, and nothing leaves this phone unless you export it.")
                .font(.footnote)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    @ViewBuilder
    private func viewfinder(wide: Bool) -> some View {
        switch cameraState {
        case .starting:
            ProgressView("Getting the scanner ready").frame(maxWidth: .infinity, minHeight: 200)
        case .running:
            VStack(spacing: 12) {
                frames
                    .aspectRatio(camera.upright ? 9 / 16 : 16 / 9, contentMode: .fit)
                    .overlay {
                        GeometryReader { geometry in
                            let guide = CardGuide.rect(in: geometry.size)
                            RoundedRectangle(cornerRadius: 12)
                                .stroke(Color.riffle, lineWidth: 4)
                                .frame(width: guide.width, height: guide.height)
                                .position(x: guide.midX, y: guide.midY)
                        }
                    }
                    .overlay {
                        if let interruption = camera.interruption {
                            Text(interruption)
                                .font(.headline)
                                .padding(16)
                                .background(.regularMaterial, in: .rect(cornerRadius: 12))
                                .padding(16)
                        }
                    }
                    .clipShape(.rect(cornerRadius: 12))
                    .frame(maxHeight: wide ? 640 : 420)
                    .accessibilityElement()
                    .accessibilityLabel(
                        camera.interruption.map { Text($0) } ?? Text("Camera. Hold a card inside the outline."))
                Button("Scan this card now") { tapped = true }
                    .buttonStyle(RiffleButtonStyle())
                    .accessibilityHint("Counts the card in the outline, even if it is the same card again.")
                    .accessibilityIdentifier("scan-now")
                if !wide {
                    StatusCard(typing: $typing)
                }
            }
        case .denied:
            VStack(spacing: 12) {
                notice(
                    "The camera is turned off for Riffle",
                    "Turn it on in Settings to scan. Until then you can enter cards by hand.")
                if let settings = URL(string: UIApplication.openSettingsURLString) {
                    Link("Open Settings", destination: settings)
                        .buttonStyle(RiffleButtonStyle(filled: false))
                        .accessibilityHint(Text("Opens Riffle's page in the Settings app."))
                }
            }
        case .unavailable:
            notice("This device has no camera Riffle can use", "You can enter cards by hand.")
        }
    }

    @ViewBuilder
    private var frames: some View {
        if library.testFrames == nil {
            CameraPreview(camera: camera)
        } else {
            Color.black.overlay(Text(verbatim: "Test frames").foregroundStyle(.white))
        }
    }

    private var noIndex: some View {
        notice(
            "No recognition index is loaded",
            "Cards are entered by hand in this state. Load an index on the Saved tab to scan with the camera.")
    }

    private func notice(_ title: LocalizedStringKey, _ detail: LocalizedStringKey) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title).font(.headline).accessibilityAddTraits(.isHeader)
            Text(detail).font(.body)
            Button("Enter a card by hand") { typing = true }
                .buttonStyle(RiffleButtonStyle())
                .accessibilityIdentifier("enter-by-hand")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    // MARK: Scanning

    /// Feed frames to the session until the source runs out or the app leaves the foreground.
    /// Chosen photos are read in place of the camera, each counted as a tap, and then the
    /// camera takes over again.
    private func scan() async {
        if testFrames == nil, let folder = library.testFrames {
            testFrames = FolderFrames(folder: folder)
        }
        let reading = photos
        let source: any FrameSource
        if let reading {
            camera.stop()
            source = reading
        } else if let testFrames {
            source = testFrames
        } else {
            do {
                try await camera.start()
            } catch Camera.Failure.denied {
                cameraState = .denied
                return
            } catch {
                cameraState = .unavailable
                return
            }
            source = camera
        }
        await session.warmUp()
        if reading == nil {
            cameraState = .running
        }
        while !Task.isCancelled {
            if waitingForPerson(reading: reading != nil) {
                try? await Task.sleep(for: .milliseconds(150))
            } else if let frame = await source.nextFrame() {
                let forced = reading != nil || tapped
                tapped = false
                await session.process(reading == nil && forced ? CardGuide.crop(frame) : frame, tapped: forced)
            } else {
                if reading != nil {
                    photos = nil
                }
                return
            }
        }
    }

    /// No frame is taken while a person is answering, typing, or reading the first screen,
    /// nor, while photos are read, until they have dealt with a refused one.
    private func waitingForPerson(reading: Bool) -> Bool {
        if question != nil || typing || !session.welcomed {
            return true
        }
        if reading, case .refused = session.moment {
            return true
        }
        return false
    }

    /// Say what happened, for a person who is not looking at the screen.
    private func announce(_ moment: ScanSession.Moment) {
        switch moment {
        case .saved(let holding):
            AudioServicesPlaySystemSound(savedSound)
            AccessibilityNotification.Announcement(
                String(
                    localized:
                        "Saved: \(holding.printing.name), \(holding.printing.identifiers), \(Finish.label(holding.finish))"
                )
            ).post()
        case .question:
            AccessibilityNotification.Announcement(String(localized: "Which printing is this? Nothing is saved yet."))
                .post()
        case .refused:
            AccessibilityNotification.Announcement(
                String(localized: "This card is not in the index. Nothing was saved.")
            ).post()
        case .looking:
            break
        }
    }
}

/// The system's short "tink", played when a card is saved.
private let savedSound: SystemSoundID = 1057

/// What the scanner last did with the card in view, in words and a symbol, never colour alone.
struct StatusCard: View {
    @Binding var typing: Bool
    @Environment(ScanSession.self) private var session

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            switch session.moment {
            case .looking, .question:
                Label("Hold a card inside the outline.", systemImage: "viewfinder").font(.headline)
            case .saved(let holding):
                Label("Saved", systemImage: "checkmark.circle.fill").font(.headline)
                PrintingText(printing: holding.printing)
                if let lot = session.lots.first(where: { isSameHolding(a: $0.holding, b: holding) }) {
                    Text("If this is wrong, change it here.").font(.subheadline)
                    CorrectionMenus(lot: lot)
                }
            case .refused:
                Label("Not in the index. Nothing was saved.", systemImage: "xmark.octagon.fill").font(.headline)
                Button("Enter it by hand") { typing = true }
                    .buttonStyle(RiffleButtonStyle())
                    .accessibilityIdentifier("enter-by-hand")
                Button("Leave it out") { session.skip() }
                    .buttonStyle(RiffleButtonStyle(filled: false))
                    .accessibilityIdentifier("leave-out")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .outlined()
        .accessibilityIdentifier("status")
    }
}
