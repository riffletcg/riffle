import AudioToolbox
import ScanCore
import SwiftUI

/// The scan screen: the camera with its outline, what the scanner last did, and what the next
/// copies are saved as. On a phone they are one column; on a wide screen, such as an iPad's,
/// the camera is beside the rest.
struct ScanView: View {
    let library: Library
    @Environment(ScanSession.self) private var session
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.horizontalSizeClass) private var width
    @State private var camera = Camera()
    @State private var testFrames: FolderFrames?
    @State private var cameraState = CameraState.starting
    @State private var tapped = false
    @State private var typing = false

    enum CameraState {
        case starting, running, denied, unavailable
    }

    var body: some View {
        @Bindable var session = session
        NavigationStack {
            ScrollView {
                if width == .regular {
                    HStack(alignment: .top, spacing: 24) {
                        scanner(wide: true).frame(maxWidth: 560)
                        VStack(spacing: 16) {
                            if session.method != nil, cameraState == .running {
                                StatusCard(typing: $typing)
                            }
                            settings(finish: $session.finish, condition: $session.condition)
                        }
                        .frame(maxWidth: 400)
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
            .navigationTitle("Scan")
            .navigationBarTitleDisplayMode(.inline)
        }
        .task(id: "\(scenePhase) \(session.method != nil)") {
            if scenePhase == .active, session.method != nil {
                await scan()
            } else {
                camera.stop()
            }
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
        } else {
            viewfinder(wide: wide)
        }
    }

    private func settings(finish: Binding<Finish>, condition: Binding<Condition?>) -> some View {
        VStack(spacing: 16) {
            VStack(alignment: .leading, spacing: 8) {
                Text("The next cards are saved as").font(.subheadline)
                FinishMenu(finish: finish)
                ConditionMenu(condition: condition)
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
                    .clipShape(.rect(cornerRadius: 12))
                    .frame(maxHeight: wide ? 640 : 420)
                    .accessibilityElement()
                    .accessibilityLabel("Camera. Hold a card inside the outline.")
                Button("Scan this card now") { tapped = true }
                    .buttonStyle(RiffleButtonStyle())
                    .accessibilityHint("Counts the card in the outline, even if it is the same card again.")
                    .accessibilityIdentifier("scan-now")
                if !wide {
                    StatusCard(typing: $typing)
                }
            }
        case .denied:
            notice(
                "The camera is turned off for Riffle",
                "Turn it on in Settings to scan. Until then you can enter cards by hand.")
        case .unavailable:
            notice("This device has no camera Riffle can use", "You can enter cards by hand.")
        }
    }

    @ViewBuilder
    private var frames: some View {
        if library.testFrames == nil {
            CameraPreview(camera: camera)
        } else {
            Color.black.overlay(Text("Test frames").foregroundStyle(.white))
        }
    }

    private var noIndex: some View {
        notice(
            "No recognition index is loaded",
            "Cards are entered by hand in this state. Load an index on the Saved tab to scan with the camera.")
    }

    private func notice(_ title: String, _ detail: String) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title).font(.headline)
            Text(detail).font(.body)
            Button("Enter a card by hand") { typing = true }
                .buttonStyle(RiffleButtonStyle())
                .accessibilityIdentifier("enter-by-hand")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    // MARK: Scanning

    /// Feed frames to the session until the source runs out or the app leaves the foreground.
    private func scan() async {
        if testFrames == nil, let folder = library.testFrames {
            testFrames = FolderFrames(folder: folder)
        }
        let source: any FrameSource
        if let testFrames {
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
        cameraState = .running
        while !Task.isCancelled {
            // No frame is taken while a person is answering, typing, or reading the first screen.
            if question != nil || typing || !session.welcomed {
                try? await Task.sleep(for: .milliseconds(150))
            } else if let frame = await source.nextFrame() {
                let forced = tapped
                tapped = false
                await session.process(forced ? CardGuide.crop(frame) : frame, tapped: forced)
            } else {
                return
            }
        }
    }

    /// Say what happened, for a person who is not looking at the screen.
    private func announce(_ moment: ScanSession.Moment) {
        switch moment {
        case .saved(let holding):
            AudioServicesPlaySystemSound(savedSound)
            AccessibilityNotification.Announcement(
                "Saved: \(holding.printing.name), \(holding.printing.identifiers), \(holding.finish.label)"
            ).post()
        case .question:
            AccessibilityNotification.Announcement("Which printing is this? Nothing is saved yet.").post()
        case .refused:
            AccessibilityNotification.Announcement("This card is not in the index. Nothing was saved.").post()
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
                if let lot = session.lots.first(where: { $0.holding == holding }) {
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
        .padding(16)
        .background(Color.white, in: .rect(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.riffle, lineWidth: 2))
        .accessibilityIdentifier("status")
    }
}
