import Foundation
import PlaudTesting

enum ProbeError: Error {
    case missingConnection, writeFailed, unexpectedResponse
}

func checkGuest() throws {
    guard let url = readLine(), let token = readLine(), let challenge = UInt16(readLine() ?? "") else {
        throw ProbeError.missingConnection
    }
    let link = try TestLink.remote(url: url, token: token)
    defer { link.disconnect() }

    let bytes = [UInt8(challenge >> 8), UInt8(challenge & 255)]
    for (index, byte) in bytes.enumerated() {
        guard link.write(data: Data([byte])) else { throw ProbeError.writeFailed }
        let expected = Data([UInt8(index + 1), byte ^ 0xa5])
        guard link.receive(timeoutMs: 5000) == expected else { throw ProbeError.unexpectedResponse }
    }
}

do {
    try checkGuest()
} catch {
    let reason = (error as? ProbeError).map { String(describing: $0) } ?? "connection failed"
    FileHandle.standardError.write(Data("Swift guest check failed (\(reason)).\n".utf8))
    exit(1)
}
