import CoreBluetooth
import Foundation

public struct NearbyNotePro: Identifiable, Sendable {
    public let id: UUID
    public let advertisement: Advertisement
    public let manufacturerData: Data
}

public enum BluetoothProblem: Error, Equatable {
    case poweredOff
    case authorizationDenied
    case unsupported
    case connectionFailed
    case subscriptionFailed
    case insufficientMTU
}

/// Discovers and opens a Plaud Note Pro through CoreBluetooth. Retain one radio
/// and call it on the main actor. Run the synchronous PlaudClient on a worker.
@MainActor
public final class BluetoothRadio: NSObject, @preconcurrency CBCentralManagerDelegate, @preconcurrency CBPeripheralDelegate {
    private let serviceID = CBUUID(string: "1910")
    private let notifyID = CBUUID(string: "2BB0")
    private let writeID = CBUUID(string: "2BB1")
    private let restorationIdentifier: String?
    private var manager: CBCentralManager?
    private var discovered: [UUID: CBPeripheral] = [:]
    private var restored: [CBPeripheral] = []
    private var retiring: Set<UUID> = []
    private var advertise: ((NearbyNotePro) -> Void)?
    private var report: ((BluetoothProblem?) -> Void)?
    private var restorable: NearbyNotePro?
    private var peripheral: CBPeripheral?
    private var writer: CBCharacteristic?
    private var pending: CheckedContinuation<BluetoothGatt, Error>?
    private var connecting: UUID?
    private var timeout: Task<Void, Never>?
    private var link: BluetoothGatt?
    #if os(iOS)
    private var background = false
    #endif

    public init(restorationIdentifier: String? = nil) {
        self.restorationIdentifier = restorationIdentifier
        super.init()
    }

    public func search(
        restoring nearby: NearbyNotePro? = nil,
        found: @escaping (NearbyNotePro) -> Void,
        stateChanged: @escaping (BluetoothProblem?) -> Void
    ) {
        restorable = nearby
        advertise = found
        report = stateChanged
        if let manager {
            updateScan(manager)
        } else {
            var options: [String: Any] = [CBCentralManagerOptionShowPowerAlertKey: false]
            if let restorationIdentifier {
                options[CBCentralManagerOptionRestoreIdentifierKey] = restorationIdentifier
            }
            manager = CBCentralManager(delegate: self, queue: .main, options: options)
        }
    }

    public static func remembered(id: UUID, manufacturerData: Data) -> NearbyNotePro? {
        guard let advertisement = notePro(manufacturerData: manufacturerData) else { return nil }
        return .init(id: id, advertisement: advertisement, manufacturerData: manufacturerData)
    }

    /// Applies the iOS background scan filter while the app is suspended.
    public func setBackground(_ background: Bool) {
        #if os(iOS)
        guard self.background != background else { return }
        self.background = background
        manager?.stopScan()
        if let manager { updateScan(manager) }
        #endif
    }

    public func stopSearch() {
        advertise = nil
        report = nil
        manager?.stopScan()
    }

