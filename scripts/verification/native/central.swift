import Foundation
import CoreBluetooth

private let serviceId = CBUUID(string: "1910")
private let notifyId = CBUUID(string: "2BB0")
private let writeId = CBUUID(string: "2BB1")

final class Central: NSObject, CBCentralManagerDelegate, CBPeripheralDelegate {
    private var manager: CBCentralManager!
    private var peripherals: [UUID: CBPeripheral] = [:]
    private var found: [UUID: Data] = [:]
    private var peripheral: CBPeripheral?
    private var notifyCharacteristic: CBCharacteristic?
    private var writeCharacteristic: CBCharacteristic?
    private var pending: String?
    private var generation = 0

    override init() {
        super.init()
        manager = CBCentralManager(delegate: self, queue: .main, options: [CBCentralManagerOptionShowPowerAlertKey: false])
    }

    private func emit(_ value: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]),
              let line = String(data: data, encoding: .utf8) else { return }
        print(line)
        fflush(stdout)
    }

    private func finish(_ fields: [String: Any] = [:], error: String? = nil) {
        guard pending != nil else { return }
        pending = nil
        generation += 1
        var result = fields
        result["ok"] = error == nil
        if let error { result["error"] = error }
        emit(result)
    }

    private func start(_ operation: String, timeout: TimeInterval = 15) -> Bool {
        guard pending == nil else { emit(["ok": false, "error": "busy"]); return false }
        pending = operation
        generation += 1
        let expected = generation
        DispatchQueue.main.asyncAfter(deadline: .now() + timeout) { [weak self] in
            guard let self, self.generation == expected, self.pending == operation else { return }
            if operation == "scan" {
                self.manager.stopScan()
                let devices = self.found.map { ["id": $0.key.uuidString, "manufacturer": $0.value.base64EncodedString()] }
                self.finish(["devices": devices])
            } else {
                if operation == "connect", let peripheral = self.peripheral { self.manager.cancelPeripheralConnection(peripheral) }
                self.finish(error: "timeout")
            }
        }
        return true
    }

    private func available() -> Bool {
        guard manager.state == .poweredOn else {
            let state: String
            switch manager.state {
            case .unauthorized: state = "unauthorized"
            case .poweredOff: state = "powered_off"
            case .unsupported: state = "unsupported"
            case .resetting: state = "resetting"
            default: state = "unavailable"
            }
            finish(error: state)
            return false
        }
        return true
    }

    func handle(_ line: String) {
        guard let bytes = line.data(using: .utf8),
              let request = (try? JSONSerialization.jsonObject(with: bytes)) as? [String: Any],
              let op = request["op"] as? String else { emit(["ok": false, "error": "invalid_request"]); return }
        switch op {
        case "doctor":
            guard start(op) else { return }
            if manager.state == .unknown { return }
            if available() { finish(["state": "powered_on"]) }
        case "scan":
            guard start(op, timeout: 8), available() else { return }
            found.removeAll()
            manager.scanForPeripherals(withServices: nil, options: [CBCentralManagerScanOptionAllowDuplicatesKey: false])
        case "connect":
            guard start(op), available() else { return }
            guard peripheral == nil else { finish(error: "already_connected"); return }
            guard let id = request["id"] as? String, let uuid = UUID(uuidString: id),
                  let target = peripherals[uuid] ?? manager.retrievePeripherals(withIdentifiers: [uuid]).first else {
                finish(error: "device_not_found"); return
            }
            peripheral = target
            target.delegate = self
            manager.connect(target)
        case "discover":
            guard start(op), available() else { return }
            guard let peripheral, peripheral.state == .connected else { finish(error: "not_connected"); return }
            notifyCharacteristic = nil
            writeCharacteristic = nil
            peripheral.discoverServices([serviceId])
        case "subscribe", "unsubscribe":
            guard start(op), available() else { return }
            guard let peripheral, let characteristic = notifyCharacteristic else { finish(error: "not_discovered"); return }
            let enabled = op == "subscribe"
            if characteristic.isNotifying == enabled { finish(); return }
            peripheral.setNotifyValue(enabled, for: characteristic)
        case "write":
            guard start(op), available() else { return }
            guard let peripheral, let characteristic = writeCharacteristic else { finish(error: "not_discovered"); return }
            guard let encoded = request["data"] as? String, let data = Data(base64Encoded: encoded) else { finish(error: "invalid_data"); return }
            if characteristic.properties.contains(.write) {
                peripheral.writeValue(data, for: characteristic, type: .withResponse)
            } else if characteristic.properties.contains(.writeWithoutResponse) {
                guard peripheral.canSendWriteWithoutResponse else { finish(error: "write_backpressure"); return }
                peripheral.writeValue(data, for: characteristic, type: .withoutResponse)
                finish()
            } else { finish(error: "write_unsupported") }
        case "read":
            guard start(op), available() else { return }
            guard let peripheral, let characteristic = notifyCharacteristic else { finish(error: "not_discovered"); return }
            guard characteristic.properties.contains(.read) else { finish(error: "read_unsupported"); return }
            peripheral.readValue(for: characteristic)
        case "disconnect":
            guard start(op) else { return }
            guard let peripheral else { finish(); return }
            manager.cancelPeripheralConnection(peripheral)
        default: emit(["ok": false, "error": "unknown_operation"])
        }
    }

    func shutdown() {
        manager.stopScan()
        if let peripheral { manager.cancelPeripheralConnection(peripheral) }
        exit(0)
    }

    func centralManagerDidUpdateState(_ central: CBCentralManager) {
        if pending == "doctor", central.state != .unknown, available() { finish(["state": "powered_on"]) }
        if central.state != .poweredOn, peripheral != nil {
            peripheral = nil
            notifyCharacteristic = nil
            writeCharacteristic = nil
            if pending != nil { finish(error: "connection_lost") }
            emit(["event": "lost"])
        }
    }

    func centralManager(_ central: CBCentralManager, didDiscover peripheral: CBPeripheral, advertisementData: [String: Any], rssi RSSI: NSNumber) {
        guard pending == "scan", let data = advertisementData[CBAdvertisementDataManufacturerDataKey] as? Data else { return }
        peripherals[peripheral.identifier] = peripheral
        found[peripheral.identifier] = data
    }

    func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
        if pending == "connect" { finish() } else { central.cancelPeripheralConnection(peripheral) }
    }

    func centralManager(_ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?) {
        self.peripheral = nil
        if pending == "connect" { finish(error: "connect_failed") }
    }

    func centralManager(_ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral, error: Error?) {
        self.peripheral = nil
        notifyCharacteristic = nil
        writeCharacteristic = nil
        if pending == "disconnect" { finish() }
        else {
            if pending != nil { finish(error: "connection_lost") }
            emit(["event": "lost"])
        }
    }

    func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
        guard pending == "discover" else { return }
        guard error == nil, let service = peripheral.services?.first(where: { $0.uuid == serviceId }) else { finish(error: "service_missing"); return }
        peripheral.discoverCharacteristics([notifyId, writeId], for: service)
    }

    func peripheral(_ peripheral: CBPeripheral, didDiscoverCharacteristicsFor service: CBService, error: Error?) {
        guard pending == "discover" else { return }
        guard error == nil else { finish(error: "discovery_failed"); return }
        notifyCharacteristic = service.characteristics?.first { $0.uuid == notifyId }
        writeCharacteristic = service.characteristics?.first { $0.uuid == writeId }
        guard let notifyCharacteristic, writeCharacteristic != nil else { finish(error: "characteristic_missing"); return }
        finish(["readable": notifyCharacteristic.properties.contains(.read)])
    }

    func peripheral(_ peripheral: CBPeripheral, didUpdateNotificationStateFor characteristic: CBCharacteristic, error: Error?) {
        guard pending == "subscribe" || pending == "unsubscribe" else { return }
        if error != nil { finish(error: "notification_failed") }
        else if characteristic.isNotifying == (pending == "subscribe") { finish() }
        else { finish(error: "notification_state_mismatch") }
    }

    func peripheral(_ peripheral: CBPeripheral, didWriteValueFor characteristic: CBCharacteristic, error: Error?) {
        guard pending == "write" else { return }
        if error != nil { finish(error: "write_failed") } else { finish() }
    }

    func peripheral(_ peripheral: CBPeripheral, didUpdateValueFor characteristic: CBCharacteristic, error: Error?) {
        if pending == "read" {
            if error != nil { finish(error: "read_failed") }
            else { finish(["data": (characteristic.value ?? Data()).base64EncodedString()]) }
        } else if error == nil, let value = characteristic.value {
            emit(["event": "value", "data": value.base64EncodedString()])
        }
    }
}

let central = Central()
DispatchQueue.global(qos: .userInitiated).async {
    while let line = readLine() {
        DispatchQueue.main.async { central.handle(line) }
    }
    DispatchQueue.main.async { central.shutdown() }
}
RunLoop.main.run()
