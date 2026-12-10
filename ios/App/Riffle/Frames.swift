@preconcurrency import AVFoundation
import CoreImage
import ImageIO
import PhotosUI
import ScanVision
import SwiftUI

/// Where the scan screen gets its frames: the camera, or a folder of pictures under test.
protocol FrameSource: AnyObject, Sendable {
    /// The next frame, upright, or nil when there will be no more.
    func nextFrame() async -> CGImage?
}

/// The outline the person fits the card into, as a share of the frame.
enum CardGuide {
    /// A card is 63 by 88 millimetres. The outline takes four fifths of the frame's width.
    static func rect(in frame: CGSize) -> CGRect {
        let width = frame.width * 0.8
        let height = min(width * 88 / 63, frame.height * 0.9)
        return CGRect(x: (frame.width - width) / 2, y: (frame.height - height) / 2, width: width, height: height)
    }

    /// The part of a frame inside the outline.
    static func crop(_ frame: CGImage) -> CGImage {
        frame.cropping(to: rect(in: CGSize(width: frame.width, height: frame.height))) ?? frame
    }
}

/// The back camera, handing over one upright frame each time it is asked.
///
/// A frame is turned into a picture only when the scanner is ready for one, so nothing queues
/// up behind a slow read and no frame is kept. Frames are turned as the preview is, to match
/// the screen's orientation: always upright on a phone, and either way on an iPad.
///
/// The system may take the camera away for a while: when another app is beside Riffle on an
/// iPad, during a call, or when another app is using it. The scanner then waits for frames
/// rather than stopping, and says why the picture has stopped.
@Observable
final class Camera: NSObject, FrameSource, AVCaptureVideoDataOutputSampleBufferDelegate, @unchecked Sendable {
    enum Failure: Error {
        case denied
        case unavailable
    }

    let capture: AVCaptureSession
    /// What the camera shows, turned the same way as the frames.
    let preview: AVCaptureVideoPreviewLayer
    /// Whether frames are taller than they are wide, as they are while the screen is upright.
    private(set) var upright = true
    /// Why the system has taken the camera away, or nil while it is Riffle's.
    private(set) var interruption: LocalizedStringResource?
    @ObservationIgnored private let output = AVCaptureVideoDataOutput()
    @ObservationIgnored private let queue = DispatchQueue(label: "camera")
    @ObservationIgnored private let context = CIContext()
    // Touched only on the queue.
    @ObservationIgnored private var waiting: CheckedContinuation<CGImage?, Never>?
    @ObservationIgnored private var configured = false
    // Touched only on the main thread.
    @ObservationIgnored private var rotation: AVCaptureDevice.RotationCoordinator?
    @ObservationIgnored private var turning: NSKeyValueObservation?
    @ObservationIgnored private var observers: [NSObjectProtocol] = []

    override init() {
        let capture = AVCaptureSession()
        self.capture = capture
        preview = AVCaptureVideoPreviewLayer(session: capture)
        preview.videoGravity = .resizeAspect
        super.init()
        let center = NotificationCenter.default
        observers = [
            center.addObserver(forName: AVCaptureSession.wasInterruptedNotification, object: capture, queue: .main) {
                [weak self] note in
                let reason = (note.userInfo?[AVCaptureSessionInterruptionReasonKey] as? Int)
                    .flatMap(AVCaptureSession.InterruptionReason.init(rawValue:))
                MainActor.assumeIsolated { self?.interruption = Self.explain(reason) }
            },
            center.addObserver(forName: AVCaptureSession.interruptionEndedNotification, object: capture, queue: .main) {
                [weak self] _ in
                MainActor.assumeIsolated { self?.interruption = nil }
            },
            // When the media services restart, a session stops and has to be started again.
            center.addObserver(forName: AVCaptureSession.runtimeErrorNotification, object: capture, queue: nil) {
                [weak self] note in
                guard let self, (note.userInfo?[AVCaptureSessionErrorKey] as? AVError)?.code == .mediaServicesWereReset
                else { return }
                self.queue.async {
                    if self.configured, !self.capture.isRunning {
                        self.capture.startRunning()
                    }
                }
            },
        ]
    }

    deinit {
        observers.forEach(NotificationCenter.default.removeObserver)
    }

    private static func explain(_ reason: AVCaptureSession.InterruptionReason?) -> LocalizedStringResource {
        switch reason {
        case .videoDeviceNotAvailableWithMultipleForegroundApps?:
            "The camera cannot be used while another app is beside Riffle. Make Riffle full screen to scan."
        case .videoDeviceInUseByAnotherClient?:
            "Another app is using the camera. Scanning goes on when it lets go."
        case .videoDeviceNotAvailableDueToSystemPressure?:
            "The phone is too warm to use the camera. Scanning goes on when it has cooled."
        default:
            "The camera is paused. Scanning goes on when the system lets go of it."
        }
    }

