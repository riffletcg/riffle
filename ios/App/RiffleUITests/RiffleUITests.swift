import ScanCore
import ScanFixtures
import ScanVision
import XCTest

/// The flows that need no camera, run in the simulator. Drawn frames go to the app through
/// the same seam the camera's frames take. The test runner and the app must share a file
/// system, which they do in the simulator and do not on a phone.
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
        app.tabBars.buttons["Saved"].tap()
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
        app.tabBars.buttons["Saved"].tap()
        XCTAssertTrue(app.otherElements["lot-AAA001-none-normal"].waitForExistence(timeout: 5))
        app.terminate()
        app.launch()
        app.tabBars.buttons["Saved"].tap()
        XCTAssertTrue(app.otherElements["lot-AAA001-none-normal"].waitForExistence(timeout: 10))
    }

    func testTheNamedTestSetIsScannedAskedAboutRefusedCorrectedAndExported() throws {
        try writeIndexAndFrames()
        app.launch()
        app.buttons["start"].tap()

        // Three cards are saved unprompted, then the card in two editions is asked about.
        XCTAssertTrue(app.staticTexts["Which printing is this?"].waitForExistence(timeout: 60))
        app.buttons.matching(NSPredicate(format: "label CONTAINS 'unlimited edition'")).firstMatch.tap()

        // The card outside the index is refused, and nothing is saved for it.
        XCTAssertTrue(app.staticTexts["Not in the index. Nothing was saved."].waitForExistence(timeout: 60))
        app.tabBars.buttons["Saved"].tap()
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
        app.buttons.matching(NSPredicate(format: "label CONTAINS 'alpha edition'")).firstMatch.tap()
        XCTAssertTrue(app.otherElements["lot-TST004-alpha-normal"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.otherElements["lot-TST004-unlimited-normal"].exists)

        // The export offers the collection alone, and the scan trace only beside it.
        app.buttons["export"].tap()
        XCTAssertTrue(app.buttons["The collection"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["The collection and the scan trace"].exists)
    }

    private func type(_ text: String, into field: String) {
        let field = app.textFields[field]
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        field.typeText(text)
    }

    /// Build the index from drawn photos, and lay out the frames a camera would have seen:
    /// each card held in view for two frames, then an empty table.
    private func writeIndexAndFrames() throws {
        let photos = home.appendingPathComponent("photos")
        try TestSet.writePhotoFolder(to: photos)
        try IndexBuilder.build(from: LabelledPhoto.all(in: photos)).write(to: home.appendingPathComponent("index.json"))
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
