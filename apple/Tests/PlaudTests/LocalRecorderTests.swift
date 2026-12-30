import Foundation
import Plaud
import PlaudTesting
import XCTest

final class LocalRecorderTests: XCTestCase {
    func testLibraryDownloadsAndPreservesVerifiedAudioOffline() throws {
        try withLocalRecorder { client, _ in
            let initial = try client.recordings()
            XCTAssertEqual(initial.count, 2)
            let item = try XCTUnwrap(initial.first)
            XCTAssertFalse(item.downloaded)
            XCTAssertThrowsError(try client.deleteFromDevice(sessionId: item.sessionId))
            XCTAssertThrowsError(try client.deleteWithoutCopy(sessionId: item.sessionId, expectedSize: item.size + 1))

            try client.download(sessionId: item.sessionId)
            XCTAssertTrue(try client.deletable().contains(item.sessionId))
            try client.rename(sessionId: item.sessionId, title: "회의록")
            let downloaded = try XCTUnwrap(client.recordings().first { $0.sessionId == item.sessionId })
            let path = try XCTUnwrap(downloaded.playbackPath)
            XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: path)).prefix(4), Data("OggS".utf8))
            XCTAssertEqual(downloaded.title, "회의록")

            try client.deleteFromDevice(sessionId: item.sessionId)
            client.disconnect()
            let offline = try XCTUnwrap(client.recordings().first { $0.sessionId == item.sessionId })
            XCTAssertFalse(offline.onDevice)
            XCTAssertTrue(offline.downloaded)

            try client.trash(sessionId: item.sessionId)
            XCTAssertEqual(try client.recordings().first?.trashed, true)
            try client.restore(sessionId: item.sessionId)
            XCTAssertEqual(try client.recordings().first?.title, "회의록")
            try client.trash(sessionId: item.sessionId)
            try client.emptyTrash()
            XCTAssertTrue(try client.recordings().isEmpty)
        }
    }

    func testRecorderCommandsAndHardwareButtonEvents() throws {
        try withLocalRecorder { client, link in
            XCTAssertNil(client.exportSecrets())
            XCTAssertEqual(try client.setDeviceName(name: "Desk Note Pro").name, "Desk Note Pro")
            XCTAssertEqual(try client.setBatteryMode(mode: 1).batteryMode, 1)
            XCTAssertEqual(try client.setBeacon(enabled: true).beacon, true)

            XCTAssertEqual(try client.startRecording().phase, "recording")
            XCTAssertEqual(try client.pauseRecording().phase, "paused")
            XCTAssertEqual(try client.resumeRecording().phase, "recording")
            XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":4000}"#), "null")
            XCTAssertEqual(try client.monitor(seconds: 3).prefix(4), Data("OggS".utf8))
            XCTAssertEqual(try client.stopRecording().phase, "idle")

            XCTAssertEqual(link.command(method: "press_record", params: "{}"), "null")
            XCTAssertEqual(try nextPhase("recording", on: client).phase, "recording")
            XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":4000}"#), "null")
            XCTAssertEqual(link.command(method: "press_record", params: "{}"), "null")
            XCTAssertEqual(try nextPhase("idle", on: client).phase, "idle")
            try client.autoSync()
            XCTAssertTrue(try client.recordings().allSatisfy(\.downloaded))
        }
    }

    func testLiveListenerReceivesMoreThanOneBatchAndCanStop() throws {
        try withLocalRecorder { client, link in
            _ = try client.startRecording()
            XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":6000}"#), "null")
            let listener = LiveBatchCollector(limit: 2)
            try client.monitorLive(listener: listener)
            XCTAssertEqual(listener.batches.count, 2)
            XCTAssertTrue(listener.batches.allSatisfy { $0.count > 4 && $0.starts(with: Data("OggS".utf8)) })
            XCTAssertEqual(try client.stopRecording().phase, "idle")
        }
    }

    func testConfirmedRemovalWithCurrentSize() throws {
        try withLocalRecorder { client, _ in
            let item = try XCTUnwrap(client.recordings().first)
            XCTAssertFalse(item.downloaded)
            try client.deleteWithoutCopy(sessionId: item.sessionId, expectedSize: item.size)
            XCTAssertFalse(try client.recordings().contains { $0.sessionId == item.sessionId })
        }
    }

    func testCancelledDownloadResumesFromItsPartialCopy() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let client = PlaudClient(directory: folder.path)
        defer { client.disconnect() }
        let gatt = CancellingGatt(client: client, link: try TestLink.local(options: #"{"recordingSeconds":[8]}"#))
        _ = try client.connectTest(link: gatt)
        let item = try XCTUnwrap(client.recordings().first)

        XCTAssertThrowsError(try client.download(sessionId: item.sessionId)) { error in
            XCTAssertEqual(error as? PlaudError, .Cancelled)
        }
        let partial = try XCTUnwrap(client.recordings().first)
        XCTAssertGreaterThan(partial.partialBytes, 0)
        XCTAssertLessThan(partial.partialBytes, item.size)
        XCTAssertFalse(partial.downloaded)

        try client.download(sessionId: item.sessionId)
        let completed = try XCTUnwrap(client.recordings().first)
        XCTAssertNotNil(completed.playbackPath)
        XCTAssertTrue(completed.downloaded)
        XCTAssertGreaterThanOrEqual(gatt.resumedFrom, partial.partialBytes)
    }

    private func nextPhase(_ phase: String, on client: PlaudClient) throws -> DeviceStatus {
        let deadline = Date(timeIntervalSinceNow: 3)
        while Date() < deadline {
            if let status = try client.poll(timeoutMs: 100), status.phase == phase { return status }
        }
        throw NSError(domain: "LocalRecorderTests", code: 1, userInfo: [
            NSLocalizedDescriptionKey: "The model did not emit the recorder phase \(phase).",
        ])
    }

    private func withLocalRecorder(_ execute: (PlaudClient, TestLink) throws -> Void) throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let client = PlaudClient(directory: folder.path)
        defer { client.disconnect() }
        let link = try TestLink.local(options: #"{"recordingSeconds":[3,8]}"#)
        XCTAssertEqual(try client.connectTest(link: TestGatt(link)).phase, "idle")
        try execute(client, link)
    }
}


// The client invokes both transport calls on the synchronous SDK thread.
private final class CancellingGatt: Gatt, @unchecked Sendable {
    private weak var client: PlaudClient?
    private let link: TestLink
    private var cancelled = false
    private(set) var resumedFrom: UInt32 = 0

    init(client: PlaudClient, link: TestLink) {
        self.client = client
        self.link = link
    }

    func write(data: Data) -> Bool { link.write(data: data) }
    func disconnect() { link.disconnect() }

    func receive(timeoutMs: UInt32) -> Data? {
        if let progress = client?.progress(), progress.received > 0 {
            if !cancelled {
                cancelled = true
                client?.cancel()
            } else if resumedFrom == 0 {
                resumedFrom = progress.received
            }
        }
        return link.receive(timeoutMs: timeoutMs)
    }
}


// The SDK delivers callbacks serially on the thread calling monitorLive.
private final class LiveBatchCollector: LiveAudio, @unchecked Sendable {
    let limit: Int
    private(set) var batches: [Data] = []

    init(limit: Int) { self.limit = limit }

    func play(ogg: Data) -> Bool {
        batches.append(ogg)
        return batches.count < limit
    }
}
