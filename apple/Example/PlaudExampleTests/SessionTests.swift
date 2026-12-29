import Foundation
import Plaud
import PlaudTesting
import XCTest
@testable import PlaudExample

@MainActor
final class SessionTests: XCTestCase {
    private func waitFor(_ message: String, until ready: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(15)
        while !ready() {
            if ContinuousClock.now >= deadline { throw WaitError.timeout(message) }
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    private enum WaitError: Error {
        case timeout(String)
    }

    func testAutomaticDownloadFollowsButtonAndRecoversConnection() async throws {
        guard let config = BridgeConfiguration.launch else {
            throw XCTSkip("Start an isolated host with tools/test-mobile.py.")
        }
        let bridge = try await Task.detached { try Bridge(url: config.url, token: config.token) }.value
        let app = AppModel()
        addTeardownBlock { await app.leaveSimulation() }
        app.enterSimulation(.bridge(config))
        try await waitFor("Initial connection") { app.connection == .connected && !app.recordings.isEmpty }
        try await waitFor("Initial sync") {
            !app.transferRunning && (app.transferProblem != nil || app.recordings.allSatisfy { $0.playbackPath != nil })
        }
        XCTAssertNil(app.transferProblem)
        XCTAssertTrue(app.recordings.allSatisfy { $0.playbackPath != nil })
        let before = app.recordings.count
        func send(_ method: String, _ params: String = "{}") async throws {
            let result = await Task.detached { bridge.command(method: method, params: params) }.value
            XCTAssertEqual(result, "null")
        }
        try await send("press_record")
        try await waitFor("Hardware button start") { app.status?.phase == "recording" }
        let id = try XCTUnwrap(app.status?.sessionId)
        try await send("advance_time", #"{"milliseconds":3000}"#)
        try await send("press_record")
        try await waitFor("Automatic sync after stop") {
            app.isIdle && !app.transferRunning && app.recordings.count == before + 1
                && app.recordings.contains { $0.sessionId == id && $0.playbackPath != nil }
        }
        let copies = try await app.verifiedCopies()
        XCTAssertTrue(copies.contains(id))
        try await app.updateLibrary { try $0.rename(sessionId: id, title: "Interview") }
        XCTAssertEqual(app.recordings.first { $0.sessionId == id }?.title, "Interview")
        try await app.updateLibrary { try $0.trash(sessionId: id) }
        XCTAssertTrue(app.recordings.contains { $0.sessionId == id && $0.trashed })
        try await app.updateLibrary { try $0.restore(sessionId: id) }
        XCTAssertTrue(app.recordings.contains { $0.sessionId == id && !$0.trashed })
        try await send("drop_link")
        try await waitFor("Drop detection") { app.connection == .waiting }
        try await waitFor("Reconnect") { app.connection == .connected && app.isIdle }
        let recovered = try await app.verifiedCopies()
        XCTAssertTrue(recovered.contains(id))
    }
}
