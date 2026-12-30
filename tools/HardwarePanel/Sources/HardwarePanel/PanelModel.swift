import Foundation
import Observation

@MainActor
@Observable final class PanelModel {
    var address = "http://127.0.0.1:47821"
    var token = ""
    private(set) var status: ModelStatus?
    private(set) var events: [ModelEvent] = []
    private(set) var connectionError: String?
    private(set) var commandError: String?
    private(set) var eventsUnavailable = false
    private(set) var isSending = false
    private(set) var generation = 0
    private var api: ModelAPI?
    private var revision = 0
    private var eventCursor: UInt64 = 0

    var isConnected: Bool { api != nil && status != nil && connectionError == nil }
    var isConnecting: Bool { api != nil && status == nil }
    var canControl: Bool { isConnected && !isSending }

    init(environment: [String: String] = ProcessInfo.processInfo.environment) {
        if let address = environment["PLAUD_PANEL_URL"], let token = environment["PLAUD_PANEL_TOKEN"] {
            self.address = (try? ModelAPI.loopbackOrigin(address).absoluteString) ?? self.address
            connect(address: address, token: token)
        } else if let address = environment["PLAUD_PANEL_URL"],
                  let origin = try? ModelAPI.loopbackOrigin(address) {
            self.address = origin.absoluteString
        }
    }

    func connect() {
        connect(address: address, token: token)
    }

    private func connect(address: String, token: String) {
        disconnect()
        do {
            let api = try ModelAPI(address: address, token: token)
            self.address = api.origin.absoluteString
            self.token = ""
            self.api = api
        } catch {
            connectionError = error.localizedDescription
        }
    }

    func disconnect() {
        generation += 1
        api = nil
        status = nil
        events = []
        eventCursor = 0
        connectionError = nil
        commandError = nil
        eventsUnavailable = false
        isSending = false
    }

    func poll() async {
        guard let api else { return }
        while self.api === api, !Task.isCancelled {
            await refresh(api)
            do { try await Task.sleep(for: .milliseconds(400)) } catch { return }
        }
    }

    private func refresh(_ api: ModelAPI) async {
        guard !isSending else { return }
        let requestRevision = revision
        do {
            let fresh = try await api.status()
            guard self.api === api, revision == requestRevision, !Task.isCancelled else { return }
            status = fresh
            connectionError = nil
            if eventCursor > fresh.lastEvent {
                events = []
                eventCursor = 0
            }
            if fresh.lastEvent > eventCursor || eventsUnavailable {
                await refreshEvents(api, through: fresh.lastEvent)
            }
        } catch {
            guard self.api === api, revision == requestRevision, !Task.isCancelled else { return }
            if status == nil || (error as? ModelAPIError).map({
                switch $0 {
                case .unauthorized, .redirect, .incompatible: true
                default: false
                }
            }) == true {
                disconnect()
            }
            connectionError = error.localizedDescription
        }
    }

    private func refreshEvents(_ api: ModelAPI, through latest: UInt64) async {
        do {
            let recent = try await api.events(since: eventCursor)
            guard self.api === api, !Task.isCancelled else { return }
            eventCursor = recent.last?.seq ?? latest
            events = Array((events + recent).suffix(30))
            eventsUnavailable = false
        } catch {
            guard self.api === api, !Task.isCancelled else { return }
            eventsUnavailable = true
        }
    }

    func send(_ command: ModelCommand) async {
        guard let api, canControl else { return }
        revision += 1
        isSending = true
        commandError = nil
        defer {
            if self.api === api { isSending = false }
        }
        do {
            let fresh = try await api.command(command)
            guard self.api === api else { return }
            status = fresh
        } catch {
            guard self.api === api else { return }
            commandError = error.localizedDescription
        }
    }
}
