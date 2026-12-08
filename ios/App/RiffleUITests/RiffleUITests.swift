import ScanCore
import ScanFixtures
import ScanVision
import XCTest

/// The flows that need no camera, run in the simulator. Drawn frames go to the app through
/// the same seam the camera's frames take, and every step, from finding the card to the core's
/// decision, is the one a phone takes. The test runner and the app must share a file system,
/// which they do in the simulator and do not on a phone.
@MainActor
final class RiffleUITests: XCTestCase {
    private var home: URL!
    private var app: XCUIApplication!

    override func setUp() async throws {
        continueAfterFailure = false
        app = XCUIApplication()
        home = FileManager.default.temporaryDirectory.appendingPathComponent("riffle-ui-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
        app.launchEnvironment["RIFFLE_HOME"] = home.path
    }

    func testTheFirstRunScreenIsShownOnceAndLeadsToTheEmptyStates() {
        app.launch()
        XCTAssertTrue(app.staticTexts["Riffle scanner"].waitForExistence(timeout: 10))
        app.buttons["start"].tap()
        XCTAssertTrue(app.staticTexts["No recognition index is loaded"].waitForExistence(timeout: 5))
        openTab("Saved")
        XCTAssertTrue(app.staticTexts["Nothing is saved yet"].waitForExistence(timeout: 5))
        app.terminate()
        app.launch()
        XCTAssertTrue(app.staticTexts["No recognition index is loaded"].waitForExistence(timeout: 10))
        XCTAssertFalse(app.staticTexts["Riffle scanner"].exists)
    }

    func testACardTypedByHandIsSavedAndIsStillThereAfterTheAppIsClosedAndReopened() {
        app.launch()
        app.buttons["start"].tap()
        app.buttons["enter-by-hand"].tap()
        type("AAA001", into: "card-id")
        type("Placeholder One", into: "name")
        type("AAA", into: "set-code")
        app.buttons["save"].tap()
        openTab("Saved")
        XCTAssertTrue(app.otherElements["lot-AAA001-none-normal"].waitForExistence(timeout: 5))
        app.terminate()
        app.launch()
        openTab("Saved")
        XCTAssertTrue(app.otherElements["lot-AAA001-none-normal"].waitForExistence(timeout: 10))
    }

    func testTheNamedTestSetIsScannedAskedAboutRefusedCorrectedAndExported() throws {
        try writeIndexAndFrames()
        app.launch()
        app.buttons["start"].tap()

        // Three cards are saved unprompted, then the card in two editions is asked about.
        XCTAssertTrue(app.staticTexts["Which printing is this?"].waitForExistence(timeout: 60))
        holdStill(app.staticTexts["Which printing is this?"])
        try audit("question", overSheet: true)
        app.buttons.matching(NSPredicate(format: "label CONTAINS 'Unlimited'")).firstMatch.tap()

        // The card outside the index is refused, and nothing is saved for it.
        XCTAssertTrue(app.staticTexts["Not in the index. Nothing was saved."].waitForExistence(timeout: 60))
        openTab("Saved")
        for lot in [
            "lot-TST001-none-normal", "lot-TST002-none-normal", "lot-TST003-none-normal", "lot-TST004-unlimited-normal",
        ] {
            XCTAssertTrue(app.otherElements[lot].waitForExistence(timeout: 5), lot)
        }
        XCTAssertFalse(app.otherElements["lot-ZZZ999-none-normal"].exists)

        // A finish is corrected in two taps.
        app.otherElements["lot-TST001-none-normal"].buttons["finish-menu"].tap()
        app.buttons["Rainbow foil"].tap()
        XCTAssertTrue(app.otherElements["lot-TST001-none-rainbow-foil"].waitForExistence(timeout: 5))

        // A printing is corrected in two taps.
        app.otherElements["lot-TST004-unlimited-normal"].buttons["printing-menu"].tap()
        app.buttons.matching(NSPredicate(format: "label CONTAINS 'Alpha'")).firstMatch.tap()
        XCTAssertTrue(app.otherElements["lot-TST004-alpha-normal"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.otherElements["lot-TST004-unlimited-normal"].exists)

        // The export offers the collection alone, and the scan trace only beside it.
        app.buttons["export"].tap()
        XCTAssertTrue(app.buttons["The collection"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["The collection and the scan trace"].exists)
    }

    func testTakingTheBestMatchIsRememberedAndSavesTheCardInTwoEditionsWithoutAQuestion() throws {
        app.launch()
        app.buttons["start"].tap()
        app.buttons["settings"].tap()
        app.buttons["Save the best match"].tap()
        app.buttons["done"].tap()
        app.terminate()

        try writeIndexAndFrames()
        app.launch()
        XCTAssertTrue(app.staticTexts["Not in the index. Nothing was saved."].waitForExistence(timeout: 60))
        XCTAssertFalse(app.staticTexts["Which printing is this?"].exists)
        openTab("Saved")
        let fourth = app.otherElements.matching(NSPredicate(format: "identifier BEGINSWITH 'lot-TST004-'"))
        XCTAssertTrue(fourth.firstMatch.waitForExistence(timeout: 5))
        XCTAssertEqual(fourth.count, 1)
    }

    private static let largestSize = "UICTContentSizeCategoryAccessibilityXXXL"

    func testEveryScreenPassesTheAccessibilityAuditInLightAndDarkAndAtTheLargestTextSize() throws {
        for (appearance, size) in [
            (XCUIDevice.Appearance.light, "UICTContentSizeCategoryL"),
            (.dark, Self.largestSize),
        ] {
            XCUIDevice.shared.appearance = appearance
            app.launchEnvironment["RIFFLE_HOME"] = home.appendingPathComponent(size).path
            app.launchArguments = ["-UIPreferredContentSizeCategoryName", size]
            app.launch()
            try auditEveryScreen()
            app.terminate()
        }
        XCUIDevice.shared.appearance = .light
    }

    /// Visit each screen a person meets without a camera, and audit it.
    private func auditEveryScreen() throws {
        XCTAssertTrue(app.buttons["start"].waitForExistence(timeout: 10))
        try audit("first run")
        app.buttons["start"].tap()

        XCTAssertTrue(app.buttons["enter-by-hand"].waitForExistence(timeout: 5))
        try audit("scan with no index")
        app.buttons["settings"].tap()
        XCTAssertTrue(app.buttons["done"].waitForExistence(timeout: 5))
        try audit("settings", overSheet: true)
        reveal(app.buttons["about"]).tap()
        XCTAssertTrue(app.navigationBars["About Riffle"].waitForExistence(timeout: 5))
        try audit("about", overSheet: true)
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["done"].tap()

        openTab("Saved")
        XCTAssertTrue(app.staticTexts["Nothing is saved yet"].waitForExistence(timeout: 5))
        try audit("saved, empty")

        openTab("Scan")
        reveal(app.buttons["enter-by-hand"]).tap()
        XCTAssertTrue(app.textFields["card-id"].waitForExistence(timeout: 5))
        try audit("hand entry", overSheet: true)
        type("AAA001", into: "card-id")
        type("Placeholder One", into: "name")
        type("AAA", into: "set-code")
        app.buttons["save"].tap()

        openTab("Saved")
        XCTAssertTrue(app.otherElements["lot-AAA001-none-normal"].waitForExistence(timeout: 5))
        try audit("saved, one lot")

        reveal(app.buttons["bought-or-sold"]).tap()
        XCTAssertTrue(app.buttons["cancel"].waitForExistence(timeout: 5))
        try audit("bought or sold", overSheet: true)
        app.buttons["cancel"].tap()
        for (item, screen) in [("imports", "imports, no index"), ("gains", "gains and losses, nothing sold")] {
            app.buttons["collection"].tap()
            app.buttons[item].tap()
            XCTAssertTrue(app.buttons["done"].waitForExistence(timeout: 5))
            try audit(screen, overSheet: true)
            app.buttons["done"].tap()
        }
    }

    /// Audit the screen in view.
    ///
    /// Text sizes are audited by the run at the largest size, where every word must fit. At a
    /// smaller size the audit makes the text larger itself and reports the words that leave
    /// the screen as it does, which is not a fault, so that audit is left to the largest size.
    ///
    /// A control in a navigation bar is drawn by the system on glass, which the audit cannot
    /// measure a contrast against, and keeps its size at every text size, showing the large
    /// content viewer when held. Those two findings are set aside for such a control only.
    ///
    /// On an iPad a sheet leaves the screen behind it in view, dimmed and out of VoiceOver's
    /// reach, and the audit reports its words with no element to name. Those findings are set
    /// aside while a sheet is up on an iPad; on an iPhone a sheet covers the screen. The tabs
    /// at the top of an iPad's screen keep their size at every text size, as the system draws
    /// them, and are reported in the same way, so text-size findings with no element are set
    /// aside on an iPad.
    ///
    /// Text that runs past the bottom of a scrolling list, as the last words do on an iPad's
    /// sheet, is measured where it is cut off: its contrast against what lies past the list's
    /// edge, and its size as only partly shown. Such a finding is set aside, and the list is
    /// scrolled up until the text is in full view and audited again, page by page to the
    /// list's end. Text a scroll has pushed under the navigation bar or past the list's top
    /// was audited in full view on an earlier page, and is set aside in the same way. On the
    /// last page allowed nothing is set aside. The list is scrolled back to its top afterwards.
    ///
    /// A picture of each page is kept with the results, to be looked at in each scheme and size.
    private func audit(_ screen: String, overSheet: Bool = false) throws {
        let scheme = XCUIDevice.shared.appearance == .dark ? "dark" : "light"
        let largest = app.launchArguments.contains(Self.largestSize)
        var turned: [CGRect] = []
        for page in 1...Self.pages {
            let picture = XCTAttachment(screenshot: app.screenshot())
            let name = page == 1 ? screen : "\(screen), page \(page)"
            picture.name = "\(name), \(scheme), \(app.launchArguments.last ?? "default size")"
            picture.lifetime = .keepAlways
            add(picture)
            var cut: (list: CGRect, by: CGFloat)?
            try app.performAccessibilityAudit(for: largest ? .all : .all.subtracting(.dynamicType)) { issue in
                guard let element = issue.element else {
                    return UIDevice.current.userInterfaceIdiom == .pad && (overSheet || issue.auditType == .dynamicType)
                }
                guard [.contrast, .dynamicType].contains(issue.auditType) else { return false }
                if page < Self.pages, let list = self.list(cutting: element) {
                    if element.frame.maxY > list.maxY {
                        cut = (list, max(cut?.by ?? 0, element.frame.maxY - list.maxY))
                        return true
                    }
                    if page > 1 {
                        return true
                    }
                }
                return self.app.navigationBars.allElementsBoundByIndex.contains { $0.frame.contains(element.frame) }
            }
            guard let cut else { break }
            // Past the cut, by as much again as the fade at the edge, and never past a page.
            drag(cut.list, by: min(cut.by + 60, cut.list.height - 200))
            turned.append(cut.list)
        }
        for list in turned.reversed() {
            drag(list, by: -(list.height - 200))
        }
    }

    /// The most pages of one screen the audit scrolls through.
    private static let pages = 12

    /// The part of a list in view that an element is cut off by: the smallest list it lies
    /// partly in, below any navigation bar drawn over the list's top, when the element runs
    /// past that part's top or bottom.
    private func list(cutting element: XCUIElement) -> CGRect? {
        let lists = (app.collectionViews.allElementsBoundByIndex + app.scrollViews.allElementsBoundByIndex)
            .map(\.frame).filter { $0.intersects(element.frame) }
        guard let list = lists.min(by: { $0.width * $0.height < $1.width * $1.height }) else { return nil }
        let top =
            app.navigationBars.allElementsBoundByIndex.map(\.frame)
            .filter { $0.intersects(list) && $0.midY < list.midY }.map(\.maxY).max() ?? list.minY
        let shown = CGRect(x: list.minX, y: top, width: list.width, height: list.maxY - top)
        return element.frame.minY < shown.minY || element.frame.maxY > shown.maxY ? shown : nil
    }

    /// Scroll a list's content up by a distance, or down by a negative one, slowly, so the
    /// content stops where the finger lifts. The finger stays clear of the home indicator
    /// and the keyboard.
    private func drag(_ list: CGRect, by distance: CGFloat) {
        let keyboard = app.keyboards.firstMatch
        let low = min(list.maxY, keyboard.exists ? keyboard.frame.minY : .infinity) - 80
        let (from, to) = distance > 0 ? (low, low - distance) : (low + distance, low)
        let origin = app.coordinate(withNormalizedOffset: .zero)
        origin.withOffset(CGVector(dx: list.midX, dy: from)).press(
            forDuration: 0.05, thenDragTo: origin.withOffset(CGVector(dx: list.midX, dy: to)), withVelocity: .slow,
            thenHoldForDuration: 0.3)
    }

    /// Open a tab: in the tab bar on an iPhone, and in the bar at the top on an iPad.
    private func openTab(_ name: String) {
        let inTabBar = app.tabBars.buttons[name]
        (inTabBar.exists ? inTabBar : app.buttons[name].firstMatch).tap()
    }

    /// Scroll until an element can be tapped, as a person does at the largest text sizes.
    @discardableResult
    private func reveal(_ element: XCUIElement) -> XCUIElement {
        // The drag starts high on the screen, so it scrolls the content and not the keyboard.
        for _ in 0..<12 where !(element.exists && element.isHittable) {
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.4)).press(
                forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.15)))
        }
        return element
    }

    /// Wait for a sheet to finish sliding up: until the element stays where it is.
    ///
    /// The scanner plays its frames behind the sheet, so the app is never idle, and the test
    /// does not wait for the sheet's slide by itself. Audited during the slide, the words are
    /// measured against the screen they pass over.
    private func holdStill(_ element: XCUIElement) {
        var last = CGRect.null
        for _ in 0..<20 where element.frame != last {
            last = element.frame
            Thread.sleep(forTimeInterval: 0.25)
        }
    }

    private func type(_ text: String, into field: String) {
        let field = app.textFields[field]
        XCTAssertTrue(reveal(field).waitForExistence(timeout: 5))
        field.tap()
        field.typeText(text)
    }

    /// Build the index from drawn photos, and lay out the frames a camera would have seen:
    /// each card held in view for two frames, then an empty table.
    private func writeIndexAndFrames() throws {
        let photos = home.appendingPathComponent("photos")
        try TestSet.writePhotoFolder(to: photos)
        // The app keeps an index loaded from Files in its folder's Index, and uses it at launch.
        try IndexBuilder.build(from: LabelledPhoto.all(in: photos))
            .write(to: home.appendingPathComponent("Index"))
        let frames = home.appendingPathComponent("frames")
        try FileManager.default.createDirectory(at: frames, withIntermediateDirectories: true)
        for (number, card) in (TestSet.distinct + [TestSet.unlimited, TestSet.stranger]).enumerated() {
            for (take, image) in [card.frame(), card.frame(), DrawnCard.emptyTable()].enumerated() {
                try DrawnCard.write(
                    image, to: frames.appendingPathComponent(String(format: "frame-%02d-%d.png", number, take)))
            }
        }
        app.launchEnvironment["RIFFLE_FRAMES"] = frames.path
    }
}
