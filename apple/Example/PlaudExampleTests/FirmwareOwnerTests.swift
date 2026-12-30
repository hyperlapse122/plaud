import Foundation
import Plaud
import PlaudTesting
import XCTest
@testable import PlaudExample

private final class BoardLink: RecorderLink, @unchecked Sendable {
    private let link: TestLink
    private let lock = NSLock()
    private var closed = false

    init(url: String, token: String) throws { link = try TestLink.remote(url: url, token: token) }

    var isClosed: Bool { lock.withLock { closed } }
    func write(data: Data) -> Bool { link.write(data: data) }
    func receive(timeoutMs: UInt32) -> Data? {
        let data = link.receive(timeoutMs: timeoutMs)
        // An empty value means that the recorder ended the connection.
        if data?.isEmpty == true { lock.withLock { closed = true } }
        return data
    }
    func disconnect() {
        lock.withLock { closed = true }
        link.disconnect()
    }
}

private final class Quiet: ScanObserver, @unchecked Sendable {
    func unavailable() {}
}

/// Replaces the radio of the phone with the link to the board. The account, the SDK and the library are the real ones.
@MainActor
private final class BoardRadio: RecorderRadio {
    private let configuration: BridgeConfiguration
    private let bridge: Bridge
    private let id = UUID()
    private var search: Task<Void, Never>?
    private(set) var connections = 0

    init(configuration: BridgeConfiguration, bridge: Bridge) {
        self.configuration = configuration
        self.bridge = bridge
    }

    func search(restoring: NearbyNotePro?, found: @escaping (NearbyNotePro) -> Void,
                stateChanged: @escaping (BluetoothProblem?) -> Void) {
        stopSearch()
        stateChanged(nil)
        let bridge = self.bridge
        search = Task {
            while !Task.isCancelled {
                // The recorder does not advertise during a connection and for a moment after it.
                let data = await Task.detached { try? bridge.scan(timeoutMs: 1_000, observer: Quiet()) }.value
                if Task.isCancelled { return }
                if let data, let device = BluetoothRadio.remembered(id: id, manufacturerData: data) { found(device) }
                try? await Task.sleep(for: .milliseconds(200))
            }
        }
    }

    func stopSearch() {
        search?.cancel()
        search = nil
    }

    func setBackground(_ background: Bool) {}

    func connect(to device: NearbyNotePro) async throws -> BoardLink {
        connections += 1
        let configuration = self.configuration
        return try await Task.detached { try BoardLink(url: configuration.url, token: configuration.token) }.value
    }
}

/// An owner's session with the unmodified application of a recorder, which runs in Renode on the host.
@MainActor
final class FirmwareOwnerTests: XCTestCase {
    private struct Timeout: Error {
        let step: String
    }

