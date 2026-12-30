import Foundation

struct FirmwareStatus: Decodable, Equatable {
    struct Battery: Decodable, Equatable {
        let level: Int
        let charging: Bool
    }

    struct Display: Decodable, Equatable {
        let awake: Bool
    }

    let advertising: Bool
    let connection: String
    let battery: Battery
    let display: Display
    let hapticCount: UInt64
    let log: [String]

    var phoneConnected: Bool { connection == "connected" }
}

/// The HTTP interface that `plaud firmware` announces in its startup line.
struct FirmwareAPI {
    private struct StartupLine: Decodable {
        let httpUrl: String
        let token: String
    }

    private struct CommandReply: Decodable { let status: FirmwareStatus }

    private let client: ModelAPI

    init(startupLine: Data) throws {
        let line = try JSONDecoder().decode(StartupLine.self, from: startupLine)
        client = try ModelAPI(address: line.httpUrl, token: line.token)
    }

    func status() async throws -> FirmwareStatus {
        try await client.request("/api/status")
    }

    func screen() async throws -> Data {
        try await client.data("/api/screen")
    }

    func send(_ command: ModelCommand) async throws -> FirmwareStatus {
        let reply: CommandReply = try await client.request("/api/command", body: command.encode())
        return reply.status
    }
}
