import Foundation
import Testing
@testable import HardwarePanel

@Test func restrictsModelURLToLoopbackOrigins() throws {
    #expect(try ModelAPI.loopbackOrigin("WS://127.0.0.1:47821/gatt").absoluteString == "http://127.0.0.1:47821")
    #expect(try ModelAPI.loopbackOrigin("http://localhost:47821/").absoluteString == "http://127.0.0.1:47821")
    #expect(try ModelAPI.loopbackOrigin("http://127.0.0.2:9000").absoluteString == "http://127.0.0.2:9000")
    #expect(try ModelAPI.loopbackOrigin("http://[::1]:9000").absoluteString == "http://[::1]:9000")

    for address in [
        "https://example.com", "http://127.0.0.1.example.com", "http://192.168.1.1",
        "http://0.0.0.0", "http://[::]", "http://2130706433", "http://127.1",
        "http://127.0.0.1:99999", "http://127.0.0.1/gatt/other", "http://127.0.0.1#gatt",
        "http://127.0.0.1?token=fixture", "http://fixture@127.0.0.1", "file:///dev/null",
    ] {
        #expect(throws: ModelAPIError.invalidURL) { try ModelAPI.loopbackOrigin(address) }
    }
    #expect(throws: ModelAPIError.invalidToken) {
        try ModelAPI(address: "http://127.0.0.1", token: "first\r\nsecond")
    }
}

@Test func routesControlsToModelMethods() throws {
    let cases: [(ModelCommand, String, NSDictionary)] = [
        (.record, "press_record", [:]), (.pause, "pause", [:]), (.resume, "resume", [:]),
        (.wake, "wake_display", [:]), (.highlight, "press_highlight", [:]),
        (.battery(17), "set_battery", ["level": 17]),
        (.charging(true), "set_charging", ["on": true]),
        (.usb(false), "set_usb_disk", ["on": false]),
    ]
    for (command, method, params) in cases {
        let payload = try #require(JSONSerialization.jsonObject(with: command.encode()) as? NSDictionary)
        #expect(payload == ["method": method, "params": params])
    }
}

@Test(.enabled(if: ProcessInfo.processInfo.environment["PLAUD_PANEL_INTEGRATION"] == "1"))
func controlsFreshRustModelThroughHTTP() async throws {
    struct Server: Decodable { let httpUrl: String; let token: String }
    let process = Process()
    let stdout = Pipe()
    process.executableURL = repository.appending(path: "target/debug/plaud")
    process.arguments = ["serve", "--port", "0", "--recordings", ""]
    process.standardOutput = stdout
    process.standardError = FileHandle.nullDevice
    try process.run()
    defer {
        if process.isRunning { process.terminate() }
        process.waitUntilExit()
    }

    var readyLine = Data()
    while readyLine.count < 4096,
          let next = try stdout.fileHandleForReading.read(upToCount: 1),
          let byte = next.first, byte != 10 {
        readyLine.append(byte)
    }
    let server = try JSONDecoder().decode(Server.self, from: readyLine)
    let api = try ModelAPI(address: server.httpUrl, token: server.token)
    let wrong = try ModelAPI(address: server.httpUrl, token: "wrong-token")
    await #expect(throws: ModelAPIError.unauthorized) { try await wrong.status() }

    let initial = try await api.status()
    #expect(initial.recording == nil)
    let awake = try await api.command(.wake)
    #expect(awake.hardware?.display.awake == true)

    let started = try await api.command(.record)
    #expect(started.hardware?.display.mode == "recording")
    #expect(started.hardware?.indicator == "waveform")
    let highlighted = try await api.command(.highlight)
    #expect(highlighted.hardware?.highlights == 1)
    #expect(highlighted.hardware?.indicator == "purpleMarker")
    let paused = try await api.command(.pause)
    #expect(paused.hardware?.display.mode == "paused")
    #expect(paused.hardware?.indicator == "orangePause")
    let pausedAgain = try await api.status()
    #expect(paused.hardware?.display.elapsedMs == pausedAgain.hardware?.display.elapsedMs)
    let refusal = await #expect(throws: ModelAPIError.self) { try await api.command(.highlight) }
    guard case .rejected = refusal else {
        Issue.record("The model answered \(String(describing: refusal))")
        return
    }

    let resumed = try await api.command(.resume)
    #expect(resumed.recording?.state == .recording)
    let stopped = try await api.command(.record)
    #expect(stopped.recording == nil)
    let battery = try await api.command(.battery(17))
    #expect(battery.battery.level == 17)
    let charging = try await api.command(.charging(true))
    #expect(charging.battery.charging)
    let usb = try await api.command(.usb(true))
    #expect(usb.usbDisk)
    #expect(usb.hardware?.display.mode == "usbDisk")
    let events = try await api.events(since: initial.lastEvent)
    #expect(events.filter { $0.kind == "control" }.compactMap(\.method) == [
        "wake_display", "press_record", "press_highlight", "pause", "resume",
        "press_record", "set_battery", "set_charging", "set_usb_disk",
    ])
}

var repository: URL {
    (0..<5).reduce(URL(filePath: #filePath)) { url, _ in url.deletingLastPathComponent() }
}