    private func until(_ step: String, _ app: AppModel, _ ready: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(90)
        while !ready() {
            if ContinuousClock.now >= deadline {
                let problems = [app.problem, app.listProblem, app.transferProblem, app.monitorProblem].compactMap(\.self)
                throw Timeout(step: "\(step): \(app.connection), \(app.status?.phase ?? "no status"), \(problems)")
            }
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    private func secret(_ name: String) throws -> String {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment[name], "Set \(name)")
        return try String(contentsOfFile: path, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func testOwnerOperatesTheVendorApplication() async throws {
        guard ProcessInfo.processInfo.environment["PLAUD_PASSWORD_FILE"] != nil,
              let configuration = BridgeConfiguration.launch else {
            throw XCTSkip("Run tools/test-mobile.py with --firmware.")
        }
        let name = "PlaudFirmware-\(UUID().uuidString)"
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(name, isDirectory: true)
        let preferences = try XCTUnwrap(UserDefaults(suiteName: name))
        let credentials = Credentials(account: name)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let bridge = try Bridge(url: configuration.url, token: configuration.token)
        let radio = BoardRadio(configuration: configuration, bridge: bridge)
        let app = AppModel(credentials: credentials, preferences: preferences, libraryDirectory: directory, radio: radio)
        addTeardownBlock {
            await app.disconnect()
            try? credentials.remove()
            UserDefaults(suiteName: name)?.removePersistentDomain(forName: name)
            try? FileManager.default.removeItem(at: directory)
        }
        func board(_ method: String, _ params: String = "{}") async {
            let result = await Task.detached { bridge.command(method: method, params: params) }.value
            XCTAssertEqual(result, "null")
        }

        await app.start()
        try await app.signIn(email: secret("PLAUD_EMAIL_FILE"), password: secret("PLAUD_PASSWORD_FILE"),
                             responseKey: secret("PLAUD_RESPONSE_KEY_FILE"))
        XCTAssertTrue(app.needsDevice)
        app.search()
        try await until("Discover", app) { !app.nearby.isEmpty }
        let device = try XCTUnwrap(app.nearby.first)
        XCTAssertEqual(device.advertisement.bound, true)
        app.choose(device, allowRegistration: false)
        try await until("Connect", app) { app.connection == .connected && app.isIdle }
        XCTAssertEqual(app.status?.firmware, 67585)
        XCTAssertEqual(app.status?.battery, 80)
        XCTAssertTrue(app.recordings.isEmpty)

        try await app.recordingCommand { try $0.startRecording() }
        XCTAssertEqual(app.status?.phase, "recording")
        let first = try XCTUnwrap(app.status?.sessionId)
        app.listen()
        try await until("Hear live audio", app) { app.monitorPlaying }
        app.stopListening()
        try await until("Stop listening", app) { !app.monitoring }
        XCTAssertNil(app.monitorProblem)
        try await app.recordingCommand { try $0.pauseRecording() }
        XCTAssertEqual(app.status?.phase, "paused")
        try await app.recordingCommand { try $0.resumeRecording() }
        XCTAssertEqual(app.status?.phase, "recording")
        try await app.recordingCommand { try $0.stopRecording() }
        func downloaded(_ id: UInt32) -> Bool {
            app.isIdle && !app.transferRunning && app.recordings.contains { $0.sessionId == id && $0.playbackPath != nil }
        }
        try await until("Download the first recording", app) { downloaded(first) }

        await board("press_record")
        try await until("Record with the button", app) { app.status?.phase == "recording" }
        let second = try XCTUnwrap(app.status?.sessionId)
        // The application deletes a recording of less than about a second.
        try await Task.sleep(for: .seconds(3))
        await board("press_record")
        try await until("Download the second recording", app) { downloaded(second) }
        let copies = try await app.verifiedCopies()
        XCTAssertEqual(Set(copies), [first, second])

        try await app.updateLibrary { _ = try $0.deleteVerifiedRecordings(sessionIds: [first]) }
        XCTAssertEqual(app.recordings.first { $0.sessionId == first }?.onDevice, false)
        XCTAssertEqual(app.recordings.first { $0.sessionId == second }?.onDevice, true)
        try await app.changeStatus { try $0.setDeviceName(name: "Desk recorder") }
        XCTAssertEqual(app.status?.name, "Desk recorder")
        await board("set_charging", #"{"on":true}"#)
        try await until("Charge", app) { app.status?.charging == true }

        await board("drop_link")
        try await until("Notice the lost connection", app) { app.connection != .connected }
        try await until("Reconnect", app) { app.connection == .connected && app.isIdle }
        XCTAssertEqual(app.status?.name, "Desk recorder")
        XCTAssertEqual(radio.connections, 2)

        try await app.signOut()
        XCTAssertEqual(app.session, .signedOut)
        XCTAssertNil(try credentials.read())
        let log = await Task.detached { bridge.status() }.value
        XCTAssertFalse(log.contains("rom: missing"), "The application needs a ROM service.")
    }
}