    public func connect(to device: NearbyNotePro) async throws -> BluetoothGatt {
        guard let manager, manager.state == .poweredOn,
              let selected = discovered[device.id], peripheral == nil, !retiring.contains(device.id) else {
            throw BluetoothProblem.connectionFailed
        }
        try Task.checkCancellation()
        let attempt = UUID()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                pending = continuation
                connecting = attempt
                peripheral = selected
                selected.delegate = self
                if selected.state == .connected {
                    selected.discoverServices([serviceID])
                } else {
                    manager.connect(selected)
                }
                timeout = Task { [weak self] in
                    do { try await Task.sleep(for: .seconds(15)) } catch { return }
                    self?.end(.connectionFailed, cancel: true)
                }
            }
        } onCancel: {
            Task { @MainActor [weak self] in
                guard self?.connecting == attempt else { return }
                self?.end(.connectionFailed, cancel: true)
            }
        }
    }

    public func cancelConnection() {
        end(.connectionFailed, cancel: true)
    }

    public func centralManagerDidUpdateState(_ central: CBCentralManager) {
        if central.state != .poweredOn {
            retiring.removeAll()
            end(.connectionFailed, cancel: false)
        }
        updateScan(central)
    }

    public func centralManager(_ central: CBCentralManager, willRestoreState dictionary: [String: Any]) {
        restored = (dictionary[CBCentralManagerRestoredStatePeripheralsKey] as? [CBPeripheral]) ?? []
    }

    private func updateScan(_ central: CBCentralManager) {
        guard advertise != nil else { return }
        switch central.state {
        case .poweredOn:
            report?(nil)
            let recovered = restored
            restored.removeAll()
            for candidate in recovered {
                if let restorable, candidate.identifier == restorable.id, candidate.state != .disconnected {
                    discovered[candidate.identifier] = candidate
                    advertise?(restorable)
                } else {
                    central.cancelPeripheralConnection(candidate)
                }
            }
            if advertise != nil, !central.isScanning {
                #if os(iOS)
                central.scanForPeripherals(withServices: background ? [serviceID] : nil)
                #else
                central.scanForPeripherals(withServices: nil)
                #endif
            }
        case .poweredOff: report?(.poweredOff)
        case .unauthorized: report?(.authorizationDenied)
        case .unsupported: report?(.unsupported)
        default: break
        }
    }

    public func centralManager(
        _ central: CBCentralManager, didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any], rssi RSSI: NSNumber
    ) {
        guard let found = advertise, let bytes = advertisementData[CBAdvertisementDataManufacturerDataKey] as? Data,
              let device = Self.remembered(id: peripheral.identifier, manufacturerData: bytes) else { return }
        discovered[peripheral.identifier] = peripheral
        found(device)
    }

    public func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
        guard peripheral === self.peripheral else { return }
        peripheral.discoverServices([serviceID])
    }

    public func centralManager(_ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?) {
        if retiring.remove(peripheral.identifier) != nil { return }
        if peripheral === self.peripheral { end(.connectionFailed, cancel: false) }
    }

    public func centralManager(_ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral, error: Error?) {
        if retiring.remove(peripheral.identifier) != nil { return }
        if peripheral === self.peripheral { end(.connectionFailed, cancel: false) }
    }

    public func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
        guard peripheral === self.peripheral else { return }
        guard error == nil, let service = peripheral.services?.first(where: { $0.uuid == serviceID }) else {
            end(.subscriptionFailed, cancel: true)
            return
        }
        peripheral.discoverCharacteristics([notifyID, writeID], for: service)
    }

    public func peripheral(_ peripheral: CBPeripheral, didDiscoverCharacteristicsFor service: CBService, error: Error?) {
        guard peripheral === self.peripheral, service.uuid == serviceID else { return }
        guard error == nil,
              let writer = service.characteristics?.first(where: { $0.uuid == writeID && $0.properties.contains(.write) }),
              let notifier = service.characteristics?.first(where: { $0.uuid == notifyID && $0.properties.contains(.notify) }) else {
            end(.subscriptionFailed, cancel: true)
            return
        }
        self.writer = writer
        peripheral.setNotifyValue(true, for: notifier)
    }

    public func peripheral(_ peripheral: CBPeripheral, didUpdateNotificationStateFor characteristic: CBCharacteristic, error: Error?) {
        guard peripheral === self.peripheral, characteristic.uuid == notifyID else { return }
        guard error == nil, characteristic.isNotifying else {
            end(.subscriptionFailed, cancel: true)
            return
        }
        guard let pending else { return }
        // CoreBluetooth negotiates ATT MTU. The unacknowledged write limit excludes the three-byte ATT header.
        guard peripheral.maximumWriteValueLength(for: .withoutResponse) >= 241 else {
            end(.insufficientMTU, cancel: true)
            return
        }
        let connected = BluetoothGatt(radio: self, peripheralID: peripheral.identifier)
        link = connected
        self.pending = nil
        connecting = nil
        timeout?.cancel()
        timeout = nil
        pending.resume(returning: connected)
    }

    public func peripheral(_ peripheral: CBPeripheral, didUpdateValueFor characteristic: CBCharacteristic, error: Error?) {
        guard peripheral === self.peripheral, characteristic.uuid == notifyID else { return }
        if error == nil, let data = characteristic.value {
            if !data.isEmpty { link?.received(data) }
        } else {
            end(.connectionFailed, cancel: true)
        }
    }

    public func peripheral(_ peripheral: CBPeripheral, didWriteValueFor characteristic: CBCharacteristic, error: Error?) {
        guard peripheral === self.peripheral, characteristic === writer else { return }
        link?.wrote(error == nil)
    }

    func write(_ data: Data, on link: BluetoothGatt) {
        guard link === self.link, !link.isClosed, let peripheral, let writer,
              data.count <= peripheral.maximumWriteValueLength(for: .withResponse) else {
            link.wrote(false)
            return
        }
        peripheral.writeValue(data, for: writer, type: .withResponse)
    }

    func disconnect(_ link: BluetoothGatt) {
        guard link === self.link else { return }
        end(.connectionFailed, cancel: true)
    }

    private func end(_ problem: BluetoothProblem, cancel: Bool) {
        timeout?.cancel()
        timeout = nil
        let pending = self.pending
        self.pending = nil
        connecting = nil
        let previous = peripheral
        peripheral = nil
        writer = nil
        link?.finish()
        link = nil
        if cancel, let previous, previous.state != .disconnected {
            retiring.insert(previous.identifier)
            manager?.cancelPeripheralConnection(previous)
        }
        pending?.resume(throwing: problem)
    }
}
