import Foundation
import Observation

struct FirmwareResult: Equatable, Sendable {
    struct Bank: Equatable, Identifiable {
        let number: Int
        let lines: [String]
        var id: Int { number }
    }

    let code: Int32
    let signaled: Bool
    let output: String
    let truncated: Bool

    var banks: [Bank] {
        (0...1).map { number in
            Bank(number: number, lines: output.split(whereSeparator: \.isNewline)
                .filter { $0.hasPrefix("Bank \(number): ") }
                .map { String($0.dropFirst("Bank \(number): ".count)) })
        }
    }

    var termination: String {
        signaled ? "CLI terminated by signal \(code)" : "CLI exit status \(code)"
    }
}

enum FirmwareRunError: LocalizedError {
    case missingCLI, missingImage, launchFailed

    var errorDescription: String? {
        switch self {
        case .missingCLI:
            "Couldn’t find target/debug/plaud. Build the CLI and launch the panel from the repository root."
        case .missingImage:
            "Couldn’t open the firmware file. Select a readable local file."
        case .launchFailed:
            "Couldn’t launch the local firmware command. Check that the CLI is executable."
        }
    }
}

struct FirmwareRunner: Sendable {
    let repository: URL

    func run(image: URL) async throws -> FirmwareResult {
        try await Task.detached(priority: .userInitiated) {
            let executable = repository.appending(path: "target/debug/plaud")
            let fileManager = FileManager.default
            guard fileManager.isExecutableFile(atPath: executable.path) else {
                throw FirmwareRunError.missingCLI
            }
            let accessing = image.startAccessingSecurityScopedResource()
            defer { if accessing { image.stopAccessingSecurityScopedResource() } }
            guard image.isFileURL,
                  (try? image.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
                  fileManager.isReadableFile(atPath: image.path) else {
                throw FirmwareRunError.missingImage
            }

            let pipe = Pipe()
            let process = Process()
            process.executableURL = executable
            process.arguments = ["firmware", "--file", image.path]
            process.currentDirectoryURL = repository
            process.environment = ProcessInfo.processInfo.environment.filter {
                $0.key != "PLAUD_PANEL_TOKEN" && $0.key != "PLAUD_PANEL_URL"
            }
            process.standardInput = FileHandle.nullDevice
            process.standardOutput = pipe
            process.standardError = pipe
            do {
                try process.run()
            } catch {
                throw FirmwareRunError.launchFailed
            }

            // Drain both streams together before waiting, even after reaching the display limit.
            let limit = 256 * 1024
            var captured = Data()
            var truncated = false
            while true {
                let chunk = pipe.fileHandleForReading.availableData
                if chunk.isEmpty { break }
                let remaining = limit - captured.count
                truncated = truncated || chunk.count > remaining
                captured.append(contentsOf: chunk.prefix(remaining))
            }
            process.waitUntilExit()

            return FirmwareResult(
                code: process.terminationStatus,
                signaled: process.terminationReason == .uncaughtSignal,
                output: String(decoding: captured, as: UTF8.self),
                truncated: truncated
            )
        }.value
    }
}

@MainActor
@Observable final class FirmwareRun {
    enum State {
        case ready, running, finished(FirmwareResult), failed(String)
    }

    var selectedFile: URL? {
        didSet { state = .ready }
    }
    private(set) var state: State = .ready
    var isRunning: Bool {
        if case .running = state { return true }
        return false
    }

    func start() async {
        guard let image = selectedFile, !isRunning else { return }
        state = .running
        let repository = URL(filePath: FileManager.default.currentDirectoryPath, directoryHint: .isDirectory)
        do {
            state = .finished(try await FirmwareRunner(repository: repository).run(image: image))
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    func selectionFailed() {
        state = .failed("Couldn’t select the firmware file. Choose a readable local file.")
    }
}
