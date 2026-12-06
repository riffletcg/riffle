import CoreGraphics
import Foundation
import Observation
import RiffleCore

/// The state behind every screen: the scan in progress, what is saved, and what a person may
/// do about either. The views only show it and call it.
@MainActor
@Observable
public final class ScanSession {
    /// A scan waiting for a person to say which printing it is.
    public struct Question: Equatable, Sendable {
        public var scan: UUID
        public var alternatives: [Candidate]
        public var doubt: Doubt
    }

    /// What the session last did with the card in view.
    public enum Moment: Equatable, Sendable {
        case looking
        case saved(Holding)
        case question(Question)
        case refused(scan: UUID)
    }

    public private(set) var lots: [Lot] = []
    public private(set) var scans: [Scan] = []
    public private(set) var moment = Moment.looking
    /// The recognition method in use, or nil when no index is loaded and every card is typed.
    public private(set) var method: (any RecognitionMethod)?
    /// How the core decides a scan.
    public let settings = ScanSettings.askOnDoubt
    /// The last thing that went wrong, in words a person can read.
    public var problem: String?

    /// The finish and condition the next copies are saved with.
    public var finish: Finish {
        didSet { remember("finish", finish.rawValue) }
    }
    public var condition: Condition? {
        didSet { remember("condition", condition?.rawValue ?? "") }
    }
    /// Whether the first-run screen has been read.
    public var welcomed: Bool {
        didSet { remember("welcomed", welcomed ? "yes" : "") }
    }

    private let store: Store
    /// Where counting the stack in view stands, which the core decides frame by frame.
    private var counter: StackCount

    /// - Parameter steadyFrames: how many frames in a row must agree before a card counts.
    public init(store: Store, method: (any RecognitionMethod)? = nil, steadyFrames: Int = 2) {
        self.store = store
        self.method = method
        counter = startStack(steadyFrames: UInt32(steadyFrames))
        finish = ((try? store.setting("finish")) ?? nil).map(Finish.init(rawValue:)) ?? .normal
        condition = ((try? store.setting("condition")) ?? nil).flatMap(Condition.init(rawValue:))
        welcomed = ((try? store.setting("welcomed")) ?? nil) == "yes"
        refresh()
    }

    public func use(_ method: (any RecognitionMethod)?) {
        self.method = method
    }

    // MARK: Scanning

    /// Read a blank frame, so the system loads what the method needs before the first card
    /// and not during it. Nothing is recorded.
    public func warmUp() async {
        let blank = CGContext(
            data: nil, width: 64, height: 64, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)?.makeImage()
        guard let method, let blank else { return }
        let settings = settings
        _ = try? await Task.detached { try method.read(blank, cardFillsFrame: true, settings: settings) }.value
    }

    /// Read one camera frame and act on it if the card in view counts as a new scan.
    ///
    /// A tap makes the frame count at once, whatever came before, and reads the whole frame as
    /// the card when no outline is found.
    public func process(_ frame: CGImage, tapped: Bool = false) async {
        guard let method, !isAsking else { return }
        let settings = settings
        do {
            let verdict = try await Task.detached {
                try method.read(frame, cardFillsFrame: tapped, settings: settings)
            }.value
            take(verdict, tapped: tapped)
        } catch {
            problem = "The frame could not be read: \(error)"
        }
    }

    /// Act on one frame's verdict; nil means the frame showed no card.
    func take(_ verdict: Verdict?, tapped: Bool = false) {
        guard let method, !isAsking else { return }
        let offered = verdict?.offered?.printing.productID
        if tapped, verdict != nil {
            counter = tapFrame(count: counter, offered: offered)
        } else {
            counter = seeFrame(count: counter, card: verdict != nil, offered: offered)
        }
        guard counter.counts, let verdict else { return }
        attempt {
            let offered = verdict.offered.map { Holding($0.printing, finish: finish, condition: condition) }
            let scan = try store.record(verdict.decision, offered: offered, score: verdict.score, method: method.name)
            switch verdict {
            case .accepted: moment = offered.map(Moment.saved) ?? .looking
            case .asked(let alternatives, let doubt):
                moment = .question(Question(scan: scan, alternatives: alternatives, doubt: doubt))
            case .refused: moment = .refused(scan: scan)
            }
        }
    }

    /// Answer the open question with one of its printings.
    public func answer(_ printing: Printing) {
        save(Holding(printing, finish: finish, condition: condition))
    }

    /// Leave the open question, or the refused card, with nothing saved.
    public func skip() {
        moment = .looking
    }

    /// Save a printing a person typed: for the card asked about or refused, or else as a new
    /// scan made with no recognition.
    public func save(_ holding: Holding) {
        attempt {
            let scan = try pendingScan ?? store.record(.asked, method: manualMethod)
            try store.place(scan, as: holding)
            moment = .saved(holding)
        }
    }

    // MARK: What is saved

    /// Correct the newest copy in a lot: it moves to the lot that matches the new holding.
    public func correct(_ lot: Lot, to holding: Holding) {
        attempt {
            if let scan = try store.newestScan(in: lot.id) {
                try store.place(scan, as: holding)
                follow(lot, to: holding)
            }
        }
    }

    /// Take the newest copy out of a lot.
    public func removeCopy(from lot: Lot) {
        attempt {
            if let scan = try store.newestScan(in: lot.id) {
                try store.remove(scan)
                follow(lot, to: nil)
            }
        }
    }

    /// The printings a lot's copy is most likely to be instead: the ones the index holds under
    /// the same card id or the same name.
    public func alternatives(to printing: Printing) -> [Printing] {
        (method?.printings ?? []).filter {
            $0 != printing && (($0.cardID != nil && $0.cardID == printing.cardID) || $0.name == printing.name)
        }
    }

    public var collectionFile: Data { Export.collection(lots) }
    public var scanTraceFile: Data { Export.scanTrace(scans) }

    // MARK: Private

    /// Keep the scan screen on the copy it last saved when that copy is corrected or removed.
    private func follow(_ lot: Lot, to holding: Holding?) {
        if moment == .saved(lot.holding) {
            moment = holding.map(Moment.saved) ?? .looking
        }
    }

    private var isAsking: Bool {
        if case .question = moment { return true }
        return false
    }

    private var pendingScan: UUID? {
        switch moment {
        case .question(let question): question.scan
        case .refused(let scan): scan
        case .looking, .saved: nil
        }
    }

    /// Run a change to the store, show what went wrong if it fails, and reload what is shown.
    private func attempt(_ change: () throws -> Void) {
        do {
            try change()
        } catch {
            problem = "That could not be saved: \(error)"
        }
        refresh()
    }

    private func refresh() {
        do {
            lots = try store.lots()
            scans = try store.scans()
        } catch {
            problem = "The saved cards could not be read: \(error)"
        }
    }

    private func remember(_ key: String, _ value: String) {
        do {
            try store.set(key, to: value)
        } catch {
            problem = "That setting could not be saved: \(error)"
        }
    }
}
