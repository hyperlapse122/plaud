import Testing
@testable import HardwarePanel

@Test func refusesRedirectsFromAuthenticatedLoopbackServer() async throws {
    let server = try await LoopbackServer { request in
        if request.authorization != "Bearer test-bearer-token" {
            .init(status: "401 Unauthorized")
        } else if request.line.hasPrefix("GET /api/status ") {
            .init(status: "307 Temporary Redirect", headers: "Location: /redirected\r\n")
        } else {
            .init(status: "204 No Content")
        }
    }
    let api = try ModelAPI(address: server.address, token: "test-bearer-token")
    await #expect(throws: ModelAPIError.redirect) { try await api.status() }
}
