import AVFoundation
import Foundation
import Plaud
import PlaudTesting
import XCTest
@testable import PlaudExample

final class BridgeAndPlaybackTests: XCTestCase {
    func testKeychainStoresUpdatesAndRemovesAnOpaqueSession() throws {
        let credentials = Credentials(account: "test-\(UUID().uuidString)")
        defer { try? credentials.remove() }

        XCTAssertNil(try credentials.read())
        let initial = Data([0, 1, 2, 3])
        try credentials.save(initial)
        XCTAssertEqual(try credentials.read(), initial)

        let updated = Data([4, 5, 6, 7])
        try credentials.save(updated)
        XCTAssertEqual(try credentials.read(), updated)

        try credentials.remove()
        XCTAssertNil(try credentials.read())
    }

    func testDownloadsAndDecodesOggOpusThroughCoreAudio() throws {
        let client = try makeClient()
        defer { client.disconnect() }
        let link = try TestLink.local(options: #"{"recordingSeconds":[3]}"#)
        XCTAssertEqual(try client.connectTest(link: TestGatt(link)).phase, "idle")
        let item = try XCTUnwrap(client.recordings().first)
        try client.download(sessionId: item.sessionId)
        let path = try XCTUnwrap(client.recordings().first?.playbackPath)
        try assertDecodes(Data(contentsOf: URL(fileURLWithPath: path)), seconds: 3)
    }

    func testDecodesSuccessiveLiveOggBatches() throws {
        let client = try makeClient()
        defer { client.disconnect() }
        let link = try TestLink.local(options: "{}")
        _ = try client.connectTest(link: TestGatt(link))
        _ = try client.startRecording()
        XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":6000}"#), "null")
        let batches = LiveBatchCollector()
        try client.monitorLive(listener: batches)
        XCTAssertEqual(batches.received.count, 2)
        for bytes in batches.received {
            try assertDecodes(bytes, seconds: 0.02)
        }
        XCTAssertEqual(try client.stopRecording().phase, "idle")
    }

    func testExternalBridgeWhenConfigured() async throws {
        guard let configuration = BridgeConfiguration.launch else {
            throw XCTSkip("Set PLAUD_TEST_GATT_URL and PLAUD_TEST_TOKEN to run the external bridge test.")
        }
        let client = try makeClient()
        defer { client.disconnect() }
        let link = try TestLink.remote(url: configuration.url, token: configuration.token)
        let api = try Bridge(url: configuration.url, token: configuration.token)
        XCTAssertEqual(try client.connectTest(link: TestGatt(link)).phase, "idle")
        let status = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(api.status().utf8)) as? [String: Any])
        XCTAssertNil(status["error"])
        XCTAssertFalse(try client.recordings().isEmpty)
    }

    private func makeClient() throws -> PlaudClient {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: folder) }
        return PlaudClient(directory: folder.path)
    }

    private func assertDecodes(_ bytes: Data, seconds: Double) throws {
        let caf = try OggPlayback.makeCAF(from: bytes)
        defer { try? FileManager.default.removeItem(at: caf) }
        let audio = try AVAudioFile(forReading: caf)
        let player = try AVAudioPlayer(contentsOf: caf)
        XCTAssertGreaterThanOrEqual(player.duration, seconds - 0.05)
        let buffer = try XCTUnwrap(AVAudioPCMBuffer(pcmFormat: audio.processingFormat, frameCapacity: 4_096))
        try audio.read(into: buffer)
        XCTAssertGreaterThan(buffer.frameLength, 0)
    }
}

private final class LiveBatchCollector: LiveAudio, @unchecked Sendable {
    private(set) var received: [Data] = []

    func play(ogg: Data) -> Bool {
        received.append(ogg)
        return received.count < 2
    }
}
