import Foundation
import Network

struct ModelStatus: Decodable, Equatable {
    struct Recording: Decodable, Equatable {
        enum State: String, Decodable { case recording, paused }
        let state: State
    }

    struct Battery: Decodable, Equatable {
        let level: Int
        let charging: Bool
    }

    struct Hardware: Decodable, Equatable {
        struct Display: Decodable, Equatable {
            let awake: Bool
            let mode: String
            let elapsedMs: UInt64
        }

        let display: Display
        let indicator: String
        let hapticCount: UInt64
        let highlights: UInt64
    }

    let recording: Recording?
    let battery: Battery
    let usbDisk: Bool
    let fault: String?
    let lastEvent: UInt64
    let hardware: Hardware?

    var canPressRecord: Bool {
        recording != nil || (!usbDisk && fault == nil)
    }
}

struct ModelEvent: Decodable, Equatable, Identifiable {
    let seq: UInt64
    let time: UInt64
    let kind: String
    let method: String?

    var id: UInt64 { seq }

    var label: String {
        switch kind {
        case "control":
            ModelCommand.label(for: method)
        case "connected": "Phone connected"
        case "disconnected": "Phone disconnected"
        case "recording": "Recording changed"
        case "battery": "Battery status changed"
        case "command": "Phone command"
        case "push": "Phone notification"
        case "transfer": "Transfer changed"
        default: "Model event"
        }
    }
}

enum ModelCommand: Equatable {
    case record, pause, resume, highlight, wake, dropLink
    case battery(Int), charging(Bool), usb(Bool)

    var method: String {
        switch self {
        case .record: "press_record"
        case .pause: "pause"
        case .resume: "resume"
        case .highlight: "press_highlight"
        case .wake: "wake_display"
        case .battery: "set_battery"
        case .charging: "set_charging"
        case .usb: "set_usb_disk"
        case .dropLink: "drop_link"
        }
    }

    static func label(for method: String?) -> String {
        switch method {
        case "press_record": "Record button pressed"
        case "pause": "Recording paused"
        case "resume": "Recording resumed"
        case "press_highlight": "Highlight button pressed"
        case "wake_display": "Display wake requested"
        case "set_battery": "Battery level changed"
        case "set_charging": "Charger setting changed"
        case "set_usb_disk": "USB disk setting changed"
        case "restart": "Model restarted"
        case "reset": "Model reset"
        case "set_fault": "Model fault changed"
        default: "Model control"
        }
    }

    func encode() throws -> Data {
        struct Request<Params: Encodable>: Encodable {
            let method: String
            let params: Params
        }

        let encoder = JSONEncoder()
        switch self {
        case .battery(let level):
            return try encoder.encode(Request(method: method, params: ["level": level]))
        case .charging(let on), .usb(let on):
            return try encoder.encode(Request(method: method, params: ["on": on]))
        default:
            return try encoder.encode(Request(method: method, params: [String: Int]()))
        }
    }
}

enum ModelAPIError: LocalizedError, Equatable {
    case invalidURL, invalidToken, unavailable, redirect, unauthorized, rejected(String?), incompatible, response(Int)

    var errorDescription: String? {
        switch self {
        case .invalidURL:
            "Enter a loopback model URL such as http://127.0.0.1:8765."
        case .invalidToken:
            "Enter the model token as a single line without spaces."
        case .unavailable:
            "Couldn’t reach the model. Check that it’s running at this URL."
        case .redirect:
            "The server redirected the request. Enter the model’s direct loopback URL."
        case .unauthorized:
            "The model rejected the token. Check the token and reconnect."
        case .rejected:
            "The model rejected the control. Check its current state and try again."
        case .incompatible:
            "The server returned an unexpected response. Check that this URL points to the model."
        case .response(let status):
            "The model returned HTTP \(status). Check the server and try again."
        }
    }
}

