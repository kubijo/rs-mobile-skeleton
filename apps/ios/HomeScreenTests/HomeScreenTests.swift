import XCTest

/// What iOS shows of the app outside its window.
///
/// Every step names what it wants.
/// What iOS draws itself goes by its English name, so the simulator has to speak English.
final class HomeScreenTests: XCTestCase {
    private let patience: TimeInterval = 20

    private let app = XCUIApplication()
    private let homeScreen = XCUIApplication(bundleIdentifier: "com.apple.springboard")

    private lazy var appName = setting("AppName")
    private lazy var icon = homeScreen.icons
        .matching(NSPredicate(format: "label == %@ AND NOT (value CONTAINS 'Widget')", appName))
        .firstMatch
    private lazy var widget = homeScreen.icons
        .matching(NSPredicate(format: "label == %@ AND value CONTAINS 'Widget'", appName))
        .firstMatch

    override func setUp() {
        continueAfterFailure = false
    }

    func testALinkOpensItsScreen() throws {
        try app.open(XCTUnwrap(URL(string: "\(setting("AppID"))://history")))
        see("Finished sessions", in: app)
    }

    func testTheMenuOnTheIconOpensItsScreens() {
        // iOS has the menu from the app, which therefore has to have run.
        app.launch()
        see("Ready to focus", in: app)
        app.terminate()

        openMenu()
        XCTAssertTrue(homeScreen.buttons["History"].waitForExistence(timeout: patience))
        savePicture("7-icon-menu")
        tap(homeScreen.buttons["History"])
        see("Finished sessions", in: app)

        openMenu()
        tap(homeScreen.buttons["About"])
        see("About this app", in: app)
    }

    func testTheWidgetShowsWhatTheAppSaves() {
        app.launch()
        tap(named("1 min", in: app))

        addWidget()
        see("\"length_s\":60,", in: widget)
        savePicture("8-widget")

        // It is told when the app saves something else.
        app.activate()
        tap(named("50 min", in: app))
        XCUIDevice.shared.press(.home)
        see("\"length_s\":3000,", in: widget)
    }

    // MARK: - The home screen

    private func openMenu() {
        XCUIDevice.shared.press(.home)
        XCTAssertTrue(homeScreen.wait(for: .runningForeground, timeout: patience))
        bringIntoView(icon)
        // Long enough for the menu, and too short for iOS to begin moving the icons.
        icon.press(forDuration: 1.5)
    }

    /// Goes through the pages from the first, as a new icon lands on a later one.
    private func bringIntoView(_ item: XCUIElement) {
        XCTAssertTrue(item.waitForExistence(timeout: patience), "\(item) is not on the home screen")
        if item.isHittable { return }
        XCUIDevice.shared.press(.home)
        for _ in 0 ..< 5 where !item.isHittable {
            homeScreen.swipeLeft()
        }
        XCTAssertTrue(item.isHittable, "\(item) is on no page of the home screen")
    }

    private func addWidget() {
        openMenu()
        tap(homeScreen.buttons["Edit Home Screen"])
        tap(homeScreen.buttons["Edit"])
        tap(homeScreen.buttons["Add Widget"])

        let search = homeScreen.searchFields.firstMatch
        tap(search)
        search.typeText(appName)
        tap(homeScreen.cells.matching(NSPredicate(format: "label == %@", appName)).firstMatch)

        // Its label begins with a plus sign. The button behind the gallery has the same name.
        see("Saved text", in: homeScreen)
        let buttons = homeScreen.buttons.matching(NSPredicate(format: "label ENDSWITH 'Add Widget'"))
        let add = buttons.allElementsBoundByIndex.last { $0.isHittable }
        XCTAssertNotNil(add, "the gallery has no button to add the widget")
        add?.tap()

        tap(homeScreen.buttons["Done"])
        bringIntoView(widget)
    }

    // MARK: - Steps

    private func named(_ name: String, in place: XCUIElement) -> XCUIElement {
        place.descendants(matching: .any).matching(NSPredicate(format: "label == %@", name)).firstMatch
    }

    private func tap(_ item: XCUIElement) {
        XCTAssertTrue(item.waitForExistence(timeout: patience), "there is no \(item) to tap")
        item.tap()
    }

    private func see(_ text: String, in place: XCUIElement) {
        let found = place.descendants(matching: .any)
            .matching(NSPredicate(format: "label CONTAINS %@", text))
            .firstMatch
        XCTAssertTrue(found.waitForExistence(timeout: patience), "“\(text)” is not to be seen")
    }

    /// From `app.toml`, by way of `project.yml`.
    private func setting(_ key: String) -> String {
        guard let value = Bundle(for: Self.self).object(forInfoDictionaryKey: key) as? String else {
            preconditionFailure("the tests' Info.plist has no \(key)")
        }
        return value
    }

    // MARK: - What is left behind

    /// Set by `ios-home-screen.py`. Without it, as when Xcode runs the tests, nothing is written.
    private let pictures = ProcessInfo.processInfo.environment["PICTURES"].map { URL(filePath: $0) }

    private func savePicture(_ name: String) {
        guard let pictures else { return }
        let picture = XCUIScreen.main.screenshot().pngRepresentation
        XCTAssertNoThrow(try picture.write(to: pictures.appending(path: "\(name).png")))
    }

    private var hasFailed = false

    override func record(_ issue: XCTIssue) {
        // Once, as looking at the screen can fail as well.
        if let pictures, !hasFailed {
            hasFailed = true
            let front = app.state == .runningForeground ? app : homeScreen
            try? XCUIScreen.main.screenshot().pngRepresentation.write(to: pictures.appending(path: "failed.png"))
            try? front.debugDescription.write(
                to: pictures.appending(path: "failed.txt"), atomically: true, encoding: .utf8
            )
        }
        super.record(issue)
    }
}