    /// Ask for the camera if needed, and start it.
    func start() async throws {
        guard await AVCaptureDevice.requestAccess(for: .video) else { throw Failure.denied }
        let device = try await withCheckedThrowingContinuation { (done: CheckedContinuation<AVCaptureDevice, Error>) in
            queue.async {
                do {
                    let device = try self.configure()
                    self.capture.startRunning()
                    done.resume(returning: device)
                } catch {
                    done.resume(throwing: error)
                }
            }
        }
        await follow(device)
    }

    func stop() {
        queue.async {
            self.capture.stopRunning()
            self.waiting?.resume(returning: nil)
            self.waiting = nil
        }
    }

    func nextFrame() async -> CGImage? {
        await withCheckedContinuation { continuation in
            queue.async {
                self.waiting?.resume(returning: nil)
                // An interrupted session starts again by itself, so the frame is waited for.
                self.waiting = self.capture.isRunning || self.capture.isInterrupted ? continuation : nil
                if self.waiting == nil {
                    continuation.resume(returning: nil)
                }
            }
        }
    }

    func captureOutput(
        _ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection
    ) {
        guard let waiting, let pixels = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
        let image = CIImage(cvPixelBuffer: pixels)
        self.waiting = nil
        waiting.resume(returning: context.createCGImage(image, from: image.extent))
    }

    private func configure() throws -> AVCaptureDevice {
        guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back) else {
            throw Failure.unavailable
        }
        guard !configured else { return device }
        let input = try AVCaptureDeviceInput(device: device)
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: queue)
        capture.beginConfiguration()
        defer { capture.commitConfiguration() }
        capture.sessionPreset = .hd1920x1080
        guard capture.canAddInput(input), capture.canAddOutput(output) else { throw Failure.unavailable }
        capture.addInput(input)
        capture.addOutput(output)
        configured = true
        return device
    }

    /// Turn the preview and the frames with the screen, from now on.
    @MainActor
    private func follow(_ device: AVCaptureDevice) {
        guard rotation == nil else { return }
        let rotation = AVCaptureDevice.RotationCoordinator(device: device, previewLayer: preview)
        self.rotation = rotation
        turn(to: rotation.videoRotationAngleForHorizonLevelPreview)
        turning = rotation.observe(\.videoRotationAngleForHorizonLevelPreview, options: [.new]) {
            [weak self] rotation, _ in
            let angle = rotation.videoRotationAngleForHorizonLevelPreview
            Task { @MainActor in self?.turn(to: angle) }
        }
    }

    @MainActor
    private func turn(to angle: CGFloat) {
        if let connection = preview.connection, connection.isVideoRotationAngleSupported(angle) {
            connection.videoRotationAngle = angle
        }
        upright = angle == 90 || angle == 270
        queue.async {
            if let connection = self.output.connection(with: .video), connection.isVideoRotationAngleSupported(angle) {
                connection.videoRotationAngle = angle
            }
        }
    }
}

/// What the camera sees, shown whole so the outline drawn over it matches the frame.
struct CameraPreview: UIViewRepresentable {
    let camera: Camera

    final class LayerView: UIView {
        var preview: CALayer?

        override func layoutSubviews() {
            super.layoutSubviews()
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            preview?.frame = bounds
            CATransaction.commit()
        }
    }

    func makeUIView(context: Context) -> LayerView {
        let view = LayerView()
        view.layer.addSublayer(camera.preview)
        view.preview = camera.preview
        return view
    }

    func updateUIView(_ view: LayerView, context: Context) {}
}

/// Pictures from a folder, in name order, in place of the camera. The interface tests use it
/// to put known frames through the same path the camera's frames take.
final class FolderFrames: FrameSource, @unchecked Sendable {
    private let lock = NSLock()
    private var files: [URL]

    init(folder: URL) {
        let found = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        files = found.filter { $0.pathExtension == "png" }.sorted { $0.lastPathComponent < $1.lastPathComponent }
    }

    func nextFrame() async -> CGImage? {
        let file = lock.withLock { files.isEmpty ? nil : files.removeFirst() }
        guard let file, let source = CGImageSourceCreateWithURL(file as CFURL, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(source, 0, nil)
    }
}

/// The photos a person chose, read one at a time in place of the camera. The picker runs
/// outside the app, so Riffle sees only the photos chosen and never asks for the library.
final class PhotoFrames: FrameSource, @unchecked Sendable {
    private let lock = NSLock()
    private var items: [PhotosPickerItem]

    init(_ items: [PhotosPickerItem]) {
        self.items = items
    }

    func nextFrame() async -> CGImage? {
        while let item = lock.withLock({ items.isEmpty ? nil : items.removeFirst() }) {
            // A photo that cannot be read is passed over, as a frame with no card would be.
            let data = try? await item.loadTransferable(type: Data.self)
            if let data, let image = try? CardReader.image(data: data) {
                return image
            }
        }
        return nil
    }
}
