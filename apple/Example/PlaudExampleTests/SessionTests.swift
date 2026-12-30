import CryptoKit
import Foundation
import Plaud
import PlaudTesting
import Security
import SwiftUI
#if os(iOS)
import UIKit
#endif
import XCTest
@testable import PlaudExample

@MainActor
private final class PickerRadio: RecorderRadio {
    var report: ((BluetoothProblem?) -> Void)?
    var discover: ((NearbyNotePro) -> Void)?
    func search(restoring: NearbyNotePro?, found: @escaping (NearbyNotePro) -> Void,
                stateChanged: @escaping (BluetoothProblem?) -> Void) {
        discover = found
        report = stateChanged
    }
    func stopSearch() {
        report = nil
        discover = nil
    }
    func setBackground(_ background: Bool) {}
    func connect(to device: NearbyNotePro) async throws -> BluetoothGatt {
        XCTFail("Discovery must wait for the owner's selection")
        throw BluetoothProblem.connectionFailed
    }
}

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

    func testRecorderCommandsAutomaticallyDownloadNewRecording() async throws {
        let link = try TestLink.local(options: #"{"now":1700000000000,"recordingSeconds":[]}"#)
        let fixture = try isolatedApp { _ in (link, TestGatt(link)) }
        let app = fixture.app
        app.enterSimulation()
        addTeardownBlock { await app.leaveSimulation() }
        try await waitFor("Recorder connected") { app.connection == .connected && app.isIdle }

        try await app.recordingCommand { try $0.startRecording() }
        XCTAssertEqual(app.status?.phase, "recording")
        let id = try XCTUnwrap(app.status?.sessionId)
        do {
            try await app.recordingCommand { try $0.startRecording() }
            XCTFail("A second recording started while the recorder was running.")
        } catch {
            XCTAssertEqual(AppProblem.key(for: error), "recordingActive")
        }
        do {
            try await app.changeStatus { try $0.setDeviceName(name: "Desk") }
            XCTFail("The device name changed while the recorder was running.")
        } catch {
            XCTAssertEqual(AppProblem.key(for: error), "recordingActive")
        }

        XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":2000}"#), "null")
        try await app.recordingCommand { try $0.pauseRecording() }
        XCTAssertEqual(app.status?.phase, "paused")
        XCTAssertEqual(app.status?.sessionId, id)
        XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":60000}"#), "null")
        try await app.recordingCommand { try $0.resumeRecording() }
        XCTAssertEqual(app.status?.phase, "recording")
        XCTAssertEqual(app.status?.sessionId, id)
        XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":1000}"#), "null")
        try await app.recordingCommand { try $0.stopRecording() }
        XCTAssertTrue(app.isIdle)
        try await waitFor("New recording downloaded automatically") {
            !app.transferRunning && app.recordings.contains { $0.sessionId == id && $0.playbackPath != nil }
        }
        XCTAssertEqual(app.recordings.first?.seconds, 3)
        let verified = try await app.verifiedCopies()
        XCTAssertEqual(verified, [id])
    }

    func testButtonRecordingInterruptsAndAutomaticallyResumesDownload() async throws {
        let link = try TestLink.local(options: #"{"now":1700000000000,"recordingSeconds":[12]}"#)
        let gate = TransferGate(link: link)
        let fixture = try isolatedApp { client in
            gate.client = client
            return (link, gate)
        }
        let app = fixture.app
        app.enterSimulation()
        addTeardownBlock { await app.leaveSimulation() }
        defer { gate.release() }

        try await waitFor("Download in progress") { (app.transfer?.received ?? 0) > 0 }
        let checkpoint = try XCTUnwrap(app.transfer)
        try await app.pressRecordButton()
        gate.release()
        try await waitFor("Recording interrupted the download") {
            app.status?.phase == "recording" && !app.transferRunning
        }
        XCTAssertNil(app.transferProblem)
        XCTAssertFalse(app.recordings.contains(where: \.downloaded))
        let newRecording = try XCTUnwrap(app.status?.sessionId)

        XCTAssertEqual(link.command(method: "advance_time", params: #"{"milliseconds":3000}"#), "null")
        try await app.pressRecordButton()
        try await waitFor("Both recordings downloaded automatically") {
            app.isIdle && !app.transferRunning && app.recordings.count == 2
                && app.recordings.allSatisfy { $0.playbackPath != nil }
        }
        let verified = try await app.verifiedCopies()
        XCTAssertEqual(Set(verified), [checkpoint.sessionId, newRecording])
        let offsets = gate.startOffsets(for: checkpoint.sessionId)
        XCTAssertEqual(offsets.count, 2)
        XCTAssertEqual(offsets.first, 0)
        XCTAssertGreaterThanOrEqual(try XCTUnwrap(offsets.last), checkpoint.received)
    }

    func testStopCancelsActiveAndUnstartedDownloads() async throws {
        let link = try TestLink.local(options: #"{"recordingSeconds":[12,12]}"#)
        let gate = TransferGate(link: link)
        let worker = DispatchQueue(label: "PlaudExampleTests.download")
        let fixture = try isolatedApp(worker: worker) { client in
            gate.client = client
            return (link, gate)
        }
        let app = fixture.app
        app.setAutomatic(false)
        app.enterSimulation()
        addTeardownBlock { await app.leaveSimulation() }
        defer { gate.release() }
        try await waitFor("Initial list") { app.recordings.count == 2 }

        worker.suspend()
        app.download()
        await Task.yield()
        app.cancelTransfer()
        worker.resume()
        try await waitFor("Unstarted download cancelled") { !app.transferRunning }
        XCTAssertTrue(app.recordings.allSatisfy { !$0.downloaded && $0.partialBytes == 0 })

        app.download()
        try await waitFor("First of two downloads in progress") { (app.transfer?.received ?? 0) > 0 }
        let first = try XCTUnwrap(app.transfer?.sessionId)
        let second = try XCTUnwrap(app.recordings.first { $0.sessionId != first }?.sessionId)
        try await app.refresh()
        XCTAssertTrue(app.transferRunning)
        app.download(second)
        app.cancelTransfer()
        gate.release()

        try await waitFor("Active download cancelled") { !app.transferRunning }
        try await app.refresh()
        XCTAssertEqual(app.transferProblem, "transferStopped")
        XCTAssertEqual(app.recordings.count, 2)
        XCTAssertTrue(app.recordings.allSatisfy { !$0.downloaded && $0.playbackPath == nil })
        XCTAssertGreaterThan(try XCTUnwrap(app.recordings.first { $0.sessionId == first }).partialBytes, 0)
        XCTAssertEqual(app.recordings.first { $0.sessionId == second }?.partialBytes, 0)
        XCTAssertEqual(gate.startOffsets(for: first), [0])
        XCTAssertTrue(gate.startOffsets(for: second).isEmpty)
    }

    func testUSBModeExplainsListTimeoutAndRefreshRecovers() async throws {
        let link = try TestLink.local(options: #"{"recordingSeconds":[3,8,12]}"#)
        XCTAssertEqual(link.command(method: "set_usb_disk", params: #"{"on":true}"#), "null")
        let fixture = try isolatedApp { _ in (link, TestGatt(link)) }
        let app = fixture.app
        app.setAutomatic(false)
        app.enterSimulation()
        addTeardownBlock { await app.leaveSimulation() }
        try await waitFor("Recorder did not send a list in USB disk mode") { app.listProblem != nil }
        XCTAssertEqual(app.connection, .connected)
        XCTAssertEqual(app.listProblem, "listUnavailable")
        XCTAssertTrue(app.recordings.isEmpty)

        XCTAssertEqual(link.command(method: "set_usb_disk", params: #"{"on":false}"#), "null")
        try await app.refresh()
        XCTAssertNil(app.listProblem)
        XCTAssertEqual(app.recordings.count, 3)
        XCTAssertTrue(app.recordings.allSatisfy(\.onDevice))
    }

    func testRecordingsOnTheDeviceStayListedWhileItIsOutOfReach() async throws {
        let link = try TestLink.local(options: #"{"recordingSeconds":[3,8]}"#)
        let app = try isolatedApp { _ in (link, TestGatt(link)) }.app
        app.setAutomatic(false)
        app.enterSimulation()
        addTeardownBlock { await app.leaveSimulation() }
        try await waitFor("Initial list") { app.recordings.count == 2 }
        let listed = app.recordings.map(\.sessionId)

        await app.disconnect()
        XCTAssertEqual(app.connection, .off)
        XCTAssertEqual(app.recordings.map(\.sessionId), listed)
        XCTAssertTrue(app.recordings.allSatisfy { $0.onDevice && !$0.downloaded })
        XCTAssertFalse(app.canDownload)

        await app.leaveSimulation()
        XCTAssertTrue(app.recordings.isEmpty)
    }

    func testRefusedAccountStopsReconnecting() async throws {
        let app = try isolatedApp { _ in throw PlaudError.AccountRejected }.app
        app.enterSimulation()
        addTeardownBlock { await app.leaveSimulation() }
        try await waitFor("Refusal reported") { app.problem != nil }
        XCTAssertEqual(app.problem, "accountRejected")
        XCTAssertEqual(app.connection, .off)
    }

    func testUnavailableBridgeExplainsWhatToCheckAndKeepsRetrying() async throws {
        var configurations = [BridgeConfiguration(url: "ws://127.0.0.1:1/gatt", token: "synthetic-token")]
        if let host = BridgeConfiguration.launch { configurations.append(.init(url: host.url, token: "wrong-token")) }
        for configuration in configurations {
            let app = try isolatedApp().app
            app.enterSimulation(.bridge(configuration))
            addTeardownBlock { await app.leaveSimulation() }
            try await waitFor("Bridge failure reported") { app.problem != nil }
            XCTAssertEqual(app.problem, "bridgeFailed")
            XCTAssertEqual(app.connection, .waiting)
        }
    }

    func testDevicePickerHandlesPermissionRecoveryAndIgnoresOldScans() async throws {
        let fixture = try isolatedApp()
        try fixture.credentials.save(savedOwner(accountID: "synthetic-owner"))
        let radio = PickerRadio()
        let app = AppModel(credentials: fixture.credentials, preferences: fixture.preferences,
                           libraryDirectory: fixture.directory, radio: radio)
        await app.start()
        XCTAssertTrue(app.needsDevice)
        #if os(iOS)
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        let picker = UIHostingController(rootView: NavigationStack { ChooseDeviceView(model: app) })
        window.rootViewController = picker
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        #else
        app.search()
        #endif
        defer { app.stopChoosing() }
        try await waitFor("Picker did not start discovery") { radio.report != nil }
        let stale = try XCTUnwrap(radio.report)
        stale(.authorizationDenied)
        XCTAssertEqual(app.problem, "bluetoothDenied")
        XCTAssertEqual(app.connection, .waiting)
        app.search()
        stale(.poweredOff)
        XCTAssertNil(app.problem)
        XCTAssertEqual(app.connection, .searching)
        let found = try XCTUnwrap(radio.discover)
        let bytes = Data([0x5d, 0, 2, 0x71, 3, 4, 0x56, 1, 8, 1, 8, 0x88, 0x10,
                          0, 0, 0, 0, 0, 1, 0x44, 20, 0, 4, 1, 0])
        let item = try XCTUnwrap(BluetoothRadio.remembered(id: UUID(), manufacturerData: bytes))
        found(item)
        found(item)
        XCTAssertEqual(app.nearby.map(\.id), [item.id])
        XCTAssertEqual(app.nearby.first?.advertisement.bound, false)
        #if os(iOS)
        XCTAssertTrue(picker.view.window === window)
        picker.view.layoutIfNeeded()
        let image = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
            XCTAssertTrue(window.drawHierarchy(in: window.bounds, afterScreenUpdates: true))
        }
        let shot = XCTAttachment(image: image)
        shot.name = "Choose device"
        shot.lifetime = .keepAlways
        add(shot)
        #endif
        let last = try XCTUnwrap(radio.report)
        app.stopChoosing()
        last(.authorizationDenied)
        XCTAssertNil(app.problem)
        XCTAssertEqual(app.connection, .off)
        XCTAssertNil(radio.discover)
    }

    func testSignOutRemovesSavedOwnerAndPreservesDownloadedAudio() async throws {
        let fixture = try isolatedApp()
        let accountID = "synthetic-owner"
        let secrets = try savedOwner(accountID: accountID)
        try fixture.credentials.save(secrets)
        fixture.preferences.set(UUID().uuidString, forKey: "plaudBluetoothID")
        fixture.preferences.set(Data([1, 2, 3]), forKey: "plaudBluetoothAdvertisement")
        let directory = fixture.directory
        try await Task.detached {
            let client = PlaudClient(directory: directory.path)
            let link = try TestLink.local(options: #"{"recordingSeconds":[3]}"#)
            _ = try client.connectTest(link: TestGatt(link))
            try client.autoSync()
            client.disconnect()
            let ownerDirectory = SHA256.hash(data: Data(accountID.utf8)).map { String(format: "%02x", $0) }.joined()
            try FileManager.default.moveItem(at: directory.appendingPathComponent("simulation"),
                                             to: directory.appendingPathComponent(ownerDirectory))
        }.value

        let app = fixture.app
        await app.start()
        XCTAssertEqual(app.session, .account)
        XCTAssertEqual(try fixture.credentials.read(), secrets)
        let path = try XCTUnwrap(app.recordings.first?.playbackPath)
        let url = URL(fileURLWithPath: path)
        let audio = try Data(contentsOf: url)
        XCTAssertTrue(audio.starts(with: Data("OggS".utf8)))
        try await app.signOut()
        XCTAssertEqual(app.session, .signedOut)
        XCTAssertEqual(app.connection, .off)
        XCTAssertNil(app.status)
        XCTAssertNil(app.serial)
        XCTAssertTrue(app.recordings.isEmpty)
        XCTAssertNil(try fixture.credentials.read())
        XCTAssertNil(fixture.preferences.object(forKey: "plaudBluetoothID"))
        XCTAssertNil(fixture.preferences.object(forKey: "plaudBluetoothAdvertisement"))
        XCTAssertEqual(try Data(contentsOf: url), audio)
        let reopened = AppModel(credentials: fixture.credentials, preferences: fixture.preferences,
                                libraryDirectory: directory)
        await reopened.start()
        XCTAssertTrue(reopened.ready)
        XCTAssertEqual(reopened.session, .signedOut)
    }

    func testCancelledStartupDoesNotConnectUsingRestoredDevice() async throws {
        let fixture = try isolatedApp()
        try fixture.credentials.save(savedOwner(accountID: "synthetic-owner", withDevice: true))
        let worker = DispatchQueue(label: "PlaudExampleTests.startup")
        let app = AppModel(credentials: fixture.credentials, preferences: fixture.preferences,
                           libraryDirectory: fixture.directory, worker: worker)
        worker.suspend()
        let startup = Task { await app.start() }
        do {
            try await waitFor("Saved-account restoration started") { app.starting }
        } catch {
            startup.cancel()
            worker.resume()
            await startup.value
            throw error
        }
        startup.cancel()
        worker.resume()
        await startup.value
        XCTAssertEqual(app.connection, .off)
        XCTAssertEqual(app.session, .signedOut)
        XCTAssertFalse(app.ready)
        XCTAssertNil(app.serial)
        XCTAssertNil(app.startupProblem)

        try fixture.credentials.remove()
        await app.start()
        XCTAssertTrue(app.ready)
        XCTAssertEqual(app.connection, .off)
    }

    func testTextKeepsLiteralPercentSigns() {
        XCTAssertTrue(t("batteryModeNote").contains("20%"))
        XCTAssertTrue(t("downloading", 45).contains("45%"))
    }

    func testRecordingDatesAndTimesUseEnglishAndKorean() throws {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = try XCTUnwrap(TimeZone(secondsFromGMT: 0))
        let date = try XCTUnwrap(calendar.date(from: DateComponents(year: 2026, month: 3, day: 5, hour: 14, minute: 7)))
        let past = try XCTUnwrap(calendar.date(from: DateComponents(year: 2020, month: 1, day: 2)))
        let id = UInt32(date.timeIntervalSince1970)
        let oldID = UInt32(past.timeIntervalSince1970)
        let english = Locale(identifier: "en_US")
        let korean = Locale(identifier: "ko_KR")
        XCTAssertEqual(recordingDate(id, locale: english, calendar: calendar, now: date), "Thu, March 5")
        XCTAssertEqual(recordingDate(id, locale: korean, calendar: calendar, now: date), "3월 5일 (목)")
        XCTAssertEqual(recordingTime(id, locale: english, calendar: calendar).split(whereSeparator: \.isWhitespace)
            .joined(separator: " "), "2:07 PM")
        XCTAssertEqual(recordingTime(id, locale: korean, calendar: calendar), "오후 2:07")
        XCTAssertEqual(recordingDate(oldID, locale: english, calendar: calendar, now: date), "January 2, 2020")
        XCTAssertEqual(recordingDate(oldID, locale: korean, calendar: calendar, now: date), "2020년 1월 2일")
    }

    private func isolatedApp(worker: DispatchQueue = DispatchQueue(label: "PlaudExampleTests.sdk"),
                             makeLocalLink: ((PlaudClient) throws -> (TestLink, any Gatt))? = nil) throws
        -> (app: AppModel, directory: URL, credentials: Credentials, preferences: UserDefaults) {
        let name = "PlaudExampleTests-\(UUID().uuidString)"
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(name, isDirectory: true)
        let preferences = try XCTUnwrap(UserDefaults(suiteName: name))
        let credentials = Credentials(account: name)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        addTeardownBlock {
            defer { UserDefaults(suiteName: name)?.removePersistentDomain(forName: name) }
            defer { try? FileManager.default.removeItem(at: directory) }
            try credentials.remove()
        }
        let app = if let makeLocalLink {
            AppModel(credentials: credentials, preferences: preferences, libraryDirectory: directory,
                     worker: worker, makeLocalLink: makeLocalLink)
        } else {
            AppModel(credentials: credentials, preferences: preferences, libraryDirectory: directory, worker: worker)
        }
        return (app, directory, credentials, preferences)
    }

    private func savedOwner(accountID: String, withDevice: Bool = false) throws -> Data {
        let key = try XCTUnwrap(SecKeyCreateRandomKey([
            kSecAttrKeyType: kSecAttrKeyTypeRSA,
            kSecAttrKeySizeInBits: 2048,
        ] as CFDictionary, nil))
        let publicKey = try XCTUnwrap(SecKeyCopyPublicKey(key))
        let privatePKCS1 = try XCTUnwrap(SecKeyCopyExternalRepresentation(key, nil)) as Data
        let publicPKCS1 = try XCTUnwrap(SecKeyCopyExternalRepresentation(publicKey, nil)) as Data
        let rsaAlgorithm = Data([0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00])
        let privateDER = der(0x30, Data([0x02, 0x01, 0x00]) + rsaAlgorithm + der(0x04, privatePKCS1))
        let publicDER = der(0x30, rsaAlgorithm + der(0x03, Data([0x00]) + publicPKCS1))
        var owner: [String: Any] = [
            "account": [
                "account_id": accountID,
                "private_key_der": Array(privateDER),
                "public_key_der": Array(publicDER),
                "session": [
                    "api_origin": "https://api.plaud.ai",
                    "access_token": "synthetic-token",
                    "response_key": String(repeating: "A", count: 43) + "=",
                ],
            ],
        ]
        if withDevice { owner["device"] = ["serial": "8810000000000001", "signature": [5, 6]] as [String: Any] }
        return try JSONSerialization.data(withJSONObject: owner)
    }

    private func der(_ tag: UInt8, _ content: Data) -> Data {
        // Both the test key containers and their payloads exceed 255 bytes.
        return Data([tag, 0x82, UInt8(content.count >> 8), UInt8(truncatingIfNeeded: content.count)]) + content
    }

    func testAutomaticDownloadFollowsButtonAndRecoversConnection() async throws {
        guard let config = BridgeConfiguration.launch else {
            throw XCTSkip("Start an isolated host with tools/test-mobile.py.")
        }
        let bridge = try await Task.detached { try Bridge(url: config.url, token: config.token) }.value
        let app = try isolatedApp().app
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

private final class TransferGate: Gatt, @unchecked Sendable {
    private let link: TestLink
    weak var client: PlaudClient?
    private let gate = DispatchSemaphore(value: 0)
    private let offsetsLock = NSLock()
    private var offsets: [UInt32: [UInt32]] = [:]
    // The SDK calls receive on its serial worker after installing the client.
    private var held = false
    private var activeID: UInt32?

    init(link: TestLink) {
        self.link = link
    }

    func release() { gate.signal() }
    func write(data: Data) -> Bool { link.write(data: data) }
    func disconnect() { link.disconnect() }

    func startOffsets(for recording: UInt32) -> [UInt32] {
        offsetsLock.withLock { offsets[recording] ?? [] }
    }

    func receive(timeoutMs: UInt32) -> Data? {
        if let progress = client?.progress() {
            if activeID != progress.sessionId {
                activeID = progress.sessionId
                offsetsLock.withLock { offsets[progress.sessionId, default: []].append(progress.received) }
            }
            if !held, progress.received > 0 {
                held = true
                _ = gate.wait(timeout: .now() + 5)
            }
        } else {
            activeID = nil
        }
        return link.receive(timeoutMs: timeoutMs)
    }
}
