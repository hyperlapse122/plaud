import Foundation
import Network
import Testing
@testable import HardwarePanel

@Test func refusesRedirectsFromAuthenticatedLoopbackServer() async throws {
    let parameters = NWParameters.tcp
    parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
    let listener = try NWListener(using: parameters)
    defer { listener.cancel() }

    let queue = DispatchQueue(label: "HardwarePanelTests.redirect")
    let (states, continuation) = AsyncStream<Bool>.makeStream()
    listener.stateUpdateHandler = { state in
        switch state {
        case .ready: continuation.yield(true)
        case .failed, .waiting, .cancelled: continuation.yield(false)
        default: return
        }
        continuation.finish()
    }
    listener.newConnectionHandler = { connection in
        connection.start(queue: queue)
        reply(to: connection)
    }
    listener.start(queue: queue)

    var iterator = states.makeAsyncIterator()
    let ready = await iterator.next()
    try #require(ready == true)
    let port = try #require(listener.port)
    let api = try ModelAPI(address: "http://127.0.0.1:\(port.rawValue)", token: "test-bearer-token")
    await #expect(throws: ModelAPIError.redirect) { try await api.status() }
}

private func reply(to connection: NWConnection, partial: Data = Data()) {
    connection.receive(minimumIncompleteLength: 1, maximumLength: 4096) { chunk, _, complete, error in
        var data = partial
        if let chunk { data.append(chunk) }
        let request = String(decoding: data, as: UTF8.self)
        guard request.contains("\r\n\r\n") else {
            if !complete && error == nil && data.count < 4096 {
                reply(to: connection, partial: data)
            } else {
                connection.cancel()
            }
            return
        }
        let response = if !request.lowercased().contains("\r\nauthorization: bearer test-bearer-token\r\n") {
            "401 Unauthorized\r\n"
        } else if request.hasPrefix("GET /api/status ") {
            "307 Temporary Redirect\r\nLocation: /redirected\r\n"
        } else {
            "204 No Content\r\n"
        }
        connection.send(content: Data("HTTP/1.1 \(response)Content-Length: 0\r\nConnection: close\r\n\r\n".utf8),
                        completion: .contentProcessed { _ in connection.cancel() })
    }
}
