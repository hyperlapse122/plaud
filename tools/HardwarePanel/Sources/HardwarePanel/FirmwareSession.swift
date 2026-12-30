import CoreGraphics
import Foundation
import ImageIO
import Observation

/// The state and controls of one running board.
@MainActor
@Observable final class FirmwareSession {
    private(set) var status: FirmwareStatus?
    private(set) var screen: CGImage?
    private(set) var pollError: String?
    private(set) var commandError: String?
    private(set) var isSending = false

    @ObservationIgnored private let api: FirmwareAPI
    @ObservationIgnored private var picture: Data?
    @ObservationIgnored private var commands = 0

    var canControl: Bool { status != nil && pollError == nil && !isSending }

    init(api: FirmwareAPI) {
        self.api = api
    }

    func poll() async {
        while !Task.isCancelled {
            if !isSending { await refresh() }
            try? await Task.sleep(for: .milliseconds(400))
        }
    }

    func refresh() async {
        // A reply that a command overtook shows the state before that command.
        let commandsBefore = commands
        do {
            let status = try await api.status()
            let picture = status.display.awake ? try await api.screen() : nil
            guard commands == commandsBefore, !Task.isCancelled else { return }
            self.status = status
            try show(picture)
            pollError = nil
        } catch {
            guard commands == commandsBefore, !Task.isCancelled else { return }
            pollError = Self.message(for: error)
        }
    }

    func send(_ command: ModelCommand) async {
        guard canControl else { return }
        commands += 1
        isSending = true
        commandError = nil
        defer { isSending = false }
        do {
            status = try await api.send(command)
        } catch {
            commandError = Self.message(for: error)
        }
    }

    private func show(_ picture: Data?) throws {
        guard picture != self.picture else { return }
        guard let picture else {
            self.picture = nil
            screen = nil
            return
        }
        guard let source = CGImageSourceCreateWithData(picture as CFData, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else {
            throw ModelAPIError.incompatible
        }
        self.picture = picture
        screen = image
    }

    private static func message(for error: Error) -> String {
        switch error as? ModelAPIError {
        case .rejected(let reason?): "The board refused the control: \(reason)."
        case .rejected(nil): "The board refused the control."
        case .unavailable: "Couldn’t reach the board."
        case .response(let status): "The board returned HTTP \(status)."
        default: "The board returned an unexpected response. Rebuild the CLI and start the board again."
        }
    }
}
