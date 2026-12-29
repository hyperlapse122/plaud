import Foundation
import Observation
import Plaud
import PlaudTesting
import UIKit

@MainActor
@Observable
final class AppModel {
    enum Session: Equatable {
        case signedOut
        case account
        case local
        case bridge(BridgeConfiguration)

        var simulated: Bool {
            switch self {
            case .local, .bridge: return true
            default: return false
            }
        }
    }

    enum Connection: String {
        case off = "linkOff"
        case searching = "linkSearching"
        case connecting = "linkConnecting"
        case connected = "linkConnected"
        case waiting = "linkWaiting"
    }

    private(set) var session = Session.signedOut
    private(set) var connection = Connection.off
    private(set) var startupProblem: String?
    private(set) var ready = false
    private(set) var needsDevice = false
    private(set) var serial: String?
    private(set) var nearby: [NearbyNotePro] = []
    private(set) var problem: String?
    private(set) var listProblem: String?
    private(set) var status: DeviceStatus?
    private(set) var sampledAt = Date()
    private(set) var recordings: [Recording] = []
    private(set) var transfer: Plaud.Progress?
    private(set) var transferRunning = false
    private(set) var transferStopping = false
    private(set) var transferProblem: String?
    private(set) var monitoring = false
    private(set) var monitorPlaying = false
    private(set) var monitorStopping = false
    private(set) var monitorProblem: String?
    private(set) var busy = false
    private(set) var automatic = UserDefaults.standard.object(forKey: "automaticDownloads") as? Bool ?? true

    @ObservationIgnored private var client: PlaudClient?
    @ObservationIgnored private let worker = DispatchQueue(label: "dev.h82.plaud.example.sdk", qos: .userInitiated)
    @ObservationIgnored private let radio = BluetoothRadio(restorationIdentifier: "dev.h82.plaud.example.bluetooth")
    @ObservationIgnored private let credentials = Credentials()
    @ObservationIgnored private var connectionTask: Task<Void, Never>?
    @ObservationIgnored private var polling: Task<Void, Never>?
    @ObservationIgnored private var scanTimeout: Task<Void, Never>?
    @ObservationIgnored private var socket: BluetoothGatt?
    @ObservationIgnored private var localLink: TestLink?
    @ObservationIgnored private var epoch = UUID()
    @ObservationIgnored private var wantsConnection = false
    @ObservationIgnored private var stoppedByUser = false
    @ObservationIgnored private var transferTask: Task<Void, Never>?
    @ObservationIgnored private var monitorTask: Task<Void, Never>?
    @ObservationIgnored private var monitorListener: LivePlaybackListener?
    @ObservationIgnored private var syntheticDirectory: URL?
    @ObservationIgnored private var started = false

    var isIdle: Bool { status?.phase == "idle" }
    var canDownload: Bool {
        connection == .connected && isIdle && recordings.contains { $0.onDevice && (!$0.downloaded || $0.playbackPath == nil) && !$0.trashed }
    }
    var isLocal: Bool { session == .local }

    func start() async {
        guard !started || startupProblem != nil else { return }
        started = true
        startupProblem = nil
        do {
            let directory = try storageDirectory()
            let credentials = self.credentials
            let restored = try await work {
                let client = PlaudClient(directory: directory.path)
                let data = try credentials.read()
                if let data { try client.restoreSecrets(data: data) }
                return (client, data != nil, client.savedSerial(), data == nil ? [] : try client.recordings())
            }
            client = restored.0
            session = restored.1 ? .account : .signedOut
            serial = restored.2
            recordings = restored.3
            needsDevice = restored.1 && serial == nil
            ready = true
            if ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil,
               let launch = BridgeConfiguration.launch, session == .signedOut {
                enterSimulation(.bridge(launch))
            } else if serial != nil {
                connect()
            }
        } catch {
            startupProblem = "startFailed"
        }
    }

