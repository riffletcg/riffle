import CoreGraphics
import Foundation
import Observation
import RiffleCore

/// The game a printing belongs to when nothing names another: the game this build scans.
public let game = "fab"

/// What went wrong, for the app to say in words of its own. Where the core refused or could
/// not read something, its problem says why.
public enum SessionProblem: Error, Equatable, Sendable {
    /// A camera frame or a photo could not be read.
    case frameUnreadable
    /// The recognition index could not be loaded, so cards are entered by hand.
    case indexNotLoaded
    /// The files chosen are not the two files of a recognition index.
    case indexFilesUnusable
    /// A change to the saved cards was not saved.
    case notSaved(Problem?)
    /// The saved cards could not be read.
    case notRead(Problem?)
    /// A setting was not kept.
    case settingNotKept(Problem?)
    /// The settings kept on the phone could not be read, so the usual ones are in use.
    case settingsNotRead(Problem)
    /// A collection file was not imported.
    case notImported(Problem?)
    /// An import was not run again, settled, or undone.
    case importNotChanged(Problem?)

    /// The core's problem behind this one, if it gave one, which says why in its own words.
    public var cause: Problem? {
        switch self {
        case .notSaved(let problem), .notRead(let problem), .settingNotKept(let problem), .notImported(let problem),
            .importNotChanged(let problem):
            problem
        case .settingsNotRead(let problem): problem
        case .frameUnreadable, .indexNotLoaded, .indexFilesUnusable: nil
        }
    }
}

/// The state behind every screen: the scan in progress, what is saved, and what a person may
/// do about either. The views only show it and call it.
@MainActor
@Observable
public final class ScanSession {
    /// A scan waiting for a person to say which printing it is.
    public struct Question: Equatable, Sendable {
        public var scan: String
        public var alternatives: [Candidate]
        public var doubt: Doubt
    }

    /// What the session last did with the card in view.
    public enum Moment: Equatable, Sendable {
        case looking
        case saved(Holding)
        case question(Question)
        case refused(scan: String)
    }

    public private(set) var lots: [Lot] = []
    public private(set) var scans: [ScanRecord] = []
    /// Every collection file imported, newest first.
    public private(set) var imports: [Import] = []
    public private(set) var moment = Moment.looking
    /// The recognition method in use, or nil when no index is loaded and every card is typed.
    public private(set) var method: (any RecognitionMethod)?
    /// The last thing that went wrong.
    public var problem: SessionProblem?

    /// How the core decides a scan: the mode, and the set and language every scan is limited to.
    public var settings: ScanSettings {
        didSet { keepSettings() }
    }
    /// The finish and condition the next copies are saved with.
    public var finish: String {
        didSet { keepSettings() }
    }
    public var condition: Condition? {
        didSet { keepSettings() }
    }
    /// Whether the first-run screen has been read.
    public var welcomed: Bool {
        didSet { keepSettings() }
    }

    private let store: Store
    /// Where counting the stack in view stands, which the core decides frame by frame.
    private var counter: StackCount

    /// - Parameter steadyFrames: how many frames in a row must agree before a card counts.
    public init(store: Store, method: (any RecognitionMethod)? = nil, steadyFrames: Int = 2) {
        self.store = store
        self.method = method
        counter = startStack(steadyFrames: UInt32(steadyFrames))
        let kept = store.settings()
        settings = kept.settings.scan
        finish = kept.settings.finish
        condition = kept.settings.condition
        welcomed = kept.settings.welcomed
        problem = kept.problems.first.map(SessionProblem.settingsNotRead)
        refresh()
    }

    public func use(_ method: (any RecognitionMethod)?) {
        self.method = method
    }

    /// The loaded index, whose printings collection files are matched against; nil when none
    /// is loaded.
    public var recognitionIndex: RecognitionIndex? { method?.recognitionIndex }

    /// The game being scanned: the loaded index's, or this build's when none is loaded.
    public var scannedGame: String {
        method?.printings.first?.game ?? game
    }

    /// The sets a scan can be limited to: those of the loaded index, and the limit in place if
    /// the index has none of it.
    public var lockableSets: [String] { choices(\.setCode, keeping: settings.setLock) }

