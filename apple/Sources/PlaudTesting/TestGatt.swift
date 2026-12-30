import Foundation
import Plaud

/// Adapts a synthetic transport to the SDK's GATT interface.
public final class TestGatt: Gatt, @unchecked Sendable {
    public let link: TestLink

    public init(_ link: TestLink) {
        self.link = link
    }

    public func write(data: Data) -> Bool { link.write(data: data) }
    public func receive(timeoutMs: UInt32) -> Data? { link.receive(timeoutMs: timeoutMs) }
    public func elapsedMs() -> UInt64 { link.elapsedMs() }
    public func disconnect() { link.disconnect() }
}
