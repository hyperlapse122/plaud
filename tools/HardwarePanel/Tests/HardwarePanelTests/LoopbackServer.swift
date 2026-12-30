import Foundation
import Network

/// Answers HTTP requests on a free loopback port. Each connection carries one request.
final class LoopbackServer: Sendable {
    struct Request: Sendable {
        let line: String
        let authorization: String?
        let body: Data
    }

    struct Response: Sendable {
        var status = "200 OK"
        var headers = ""
        var body = Data()
    }

    let address: String
    private let listener: NWListener

    init(answer: @escaping @Sendable (Request) -> Response) async throws {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: parameters)
        let queue = DispatchQueue(label: "HardwarePanelTests.server")
        let (states, continuation) = AsyncStream<NWListener.State>.makeStream()
        listener.stateUpdateHandler = { continuation.yield($0) }
        listener.newConnectionHandler = { connection in
            connection.start(queue: queue)
            Self.reply(to: connection, answer: answer)
        }
        listener.start(queue: queue)
        for await state in states {
            if case .ready = state { break }
            if case .failed(let error) = state { throw error }
        }
        address = "http://127.0.0.1:\(listener.port!.rawValue)"
    }

    deinit {
        listener.cancel()
    }

    private static func reply(
        to connection: NWConnection, partial: Data = Data(), answer: @escaping @Sendable (Request) -> Response
    ) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 4096) { chunk, _, complete, error in
            let data = partial + (chunk ?? Data())
            guard let request = parse(data) else {
                if complete || error != nil || data.count > 4096 {
                    connection.cancel()
                } else {
                    reply(to: connection, partial: data, answer: answer)
                }
                return
            }
            let response = answer(request)
            let head = "HTTP/1.1 \(response.status)\r\n\(response.headers)"
                + "Content-Length: \(response.body.count)\r\nConnection: close\r\n\r\n"
            connection.send(content: Data(head.utf8) + response.body,
                            completion: .contentProcessed { _ in connection.cancel() })
        }
    }

    private static func parse(_ data: Data) -> Request? {
        guard let end = data.range(of: Data("\r\n\r\n".utf8)) else { return nil }
        let lines = String(decoding: data[..<end.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
        func header(_ name: String) -> String? {
            lines.first { $0.lowercased().hasPrefix("\(name): ") }.map { String($0.dropFirst(name.count + 2)) }
        }
        let body = data[end.upperBound...]
        guard body.count >= header("content-length").flatMap({ Int($0) }) ?? 0 else { return nil }
        return Request(line: lines[0], authorization: header("authorization"), body: Data(body))
    }
}