    func signIn(email: String, password: String, responseKey: String) async throws {
        guard session == .signedOut, let client else { throw AppProblem("unexpected") }
        guard !responseKey.isEmpty else { throw AppProblem("responseKeyMissing") }
        let credentials = self.credentials
        do {
            try await work {
                try client.signIn(email: email, password: password, responseKey: responseKey)
                guard let secrets = client.exportSecrets() else { throw AppProblem("startFailed") }
                do { try credentials.save(secrets) } catch {
                    try? client.signOut()
                    throw error
                }
            }
        } catch let PlaudError.Account(reason) {
            let message = reason.lowercased()
            if message.contains("refused the request with status")
                || (400...499).contains(where: { message.contains("http status \($0)") }) {
                throw AppProblem("wrongPassword")
            }
            throw PlaudError.Account(reason: reason)
        }
        session = .account
        needsDevice = true
    }

    func enterSimulation(_ mode: Session = .local) {
        guard session == .signedOut, mode.simulated else { return }
        do {
            let directory = FileManager.default.temporaryDirectory.appendingPathComponent("Plaud-\(UUID().uuidString)", isDirectory: true)
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            syntheticDirectory = directory
            client = PlaudClient(directory: directory.path)
            session = mode
            serial = nil
            recordings = []
            connect()
        } catch {
            problem = "fileFailed"
        }
    }

    func leaveSimulation() async {
        guard session.simulated else { return }
        await disconnect()
        session = .signedOut
        needsDevice = false
        serial = nil
        recordings = []
        client = nil
        if let syntheticDirectory {
            try? FileManager.default.removeItem(at: syntheticDirectory)
            self.syntheticDirectory = nil
        }
        do {
            let directory = try storageDirectory()
            client = PlaudClient(directory: directory.path)
        } catch {
            startupProblem = "startFailed"
        }
    }

    func setBackground(_ background: Bool) {
        radio.setBackground(background)
        guard !background else { return }
        if wantsConnection, connection == .waiting, !busy, !stoppedByUser {
            connect()
        }
    }

    func search() {
        guard session == .account, !busy, connection != .connecting else { return }
        nearby = []
        beginSearch()
    }

    func stopChoosing() {
        if needsDevice, connection != .connecting {
            radio.stopSearch()
            scanTimeout?.cancel()
            connection = .off
        }
    }

    func connect() {
        guard session != .signedOut, !stoppedByUser, !busy,
              connection != .connected, connection != .connecting else { return }
        wantsConnection = true
        problem = nil
        if session.simulated {
            connectSynthetic()
        } else {
            beginSearch()
        }
    }

    func choose(_ device: NearbyNotePro, allowRegistration: Bool) {
        guard session == .account, connection != .connecting, connection != .connected, let client else { return }
        stopConnectionWork()
        wantsConnection = true
        problem = nil
        connection = .connecting
        let generation = epoch
        connectionTask = Task {
            do {
                let link = try await radio.connect(to: device)
                guard current(generation) else { link.disconnect(); return }
                self.socket = link
                let credentials = self.credentials
                let freshStatus = try await work {
                    let freshStatus = try client.connect(
                        link: link, manufacturerData: device.manufacturerData, allowRegistration: allowRegistration
                    )
                    if let secrets = client.exportSecrets() { try credentials.save(secrets) }
                    return freshStatus
                }
                guard current(generation) else { return }
                remember(device)
                serial = device.advertisement.serial
                needsDevice = false
                connected(freshStatus)
            } catch {
                if current(generation) { connectionFailed(error) }
            }
        }
    }

    func disconnect() async {
        stoppedByUser = true
        defer { stoppedByUser = false }
        wantsConnection = false
        stopConnectionWork()
        connection = .off
        status = nil
        problem = nil
        listProblem = nil
        cancelTransfer()
        stopListening()
        socket?.disconnect()
        socket = nil
        localLink?.disconnect()
        localLink = nil
        if let task = transferTask { await task.value }
        if let task = monitorTask { await task.value }
        if let client { try? await work { client.disconnect() } }
        await reloadRecordings()
    }

    func forgetDevice() async throws {
        guard let client else { return }
        await disconnect()
        let credentials = self.credentials
        try await work {
            try client.forgetDevice()
            if let data = client.exportSecrets() { try credentials.save(data) }
        }
        UserDefaults.standard.removeObject(forKey: "plaudBluetoothID")
        UserDefaults.standard.removeObject(forKey: "plaudBluetoothAdvertisement")
        serial = nil
        needsDevice = true
        recordings = []
    }

