import Foundation

struct FirmwareExit: Sendable {
    let code: Int32
    let signaled: Bool
    let errors: String
}

/// A running `plaud firmware` command. The caller keeps it until `exit()` returns.
@MainActor
final class FirmwareProcess {
    private static let outputLimit = 64 * 1024

    private let process = Process()
    private let output: AsyncStream<Data>
    private let errors: Task<Data, Never>
    private let exited: AsyncStream<Void>

    init(executable: URL, image: URL) throws {
        let stdout = Pipe()
        let stderr = Pipe()
        process.executableURL = executable
        process.arguments = ["firmware", "--file", image.path, "--port", "0"]
        process.environment = ProcessInfo.processInfo.environment.filter {
            $0.key != "PLAUD_PANEL_TOKEN" && $0.key != "PLAUD_PANEL_URL"
        }
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = stdout
        process.standardError = stderr

        let (exited, exit) = AsyncStream<Void>.makeStream()
        self.exited = exited
        process.terminationHandler = { _ in exit.finish() }
        try process.run()

        output = stdout.fileHandleForReading.chunks
        let messages = stderr.fileHandleForReading.chunks
        errors = Task {
            var tail = Data()
            for await chunk in messages {
                tail = Data((tail + chunk).suffix(Self.outputLimit))
            }
            return tail
        }
    }

    /// Returns the first line of output, or nil when the command ends without one.
    func startupLine() async -> Data? {
        var received = Data()
        for await chunk in output {
            received.append(chunk)
            if let end = received.firstIndex(of: UInt8(ascii: "\n")) {
                return received[..<end]
            }
            if received.count > Self.outputLimit { return received }
        }
        return nil
    }

    /// Asks the command to stop Renode, remove its temporary files and exit.
    func terminate() {
        process.terminate()
    }

    func exit() async -> FirmwareExit {
        for await _ in exited {}
        return FirmwareExit(
            code: process.terminationStatus,
            signaled: process.terminationReason == .uncaughtSignal,
            errors: String(decoding: await errors.value, as: UTF8.self)
                .trimmingCharacters(in: .whitespacesAndNewlines)
        )
    }
}

private extension FileHandle {
    var chunks: AsyncStream<Data> {
        AsyncStream { continuation in
            readabilityHandler = { handle in
                let data = handle.availableData
                if data.isEmpty {
                    handle.readabilityHandler = nil
                    continuation.finish()
                } else {
                    continuation.yield(data)
                }
            }
        }
    }
}
