import SwiftUI

struct ModelView: View {
    @Bindable var model: PanelModel
    @State private var batteryDraft: Double?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                connection
                if let status = model.status {
                    HStack(alignment: .top, spacing: 18) {
                        ModelDisplay(hardware: status.hardware, battery: status.battery, recording: status.recording?.state, live: model.isConnected)
                            .frame(maxWidth: .infinity)

                        controls(status)
                            .frame(maxWidth: .infinity)
                    }
                    activity
                } else {
                    ContentUnavailableView(
                        "Connect to the Note Pro model",
                        systemImage: "rectangle.on.rectangle",
                        description: Text("Use the loopback URL and token from the running model.")
                    )
                    .frame(minHeight: 250)
                }
            }
            .padding(18)
            .frame(maxWidth: 950)
            .frame(maxWidth: .infinity)
        }
        .onChange(of: model.generation) { batteryDraft = nil }
    }

    private var connection: some View {
        GroupBox {
            VStack(alignment: .leading, spacing: 10) {
                if model.isConnected || model.status != nil {
                    HStack {
                        Label(
                            model.isConnected ? "Connected to model" : "Model connection interrupted",
                            systemImage: model.isConnected ? "checkmark.circle" : "exclamationmark.circle"
                        )
                        .font(.headline)
                        Spacer()
                        Button("Disconnect") { model.disconnect() }
                    }
                    if let error = model.connectionError {
                        Text(error).foregroundStyle(.secondary)
                    }
                } else {
                    Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 9) {
                        GridRow {
                            Text("Model URL")
                            TextField("Model URL", text: $model.address)
                                .labelsHidden()
                                .textContentType(.URL)
                        }
                        GridRow {
                            Text("Model token")
                            SecureField("Model token", text: $model.token)
                                .labelsHidden()
                        }
                    }
                    .textFieldStyle(.roundedBorder)
                    .disabled(model.isConnecting)

                    HStack {
                        if model.isConnecting {
                            ProgressView().controlSize(.small)
                            Text("Connecting to model…")
                            Spacer()
                            Button("Cancel") { model.disconnect() }
                                .keyboardShortcut(.cancelAction)
                        } else {
                            if let error = model.connectionError {
                                Label(error, systemImage: "exclamationmark.circle")
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button("Connect") { model.connect() }
                                .buttonStyle(.borderedProminent)
                                .keyboardShortcut(.defaultAction)
                        }
                    }
                }
            }
            .padding(6)
        }
    }

    private func controls(_ status: ModelStatus) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Recorder controls")
                .font(.headline)
                .accessibilityAddTraits(.isHeader)

            HStack(spacing: 12) {
                Button {
                    send(.record)
                } label: {
                    Label(status.recording == nil ? "Start recording" : "Stop recording",
                          systemImage: status.recording == nil ? "record.circle" : "stop.circle")
                }
                .controlSize(.large)
                .buttonStyle(.borderedProminent)
                .disabled(!model.canControl || !status.canPressRecord)

            }

            HStack {
                Button {
                    send(status.recording?.state == .paused ? .resume : .pause)
                } label: {
                    if status.recording?.state == .paused {
                        Label("Resume", systemImage: "play")
                    } else {
                        Label("Pause", systemImage: "pause")
                    }
                }
                .disabled(!model.canControl || status.recording == nil)

                Button {
                    send(.highlight)
                } label: {
                    Label("Highlight", systemImage: "bookmark")
                }
                .disabled(!model.canControl || status.hardware == nil || status.recording?.state != .recording)

                Button {
                    send(.wake)
                } label: {
                    Label("Wake display", systemImage: "sun.max")
                }
                .disabled(!model.canControl || status.hardware == nil)
            }

            if status.hardware == nil {
                Text("This model build lacks display and indicator status. Rebuild the model to enable these controls.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            if !status.canPressRecord {
                Text(recordingBlock(status))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            if let error = model.commandError {
                Label(error, systemImage: "exclamationmark.circle").font(.callout)
            }

            Divider()

            Text("Power and USB")
                .font(.headline)
                .accessibilityAddTraits(.isHeader)
            let level = Int(batteryDraft ?? Double(status.battery.level))
            HStack {
                Slider(value: Binding(
                    get: { batteryDraft ?? Double(status.battery.level) },
                    set: { batteryDraft = $0 }
                ), in: 0...100, step: 1) {
                    Text("Battery level")
                }
                Text("\(level)%")
                    .monospacedDigit()
                    .frame(minWidth: 38, alignment: .trailing)
                Button("Apply") {
                    batteryDraft = nil
                    send(.battery(level))
                }
                .accessibilityLabel("Apply battery level")
                .disabled(level == status.battery.level)
            }
            .disabled(!model.canControl)
            Toggle("Charger connected", isOn: Binding(
                get: { status.battery.charging }, set: { send(.charging($0)) }
            ))
            .disabled(!model.canControl)
            Toggle("USB disk connected", isOn: Binding(
                get: { status.usbDisk }, set: { send(.usb($0)) }
            ))
            .disabled(!model.canControl)
        }
        .disabled(!model.isConnected)
        .padding(16)
        .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 14))
    }

    private func recordingBlock(_ status: ModelStatus) -> String {
        if status.usbDisk || status.fault == "usb_disk" {
            return "Disconnect the USB disk to start recording."
        }
        switch status.fault {
        case "battery_empty": return "The model reports an empty battery fault."
        case "storage_full": return "The model storage is full."
        case "microphone": return "The model reports a microphone fault."
        case "updating": return "The model is updating."
        default: return "The model reports a fault. Recording is unavailable."
        }
    }

    private var activity: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Model activity")
                .font(.headline)
                .accessibilityAddTraits(.isHeader)
            if model.eventsUnavailable {
                Label("Events are temporarily unavailable.", systemImage: "exclamationmark.circle")
                    .foregroundStyle(.secondary)
            } else if model.events.isEmpty {
                Text("Button presses and model events will appear here.")
                    .foregroundStyle(.secondary)
            }
            ForEach(model.events.reversed()) { event in
                Divider()
                HStack {
                    Text(event.label)
                    Spacer()
                    Text(Date(timeIntervalSince1970: Double(event.time) / 1_000), format: .dateTime.hour().minute().second())
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                }
                .accessibilityElement(children: .combine)
            }
        }
        .padding(.horizontal, 4)
    }

    private func send(_ command: ModelCommand) {
        Task { await model.send(command) }
    }
}