    func signOut() async throws {
        guard let client else { return }
        await disconnect()
        let credentials = self.credentials
        try await work {
            try credentials.remove()
            try client.signOut()
        }
        session = .signedOut
        needsDevice = false
        serial = nil
        UserDefaults.standard.removeObject(forKey: "plaudBluetoothID")
        UserDefaults.standard.removeObject(forKey: "plaudBluetoothAdvertisement")
    }

    func refresh() async throws {
        guard let client else { return }
        guard !monitoring else { throw AppProblem("stopListeningFirst") }
        let generation = epoch
        if connection == .connected, !transferRunning {
            do {
                let freshStatus = try await work { try client.refresh() }
                if current(generation) { apply(freshStatus) }
            } catch {
                guard current(generation) else { return }
                listProblem = AppProblem.key(for: error)
                if listProblem == "disconnected" { connectionFailed(error) }
                throw error
            }
        }
        await reloadRecordings()
    }

    func recordingCommand(_ operation: @escaping (PlaudClient) throws -> DeviceStatus) async throws {
        if let monitorTask {
            stopListening()
            await monitorTask.value
        }
        if let transferTask {
            cancelTransfer()
            await transferTask.value
        }
        try await changeStatus(operation)
    }

    func changeStatus(_ operation: @escaping (PlaudClient) throws -> DeviceStatus) async throws {
        guard let client, connection == .connected else { throw AppProblem("disconnected") }
        guard !busy else { return }
        if transferRunning { throw AppProblem("transferStopped") }
        if monitoring { throw AppProblem("stopListeningFirst") }
        busy = true
        defer { busy = false }
        let generation = epoch
        do {
            let freshStatus = try await work { try operation(client) }
            if current(generation) {
                apply(freshStatus)
                await reloadRecordings()
            }
        } catch {
            if current(generation), socket?.isClosed == true || AppProblem.key(for: error) == "disconnected" {
                connectionFailed(error)
            }
            throw error
        }
    }

    func resetFindMy() async throws {
        try await useClient { try $0.resetFindMy() }
        connectionFailed(AppProblem("disconnected"))
    }

    func pressRecordButton() async throws {
        guard let localLink else { throw AppProblem("disconnected") }
        let result = await Task.detached { localLink.command(method: "press_record", params: "{}") }.value
        guard result == "null" else { throw AppProblem("unexpected") }
    }

    func listen() {
        guard let client, connection == .connected, status?.phase == "recording",
              !monitoring, !transferRunning, !busy else { return }
        monitoring = true
        monitorPlaying = false
        monitorStopping = false
        monitorProblem = nil
        let playback = LivePlayback()
        let listener = LivePlaybackListener { [weak self] ogg in
            guard let self, self.monitoring, !self.monitorStopping else { return false }
            do {
                try await playback.play(ogg) { self.monitorPlaying = true }
                return !self.monitorStopping
            } catch is CancellationError {
                return false
            } catch {
                self.monitorProblem = "notPlayable"
                return false
            }
        }
        monitorListener = listener
        let generation = epoch
        monitorTask = Task {
            defer {
                listener.stop()
                playback.stop()
                monitorListener = nil
                monitorTask = nil
                monitoring = false
                monitorPlaying = false
                monitorStopping = false
            }
            do {
                if !monitorStopping { try await work { try client.monitorLive(listener: listener) } }
            } catch {
                if current(generation), !monitorStopping {
                    monitorProblem = AppProblem.key(for: error)
                    if socket?.isClosed == true || monitorProblem == "disconnected" {
                        connectionFailed(error)
                    }
                }
            }
        }
    }

    func stopListening() {
        guard monitoring, !monitorStopping, let client else { return }
        monitorStopping = true
        monitorListener?.stop()
        Task.detached { client.cancel() }
    }

    func firmwareUpdate() async throws -> String? {
        guard !session.simulated else { throw AppProblem("noFirmwareInSimulation") }
        return try await useClient { try $0.firmwareUpdate() }
    }

    func updateLibrary(_ operation: @escaping (PlaudClient) throws -> Void) async throws {
        do {
            try await useClient(operation)
        } catch {
            await reloadRecordings()
            throw error
        }
        await reloadRecordings()
    }

    func verifiedCopies() async throws -> [UInt32] {
        let result = try await useClient { try $0.deletable() }
        await reloadRecordings()
        return result
    }

