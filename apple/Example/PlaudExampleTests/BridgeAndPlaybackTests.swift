import AVFoundation
import Foundation
import Plaud
import PlaudTesting
import XCTest
@testable import PlaudExample

private final class Discovery: ScanObserver {
    func unavailable() {}
}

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
        let api = try Bridge(url: configuration.url, token: configuration.token)
        let data = try api.scan(timeoutMs: 5000, observer: Discovery())
        XCTAssertEqual(notePro(manufacturerData: data)?.versionCode, 67585)
        let link = try TestLink.remote(url: configuration.url, token: configuration.token)
        XCTAssertEqual(try client.connectTest(link: TestGatt(link)).phase, "idle")
        let status = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(api.status().utf8)) as? [String: Any])
        XCTAssertNil(status["error"])
        XCTAssertFalse(try client.recordings().isEmpty)
    }

    func testRenodeGuestUART() async throws {
        let env = ProcessInfo.processInfo.environment
        guard let url = env["PLAUD_RENODE_URL"], let token = env["PLAUD_RENODE_TOKEN"] else {
            throw XCTSkip("Run the separate Renode guest check in docs/renode.md.")
        }
        let challenge = try XCTUnwrap(UInt16(env["PLAUD_RENODE_CHALLENGE"] ?? ""))
        try await Task.detached(priority: .medium) {
            let link = try TestLink.remote(url: url, token: token)
            defer { link.disconnect() }
            let bytes = [UInt8(challenge >> 8), UInt8(challenge & 255)]
            for (index, byte) in bytes.enumerated() {
                XCTAssertTrue(link.write(data: Data([byte])))
                XCTAssertEqual(link.receive(timeoutMs: 5000), Data([UInt8(index + 1), byte ^ 0xa5]))
            }
        }.value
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
