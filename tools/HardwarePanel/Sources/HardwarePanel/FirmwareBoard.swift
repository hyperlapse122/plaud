import Foundation
import Observation

struct FirmwareFailure: Equatable {
    let title: String
    let detail: String
}

/// Owns the `plaud firmware` process from start to exit.
@MainActor
@Observable final class FirmwareBoard {
    enum State {
        case off, starting, running(FirmwareSession), stopping, failed(FirmwareFailure)
    }

    private(set) var file: URL?
    private(set) var state: State = .off

    @ObservationIgnored private let executable: URL
    @ObservationIgnored private var process: FirmwareProcess?
    @ObservationIgnored private var run: Task<Void, Never>?

    var isActive: Bool {
        switch state {
        case .starting, .running, .stopping: true
        case .off, .failed: false
        }
    }

    init(repository: URL = URL(filePath: FileManager.default.currentDirectoryPath, directoryHint: .isDirectory)) {
        executable = repository.appending(path: "target/debug/plaud")
    }

    /// Selects a file. A board that runs another file stops.
    func select(_ file: URL) async {
        guard file != self.file else { return }
        self.file = file
        await stop()
        if !isActive { state = .off }
    }

    func selectionFailed() {
        guard !isActive else { return }
        state = .failed(FirmwareFailure(
            title: "Couldn’t select the firmware file", detail: "Choose a readable local file."
        ))
    }

    func start() {
        guard let file, !isActive else { return }
        do {
            let process = try FirmwareProcess(executable: executable, image: file)
            self.process = process
            state = .starting
            run = Task {
                let failure = await operate(process)
                self.process = nil
                state = failure.map(State.failed) ?? .off
            }
        } catch {
            state = .failed(FirmwareFailure(
                title: "Couldn’t run target/debug/plaud",
                detail: "Build it with cargo build --locked -p plaud-emulator, then open the panel from the repository root."
            ))
        }
    }

    /// Returns after the process exited. During startup that takes until the boot ends.
    func stop() async {
        guard let process, let run else { return }
        if !isStopping {
            state = .stopping
            process.terminate()
        }
        await run.value
    }

    private var isStopping: Bool {
        if case .stopping = state { true } else { false }
    }

    /// Follows the process until it exits. Returns nil if the user stopped it.
    private func operate(_ process: FirmwareProcess) async -> FirmwareFailure? {
        var title = "The board didn’t start"
        if let line = await process.startupLine(), !isStopping {
            do {
                state = .running(FirmwareSession(api: try FirmwareAPI(startupLine: line)))
                title = "The board stopped"
            } catch {
                process.terminate()
                _ = await process.exit()
                return FirmwareFailure(
                    title: title, detail: "The CLI printed an unexpected startup line. Rebuild it and try again."
                )
            }
        }
        let exit = await process.exit()
        guard !isStopping else { return nil }
        let reason = exit.signaled
            ? "Signal \(exit.code) ended the command." : "The command ended with exit status \(exit.code)."
        return FirmwareFailure(title: title, detail: exit.errors.isEmpty ? reason : exit.errors)
    }
}