final class ModelAPI: Sendable {
    private struct CommandReply: Decodable { let status: ModelStatus }
    private struct Refusal: Decodable { let error: String }
    private struct EventsReply: Decodable { let events: [ModelEvent] }

    let origin: URL
    private let token: String
    private let session: URLSession

    init(address: String, token: String) throws {
        origin = try Self.loopbackOrigin(address)
        guard !token.isEmpty, token.utf8.allSatisfy({ (33...126).contains($0) }) else {
            throw ModelAPIError.invalidToken
        }
        self.token = token

        let configuration = URLSessionConfiguration.ephemeral
        configuration.proxyConfigurations = []
        configuration.connectionProxyDictionary = [:]
        configuration.httpShouldSetCookies = false
        configuration.urlCredentialStorage = nil
        configuration.urlCache = nil
        configuration.timeoutIntervalForRequest = 3
        configuration.timeoutIntervalForResource = 5
        session = URLSession(configuration: configuration, delegate: NoRedirects(), delegateQueue: nil)
    }

    deinit {
        session.invalidateAndCancel()
    }

    static func loopbackOrigin(_ address: String) throws -> URL {
        guard var url = URLComponents(string: address.trimmingCharacters(in: .whitespacesAndNewlines)),
              let scheme = url.scheme?.lowercased(), ["http", "https", "ws", "wss"].contains(scheme),
              let host = url.host?.lowercased(), url.user == nil, url.password == nil,
              url.query == nil, url.fragment == nil,
              ["", "/", "/gatt"].contains(url.percentEncodedPath),
              url.port.map({ (1...65535).contains($0) }) ?? true
        else { throw ModelAPIError.invalidURL }

        if host == "localhost" {
            url.host = "127.0.0.1"
        } else if host == "[::1]" {
            url.host = "[::1]"
        } else {
            guard let ipv4 = IPv4Address(host), ipv4.rawValue.first == 127,
                  ipv4.debugDescription == host else {
                throw ModelAPIError.invalidURL
            }
            url.host = host
        }

        url.scheme = (scheme == "http" || scheme == "ws") ? "http" : "https"
        url.path = ""
        guard let origin = url.url else { throw ModelAPIError.invalidURL }
        return origin
    }

    func status() async throws -> ModelStatus {
        try await request("/api/status")
    }

    func command(_ command: ModelCommand) async throws -> ModelStatus {
        let reply: CommandReply = try await request("/api/command", body: command.encode())
        return reply.status
    }

    func events(since: UInt64) async throws -> [ModelEvent] {
        let reply: EventsReply = try await request(
            "/api/events", query: [URLQueryItem(name: "since", value: String(since))]
        )
        return reply.events
    }

    func request<T: Decodable>(
        _ path: String, query: [URLQueryItem] = [], body: Data? = nil
    ) async throws -> T {
        let data = try await data(path, query: query, body: body)
        do {
            return try JSONDecoder().decode(T.self, from: data)
        } catch {
            throw ModelAPIError.incompatible
        }
    }

    func data(_ path: String, query: [URLQueryItem] = [], body: Data? = nil) async throws -> Data {
        var url = URLComponents()
        url.path = path
        url.queryItems = query.isEmpty ? nil : query
        guard let target = url.url(relativeTo: origin) else { throw ModelAPIError.invalidURL }
        var request = URLRequest(url: target)
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        if let body {
            request.httpMethod = "POST"
            request.httpBody = body
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }

        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            throw ModelAPIError.unavailable
        }
        guard let response = response as? HTTPURLResponse else { throw ModelAPIError.incompatible }
        switch response.statusCode {
        case 200..<300: break
        case 300..<400: throw ModelAPIError.redirect
        case 401, 403: throw ModelAPIError.unauthorized
        case 400 where body != nil:
            throw ModelAPIError.rejected((try? JSONDecoder().decode(Refusal.self, from: data))?.error)
        default: throw ModelAPIError.response(response.statusCode)
        }
        return data
    }
}

private final class NoRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest
    ) async -> URLRequest? {
        nil
    }
}