    func setAutomatic(_ enabled: Bool) {
        automatic = enabled
        UserDefaults.standard.set(enabled, forKey: "automaticDownloads")
        if enabled { autoDownloadIfNeeded() }
    }

    func download(_ sessionID: UInt32? = nil) {
        guard let client, connection == .connected, isIdle, !transferRunning else { return }
        if let sessionID {
            guard recordings.contains(where: { $0.sessionId == sessionID && $0.onDevice && !$0.trashed }) else { return }
        } else if !canDownload {
            return
        }
        transferRunning = true
        transferStopping = false
        transfer = nil
        transferProblem = nil
        let generation = epoch
        transferTask = Task { [self] in
            let background = UIApplication.shared.beginBackgroundTask(withName: "Plaud download") { [weak self] in
                Task { @MainActor in self?.cancelTransfer() }
            }
            let progressTask = Task {
                while !Task.isCancelled {
                    let stopping = transferStopping
                    let latest = await Task.detached {
                        if stopping { client.cancel() }
                        return client.progress()
                    }.value
                    guard !Task.isCancelled else { return }
                    transfer = latest
                    do { try await Task.sleep(for: .milliseconds(150)) } catch { return }
                }
            }
            defer {
                progressTask.cancel()
                if background != .invalid { UIApplication.shared.endBackgroundTask(background) }
                transfer = nil
                transferRunning = false
                transferStopping = false
                transferTask = nil
            }
            do {
                try await work {
                    if let sessionID { try client.download(sessionId: sessionID) }
                    else { try client.autoSync() }
                }
            } catch {
                if current(generation) {
                    transferProblem = transferStopping ? "transferStopped" : AppProblem.key(for: error)
                    if socket?.isClosed == true || transferProblem == "disconnected" {
                        connectionFailed(error)
                    }
                }
            }
            await reloadRecordings()
        }
    }

    func cancelTransfer() {
        guard transferRunning, !transferStopping, let client else { return }
        transferStopping = true
        Task.detached { client.cancel() }
    }

    private func connected(_ freshStatus: DeviceStatus) {
        connection = .connected
        problem = nil
        apply(freshStatus)
        let generation = epoch
        polling = Task {
            await reloadRecordings()
            autoDownloadIfNeeded()
            while current(generation), connection == .connected {
                do {
                    if !busy, !transferRunning, !monitoring, let client {
                        if socket?.isClosed == true { throw AppProblem("disconnected") }
                        let update = try await work { try client.poll(timeoutMs: 200) }
                        guard current(generation) else { return }
                        if let update { apply(update) }
                    }
                    try await Task.sleep(for: .milliseconds(250))
                } catch {
                    if current(generation), !Task.isCancelled { connectionFailed(error) }
                    return
                }
            }
        }
    }

    private func apply(_ freshStatus: DeviceStatus) {
        // A recorder stopped by an in-app command may have consumed its button event.
        let ended = status.map { $0.phase != "idle" } == true && freshStatus.phase == "idle"
        status = freshStatus
        sampledAt = .now
        if ended, !transferRunning {
            let generation = epoch
            Task {
                await reloadRecordings()
                if current(generation) { autoDownloadIfNeeded() }
            }
        }
    }

    private func autoDownloadIfNeeded() {
        if automatic, canDownload { download() }
    }

