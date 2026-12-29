import Foundation
import Plaud
import PlaudHost
import PlaudTesting
import XCTest

final class BridgeTests: XCTestCase {
    func testReadJourneyChecksStatusAndRefusesASecondRecording() throws {
        let host = try Emulator(options: #"{"port":0,"recordingSeconds":[3,8]}"#)
        defer { host.shutdown() }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let client = PlaudClient(directory: folder.path)
        defer { client.disconnect() }
        let link = try TestLink.remote(url: host.url(), token: host.token())
        let status = try client.connectTest(link: TestGatt(link))
        XCTAssertEqual(status.phase, "idle")
        XCTAssertLessThanOrEqual(try XCTUnwrap(status.battery), 100)
        let total = try XCTUnwrap(status.totalBytes)
        XCTAssertGreaterThan(total, 0)
        XCTAssertLessThanOrEqual(try XCTUnwrap(status.freeBytes), total)
        XCTAssertFalse(status.name.isEmpty)
        XCTAssertNotNil(status.batteryMode)
        XCTAssertNotNil(status.beacon)
        let list = try client.recordings()
        XCTAssertEqual(list.count, 2)
        XCTAssertEqual(Set(list.map(\.sessionId)).count, list.count)

        _ = try host.command(method: "press_record", params: "{}")
        let active = try client.refresh()
        XCTAssertEqual(active.phase, "recording")
        XCTAssertThrowsError(try client.startRecording())
        XCTAssertEqual(try client.refresh().sessionId, active.sessionId)
        _ = try host.command(method: "press_record", params: "{}")
        XCTAssertEqual(try client.refresh().phase, "idle")
    }

    func testLoopbackConnectionReportsButtonEventsAndReconnects() throws {
        let emulator = try Emulator(options: #"{"port":0,"recordingSeconds":[3]}"#)
        defer { emulator.shutdown() }
        let bridge = try Bridge(url: emulator.url(), token: emulator.token())
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let client = PlaudClient(directory: folder.path)
        defer { client.disconnect() }

        let gatt = TestGatt(try TestLink.remote(url: emulator.url(), token: emulator.token()))
        XCTAssertEqual(try client.connectTest(link: gatt).phase, "idle")
        let initial = try XCTUnwrap(client.recordings().first)
        try client.download(sessionId: initial.sessionId)

        XCTAssertEqual(bridge.command(method: "press_record", params: "{}"), "null")
        let until = Date(timeIntervalSinceNow: 3)
        var phase: String?
        while Date() < until && phase != "recording" {
            phase = try client.poll(timeoutMs: 100)?.phase
        }
        XCTAssertEqual(phase, "recording")
        XCTAssertEqual(bridge.command(method: "advance_time", params: #"{"milliseconds":4000}"#), "null")
        XCTAssertEqual(bridge.command(method: "press_record", params: "{}"), "null")
        XCTAssertEqual(bridge.command(method: "drop_link", params: "{}"), "null")

        XCTAssertThrowsError(try client.refresh())
        let offline = try XCTUnwrap(client.recordings().first { $0.sessionId == initial.sessionId })
        XCTAssertTrue(offline.downloaded)
        let fresh = TestGatt(try TestLink.remote(url: emulator.url(), token: emulator.token()))
        XCTAssertEqual(try client.connectTest(link: fresh).phase, "idle")
        XCTAssertEqual(try client.recordings().count, 2)
        XCTAssertTrue(bridge.events(since: 0).contains("drop_link"))
    }
}