    /// The languages a scan can be limited to, in the same way.
    public var lockableLanguages: [String] { choices(\.language, keeping: settings.languageLock) }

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
            problem = .frameUnreadable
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
            let offered = verdict.offered.map { holding($0.printing) }
            let scan = try store.record(
                NewScan(decision: verdict.decision, offered: offered, score: verdict.score, method: method.name))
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
        save(holding(printing))
    }

    /// Leave the open question, or the refused card, with nothing saved.
    public func skip() {
        moment = .looking
    }

    /// Save a printing a person typed: for the card asked about or refused, or else as a new
    /// scan made with no recognition, which the trace records as manual.
    public func save(_ holding: Holding) {
        attempt {
            let scan = try pendingScan ?? store.record(NewScan(decision: .asked))
            try store.place(scan, as: holding)
            moment = .saved(holding)
        }
    }

    // MARK: What is saved

    /// Correct the newest copy in a lot: it moves to the lot that matches the new holding. A
    /// lot no scan put a copy in, such as one an import filled, gives one of its copies, as a
    /// correction in the ledger.
    public func correct(_ lot: Lot, to holding: Holding) {
        attempt {
            if let scan = lot.newestScan {
                try store.place(scan, as: holding)
            } else {
                try store.move(1, from: lot, to: holding)
            }
            follow(lot, to: holding)
        }
    }

    /// Take the newest copy out of a lot.
    public func removeCopy(from lot: Lot) {
        attempt {
            if let scan = lot.newestScan {
                try store.remove(scan)
            } else {
                try store.move(1, from: lot, to: nil)
            }
            follow(lot, to: nil)
        }
    }

    /// Add copies bought to a lot, or take copies sold from it, on a day, with what was paid or
    /// got for them in all when the person gives it.
    public func count(_ lot: Lot, by quantity: Int32, paid: Money?, on day: String) {
        attempt { try store.count(lot, by: quantity, paid: paid, on: day) }
    }

    /// The gains and losses of every copy sold, worked out by the core from the ledger, with
    /// what it could not work out.
    public func gains() -> Gains {
        store.gains()
    }

    // MARK: Collection files

    /// What importing a collection file would do, matched against the loaded index's printings,
    /// with nothing kept; nil when no index is loaded.
    ///
    /// - Parameter currency: the currency of the file's prices, for a file that names none.
    public func preview(_ text: String, currency: String?) -> Imported? {
        recognitionIndex.map { store.preview(text, currency: currency, against: $0.catalog) }
    }

    /// Import a collection file against the loaded index's printings. Gives what the core did,
    /// or nil when it refused, and then says why.
    @discardableResult
    public func importFile(_ text: String, named name: String?, currency: String?) -> Imported? {
        guard let catalog = recognitionIndex?.catalog else { return nil }
        return importing(SessionProblem.notImported) {
            try store.importFile(text, named: name, currency: currency, against: catalog)
        }
    }

    /// Match an import's unsettled rows against the loaded index's printings again.
    @discardableResult
    public func rerun(_ kept: Import) -> Imported? {
        guard let catalog = recognitionIndex?.catalog else { return nil }
        return importing(SessionProblem.importNotChanged) { try store.rerun(kept.id, against: catalog) }
    }

    /// Settle an import's row to the card or printing a person chose.
    @discardableResult
    public func settle(_ row: ImportRow, as choice: Alternative) -> Imported? {
        guard let catalog = recognitionIndex?.catalog else { return nil }
        return importing(SessionProblem.importNotChanged) { try store.settle(row, as: choice, against: catalog) }
    }

    /// What a person may settle a row to: each card its name fits, as each printing of the card
    /// the loaded index holds, or as the card alone where the row names its printing or the
    /// index holds none; or each other printing its set and number fit.
    public func choices(for row: ImportRow) -> [Alternative] {
        let items = recognitionIndex?.items ?? [:]
        return row.choices.flatMap { card in
            let printed = card.productId == nil ? items.filter { $0.value == card.itemId }.keys.sorted() : []
            return printed.isEmpty
                ? [card] : printed.map { Alternative(itemId: card.itemId, name: card.name, productId: $0) }
        }
    }

    /// Take back every copy an import added.
    @discardableResult
    public func undo(_ kept: Import) -> Imported? {
        importing(SessionProblem.importNotChanged) { try store.undo(kept.id) }
    }

    /// The printings a lot's copy is most likely to be instead: the ones the index holds under
    /// the same card id or the same name.
    public func alternatives(to printing: Printing) -> [Printing] {
        (method?.printings ?? []).filter {
            !isSamePrinting(a: $0, b: printing)
                && (($0.cardId != nil && $0.cardId == printing.cardId) || $0.name == printing.name)
        }
    }

    /// `collection.csv`, as the core writes it from the lots.
    public var collectionFile: Data { Data(collectionCsv(lots: lots).text.utf8) }
    /// `scan-trace.csv`, as the core writes it from the scans.
    public var scanTraceFile: Data { Data(scanTraceCsv(scans: scans).text.utf8) }

    // MARK: Private

    /// A printing in the finish and condition the next copies are saved with.
    private func holding(_ printing: Printing) -> Holding {
        Holding(printing: printing, finish: finish, condition: condition)
    }

    private func choices(_ field: KeyPath<Printing, String>, keeping lock: String?) -> [String] {
        Set((method?.printings ?? []).map { $0[keyPath: field] } + [lock].compactMap { $0 }).sorted()
    }

    /// Keep the screen on the copy it last saved when that copy is corrected or removed.
    private func follow(_ lot: Lot, to holding: Holding?) {
        if case .saved(let shown) = moment, isSameHolding(a: shown, b: lot.holding) {
            moment = holding.map(Moment.saved) ?? .looking
        }
    }

    private var isAsking: Bool {
        if case .question = moment { return true }
        return false
    }

    private var pendingScan: String? {
        switch moment {
        case .question(let question): question.scan
        case .refused(let scan): scan
        case .looking, .saved: nil
        }
    }

    /// Run a change to the store, say what went wrong if it fails, and reload what is shown.
    private func attempt(_ change: () throws -> Void) {
        do {
            try change()
        } catch {
            problem = .notSaved((error as? StoreError)?.problem)
        }
        refresh()
    }

    /// Run a step of an import, say why the core refused it if it did, and reload what is shown.
    private func importing(_ refused: (Problem?) -> SessionProblem, _ step: () throws -> Imported) -> Imported? {
        defer { refresh() }
        do {
            return try step()
        } catch {
            problem = refused((error as? StoreError)?.problem)
            return nil
        }
    }

    private func refresh() {
        do {
            let saved = try store.saved()
            lots = saved.lots
            scans = saved.scans
            imports = try store.imports()
        } catch {
            problem = .notRead((error as? StoreError)?.problem)
        }
    }

    private func keepSettings() {
        do {
            try store.keep(
                SessionSettings(scan: settings, finish: finish, condition: condition, welcomed: welcomed))
        } catch {
            problem = .settingNotKept((error as? StoreError)?.problem)
        }
    }
}