    private func connectSynthetic() {
        guard let client else { return }
        stopConnectionWork()
        connection = .connecting
        let generation = epoch
        let selection = session
        connectionTask = Task {
            do {
                let (link, freshStatus) = try await work {
                    let link: TestLink
                    switch selection {
                    case .local: link = try TestLink.local(options: #"{"recordingSeconds":[3,8]}"#)
                    case let .bridge(config): link = try TestLink.remote(url: config.url, token: config.token)
                    default: throw AppProblem("unexpected")
                    }
                    return (link, try client.connectTest(link: TestGatt(link)))
                }
                guard current(generation) else { link.disconnect(); return }
                localLink = selection == .local ? link : nil
                connected(freshStatus)
            } catch {
                if current(generation) { connectionFailed(error) }
            }
        }
    }

    private func beginSearch() {
        stopConnectionWork()
        connection = .searching
        problem = nil
        radio.search(restoring: rememberedDevice, found: { [weak self] device in
            guard let self, self.connection == .searching || self.connection == .waiting else { return }
            if let serial = self.serial {
                if device.advertisement.serial == serial { self.choose(device, allowRegistration: false) }
            } else if !self.nearby.contains(where: { $0.id == device.id }) {
                self.nearby.append(device)
            }
        }, stateChanged: { [weak self] problem in
            guard let self else { return }
            self.problem = problem.map { AppProblem.key(for: $0) }
            self.connection = problem == nil ? .searching : .waiting
        })
        let generation = epoch
        scanTimeout = Task {
            do { try await Task.sleep(for: .seconds(15)) } catch { return }
            guard current(generation), connection == .searching, nearby.isEmpty else { return }
            problem = "deviceNotFound"
            connection = .waiting
        }
    }

    private func connectionFailed(_ error: Error) {
        stopListening()
        stopConnectionWork()
        socket?.disconnect()
        socket = nil
        localLink = nil
        status = nil
        connection = .waiting
        let key = AppProblem.key(for: error)
        problem = key
        if key == "accountRejected" || key == "boundElsewhere" || key == "signInExpired" {
            wantsConnection = false
            return
        }
        guard wantsConnection, !needsDevice else { return }
        let generation = epoch
        connectionTask = Task {
            do { try await Task.sleep(for: .seconds(3)) } catch { return }
            guard current(generation), wantsConnection else { return }
            connect()
        }
    }

    private func stopConnectionWork() {
        epoch = UUID()
        connectionTask?.cancel()
        connectionTask = nil
        polling?.cancel()
        polling = nil
        scanTimeout?.cancel()
        scanTimeout = nil
        radio.stopSearch()
    }

    private func useClient<Value>(_ operation: @escaping (PlaudClient) throws -> Value) async throws -> Value {
        guard let client else { throw AppProblem("unexpected") }
        guard !monitoring else { throw AppProblem("stopListeningFirst") }
        guard !busy, !transferRunning else { throw AppProblem("transferring") }
        busy = true
        defer { busy = false }
        return try await work { try operation(client) }
    }

    private func reloadRecordings() async {
        guard let client, !monitoring else { return }
        do {
            let records = try await work { try client.recordings() }
            if self.client === client {
                let merged: [Recording]
                if connection == .connected, !isIdle {
                    // The recorder cannot send its list mid-recording. Keep its last known entries.
                    let remote = recordings.filter(\.onDevice)
                    let remoteIDs = Set(remote.map(\.sessionId))
                    let localIDs = Set(records.map(\.sessionId))
                    merged = records.map { saved in
                        var entry = saved
                        entry.onDevice = saved.onDevice || remoteIDs.contains(saved.sessionId)
                        return entry
                    } + remote.filter { !localIDs.contains($0.sessionId) && !$0.downloaded }
                } else {
                    merged = records
                }
                recordings = merged.sorted { $0.sessionId > $1.sessionId }
                listProblem = nil
            }
        } catch {
            if self.client === client { listProblem = AppProblem.key(for: error) }
        }
    }

    private func current(_ generation: UUID) -> Bool { generation == epoch && !Task.isCancelled }

    private func remember(_ device: NearbyNotePro) {
        UserDefaults.standard.set(device.id.uuidString, forKey: "plaudBluetoothID")
        UserDefaults.standard.set(device.manufacturerData, forKey: "plaudBluetoothAdvertisement")
    }

    private var rememberedDevice: NearbyNotePro? {
        guard let value = UserDefaults.standard.string(forKey: "plaudBluetoothID"), let id = UUID(uuidString: value),
              let data = UserDefaults.standard.data(forKey: "plaudBluetoothAdvertisement") else { return nil }
        return BluetoothRadio.remembered(id: id, manufacturerData: data)
    }

    private func storageDirectory() throws -> URL {
        let directory = try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            .appendingPathComponent("Plaud", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [
            .protectionKey: FileProtectionType.completeUntilFirstUserAuthentication,
        ])
        return directory
    }

    private func work<Value>(_ operation: @escaping () throws -> Value) async throws -> Value {
        try await withCheckedThrowingContinuation { continuation in
            worker.async { continuation.resume(with: Result(catching: operation)) }
        }
    }
}
