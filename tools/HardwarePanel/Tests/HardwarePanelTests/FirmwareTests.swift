import CoreGraphics
import Foundation
import os
import Testing
@testable import HardwarePanel

/// Runs the panel's board against a shell script in place of the CLI.
@MainActor
@Suite(.timeLimit(.minutes(1)))
final class FirmwareTests {
    private let directory = FileManager.default.temporaryDirectory
        .appending(path: UUID().uuidString, directoryHint: .isDirectory)

    init() throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    }

    deinit {
        try? FileManager.default.removeItem(at: directory)
    }

    @Test func startsWithTheSelectedFileAndStopsWithTheTerminationSignal() async throws {
        let cli = try StandInCLI(in: directory, """
            echo '\(startupLine("http://127.0.0.1:9"))'
            \(runUntilTerminated)
            """)
        let board = FirmwareBoard(repository: cli.repository)
        await board.select(URL(filePath: "/tmp/image with spaces.bin"))
        board.start()
        #expect(board.isStarting)
        _ = try await runningSession(of: board)
        #expect(try cli.read("arguments") == "firmware\n--file\n/tmp/image with spaces.bin\n--port\n0\n")

        await board.stop()
        #expect(board.isOff)
        #expect(try cli.read("signal") == "TERM\n")
        #expect(try !cli.isRunning)
    }

    @Test func showsTheErrorOfACommandThatEndsBeforeTheBoardStarts() async throws {
        let cli = try StandInCLI(in: directory, "echo 'plaud: unsupported image' >&2; exit 1")
        let board = try await startedBoard(cli)
        #expect(try await failure(of: board) == FirmwareFailure(
            title: "The board didn’t start", detail: "plaud: unsupported image"
        ))
    }

    @Test func showsTheExitStatusOfACommandThatEndsWithoutAnError() async throws {
        let board = try await startedBoard(StandInCLI(in: directory, "exit 3"))
        #expect(try await failure(of: board).detail == "The command ended with exit status 3.")
    }

    @Test func showsTheErrorOfABoardThatDiesLater() async throws {
        let cli = try StandInCLI(in: directory, """
            echo '\(startupLine("http://127.0.0.1:9"))'
            until [ -e "$0.die" ]; do sleep 0.02; done
            echo 'plaud: Renode stopped.' >&2; exit 1
            """)
        let board = try await startedBoard(cli)
        _ = try await runningSession(of: board)
        try cli.write("die")
        #expect(try await failure(of: board) == FirmwareFailure(
            title: "The board stopped", detail: "plaud: Renode stopped."
        ))
    }

    @Test func reportsAMissingCLI() async throws {
        let board = FirmwareBoard(repository: URL(filePath: "/nonexistent"))
        await board.select(URL(filePath: "/tmp/image.bin"))
        board.start()
        #expect(try await failure(of: board).title == "Couldn’t run target/debug/plaud")
    }

    @Test(arguments: ["not JSON", #"{"httpUrl":"http://192.0.2.1:80","token":"fixture"}"#])
    func terminatesACommandWithAnUnexpectedStartupLine(line: String) async throws {
        let cli = try StandInCLI(in: directory, "echo '\(line)'\n\(runUntilTerminated)")
        let board = try await startedBoard(cli)
        #expect(try await failure(of: board).title == "The board didn’t start")
        #expect(try !cli.isRunning)
    }

    @Test func stopsABoardThatIsStillStarting() async throws {
        let cli = try StandInCLI(in: directory, runUntilTerminated)
        let board = try await startedBoard(cli)
        try await eventually { cli.exists("ready") }
        await board.stop()
        #expect(board.isOff)
        #expect(try !cli.isRunning)
    }

    @Test func selectingAnotherFileTerminatesTheBoard() async throws {
        let cli = try StandInCLI(in: directory, "echo '\(startupLine("http://127.0.0.1:9"))'\n\(runUntilTerminated)")
        let board = try await startedBoard(cli)
        _ = try await runningSession(of: board)
        await board.select(URL(filePath: "/tmp/another image.bin"))
        #expect(board.isOff)
        #expect(board.file?.lastPathComponent == "another image.bin")
        #expect(try !cli.isRunning)
    }

    @Test func showsTheStateAndPictureOfTheBoard() async throws {
        let awake = OSAllocatedUnfairLock(initialState: true)
        let server = try await LoopbackServer { request in
            guard request.authorization == "Bearer fixture-token" else { return .init(status: "401 Unauthorized") }
            return switch request.line {
            case "GET /api/status HTTP/1.1": .init(body: status(awake: awake.withLock { $0 }))
            case "GET /api/screen HTTP/1.1": .init(body: bitmap)
            default: .init(status: "404 Not Found")
            }
        }
        let session = FirmwareSession(api: try FirmwareAPI(startupLine: Data(startupLine(server.address).utf8)))
        #expect(!session.canControl)
        await session.refresh()
        #expect(session.canControl)
        #expect(session.status?.battery.level == 80)
        #expect(session.status?.phoneConnected == true)
        #expect(session.status?.hapticCount == 8)
        #expect(session.status?.log == ["app ready"])
        let screen = try #require(session.screen)
        #expect((screen.width, screen.height) == (120, 240))
        #expect(topLeftPixel(of: screen) == [255, 0, 0])

        awake.withLock { $0 = false }
        await session.refresh()
        #expect(session.screen == nil)
    }

    @Test func sendsEveryControlAndShowsARefusal() async throws {
        let received = OSAllocatedUnfairLock(initialState: [String]())
        let server = try await LoopbackServer { request in
            guard request.line.hasPrefix("POST /api/command ") else { return .init(body: status(awake: false)) }
            let body = String(decoding: request.body, as: UTF8.self)
            received.withLock { $0.append(body) }
            return body.contains("set_battery")
                ? .init(status: "400 Bad Request", body: Data(#"{"error":"level is too high"}"#.utf8))
                : .init(body: Data(#"{"result":null,"status":"#.utf8) + status(awake: false, charging: true) + Data("}".utf8))
        }
        let session = FirmwareSession(api: try FirmwareAPI(startupLine: Data(startupLine(server.address).utf8)))
        await session.refresh()
        for command in [ModelCommand.record, .wake, .dropLink, .charging(true)] {
            await session.send(command)
            #expect(session.commandError == nil)
        }
        #expect(session.status?.battery.charging == true)
        await session.send(.battery(101))
        #expect(session.commandError == "The board refused the control: level is too high.")
        #expect(session.canControl)

        let requests = try received.withLock { $0 }.map {
            try #require(JSONSerialization.jsonObject(with: Data($0.utf8)) as? NSDictionary)
        }
        #expect(requests == [
            ["method": "press_record", "params": [:]],
            ["method": "wake_display", "params": [:]],
            ["method": "drop_link", "params": [:]],
            ["method": "set_charging", "params": ["on": true]],
            ["method": "set_battery", "params": ["level": 101]],
        ])
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["PLAUD_PANEL_INTEGRATION"] == "1"))
    func showsTheRejectionOfAnUnsupportedFileByTheCLI() async throws {
        let image = directory.appending(path: "unsupported image.bin")
        try Data("Synthetic unsupported image".utf8).write(to: image)

        let board = FirmwareBoard(repository: repository)
        await board.select(image)
        board.start()
        let failure = try await failure(of: board)
        #expect(failure.title == "The board didn’t start")
        #expect(failure.detail.hasPrefix("plaud: "))
    }

    @Test(.enabled(if: ProcessInfo.processInfo.environment["PLAUD_NOTE_PRO_FIRMWARE"] != nil), .timeLimit(.minutes(5)))
    func operatesTheVendorApplication() async throws {
        let path = try #require(ProcessInfo.processInfo.environment["PLAUD_NOTE_PRO_FIRMWARE"])
        let board = FirmwareBoard(repository: repository)
        await board.select(URL(filePath: path))
        board.start()
        let session = try await runningSession(of: board, within: .seconds(240))
        await session.refresh()
        #expect(session.status?.advertising == true)
        #expect(session.screen != nil)

        let vibrations = try #require(session.status?.hapticCount)
        await session.send(.record)
        try await eventually(within: .seconds(15)) {
            await session.refresh()
            return (session.status?.hapticCount ?? 0) > vibrations
        }
        await session.send(.battery(17))
        await session.send(.charging(true))
        #expect(session.status?.battery == .init(level: 17, charging: true))
        #expect(session.commandError == nil)
        await board.stop()
        #expect(board.isOff)
    }
}

/// A repository whose `target/debug/plaud` is a shell script.
private struct StandInCLI {
    let repository: URL
    private let script: URL

    init(in repository: URL, _ body: String) throws {
        self.repository = repository
        script = repository.appending(path: "target/debug/plaud")
        try FileManager.default.createDirectory(
            at: script.deletingLastPathComponent(), withIntermediateDirectories: true
        )
        try "#!/bin/sh\necho $$ > \"$0.pid\"\nprintf '%s\\n' \"$@\" > \"$0.arguments\"\n\(body)\n"
            .write(to: script, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
    }

    var isRunning: Bool {
        get throws {
            let pid = try #require(pid_t(read("pid").trimmingCharacters(in: .newlines)))
            return kill(pid, 0) == 0
        }
    }

    func exists(_ name: String) -> Bool { FileManager.default.fileExists(atPath: "\(script.path).\(name)") }
    func read(_ name: String) throws -> String { try String(contentsOfFile: "\(script.path).\(name)", encoding: .utf8) }
    func write(_ name: String) throws { try Data().write(to: URL(filePath: "\(script.path).\(name)")) }
}

private let runUntilTerminated = """
    trap 'echo TERM > "$0.signal"; exit 0' TERM
    : > "$0.ready"
    while :; do sleep 0.02; done
    """

private func startupLine(_ address: String) -> String {
    #"{"httpUrl":"\#(address)","port":9,"token":"fixture-token","url":"ws://127.0.0.1:9/gatt"}"#
}

private func status(awake: Bool, charging: Bool = false) -> Data {
    Data(#"""
        {"backend":"firmware","running":true,"advertising":false,"connection":"connected",
        "battery":{"level":80,"charging":\#(charging)},"display":{"awake":\#(awake),"brightness":195},
        "hapticCount":8,"log":["app ready"]}
        """#.utf8)
}

/// A 120 by 240 picture with the rows from top to bottom, as the CLI encodes it. The first pixel is red.
private let bitmap: Data = {
    let pixels = 3 * 120 * 240
    var file = Data("BM".utf8)
    for word in [54 + pixels, 0, 54, 40, 120, -240, 24 << 16 | 1, 0, 0, 0, 0, 0, 0] {
        withUnsafeBytes(of: Int32(word).littleEndian) { file.append(contentsOf: $0) }
    }
    return file + [0, 0, 255] + Data(count: pixels - 3)
}()

private func topLeftPixel(of image: CGImage) -> [UInt8] {
    var pixels = [UInt8](repeating: 0, count: 4 * image.width * image.height)
    let context = CGContext(
        data: &pixels, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 4 * image.width,
        space: image.colorSpace!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
    )
    context?.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    return Array(pixels.prefix(3))
}

@MainActor
private func startedBoard(_ cli: StandInCLI) async throws -> FirmwareBoard {
    let board = FirmwareBoard(repository: cli.repository)
    await board.select(URL(filePath: "/tmp/image.bin"))
    board.start()
    return board
}

@MainActor
private func runningSession(of board: FirmwareBoard, within limit: Duration = .seconds(10)) async throws -> FirmwareSession {
    try await eventually(within: limit) { !board.isStarting }
    guard case .running(let session) = board.state else {
        throw TestFailure(description: "The board is not running: \(board.state)")
    }
    return session
}

@MainActor
private func failure(of board: FirmwareBoard) async throws -> FirmwareFailure {
    try await eventually { !board.isActive }
    guard case .failed(let failure) = board.state else {
        throw TestFailure(description: "The board did not fail: \(board.state)")
    }
    return failure
}

@MainActor
private func eventually(within limit: Duration = .seconds(10), _ condition: () async throws -> Bool) async throws {
    let deadline = ContinuousClock.now + limit
    while try await !condition() {
        guard ContinuousClock.now < deadline else { throw TestFailure(description: "Timed out after \(limit)") }
        try await Task.sleep(for: .milliseconds(20))
    }
}

private struct TestFailure: Error, CustomStringConvertible {
    let description: String
}

private extension FirmwareBoard {
    var isStarting: Bool { if case .starting = state { true } else { false } }
    var isOff: Bool { if case .off = state { true } else { false } }
}
