import SwiftUI
import UniformTypeIdentifiers

struct FirmwareView: View {
    let board: FirmwareBoard

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                FirmwareSetup(board: board)
                if case .running(let session) = board.state {
                    FirmwareControls(session: session)
                        .task(id: ObjectIdentifier(session)) { await session.poll() }
                }
            }
            .padding(18)
            .frame(maxWidth: 950, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
    }
}

private struct FirmwareSetup: View {
    let board: FirmwareBoard
    @State private var showingPicker = false

    var body: some View {
        GroupBox {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Button("Choose firmware file…") { showingPicker = true }
                    Text(board.file?.lastPathComponent ?? "No file selected")
                        .foregroundStyle(board.file == nil ? .secondary : .primary)
                        .textSelection(.enabled)
                }
                HStack {
                    FirmwareStateLabel(state: board.state)
                    Spacer()
                    if board.isActive {
                        Button("Stop", systemImage: "stop.fill") { Task { await board.stop() } }
                            .keyboardShortcut(".")
                            .disabled(isStopping)
                    } else {
                        Button("Start", systemImage: "play.fill") { board.start() }
                            .buttonStyle(.borderedProminent)
                            .keyboardShortcut("r")
                            .disabled(board.file == nil)
                    }
                }
                if case .failed(let failure) = board.state {
                    Text(failure.detail)
                        .font(.callout.monospaced())
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(6)
        }
        .fileImporter(isPresented: $showingPicker, allowedContentTypes: [.data]) { selection in
            switch selection {
            case .success(let file): Task { await board.select(file) }
            case .failure: board.selectionFailed()
            }
        }
    }

    private var isStopping: Bool {
        if case .stopping = board.state { true } else { false }
    }
}

private struct FirmwareStateLabel: View {
    let state: FirmwareBoard.State

    var body: some View {
        HStack {
            if isBusy {
                ProgressView().controlSize(.small).accessibilityHidden(true)
                Text(title)
            } else {
                Label(title, systemImage: symbol)
            }
        }
        .font(.headline)
        .onChange(of: title) { AccessibilityNotification.Announcement(title).post() }
    }

    private var isBusy: Bool {
        switch state {
        case .starting, .stopping: true
        default: false
        }
    }

    private var title: String {
        switch state {
        case .off: "Board off"
        case .starting: "Starting the board…"
        case .running: "Board running"
        case .stopping: "Stopping the board…"
        case .failed(let failure): failure.title
        }
    }

    private var symbol: String {
        switch state {
        case .running: "checkmark.circle"
        case .failed: "exclamationmark.circle"
        default: "power"
        }
    }
}

private struct FirmwareControls: View {
    let session: FirmwareSession

    var body: some View {
        if let status = session.status {
            HStack(alignment: .top, spacing: 18) {
                FirmwareScreen(image: session.screen)
                VStack(alignment: .leading, spacing: 14) {
                    if let error = session.pollError {
                        Label("\(error) This is the last known state.", systemImage: "exclamationmark.circle")
                    }
                    FirmwareButtons(phoneConnected: status.phoneConnected, send: send)
                        .disabled(!session.canControl)
                    if let error = session.commandError {
                        Label(error, systemImage: "exclamationmark.circle")
                    }
                    Divider()
                    FirmwarePower(battery: status.battery, send: send)
                        .disabled(!session.canControl)
                    Divider()
                    FirmwareReadings(status: status)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            FirmwareLog(lines: status.log)
        } else if let error = session.pollError {
            Label(error, systemImage: "exclamationmark.circle")
        } else {
            ProgressView("Reading the board…").controlSize(.small)
        }
    }

    private func send(_ command: ModelCommand) {
        Task { await session.send(command) }
    }
}

private struct FirmwareScreen: View {
    let image: CGImage?

    var body: some View {
        ZStack {
            Color.black
            if let image {
                Image(decorative: image, scale: 1)
                    .resizable()
                    .interpolation(.none)
            } else {
                Text("Display off").foregroundStyle(.white)
            }
        }
        // Two points for each of the 120 by 240 pixels.
        .frame(width: 240, height: 480)
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isImage)
        .accessibilityLabel("Recorder display")
        .accessibilityValue(image == nil ? "Off" : "On")
    }
}

private struct FirmwareButtons: View {
    let phoneConnected: Bool
    let send: (ModelCommand) -> Void

    var body: some View {
        Text("Recorder controls")
            .font(.headline)
            .accessibilityAddTraits(.isHeader)
        ViewThatFits(in: .horizontal) {
            HStack { buttons }
            VStack(alignment: .leading) { buttons }
        }
        Text("Hold Record presses the button for 1.2 seconds. Tap button presses it briefly.")
            .font(.callout)
            .foregroundStyle(.secondary)
    }

    @ViewBuilder private var buttons: some View {
        Button("Hold Record", systemImage: "record.circle") { send(.record) }
            .keyboardShortcut("r", modifiers: [.command, .shift])
        Button("Tap button", systemImage: "hand.tap") { send(.wake) }
            .keyboardShortcut("t")
        Button("Disconnect phone", systemImage: "iphone.slash") { send(.dropLink) }
            .disabled(!phoneConnected)
    }
}

private struct FirmwarePower: View {
    let battery: FirmwareStatus.Battery
    let send: (ModelCommand) -> Void

    var body: some View {
        Text("Power")
            .font(.headline)
            .accessibilityAddTraits(.isHeader)
        BatteryLevelControl(level: battery.level) { send(.battery($0)) }
        Text("The firmware reads the battery every 30 seconds, so its display changes later.")
            .font(.callout)
            .foregroundStyle(.secondary)
        Toggle("Charger connected", isOn: Binding(
            get: { battery.charging }, set: { send(.charging($0)) }
        ))
    }
}

private struct FirmwareReadings: View {
    let status: FirmwareStatus

    var body: some View {
        Text("Board state")
            .font(.headline)
            .accessibilityAddTraits(.isHeader)
        Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 6) {
            row("Display", status.display.awake ? "On" : "Off")
            row("Phone", status.phoneConnected ? "Connected" : "Not connected")
            row("Bluetooth advertising", status.advertising ? "On" : "Off")
            row("Vibrations", status.hapticCount.formatted())
        }
    }

    private func row(_ name: String, _ value: String) -> some View {
        GridRow {
            Text(name)
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            Text(value)
                .monospacedDigit()
                .accessibilityLabel(name)
                .accessibilityValue(value)
        }
    }
}

private struct FirmwareLog: View {
    let lines: [String]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Recent log")
                .font(.headline)
                .accessibilityAddTraits(.isHeader)
            ScrollView {
                Text(lines.isEmpty ? "No messages yet." : lines.joined(separator: "\n"))
                    .font(.caption.monospaced())
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(8)
            }
            .defaultScrollAnchor(.bottom)
            .frame(height: 180)
            .background(.quaternary.opacity(0.4))
            .accessibilityLabel("Recent log")
        }
    }
}
