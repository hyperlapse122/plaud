import Plaud
import SwiftUI

struct DeviceView: View {
    let model: AppModel
    @State private var notice: Notice?
    @State private var rename: RenameTarget?

    private let batteryModes = ["normal", "lowPower", "automatic"]
    private let findMyStates = ["off", "pairing", "paired", "paired"]

    var body: some View {
        Form {
            Section {
                LabeledContent(t("connection"), value: t(model.connection.rawValue))
                if model.connection == .off {
                    Button(t("connect")) { model.connect() }
                } else {
                    Button(t("disconnect")) { Task { await model.disconnect() } }
                }
                if model.connection == .waiting {
                    Button(t("retry")) { model.connect() }
                }
                ConnectionRecovery(model: model)
            }
            Section {
                if let status = model.status {
                    if model.isIdle {
                        Button {
                            rename = .device(name: status.name)
                        } label: {
                            LabeledContent(t("name"), value: status.name)
                        }
                        .disabled(locked)
                        .accessibilityHint(t("rename"))
                    } else {
                        LabeledContent(t("name"), value: status.name)
                    }
                    LabeledContent(t("battery"), value: batteryValue(status))
                    LabeledContent(t("freeSpace"), value: storageValue(status))
                    LabeledContent(t("firmware"), value: "V\(status.firmware)")
                } else {
                    ForEach(["name", "battery", "freeSpace", "firmware"], id: \.self) { key in
                        LabeledContent(t(key), value: t("unknown"))
                    }
                }
                LabeledContent(t("serialNumber"), value: model.serial ?? t("unknown"))
            } footer: {
                if model.status == nil { Text(t("deviceOffline")) }
                else if !model.isIdle { Text(t("stopRecordingFirst")) }
            }

            if let status = model.status {
                deviceSettings(status)
            }
        }
        .navigationTitle(t("device"))
        .refreshable { await reportRefresh() }
        #if os(macOS)
        .toolbar {
            ToolbarItem {
                Button {
                    Task { await reportRefresh() }
                } label: {
                    Label(t("refresh"), systemImage: "arrow.clockwise")
                }
            }
        }
        #endif
        .alert(item: $notice) { $0.alert }
        .sheet(item: $rename) { target in RenameView(model: model, target: target) }
    }

    @ViewBuilder
    private func deviceSettings(_ status: DeviceStatus) -> some View {
        let modeCount = status.firmware >= 66_304 ? 3 : (status.firmware >= 65_792 ? 2 : 0)
        if let mode = status.batteryMode, mode < modeCount {
            Section {
                Picker(t("batteryMode"), selection: Binding(get: { mode }, set: { value in
                    run { try await model.changeStatus { try $0.setBatteryMode(mode: value) } }
                })) {
                    ForEach(0..<modeCount, id: \.self) { index in
                        Text(t(batteryModes[index])).tag(UInt32(index))
                    }
                }
                .disabled(locked)
            } footer: {
                Text(t("batteryModeNote"))
            }
        }

        if let state = status.findMy, state < findMyStates.count {
            Section(t("findMy")) {
                LabeledContent(t("findMy"), value: t(findMyStates[Int(state)]))
                if state == 0 {
                    Button(t("findMyStart")) {
                        run {
                            try await model.changeStatus { try $0.startFindMy() }
                            notice = Notice(t("findMyStartNote"))
                        }
                    }
                    .disabled(locked)
                } else {
                    Button(t("findMyReset"), role: .destructive) {
                        notice = Notice(t("findMyResetTitle"), message: t("findMyResetText"), accept: t("remove"), destructive: true) {
                            run { try await model.resetFindMy() }
                        }
                    }
                    .disabled(locked)
                }
            }
        }

        if let beacon = status.beacon {
            Section {
                Toggle(t("beacon"), isOn: Binding(get: { beacon }, set: { value in
                    run { try await model.changeStatus { try $0.setBeacon(enabled: value) } }
                }))
                .disabled(locked)
            } footer: {
                Text(t("beaconNote"))
            }
        }

        Section {
            Button(t("usbDiskOn")) { setUSB(true) }.disabled(locked)
            Button(t("usbDiskOff")) { setUSB(false) }.disabled(locked)
        } header: {
            Text(t("usbDiskMode"))
        } footer: {
            Text(t("usbDiskNote"))
        }
    }

    private var locked: Bool { !model.isIdle || model.busy || model.transferRunning }

    private func setUSB(_ enabled: Bool) {
        run {
            try await model.changeStatus { try $0.setUsbDisk(enabled: enabled) }
            notice = Notice(t(enabled ? "usbDiskOnDone" : "usbDiskOffDone"))
        }
    }

    private func batteryValue(_ status: DeviceStatus) -> String {
        guard let battery = status.battery else { return t("unknown") }
        let percent = Double(battery) / 100
        return percent.formatted(.percent) + (status.charging ? " (\(t("charging")))" : "")
    }

    private func storageValue(_ status: DeviceStatus) -> String {
        guard let free = status.freeBytes, let total = status.totalBytes else { return t("unknown") }
        return t("freeOf", fileSize(free), fileSize(total))
    }

    private func reportRefresh() async {
        do { try await model.refresh() }
        catch { notice = Notice(error: error) }
    }

    private func run(_ operation: @escaping () async throws -> Void) {
        Task {
            do { try await operation() }
            catch { notice = Notice(error: error) }
        }
    }
}