private struct ModelDisplay: View {
    let hardware: ModelStatus.Hardware?
    let battery: ModelStatus.Battery
    let recording: ModelStatus.Recording.State?
    let live: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Model display")
                    .font(.subheadline.weight(.semibold))
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                Label("\(battery.level)%", systemImage: batterySymbol)
                    .monospacedDigit()
                    .accessibilityLabel(battery.charging ? "Battery \(battery.level) percent, charging" : "Battery \(battery.level) percent")
            }
            .foregroundStyle(Color(white: 0.75))

            VStack(alignment: .leading, spacing: 8) {
                if let display = hardware?.display {
                    HStack {
                        Text(display.awake ? Self.title(for: display.mode) : "Display asleep")
                            .font(.title3.weight(.medium))
                        Spacer()
                        if let hardware {
                            ModelIndicator(value: hardware.indicator, live: live)
                        }
                    }
                    if let recording {
                        if !display.awake {
                            Text(recording == .recording ? "Recording" : "Paused")
                                .foregroundStyle(Color(white: 0.75))
                        }
                        Text(Self.elapsed(display.elapsedMs))
                            .font(.system(size: 40, weight: .medium, design: .monospaced))
                            .accessibilityLabel(Self.spokenElapsed(display.elapsedMs))
                    }
                } else {
                    Text("Display unavailable")
                        .font(.title3.weight(.medium))
                }
                if !live {
                    Text("Last known status")
                        .foregroundStyle(Color(white: 0.75))
                }
            }
            .frame(maxWidth: .infinity, minHeight: 104, alignment: .leading)

            if let hardware {
                Rectangle().fill(Color(white: 0.28)).frame(height: 1)
                    .accessibilityHidden(true)
                HStack(spacing: 16) {
                    Label("Highlights \(hardware.highlights)", systemImage: "bookmark")
                    Label("Haptics \(hardware.hapticCount)", systemImage: "waveform.path")
                }
                .font(.footnote)
                .foregroundStyle(Color(white: 0.82))
                .monospacedDigit()
            }
        }
        .padding(18)
        .foregroundStyle(.white)
        .background(Color(white: 0.10), in: RoundedRectangle(cornerRadius: 14))
        .accessibilityElement(children: .contain)
    }

    private var batterySymbol: String {
        if battery.charging { return "battery.100percent.bolt" }
        switch battery.level {
        case 0...12: return "battery.0percent"
        case 13...37: return "battery.25percent"
        case 38...62: return "battery.50percent"
        case 63...87: return "battery.75percent"
        default: return "battery.100percent"
        }
    }

    private static func title(for mode: String) -> String {
        switch mode {
        case "setup": "Setup"
        case "idle": "Ready"
        case "recording": "Recording"
        case "paused": "Paused"
        case "charging": "Charging"
        case "usbDisk": "USB disk"
        case "off": "Off"
        default: "Unknown mode"
        }
    }

    private static func elapsed(_ milliseconds: UInt64) -> String {
        let seconds = milliseconds / 1_000
        return String(format: "%02llu:%02llu:%02llu", seconds / 3_600, seconds / 60 % 60, seconds % 60)
    }

    private static func spokenElapsed(_ milliseconds: UInt64) -> String {
        let seconds = milliseconds / 1_000
        return "Elapsed time \(seconds / 3_600) hours, \(seconds / 60 % 60) minutes, \(seconds % 60) seconds"
    }
}

private struct ModelIndicator: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let value: String
    let live: Bool

    private var presentation: (label: String, symbol: String, color: Color) {
        switch value {
        case "whiteBlink": ("Blinking white dot", "circle.fill", .white)
        case "waveform": ("Recording waveform", "waveform", .white)
        case "purpleMarker": ("Highlight", "bookmark.fill", .purple)
        case "orangePause": ("Paused", "pause.fill", .orange)
        case "greenBolt": ("Charging", "bolt.fill", .green)
        case "usbDisk": ("USB disk", "externaldrive.fill", .cyan)
        case "off": ("Off", "circle", .gray)
        default: ("Unknown", "questionmark.circle", .gray)
        }
    }

    var body: some View {
        Image(systemName: presentation.symbol)
            .font(value == "whiteBlink" ? .caption : .title2)
            .foregroundStyle(presentation.color)
            .symbolEffect(.pulse, options: .repeating, isActive: live && !reduceMotion && value == "whiteBlink")
            .accessibilityLabel("Display indicator, \(presentation.label)")
            .help(presentation.label)
    }
}
