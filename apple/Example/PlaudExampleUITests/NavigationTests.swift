import XCTest
#if os(iOS)
import UIKit
#endif

@MainActor
final class NavigationTests: XCTestCase {
    #if os(iOS)
    func testRecordReviewDeleteAndNavigateTabs() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        defer { app.terminate() }

        func tap(_ element: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
            XCTAssertTrue(element.waitForExistence(timeout: 15), file: file, line: line)
            element.tap()
        }
        func navigate(to title: String, section: String, file: StaticString = #filePath, line: UInt = #line) {
            if UIDevice.current.userInterfaceIdiom == .pad {
                tap(app.descendants(matching: .any)["section-\(section)"].firstMatch, file: file, line: line)
            } else {
                tap(app.tabBars.buttons[title], file: file, line: line)
            }
        }
        func capture(_ screen: String) {
            let shot = XCTAttachment(screenshot: app.screenshot())
            shot.name = screen
            shot.lifetime = .keepAlways
            add(shot)
        }
        XCTAssertTrue(app.buttons["sign-in"].waitForExistence(timeout: 15))
        capture("Welcome")
        tap(app.buttons["sign-in"])
        XCTAssertTrue(app.textFields.firstMatch.waitForExistence(timeout: 10))
        let passwordNote = app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'Google or Apple'")).firstMatch
        for _ in 0..<3 where !passwordNote.exists { app.swipeUp() }
        XCTAssertTrue(passwordNote.waitForExistence(timeout: 5))
        capture("Sign in")
        tap(app.navigationBars.buttons.firstMatch)
        tap(app.buttons["try-simulation"])
        let rows = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'recording-'"))
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 15))
        let initial = Set(rows.allElementsBoundByIndex.map(\.identifier))
        tap(app.buttons["record"])
        tap(app.buttons["pause"])
        capture("Recordings")
        tap(app.buttons["resume"])
        XCTAssertTrue(app.buttons["pause"].waitForExistence(timeout: 10))
        tap(app.buttons["stop"])
        XCTAssertTrue(app.buttons["record"].waitForExistence(timeout: 10))
        let added = rows.matching(NSPredicate(format: "NOT (identifier IN %@)", Array(initial))).firstMatch
        tap(added)
        tap(app.buttons["playback-play"])
        XCTAssertTrue(app.buttons["playback-pause"].waitForExistence(timeout: 5))
        capture("Recording detail")
        tap(app.buttons["Rename"])
        let title = app.textFields.firstMatch
        tap(title)
        title.typeText("Studio take")
        capture("Rename")
        tap(app.buttons["Save"])
        XCTAssertTrue(app.navigationBars["Studio take"].waitForExistence(timeout: 10))
        let remove = app.buttons["delete-from-device"]
        if !remove.isHittable { app.swipeUp() }
        tap(remove)
        let alert = app.alerts["Delete from the Note Pro?"]
        tap(alert.buttons["Cancel"])
        XCTAssertTrue(remove.waitForExistence(timeout: 5))
        tap(remove)
        tap(alert.buttons["Delete"])
        let removed = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == NO"), object: remove)
        XCTAssertEqual(XCTWaiter.wait(for: [removed], timeout: 10), .completed)
        XCTAssertTrue(app.buttons["playback-play"].exists)
        tap(app.buttons["Move to trash"])
        XCTAssertTrue(app.buttons["record"].waitForExistence(timeout: 10))

        navigate(to: "Device", section: "device")
        XCTAssertTrue(app.navigationBars["Device"].waitForExistence(timeout: 10))
        capture("Device")
        app.swipeUp()
        XCTAssertTrue(app.staticTexts["USB disk"].waitForExistence(timeout: 5))
        navigate(to: "Settings", section: "settings")
        XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: 10))
        XCTAssertFalse(app.staticTexts["The trash is empty"].exists)
        navigate(to: "Device", section: "device")
        for _ in 0..<3 where !app.buttons["Disconnect"].isHittable { app.swipeDown() }
        tap(app.buttons["Disconnect"])
        navigate(to: "Settings", section: "settings")
        XCTAssertTrue(app.staticTexts["The Note Pro is not connected."].waitForExistence(timeout: 10))
        capture("Settings")
        tap(app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Trash'")).firstMatch)
        XCTAssertTrue(app.navigationBars["Trash"].waitForExistence(timeout: 10))
        let trashed = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Studio take'")).firstMatch
        XCTAssertTrue(trashed.waitForExistence(timeout: 10))
        XCTAssertFalse(trashed.label.contains("cannot be played"))
        tap(app.buttons["Restore"])
        XCTAssertTrue(app.staticTexts["The trash is empty"].waitForExistence(timeout: 10))
        capture("Trash")
    }
    #elseif os(macOS)
    func testSimulationNavigatesLibrarySidebar() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        defer { app.terminate() }

        let simulation = app.buttons["try-simulation"]
        XCTAssertTrue(simulation.waitForExistence(timeout: 15))
        simulation.click()
        XCTAssertTrue(app.buttons["record"].waitForExistence(timeout: 15))

        let device = app.descendants(matching: .any)["section-device"].firstMatch
        XCTAssertTrue(device.waitForExistence(timeout: 10))
        device.click()
        XCTAssertTrue(app.buttons["Disconnect"].waitForExistence(timeout: 10))

        let settings = app.descendants(matching: .any)["section-settings"].firstMatch
        XCTAssertTrue(settings.waitForExistence(timeout: 10))
        settings.click()
        XCTAssertTrue(app.descendants(matching: .any)["automatic-downloads"].firstMatch.waitForExistence(timeout: 10))
    }
    #endif
}
