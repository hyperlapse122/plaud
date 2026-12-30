import Foundation
import CoreBluetooth

public extension Gatt {
    /// The real clock. Only a link to an emulated recorder supplies another one.
    func elapsedMs() -> UInt64 { DispatchTime.now().uptimeNanoseconds / 1_000_000 }
}

/// A subscribed CoreBluetooth connection. SDK calls may block on a worker queue.
public final class BluetoothGatt: Gatt, @unchecked Sendable {
    private let condition = NSCondition()
    private var inbox: [Data] = []
    private var closed = false
    private var writeResult: Bool?
    private var writing = false
    private weak var radio: BluetoothRadio?
    public let peripheralID: UUID

    @MainActor
    init(radio: BluetoothRadio, peripheralID: UUID) {
        self.radio = radio
        self.peripheralID = peripheralID
    }

    public func write(data: Data) -> Bool {
        guard !Thread.isMainThread else { return false }
        let deadline = Date(timeIntervalSinceNow: 10)
        condition.lock()
        guard !closed, !writing else {
            condition.unlock()
            return false
        }
        writing = true
        writeResult = nil
        Task { @MainActor [weak self] in
            guard let self, let radio = self.radio else { return }
            radio.write(data, on: self)
        }
        while !closed, writeResult == nil, condition.wait(until: deadline) {}
        let success = !closed && writeResult == true
        writing = false
        condition.unlock()
        if !success { disconnect() }
        return success
    }

    public func receive(timeoutMs: UInt32) -> Data? {
        condition.lock()
        defer { condition.unlock() }
        let deadline = Date(timeIntervalSinceNow: Double(timeoutMs) / 1_000)
        while inbox.isEmpty, !closed, condition.wait(until: deadline) {}
        if closed { return Data() }
        return inbox.isEmpty ? nil : inbox.removeFirst()
    }

    public func disconnect() {
        finish()
        Task { @MainActor [self] in
            radio?.disconnect(self)
        }
    }

    public var isClosed: Bool {
        condition.lock()
        defer { condition.unlock() }
        return closed
    }

    func received(_ data: Data) {
        condition.lock()
        defer { condition.unlock() }
        guard !closed else { return }
        inbox.append(data)
        condition.broadcast()
    }

    func wrote(_ success: Bool) {
        condition.lock()
        defer { condition.unlock() }
        writeResult = success
        condition.broadcast()
    }

    func finish() {
        condition.lock()
        defer { condition.unlock() }
        closed = true
        inbox.removeAll()
        condition.broadcast()
    }
}
